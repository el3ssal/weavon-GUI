//! Polling watch-folder scanner (std-only, no `notify` crate).
//!
//! `scan_folder` compares a directory tree of Markdown files against the
//! previous scan's state and reports what changed. The two-scan debounce
//! means a file is only reported once its size + mtime have been observed
//! unchanged across two consecutive scans, so a file still being written
//! is not imported mid-write.
//!
//! State JSON is a map `path -> {mtime_secs, size, stable, reported}`:
//! - `mtime_secs` / `size` — last observed metadata.
//! - `stable` — true once the same metadata was seen on two scans in a row.
//! - `reported` — true once an "added"/"changed" event has been emitted
//!   for the current content. (The brief listed only the first three
//!   fields, but without `reported` a changed file that re-stabilizes is
//!   indistinguishable from a brand-new file, so "changed" could never be
//!   emitted correctly. `reported` is the minimal extra bit that makes the
//!   stated "added" vs "changed" rule implementable.)
//!
//! Rules:
//! - File seen first time → record with `stable: false`, NO event.
//! - Seen again with the same mtime+size → `stable: true` + event
//!   "added" (or "changed" if it was previously reported with different
//!   mtime/size, i.e. `reported` was already true).
//! - Seen with different mtime/size → update the record, `stable: false`,
//!   NO event (still changing).
//! - File in state but missing on disk → event "removed" + drop it.

use crate::db::Database;
use crate::jobs::{new_id, new_job_id};
use crate::models::{Job, LibraryItem, WatchEvent};
use crate::now_iso;
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// One entry of the watch state map.
#[derive(Debug, Clone, Copy)]
struct FileState {
    mtime_secs: u64,
    size: u64,
    stable: bool,
    reported: bool,
}

fn parse_state(state_json: &str) -> BTreeMap<String, FileState> {
    let mut out = BTreeMap::new();
    let Ok(value) = serde_json::from_str::<Value>(state_json) else {
        return out;
    };
    let Some(obj) = value.as_object() else {
        return out;
    };
    for (path, entry) in obj {
        let Some(entry) = entry.as_object() else {
            continue;
        };
        let mtime_secs = entry
            .get("mtime_secs")
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let size = entry.get("size").and_then(|v| v.as_u64()).unwrap_or(0);
        let stable = entry
            .get("stable")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let reported = entry
            .get("reported")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        out.insert(
            path.clone(),
            FileState {
                mtime_secs,
                size,
                stable,
                reported,
            },
        );
    }
    out
}

fn serialize_state(state: &BTreeMap<String, FileState>) -> String {
    let mut obj = Map::new();
    for (path, entry) in state {
        obj.insert(
            path.clone(),
            serde_json::json!({
                "mtime_secs": entry.mtime_secs,
                "size": entry.size,
                "stable": entry.stable,
                "reported": entry.reported,
            }),
        );
    }
    Value::Object(obj).to_string()
}

fn is_markdown(path: &Path) -> bool {
    matches!(
        path.extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .as_deref(),
        Some("md") | Some("markdown")
    )
}

fn file_meta(path: &Path) -> Option<(u64, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    let mtime = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    Some((mtime, meta.len()))
}

/// Recursively walk `dir`, collecting Markdown files (skipping hidden
/// dirs/files whose name starts with `.`). Returned paths are sorted.
fn collect_markdown(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            collect_markdown(&path, out);
        } else if path.is_file() && is_markdown(&path) {
            out.push(path);
        }
    }
}

/// Scan `path` against `state_json` and return
/// `(events, new_state_json)`. Pure except for filesystem reads.
pub fn scan_folder(path: &Path, state_json: &str) -> (Vec<WatchEvent>, String) {
    let mut state = parse_state(state_json);
    let mut events = Vec::new();
    let mut files = Vec::new();
    collect_markdown(path, &mut files);
    files.sort();

    let mut seen: Vec<String> = Vec::new();
    for file in &files {
        let key = file.display().to_string();
        seen.push(key.clone());
        let Some((mtime, size)) = file_meta(file) else {
            continue;
        };
        match state.get(&key).copied() {
            None => {
                // First sighting: record, debounce, no event.
                state.insert(
                    key,
                    FileState {
                        mtime_secs: mtime,
                        size,
                        stable: false,
                        reported: false,
                    },
                );
            }
            Some(prev) => {
                if prev.mtime_secs == mtime && prev.size == size {
                    if !prev.stable {
                        // Stabilized: report once.
                        let kind = if prev.reported { "changed" } else { "added" };
                        events.push(WatchEvent {
                            kind: kind.to_string(),
                            path: key.clone(),
                        });
                        state.insert(
                            key,
                            FileState {
                                mtime_secs: mtime,
                                size,
                                stable: true,
                                reported: true,
                            },
                        );
                    }
                    // Already stable + reported: nothing to do.
                } else {
                    // Still changing: update metadata, stay unstable.
                    state.insert(
                        key,
                        FileState {
                            mtime_secs: mtime,
                            size,
                            stable: false,
                            reported: prev.reported,
                        },
                    );
                }
            }
        }
    }

    // Files in state but no longer on disk were removed.
    let missing: Vec<String> = state
        .keys()
        .filter(|k| !seen.contains(k))
        .cloned()
        .collect();
    for key in missing {
        state.remove(&key);
        events.push(WatchEvent {
            kind: "removed".to_string(),
            path: key,
        });
    }

    (events, serialize_state(&state))
}

/// Full watch scan for one folder: load the folder, scan it, add newly
/// reported files to the library (deduped by path), persist the new state
/// and `last_scan_at`, and record a `watch` job row directly in the DB
/// (no worker) with `result_json {"events": [...]}`.
///
/// Returns the events.
pub fn scan_watch_folder(db: &Database, folder_id: &str) -> Result<Vec<WatchEvent>, String> {
    let folder = db
        .get_watch_folder(folder_id)?
        .ok_or_else(|| format!("watch folder not found: {folder_id}"))?;
    let path = PathBuf::from(&folder.path);
    if !path.is_dir() {
        return Err(format!("watch folder is not a directory: {}", folder.path));
    }
    let (events, new_state) = scan_folder(&path, &db.get_watch_folder_state(folder_id)?);
    for event in &events {
        if event.kind == "added" && db.get_library_item_by_path(&event.path)?.is_none() {
            db.add_library_item(&LibraryItem {
                id: new_id("lib"),
                path: event.path.clone(),
                added_at: now_iso(),
                collection_id: None,
                favorite: false,
                tags: Vec::new(),
            })?;
        }
    }
    db.set_watch_folder_state(folder_id, &new_state, &now_iso())?;
    let mut job = Job::new(
        new_job_id(),
        "watch",
        folder.path.clone(),
        "markdown".to_string(),
        now_iso(),
    );
    job.status = "succeeded".to_string();
    job.started_at = Some(now_iso());
    job.finished_at = Some(now_iso());
    job.result_json = Some(serde_json::json!({ "events": events }).to_string());
    db.insert_job(&job, "{}")?;
    Ok(events)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn fixture_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir()
            .join("weavon-gui-watch-test")
            .join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, content: &str) {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        fs::write(path, content).unwrap();
    }

    #[test]
    fn debounce_two_scans_before_added_event() {
        let dir = fixture_dir("debounce");
        let a = dir.join("a.md");
        write(&a, "# A\n");
        let (events, state) = scan_folder(&dir, "{}");
        assert!(events.is_empty(), "first sighting must not emit");
        let (events, state) = scan_folder(&dir, &state);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, "added");
        assert_eq!(events[0].path, a.display().to_string());
        // Third scan: stable + reported, no repeat.
        let (events, _state) = scan_folder(&dir, &state);
        assert!(events.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn changed_file_reports_changed_after_restabilizing() {
        let dir = fixture_dir("changed");
        let a = dir.join("a.md");
        write(&a, "v1\n");
        let (_, state) = scan_folder(&dir, "{}");
        let (events, state) = scan_folder(&dir, &state);
        assert_eq!(events[0].kind, "added");
        // Modify: mtime/size change → no event yet (debounce).
        write(&a, "v2 — longer content\n");
        let (events, state) = scan_folder(&dir, &state);
        assert!(events.is_empty(), "change must debounce one scan");
        // Stable again → "changed", not "added".
        let (events, _state) = scan_folder(&dir, &state);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, "changed");
        assert_eq!(events[0].path, a.display().to_string());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn removed_file_reports_removed() {
        let dir = fixture_dir("removed");
        let a = dir.join("a.md");
        write(&a, "x\n");
        let (_, state) = scan_folder(&dir, "{}");
        let (_, state) = scan_folder(&dir, &state);
        fs::remove_file(&a).unwrap();
        let (events, state) = scan_folder(&dir, &state);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, "removed");
        // State no longer contains the file.
        assert!(!state.contains("a.md"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn hidden_files_and_non_markdown_are_skipped() {
        let dir = fixture_dir("skip");
        write(&dir.join(".hidden.md"), "h\n");
        write(&dir.join("notes.txt"), "t\n");
        write(&dir.join(".hidden-dir").join("x.md"), "x\n");
        write(&dir.join("sub").join("real.markdown"), "r\n");
        let (_, state) = scan_folder(&dir, "{}");
        let (events, _) = scan_folder(&dir, &state);
        assert_eq!(events.len(), 1);
        assert!(events[0].path.ends_with("real.markdown"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_state_is_treated_as_empty() {
        let dir = fixture_dir("corrupt");
        write(&dir.join("a.md"), "x\n");
        let (events, _) = scan_folder(&dir, "not json at all");
        assert!(events.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
