//! Built-in Weavon project templates (`weavon init --template NAME`).
//!
//! The six template names and descriptions are hard-coded here because
//! they come from the verified `weavon init --help` output of the pinned
//! engine (v0.2.0), run on 2026-12-06:
//!
//! ```text
//! Templates:
//!   paper     Academic paper with abstract, math, crossrefs and BibTeX refs
//!   resume    Clean single-page resume using the embedded PDF resume preset
//!   book      Multi-target book (PDF, EPUB, DOCX, HTML + search.json) with CSV data
//!   slides    Presentation slides with 2-column layout, diagram, math and notes
//!   invoice   Client invoice with a live CSV line-items table
//!   report    Executive report with callouts, tables and the report PDF preset
//! ```
//!
//! `scaffold_template` runs the real engine and lists the files it created.

use crate::engine::{Engine, QUICK_TIMEOUT};
use crate::jobs::last_lines;
use crate::models::{EngineTemplate, ScaffoldResult};
use crate::security;
use std::path::Path;

/// The six verified built-in templates, in `init --help` order.
pub fn list_engine_templates() -> Vec<EngineTemplate> {
    vec![
        EngineTemplate {
            name: "paper".to_string(),
            description: "Academic paper with abstract, math, crossrefs and BibTeX refs"
                .to_string(),
        },
        EngineTemplate {
            name: "resume".to_string(),
            description: "Clean single-page resume using the embedded PDF resume preset"
                .to_string(),
        },
        EngineTemplate {
            name: "book".to_string(),
            description: "Multi-target book (PDF, EPUB, DOCX, HTML + search.json) with CSV data"
                .to_string(),
        },
        EngineTemplate {
            name: "slides".to_string(),
            description: "Presentation slides with 2-column layout, diagram, math and notes"
                .to_string(),
        },
        EngineTemplate {
            name: "invoice".to_string(),
            description: "Client invoice with a live CSV line-items table".to_string(),
        },
        EngineTemplate {
            name: "report".to_string(),
            description: "Executive report with callouts, tables and the report PDF preset"
                .to_string(),
        },
    ]
}

/// Scaffold a built-in template into `dir` with the real engine
/// (`weavon init --template NAME --dir DIR`) and return the created
/// files as paths relative to `dir`, sorted.
pub fn scaffold_template(
    engine: &Engine,
    name: &str,
    dir: &Path,
) -> Result<ScaffoldResult, String> {
    if !list_engine_templates().iter().any(|t| t.name == name) {
        return Err(format!(
            "unknown template {name:?}; expected one of: paper, resume, book, slides, invoice, report"
        ));
    }
    if dir.as_os_str().to_string_lossy().contains('\0') {
        return Err(format!("path contains a NUL byte: {}", dir.display()));
    }
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("cannot create scaffold directory {}: {e}", dir.display()))?;
    let argv: Vec<String> = vec![
        "init".to_string(),
        "--template".to_string(),
        name.to_string(),
        "--dir".to_string(),
        dir.display().to_string(),
    ];
    security::validate_argv(&argv)?;
    let out = engine.run(&argv, QUICK_TIMEOUT)?;
    if !out.status.success() {
        return Err(format!(
            "init --template {name} failed (exit {}): {}",
            out.status,
            last_lines(&out.stderr, 5)
        ));
    }
    let mut files = Vec::new();
    collect_files(dir, dir, &mut files)?;
    files.sort();
    Ok(ScaffoldResult {
        dir: dir.display().to_string(),
        files,
    })
}

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<String>) -> Result<(), String> {
    let entries = std::fs::read_dir(dir)
        .map_err(|e| format!("cannot list directory {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("cannot list directory {}: {e}", dir.display()))?;
        let path = entry.path();
        if path.is_dir() {
            collect_files(root, &path, out)?;
        } else if path.is_file() {
            let rel = path
                .strip_prefix(root)
                .map_err(|e| format!("cannot relativize {}: {e}", path.display()))?;
            out.push(rel.display().to_string().replace('\\', "/"));
        }
    }
    Ok(())
}
