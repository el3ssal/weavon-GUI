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
//! native `--resolve-citations=off|lockfile|update` flag also exists but
//! is NOT used here: it resolves citations against a lockfile, not a
//! `.bib`, and is out of scope for this round.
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
    argv.push("-t".to_string());
    argv.push(to_format.to_string());
    argv.push("-o".to_string());
    argv.push(output.display().to_string());
    match engine.run(&argv, QUICK_TIMEOUT) {
        Ok(out) if out.status.success() => Ok(RenderCitationsResult {
            output_path: output.display().to_string(),
            supported_by_engine: true,
            engine_note: "rendered by weavon --citeproc --bibliography (verified v0.3.0)"
                .to_string(),
            truncated_stdout: out.truncated_stdout,
            truncated_stderr: out.truncated_stderr,
        }),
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
}
