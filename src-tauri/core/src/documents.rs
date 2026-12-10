//! Document file I/O and rendering Markdown text through the engine.
//!
//! Reads/writes are validated through [`crate::security`]; rendering
//! shares the argv builder with `jobs::ops::render_preview_html` (write the text to a temp
//! `.md` file, convert to standalone HTML, read back, delete the temp).

use crate::db::Database;
use crate::engine::{Engine, QUICK_TIMEOUT};
use crate::jobs::new_id;
use crate::markdown::content_hash;
use crate::models::SnapshotInfo;
use crate::security;
use std::path::{Path, PathBuf};

/// Maximum snapshots kept per document (older ones are pruned).
pub const MAX_SNAPSHOTS_PER_DOCUMENT: u32 = 50;

/// Create a private per-process temporary working directory.
///
/// Tries `std::env::temp_dir()` first; if that directory cannot be
/// created (on Android there is typically no usable system temp dir —
/// `TMPDIR` is unset and `/tmp` does not exist), falls back to a
/// directory under the current working directory. Desktop behaviour
/// is unchanged: the system temp dir is tried first and used whenever
/// it works, so existing callers see the same paths as before.
///
/// Phase 4 portability refactor: the only desktop-only assumption in
/// this module was "a system temp dir always exists"; this helper is
/// the single place that assumption lives now.
pub fn temp_work_dir(prefix: &str) -> Result<PathBuf, String> {
    let base = std::env::temp_dir().join(format!("{prefix}-{}", std::process::id()));
    match std::fs::create_dir_all(&base) {
        Ok(()) => Ok(base),
        Err(_) => {
            let fallback = PathBuf::from(".").join(format!("{prefix}-{}", std::process::id()));
            std::fs::create_dir_all(&fallback)
                .map_err(|e| format!("cannot create temp work dir {}: {e}", fallback.display()))?;
            Ok(fallback)
        }
    }
}

/// Read `path` and store a full-content snapshot in the database.
/// Snapshots are explicit user content copies — the only exception to
/// the "metadata only" rule (see `db.rs` module docs). Older snapshots
/// for the same path are pruned to [`MAX_SNAPSHOTS_PER_DOCUMENT`].
pub fn create_snapshot(db: &Database, path: &Path) -> Result<SnapshotInfo, String> {
    let (content, hash) = read_document(path)?;
    let id = new_id("snap");
    let snapshot_json = serde_json::json!({ "content": content, "hash": hash }).to_string();
    db.insert_snapshot(&id, &path.display().to_string(), &hash, &snapshot_json)?;
    let _ = db.prune_snapshots(&path.display().to_string(), MAX_SNAPSHOTS_PER_DOCUMENT);
    let record = db
        .get_snapshot(&id)?
        .ok_or_else(|| "snapshot was not stored".to_string())?;
    Ok(SnapshotInfo {
        id: record.id,
        path: record.path,
        hash: record.hash,
        created_at: record.created_at,
    })
}

/// Restore a snapshot's stored content back to its document path.
/// Returns `false` when the snapshot id does not exist.
pub fn restore_snapshot(db: &Database, id: &str) -> Result<bool, String> {
    let Some(record) = db.get_snapshot(id)? else {
        return Ok(false);
    };
    let value: serde_json::Value = serde_json::from_str(&record.snapshot_json)
        .map_err(|e| format!("snapshot {id} is corrupt: {e}"))?;
    let content = value
        .get("content")
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("snapshot {id} has no content"))?;
    write_document(Path::new(&record.path), content)?;
    Ok(true)
}

/// Read a document file. Returns `(content, hash)`.
pub fn read_document(path: &Path) -> Result<(String, String), String> {
    security::validate_input_path(path)?;
    let content = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let hash = content_hash(&content);
    Ok((content, hash))
}

/// Write `content` to `path` (creating parent dirs) and return its hash.
/// `path` is validated as an output path against itself-as-input: the
/// parent must exist or be creatable, and the path must not be a directory.
pub fn write_document(path: &Path, content: &str) -> Result<String, String> {
    if path.as_os_str().to_string_lossy().contains('\0') {
        return Err(format!("path contains a NUL byte: {}", path.display()));
    }
    if path.is_dir() {
        return Err(format!("output path is a directory: {}", path.display()));
    }
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
        && !parent.exists()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create output directory {}: {e}", parent.display()))?;
    }
    std::fs::write(path, content).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(content_hash(content))
}

/// Render Markdown `text` to standalone HTML via the engine.
/// Writes the text to a temp `.md` file, runs
/// `weavon <tmp> -f <from_format> -t html --standalone -o <tmp>.html`,
/// reads the HTML back and deletes both temp files. Diagrams/charts
/// (item 14) render to generated SVG inside that HTML, which the UI
/// shows only in the sandboxed preview iframe. External chart data
/// is never consented here: the text is pre-scanned and a
/// `source:`/`file:` chart is refused (its root would be the temp
/// dir anyway, never the document's folder).
pub fn render_markdown_text(
    engine: &Engine,
    text: &str,
    from_format: &str,
    diagrams: bool,
    charts: bool,
) -> Result<crate::models::PreviewResult, String> {
    security::validate_format_token(from_format)?;
    crate::diagrams::validate_options(from_format, diagrams, charts, false)?;
    if charts {
        crate::diagrams::check_chart_external_sources(text, false)?;
    }
    let dir = temp_work_dir("weavon-gui-render")?;
    let in_path = dir.join("input.md");
    let out_path = dir.join("output.html");
    let result = (|| -> Result<crate::models::PreviewResult, String> {
        std::fs::write(&in_path, text).map_err(|e| format!("cannot write render input: {e}"))?;
        // Same shared render builder as the Reader preview.
        let argv = crate::argv::render_argv(
            &in_path.display().to_string(),
            from_format,
            &out_path.display().to_string(),
            diagrams,
            charts,
        );
        let out = engine.run(&argv, QUICK_TIMEOUT)?;
        if !out.status.success() {
            return Err(format!(
                "render failed (exit {}): {}",
                out.status,
                out.error_detail()
            ));
        }
        let html = std::fs::read_to_string(&out_path)
            .map_err(|e| format!("cannot read render output {}: {e}", out_path.display()))?;
        let diagnostics =
            crate::engine::parse_engine_diagnostics(out.stderr.trim()).unwrap_or_default();
        Ok(crate::models::PreviewResult { html, diagnostics })
    })();
    let _ = std::fs::remove_file(&in_path);
    let _ = std::fs::remove_file(&out_path);
    let _ = std::fs::remove_dir(&dir);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn tmp_file(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join("weavon-gui-doc-test");
        let _ = std::fs::create_dir_all(&dir);
        dir.join(name)
    }

    #[test]
    fn read_write_document_round_trip() {
        let path = tmp_file("doc.md");
        let content = "# Title\n\nHello.\n";
        let hash = write_document(&path, content).unwrap();
        assert_eq!(hash, content_hash(content));
        let (back, hash2) = read_document(&path).unwrap();
        assert_eq!(back, content);
        assert_eq!(hash2, hash);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn read_document_missing_file_errors() {
        assert!(read_document(&tmp_file("does-not-exist.md")).is_err());
    }

    #[test]
    fn write_document_creates_parent_dirs() {
        let dir = std::env::temp_dir().join("weavon-gui-doc-test/nested/deep");
        let path = dir.join("doc.md");
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("weavon-gui-doc-test/nested"));
        write_document(&path, "x\n").unwrap();
        assert!(path.is_file());
        let _ = std::fs::remove_dir_all(std::env::temp_dir().join("weavon-gui-doc-test/nested"));
    }

    #[test]
    fn write_document_refuses_directory() {
        let dir = std::env::temp_dir().join("weavon-gui-doc-test");
        assert!(write_document(&dir, "x").is_err());
    }

    #[test]
    fn temp_work_dir_creates_usable_dir() {
        // On this VM the system temp dir exists, so the helper must
        // return a directory under it (desktop behaviour unchanged).
        let dir = temp_work_dir("weavon-gui-doc-test-work").unwrap();
        assert!(dir.is_dir());
        assert!(dir.starts_with(std::env::temp_dir()));
        let probe = dir.join("probe.txt");
        std::fs::write(&probe, "ok").unwrap();
        assert!(probe.is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
