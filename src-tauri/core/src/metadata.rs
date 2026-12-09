//! Metadata stripping preview — show exactly what would be removed,
//! apply only on confirm.
//!
//! Two sources of metadata are inspected:
//! 1. YAML frontmatter (`--- … ---` at the top of a Markdown file) —
//!    parsed with the existing [`crate::markdown`] helpers.
//! 2. The engine's `weavon redact --dry-run` audit report, which counts
//!    PII / secrets / metadata keys found in the document. Verified
//!    against v0.2.0 and re-verified live against v0.3.0 (2026-12-10):
//!    `redact --dry-run` exits 0 and prints
//!    counts (`EMAIL 1`, `SSN 1`, `Metadata keys 2`, …).
//!
//! Stripping removes the frontmatter block. When the engine is available
//! it ALSO runs `weavon redact --profile metadata --scrub-metadata`
//! (verified: removes the frontmatter and leaves body text untouched;
//! with the `metadata` profile it does NOT redact emails/SSNs — that
//! needs `--profile all` or `pii`, which this command deliberately does
//! not run, because silently redacting body content is out of scope).
//! The result lists exactly what was removed.

use crate::engine::{Engine, QUICK_TIMEOUT};
use crate::markdown::parse_frontmatter_fields;
use crate::models::{MetadataItem, MetadataPreview, MetadataStripResult};
use crate::security;
use std::path::Path;

/// Inspect a document's metadata without changing anything.
pub fn metadata_preview(engine: &Engine, path: &Path) -> Result<MetadataPreview, String> {
    let path = security::absolutize_input(path)?;
    let path = path.as_path();
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let (fields, _) = parse_frontmatter_fields(&text);
    let would_remove_frontmatter = !fields.is_empty();
    let mut items: Vec<MetadataItem> = fields
        .iter()
        .map(|f| MetadataItem {
            kind: "frontmatter".to_string(),
            key: f.key.clone(),
            value: f.value.clone(),
        })
        .collect();

    // Engine redact audit (best-effort: an engine failure must not block
    // the frontmatter preview, but it is reported in the report text).
    let mut truncated_stdout = false;
    let mut truncated_stderr = false;
    let redact_report = match run_redact_dry_run(engine, path) {
        Ok((report, t_out, t_err)) => {
            truncated_stdout = t_out;
            truncated_stderr = t_err;
            for line in report.lines() {
                // `EMAIL 1` / `Metadata keys 2` — surface non-zero counts.
                let mut parts = line.split_whitespace();
                if let (Some(what), Some(n)) = (parts.next(), parts.next())
                    && let Ok(n) = n.parse::<u32>()
                    && n > 0
                {
                    items.push(MetadataItem {
                        kind: "redact-audit".to_string(),
                        key: what.to_string(),
                        value: format!("{n} found"),
                    });
                }
            }
            report
        }
        Err(e) => format!("redact audit unavailable: {e}"),
    };

    Ok(MetadataPreview {
        items,
        redact_report,
        would_remove_frontmatter,
        truncated_stdout,
        truncated_stderr,
    })
}

fn run_redact_dry_run(engine: &Engine, path: &Path) -> Result<(String, bool, bool), String> {
    let argv: Vec<String> = vec![
        "redact".to_string(),
        path.display().to_string(),
        "--dry-run".to_string(),
    ];
    // Validation + hardening happen centrally in Engine::command;
    // --dry-run/--scrub-metadata are on the allowlist (A1).
    let out = engine.run(&argv, QUICK_TIMEOUT)?;
    if out.status.success() {
        out.ensure_stdout_complete("redact --dry-run")?;
        Ok((
            if out.stdout.is_empty() {
                out.stderr_for_log()
            } else {
                out.stdout.clone()
            },
            out.truncated_stdout,
            out.truncated_stderr,
        ))
    } else {
        Err(format!(
            "redact --dry-run failed (exit {}): {}",
            out.status,
            out.error_detail()
        ))
    }
}

/// Strip metadata: remove the frontmatter block, and when the engine is
/// available also run `redact --profile metadata --scrub-metadata` over
/// the result (that step is skipped with a note when the engine fails).
/// Writes the output file and returns what was removed.
pub fn metadata_strip(
    engine: &Engine,
    path: &Path,
    output: &Path,
) -> Result<MetadataStripResult, String> {
    let path = security::absolutize_input(path)?;
    let path = path.as_path();
    let output = security::absolutize_output(path, output)?;
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let (fields, body, _) = crate::markdown::parse_frontmatter(&text);
    let mut removed: Vec<String> = fields
        .iter()
        .map(|(k, _)| format!("frontmatter:{k}"))
        .collect();

    // Write the body to a TEMP file first: `redact` must never read and
    // write the same path (the engine may truncate the input before
    // reading it). The temp file is removed afterwards either way.
    let mut truncated_stdout = false;
    let mut truncated_stderr = false;
    let tmp = output.with_extension("weavon-gui-tmp.md");
    std::fs::write(&tmp, &body).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    let result = (|| {
        let argv: Vec<String> = vec![
            "redact".to_string(),
            tmp.display().to_string(),
            "--profile".to_string(),
            "metadata".to_string(),
            "--scrub-metadata".to_string(),
            "-o".to_string(),
            output.display().to_string(),
        ];
        match engine.run(&argv, QUICK_TIMEOUT) {
            Ok(out) if out.status.success() => {
                truncated_stdout = out.truncated_stdout;
                truncated_stderr = out.truncated_stderr;
                removed.push("engine:metadata-profile scrub".to_string());
                let warnings = out.stderr_for_log();
                if !warnings.is_empty() {
                    removed.push(format!("engine warning: {warnings}"));
                }
            }
            Ok(out) => {
                // Engine failed: keep the frontmatter-stripped body as the
                // output and say so, instead of losing the document.
                if !output.exists() {
                    std::fs::copy(&tmp, &output)
                        .map_err(|e| format!("cannot write {}: {e}", output.display()))?;
                }
                truncated_stdout = out.truncated_stdout;
                truncated_stderr = out.truncated_stderr;
                removed.push(format!(
                    "engine redact skipped (exit {}): {}",
                    out.status,
                    out.error_detail()
                ));
            }
            Err(e) => {
                if !output.exists() {
                    std::fs::copy(&tmp, &output)
                        .map_err(|e| format!("cannot write {}: {e}", output.display()))?;
                }
                removed.push(format!("engine redact skipped: {e}"));
            }
        }
        Ok::<(), String>(())
    })();
    let _ = std::fs::remove_file(&tmp);
    result?;

    Ok(MetadataStripResult {
        removed,
        output_path: output.display().to_string(),
        truncated_stdout,
        truncated_stderr,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::parse_frontmatter;

    #[test]
    fn frontmatter_parses_for_preview() {
        let text = "---\ntitle: Secret\nauthor: Ahmed\n---\n\n# Hi\n";
        let (fields, body, _) = parse_frontmatter(text);
        assert_eq!(fields.len(), 2);
        assert_eq!(fields[0].0, "title");
        assert!(body.contains("# Hi"));
        assert!(!body.contains("Secret"));
    }

    #[test]
    fn preview_lists_frontmatter_items_without_engine() {
        // Engine pointing at a missing binary: redact fails, preview
        // must still list the frontmatter items.
        let engine = Engine::from_path(std::path::PathBuf::from("/nonexistent/weavon"));
        let dir = std::env::temp_dir().join("weavon-gui-meta-test");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("doc.md");
        std::fs::write(&file, "---\ntitle: T\n---\n\n# Hi\n").unwrap();
        let preview = metadata_preview(&engine, &file).unwrap();
        assert!(preview.would_remove_frontmatter);
        assert_eq!(preview.items.len(), 1);
        assert_eq!(preview.items[0].key, "title");
        assert!(preview.redact_report.contains("unavailable"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
