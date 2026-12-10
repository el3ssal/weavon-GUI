//! Publishing options + print preview + `llms.txt` generation.
//!
//! - [`list_publish_targets`]: targets derived from the engine's own
//!   format lists (never hard-coded): HTML, PDF (embedded engine), DOCX,
//!   EPUB, plus a print target. `engine_supported` is false for a format
//!   the binary does not list.
//! - `publish_export` (job-based, in `jobs.rs`): reuses the existing
//!   convert path with the target's format, so publishing adds no new
//!   engine invocation shape.
//! - [`print_preview_html`]: renders via the existing render path and
//!   wraps the HTML in a print stylesheet (`@media print`, page-break
//!   rules). The preview is labelled an approximation: real pagination
//!   depends on the browser/WebView print engine, not on this code.
//! - [`generate_llms_txt`]: app-native `llms.txt` from library content:
//!   one line per library item (`- [title](path): first meaningful
//!   line`). Also supports the engine's own `--emit-llms-txt` (a `build`
//!   flag) — but that flag belongs to `weavon build` over a project, so
//!   this generator is the library-level equivalent and says so.

use crate::capabilities::CapabilityRegistry;
use crate::db::Database;
use crate::engine::Engine;
use crate::jobs::ops::render_preview_html;
use crate::models::{LlmsTxtResult, PrintPreview, PublishTarget};
use crate::security;
use std::path::{Path, PathBuf};

/// Print CSS applied to the preview wrapper. Kept deliberately small:
/// the WebView owns real pagination.
pub const PRINT_CSS: &str = r"
@media print {
  body { font-family: serif; font-size: 12pt; line-height: 1.5; color: #000; background: #fff; }
  h1, h2, h3 { break-after: avoid; }
  p, li { orphans: 3; widows: 3; }
  pre, code { break-inside: avoid; }
  a { color: #000; text-decoration: underline; }
  img { max-width: 100%; }
}
@media screen {
  body { max-width: 70ch; margin: 2rem auto; padding: 0 1rem; }
}
";

/// Publish targets, with engine support derived from the runtime
/// capability registry.
pub fn list_publish_targets(registry: &CapabilityRegistry) -> Vec<PublishTarget> {
    let caps = registry.get().unwrap_or_default();
    let supports = |fmt: &str| caps.output_formats.iter().any(|f| f == fmt);
    vec![
        PublishTarget {
            id: "html".to_string(),
            label: "Web page (HTML)".to_string(),
            format: "html".to_string(),
            engine_supported: supports("html"),
        },
        PublishTarget {
            id: "pdf".to_string(),
            label: "PDF (embedded engine)".to_string(),
            format: "pdf".to_string(),
            engine_supported: supports("pdf"),
        },
        PublishTarget {
            id: "docx".to_string(),
            label: "Word (DOCX)".to_string(),
            format: "docx".to_string(),
            engine_supported: supports("docx"),
        },
        PublishTarget {
            id: "epub".to_string(),
            label: "EPUB".to_string(),
            format: "epub".to_string(),
            engine_supported: supports("epub"),
        },
        PublishTarget {
            id: "print".to_string(),
            label: "Print preview (HTML + print CSS)".to_string(),
            format: "html".to_string(),
            engine_supported: supports("html"),
        },
    ]
}

/// Resolve a target id to its output format (for `publish_export`).
pub fn target_format(target_id: &str) -> Result<&'static str, String> {
    match target_id {
        "html" | "print" => Ok("html"),
        "pdf" => Ok("pdf"),
        "docx" => Ok("docx"),
        "epub" => Ok("epub"),
        other => Err(format!("unknown publish target: {other}")),
    }
}

/// Render a document to HTML and wrap it with print CSS. The result is
/// an approximation of the printed page: pagination is decided by the
/// WebView/browser print engine, not by this function.
pub fn print_preview_html(
    engine: &Engine,
    input: &Path,
    from_format: &str,
) -> Result<PrintPreview, String> {
    security::validate_input_path(input)?;
    // Print preview keeps diagram/chart fences as code blocks;
    // rendering them is the Convert/Editor opt-in (item 14).
    let body = render_preview_html(engine, input, from_format, false, false)?.html;
    let html = format!(
        "<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\"><style>{PRINT_CSS}</style></head>\
         <body>\n<!-- Print preview: pagination is approximate; the WebView print engine decides page breaks. -->\n{body}\n</body></html>"
    );
    Ok(PrintPreview {
        html,
        source_path: input.display().to_string(),
    })
}

/// Generate an `llms.txt` from the library: one entry per library item
/// whose file can be read, using its first heading as the title and its
/// first non-empty body line as the description. Entries are sorted by
/// path for stable output.
pub fn generate_llms_txt(db: &Database, output: &Path) -> Result<LlmsTxtResult, String> {
    let output = output.to_path_buf();
    if let Some(parent) = output.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create output directory {}: {e}", parent.display()))?;
    }
    let items = db.list_library()?;
    let mut lines: Vec<String> = vec![
        "# llms.txt".to_string(),
        "".to_string(),
        "Generated by weavon-GUI from the document library.".to_string(),
        "".to_string(),
        "## Documents".to_string(),
        "".to_string(),
    ];
    let mut entries = 0usize;
    let mut sorted = items;
    sorted.sort_by(|a, b| a.path.cmp(&b.path));
    for item in &sorted {
        let text = match std::fs::read_to_string(&item.path) {
            Ok(t) => t,
            Err(_) => continue,
        };
        let mut title: Option<String> = None;
        let mut desc: Option<String> = None;
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            if title.is_none() {
                if let Some(t) = line.strip_prefix("# ") {
                    title = Some(t.trim().to_string());
                    continue;
                }
                title = Some(
                    PathBuf::from(&item.path)
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| item.path.clone()),
                );
            }
            if desc.is_none() && !line.starts_with('#') {
                desc = Some(line.to_string());
            }
            if title.is_some() && desc.is_some() {
                break;
            }
        }
        let title = title.unwrap_or_else(|| item.path.clone());
        let desc = desc.unwrap_or_default();
        if desc.is_empty() {
            lines.push(format!("- [{title}]({}):", item.path));
        } else {
            lines.push(format!("- [{title}]({}): {desc}", item.path));
        }
        entries += 1;
    }
    let content = lines.join("\n");
    std::fs::write(&output, &content)
        .map_err(|e| format!("cannot write {}: {e}", output.display()))?;
    Ok(LlmsTxtResult {
        output_path: output.display().to_string(),
        entries,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::LibraryItem;
    use crate::now_iso;

    #[test]
    fn target_format_mapping() {
        assert_eq!(target_format("pdf").unwrap(), "pdf");
        assert_eq!(target_format("print").unwrap(), "html");
        assert!(target_format("slides").is_err());
    }

    #[test]
    fn llms_txt_from_library() {
        let db = Database::open_in_memory().unwrap();
        let dir = std::env::temp_dir().join("weavon-gui-llms-test");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("notes.md");
        std::fs::write(&file, "# My Notes\n\nA short description.\nMore.\n").unwrap();
        db.add_library_item(&LibraryItem {
            id: "lib-1".to_string(),
            path: file.display().to_string(),
            added_at: now_iso(),
            collection_id: None,
            favorite: false,
            tags: Vec::new(),
        })
        .unwrap();
        let out = dir.join("llms.txt");
        let result = generate_llms_txt(&db, &out).unwrap();
        assert_eq!(result.entries, 1);
        let text = std::fs::read_to_string(&out).unwrap();
        assert!(text.contains("- [My Notes]"));
        assert!(text.contains("A short description."));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn print_css_has_print_media_block() {
        assert!(PRINT_CSS.contains("@media print"));
        assert!(PRINT_CSS.contains("break-after"));
    }
}
