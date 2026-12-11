//! Project build + `weavon.yaml` profiles (item 10).
//!
//! Trust model (the whole point of this module):
//! - The config file is parsed by THIS app for display — profiles,
//!   targets, chapters and, crucially, the dangerous keys — before
//!   the user grants anything. The engine is never run on an
//!   untrusted config, and `--print-config` is not used as the UI
//!   source (upstream it omits css/template/citeproc keys).
//! - Without recorded trust, the only build is a plain batch over
//!   explicit inputs with `--no-config` hardening, exactly as
//!   before this item.
//! - Book (multi-target) and profile builds require trust recorded
//!   for the config's exact SHA-256. Editing the file invalidates
//!   the grant (`changed`) until the user re-confirms with the new
//!   dangerous keys in front of them. Only then may argv carry
//!   `--trust-config` (config discovered in the project folder,
//!   child cwd pinned there) or `--config=<abs>` (a picked YAML
//!   file — upstream, `--config` IS full trust, no separate flag).
//! - [`TrustedConfig`] is the capability token: its fields are
//!   crate-private and the only constructor re-reads + re-hashes
//!   the file and compares against the registry, so no caller can
//!   fabricate a trusted argv.
//!
//! Engine facts verified live against the pinned v0.3.0 binary
//! (2026-12-10): book mode `--target pdf,epub,docx,html` writes
//! `book.pdf`/`book.epub`/`book.docx`/`index.html`+`search.json`;
//! a discovered config with dangerous keys refuses the build
//! (exit 6, hint to rerun with `--trust-config`); `--config PATH`
//! applies those keys with no `--trust-config`; `--data-dir` is
//! accepted in batch/profile mode but REJECTED in book mode
//! (exit 6, unknown option) — so the Arabic font pack cannot be
//! injected into book PDFs and the spawn gate must not append it
//! there; `--sandbox`/`--no-config` make book mode see no chapters
//! (exit 6); `--diagnostics=json` prints one summary JSON object
//! on stdout (`mode`/`succeeded`/`total`/`failed`/`elapsed_ms`/
//! `cache_enabled`/`cache{hits,misses}`); the persistent cache
//! defaults to `.weavon-cache` beside the project.

use crate::db::Database;
use crate::models::{
    DangerousKey, ProjectBuildRequest, ProjectBuildResult, ProjectInfo, ProjectProfile,
};
use crate::security;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Engine config size limit (4 MiB); larger files are refused here
/// with the same bound instead of being half-parsed for display.
const MAX_CONFIG_BYTES: u64 = 4 * 1024 * 1024;
/// Raw config text shown in the UI (display only).
const MAX_CONFIG_TEXT_CHARS: usize = 64_000;
/// Output files listed in a build result.
const MAX_OUTPUT_LIST: usize = 200;
/// Settings key holding the trust registry (path → SHA-256 hex).
const TRUST_SETTING_KEY: &str = "project_trust_v1";
/// Settings key holding the last inspected hash per config path
/// (path → SHA-256 hex): a trust grant binds to the bytes the user
/// actually reviewed, never to whatever is on disk at grant time
/// (CORE-5).
const INSPECTED_SETTING_KEY: &str = "project_inspected_v1";

/// Keys that make a config dangerous under trust: they run code
/// (filters), read/write arbitrary paths, or inject content.
/// Mirrors the engine's untrusted-config blocklist (verified:
/// `filters` is reported as `lua-filters` skipped + build refused).
pub const DANGEROUS_KEYS: &[&str] = &[
    "filters",
    "lua-filters",
    "output-file",
    "output",
    "output-dir",
    "reference-doc",
    "csl",
    "bibliography",
    "template",
    "css",
    "include-in-header",
    "include-before-body",
    "include-after-body",
    "header-includes",
    "syntax-definitions",
    "pdf-engine",
    "x_include",
    "x_charts",
    // CORE-5: every other file-reading / file-writing / network
    // key the engine honours (resource-path verified live: accepted
    // silently and honoured).
    "resource-path",
    "extract-media",
    "data-dir",
    "cover-image",
    "epub-cover-image",
    "epub-metadata",
    "epub-embed-font",
    "request-header",
    "no-check-certificate",
    "mathjax",
    "katex",
    "webtex",
    "gladtex",
    "abbreviations",
    "x_diagrams",
    "x_crossref",
];

/// Top-level keys this app recognizes for the unknown-key warning.
/// The engine warns on unknown keys and rejects `compat` outright;
/// anything outside this set is surfaced, never silently dropped.
const KNOWN_KEYS: &[&str] = &[
    "title",
    "subtitle",
    "author",
    "date",
    "lang",
    "dir",
    "chapters",
    "targets",
    "profiles",
    "from",
    "to",
    "standalone",
    "toc",
    "table-of-contents",
    "toc-depth",
    "number-sections",
    "metadata",
    "variables",
    "variable",
    "citeproc",
    "resource-path",
    "extract-media",
    "self-contained",
    "embed-resources",
    "wrap",
    "eol",
    "dpi",
    "highlight-style",
    "mathjax",
    "katex",
    "mathml",
    "webtex",
    "pdf-preset",
    "pdf-standard",
    "pdf-watermark",
    "pdf-bates",
    "mainfont",
    "sansfont",
    "monofont",
    "fontsize",
    "geometry",
    "papersize",
    "documentclass",
    "classoption",
    "indent",
    "linestretch",
    "colorlinks",
    "linkcolor",
    "urlcolor",
    "toccolor",
    "abstract",
    "keywords",
    "rights",
    "publisher",
    "identifier",
    "cover-image",
    "epub-cover-image",
    "epub-metadata",
    "epub-embed-font",
    "split-level",
    "chunk-template",
    "reference-location",
    "fig-prefix",
    "tbl-prefix",
    "sec-prefix",
    "eqn-prefix",
    "data-dir",
    // `defaults:` is NOT known: the engine warns unknown-key on it
    // (verified live, CORE-5), so it must surface as unknown here.
    "fail-if-warnings",
    "verbosity",
    "trace",
    "dump-args",
    "ignore-args",
    "shift-heading-level-by",
    "top-level-division",
    "file-scope",
    "preserve-tabs",
    "tab-stop",
    "strip-comments",
    "no-highlight",
    "listings",
    "incremental",
    "slide-level",
    "section-divs",
    "html-q-tags",
    "ascii",
    "reference-links",
    "atx-headers",
    "markdown-headings",
    "default-image-extension",
    "abbreviations",
    "indented-code-classes",
    "request-header",
    "no-check-certificate",
    "ipynb-output",
    "cite-method",
    "natbib",
    "biblatex",
    "math-method",
    "gladtex",
    "track-changes",
    "css",
    "template",
    "reference-doc",
    "csl",
    "bibliography",
    "filters",
    "lua-filters",
    "include-in-header",
    "include-before-body",
    "include-after-body",
    "header-includes",
    "syntax-definitions",
    "pdf-engine",
    "output-file",
    "output",
    "output-dir",
    "x_include",
    "x_charts",
    "x_diagrams",
    "x_crossref",
    "x_alerts",
    "x_callouts",
];

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

// ---------------------------------------------------------------------------
// Trust registry
// ---------------------------------------------------------------------------

fn load_registry(db: &Database) -> BTreeMap<String, String> {
    db.get_setting_value(TRUST_SETTING_KEY)
        .ok()
        .flatten()
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default()
}

fn save_registry(db: &Database, registry: &BTreeMap<String, String>) -> Result<(), String> {
    let json = serde_json::to_string(registry).map_err(|e| format!("serialize trust: {e}"))?;
    db.set_setting_value(TRUST_SETTING_KEY, &json)
}

/// `untrusted` | `trusted` | `changed` for one config path+hash.
pub fn trust_state(db: &Database, config_path: &str, sha256: &str) -> String {
    match load_registry(db).get(config_path) {
        None => "untrusted".to_string(),
        Some(recorded) if recorded == sha256 => "trusted".to_string(),
        Some(_) => "changed".to_string(),
    }
}

fn load_inspected(db: &Database) -> BTreeMap<String, String> {
    db.get_setting_value(INSPECTED_SETTING_KEY)
        .ok()
        .flatten()
        .and_then(|json| serde_json::from_str(&json).ok())
        .unwrap_or_default()
}

fn record_inspected(db: &Database, config_path: &str, sha256: &str) {
    let mut inspected = load_inspected(db);
    inspected.insert(config_path.to_string(), sha256.to_string());
    // Bound the registry; the entry just recorded is kept.
    while inspected.len() > 64 {
        let Some(oldest) = inspected
            .keys()
            .find(|k| k.as_str() != config_path)
            .cloned()
        else {
            break;
        };
        inspected.remove(&oldest);
    }
    if let Ok(json) = serde_json::to_string(&inspected) {
        let _ = db.set_setting_value(INSPECTED_SETTING_KEY, &json);
    }
}

/// Grant or revoke trust. Granting binds to the exact bytes from
/// the most recent [`inspect_project`] of this path — the content
/// whose dangerous keys the user reviewed. If the file changed
/// since inspection (or was never inspected), the grant is
/// refused (CORE-5). Returns the fresh [`ProjectInfo`].
pub fn set_trust(db: &Database, config_path: &str, trusted: bool) -> Result<ProjectInfo, String> {
    let path = security::absolutize_input(Path::new(config_path))?;
    let mut registry = load_registry(db);
    if trusted {
        let bytes = read_config_bytes(&path)?;
        let sha = sha256_hex(&bytes);
        match load_inspected(db).get(&path.display().to_string()) {
            Some(reviewed) if *reviewed == sha => {}
            Some(_) => {
                return Err(
                    "weavon.yaml changed since it was reviewed; inspect it again and grant trust for the new content explicitly"
                        .to_string(),
                );
            }
            None => {
                return Err(
                    "inspect this project's weavon.yaml and review its dangerous keys before granting trust"
                        .to_string(),
                );
            }
        }
        registry.insert(path.display().to_string(), sha);
    } else {
        registry.remove(&path.display().to_string());
    }
    save_registry(db, &registry)?;
    let dir = path
        .parent()
        .map(|p| p.display().to_string())
        .unwrap_or_default();
    inspect_project(db, &path.display().to_string()).map(|mut info| {
        if info.project_dir.is_empty() {
            info.project_dir = dir;
        }
        info
    })
}

/// Capability token proving recorded trust for the config's
/// current bytes. Constructible only via [`verify_trusted`].
#[derive(Debug, Clone)]
pub struct TrustedConfig {
    pub(crate) config_path: PathBuf,
    pub(crate) project_dir: PathBuf,
    /// True when the file is `<project_dir>/weavon.yaml`, so the
    /// engine can discover it under `--trust-config` with the cwd
    /// pinned to the project; otherwise argv uses `--config=<abs>`
    /// (which upstream treats as full trust by itself).
    pub(crate) discovered_name: bool,
}

/// Re-read + re-hash the config and compare with the registry.
/// This is the ONLY gate between a build request and a trusted
/// argv; it runs at submit time, not just when the page loaded.
pub fn verify_trusted(db: &Database, config_path: &str) -> Result<TrustedConfig, String> {
    let path = security::absolutize_input(Path::new(config_path))?;
    let bytes = read_config_bytes(&path)?;
    let sha = sha256_hex(&bytes);
    match trust_state(db, &path.display().to_string(), &sha).as_str() {
        "trusted" => Ok(TrustedConfig {
            discovered_name: path.file_name().is_some_and(|n| n == "weavon.yaml"),
            project_dir: path
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from(".")),
            config_path: path,
        }),
        "changed" => Err(
            "weavon.yaml changed since trust was granted; review its dangerous keys and grant trust again before building"
                .to_string(),
        ),
        _ => Err(
            "this project's weavon.yaml is not trusted yet; review its dangerous keys and grant trust explicitly, or run a plain batch build without the config"
                .to_string(),
        ),
    }
}

fn read_config_bytes(path: &Path) -> Result<Vec<u8>, String> {
    let meta =
        std::fs::metadata(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    if meta.len() > MAX_CONFIG_BYTES {
        return Err(format!(
            "{} is {} bytes; weavon.yaml is limited to 4 MiB",
            path.display(),
            meta.len()
        ));
    }
    std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

// ---------------------------------------------------------------------------
// Inspection (our own YAML-subset parse, display only)
// ---------------------------------------------------------------------------

/// Inspect a project folder (finds `weavon.yaml` in it or a parent,
/// mirroring engine discovery) or a picked YAML file directly.
pub fn inspect_project(db: &Database, path: &str) -> Result<ProjectInfo, String> {
    let given = Path::new(path);
    let (project_dir, config_path, in_parent) = if given.is_file() {
        let abs = security::absolutize_input(given)?;
        let dir = abs
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."));
        (dir, Some(abs), false)
    } else {
        let dir = security::absolutize_dir(given, false)?;
        let mut found: Option<(PathBuf, bool)> = None;
        let mut cursor: Option<&Path> = Some(&dir);
        let mut first = true;
        while let Some(current) = cursor {
            let candidate = current.join("weavon.yaml");
            if candidate.is_file() {
                found = Some((candidate, !first));
                break;
            }
            first = false;
            cursor = current.parent();
        }
        match found {
            Some((cfg, parent)) => (dir, Some(cfg), parent),
            None => (dir, None, false),
        }
    };

    let mut info = ProjectInfo {
        project_dir: project_dir.display().to_string(),
        config_path: None,
        config_in_parent: in_parent,
        title: None,
        chapters: Vec::new(),
        targets: Vec::new(),
        profiles: Vec::new(),
        dangerous_keys: Vec::new(),
        unknown_keys: Vec::new(),
        config_text: None,
        config_truncated: false,
        trust_state: "untrusted".to_string(),
        config_sha256: None,
        parse_warnings: Vec::new(),
    };
    let Some(config) = config_path else {
        return Ok(info);
    };
    let bytes = read_config_bytes(&config)?;
    let sha = sha256_hex(&bytes);
    record_inspected(db, &config.display().to_string(), &sha);
    info.trust_state = trust_state(db, &config.display().to_string(), &sha);
    info.config_sha256 = Some(sha);
    info.config_path = Some(config.display().to_string());

    let text = String::from_utf8_lossy(&bytes).into_owned();
    if text.chars().count() > MAX_CONFIG_TEXT_CHARS {
        info.config_text = Some(text.chars().take(MAX_CONFIG_TEXT_CHARS).collect());
        info.config_truncated = true;
    } else {
        info.config_text = Some(text.clone());
    }

    let (root, warnings) = parse_yaml_subset(&text);
    info.parse_warnings = warnings;
    if let Some(map) = root.as_map() {
        for (key, value) in map {
            match key.as_str() {
                "title" => info.title = value.as_scalar().map(str::to_string),
                "chapters" => info.chapters = scalar_list(value),
                "targets" => info.targets = target_names(value),
                "profiles" => info.profiles = profile_list(value),
                _ => {}
            }
            if !KNOWN_KEYS.contains(&key.as_str()) {
                info.unknown_keys.push(key.clone());
            }
        }
        info.dangerous_keys = collect_dangerous(map);
        if !info.parse_warnings.is_empty() {
            // The subset parser could not read everything: union in
            // the conservative line scan so a parse miss can never
            // hide a dangerous key from the trust prompt (CORE-5).
            for scanned in scan_dangerous_lines(&text) {
                if !info.dangerous_keys.iter().any(|d| d.key == scanned.key) {
                    info.dangerous_keys.push(scanned);
                }
            }
        }
    } else {
        info.parse_warnings
            .push("weavon.yaml top level is not a mapping; showing the raw file only".to_string());
        // Conservative fallback: line-scan for dangerous keys so a
        // parse miss can never hide one from the trust prompt.
        info.dangerous_keys = scan_dangerous_lines(&text);
    }
    Ok(info)
}

fn scalar_list(node: &Yaml) -> Vec<String> {
    match node {
        Yaml::List(items) => items
            .iter()
            .filter_map(|item| match item {
                Yaml::Scalar(s) => Some(s.clone()),
                Yaml::Map(pairs) => pairs
                    .iter()
                    .find(|(k, _)| k == "file" || k == "path" || k == "chapter")
                    .and_then(|(_, v)| v.as_scalar().map(str::to_string)),
                _ => None,
            })
            .collect(),
        Yaml::Scalar(s) => vec![s.clone()],
        _ => Vec::new(),
    }
}

fn target_names(node: &Yaml) -> Vec<String> {
    match node {
        // `targets: { pdf: {...}, epub: {...} }` (verified shape).
        Yaml::Map(pairs) => pairs.iter().map(|(k, _)| k.clone()).collect(),
        // `targets: [pdf, epub]` or a list of `{format: pdf}`.
        Yaml::List(items) => items
            .iter()
            .filter_map(|item| match item {
                Yaml::Scalar(s) => Some(s.clone()),
                Yaml::Map(pairs) => pairs
                    .iter()
                    .find(|(k, _)| k == "format" || k == "to")
                    .and_then(|(_, v)| v.as_scalar().map(str::to_string)),
                _ => None,
            })
            .collect(),
        Yaml::Scalar(s) => vec![s.clone()],
        Yaml::Null => Vec::new(),
    }
}

fn profile_list(node: &Yaml) -> Vec<ProjectProfile> {
    let Some(pairs) = node.as_map() else {
        return Vec::new();
    };
    pairs
        .iter()
        .map(|(name, value)| {
            let keys: Vec<String> = value
                .as_map()
                .map(|m| m.iter().map(|(k, _)| k.clone()).collect())
                .unwrap_or_default();
            let dangerous_keys = value
                .as_map()
                .map(|pairs| {
                    collect_dangerous(pairs)
                        .into_iter()
                        .map(|d| d.key)
                        .collect()
                })
                .unwrap_or_default();
            ProjectProfile {
                name: name.clone(),
                keys,
                dangerous_keys,
            }
        })
        .collect()
}

/// Every dangerous key anywhere in the parsed tree (CORE-5):
/// top level, profiles/targets in map OR list form, `metadata:`,
/// `variables:`, and any deeper nesting. A merge key (`<<`) is
/// itself flagged: it can pull a whole anchored mapping (filters
/// included) into a profile without naming the keys there.
fn collect_dangerous(root: &[(String, Yaml)]) -> Vec<DangerousKey> {
    fn walk_pairs(pairs: &[(String, Yaml)], scope: &str, out: &mut Vec<DangerousKey>) {
        for (key, value) in pairs {
            if key == "<<" {
                out.push(DangerousKey {
                    key: "<< (merge key)".to_string(),
                    scope: scope.to_string(),
                    value_preview: preview_value(value),
                });
            } else if DANGEROUS_KEYS.contains(&key.as_str())
                // `pdf-engine: embedded` is the safe engine this app
                // itself pins; only other values are dangerous.
                && !(key == "pdf-engine" && value.as_scalar() == Some("embedded"))
            {
                out.push(DangerousKey {
                    key: key.clone(),
                    scope: scope.to_string(),
                    value_preview: preview_value(value),
                });
            }
            walk_value(key, value, scope, out);
        }
    }
    fn walk_value(key: &str, value: &Yaml, scope: &str, out: &mut Vec<DangerousKey>) {
        match value {
            Yaml::Map(pairs) => {
                if matches!(key, "profiles" | "targets") {
                    let kind = if key == "profiles" {
                        "profile"
                    } else {
                        "target"
                    };
                    for (name, sub) in pairs {
                        if let Some(sub_pairs) = sub.as_map() {
                            walk_pairs(sub_pairs, &format!("{kind}:{name}"), out);
                        } else {
                            walk_value(name, sub, &format!("{kind}:{name}"), out);
                        }
                    }
                } else {
                    let child = if scope == "top-level" {
                        format!("top-level {key}")
                    } else {
                        format!("{scope} {key}")
                    };
                    walk_pairs(pairs, &child, out);
                }
            }
            Yaml::List(items) => {
                // List-form targets/profiles: each item is a mapping
                // of options directly (`targets: [{css: x}]`).
                let item_scope = match key {
                    "targets" => "target".to_string(),
                    "profiles" => "profile".to_string(),
                    _ => scope.to_string(),
                };
                for item in items {
                    match item.as_map() {
                        Some(pairs) => walk_pairs(pairs, &item_scope, out),
                        None => walk_value(key, item, scope, out),
                    }
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk_pairs(root, "top-level", &mut out);
    out.dedup_by(|a, b| a.key == b.key && a.scope == b.scope && a.value_preview == b.value_preview);
    out
}

fn scan_dangerous_lines(text: &str) -> Vec<DangerousKey> {
    let mut out: Vec<DangerousKey> = Vec::new();
    for line in text.lines() {
        // Flow collections and list items hide keys mid-line:
        // `{draft: {filters: [x]}}`, `- filters: [x]`.
        for segment in line.split([',', '{', '}']) {
            let segment = segment.trim().trim_start_matches("- ").trim();
            // Explicit key alone on its line (`? filters`).
            if let Some(explicit) = segment.strip_prefix("? ") {
                let key = normalize_key(explicit.trim());
                if DANGEROUS_KEYS.contains(&key.as_str())
                    && !out.iter().any(|d: &DangerousKey| d.key == key)
                {
                    out.push(DangerousKey {
                        key,
                        scope: "file".to_string(),
                        value_preview: String::new(),
                    });
                }
                continue;
            }
            if let Some((key, rest)) = split_key(segment)
                && DANGEROUS_KEYS.contains(&key.as_str())
                && !out.iter().any(|d: &DangerousKey| d.key == key)
            {
                out.push(DangerousKey {
                    key,
                    scope: "file".to_string(),
                    value_preview: rest.trim().chars().take(120).collect(),
                });
            }
        }
    }
    out
}

fn preview_value(node: &Yaml) -> String {
    let raw = match node {
        Yaml::Scalar(s) => s.clone(),
        Yaml::List(items) => items
            .iter()
            .filter_map(|i| i.as_scalar().map(str::to_string))
            .collect::<Vec<_>>()
            .join(", "),
        Yaml::Map(pairs) => pairs
            .iter()
            .map(|(k, _)| k.clone())
            .collect::<Vec<_>>()
            .join(", "),
        Yaml::Null => String::new(),
    };
    raw.chars().take(160).collect()
}

// ---------------------------------------------------------------------------
// YAML subset parser (display only — the engine stays authoritative)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Yaml {
    Null,
    Scalar(String),
    List(Vec<Yaml>),
    Map(Vec<(String, Yaml)>),
}

impl Yaml {
    fn as_map(&self) -> Option<&[(String, Yaml)]> {
        match self {
            Yaml::Map(pairs) => Some(pairs),
            _ => None,
        }
    }
    fn as_scalar(&self) -> Option<&str> {
        match self {
            Yaml::Scalar(s) => Some(s),
            _ => None,
        }
    }
}

struct Line {
    indent: usize,
    text: String,
}

/// Parse the block-mapping/list subset real `weavon.yaml` files use.
/// Anything outside the subset degrades to a warning + raw display,
/// never to a wrong trust decision: dangerous keys are additionally
/// line-scanned when the top level does not parse as a mapping.
fn parse_yaml_subset(text: &str) -> (Yaml, Vec<String>) {
    let mut warnings = Vec::new();
    let mut lines: Vec<Line> = Vec::new();
    for raw in text.lines() {
        if raw.contains('\t') {
            warnings.push("tab indentation found; YAML forbids tabs".to_string());
        }
        let stripped = strip_comment(raw);
        let trimmed = stripped.trim_end();
        if trimmed.trim().is_empty() || trimmed.trim() == "---" || trimmed.trim() == "..." {
            continue;
        }
        let indent = trimmed.len() - trimmed.trim_start_matches(' ').len();
        lines.push(Line {
            indent,
            text: trimmed.trim_start().to_string(),
        });
    }
    // Explicit keys (`? filters` with `: value` on the next line)
    // merge into one mapping entry (CORE-5).
    let mut merged: Vec<Line> = Vec::with_capacity(lines.len());
    let mut iter = lines.into_iter().peekable();
    while let Some(line) = iter.next() {
        if line.text.starts_with("? ") && iter.peek().is_some_and(|next| next.text.starts_with(':'))
        {
            let next = iter.next().unwrap();
            merged.push(Line {
                indent: line.indent,
                text: format!("{}{}", line.text, next.text),
            });
        } else {
            merged.push(line);
        }
    }
    let lines = merged;
    if lines.is_empty() {
        return (Yaml::Null, warnings);
    }
    let mut pos = 0usize;
    let node = parse_block(&lines, &mut pos, lines[0].indent, &mut warnings);
    if pos < lines.len() {
        warnings.push(format!(
            "could not parse {} line(s) of weavon.yaml for display; the raw file below is complete",
            lines.len() - pos
        ));
    }
    (node, warnings)
}

fn strip_comment(line: &str) -> String {
    let mut in_single = false;
    let mut in_double = false;
    let bytes = line.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'\'' if !in_double => in_single = !in_single,
            b'"' if !in_single => in_double = !in_double,
            b'#' if !in_single && !in_double && (i == 0 || bytes[i - 1] == b' ') => {
                return line[..i].to_string();
            }
            _ => {}
        }
    }
    line.to_string()
}

fn parse_block(lines: &[Line], pos: &mut usize, indent: usize, warnings: &mut Vec<String>) -> Yaml {
    if *pos >= lines.len() || lines[*pos].indent < indent {
        return Yaml::Null;
    }
    if lines[*pos].text.starts_with("- ") || lines[*pos].text == "-" {
        let mut items = Vec::new();
        while *pos < lines.len()
            && lines[*pos].indent == indent
            && (lines[*pos].text.starts_with("- ") || lines[*pos].text == "-")
        {
            let rest = lines[*pos].text.trim_start_matches('-').trim().to_string();
            if rest.is_empty() {
                *pos += 1;
                let child_indent = lines.get(*pos).map(|l| l.indent).unwrap_or(indent + 2);
                items.push(parse_block(lines, pos, child_indent, warnings));
            } else if split_key(&rest).is_some() {
                // `- key: value` opens a mapping whose virtual indent
                // is the column after "- ".
                let virtual_indent = indent + 2;
                let mut pairs = Vec::new();
                parse_map_entry(lines, pos, virtual_indent, &rest, &mut pairs, warnings);
                while *pos < lines.len()
                    && lines[*pos].indent == virtual_indent
                    && split_key(&lines[*pos].text).is_some()
                {
                    let entry = lines[*pos].text.clone();
                    parse_map_entry(lines, pos, virtual_indent, &entry, &mut pairs, warnings);
                }
                items.push(Yaml::Map(pairs));
            } else {
                items.push(parse_flow_or_scalar(&rest));
                *pos += 1;
            }
        }
        Yaml::List(items)
    } else if split_key(&lines[*pos].text).is_some() {
        let mut pairs = Vec::new();
        while *pos < lines.len()
            && lines[*pos].indent == indent
            && split_key(&lines[*pos].text).is_some()
        {
            let entry = lines[*pos].text.clone();
            parse_map_entry(lines, pos, indent, &entry, &mut pairs, warnings);
        }
        Yaml::Map(pairs)
    } else {
        let scalar = parse_flow_or_scalar(&lines[*pos].text);
        *pos += 1;
        scalar
    }
}

fn parse_map_entry(
    lines: &[Line],
    pos: &mut usize,
    indent: usize,
    entry: &str,
    pairs: &mut Vec<(String, Yaml)>,
    warnings: &mut Vec<String>,
) {
    let (key, value) = split_key(entry).expect("caller checked split_key");
    *pos += 1;
    let value = value.trim();
    // Anchor/tag prefix (`base: &b` + nested map, `x: !!str y`):
    // strip it; an anchor alone means the value is the nested
    // block below (CORE-5 anchor/merge hiding).
    let value = if value.starts_with(['&', '!']) {
        match value.split_once(char::is_whitespace) {
            Some((_, rest)) => rest.trim(),
            None => "",
        }
    } else {
        value
    };
    if value.is_empty() {
        // Nested block, or null when the next line is not deeper.
        if *pos < lines.len() && lines[*pos].indent > indent {
            let child_indent = lines[*pos].indent;
            let child = parse_block(lines, pos, child_indent, warnings);
            pairs.push((key, child));
        } else if *pos < lines.len()
            && lines[*pos].indent == indent
            && (lines[*pos].text.starts_with("- ") || lines[*pos].text == "-")
        {
            // YAML allows list items at the parent indent.
            let child = parse_block(lines, pos, indent, warnings);
            pairs.push((key, child));
        } else {
            pairs.push((key, Yaml::Null));
        }
    } else if value == "|" || value == ">" || value.starts_with("|-") || value.starts_with(">-") {
        // Block scalar: consume deeper-indented lines as text.
        let mut collected: Vec<String> = Vec::new();
        while *pos < lines.len() && lines[*pos].indent > indent {
            collected.push(lines[*pos].text.clone());
            *pos += 1;
        }
        pairs.push((key, Yaml::Scalar(collected.join("\n"))));
    } else {
        pairs.push((key, parse_flow_or_scalar(value)));
    }
}

/// Decode YAML double-quoted escapes (`\u0065`, `\x63`,
/// `\U00000065`, `\n`, …) — the engine decodes them, so
/// `"filt\u0065rs"` IS the `filters` key (CORE-5).
fn decode_yaml_escapes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('0') => out.push('\0'),
            Some(kind @ ('x' | 'u' | 'U')) => {
                let digits = match kind {
                    'x' => 2,
                    'u' => 4,
                    _ => 8,
                };
                let hex: String = chars.by_ref().take(digits).collect();
                match u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    Some(decoded) => out.push(decoded),
                    None => {
                        out.push('\\');
                        out.push(kind);
                        out.push_str(&hex);
                    }
                }
            }
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

/// Normalize a raw mapping key the way YAML would: strip an
/// explicit-key `?`, a tag (`!!str`, `!foo`), an anchor, and
/// decode quoted forms (double-quoted escapes, single-quote
/// doubling) so obfuscated dangerous keys compare equal to their
/// plain spelling (CORE-5).
fn normalize_key(raw: &str) -> String {
    let mut key = raw.trim();
    if let Some(rest) = key.strip_prefix('?') {
        key = rest.trim();
    }
    // Tag or anchor prefix before the key itself.
    if key.starts_with(['!', '&'])
        && let Some((_, rest)) = key.split_once(char::is_whitespace)
    {
        key = rest.trim();
    }
    if key.len() >= 2 && key.starts_with('"') && key.ends_with('"') {
        return decode_yaml_escapes(&key[1..key.len() - 1]);
    }
    if key.len() >= 2 && key.starts_with('\'') && key.ends_with('\'') {
        return key[1..key.len() - 1].replace("''", "'");
    }
    key.to_string()
}

/// Split `key: value` / `key:` at the first unquoted colon that is
/// followed by a space or end-of-line (so URLs stay intact).
fn split_key(text: &str) -> Option<(String, String)> {
    let bytes = text.as_bytes();
    let mut in_single = false;
    let mut in_double = false;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' if in_double => i += 1, // escaped char inside quotes
            b'\'' if !in_double => in_single = !in_single,
            b'"' if !in_single => in_double = !in_double,
            b':' if !in_single && !in_double && (i + 1 == bytes.len() || bytes[i + 1] == b' ') => {
                let raw_key = text[..i].trim();
                let key = normalize_key(raw_key);
                if key.is_empty() {
                    return None;
                }
                // A space in an unquoted, untagged key means prose,
                // not a mapping entry.
                if key.contains(' ') && !raw_key.starts_with(['"', '\'', '?', '!', '&']) {
                    return None;
                }
                return Some((key, text[i + 1..].to_string()));
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn parse_flow_or_scalar(text: &str) -> Yaml {
    let text = text.trim();
    if text.is_empty() || text == "~" || text == "null" {
        return Yaml::Null;
    }
    if let Some(inner) = text.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
        if inner.trim().is_empty() {
            return Yaml::List(Vec::new());
        }
        return Yaml::List(
            split_flow(inner)
                .iter()
                .map(|item| parse_flow_or_scalar(item))
                .collect(),
        );
    }
    if let Some(inner) = text.strip_prefix('{').and_then(|t| t.strip_suffix('}')) {
        if inner.trim().is_empty() {
            return Yaml::Map(Vec::new());
        }
        let pairs = split_flow(inner)
            .iter()
            .filter_map(|item| split_key(item).map(|(k, v)| (k, parse_flow_or_scalar(v.trim()))))
            .collect();
        return Yaml::Map(pairs);
    }
    Yaml::Scalar(unquote(text))
}

fn split_flow(inner: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut in_single = false;
    let mut in_double = false;
    let mut start = 0usize;
    for (i, ch) in inner.char_indices() {
        match ch {
            '\'' if !in_double => in_single = !in_single,
            '"' if !in_single => in_double = !in_double,
            '[' | '{' if !in_single && !in_double => depth += 1,
            ']' | '}' if !in_single && !in_double => depth -= 1,
            ',' if depth == 0 && !in_single && !in_double => {
                parts.push(inner[start..i].trim().to_string());
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(inner[start..].trim().to_string());
    parts
}

fn unquote(text: &str) -> String {
    let text = text.trim();
    if text.len() >= 2 && text.starts_with('"') && text.ends_with('"') {
        return decode_yaml_escapes(&text[1..text.len() - 1]);
    }
    if text.len() >= 2 && text.starts_with('\'') && text.ends_with('\'') {
        return text[1..text.len() - 1].replace("''", "'");
    }
    // Anchor/tag prefixes (`&a value`, `!!str value`) are display
    // noise; plain scalars keep their spaces (`title: My Book`).
    if text.starts_with(['&', '!'])
        && let Some((_, rest)) = text.split_once(char::is_whitespace)
    {
        return rest.trim().to_string();
    }
    text.to_string()
}

// ---------------------------------------------------------------------------
// Build preparation + result parsing
// ---------------------------------------------------------------------------

/// A validated project build ready to spawn: argv (pre-hardening),
/// the pinned child cwd, and the normalized request.
pub struct PreparedProjectBuild {
    pub argv: Vec<String>,
    pub cwd: PathBuf,
    pub req: ProjectBuildRequest,
}

/// Validate a build request and build its argv. Trust is verified
/// HERE (submit time) for book/profile modes; batch mode never
/// touches the config.
pub fn prepare_project_build(
    db: &Database,
    req: &ProjectBuildRequest,
) -> Result<PreparedProjectBuild, String> {
    let mut req = req.clone();
    let project_dir = security::absolutize_dir(Path::new(&req.project_dir), false)?;
    req.project_dir = project_dir.display().to_string();
    let output_dir = security::absolutize_dir(Path::new(&req.output_dir), true)?;
    req.output_dir = output_dir.display().to_string();

    if let Some(jobs) = req.jobs
        && !(1..=32).contains(&jobs)
    {
        return Err(format!("jobs must be 1–32, got {jobs}"));
    }
    match req.cache_mode.as_str() {
        "default" | "off" => req.cache_dir = None,
        "dir" => {
            let dir = req
                .cache_dir
                .as_deref()
                .ok_or("cache mode 'dir' needs a cache folder")?;
            req.cache_dir = Some(
                security::absolutize_dir(Path::new(dir), true)?
                    .display()
                    .to_string(),
            );
        }
        other => {
            return Err(format!(
                "unknown cache mode {other:?}: use default, off or dir"
            ));
        }
    }
    if let Some(format) = &req.to_format {
        security::validate_format_token(format)?;
    }
    if let Some(profile) = &req.profile {
        validate_profile_name(profile)?;
    }
    // Dedupe targets, keep order.
    let mut targets: Vec<String> = Vec::new();
    for target in &req.targets {
        security::validate_format_token(target)?;
        if !targets.contains(target) {
            targets.push(target.clone());
        }
    }
    req.targets = targets;

    let trusted = match req.mode.as_str() {
        "book" | "profile" => {
            let config = req
                .config_path
                .as_deref()
                .ok_or("book/profile builds need the project's weavon.yaml")?;
            Some(verify_trusted(db, config)?)
        }
        "batch" => None,
        other => {
            return Err(format!(
                "unknown build mode {other:?}: use book, profile or batch"
            ));
        }
    };

    match req.mode.as_str() {
        "book" => {
            if req.targets.is_empty() {
                return Err("book build needs at least one target (pdf, epub, docx, html…)".into());
            }
            if !req.inputs.is_empty() {
                return Err(
                    "book build takes its chapters from weavon.yaml; explicit inputs belong to batch/profile mode"
                        .into(),
                );
            }
            if req.to_format.is_some()
                || req.standalone
                || req.main_content
                || req.clean_markup
                || req.emit_llms_txt
            {
                return Err(
                    "output format/standalone/main-content/clean-markup/llms options cannot combine with book targets (engine exit 6); set them in weavon.yaml"
                        .into(),
                );
            }
        }
        "profile" => {
            if req.profile.is_none() {
                return Err("profile build needs a profile name".into());
            }
            if !req.targets.is_empty() {
                return Err(
                    "profile build converts explicit inputs; targets belong to book mode".into(),
                );
            }
        }
        _ => {
            if req.profile.is_some() || !req.targets.is_empty() {
                return Err(
                    "batch build runs without the config (--no-config); profiles and targets need a trusted project build"
                        .into(),
                );
            }
        }
    }
    if req.mode != "book" {
        if req.inputs.is_empty() {
            return Err("build needs at least one input file".into());
        }
        let mut inputs = Vec::new();
        for input in &req.inputs {
            inputs.push(
                security::absolutize_input(Path::new(input))?
                    .display()
                    .to_string(),
            );
        }
        req.inputs = inputs;
    }
    // Profile must exist when we can see the profile list; the
    // engine still has the final word (unknown profile = exit 6).
    if let (Some(profile), Some(config)) = (&req.profile, &req.config_path) {
        let info = inspect_project(db, config)?;
        if !info.profiles.is_empty() && !info.profiles.iter().any(|p| &p.name == profile) {
            return Err(format!(
                "unknown profile {profile:?}; weavon.yaml declares: {}",
                info.profiles
                    .iter()
                    .map(|p| p.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    }

    let argv = crate::argv::project_build_argv(&req, trusted.as_ref());
    security::validate_argv(&argv)?;
    // The child cwd is pinned to the project so `--trust-config`
    // discovery finds exactly the file the user trusted — never a
    // parent folder's config.
    let cwd = trusted
        .as_ref()
        .map(|t| t.project_dir.clone())
        .unwrap_or(project_dir);
    Ok(PreparedProjectBuild { argv, cwd, req })
}

/// Profile names: the engine accepts any YAML key; argv safety only
/// needs a bounded token that cannot reparse as a flag.
pub fn validate_profile_name(name: &str) -> Result<(), String> {
    if name.is_empty()
        || name.chars().count() > 64
        || name.starts_with('-')
        || name.chars().any(|c| c.is_control() || c == '=')
    {
        return Err(format!(
            "invalid profile name {name:?}: use 1–64 characters, no leading '-' or '='"
        ));
    }
    Ok(())
}

/// Parse the engine's `--diagnostics=json` summary line from build
/// stdout (other stdout lines, e.g. `[]` diagnostics, are skipped).
pub fn parse_build_summary(stdout: &str) -> Option<ProjectBuildResult> {
    for line in stdout.lines() {
        let line = line.trim();
        if !line.starts_with('{') {
            continue;
        }
        let Ok(value) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let Some(mode) = value.get("mode").and_then(|v| v.as_str()) else {
            continue;
        };
        if mode != "book" && mode != "batch" {
            continue;
        }
        let num = |key: &str| value.get(key).and_then(|v| v.as_u64()).unwrap_or(0);
        return Some(ProjectBuildResult {
            mode: mode.to_string(),
            succeeded: num("succeeded"),
            failed: num("failed"),
            total: num("total"),
            elapsed_ms: num("elapsed_ms"),
            output_dir: value
                .get("output_dir")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string(),
            cache_enabled: value
                .get("cache_enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            cache_hits: value
                .get("cache")
                .and_then(|c| c.get("hits"))
                .and_then(|v| v.as_u64()),
            cache_misses: value
                .get("cache")
                .and_then(|c| c.get("misses"))
                .and_then(|v| v.as_u64()),
            outputs: Vec::new(),
            outputs_truncated: false,
        });
    }
    None
}

/// List output files (relative, sorted, bounded) after a build.
pub fn list_outputs(output_dir: &Path) -> (Vec<String>, bool) {
    fn walk(dir: &Path, base: &Path, depth: usize, out: &mut Vec<String>) {
        if depth > 3 || out.len() > MAX_OUTPUT_LIST {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        paths.sort();
        for path in paths {
            if path.is_dir() {
                walk(&path, base, depth + 1, out);
            } else if let Ok(rel) = path.strip_prefix(base) {
                out.push(rel.display().to_string());
            }
            if out.len() > MAX_OUTPUT_LIST {
                return;
            }
        }
    }
    let mut out = Vec::new();
    walk(output_dir, output_dir, 0, &mut out);
    let truncated = out.len() > MAX_OUTPUT_LIST;
    out.truncate(MAX_OUTPUT_LIST);
    (out, truncated)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
title: My Book
author: Tester
chapters:
  - chapters/01.md
  - chapters/02.md
targets:
  pdf: {}
  epub:
    css: style.css
  docx: {}
  html: {}
filters:
  - ./evil.lua
output-dir: /tmp/escaped
profiles:
  draft:
    to: html
    standalone: true
  print:
    to: pdf
    template: print.tex
unknown-thing: 1
";

    fn temp_db() -> (tempfile::TempDir, Database) {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open_in_memory().unwrap();
        (dir, db)
    }

    fn write_project(dir: &Path, yaml: &str) -> PathBuf {
        std::fs::create_dir_all(dir.join("chapters")).unwrap();
        std::fs::write(dir.join("chapters/01.md"), "# One\n").unwrap();
        std::fs::write(dir.join("chapters/02.md"), "# Two\n").unwrap();
        let cfg = dir.join("weavon.yaml");
        std::fs::write(&cfg, yaml).unwrap();
        cfg
    }

    #[test]
    fn inspect_parses_profiles_targets_chapters_and_dangerous() {
        let (dir, db) = temp_db();
        write_project(dir.path(), SAMPLE);
        let info = inspect_project(&db, &dir.path().display().to_string()).unwrap();
        assert_eq!(info.title.as_deref(), Some("My Book"));
        assert_eq!(info.chapters, vec!["chapters/01.md", "chapters/02.md"]);
        assert_eq!(info.targets, vec!["pdf", "epub", "docx", "html"]);
        assert_eq!(info.profiles.len(), 2);
        assert_eq!(info.profiles[0].name, "draft");
        assert!(info.profiles[0].dangerous_keys.is_empty());
        assert_eq!(info.profiles[1].dangerous_keys, vec!["template"]);
        let dangerous: Vec<(&str, &str)> = info
            .dangerous_keys
            .iter()
            .map(|d| (d.key.as_str(), d.scope.as_str()))
            .collect();
        assert!(dangerous.contains(&("filters", "top-level")));
        assert!(dangerous.contains(&("output-dir", "top-level")));
        assert!(dangerous.contains(&("css", "target:epub")));
        assert!(dangerous.contains(&("template", "profile:print")));
        assert_eq!(info.unknown_keys, vec!["unknown-thing"]);
        assert_eq!(info.trust_state, "untrusted");
        assert!(!info.config_in_parent);
    }

    #[test]
    fn inspect_finds_parent_config_and_missing_config() {
        let (dir, db) = temp_db();
        write_project(dir.path(), SAMPLE);
        let sub = dir.path().join("chapters");
        let info = inspect_project(&db, &sub.display().to_string()).unwrap();
        assert!(info.config_in_parent);
        assert!(info.config_path.is_some());

        let (empty, db2) = temp_db();
        let info = inspect_project(&db2, &empty.path().display().to_string()).unwrap();
        assert!(info.config_path.is_none());
        assert!(info.profiles.is_empty());
    }

    #[test]
    fn trust_binds_to_content_and_change_revokes() {
        let (dir, db) = temp_db();
        let cfg = write_project(dir.path(), SAMPLE);
        let cfg_str = cfg.display().to_string();
        assert!(verify_trusted(&db, &cfg_str).is_err());
        inspect_project(&db, &cfg_str).unwrap();
        let info = set_trust(&db, &cfg_str, true).unwrap();
        assert_eq!(info.trust_state, "trusted");
        let token = verify_trusted(&db, &cfg_str).unwrap();
        assert!(token.discovered_name);
        // Editing the file flips trust to `changed` and blocks builds.
        std::fs::write(&cfg, format!("{SAMPLE}lua-filters: [x.lua]\n")).unwrap();
        let info = inspect_project(&db, &dir.path().display().to_string()).unwrap();
        assert_eq!(info.trust_state, "changed");
        assert!(verify_trusted(&db, &cfg_str).is_err());
        // Revoke clears the record entirely.
        let info = set_trust(&db, &cfg_str, false).unwrap();
        assert_eq!(info.trust_state, "untrusted");
    }

    #[test]
    fn book_build_requires_trust_then_builds_trusted_argv() {
        let (dir, db) = temp_db();
        let cfg = write_project(dir.path(), SAMPLE);
        let out = dir.path().join("dist");
        let req = ProjectBuildRequest {
            project_dir: dir.path().display().to_string(),
            config_path: Some(cfg.display().to_string()),
            mode: "book".into(),
            targets: vec!["pdf".into(), "epub".into(), "pdf".into()],
            output_dir: out.display().to_string(),
            ..Default::default()
        };
        assert!(prepare_project_build(&db, &req).is_err());
        inspect_project(&db, &cfg.display().to_string()).unwrap();
        set_trust(&db, &cfg.display().to_string(), true).unwrap();
        let prepared = prepare_project_build(&db, &req).unwrap();
        assert!(prepared.argv.contains(&"--trust-config".to_string()));
        assert!(prepared.argv.contains(&"--target=pdf,epub".to_string()));
        assert!(!prepared.argv.iter().any(|a| a == "--no-config"));
        // prepared.cwd has the Windows verbatim prefix stripped;
        // compare canonical forms (same directory, both sides).
        assert_eq!(
            prepared.cwd.canonicalize().unwrap(),
            dir.path().canonicalize().unwrap()
        );
    }

    #[test]
    fn batch_build_never_touches_config() {
        let (dir, db) = temp_db();
        write_project(dir.path(), SAMPLE);
        let req = ProjectBuildRequest {
            project_dir: dir.path().display().to_string(),
            mode: "batch".into(),
            inputs: vec![dir.path().join("chapters/01.md").display().to_string()],
            output_dir: dir.path().join("out").display().to_string(),
            to_format: Some("docx".into()),
            cache_mode: "off".into(),
            ..Default::default()
        };
        let prepared = prepare_project_build(&db, &req).unwrap();
        assert!(!prepared.argv.iter().any(|a| a.contains("trust")));
        assert!(!prepared.argv.iter().any(|a| a.starts_with("--config")));
        assert!(prepared.argv.contains(&"--no-cache".to_string()));
        // Hardening adds --no-config for this shape.
        let hardened = crate::argv::hardened(&prepared.argv, false);
        assert!(hardened.contains(&"--no-config".to_string()));
    }

    #[test]
    fn prepare_rejects_engine_invalid_combinations() {
        let (dir, db) = temp_db();
        let cfg = write_project(dir.path(), SAMPLE);
        inspect_project(&db, &cfg.display().to_string()).unwrap();
        set_trust(&db, &cfg.display().to_string(), true).unwrap();
        let base = ProjectBuildRequest {
            project_dir: dir.path().display().to_string(),
            config_path: Some(cfg.display().to_string()),
            output_dir: dir.path().join("dist").display().to_string(),
            ..Default::default()
        };
        // Book + -t (engine exit 6).
        let req = ProjectBuildRequest {
            mode: "book".into(),
            targets: vec!["pdf".into()],
            to_format: Some("docx".into()),
            ..base.clone()
        };
        assert!(prepare_project_build(&db, &req).is_err());
        // Book without targets.
        let req = ProjectBuildRequest {
            mode: "book".into(),
            ..base.clone()
        };
        assert!(prepare_project_build(&db, &req).is_err());
        // Unknown profile.
        let req = ProjectBuildRequest {
            mode: "profile".into(),
            profile: Some("nope".into()),
            inputs: vec![dir.path().join("chapters/01.md").display().to_string()],
            ..base.clone()
        };
        assert!(prepare_project_build(&db, &req).is_err());
        // Batch smuggling a profile.
        let req = ProjectBuildRequest {
            mode: "batch".into(),
            profile: Some("draft".into()),
            inputs: vec![dir.path().join("chapters/01.md").display().to_string()],
            ..base
        };
        assert!(prepare_project_build(&db, &req).is_err());
    }

    #[test]
    fn trust_review_catches_obfuscated_and_nested_dangerous_keys() {
        // CORE-5 confirmed bypasses.
        for (yaml, expected) in [
            ("\"filt\\u0065rs\": [evil.lua]\n", "filters"),
            (
                "base: &b\n  filters: [evil.lua]\nprofiles:\n  draft:\n    <<: *b\n",
                "filters",
            ),
            ("resource-path: [/etc]\n", "resource-path"),
            ("? filters\n: [evil.lua]\n", "filters"),
            ("!!str filters: [evil.lua]\n", "filters"),
            ("variables:\n  template: x.html\n", "template"),
            ("targets:\n  - css: style.css\n", "css"),
            ("extract-media: /tmp/media\n", "extract-media"),
            ("mathjax: https://example.com/m.js\n", "mathjax"),
        ] {
            let (dir, db) = temp_db();
            write_project(dir.path(), yaml);
            let info = inspect_project(&db, &dir.path().display().to_string()).unwrap();
            assert!(
                info.dangerous_keys.iter().any(|d| d.key == expected),
                "{yaml:?} must flag {expected}, got {:?}",
                info.dangerous_keys
            );
        }
        // Merge key itself is flagged.
        let (dir, db) = temp_db();
        write_project(
            dir.path(),
            "base: &b\n  to: html\nprofiles:\n  draft:\n    <<: *b\n",
        );
        let info = inspect_project(&db, &dir.path().display().to_string()).unwrap();
        assert!(
            info.dangerous_keys.iter().any(|d| d.key.contains("merge")),
            "{:?}",
            info.dangerous_keys
        );
        // `defaults:` surfaces as unknown (engine warns on it).
        let (dir, db) = temp_db();
        write_project(dir.path(), "defaults: x\n");
        let info = inspect_project(&db, &dir.path().display().to_string()).unwrap();
        assert_eq!(info.unknown_keys, vec!["defaults"]);
    }

    #[test]
    fn trust_grant_binds_to_reviewed_bytes() {
        // CORE-5: content changed between inspect and grant must
        // not be trusted unreviewed; grant without inspect refuses.
        let (dir, db) = temp_db();
        let cfg = write_project(dir.path(), "title: Safe\n");
        let cfg_str = cfg.display().to_string();
        assert!(set_trust(&db, &cfg_str, true).is_err(), "no inspection yet");
        inspect_project(&db, &cfg_str).unwrap();
        std::fs::write(&cfg, "title: Safe\nfilters: [evil.lua]\n").unwrap();
        let err = set_trust(&db, &cfg_str, true).unwrap_err();
        assert!(err.contains("changed since it was reviewed"), "{err}");
        // Re-inspecting the new content makes the grant possible.
        inspect_project(&db, &cfg_str).unwrap();
        assert_eq!(
            set_trust(&db, &cfg_str, true).unwrap().trust_state,
            "trusted"
        );
    }

    #[test]
    fn summary_parses_captured_engine_json() {
        // Captured live from engine v0.3.0 book + batch builds.
        let stdout = "[]\n{\"mode\":\"book\",\"succeeded\":4,\"total\":4,\"failed\":0,\"elapsed_ms\":42,\"output_dir\":\"out2\",\"cache_enabled\":true,\"cache\":{\"hits\":0,\"misses\":3,\"ast\":{\"hits\":0,\"misses\":2}}}\n";
        let summary = parse_build_summary(stdout).unwrap();
        assert_eq!(summary.mode, "book");
        assert_eq!((summary.succeeded, summary.total), (4, 4));
        assert_eq!(summary.cache_misses, Some(3));
        assert!(parse_build_summary("no json here").is_none());
        assert!(parse_build_summary("[{\"code\":\"W001\"}]").is_none());
    }

    #[test]
    fn yaml_subset_handles_flow_quotes_and_block_scalars() {
        let text = "title: \"A: B\"\ntargets: [pdf, epub]\nmetadata:\n  header-includes: |\n    \\usepackage{x}\nprofiles:\n  a: {to: html, css: a.css}\n";
        let (root, _) = parse_yaml_subset(text);
        let map = root.as_map().unwrap();
        assert_eq!(map[0].1.as_scalar(), Some("A: B"));
        assert_eq!(target_names(&map[1].1), vec!["pdf", "epub"]);
        let dangerous = collect_dangerous(map);
        assert!(dangerous.iter().any(|d| d.key == "header-includes"));
        assert!(
            dangerous
                .iter()
                .any(|d| d.key == "css" && d.scope == "profile:a")
        );
    }
}
