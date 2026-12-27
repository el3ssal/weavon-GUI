//! Citations: parse `.bib` keys, insert pandoc-style `[@key]` citations,
//! and render with the engine when it supports it.
//!
//! Engine support VERIFIED (2026-12-06, real binary, v0.2.0):
//! ```text
//! $ weavon doc.md --citeproc --bibliography refs.bib -t html -o out.html --standalone
//! exit=0
//! <p>See <span class="citation" data-cites="doe2024">(Doe 2024)</span> …
//! <div id="ref-doe2024" class="csl-entry">Doe, Jane. 2024. <em>A Test Book</em>. …
//! ```
//! `--citeproc`, `--bibliography`, `--csl` are Pandoc 3.13 flags present
//! in `weavon --help` and on the allowlist in [`crate::security`]. The
//! The native `--resolve-citations=off|lockfile|update` lockfile
//! (DOI/arXiv/PMID/ISBN) is item 13, implemented below the original
//! `.bib` path: read-only `lockfile` mode offline, `update` only with
//! explicit per-operation network consent.
//!
//! When the engine cannot render (binary missing, non-zero exit, or the
//! flags disappear in a future version), [`render_with_citations`] falls
//! back to core-side rendering: it replaces `[@key]` with `(Author Year)`
//! from the `.bib` and appends a References section, and reports
//! `supported_by_engine: false` honestly instead of failing silently.

use crate::engine::{Engine, QUICK_TIMEOUT};
use crate::models::{CitationKey, RenderCitationsResult};
use crate::security;
use std::path::Path;

/// Parse citation keys from `.bib` text. Handles the common shapes
/// `@type{key,` and `@type{ key ,` (whitespace tolerated); lines starting
/// with `%` are comments. Returns keys in file order.
pub fn parse_bib_keys(bib_text: &str) -> Vec<CitationKey> {
    let mut out = Vec::new();
    let mut current_type: Option<String> = None;
    let mut current_key: Option<String> = None;
    let mut current_title: Option<String> = None;
    let mut in_entry = false;
    for raw_line in bib_text.lines() {
        let line = raw_line.trim();
        if line.starts_with('%') || line.is_empty() {
            continue;
        }
        if line.starts_with('@') {
            // Flush the previous entry.
            if let Some(key) = current_key.take() {
                out.push(CitationKey {
                    key,
                    entry_type: current_type.take().unwrap_or_else(|| "misc".to_string()),
                    title: current_title.take(),
                });
            }
            current_title = None;
            in_entry = true;
            if let Some(brace) = line.find('{') {
                let entry_type = line[1..brace].trim().to_lowercase();
                current_type = Some(entry_type);
                let rest = line[brace + 1..].trim();
                let key: String = rest
                    .chars()
                    .take_while(|c| *c != ',' && *c != '}' && !c.is_whitespace())
                    .collect();
                if !key.is_empty() {
                    current_key = Some(key);
                }
            }
        } else if in_entry {
            // `title = {…}` (or `"…"`) inside the current entry.
            if let Some(eq) = line.find('=') {
                let field = line[..eq].trim().to_lowercase();
                if field == "title" {
                    let value = line[eq + 1..].trim().trim_end_matches(',');
                    let value = value.trim_matches(|c| c == '{' || c == '}' || c == '"');
                    if !value.is_empty() {
                        current_title = Some(value.to_string());
                    }
                }
            }
            if line == "}" {
                if let Some(key) = current_key.take() {
                    out.push(CitationKey {
                        key,
                        entry_type: current_type.take().unwrap_or_else(|| "misc".to_string()),
                        title: current_title.take(),
                    });
                }
                in_entry = false;
            }
        }
    }
    if let Some(key) = current_key.take() {
        out.push(CitationKey {
            key,
            entry_type: current_type.take().unwrap_or_else(|| "misc".to_string()),
            title: current_title.take(),
        });
    }
    out
}

/// Read a `.bib` file and return its keys.
pub fn citation_keys(bib_path: &Path) -> Result<Vec<CitationKey>, String> {
    security::validate_input_path(bib_path)?;
    let text = std::fs::read_to_string(bib_path)
        .map_err(|e| format!("cannot read {}: {e}", bib_path.display()))?;
    Ok(parse_bib_keys(&text))
}

/// Insert `[@key]` into Markdown text. When `line` is given (1-based),
/// the citation is appended to that line; otherwise it is appended to
/// the end of the document. Returns the new text and whether the key
/// was inserted (false when it is already cited in the document).
pub fn insert_citation_text(markdown: &str, key: &str, line: Option<u32>) -> (String, bool) {
    let cite = format!("[@{key}]");
    if markdown.contains(&cite) {
        return (markdown.to_string(), false);
    }
    let mut lines: Vec<String> = markdown.lines().map(str::to_string).collect();
    let had_trailing_newline = markdown.ends_with('\n');
    match line {
        Some(n) if n >= 1 && (n as usize) <= lines.len() => {
            let idx = (n - 1) as usize;
            if lines[idx].is_empty() {
                lines[idx] = cite;
            } else {
                lines[idx] = format!("{} {}", lines[idx], cite);
            }
        }
        _ => {
            if lines.last().map(|l| l.is_empty()) == Some(true) || lines.is_empty() {
                lines.push(cite);
            } else {
                let last = lines.len() - 1;
                lines[last] = format!("{} {}", lines[last], cite);
            }
        }
    }
    let mut out = lines.join("\n");
    if had_trailing_newline {
        out.push('\n');
    }
    (out, true)
}

/// Extract `author`/`year`/`title` for one key from `.bib` text, for the
/// core-side fallback renderer.
fn bib_entry_fields(
    bib_text: &str,
    want_key: &str,
) -> (Option<String>, Option<String>, Option<String>) {
    let mut author = None;
    let mut year = None;
    let mut title = None;
    let mut in_wanted = false;
    for raw_line in bib_text.lines() {
        let line = raw_line.trim();
        if line.starts_with('@') {
            in_wanted = line.contains(&format!("{{{want_key},"))
                || line.contains(&format!("{{ {want_key} ,"))
                || line.contains(&format!("{{{want_key}}}"));
            continue;
        }
        if in_wanted {
            if line == "}" {
                break;
            }
            if let Some(eq) = line.find('=') {
                let field = line[..eq].trim().to_lowercase();
                let value = line[eq + 1..]
                    .trim()
                    .trim_end_matches(',')
                    .trim_matches(|c| c == '{' || c == '}' || c == '"')
                    .to_string();
                match field.as_str() {
                    "author" => author = Some(value),
                    "year" => year = Some(value),
                    "title" => title = Some(value),
                    _ => {}
                }
            }
        }
    }
    (author, year, title)
}

/// Core-side fallback rendering: replace `[@key]` with `(Surname Year)`
/// and append a References section. Used ONLY when the engine cannot
/// render citations; the result says so.
pub fn render_citations_fallback(markdown: &str, bib_text: &str) -> String {
    let mut out = markdown.to_string();
    let keys = parse_bib_keys(bib_text);
    let mut refs: Vec<String> = Vec::new();
    for k in &keys {
        let (author, year, title) = bib_entry_fields(bib_text, &k.key);
        let surname = author
            .as_deref()
            .unwrap_or("")
            .split(',')
            .next()
            .unwrap_or("")
            .trim();
        let surname = if surname.is_empty() {
            author.clone().unwrap_or_default()
        } else {
            surname.to_string()
        };
        let rendered = match (&surname, &year) {
            (s, Some(y)) if !s.is_empty() => format!("({s} {y})"),
            (_, Some(y)) => format!("({y})"),
            (s, _) if !s.is_empty() => format!("({s})"),
            _ => format!("({})", k.key),
        };
        out = out.replace(&format!("[@{}]", k.key), &rendered);
        let ref_line = match (&author, &year, &title) {
            (Some(a), Some(y), Some(t)) => format!("{a}. {y}. {t}."),
            (Some(a), Some(y), None) => format!("{a}. {y}."),
            (Some(a), None, Some(t)) => format!("{a}. {t}."),
            _ => k.key.clone(),
        };
        refs.push(ref_line);
    }
    if !refs.is_empty() {
        if !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str("\n## References\n\n");
        for r in refs {
            out.push_str(&format!("- {r}\n"));
        }
    }
    out
}

/// `--resource-path=<dir>` args for the bibliography/CSL folders.
///
/// Engine v0.3.2 containment (verified live 2026-12-27): a folder
/// build reads front-matter `bibliography`/`csl` only from the
/// project, the input folders, `--resource-path` folders and data
/// folders — an outside path stops the file. Files named by
/// `--bibliography`/`--csl` options stay readable in a plain
/// conversion, but naming their folders as resource paths too
/// keeps the render working under the same containment rule (and
/// lets relative resources beside the .bib/.csl resolve). Only
/// folders of files the user explicitly picked are named, deduped.
fn citation_resource_path_args<'a>(
    bibs: impl IntoIterator<Item = &'a Path>,
    csl: Option<&'a Path>,
) -> Vec<String> {
    let mut dirs: Vec<String> = Vec::new();
    for path in bibs.into_iter().chain(csl) {
        if let Some(parent) = path.parent() {
            let dir = parent.display().to_string();
            if !dir.is_empty() && !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
    }
    dirs.into_iter()
        .map(|dir| format!("--resource-path={dir}"))
        .collect()
}

/// Render a Markdown document with citations.
///
/// 1. Try the engine: `weavon INPUT --citeproc --bibliography BIB
///    [--csl CSL] -t TO -o OUT`. On success `supported_by_engine` is true.
/// 2. On engine failure, fall back to core-side rendering of a Markdown
///    file (only when `to_format` is `markdown`/`md`); otherwise the
///    engine error is returned, because a core-side HTML/PDF renderer
///    does not exist in this round.
pub fn render_with_citations(
    engine: &Engine,
    input: &Path,
    bib: &Path,
    csl: Option<&Path>,
    to_format: &str,
    output: &Path,
) -> Result<RenderCitationsResult, String> {
    let input = security::absolutize_input(input)?;
    let input = input.as_path();
    let bib = security::absolutize_input(bib)?;
    let bib = bib.as_path();
    let csl_abs = match csl {
        Some(c) => Some(security::absolutize_input(c)?),
        None => None,
    };
    let csl = csl_abs.as_deref();
    let output = security::absolutize_output(input, output)?;

    let mut argv: Vec<String> = vec![
        input.display().to_string(),
        "--citeproc".to_string(),
        "--bibliography".to_string(),
        bib.display().to_string(),
    ];
    if let Some(c) = csl {
        argv.push("--csl".to_string());
        argv.push(c.display().to_string());
    }
    argv.extend(citation_resource_path_args([bib], csl));
    argv.push("-t".to_string());
    argv.push(to_format.to_string());
    argv.push("-o".to_string());
    argv.push(output.display().to_string());
    // A bibliography render is local work: forced offline so the
    // Settings network toggle can never turn it into a fetch.
    match engine.run_with_policy(&argv, QUICK_TIMEOUT, NetworkPolicy::ForceOffline) {
        Ok(out) if out.status.success() => {
            crate::latex_guard::guard_latex_output(input, &output, to_format);
            Ok(RenderCitationsResult {
                output_path: output.display().to_string(),
                supported_by_engine: true,
                engine_note: "rendered by weavon --citeproc --bibliography (verified v0.3.2)"
                    .to_string(),
                truncated_stdout: out.truncated_stdout,
                truncated_stderr: out.truncated_stderr,
            })
        }
        Ok(out) => {
            let detail = out.error_detail();
            fallback_or_error(input, bib, to_format, &output, &detail)
        }
        Err(e) => fallback_or_error(input, bib, to_format, &output, &e),
    }
}

fn fallback_or_error(
    input: &Path,
    bib: &Path,
    to_format: &str,
    output: &Path,
    engine_error: &str,
) -> Result<RenderCitationsResult, String> {
    if to_format != "markdown" && to_format != "md" {
        return Err(format!(
            "engine citation render failed: {engine_error}; core-side fallback only supports markdown output"
        ));
    }
    let markdown = std::fs::read_to_string(input)
        .map_err(|e| format!("cannot read {}: {e}", input.display()))?;
    let bib_text =
        std::fs::read_to_string(bib).map_err(|e| format!("cannot read {}: {e}", bib.display()))?;
    let rendered = render_citations_fallback(&markdown, &bib_text);
    std::fs::write(output, &rendered)
        .map_err(|e| format!("cannot write {}: {e}", output.display()))?;
    Ok(RenderCitationsResult {
        output_path: output.display().to_string(),
        supported_by_engine: false,
        truncated_stdout: false,
        truncated_stderr: false,
        engine_note: format!(
            "engine render failed ({engine_error}); fell back to core-side rendering"
        ),
    })
}

// ---------------------------------------------------------------------------
// Item 13: deep citeproc — bib library check, citations lockfile,
// consented update. Engine facts verified live against the pinned
// v0.3.0 binary (2026-12-10, local Linux sidecar, no network used):
// - repeated `--bibliography` merges every file (two .bib files both
//   resolved in one render);
// - `--resolve-citations=lockfile` with a missing key exits 4 with
//   `E_CITATION_UNLOCKED` and writes nothing;
// - `--resolve-citations=update` under `--offline` exits 4 with
//   `E_CITATION_FETCH … network access is not available` and leaves
//   the lockfile byte-identical;
// - a lockfile entry is bounded CSL JSON (`id`/`type`/`title`/
//   `author[{family,given}]`/`issued{date-parts}`) and renders
//   through `--citeproc` with no bibliography at all.
// ---------------------------------------------------------------------------

use crate::engine::{JOB_TIMEOUT, NetworkPolicy};
use crate::models::{
    CitationCheck, CitationLibraryFile, CitationLockfile, CitationLockfileEntry,
    CitationUpdatePlan, ExternalCitation, RenderCitationsRequest,
};
use std::collections::BTreeMap;

/// External-identifier prefixes the engine resolves, with the single
/// service host each identifier is sent to during a consented update.
/// Shown verbatim in the consent dialog — the identifiers themselves
/// leave the device, and the user is told so before agreeing.
pub const EXTERNAL_SERVICES: &[(&str, &str)] = &[
    ("doi", "api.crossref.org"),
    ("arxiv", "export.arxiv.org"),
    ("pmid", "api.ncbi.nlm.nih.gov"),
    ("isbn", "openlibrary.org"),
];

/// Split `doi:10.1000/xyz` into (`doi`, `10.1000/xyz`, host).
/// The prefix match is case-insensitive; the identifier keeps its case.
pub fn external_parts(key: &str) -> Option<(&'static str, String, &'static str)> {
    let (prefix, identifier) = key.split_once(':')?;
    if identifier.is_empty() {
        return None;
    }
    EXTERNAL_SERVICES
        .iter()
        .find(|(kind, _)| kind.eq_ignore_ascii_case(prefix))
        .map(|(kind, host)| (*kind, identifier.to_string(), *host))
}

/// Extract distinct citation keys from Markdown, in first-use order.
/// Handles `[@key]`, `[@a; @b]`, `[-@key]`, bare `@key` in text, and
/// external keys whose identifiers contain `/`, `.`, `-` (DOIs).
/// Email addresses (`name@host`) are not citations: an `@` glued to a
/// word character on its left is skipped unless inside `[...]`.
pub fn parse_document_citation_keys(markdown: &str) -> Vec<String> {
    let bytes = markdown.as_bytes();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'@' {
            i += 1;
            continue;
        }
        // Left context: start, whitespace, `[`, `;`, `-` (suppress-
        // author), `(` — anything else means an email/handle.
        let left_ok = i == 0
            || matches!(
                bytes[i - 1],
                b' ' | b'\t' | b'\n' | b'\r' | b'[' | b';' | b'-' | b'('
            );
        if !left_ok {
            i += 1;
            continue;
        }
        let start = i + 1;
        let mut end = start;
        while end < bytes.len() {
            let c = bytes[end] as char;
            if c.is_ascii_alphanumeric()
                || matches!(c, '_' | '-' | '.' | ':' | '/' | '#' | '+' | '~')
            {
                end += 1;
            } else {
                break;
            }
        }
        // Trailing sentence punctuation is not part of the key —
        // except inside a DOI, where a final `.` still is not.
        let mut key = &markdown[start..end];
        while key.ends_with(['.', ',', ';', ':']) {
            key = &key[..key.len() - 1];
        }
        if !key.is_empty()
            && key
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphanumeric())
            && !out.iter().any(|k| k == key)
        {
            out.push(key.to_string());
        }
        i = end.max(i + 1);
    }
    out
}

fn read_capped(path: &Path, cap: u64, what: &str) -> Result<String, String> {
    let meta = std::fs::metadata(path)
        .map_err(|e| format!("cannot read {what} {}: {e}", path.display()))?;
    if meta.len() > cap {
        return Err(format!(
            "{what} {} is {} bytes, over the {cap}-byte limit; refusing",
            path.display(),
            meta.len()
        ));
    }
    std::fs::read_to_string(path).map_err(|e| format!("cannot read {what} {}: {e}", path.display()))
}

/// Parse the `.bib` library: every file's keys plus per-file
/// duplicates. At most 16 files (the argv cap), each at most 16 MiB.
pub fn citation_library(
    bib_paths: &[std::path::PathBuf],
) -> Result<Vec<CitationLibraryFile>, String> {
    if bib_paths.len() > 16 {
        return Err("at most 16 bibliography files are allowed; refusing".to_string());
    }
    let mut library = Vec::new();
    for path in bib_paths {
        security::validate_input_path(path)?;
        let text = read_capped(path, 16 * 1024 * 1024, "bibliography")?;
        let keys = parse_bib_keys(&text);
        let mut seen: Vec<String> = Vec::new();
        let mut duplicate_keys: Vec<String> = Vec::new();
        for k in &keys {
            if seen.contains(&k.key) {
                if !duplicate_keys.contains(&k.key) {
                    duplicate_keys.push(k.key.clone());
                }
            } else {
                seen.push(k.key.clone());
            }
        }
        library.push(CitationLibraryFile {
            path: path.display().to_string(),
            keys,
            duplicate_keys,
        });
    }
    Ok(library)
}

/// Cross-check a document against the `.bib` library and (when given)
/// the lockfile. Local only: no network, no writes.
pub fn check_citations(
    input: &Path,
    bib_paths: &[std::path::PathBuf],
    lockfile: Option<&Path>,
) -> Result<CitationCheck, String> {
    security::validate_input_path(input)?;
    let markdown = read_capped(input, 64 * 1024 * 1024, "document")?;
    let library = citation_library(bib_paths)?;
    let document_keys = parse_document_citation_keys(&markdown);

    let mut defined: Vec<String> = Vec::new();
    let mut duplicate_keys: Vec<String> = Vec::new();
    for file in &library {
        for k in &file.keys {
            if defined.contains(&k.key) {
                if !duplicate_keys.contains(&k.key) {
                    duplicate_keys.push(k.key.clone());
                }
            } else {
                defined.push(k.key.clone());
            }
        }
    }
    let locked: Vec<String> = match lockfile {
        Some(path) => read_lockfile(path)?
            .entries
            .into_iter()
            .map(|e| e.key)
            .collect(),
        None => Vec::new(),
    };
    let mut missing_keys = Vec::new();
    let mut external = Vec::new();
    for key in &document_keys {
        match external_parts(key) {
            Some((kind, identifier, host)) => external.push(ExternalCitation {
                in_lockfile: locked.iter().any(|k| k == key),
                key: key.clone(),
                kind: kind.to_string(),
                identifier,
                service_host: host.to_string(),
            }),
            None => {
                if !defined.contains(key) {
                    missing_keys.push(key.clone());
                }
            }
        }
    }
    let unused_keys = defined
        .into_iter()
        .filter(|k| !document_keys.contains(k))
        .collect();
    Ok(CitationCheck {
        library,
        document_keys,
        missing_keys,
        duplicate_keys,
        unused_keys,
        external,
    })
}

/// Read the citations lockfile for display. Never creates or modifies
/// it. A missing file is a normal state (`exists: false` — an update
/// run creates it); a malformed or oversized one is an error, never
/// silently shown as empty. Cap mirrors the engine's 64 MiB limit.
pub fn read_lockfile(path: &Path) -> Result<CitationLockfile, String> {
    if !path.exists() {
        return Ok(CitationLockfile {
            path: path.display().to_string(),
            exists: false,
            version: None,
            entries: Vec::new(),
        });
    }
    security::validate_input_path(path)?;
    let text = read_capped(path, 64 * 1024 * 1024, "citations lockfile")?;
    parse_lockfile_text(path, &text)
}

fn parse_lockfile_text(path: &Path, text: &str) -> Result<CitationLockfile, String> {
    let value: serde_json::Value = serde_json::from_str(text).map_err(|e| {
        format!(
            "citations lockfile {} is not valid JSON ({e}); refusing to treat it as empty",
            path.display()
        )
    })?;
    let version = value.get("version").and_then(serde_json::Value::as_u64);
    if version != Some(1) {
        return Err(format!(
            "citations lockfile {} has version {version:?}, expected 1; refusing",
            path.display()
        ));
    }
    let entries_obj = value
        .get("entries")
        .and_then(serde_json::Value::as_object)
        .ok_or_else(|| {
            format!(
                "citations lockfile {} has no \"entries\" object; refusing",
                path.display()
            )
        })?;
    // BTreeMap iteration: stable, sorted display order.
    let sorted: BTreeMap<&String, &serde_json::Value> = entries_obj.iter().collect();
    let entries = sorted
        .into_iter()
        .map(|(key, entry)| lockfile_entry(key, entry))
        .collect();
    Ok(CitationLockfile {
        path: path.display().to_string(),
        exists: true,
        version,
        entries,
    })
}

fn lockfile_entry(key: &str, entry: &serde_json::Value) -> CitationLockfileEntry {
    let text = |field: &str| {
        entry
            .get(field)
            .and_then(serde_json::Value::as_str)
            .map(str::to_string)
    };
    let author = entry
        .get("author")
        .and_then(serde_json::Value::as_array)
        .map(|authors| {
            authors
                .iter()
                .filter_map(|a| {
                    let family = a.get("family").and_then(serde_json::Value::as_str);
                    let given = a.get("given").and_then(serde_json::Value::as_str);
                    let literal = a.get("literal").and_then(serde_json::Value::as_str);
                    match (family, given, literal) {
                        (Some(f), Some(g), _) => Some(format!("{f}, {g}")),
                        (Some(f), None, _) => Some(f.to_string()),
                        (_, _, Some(l)) => Some(l.to_string()),
                        _ => None,
                    }
                })
                .collect::<Vec<_>>()
                .join("; ")
        })
        .filter(|a| !a.is_empty());
    let year = entry.get("issued").and_then(|issued| {
        issued
            .get("date-parts")
            .and_then(serde_json::Value::as_array)
            .and_then(|parts| parts.first())
            .and_then(serde_json::Value::as_array)
            .and_then(|first| first.first())
            .and_then(serde_json::Value::as_i64)
            .map(|y| y.to_string())
            .or_else(|| {
                issued
                    .get("literal")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_string)
            })
    });
    CitationLockfileEntry {
        kind: external_parts(key).map(|(kind, _, _)| kind.to_string()),
        key: key.to_string(),
        entry_type: text("type"),
        title: text("title"),
        author,
        year,
    }
}

/// Build the update plan shown in the consent dialog: exactly which
/// identifiers would be sent to which service, and which lockfile
/// would be written. Touches neither network nor disk (reads only).
pub fn citation_update_plan(input: &Path, lockfile: &Path) -> Result<CitationUpdatePlan, String> {
    security::validate_input_path(input)?;
    let markdown = read_capped(input, 64 * 1024 * 1024, "document")?;
    let lock = read_lockfile(lockfile)?;
    let locked: Vec<&str> = lock.entries.iter().map(|e| e.key.as_str()).collect();
    let mut to_fetch = Vec::new();
    let mut already_locked = Vec::new();
    for key in parse_document_citation_keys(&markdown) {
        if let Some((kind, identifier, host)) = external_parts(&key) {
            let item = ExternalCitation {
                in_lockfile: locked.contains(&key.as_str()),
                key,
                kind: kind.to_string(),
                identifier,
                service_host: host.to_string(),
            };
            if item.in_lockfile {
                already_locked.push(item);
            } else {
                to_fetch.push(item);
            }
        }
    }
    Ok(CitationUpdatePlan {
        input_path: input.display().to_string(),
        lockfile_path: lockfile.display().to_string(),
        lockfile_exists: lock.exists,
        to_fetch,
        already_locked,
    })
}

/// Deep citeproc render (item 13): any number of `--bibliography`
/// files, optional `--csl`, and the lockfile modes.
///
/// - `off`: local render, forced offline (a citation render never
///   needs the network; the Settings toggle cannot change that).
/// - `lockfile`: read-only resolution from the lockfile, forced
///   offline; a missing key is the engine's `E_CITATION_UNLOCKED`
///   error, surfaced as-is. No core-side fallback — falling back
///   would silently drop the locked references.
/// - `update`: fetches ONLY the identifiers missing from the
///   lockfile, one request each to the service named in the plan,
///   and writes the lockfile. Requires `network_confirmed` (explicit
///   per-operation consent, like the font download); without it this
///   refuses before any spawn. The standing Settings network policy
///   is untouched either way.
pub fn render_citations_deep(
    engine: &Engine,
    req: &RenderCitationsRequest,
) -> Result<RenderCitationsResult, String> {
    let mode = req.resolve_mode.as_str();
    if !matches!(mode, "off" | "lockfile" | "update") {
        return Err(format!(
            "resolve_mode must be off, lockfile or update, got {mode:?}"
        ));
    }
    if mode == "update" && !req.network_confirmed {
        return Err(
            "citation lockfile update requires explicit network confirmation; \
             refusing to contact any service"
                .to_string(),
        );
    }
    let input = security::absolutize_input(Path::new(&req.input_path))?;
    let mut bibs: Vec<std::path::PathBuf> = Vec::new();
    for bib in &req.bib_paths {
        bibs.push(security::absolutize_input(Path::new(bib))?);
    }
    if bibs.len() > 16 {
        return Err("at most 16 bibliography files are allowed; refusing".to_string());
    }
    let csl = match &req.csl_path {
        Some(c) => Some(security::absolutize_input(Path::new(c))?),
        None => None,
    };
    let output = security::absolutize_output(&input, Path::new(&req.output_path))?;

    let lockfile: Option<std::path::PathBuf> = match (mode, &req.lockfile_path) {
        ("off", _) => None,
        (_, Some(path)) => {
            let raw = Path::new(path);
            if !raw.is_absolute() {
                return Err("citations lockfile path must be absolute; refusing".to_string());
            }
            if raw
                .extension()
                .is_none_or(|e| !e.eq_ignore_ascii_case("json"))
            {
                return Err("citations lockfile must be a .json file; refusing".to_string());
            }
            // The engine writes the lockfile atomically and refuses
            // symlinks; refuse here too, before any spawn, so the
            // error is ours and early. Same for aliasing the input,
            // output or a bibliography — an update must never
            // overwrite the document it renders.
            if let Ok(meta) = std::fs::symlink_metadata(raw)
                && meta.file_type().is_symlink()
            {
                return Err(format!(
                    "citations lockfile {} is a symlink; refusing",
                    raw.display()
                ));
            }
            let parent = raw
                .parent()
                .ok_or("citations lockfile has no parent directory")?;
            let parent = security::absolutize_dir(parent, false)?;
            let resolved = parent.join(
                raw.file_name()
                    .ok_or("citations lockfile has no file name")?,
            );
            if resolved == input || resolved == output || bibs.contains(&resolved) {
                return Err(
                    "citations lockfile must not be the input, output or a bibliography file; refusing"
                        .to_string(),
                );
            }
            if mode == "lockfile" && !resolved.exists() {
                return Err(format!(
                    "citations lockfile {} does not exist yet; run an update first or choose another file",
                    resolved.display()
                ));
            }
            Some(resolved)
        }
        (_, None) => {
            return Err(format!(
                "resolve_mode {mode} requires a citations lockfile path"
            ));
        }
    };

    let mut argv: Vec<String> = vec![input.display().to_string(), "--citeproc".to_string()];
    for bib in &bibs {
        argv.push("--bibliography".to_string());
        argv.push(bib.display().to_string());
    }
    if let Some(c) = &csl {
        argv.push("--csl".to_string());
        argv.push(c.display().to_string());
    }
    argv.extend(citation_resource_path_args(
        bibs.iter().map(|b| b.as_path()),
        csl.as_deref(),
    ));
    if let Some(lock) = &lockfile {
        argv.push(format!("--resolve-citations={mode}"));
        argv.push(format!("--citations-lockfile={}", lock.display()));
    }
    argv.push("-t".to_string());
    argv.push(req.to_format.clone());
    argv.push("-o".to_string());
    argv.push(output.display().to_string());

    let (policy, timeout) = if mode == "update" {
        (NetworkPolicy::ConsentedCitationUpdate, JOB_TIMEOUT)
    } else {
        (NetworkPolicy::ForceOffline, QUICK_TIMEOUT)
    };
    match engine.run_with_policy(&argv, timeout, policy) {
        Ok(out) if out.status.success() => {
            crate::latex_guard::guard_latex_output(&input, &output, &req.to_format);
            Ok(RenderCitationsResult {
            output_path: output.display().to_string(),
            supported_by_engine: true,
            engine_note: match mode {
                "update" => "rendered by weavon --citeproc; missing identifiers were fetched and written to the citations lockfile".to_string(),
                "lockfile" => "rendered by weavon --citeproc with read-only lockfile resolution (offline)".to_string(),
                _ => "rendered by weavon --citeproc --bibliography (verified v0.3.2)".to_string(),
            },
                truncated_stdout: out.truncated_stdout,
                truncated_stderr: out.truncated_stderr,
            })
        }
        Ok(out) => {
            let detail = out.error_detail();
            if mode != "off" {
                Err(format!("engine citation render failed: {detail}"))
            } else {
                fallback_multi(&input, &bibs, &req.to_format, &output, &detail)
            }
        }
        Err(e) => {
            if mode != "off" {
                Err(e)
            } else {
                fallback_multi(&input, &bibs, &req.to_format, &output, &e)
            }
        }
    }
}

fn fallback_multi(
    input: &Path,
    bibs: &[std::path::PathBuf],
    to_format: &str,
    output: &Path,
    engine_error: &str,
) -> Result<RenderCitationsResult, String> {
    if to_format != "markdown" && to_format != "md" {
        return Err(format!(
            "engine citation render failed: {engine_error}; core-side fallback only supports markdown output"
        ));
    }
    let markdown = std::fs::read_to_string(input)
        .map_err(|e| format!("cannot read {}: {e}", input.display()))?;
    let mut bib_text = String::new();
    for bib in bibs {
        bib_text.push_str(
            &std::fs::read_to_string(bib)
                .map_err(|e| format!("cannot read {}: {e}", bib.display()))?,
        );
        bib_text.push('\n');
    }
    let rendered = render_citations_fallback(&markdown, &bib_text);
    std::fs::write(output, &rendered)
        .map_err(|e| format!("cannot write {}: {e}", output.display()))?;
    Ok(RenderCitationsResult {
        output_path: output.display().to_string(),
        supported_by_engine: false,
        truncated_stdout: false,
        truncated_stderr: false,
        engine_note: format!(
            "engine render failed ({engine_error}); fell back to core-side rendering"
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_BIB: &str = r#"@book{doe2024,
  author = {Doe, Jane},
  title = {A Test Book},
  year = {2024},
  publisher = {Test Press}
}
@article{smith2020,
  author = {Smith, John},
  title = {Another Paper},
  year = {2020}
}
% @misc{commented, this is a comment}
"#;

    #[test]
    fn parses_bib_keys_in_order_with_titles() {
        let keys = parse_bib_keys(SAMPLE_BIB);
        assert_eq!(keys.len(), 2);
        assert_eq!(keys[0].key, "doe2024");
        assert_eq!(keys[0].entry_type, "book");
        assert_eq!(keys[0].title.as_deref(), Some("A Test Book"));
        assert_eq!(keys[1].key, "smith2020");
    }

    #[test]
    fn insert_appends_to_line_or_end_and_dedupes() {
        let (out, inserted) = insert_citation_text("# Title\n\nSome text.\n", "doe2024", Some(3));
        assert!(inserted);
        assert!(out.contains("Some text. [@doe2024]"));
        let (out2, inserted2) = insert_citation_text(&out, "doe2024", None);
        assert!(!inserted2);
        assert_eq!(out2, out);
        let (out3, _) = insert_citation_text("# T\n", "smith2020", None);
        assert!(out3.contains("[@smith2020]"));
    }

    #[test]
    fn fallback_render_replaces_keys_and_appends_references() {
        let md = "See [@doe2024] and [@smith2020].\n";
        let rendered = render_citations_fallback(md, SAMPLE_BIB);
        assert!(rendered.contains("(Doe 2024)"));
        assert!(rendered.contains("(Smith 2020)"));
        assert!(rendered.contains("## References"));
        assert!(rendered.contains("A Test Book"));
    }
    #[test]
    fn document_keys_cover_brackets_bare_and_external() {
        let md = "See [@doe2024] and [@smith2020; -@lee2019], plus @doe2024 again.\n\
                  External [@doi:10.1000/xyz123] and [@arxiv:2401.01234].\n\
                  Mail me at name@example.com, not a citation. End [@pmid:12345].";
        let keys = parse_document_citation_keys(md);
        assert_eq!(
            keys,
            vec![
                "doe2024",
                "smith2020",
                "lee2019",
                "doi:10.1000/xyz123",
                "arxiv:2401.01234",
                "pmid:12345"
            ]
        );
    }

    #[test]
    fn external_parts_maps_each_kind_to_its_service() {
        assert_eq!(
            external_parts("doi:10.1/abc"),
            Some(("doi", "10.1/abc".to_string(), "api.crossref.org"))
        );
        assert_eq!(
            external_parts("ISBN:978-3-16-148410-0").map(|(k, _, h)| (k, h)),
            Some(("isbn", "openlibrary.org"))
        );
        assert_eq!(external_parts("doe2024"), None);
        assert_eq!(external_parts("doi:"), None);
    }

    #[test]
    fn lockfile_parse_extracts_display_fields_and_rejects_bad_shapes() {
        let text = r#"{"entries":{"doi:10.1000/xyz123":{"id":"doi:10.1000/xyz123","type":"article-journal","title":"Locked Paper","author":[{"family":"Locke","given":"Ann"}],"issued":{"date-parts":[[2023]]}}},"version":1}"#;
        let lock = parse_lockfile_text(Path::new("/tmp/lock.json"), text).unwrap();
        assert!(lock.exists);
        assert_eq!(lock.entries.len(), 1);
        let e = &lock.entries[0];
        assert_eq!(e.kind.as_deref(), Some("doi"));
        assert_eq!(e.title.as_deref(), Some("Locked Paper"));
        assert_eq!(e.author.as_deref(), Some("Locke, Ann"));
        assert_eq!(e.year.as_deref(), Some("2023"));
        assert!(parse_lockfile_text(Path::new("/tmp/l.json"), "not json").is_err());
        assert!(
            parse_lockfile_text(Path::new("/tmp/l.json"), r#"{"entries":{},"version":2}"#).is_err()
        );
        assert!(parse_lockfile_text(Path::new("/tmp/l.json"), r#"{"version":1}"#).is_err());
    }

    #[test]
    fn check_reports_missing_duplicate_unused_and_external() {
        let dir = std::env::temp_dir().join(format!("weavon-cite-check-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let doc = dir.join("doc.md");
        let bib_a = dir.join("a.bib");
        let bib_b = dir.join("b.bib");
        std::fs::write(&doc, "A [@doe2024] B [@ghost] C [@doi:10.1/x].\n").unwrap();
        std::fs::write(&bib_a, SAMPLE_BIB).unwrap();
        std::fs::write(
            &bib_b,
            "@book{doe2024, title={Duplicate}}\n@misc{unused1, title={U}}\n",
        )
        .unwrap();
        let check = check_citations(&doc, &[bib_a.clone(), bib_b.clone()], None).unwrap();
        assert_eq!(check.missing_keys, vec!["ghost"]);
        assert_eq!(check.duplicate_keys, vec!["doe2024"]);
        assert!(check.unused_keys.contains(&"smith2020".to_string()));
        assert!(check.unused_keys.contains(&"unused1".to_string()));
        assert_eq!(check.external.len(), 1);
        assert_eq!(check.external[0].service_host, "api.crossref.org");
        assert!(!check.external[0].in_lockfile);
        // Update plan: the DOI is exactly what would be fetched.
        let plan = citation_update_plan(&doc, &dir.join("lock.json")).unwrap();
        assert!(!plan.lockfile_exists);
        assert_eq!(plan.to_fetch.len(), 1);
        assert!(plan.already_locked.is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn resource_path_args_cover_bib_and_csl_folders_deduped() {
        // v0.3.2 containment: bibliography/CSL outside the project
        // need their folders named via --resource-path.
        let refs = std::env::temp_dir().join("refs");
        let styles = std::env::temp_dir().join("styles");
        let bib = refs.join("a.bib");
        let bib2 = refs.join("b.bib");
        let csl = styles.join("apa.csl");
        assert_eq!(
            citation_resource_path_args([bib.as_path(), bib2.as_path()], Some(csl.as_path())),
            vec![
                format!("--resource-path={}", refs.display()),
                format!("--resource-path={}", styles.display())
            ]
        );
        assert!(citation_resource_path_args([] as [&Path; 0], None).is_empty());
    }

    #[test]
    fn update_refuses_without_network_confirmation_before_spawn() {
        let engine = Engine::from_path(std::path::PathBuf::from("/nonexistent/weavon"));
        let req = RenderCitationsRequest {
            input_path: "/tmp/doc.md".to_string(),
            bib_paths: vec![],
            csl_path: None,
            lockfile_path: Some("/tmp/lock.json".to_string()),
            resolve_mode: "update".to_string(),
            network_confirmed: false,
            to_format: "html".to_string(),
            output_path: "/tmp/out.html".to_string(),
        };
        let err = render_citations_deep(&engine, &req).unwrap_err();
        assert!(err.contains("explicit network confirmation"), "{err}");
    }
}
