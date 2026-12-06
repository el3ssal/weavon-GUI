//! Backup export/import: one JSON document holding the app's portable
//! state — settings, presets, library (+tags), user templates, workflows,
//! watch folders, recent files.
//!
//! Format: `{"format":"weavon-gui-backup","version":1, ...}`.
//! No zip, no new dependencies. Import upserts each section
//! (`INSERT OR REPLACE` / upsert-by-path), so importing twice is safe.

use crate::db::Database;
use crate::models::{
    BackupSummary, Collection, LibraryItem, Preset, RecentFile, Settings, UserTemplate,
    WatchFolder, WorkflowDef,
};
use serde_json::{Map, Value};
use std::path::Path;

const BACKUP_FORMAT: &str = "weavon-gui-backup";
const BACKUP_VERSION: u32 = 1;

/// Validate an export/import path: no NUL, `.json` extension, parent
/// directory exists (created if needed) and is a directory.
fn validate_backup_path(path: &Path) -> Result<(), String> {
    if path.as_os_str().to_string_lossy().contains('\0') {
        return Err(format!("path contains a NUL byte: {}", path.display()));
    }
    if path.extension().map(|e| e != "json").unwrap_or(true) {
        return Err(format!("backup path must end in .json: {}", path.display()));
    }
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create backup directory {}: {e}", parent.display()))?;
        if !parent.is_dir() {
            return Err(format!(
                "backup parent is not a directory: {}",
                parent.display()
            ));
        }
    }
    Ok(())
}

/// Gather the portable state into one JSON document and write it to
/// `path`, returning per-section counts.
pub fn export_backup(db: &Database, path: &Path) -> Result<BackupSummary, String> {
    validate_backup_path(path)?;
    let settings = db.get_settings()?;
    let presets = db.list_presets()?;
    let library = db.list_library()?;
    let collections = db.list_collections()?;
    let templates = db.list_templates()?;
    let workflows = db.list_workflows()?;
    let watch_folders = db.list_watch_folders()?;
    let recent = db.list_recent(1000)?;

    let mut doc = Map::new();
    doc.insert(
        "format".to_string(),
        Value::String(BACKUP_FORMAT.to_string()),
    );
    doc.insert("version".to_string(), Value::Number(BACKUP_VERSION.into()));
    doc.insert(
        "settings".to_string(),
        serde_json::to_value(&settings).map_err(|e| format!("serialize settings failed: {e}"))?,
    );
    doc.insert(
        "presets".to_string(),
        serde_json::to_value(&presets).map_err(|e| format!("serialize presets failed: {e}"))?,
    );
    doc.insert(
        "library".to_string(),
        serde_json::to_value(&library).map_err(|e| format!("serialize library failed: {e}"))?,
    );
    doc.insert(
        "collections".to_string(),
        serde_json::to_value(&collections)
            .map_err(|e| format!("serialize collections failed: {e}"))?,
    );
    doc.insert(
        "templates".to_string(),
        serde_json::to_value(&templates).map_err(|e| format!("serialize templates failed: {e}"))?,
    );
    doc.insert(
        "workflows".to_string(),
        serde_json::to_value(&workflows).map_err(|e| format!("serialize workflows failed: {e}"))?,
    );
    doc.insert(
        "watch_folders".to_string(),
        serde_json::to_value(&watch_folders)
            .map_err(|e| format!("serialize watch folders failed: {e}"))?,
    );
    doc.insert(
        "recent".to_string(),
        serde_json::to_value(&recent).map_err(|e| format!("serialize recent failed: {e}"))?,
    );
    let text = serde_json::to_string_pretty(&Value::Object(doc))
        .map_err(|e| format!("serialize backup failed: {e}"))?;
    std::fs::write(path, text)
        .map_err(|e| format!("cannot write backup {}: {e}", path.display()))?;
    Ok(BackupSummary {
        path: path.display().to_string(),
        presets: presets.len() as u32,
        library_items: library.len() as u32,
        templates: templates.len() as u32,
        workflows: workflows.len() as u32,
        watch_folders: watch_folders.len() as u32,
        recent: recent.len() as u32,
    })
}

fn parse_section<T: serde::de::DeserializeOwned>(
    doc: &Map<String, Value>,
    key: &str,
) -> Result<Vec<T>, String> {
    match doc.get(key) {
        None => Ok(Vec::new()),
        Some(v) => serde_json::from_value(v.clone())
            .map_err(|e| format!("backup section {key:?} is corrupt: {e}")),
    }
}

/// Read a backup file, validate its format/version, and upsert each
/// section. Returns per-section counts of imported records.
pub fn import_backup(db: &Database, path: &Path) -> Result<BackupSummary, String> {
    validate_backup_path(path)?;
    if !path.is_file() {
        return Err(format!("backup file does not exist: {}", path.display()));
    }
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read backup {}: {e}", path.display()))?;
    let doc: Value =
        serde_json::from_str(&text).map_err(|e| format!("backup is not valid JSON: {e}"))?;
    let obj = doc
        .as_object()
        .ok_or_else(|| "backup is not a JSON object".to_string())?;
    let format = obj
        .get("format")
        .and_then(|v| v.as_str())
        .unwrap_or_default();
    if format != BACKUP_FORMAT {
        return Err(format!(
            "not a weavon-GUI backup (format is {format:?}, expected {BACKUP_FORMAT:?})"
        ));
    }
    let version = obj.get("version").and_then(|v| v.as_u64()).unwrap_or(0);
    if version != u64::from(BACKUP_VERSION) {
        return Err(format!(
            "unsupported backup version {version} (expected {BACKUP_VERSION})"
        ));
    }

    if let Some(settings) = obj.get("settings") {
        let settings: Settings = serde_json::from_value(settings.clone())
            .map_err(|e| format!("backup settings are corrupt: {e}"))?;
        db.save_settings(&settings)?;
    }
    let presets: Vec<Preset> = parse_section(obj, "presets")?;
    for preset in &presets {
        db.upsert_preset(preset)?;
    }
    let library: Vec<LibraryItem> = parse_section(obj, "library")?;
    for item in &library {
        db.upsert_library_item(item)?;
    }
    let collections: Vec<Collection> = parse_section(obj, "collections")?;
    for collection in &collections {
        db.upsert_collection(collection)?;
    }
    let templates: Vec<UserTemplate> = parse_section(obj, "templates")?;
    for template in &templates {
        db.upsert_template(template)?;
    }
    let workflows: Vec<WorkflowDef> = parse_section(obj, "workflows")?;
    for workflow in &workflows {
        db.upsert_workflow(workflow)?;
    }
    let watch_folders: Vec<WatchFolder> = parse_section(obj, "watch_folders")?;
    for folder in &watch_folders {
        db.upsert_watch_folder(folder)?;
    }
    let recent: Vec<RecentFile> = parse_section(obj, "recent")?;
    for file in &recent {
        db.record_recent(&file.path, file.from_format.as_deref())?;
    }

    Ok(BackupSummary {
        path: path.display().to_string(),
        presets: presets.len() as u32,
        library_items: library.len() as u32,
        templates: templates.len() as u32,
        workflows: workflows.len() as u32,
        watch_folders: watch_folders.len() as u32,
        recent: recent.len() as u32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jobs::new_id;
    use crate::models::{Collection, UserTemplate, WatchFolder, WorkflowDef, WorkflowStep};
    use crate::now_iso;

    fn seeded_db() -> Database {
        let db = Database::open_in_memory().unwrap();
        db.insert_preset(&Preset {
            id: "p1".to_string(),
            name: "MD→HTML".to_string(),
            from_format: "markdown".to_string(),
            to_format: "html".to_string(),
            options_json: "{}".to_string(),
        })
        .unwrap();
        db.upsert_collection(&Collection {
            id: "c1".to_string(),
            name: "Research".to_string(),
            created_at: now_iso(),
        })
        .unwrap();
        db.upsert_template(&UserTemplate {
            id: "t1".to_string(),
            name: "Note".to_string(),
            content: "# Note\n".to_string(),
            created_at: now_iso(),
        })
        .unwrap();
        db.upsert_workflow(&WorkflowDef {
            id: "w1".to_string(),
            name: "Convert all".to_string(),
            steps: vec![WorkflowStep {
                kind: "convert".to_string(),
                params_json: "{}".to_string(),
            }],
            created_at: now_iso(),
        })
        .unwrap();
        db.upsert_watch_folder(&WatchFolder {
            id: "wf1".to_string(),
            path: "/tmp/watched".to_string(),
            added_at: now_iso(),
            last_scan_at: None,
        })
        .unwrap();
        db.record_recent("/tmp/a.md", Some("markdown")).unwrap();
        db
    }

    #[test]
    fn backup_round_trip() {
        let db = seeded_db();
        let path =
            std::env::temp_dir().join(format!("weavon-gui-backup-test-{}.json", new_id("b")));
        let _ = std::fs::create_dir_all(path.parent().unwrap());
        let summary = export_backup(&db, &path).unwrap();
        assert_eq!(summary.presets, 1);
        assert_eq!(summary.templates, 1);
        assert_eq!(summary.workflows, 1);
        assert_eq!(summary.watch_folders, 1);
        assert_eq!(summary.recent, 1);

        let db2 = Database::open_in_memory().unwrap();
        let imported = import_backup(&db2, &path).unwrap();
        assert_eq!(imported.presets, 1);
        assert_eq!(imported.templates, 1);
        assert_eq!(imported.workflows, 1);
        assert_eq!(imported.watch_folders, 1);
        assert_eq!(imported.recent, 1);
        assert_eq!(db2.list_presets().unwrap().len(), 1);
        assert_eq!(db2.list_templates().unwrap().len(), 1);
        assert_eq!(db2.list_workflows().unwrap().len(), 1);
        assert_eq!(db2.list_watch_folders().unwrap().len(), 1);
        assert_eq!(db2.list_collections().unwrap().len(), 1);
        // Importing twice is safe (upserts).
        let imported2 = import_backup(&db2, &path).unwrap();
        assert_eq!(imported2.presets, 1);
        assert_eq!(db2.list_presets().unwrap().len(), 1);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn import_rejects_wrong_format_and_version() {
        let db = Database::open_in_memory().unwrap();
        let dir = std::env::temp_dir().join("weavon-gui-backup-test2");
        let _ = std::fs::create_dir_all(&dir);
        let bad = dir.join("bad.json");
        std::fs::write(&bad, r#"{"format":"other","version":1}"#).unwrap();
        assert!(import_backup(&db, &bad).is_err());
        let bad_v = dir.join("bad-v.json");
        std::fs::write(&bad_v, r#"{"format":"weavon-gui-backup","version":99}"#).unwrap();
        assert!(import_backup(&db, &bad_v).is_err());
        let not_json = dir.join("bad3.json");
        std::fs::write(&not_json, "hello").unwrap();
        assert!(import_backup(&db, &not_json).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_requires_json_extension() {
        let db = Database::open_in_memory().unwrap();
        let path = std::env::temp_dir().join("weavon-gui-backup-test3.txt");
        assert!(export_backup(&db, &path).is_err());
    }
}
