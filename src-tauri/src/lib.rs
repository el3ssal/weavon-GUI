// weavon-GUI — Tauri command layer (the ONLY bridge to the frontend).
//
// All logic lives in `weavon_gui_core` (platform-neutral); this file only
// wires commands to it, owns app state, and registers the plugins.
// The old `greet` demo command was deleted.

use serde::Serialize;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::Manager;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tauri_plugin_opener::OpenerExt;
use weavon_gui_core::ai::{AiEditStore, KeyringSecretStore};
use weavon_gui_core::capabilities::CapabilityRegistry;
use weavon_gui_core::db::Database;
use weavon_gui_core::engine::Engine;
use weavon_gui_core::jobs::{self, JobManager};
use weavon_gui_core::mobile::plugins::{Permission, PluginManifest, PolicyDecision, PolicyStore};
use weavon_gui_core::models::{
    AiDiagnostics, AiEditDecision, AiEditPreview, AiKeyStatus, AiProvider, BackupSummary,
    BuildRequest, Capabilities, ChunkRequest, CitationInsertResult, CitationKey, Collection,
    ConvertRequest, DiffRequest, DiffResult, DoctorResult, DocumentContent, DocumentLinksResult,
    EngineStatus, EngineTemplate, ExtractAssetsResult, FormatPreviewResult, Frontmatter,
    FrontmatterField, Heading, HotkeyStatus, InspectResult, Job, LibraryItem, LintResult,
    LlmsTxtResult, MergeRequest, MetadataPreview, MetadataStripResult, OcrDiagnostics, OcrRequest,
    PackageRepoRequest, PdfDiagnostics, Preset, PreviewResult, PrintPreview, PublishExportRequest,
    PublishTarget, RecentFile, RegexApplyResult, RegexPreviewResult, RenderCitationsResult,
    RenderPreviewRequest, SanitizeResult, SavePresetRequest, ScaffoldResult, SearchIndexStats,
    SearchResult, Settings, SnapshotInfo, SplitRequest, TextFileContent, TtsDiagnostics,
    UserTemplate, WatchEvent, WatchFolder, WorkflowDef,
};
use weavon_gui_core::now_iso;

/// Shared app state, built once in `setup()`.
pub struct AppState {
    pub manager: Arc<JobManager>,
    pub registry: Arc<CapabilityRegistry>,
    /// Pending AI edits (preview → accept/reject). In-memory only.
    pub ai_edits: Arc<AiEditStore>,
    /// Live global-hotkey registration state (see `apply_hotkey`).
    pub hotkey: Arc<Mutex<HotkeyStatus>>,
}

fn state_manager(state: &tauri::State<'_, AppState>) -> Arc<JobManager> {
    Arc::clone(&state.manager)
}

// ---------------------------------------------------------------------------
// Engine
// ---------------------------------------------------------------------------

#[tauri::command]
fn engine_status(state: tauri::State<'_, AppState>) -> EngineStatus {
    state.manager.engine().status()
}

#[tauri::command]
fn engine_capabilities(state: tauri::State<'_, AppState>) -> Result<Capabilities, String> {
    state.registry.get()
}

#[tauri::command]
fn engine_doctor(state: tauri::State<'_, AppState>) -> Result<DoctorResult, String> {
    let raw = state.manager.engine().doctor()?;
    Ok(DoctorResult { raw })
}

// ---------------------------------------------------------------------------
// Jobs
// ---------------------------------------------------------------------------

#[tauri::command]
fn submit_convert(state: tauri::State<'_, AppState>, req: ConvertRequest) -> Result<Job, String> {
    state_manager(&state).submit_convert(req)
}

#[tauri::command]
fn submit_chunk(state: tauri::State<'_, AppState>, req: ChunkRequest) -> Result<Job, String> {
    state_manager(&state).submit_chunk(req)
}

#[tauri::command]
fn get_job(state: tauri::State<'_, AppState>, id: String) -> Result<Option<Job>, String> {
    state_manager(&state).db().get_job(&id)
}

#[tauri::command]
fn list_jobs(state: tauri::State<'_, AppState>, limit: u32) -> Result<Vec<Job>, String> {
    state_manager(&state).db().list_jobs(limit)
}

#[tauri::command]
fn cancel_job(state: tauri::State<'_, AppState>, id: String) -> Result<bool, String> {
    state_manager(&state).cancel_job(&id)
}

#[tauri::command]
fn retry_job(state: tauri::State<'_, AppState>, id: String) -> Result<Job, String> {
    state_manager(&state).retry_job(&id)
}

// ---------------------------------------------------------------------------
// One-shot engine operations (synchronous, quick)
// ---------------------------------------------------------------------------

#[tauri::command]
fn run_diff(state: tauri::State<'_, AppState>, req: DiffRequest) -> Result<DiffResult, String> {
    jobs::ops::run_diff(
        state.manager.engine(),
        PathBuf::from(&req.a_path).as_path(),
        PathBuf::from(&req.b_path).as_path(),
        &req.format,
    )
}

#[tauri::command]
fn lint_document(state: tauri::State<'_, AppState>, path: String) -> Result<LintResult, String> {
    jobs::ops::lint_document(state.manager.engine(), PathBuf::from(&path).as_path())
}

#[tauri::command]
fn inspect_document(
    state: tauri::State<'_, AppState>,
    path: String,
) -> Result<InspectResult, String> {
    jobs::ops::inspect_document(state.manager.engine(), PathBuf::from(&path).as_path())
}

#[tauri::command]
fn document_links(
    state: tauri::State<'_, AppState>,
    path: String,
) -> Result<DocumentLinksResult, String> {
    weavon_gui_core::inspect_extras::document_links(
        state.manager.engine(),
        PathBuf::from(&path).as_path(),
    )
}

#[tauri::command]
fn extract_assets(
    state: tauri::State<'_, AppState>,
    path: String,
    output_dir: String,
) -> Result<ExtractAssetsResult, String> {
    weavon_gui_core::inspect_extras::extract_assets(
        state.manager.engine(),
        PathBuf::from(&path).as_path(),
        PathBuf::from(&output_dir).as_path(),
    )
}

#[tauri::command]
fn format_preview(
    state: tauri::State<'_, AppState>,
    path: String,
) -> Result<FormatPreviewResult, String> {
    let (formatted, changed) =
        jobs::ops::format_preview(state.manager.engine(), PathBuf::from(&path).as_path())?;
    Ok(FormatPreviewResult { formatted, changed })
}

#[tauri::command]
fn render_preview(
    state: tauri::State<'_, AppState>,
    req: RenderPreviewRequest,
) -> Result<PreviewResult, String> {
    let html = jobs::ops::render_preview_html(
        state.manager.engine(),
        PathBuf::from(&req.input_path).as_path(),
        &req.from_format,
    )?;
    Ok(PreviewResult { html })
}

// ---------------------------------------------------------------------------
// Settings / presets / recent / library
// ---------------------------------------------------------------------------

#[tauri::command]
fn get_settings(state: tauri::State<'_, AppState>) -> Result<Settings, String> {
    state_manager(&state).db().get_settings()
}

/// Whether this platform can register global shortcuts at all
/// (the plugin supports Windows/Linux/macOS, not Android/iOS).
fn hotkey_supported() -> bool {
    cfg!(not(any(target_os = "android", target_os = "ios")))
}

/// (Un)register the global hotkey with the OS. `shortcut` must already
/// be canonical (see `weavon_gui_core::hotkey::normalize_shortcut`).
/// Registration failure — typically another app already owns the
/// combination — is returned, never swallowed.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn apply_hotkey(app: &tauri::AppHandle, enabled: bool, shortcut: &str) -> Result<(), String> {
    let global_shortcut = app.global_shortcut();
    // Only this app's own registrations live in the plugin (the
    // frontend is granted no global-shortcut permissions), so
    // unregistering all of them is exactly "remove our old hotkey".
    global_shortcut
        .unregister_all()
        .map_err(|e| format!("could not unregister the previous global hotkey: {e}"))?;
    if enabled {
        global_shortcut.register(shortcut).map_err(|e| {
            format!(
                "could not register global hotkey {shortcut} — another app may already \
                 be using it: {e}"
            )
        })?;
    }
    Ok(())
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn apply_hotkey(_app: &tauri::AppHandle, _enabled: bool, _shortcut: &str) -> Result<(), String> {
    // No global shortcuts on mobile; the preference is still stored.
    Ok(())
}

fn set_hotkey_status(
    state: &AppState,
    enabled: bool,
    shortcut: String,
    registered: bool,
    error: Option<String>,
) {
    let mut status = state.hotkey.lock().unwrap_or_else(|e| e.into_inner());
    *status = HotkeyStatus {
        supported: hotkey_supported(),
        enabled,
        shortcut,
        registered,
        error,
    };
}

/// Show/focus the main window, or hide it when it is already the
/// focused foreground window — the global-hotkey toggle.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn toggle_main_window(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let visible = window.is_visible().unwrap_or(false);
    let focused = window.is_focused().unwrap_or(false);
    if visible && focused {
        let _ = window.hide();
    } else {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

#[tauri::command]
fn get_hotkey_status(state: tauri::State<'_, AppState>) -> HotkeyStatus {
    state
        .hotkey
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

#[tauri::command]
fn save_settings(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    settings: Settings,
) -> Result<(), String> {
    let mut settings = settings;
    // Always validate + canonicalize, so what is persisted is exactly
    // what gets registered (and an invalid combination is rejected
    // with a clear message instead of failing silently at startup).
    settings.global_hotkey = weavon_gui_core::hotkey::normalize_shortcut(&settings.global_hotkey)?;

    let db = state_manager(&state).db().clone();
    let old = db.get_settings()?;
    let changed = old.global_hotkey_enabled != settings.global_hotkey_enabled
        || old.global_hotkey != settings.global_hotkey;
    // Also (re)apply when the stored preference says "enabled" but the
    // OS registration is missing (e.g. it failed at startup because
    // another app held the combination) — pressing Apply retries it.
    let currently_registered = state
        .hotkey
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .registered;
    let needs_apply = changed
        || (settings.global_hotkey_enabled && !currently_registered)
        || (!settings.global_hotkey_enabled && currently_registered);

    if needs_apply {
        if let Err(e) = apply_hotkey(
            &app,
            settings.global_hotkey_enabled,
            &settings.global_hotkey,
        ) {
            // Roll back to the previously persisted hotkey and do not
            // persist the new settings: the UI keeps showing the old,
            // working combination plus this error.
            let old_canonical = weavon_gui_core::hotkey::normalize_shortcut(&old.global_hotkey)
                .unwrap_or_else(|_| weavon_gui_core::hotkey::DEFAULT_GLOBAL_HOTKEY.to_string());
            let rollback_ok = apply_hotkey(&app, old.global_hotkey_enabled, &old_canonical).is_ok();
            set_hotkey_status(
                &state,
                old.global_hotkey_enabled,
                old_canonical,
                old.global_hotkey_enabled && rollback_ok && hotkey_supported(),
                Some(e.clone()),
            );
            return Err(e);
        }
    }

    if let Err(e) = db.save_settings(&settings) {
        // Persisting failed after re-registering: restore the old
        // registration so OS state and stored settings stay in sync.
        if needs_apply {
            let old_canonical = weavon_gui_core::hotkey::normalize_shortcut(&old.global_hotkey)
                .unwrap_or_else(|_| weavon_gui_core::hotkey::DEFAULT_GLOBAL_HOTKEY.to_string());
            let rollback_ok = apply_hotkey(&app, old.global_hotkey_enabled, &old_canonical).is_ok();
            set_hotkey_status(
                &state,
                old.global_hotkey_enabled,
                old_canonical,
                old.global_hotkey_enabled && rollback_ok && hotkey_supported(),
                Some(e.clone()),
            );
        }
        return Err(e);
    }

    if needs_apply {
        set_hotkey_status(
            &state,
            settings.global_hotkey_enabled,
            settings.global_hotkey.clone(),
            settings.global_hotkey_enabled && hotkey_supported(),
            None,
        );
    }
    Ok(())
}

#[tauri::command]
fn list_presets(state: tauri::State<'_, AppState>) -> Result<Vec<Preset>, String> {
    state_manager(&state).db().list_presets()
}

#[tauri::command]
fn save_preset(
    state: tauri::State<'_, AppState>,
    req: SavePresetRequest,
) -> Result<Preset, String> {
    let preset = Preset {
        id: jobs::new_id("preset"),
        name: req.name,
        from_format: req.from_format,
        to_format: req.to_format,
        options_json: req.options_json,
    };
    state_manager(&state).db().insert_preset(&preset)?;
    Ok(preset)
}

#[tauri::command]
fn delete_preset(state: tauri::State<'_, AppState>, id: String) -> Result<bool, String> {
    state_manager(&state).db().delete_preset(&id)
}

#[tauri::command]
fn list_recent(state: tauri::State<'_, AppState>, limit: u32) -> Result<Vec<RecentFile>, String> {
    state_manager(&state).db().list_recent(limit)
}

#[tauri::command]
fn list_library(state: tauri::State<'_, AppState>) -> Result<Vec<LibraryItem>, String> {
    state_manager(&state).db().list_library()
}

#[tauri::command]
fn add_library_item(
    state: tauri::State<'_, AppState>,
    path: String,
) -> Result<LibraryItem, String> {
    let item = LibraryItem {
        id: jobs::new_id("lib"),
        path,
        added_at: now_iso(),
        collection_id: None,
        favorite: false,
        tags: Vec::new(),
    };
    state_manager(&state).db().add_library_item(&item)?;
    Ok(item)
}

#[tauri::command]
fn remove_library_item(state: tauri::State<'_, AppState>, id: String) -> Result<bool, String> {
    state_manager(&state).db().remove_library_item(&id)
}

// ---------------------------------------------------------------------------
// Files
// ---------------------------------------------------------------------------

/// Read a text file, capped at ~2 MB (`truncated = true` beyond that).
#[tauri::command]
fn read_text_file(path: String) -> Result<TextFileContent, String> {
    const MAX_BYTES: usize = 2 * 1024 * 1024;
    let bytes = std::fs::read(&path).map_err(|e| format!("cannot read {path}: {e}"))?;
    let truncated = bytes.len() > MAX_BYTES;
    let take = bytes.len().min(MAX_BYTES);
    let content = String::from_utf8_lossy(&bytes[..take]).into_owned();
    Ok(TextFileContent { content, truncated })
}

#[tauri::command]
fn reveal_in_folder(app: tauri::AppHandle, path: String) -> Result<(), String> {
    app.opener()
        .reveal_item_in_dir(path)
        .map_err(|e| format!("cannot reveal in folder: {e}"))
}

#[tauri::command]
fn open_file(app: tauri::AppHandle, path: String) -> Result<(), String> {
    app.opener()
        .open_path(path, None::<&str>)
        .map_err(|e| format!("cannot open file: {e}"))
}

// ---------------------------------------------------------------------------
// Documents (Phase 2)
// ---------------------------------------------------------------------------

/// Read a document, capped at ~2 MB (`truncated = true` beyond that).
/// `hash` is the FNV-1a hash of the full text.
#[tauri::command]
fn get_document(path: String) -> Result<DocumentContent, String> {
    const MAX_BYTES: usize = 2 * 1024 * 1024;
    let bytes = std::fs::read(&path).map_err(|e| format!("cannot read {path}: {e}"))?;
    let full = String::from_utf8_lossy(&bytes).into_owned();
    let hash = weavon_gui_core::markdown::content_hash(&full);
    let truncated = bytes.len() > MAX_BYTES;
    let content = if truncated {
        String::from_utf8_lossy(&bytes[..MAX_BYTES]).into_owned()
    } else {
        full
    };
    Ok(DocumentContent {
        content,
        hash,
        truncated,
    })
}

#[tauri::command]
fn save_document(path: String, content: String) -> Result<String, String> {
    weavon_gui_core::documents::write_document(PathBuf::from(&path).as_path(), &content)
}

#[tauri::command]
fn render_markdown_text(
    state: tauri::State<'_, AppState>,
    text: String,
    from_format: String,
) -> Result<PreviewResult, String> {
    let html = jobs::ops::render_markdown_text_op(state.manager.engine(), &text, &from_format)?;
    Ok(PreviewResult { html })
}

#[tauri::command]
fn get_document_outline(path: String) -> Result<Vec<Heading>, String> {
    let (content, _) = weavon_gui_core::documents::read_document(PathBuf::from(&path).as_path())?;
    Ok(weavon_gui_core::markdown::extract_outline(&content))
}

#[tauri::command]
fn move_heading_block(path: String, line: u32, up: bool) -> Result<DocumentContent, String> {
    let file = PathBuf::from(&path);
    let (content, _) = weavon_gui_core::documents::read_document(file.as_path())?;
    let moved = weavon_gui_core::markdown::move_heading_block(&content, line, up)?;
    let hash = weavon_gui_core::documents::write_document(file.as_path(), &moved)?;
    Ok(DocumentContent {
        content: moved,
        hash,
        truncated: false,
    })
}

#[tauri::command]
fn parse_frontmatter(path: String) -> Result<Frontmatter, String> {
    let (content, _) = weavon_gui_core::documents::read_document(PathBuf::from(&path).as_path())?;
    let (fields, raw) = weavon_gui_core::markdown::parse_frontmatter_fields(&content);
    Ok(Frontmatter { fields, raw })
}

#[tauri::command]
fn save_frontmatter(path: String, fields: Vec<FrontmatterField>) -> Result<bool, String> {
    let file = PathBuf::from(&path);
    let (current, _) = weavon_gui_core::documents::read_document(file.as_path())?;
    let (_, body, _) = weavon_gui_core::markdown::parse_frontmatter(&current);
    let pairs: Vec<(String, String)> = fields
        .iter()
        .map(|f| (f.key.clone(), f.value.clone()))
        .collect();
    // An empty field list strips the frontmatter block entirely.
    let new_text = if pairs.is_empty() {
        body
    } else {
        format!(
            "{}{}",
            weavon_gui_core::markdown::render_frontmatter(&pairs),
            body
        )
    };
    weavon_gui_core::documents::write_document(file.as_path(), &new_text)?;
    Ok(true)
}

#[tauri::command]
fn list_snapshots(
    state: tauri::State<'_, AppState>,
    path: String,
) -> Result<Vec<SnapshotInfo>, String> {
    state_manager(&state).db().list_snapshots(&path)
}

#[tauri::command]
fn create_snapshot(
    state: tauri::State<'_, AppState>,
    path: String,
) -> Result<SnapshotInfo, String> {
    weavon_gui_core::documents::create_snapshot(
        state_manager(&state).db(),
        PathBuf::from(&path).as_path(),
    )
}

#[tauri::command]
fn restore_snapshot(state: tauri::State<'_, AppState>, id: String) -> Result<bool, String> {
    weavon_gui_core::documents::restore_snapshot(state_manager(&state).db(), &id)
}

// ---------------------------------------------------------------------------
// Collections / library extras (Phase 2)
// ---------------------------------------------------------------------------

#[tauri::command]
fn list_collections(state: tauri::State<'_, AppState>) -> Result<Vec<Collection>, String> {
    state_manager(&state).db().list_collections()
}

#[tauri::command]
fn create_collection(
    state: tauri::State<'_, AppState>,
    name: String,
) -> Result<Collection, String> {
    let collection = Collection {
        id: jobs::new_id("collection"),
        name,
        created_at: now_iso(),
    };
    state_manager(&state).db().insert_collection(&collection)?;
    Ok(collection)
}

#[tauri::command]
fn delete_collection(state: tauri::State<'_, AppState>, id: String) -> Result<bool, String> {
    state_manager(&state).db().delete_collection(&id)
}

#[tauri::command]
fn set_library_item_collection(
    state: tauri::State<'_, AppState>,
    id: String,
    collection_id: Option<String>,
) -> Result<bool, String> {
    state_manager(&state)
        .db()
        .set_library_item_collection(&id, collection_id.as_deref())
}

#[tauri::command]
fn set_library_item_favorite(
    state: tauri::State<'_, AppState>,
    id: String,
    favorite: bool,
) -> Result<bool, String> {
    state_manager(&state)
        .db()
        .set_library_item_favorite(&id, favorite)
}

#[tauri::command]
fn tag_library_item(
    state: tauri::State<'_, AppState>,
    id: String,
    tag: String,
) -> Result<bool, String> {
    state_manager(&state).db().tag_library_item(&id, &tag)
}

#[tauri::command]
fn untag_library_item(
    state: tauri::State<'_, AppState>,
    id: String,
    tag: String,
) -> Result<bool, String> {
    state_manager(&state).db().untag_library_item(&id, &tag)
}

// ---------------------------------------------------------------------------
// Templates (Phase 2)
// ---------------------------------------------------------------------------

#[tauri::command]
fn list_engine_templates() -> Vec<EngineTemplate> {
    weavon_gui_core::templates::list_engine_templates()
}

#[tauri::command]
fn scaffold_template(
    state: tauri::State<'_, AppState>,
    name: String,
    dir: String,
) -> Result<ScaffoldResult, String> {
    jobs::ops::scaffold_template_op(state.manager.engine(), &name, PathBuf::from(&dir).as_path())
}

#[tauri::command]
fn list_templates(state: tauri::State<'_, AppState>) -> Result<Vec<UserTemplate>, String> {
    state_manager(&state).db().list_templates()
}

#[tauri::command]
fn save_template(
    state: tauri::State<'_, AppState>,
    name: String,
    content: String,
) -> Result<UserTemplate, String> {
    let template = UserTemplate {
        id: jobs::new_id("template"),
        name,
        content,
        created_at: now_iso(),
    };
    state_manager(&state).db().insert_template(&template)?;
    Ok(template)
}

#[tauri::command]
fn delete_template(state: tauri::State<'_, AppState>, id: String) -> Result<bool, String> {
    state_manager(&state).db().delete_template(&id)
}

/// Write a user template's content to `dir/name` and return the full path.
#[tauri::command]
fn apply_template(
    state: tauri::State<'_, AppState>,
    id: String,
    dir: String,
    name: String,
) -> Result<String, String> {
    if name.is_empty() || name.contains('/') || name.contains('\\') || name == "." || name == ".." {
        return Err(format!("invalid template output file name: {name:?}"));
    }
    let template = state_manager(&state)
        .db()
        .get_template(&id)?
        .ok_or_else(|| format!("template not found: {id}"))?;
    let dir = PathBuf::from(&dir);
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("cannot create directory {}: {e}", dir.display()))?;
    let out = dir.join(&name);
    weavon_gui_core::documents::write_document(&out, &template.content)?;
    Ok(out.display().to_string())
}

// ---------------------------------------------------------------------------
// Merge / split / build jobs (Phase 2)
// ---------------------------------------------------------------------------

#[tauri::command]
fn submit_merge(state: tauri::State<'_, AppState>, req: MergeRequest) -> Result<Job, String> {
    state_manager(&state).submit_merge(req)
}

#[tauri::command]
fn submit_split(state: tauri::State<'_, AppState>, req: SplitRequest) -> Result<Job, String> {
    state_manager(&state).submit_split(req)
}

#[tauri::command]
fn submit_build(state: tauri::State<'_, AppState>, req: BuildRequest) -> Result<Job, String> {
    state_manager(&state).submit_build(req)
}

// ---------------------------------------------------------------------------
// Watch folders (Phase 2)
// ---------------------------------------------------------------------------

#[tauri::command]
fn list_watch_folders(state: tauri::State<'_, AppState>) -> Result<Vec<WatchFolder>, String> {
    state_manager(&state).db().list_watch_folders()
}

#[tauri::command]
fn add_watch_folder(
    state: tauri::State<'_, AppState>,
    path: String,
) -> Result<WatchFolder, String> {
    let dir = PathBuf::from(&path);
    if !dir.is_dir() {
        return Err(format!("watch folder is not a directory: {path}"));
    }
    // Idempotent: watching the same path twice returns the existing row.
    if let Some(existing) = state_manager(&state)
        .db()
        .list_watch_folders()?
        .into_iter()
        .find(|f| f.path == path)
    {
        return Ok(existing);
    }
    let folder = WatchFolder {
        id: jobs::new_id("watch"),
        path,
        added_at: now_iso(),
        last_scan_at: None,
    };
    state_manager(&state).db().insert_watch_folder(&folder)?;
    Ok(folder)
}

#[tauri::command]
fn remove_watch_folder(state: tauri::State<'_, AppState>, id: String) -> Result<bool, String> {
    state_manager(&state).db().delete_watch_folder(&id)
}

#[tauri::command]
fn scan_watch_folder(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<Vec<WatchEvent>, String> {
    weavon_gui_core::watch::scan_watch_folder(state_manager(&state).db(), &id)
}

// ---------------------------------------------------------------------------
// Workflows (Phase 2)
// ---------------------------------------------------------------------------

#[tauri::command]
fn list_workflows(state: tauri::State<'_, AppState>) -> Result<Vec<WorkflowDef>, String> {
    state_manager(&state).db().list_workflows()
}

/// Upsert a workflow by id: a client-provided non-empty `id` is kept
/// (the frontend generates ids with `crypto.randomUUID()`); a new id is
/// generated only when the id is empty. The stored record is echoed back.
#[tauri::command]
fn save_workflow(
    state: tauri::State<'_, AppState>,
    def: WorkflowDef,
) -> Result<WorkflowDef, String> {
    let mut def = def;
    if def.id.trim().is_empty() {
        def.id = jobs::new_id("workflow");
    }
    if def.created_at.trim().is_empty() {
        def.created_at = now_iso();
    }
    state_manager(&state).db().upsert_workflow(&def)?;
    Ok(def)
}

#[tauri::command]
fn delete_workflow(state: tauri::State<'_, AppState>, id: String) -> Result<bool, String> {
    state_manager(&state).db().delete_workflow(&id)
}

#[tauri::command]
fn run_workflow(state: tauri::State<'_, AppState>, id: String) -> Result<Job, String> {
    state_manager(&state).submit_workflow(&id)
}

// ---------------------------------------------------------------------------
// Backup (Phase 2)
// ---------------------------------------------------------------------------

#[tauri::command]
fn export_backup(state: tauri::State<'_, AppState>, path: String) -> Result<BackupSummary, String> {
    weavon_gui_core::backup::export_backup(
        state_manager(&state).db(),
        PathBuf::from(&path).as_path(),
    )
}

#[tauri::command]
fn import_backup(state: tauri::State<'_, AppState>, path: String) -> Result<BackupSummary, String> {
    weavon_gui_core::backup::import_backup(
        state_manager(&state).db(),
        PathBuf::from(&path).as_path(),
    )
}

// ---------------------------------------------------------------------------
// Phase 3: OCR, citations, regex, metadata, sanitize, repo packaging,
// search, AI review, TTS, publishing, PDF tools, llms.txt
// ---------------------------------------------------------------------------

#[tauri::command]
fn ocr_diagnostics() -> OcrDiagnostics {
    weavon_gui_core::ocr::ocr_diagnostics()
}

#[tauri::command]
fn ocr_image(state: tauri::State<'_, AppState>, req: OcrRequest) -> Result<Job, String> {
    state_manager(&state).submit_ocr(req)
}

#[tauri::command]
fn citation_keys(bib_path: String) -> Result<Vec<CitationKey>, String> {
    weavon_gui_core::citations::citation_keys(PathBuf::from(&bib_path).as_path())
}

#[tauri::command]
fn insert_citation(
    path: String,
    key: String,
    line: Option<u32>,
) -> Result<CitationInsertResult, String> {
    let file = PathBuf::from(&path);
    let (content, _) = weavon_gui_core::documents::read_document(file.as_path())?;
    let (new_text, inserted) =
        weavon_gui_core::citations::insert_citation_text(&content, &key, line);
    if inserted {
        weavon_gui_core::documents::write_document(file.as_path(), &new_text)?;
    }
    Ok(CitationInsertResult {
        content: new_text,
        inserted,
    })
}

#[tauri::command]
fn render_with_citations(
    state: tauri::State<'_, AppState>,
    input_path: String,
    bib_path: String,
    csl_path: Option<String>,
    to_format: String,
    output_path: String,
) -> Result<RenderCitationsResult, String> {
    weavon_gui_core::citations::render_with_citations(
        state.manager.engine(),
        PathBuf::from(&input_path).as_path(),
        PathBuf::from(&bib_path).as_path(),
        csl_path.as_deref().map(PathBuf::from).as_deref(),
        &to_format,
        PathBuf::from(&output_path).as_path(),
    )
}

#[tauri::command]
fn regex_preview(
    path: String,
    pattern: String,
    replacement: String,
) -> Result<RegexPreviewResult, String> {
    let (content, _) = weavon_gui_core::documents::read_document(PathBuf::from(&path).as_path())?;
    weavon_gui_core::regex_tools::preview_replacement(&content, &pattern, &replacement)
}

#[tauri::command]
fn regex_apply(
    path: String,
    pattern: String,
    replacement: String,
) -> Result<RegexApplyResult, String> {
    weavon_gui_core::regex_tools::apply_replacement(
        PathBuf::from(&path).as_path(),
        &pattern,
        &replacement,
    )
}

#[tauri::command]
fn metadata_preview(
    state: tauri::State<'_, AppState>,
    path: String,
) -> Result<MetadataPreview, String> {
    weavon_gui_core::metadata::metadata_preview(
        state.manager.engine(),
        PathBuf::from(&path).as_path(),
    )
}

#[tauri::command]
fn metadata_strip(
    state: tauri::State<'_, AppState>,
    path: String,
    output_path: String,
) -> Result<MetadataStripResult, String> {
    weavon_gui_core::metadata::metadata_strip(
        state.manager.engine(),
        PathBuf::from(&path).as_path(),
        PathBuf::from(&output_path).as_path(),
    )
}

#[tauri::command]
fn sanitize_preview(path: String) -> Result<SanitizeResult, String> {
    let (content, _) = weavon_gui_core::documents::read_document(PathBuf::from(&path).as_path())?;
    Ok(weavon_gui_core::sanitize::sanitize_html(&content))
}

#[tauri::command]
fn sanitize_apply(path: String) -> Result<SanitizeResult, String> {
    let file = PathBuf::from(&path);
    let (content, _) = weavon_gui_core::documents::read_document(file.as_path())?;
    let result = weavon_gui_core::sanitize::sanitize_html(&content);
    if result.changed {
        weavon_gui_core::documents::write_document(file.as_path(), &result.sanitized)?;
    }
    Ok(result)
}

#[tauri::command]
fn package_repo(state: tauri::State<'_, AppState>, req: PackageRepoRequest) -> Result<Job, String> {
    state_manager(&state).submit_package_repo(req)
}

#[tauri::command]
fn search_fulltext(
    state: tauri::State<'_, AppState>,
    query: String,
    limit: u32,
) -> Result<Vec<SearchResult>, String> {
    weavon_gui_core::search::search_fulltext(state_manager(&state).db(), &query, limit)
}

#[tauri::command]
fn search_reindex(state: tauri::State<'_, AppState>) -> Result<SearchIndexStats, String> {
    weavon_gui_core::search::reindex(state_manager(&state).db())
}

#[tauri::command]
fn ai_list_providers(state: tauri::State<'_, AppState>) -> Result<Vec<AiProvider>, String> {
    weavon_gui_core::ai::list_providers(state_manager(&state).db())
}

#[tauri::command]
fn ai_save_provider(
    state: tauri::State<'_, AppState>,
    provider: AiProvider,
    api_key: Option<String>,
) -> Result<AiProvider, String> {
    let store = KeyringSecretStore::new();
    weavon_gui_core::ai::save_provider(
        state_manager(&state).db(),
        &store,
        &provider,
        api_key.as_deref(),
    )
}

#[tauri::command]
fn ai_delete_key(provider_id: String) -> Result<bool, String> {
    let store = KeyringSecretStore::new();
    weavon_gui_core::ai::delete_provider_key(&store, &provider_id)
}

#[tauri::command]
fn ai_key_status(provider_id: String) -> Result<AiKeyStatus, String> {
    let store = KeyringSecretStore::new();
    weavon_gui_core::ai::key_status(&store, &provider_id)
}

#[tauri::command]
fn ai_diagnostics(state: tauri::State<'_, AppState>) -> Result<AiDiagnostics, String> {
    weavon_gui_core::ai::ai_diagnostics(state_manager(&state).db())
}

#[tauri::command]
fn ai_preview_edit(
    state: tauri::State<'_, AppState>,
    provider_id: String,
    path: String,
    text: String,
    instruction: String,
) -> Result<AiEditPreview, String> {
    weavon_gui_core::ai::preview_edit(&state.ai_edits, &provider_id, &path, &text, &instruction)
}

#[tauri::command]
fn ai_accept_edit(
    state: tauri::State<'_, AppState>,
    edit_id: String,
) -> Result<AiEditDecision, String> {
    weavon_gui_core::ai::accept_edit(&state.ai_edits, &edit_id)
}

#[tauri::command]
fn ai_reject_edit(
    state: tauri::State<'_, AppState>,
    edit_id: String,
) -> Result<AiEditDecision, String> {
    weavon_gui_core::ai::reject_edit(&state.ai_edits, &edit_id)
}

#[tauri::command]
fn tts_diagnostics() -> TtsDiagnostics {
    weavon_gui_core::tts::tts_diagnostics()
}

#[tauri::command]
fn publish_list_targets(state: tauri::State<'_, AppState>) -> Vec<PublishTarget> {
    weavon_gui_core::publish::list_publish_targets(&state.registry)
}

#[tauri::command]
fn publish_export(
    state: tauri::State<'_, AppState>,
    req: PublishExportRequest,
) -> Result<Job, String> {
    state_manager(&state).submit_publish_export(req)
}

#[tauri::command]
fn print_preview_html(
    state: tauri::State<'_, AppState>,
    input_path: String,
    from_format: String,
) -> Result<PrintPreview, String> {
    weavon_gui_core::publish::print_preview_html(
        state.manager.engine(),
        PathBuf::from(&input_path).as_path(),
        &from_format,
    )
}

#[tauri::command]
fn pdf_diagnostics(state: tauri::State<'_, AppState>) -> PdfDiagnostics {
    weavon_gui_core::pdf_tools::pdf_diagnostics(state.manager.engine())
}

#[tauri::command]
fn llms_txt_generate(
    state: tauri::State<'_, AppState>,
    output_path: String,
) -> Result<LlmsTxtResult, String> {
    weavon_gui_core::publish::generate_llms_txt(
        state_manager(&state).db(),
        PathBuf::from(&output_path).as_path(),
    )
}

// ---------------------------------------------------------------------------
// Plugins (Phase 4): list installed plugins + edit the permission policy.
//
// These two commands only read/write the policy file through the
// existing `PolicyStore` API; the allow/deny evaluation itself is
// untouched (explicit-deny-wins, default deny). No plugin code is
// loaded or executed here. Plugins live as `manifest.json` files in
// `<app-data>/plugins/<plugin-id>/manifest.json`; the policy lives in
// `<app-data>/plugin-policy.json`.
// ---------------------------------------------------------------------------

/// One installed plugin with its requested permissions and grants,
/// as shown in Settings → Mobile & Plugins.
#[derive(Debug, Clone, Serialize)]
pub struct PluginInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub permissions: Vec<String>,
    /// Permissions explicitly granted in the policy (default is deny).
    pub granted: Vec<String>,
    pub entry_point: String,
}

fn plugins_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("cannot resolve app data directory: {e}"))?;
    Ok(dir.join("plugins"))
}

fn plugin_policy_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("cannot resolve app data directory: {e}"))?;
    Ok(dir.join("plugin-policy.json"))
}

fn load_policy(app: &tauri::AppHandle) -> Result<PolicyStore, String> {
    let path = plugin_policy_path(app)?;
    match std::fs::read_to_string(&path) {
        Ok(json) => PolicyStore::from_json(&json),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(PolicyStore::new()),
        Err(e) => Err(format!("cannot read policy file {}: {e}", path.display())),
    }
}

fn save_policy(app: &tauri::AppHandle, store: &PolicyStore) -> Result<(), String> {
    let path = plugin_policy_path(app)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    let json = store.to_json()?;
    std::fs::write(&path, json).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

#[tauri::command]
fn list_plugins(app: tauri::AppHandle) -> Result<Vec<PluginInfo>, String> {
    let dir = plugins_dir(&app)?;
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("cannot list plugins in {}: {e}", dir.display())),
    };
    let policy = load_policy(&app)?;
    let mut plugins = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("cannot list plugins: {e}"))?;
        let manifest_path = entry.path().join("manifest.json");
        let Ok(json) = std::fs::read_to_string(&manifest_path) else {
            continue; // Not a plugin folder; skip it.
        };
        let Ok(manifest) = PluginManifest::from_json(&json) else {
            continue; // Invalid manifest; not a loadable plugin.
        };
        let granted: Vec<String> = manifest
            .permissions
            .iter()
            .filter(|p| policy.evaluate(&manifest.id, **p) == PolicyDecision::Allow)
            .map(|p| p.as_str().to_string())
            .collect();
        plugins.push(PluginInfo {
            id: manifest.id,
            name: manifest.name,
            version: manifest.version,
            permissions: manifest
                .permissions
                .iter()
                .map(|p| p.as_str().to_string())
                .collect(),
            granted,
            entry_point: manifest.entry_point,
        });
    }
    plugins.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(plugins)
}

#[tauri::command]
fn set_plugin_permission(
    app: tauri::AppHandle,
    plugin_id: String,
    permission: String,
    allow: bool,
) -> Result<bool, String> {
    let perm = Permission::parse(&permission)
        .ok_or_else(|| format!("unknown plugin permission: {permission:?}"))?;
    let mut policy = load_policy(&app)?;
    if allow {
        policy.grant(&plugin_id, perm);
    } else {
        policy.deny(&plugin_id, perm);
    }
    save_policy(&app, &policy)?;
    Ok(true)
}

// ---------------------------------------------------------------------------
// App entry point
// ---------------------------------------------------------------------------

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init());
    // Global show/hide hotkey, registered from Rust only: the frontend
    // gets no global-shortcut capability permissions at all (minimum
    // permissions), it only reads status via `get_hotkey_status`.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let builder = builder.plugin(
        tauri_plugin_global_shortcut::Builder::new()
            .with_handler(|app, _shortcut, event| {
                if event.state == ShortcutState::Pressed {
                    toggle_main_window(app);
                }
            })
            .build(),
    );
    builder
        .setup(|app| {
            // Resolve the engine. If resolution fails (no bundled binary and
            // nothing on PATH), the app still starts: Engine::status() will
            // report `available: false` with the spawn error, and job
            // submissions fail with a clear message instead of crashing.
            let engine = match Engine::resolve() {
                Ok(engine) => engine,
                Err(e) => {
                    eprintln!("weavon-GUI: engine resolution failed: {e}");
                    Engine::from_path(PathBuf::from("weavon"))
                }
            };

            let db_path = app
                .path()
                .app_data_dir()
                .map(|dir| dir.join("weavon-gui.db"))
                .unwrap_or_else(|_| std::env::temp_dir().join("weavon-gui.db"));
            let db = Arc::new(
                Database::open(&db_path)
                    .unwrap_or_else(|e| panic!("cannot open database {}: {e}", db_path.display())),
            );
            // Jobs left queued/running by a previous process were interrupted.
            match db.mark_stale_jobs_failed() {
                Ok(n) if n > 0 => eprintln!("weavon-GUI: marked {n} stale job(s) as failed"),
                Ok(_) => {}
                Err(e) => eprintln!("weavon-GUI: failed to mark stale jobs: {e}"),
            }

            let manager = Arc::new(JobManager::new(engine.clone(), Arc::clone(&db)));
            let registry = Arc::new(CapabilityRegistry::new(engine));

            // Register the stored global hotkey. A failure (another app
            // already owns the combination, or a hand-edited invalid
            // value) must not stop the app starting: it is recorded in
            // the status, shown in Settings, and toasted on load.
            let stored = db.get_settings().unwrap_or_default();
            let (shortcut, registered, error) =
                match weavon_gui_core::hotkey::normalize_shortcut(&stored.global_hotkey) {
                    Ok(canonical) => {
                        match apply_hotkey(app.handle(), stored.global_hotkey_enabled, &canonical) {
                            Ok(()) => (
                                canonical,
                                stored.global_hotkey_enabled && hotkey_supported(),
                                None,
                            ),
                            Err(e) => {
                                eprintln!("weavon-GUI: global hotkey not registered: {e}");
                                (canonical, false, Some(e))
                            }
                        }
                    }
                    Err(e) => {
                        eprintln!("weavon-GUI: stored global hotkey is invalid: {e}");
                        (stored.global_hotkey.clone(), false, Some(e))
                    }
                };

            app.manage(AppState {
                manager,
                registry,
                ai_edits: Arc::new(AiEditStore::new()),
                hotkey: Arc::new(Mutex::new(HotkeyStatus {
                    supported: hotkey_supported(),
                    enabled: stored.global_hotkey_enabled,
                    shortcut,
                    registered,
                    error,
                })),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            engine_status,
            engine_capabilities,
            engine_doctor,
            submit_convert,
            submit_chunk,
            run_diff,
            lint_document,
            inspect_document,
            document_links,
            extract_assets,
            format_preview,
            render_preview,
            get_job,
            list_jobs,
            cancel_job,
            retry_job,
            get_settings,
            save_settings,
            get_hotkey_status,
            list_presets,
            save_preset,
            delete_preset,
            list_recent,
            list_library,
            add_library_item,
            remove_library_item,
            read_text_file,
            reveal_in_folder,
            open_file,
            get_document,
            save_document,
            render_markdown_text,
            get_document_outline,
            move_heading_block,
            parse_frontmatter,
            save_frontmatter,
            list_snapshots,
            create_snapshot,
            restore_snapshot,
            list_collections,
            create_collection,
            delete_collection,
            set_library_item_collection,
            set_library_item_favorite,
            tag_library_item,
            untag_library_item,
            list_engine_templates,
            scaffold_template,
            list_templates,
            save_template,
            delete_template,
            apply_template,
            submit_merge,
            submit_split,
            submit_build,
            list_watch_folders,
            add_watch_folder,
            remove_watch_folder,
            scan_watch_folder,
            list_workflows,
            save_workflow,
            delete_workflow,
            run_workflow,
            export_backup,
            import_backup,
            ocr_diagnostics,
            ocr_image,
            citation_keys,
            insert_citation,
            render_with_citations,
            regex_preview,
            regex_apply,
            metadata_preview,
            metadata_strip,
            sanitize_preview,
            sanitize_apply,
            package_repo,
            search_fulltext,
            search_reindex,
            ai_list_providers,
            ai_save_provider,
            ai_delete_key,
            ai_key_status,
            ai_diagnostics,
            ai_preview_edit,
            ai_accept_edit,
            ai_reject_edit,
            tts_diagnostics,
            publish_list_targets,
            publish_export,
            print_preview_html,
            pdf_diagnostics,
            llms_txt_generate,
            list_plugins,
            set_plugin_permission
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
