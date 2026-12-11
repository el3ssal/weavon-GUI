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

/// Result of [`read_document_capped`]: at most `max_bytes` of text,
/// plus whether that text is a faithful, complete copy of the file.
pub struct CappedDocument {
    pub content: String,
    /// Hash of the full file text when it was read completely;
    /// hash of the returned (partial/lossy) text otherwise. Only
    /// meaningful as a save guard when `read_only` is false.
    pub hash: String,
    pub truncated: bool,
    /// True when the file is larger than the cap or is not valid
    /// UTF-8 — writing `content` back would destroy data (APP-1).
    pub read_only: bool,
}

/// Read at most `max_bytes + 1` bytes of `path` (APP-3: the cap
/// limits what is read, not just what is returned, so opening a
/// multi-GB file cannot allocate its full size). Strict UTF-8 is
/// checked on what was read; a multi-byte character split by the
/// cap counts as truncated, not as invalid encoding.
pub fn read_document_capped(path: &Path, max_bytes: usize) -> Result<CappedDocument, String> {
    use std::io::Read;
    security::validate_input_path(path)?;
    let file =
        std::fs::File::open(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let mut bytes = Vec::new();
    file.take(max_bytes as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let truncated = bytes.len() > max_bytes;
    if truncated {
        bytes.truncate(max_bytes);
    }
    let (content, valid_utf8) = match String::from_utf8(bytes) {
        Ok(text) => (text, true),
        Err(err) => {
            let bytes = err.into_bytes();
            if truncated {
                // The cap may have split a multi-byte character:
                // back off to the last complete character boundary
                // before judging the encoding.
                let mut end = bytes.len();
                while end > 0 && std::str::from_utf8(&bytes[..end]).is_err() {
                    end -= 1;
                    if bytes.len() - end > 3 {
                        break;
                    }
                }
                match std::str::from_utf8(&bytes[..end]) {
                    Ok(text) => (text.to_string(), true),
                    Err(_) => (String::from_utf8_lossy(&bytes).into_owned(), false),
                }
            } else {
                (String::from_utf8_lossy(&bytes).into_owned(), false)
            }
        }
    };
    let hash = content_hash(&content);
    Ok(CappedDocument {
        content,
        hash,
        truncated,
        read_only: truncated || !valid_utf8,
    })
}

/// Save `content` to `path` only when the file on disk still hashes
/// to `expected_hash` (the hash handed out when it was loaded).
/// Refuses — writing nothing — when the file changed underneath the
/// editor, grew past the editable cap, or is not valid UTF-8, so an
/// autosave can never silently clobber an external edit or a
/// truncated/lossy buffer over the original (APP-1/FE-2). A missing
/// file is also refused: recreating it would hide a deletion.
pub fn write_document_guarded(
    path: &Path,
    content: &str,
    expected_hash: &str,
    max_bytes: usize,
) -> Result<String, String> {
    let current = read_document_capped(path, max_bytes).map_err(|e| {
        format!("document changed on disk since it was opened; reload it before saving ({e})")
    })?;
    if current.read_only {
        return Err("document is too large or not valid UTF-8 to edit safely; \
             it was opened read-only and will not be overwritten"
            .to_string());
    }
    if current.hash != expected_hash {
        return Err(
            "document changed on disk since it was opened; reload it before saving".to_string(),
        );
    }
    write_document(path, content)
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
    fn capped_read_marks_truncated_and_non_utf8_read_only() {
        let big = tmp_file("big.md");
        std::fs::write(&big, "x".repeat(100)).unwrap();
        let doc = read_document_capped(&big, 10).unwrap();
        assert!(doc.truncated && doc.read_only);
        assert_eq!(doc.content.len(), 10);
        let _ = std::fs::remove_file(&big);

        // Windows-1256-style bytes are not valid UTF-8.
        let legacy = tmp_file("legacy.md");
        std::fs::write(&legacy, [0xC7, 0xE1, 0xD3, 0xE1, 0xC7, 0xE3]).unwrap();
        let doc = read_document_capped(&legacy, 1024).unwrap();
        assert!(!doc.truncated && doc.read_only);
        let _ = std::fs::remove_file(&legacy);

        // A multi-byte character split by the cap is truncation,
        // and the returned text stays valid.
        let split = tmp_file("split.md");
        std::fs::write(&split, "ééééé").unwrap();
        let doc = read_document_capped(&split, 5).unwrap();
        assert!(doc.truncated && doc.read_only);
        assert_eq!(doc.content, "éé");
        let _ = std::fs::remove_file(&split);
    }

    #[test]
    fn guarded_write_refuses_stale_hash_and_read_only_files() {
        let path = tmp_file("guarded.md");
        let hash = write_document(&path, "one\n").unwrap();
        // External edit after load: the stale save must not clobber.
        std::fs::write(&path, "two\n").unwrap();
        assert!(write_document_guarded(&path, "mine\n", &hash, 1024).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "two\n");
        // Matching hash saves and returns the new hash.
        let current = content_hash("two\n");
        let new_hash = write_document_guarded(&path, "mine\n", &current, 1024).unwrap();
        assert_eq!(new_hash, content_hash("mine\n"));
        let _ = std::fs::remove_file(&path);

        // Over-cap file: refused even with a matching partial hash.
        let big = tmp_file("guarded-big.md");
        std::fs::write(&big, "x".repeat(100)).unwrap();
        let partial = read_document_capped(&big, 10).unwrap();
        assert!(write_document_guarded(&big, &partial.content, &partial.hash, 10).is_err());
        assert_eq!(std::fs::read_to_string(&big).unwrap().len(), 100);
        let _ = std::fs::remove_file(&big);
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
