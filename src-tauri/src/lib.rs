// weavon-GUI — Tauri command layer (the ONLY bridge to the frontend).
//
// All logic lives in `weavon_gui_core` (platform-neutral); this file only
// wires commands to it, owns app state, and registers the plugins.
// The old `greet` demo command was deleted.

use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri::Emitter;
use tauri::Manager;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri_plugin_autostart::ManagerExt as AutostartManagerExt;
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tauri_plugin_opener::OpenerExt;
use weavon_gui_core::ai::{AiEditStore, KeyringSecretStore};
use weavon_gui_core::autostart::AutostartStatus;
use weavon_gui_core::capabilities::CapabilityRegistry;
use weavon_gui_core::db::Database;
use weavon_gui_core::engine::Engine;
use weavon_gui_core::fonts::{ArabicFontInstall, ArabicFontStatus};
use weavon_gui_core::jobs::{self, JobManager};
use weavon_gui_core::live::{
    LiveManager, LiveSession, PreviewCursor, PreviewRequest, WatchRequest,
};
use weavon_gui_core::mobile::plugins::{Permission, PluginManifest, PolicyDecision, PolicyStore};
use weavon_gui_core::models::{
    AiDiagnostics, AiEditDecision, AiEditPreview, AiKeyStatus, AiProvider, AuditRequest,
    AuditResult, BackupSummary, BuildRequest, Capabilities, ChunkRequest, CitationCheck,
    CitationInsertResult, CitationKey, CitationLockfile, CitationUpdatePlan, Collection,
    ConvertRequest, DiffRequest, DiffResult, DoctorResult, DocumentContent, DocumentLinksResult,
    EmitLlmsTxtRequest, EmitLlmsTxtResult, EngineStatus, EngineTemplate, ExtractAssetsResult,
    ExtractRequest, ExtractResult, FormatOptions, FormatPreviewResult, Frontmatter,
    FrontmatterField, Heading, HotkeyStatus, InspectResult, InspectSectionResult, Job, LibraryItem,
    LintOptions, LintResult, LlmsTxtResult, MailMergeRequest, MailMergeResult, MergeRequest,
    MetadataPreview, MetadataStripResult, OcrDiagnostics, OcrRequest, PackageRepoRequest,
    PdfDiagnostics, Preset, PreviewResult, PrintPreview, ProjectBuildRequest, ProjectInfo,
    PublishExportRequest, PublishTarget, RecentFile, RedactRequest, RedactResult, RegexApplyResult,
    RegexPreviewResult, RenderCitationsRequest, RenderCitationsResult, RenderPreviewRequest,
    SanitizeResult, SarifExportResult, SavePresetRequest, ScaffoldResult, SearchIndexStats,
    SearchResult, Settings, SnapshotInfo, SplitRequest, TextFileContent, TtsDiagnostics,
    UserTemplate, WatchEvent, WatchFolder, WorkflowDef,
};
use weavon_gui_core::now_iso;
use weavon_gui_core::portable::PortableStatus;
use weavon_gui_core::updates::UpdateCheckResult;

/// Structured error prefix at the Tauri boundary (item 16).
///
/// Command failures reach the frontend as `app_error:<code>:<detail>`
/// so the UI can show a localised sentence and keep the original
/// detail verbatim (see src/errors.ts). Already-structured errors
/// (`ai_error:...` from the core AI module, `app_error:...`) pass
/// through untouched. Classification is deliberately conservative:
/// only well-known shapes get a code; anything else is `internal`
/// with the full original message as detail — never hidden.
fn classify_error(message: String) -> String {
    if message.starts_with("ai_error:") || message.starts_with("app_error:") {
        return message;
    }
    let lower = message.to_lowercase();
    let code = if lower.contains("changed on disk") {
        "changed_on_disk"
    } else if lower.contains("engine") && (lower.contains("not found") || lower.contains("missing"))
    {
        "engine_missing"
    } else if lower.contains("permission denied")
        || lower.contains("access is denied")
        || lower.contains("operation not permitted")
    {
        "permission"
    } else if lower.contains("already exists") {
        "already_exists"
    } else if lower.contains("no such file")
        || lower.contains("not found")
        || lower.contains("does not exist")
    {
        "not_found"
    } else if lower.contains("timed out") || lower.contains("timeout") {
        "timeout"
    } else if lower.contains("cancelled") || lower.contains("canceled") {
        "cancelled"
    } else if lower.contains("not supported") || lower.contains("unsupported") {
        "unsupported"
    } else if lower.contains("invalid") || lower.contains("malformed") {
        "invalid_input"
    } else {
        "internal"
    };
    format!("app_error:{code}:{message}")
}

/// Shared app state, built once in `setup()`.
pub struct AppState {
    pub manager: Arc<JobManager>,
    pub registry: Arc<CapabilityRegistry>,
    /// Pending AI edits (preview → accept/reject). In-memory only.
    pub ai_edits: Arc<AiEditStore>,
    /// Live global-hotkey registration state (see `apply_hotkey`).
    pub hotkey: Arc<Mutex<HotkeyStatus>>,
    /// True only when the system-tray icon was actually created.
    /// Close/minimize-to-tray hide the window only when this is true,
    /// so a tray failure can never trap the user (see core `tray`).
    pub tray_available: Arc<AtomicBool>,
    /// File paths from the launch arguments / a second launch
    /// (single-instance forwarding), waiting for the frontend to take
    /// them via `take_pending_open_files`. Queued rather than only
    /// emitted, so files passed at first launch — before the frontend
    /// has loaded and subscribed — are not lost.
    pub pending_open_files: Arc<Mutex<Vec<String>>>,
    /// Live watch/preview sessions (item 11): long-lived engine
    /// processes owned outside the job system. Stopped on app
    /// exit so no engine process outlives the app.
    pub live: Arc<LiveManager>,
    /// Storage layout resolved at startup (installed AppData vs
    /// portable `data/` next to the exe vs read-only fallback).
    /// Immutable for the process lifetime; shown in Settings.
    pub portable: PortableStatus,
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
    state.registry.get().map_err(classify_error)
}

#[tauri::command]
fn engine_doctor(state: tauri::State<'_, AppState>) -> Result<DoctorResult, String> {
    let raw = state.manager.engine().doctor()?;
    Ok(DoctorResult { raw }).map_err(classify_error)
}

// ---------------------------------------------------------------------------
// Arabic font setup (guided `setup --fonts arabic`)
// ---------------------------------------------------------------------------

/// Arabic font probe. Async + spawn_blocking: it runs the engine.
/// The data dir comes from the resolved storage layout (installed
/// app-data or portable `data/`); the frontend never builds paths.
/// A failed probe is an error, never "not installed".
#[tauri::command]
async fn arabic_font_status(state: tauri::State<'_, AppState>) -> Result<ArabicFontStatus, String> {
    let engine = state.manager.engine().clone();
    let data_dir = PathBuf::from(&state.portable.data_dir);
    tauri::async_runtime::spawn_blocking(move || {
        weavon_gui_core::fonts::arabic_font_status(&engine, &data_dir)
    })
    .await
    .map_err(|e| format!("Arabic font check task failed: {e}"))?
    .map_err(classify_error)
}

/// Download + install the Arabic font. `confirmed` is the explicit
/// per-operation consent from the UI dialog; the core refuses
/// without it. One download only — the standing engine-network
/// Settings policy is not changed.
#[tauri::command]
async fn arabic_font_install_network(
    state: tauri::State<'_, AppState>,
    confirmed: bool,
) -> Result<ArabicFontInstall, String> {
    let engine = state.manager.engine().clone();
    let data_dir = PathBuf::from(&state.portable.data_dir);
    tauri::async_runtime::spawn_blocking(move || {
        weavon_gui_core::fonts::install_arabic_network(&engine, &data_dir, confirmed)
    })
    .await
    .map_err(|e| format!("Arabic font download task failed: {e}"))?
    .map_err(classify_error)
}

/// Install the Arabic font from a user-chosen folder, fully offline
/// (engine verifies the pinned SHA-256; nothing installs on mismatch).
#[tauri::command]
async fn arabic_font_install_from_folder(
    state: tauri::State<'_, AppState>,
    from_dir: String,
) -> Result<ArabicFontInstall, String> {
    let engine = state.manager.engine().clone();
    let data_dir = PathBuf::from(&state.portable.data_dir);
    tauri::async_runtime::spawn_blocking(move || {
        weavon_gui_core::fonts::install_arabic_from_folder(
            &engine,
            &data_dir,
            &PathBuf::from(&from_dir),
        )
    })
    .await
    .map_err(|e| format!("Arabic font install task failed: {e}"))?
    .map_err(classify_error)
}

// ---------------------------------------------------------------------------
// Jobs
// ---------------------------------------------------------------------------

#[tauri::command]
fn submit_convert(state: tauri::State<'_, AppState>, req: ConvertRequest) -> Result<Job, String> {
    state_manager(&state)
        .submit_convert(req)
        .map_err(classify_error)
}

#[tauri::command]
fn submit_chunk(state: tauri::State<'_, AppState>, req: ChunkRequest) -> Result<Job, String> {
    state_manager(&state)
        .submit_chunk(req)
        .map_err(classify_error)
}

#[tauri::command]
fn get_job(state: tauri::State<'_, AppState>, id: String) -> Result<Option<Job>, String> {
    state_manager(&state)
        .db()
        .get_job(&id)
        .map_err(classify_error)
}

#[tauri::command]
fn list_jobs(state: tauri::State<'_, AppState>, limit: u32) -> Result<Vec<Job>, String> {
    state_manager(&state)
        .db()
        .list_jobs(limit.min(500))
        .map_err(classify_error)
}

#[tauri::command]
fn cancel_job(state: tauri::State<'_, AppState>, id: String) -> Result<bool, String> {
    state_manager(&state)
        .cancel_job(&id)
        .map_err(classify_error)
}

#[tauri::command]
fn retry_job(state: tauri::State<'_, AppState>, id: String) -> Result<Job, String> {
    state_manager(&state).retry_job(&id).map_err(classify_error)
}

// ---------------------------------------------------------------------------
// One-shot engine operations (synchronous, quick)
// ---------------------------------------------------------------------------

/// Diff with phase-D options (word-level toggle, author/date,
/// engine export to a file for docx/pdf). Async: exporting a PDF
/// diff renders through the embedded engine.
#[tauri::command]
async fn run_diff(
    state: tauri::State<'_, AppState>,
    req: DiffRequest,
) -> Result<DiffResult, String> {
    let engine = state.manager.engine().clone();
    tauri::async_runtime::spawn_blocking(move || {
        weavon_gui_core::deep_tools::run_diff_request(&engine, &req)
    })
    .await
    .map_err(|e| format!("diff task failed: {e}"))?
    .map_err(classify_error)
}

/// Deep redact (phase D): preview counts or write + optional
/// verify. Async like audit — it reads/converts the whole document.
#[tauri::command]
async fn redact_document(
    state: tauri::State<'_, AppState>,
    req: RedactRequest,
) -> Result<RedactResult, String> {
    let engine = state.manager.engine().clone();
    tauri::async_runtime::spawn_blocking(move || {
        weavon_gui_core::deep_tools::redact_document(&engine, &req)
    })
    .await
    .map_err(|e| format!("redact task failed: {e}"))?
    .map_err(classify_error)
}

#[tauri::command]
fn lint_document(
    state: tauri::State<'_, AppState>,
    path: String,
    options: Option<LintOptions>,
) -> Result<LintResult, String> {
    weavon_gui_core::deep_tools::lint_document_with_options(
        state.manager.engine(),
        PathBuf::from(&path).as_path(),
        &options.unwrap_or_default(),
    )
    .map_err(classify_error)
}

/// Export lint findings as SARIF 2.1.0 to a user-chosen file.
#[tauri::command]
fn lint_sarif_export(
    state: tauri::State<'_, AppState>,
    path: String,
    options: Option<LintOptions>,
    output_path: String,
) -> Result<SarifExportResult, String> {
    weavon_gui_core::deep_tools::lint_sarif_export(
        state.manager.engine(),
        PathBuf::from(&path).as_path(),
        &options.unwrap_or_default(),
        PathBuf::from(&output_path).as_path(),
    )
    .map_err(classify_error)
}

/// One inspect section tab: `meta` | `ast` | `extensions`.
#[tauri::command]
fn inspect_section(
    state: tauri::State<'_, AppState>,
    path: String,
    section: String,
) -> Result<InspectSectionResult, String> {
    weavon_gui_core::deep_tools::inspect_section(
        state.manager.engine(),
        PathBuf::from(&path).as_path(),
        &section,
    )
    .map_err(classify_error)
}

/// Conversion loss audit (`weavon audit`): what converting to the
/// target format would drop/degrade/flatten. Async + spawn_blocking:
/// it converts in memory, which can take a while on large files.
/// Informational only — it never blocks a conversion.
#[tauri::command]
async fn audit_document(
    state: tauri::State<'_, AppState>,
    req: AuditRequest,
) -> Result<AuditResult, String> {
    let engine = state.manager.engine().clone();
    tauri::async_runtime::spawn_blocking(move || {
        weavon_gui_core::audit::audit_document(&engine, &req)
    })
    .await
    .map_err(|e| format!("audit task failed: {e}"))?
    .map_err(classify_error)
}

/// Clean extraction (item 8): engine `extract` to Markdown / LLM
/// Markdown / JSON, with optional scanned-PDF OCR through the
/// backend-built fixed helper command (this app's own exe). Async:
/// OCR of a long scanned PDF takes a while.
#[tauri::command]
async fn extract_document(
    state: tauri::State<'_, AppState>,
    req: ExtractRequest,
) -> Result<ExtractResult, String> {
    let engine = state.manager.engine().clone();
    let helper_exe = std::env::current_exe()
        .map_err(|e| format!("cannot resolve this app's executable for the OCR helper: {e}"))?;
    tauri::async_runtime::spawn_blocking(move || {
        weavon_gui_core::extract::extract_document(&engine, &req, &helper_exe)
    })
    .await
    .map_err(|e| format!("extract task failed: {e}"))?
    .map_err(classify_error)
}

/// Read a PDF in the Reader (item 8): born-digital text layer as
/// Markdown with outline; scanned pages are reported, and OCR runs
/// only when the UI passes a language (explicit user action).
#[tauri::command]
async fn read_pdf_document(
    state: tauri::State<'_, AppState>,
    path: String,
    ocr_language: Option<String>,
) -> Result<ExtractResult, String> {
    let engine = state.manager.engine().clone();
    let helper_exe = std::env::current_exe()
        .map_err(|e| format!("cannot resolve this app's executable for the OCR helper: {e}"))?;
    tauri::async_runtime::spawn_blocking(move || {
        weavon_gui_core::extract::read_pdf_document(
            &engine,
            PathBuf::from(&path).as_path(),
            ocr_language.as_deref(),
            &helper_exe,
        )
    })
    .await
    .map_err(|e| format!("PDF read task failed: {e}"))?
    .map_err(classify_error)
}

/// Mail-merge dry-run preview (item 9): renders every data row and
/// reports the planned files + row errors, writing nothing. Async:
/// a large dataset renders in full before the report returns. Not
/// the Editor's document merge (`submit_merge`).
#[tauri::command]
async fn preview_mail_merge(
    state: tauri::State<'_, AppState>,
    req: MailMergeRequest,
) -> Result<MailMergeResult, String> {
    let engine = state.manager.engine().clone();
    tauri::async_runtime::spawn_blocking(move || {
        weavon_gui_core::mail_merge::preview_mail_merge(&engine, &req)
    })
    .await
    .map_err(|e| format!("mail merge preview task failed: {e}"))?
    .map_err(classify_error)
}

/// Submit the writing mail-merge run as a background job (item 9).
/// The UI only offers this after a dry-run preview of the same
/// request; the job stores the engine's JSON report in
/// `result_json`.
#[tauri::command]
fn submit_mail_merge(
    state: tauri::State<'_, AppState>,
    req: MailMergeRequest,
) -> Result<Job, String> {
    state_manager(&state)
        .submit_mail_merge(req)
        .map_err(classify_error)
}

/// Inspect a project folder / picked YAML file (item 10): our own
/// parse of `weavon.yaml` — profiles, targets, chapters and the
/// dangerous keys — plus the recorded trust state. The engine is
/// never run on an untrusted config.
#[tauri::command]
fn inspect_project(state: tauri::State<'_, AppState>, path: String) -> Result<ProjectInfo, String> {
    weavon_gui_core::project::inspect_project(state_manager(&state).db(), &path)
        .map_err(classify_error)
}

/// Grant/revoke trust for one `weavon.yaml`, bound to its exact
/// current bytes (SHA-256). Granting is the explicit user decision
/// that unlocks `--trust-config`/`--config` book/profile builds.
#[tauri::command]
fn set_project_trust(
    state: tauri::State<'_, AppState>,
    config_path: String,
    trusted: bool,
) -> Result<ProjectInfo, String> {
    weavon_gui_core::project::set_trust(state_manager(&state).db(), &config_path, trusted)
        .map_err(classify_error)
}

/// Submit a project build job (item 10): book multi-target,
/// profile batch (both trusted-config only), or plain batch
/// (`--no-config`, no trust needed).
#[tauri::command]
fn submit_project_build(
    state: tauri::State<'_, AppState>,
    req: ProjectBuildRequest,
) -> Result<Job, String> {
    state_manager(&state)
        .submit_project_build(req)
        .map_err(classify_error)
}

/// The engine's real `build --emit-llms-txt` (item 8) over chosen
/// documents into a chosen folder.
#[tauri::command]
async fn emit_llms_txt(
    state: tauri::State<'_, AppState>,
    req: EmitLlmsTxtRequest,
) -> Result<EmitLlmsTxtResult, String> {
    let engine = state.manager.engine().clone();
    tauri::async_runtime::spawn_blocking(move || {
        weavon_gui_core::extract::emit_llms_txt(&engine, &req)
    })
    .await
    .map_err(|e| format!("llms.txt task failed: {e}"))?
    .map_err(classify_error)
}

/// Start (or return the running) live watch session (item 11):
/// the engine re-converts on every dependency change until the
/// user stops it. Not a job — no timeout, no DB row.
#[tauri::command]
fn live_start_watch(
    state: tauri::State<'_, AppState>,
    req: WatchRequest,
) -> Result<LiveSession, String> {
    state.live.start_watch(&req).map_err(classify_error)
}

/// Start (or return the running) live preview session (item 11).
/// Blocks on a worker thread until the validated loopback URL is
/// announced. Slides needs `acknowledge_network` (unpkg).
#[tauri::command]
async fn live_start_preview(
    state: tauri::State<'_, AppState>,
    req: PreviewRequest,
) -> Result<LiveSession, String> {
    let live = Arc::clone(&state.live);
    tauri::async_runtime::spawn_blocking(move || live.start_preview(&req))
        .await
        .map_err(|e| format!("preview task failed: {e}"))?
        .map_err(classify_error)
}

#[tauri::command]
async fn live_stop(state: tauri::State<'_, AppState>, id: String) -> Result<LiveSession, String> {
    let live = Arc::clone(&state.live);
    tauri::async_runtime::spawn_blocking(move || live.stop(&id))
        .await
        .map_err(|e| format!("live stop task failed: {e}"))?
        .map_err(classify_error)
}

#[tauri::command]
fn live_list(state: tauri::State<'_, AppState>) -> Vec<LiveSession> {
    state.live.list()
}

/// Editor → preview scroll sync (`POST /sync` via the backend;
/// the frontend never supplies a URL or port).
#[tauri::command]
async fn live_sync_line(
    state: tauri::State<'_, AppState>,
    id: String,
    line: u32,
) -> Result<(), String> {
    let live = Arc::clone(&state.live);
    tauri::async_runtime::spawn_blocking(move || live.sync_line(&id, line))
        .await
        .map_err(|e| format!("preview sync task failed: {e}"))?
        .map_err(classify_error)
}

/// Preview → editor cursor (`GET /cursor` via the backend).
#[tauri::command]
async fn live_cursor(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<PreviewCursor, String> {
    let live = Arc::clone(&state.live);
    tauri::async_runtime::spawn_blocking(move || live.cursor(&id))
        .await
        .map_err(|e| format!("preview cursor task failed: {e}"))?
        .map_err(classify_error)
}

/// Open a running preview in the default browser. The URL comes
/// from the session and is re-validated as strict loopback in
/// core before the opener sees it; `--open` is never passed to
/// the engine.
#[tauri::command]
fn live_open_preview(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<String, String> {
    let url = state.live.preview_url(&id)?;
    app.opener()
        .open_url(url.clone(), None::<&str>)
        .map_err(|e| format!("cannot open preview: {e}"))?;
    Ok(url).map_err(classify_error)
}

#[tauri::command]
fn inspect_document(
    state: tauri::State<'_, AppState>,
    path: String,
) -> Result<InspectResult, String> {
    jobs::ops::inspect_document(state.manager.engine(), PathBuf::from(&path).as_path())
        .map_err(classify_error)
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
    .map_err(classify_error)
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
    .map_err(classify_error)
}

#[tauri::command]
fn format_preview(
    state: tauri::State<'_, AppState>,
    path: String,
    options: Option<FormatOptions>,
) -> Result<FormatPreviewResult, String> {
    weavon_gui_core::deep_tools::format_preview_with_options(
        state.manager.engine(),
        PathBuf::from(&path).as_path(),
        &options.unwrap_or_default(),
    )
    .map_err(classify_error)
}

#[tauri::command]
fn render_preview(
    state: tauri::State<'_, AppState>,
    req: RenderPreviewRequest,
) -> Result<PreviewResult, String> {
    jobs::ops::render_preview_html(
        state.manager.engine(),
        PathBuf::from(&req.input_path).as_path(),
        &req.from_format,
        req.diagrams,
        req.charts,
    )
    .map_err(classify_error)
}

// ---------------------------------------------------------------------------
// Settings / presets / recent / library
// ---------------------------------------------------------------------------

#[tauri::command]
fn get_settings(state: tauri::State<'_, AppState>) -> Result<Settings, String> {
    state_manager(&state)
        .db()
        .get_settings()
        .map_err(classify_error)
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

/// Bring the main window back: unminimize, show, focus. Used by the
/// global hotkey, the tray icon/menu, and single-instance forwarding,
/// so every "come back" path behaves identically.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// Show/focus the main window, or hide it when it is already the
/// focused foreground window — the global-hotkey / tray-menu toggle.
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
        show_main_window(app);
    }
}

// ---------------------------------------------------------------------------
// System tray + single-instance file forwarding
//
// Built and driven from Rust only: the frontend is granted no tray or
// single-instance capability permissions (minimum permissions). The
// only frontend touchpoints are the existing command bridge
// (`take_pending_open_files`) and two plain events it listens for
// ("open-files", "navigate"), which carry no new privileges.
// ---------------------------------------------------------------------------

#[cfg(not(any(target_os = "android", target_os = "ios")))]
const TRAY_ID: &str = "main-tray";

/// Queue real files for the frontend to open and notify it. Paths that
/// are not existing files (stale association target, mistyped argument)
/// are dropped here so the UI never has to error on them.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn queue_open_files(app: &tauri::AppHandle, paths: Vec<String>) {
    let files: Vec<String> = paths
        .into_iter()
        .filter(|path| std::path::Path::new(path).is_file())
        .collect();
    if files.is_empty() {
        return;
    }
    if let Some(state) = app.try_state::<AppState>() {
        state
            .pending_open_files
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .extend(files);
    }
    // Signal only; the frontend drains the queue through the command,
    // which also covers the first-launch race (event fired before the
    // frontend subscribed, queue still holds the files).
    let _ = app.emit("open-files", ());
}

/// Drain the queued launch/second-launch file paths (see
/// `queue_open_files`). Called by the frontend on startup and whenever
/// the "open-files" event fires.
#[tauri::command]
fn take_pending_open_files(state: tauri::State<'_, AppState>) -> Vec<String> {
    std::mem::take(
        &mut *state
            .pending_open_files
            .lock()
            .unwrap_or_else(|e| e.into_inner()),
    )
}

/// Build the tray context menu in `language` ("ar" / "en"). Tauri tray
/// menus are native menus with fixed label strings, so localization is
/// a rebuild: `save_settings` calls `refresh_tray_language` whenever
/// the language setting changes, and startup builds with the stored
/// language. No restart needed.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn build_tray_menu(
    app: &tauri::AppHandle,
    language: &str,
) -> Result<tauri::menu::Menu<tauri::Wry>, String> {
    let labels = weavon_gui_core::tray::tray_labels(language);
    let show_hide =
        tauri::menu::MenuItem::with_id(app, "tray_show_hide", labels.show_hide, true, None::<&str>)
            .map_err(|e| format!("could not build tray menu: {e}"))?;
    let open_convert = tauri::menu::MenuItem::with_id(
        app,
        "tray_open_convert",
        labels.open_convert,
        true,
        None::<&str>,
    )
    .map_err(|e| format!("could not build tray menu: {e}"))?;
    let separator = tauri::menu::PredefinedMenuItem::separator(app)
        .map_err(|e| format!("could not build tray menu: {e}"))?;
    let quit = tauri::menu::MenuItem::with_id(app, "tray_quit", labels.quit, true, None::<&str>)
        .map_err(|e| format!("could not build tray menu: {e}"))?;
    tauri::menu::Menu::with_items(app, &[&show_hide, &open_convert, &separator, &quit])
        .map_err(|e| format!("could not build tray menu: {e}"))
}

/// Rebuild the tray menu + tooltip in a new language. Best-effort: a
/// failure is logged and the previous (still working) menu stays.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn refresh_tray_language(app: &tauri::AppHandle, language: &str) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return;
    };
    match build_tray_menu(app, language) {
        Ok(menu) => {
            if let Err(e) = tray.set_menu(Some(menu)) {
                eprintln!("weavon-GUI: could not update tray menu language: {e}");
            }
            let _ = tray.set_tooltip(Some(weavon_gui_core::tray::tray_labels(language).tooltip));
        }
        Err(e) => eprintln!("weavon-GUI: could not rebuild tray menu: {e}"),
    }
}

/// Create the system-tray icon. Left-click shows/focuses the window;
/// right-click opens the menu (Show/Hide, Open Convert, Quit). Quit
/// always exits for real, even when close-to-tray is enabled — it is
/// the guaranteed way out. Failure is returned (and logged by the
/// caller), never swallowed: without a tray, close/minimize fall back
/// to their normal behaviour instead of hiding the window.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn setup_tray(app: &tauri::AppHandle, language: &str) -> Result<(), String> {
    let labels = weavon_gui_core::tray::tray_labels(language);
    let menu = build_tray_menu(app, language)?;
    // The tray variant of Ahmed's logo (document cut by a diagonal
    // band): solid black document + grey band + white outline, so it
    // stays visible on both light and dark Windows taskbars — the
    // plain black OS icon would vanish on a dark taskbar. Embedded as
    // raw 48x48 RGBA (decoded from icons.b64.json by prepare-icons,
    // like the OS icons) so no image-decoding dependency is needed.
    // Source: src/assets/logo-tray.svg.
    let icon = tauri::image::Image::new(include_bytes!("../icons/tray.rgba"), 48, 48);
    tauri::tray::TrayIconBuilder::with_id(TRAY_ID)
        .icon(icon)
        .tooltip(labels.tooltip)
        .menu(&menu)
        // Left-click is "come back" (show/focus), not the menu.
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "tray_show_hide" => toggle_main_window(app),
            "tray_open_convert" => {
                show_main_window(app);
                let _ = app.emit("navigate", "convert");
            }
            // Always a real exit, close-to-tray setting or not.
            "tray_quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let tauri::tray::TrayIconEvent::Click {
                button: tauri::tray::MouseButton::Left,
                button_state: tauri::tray::MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        })
        .build(app)
        .map_err(|e| format!("could not create the system tray icon: {e}"))?;
    Ok(())
}

/// Storage layout for this run (portable vs installed vs fallback).
#[tauri::command]
fn get_portable_status(state: tauri::State<'_, AppState>) -> PortableStatus {
    state.portable.clone()
}

// ---------------------------------------------------------------------------
// Autostart (start with Windows) + update check (item 15)
//
// Autostart is driven from Rust only through the official plugin: the
// frontend gets no autostart capability permissions, it only calls
// these two commands. The OS registration (`is_enabled()`) is the
// source of truth; the persisted setting is a mirror. The update
// check is notification-only — it never downloads or installs, and
// the engine pin is never upgraded by it (see core `updates`).
// ---------------------------------------------------------------------------

fn autostart_supported() -> bool {
    cfg!(not(any(target_os = "android", target_os = "ios")))
}

/// Live autostart state for Settings. A query failure is reported in
/// `error`, never dressed up as "disabled".
#[tauri::command]
fn get_autostart_status(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
) -> AutostartStatus {
    let portable = state.portable.is_portable();
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        match app.autolaunch().is_enabled() {
            Ok(enabled) => AutostartStatus {
                supported: true,
                enabled,
                portable,
                error: None,
            },
            Err(e) => AutostartStatus {
                supported: true,
                enabled: false,
                portable,
                error: Some(format!("could not read the Windows autostart state: {e}")),
            },
        }
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = &app;
        return AutostartStatus {
            supported: false,
            enabled: false,
            portable,
            error: None,
        };
    }
}

/// Enable/disable start-with-Windows. The OS registration happens
/// first and is verified by reading it back; only then is the mirror
/// setting persisted. Enabling from a portable run is refused (core
/// `autostart::check_autostart_change`); disabling always works.
#[tauri::command]
fn set_autostart(
    app: tauri::AppHandle,
    state: tauri::State<'_, AppState>,
    enabled: bool,
) -> Result<AutostartStatus, String> {
    if !autostart_supported() {
        return Err(classify_error(
            "start with Windows is not supported on this platform".to_string(),
        ));
    }
    weavon_gui_core::autostart::check_autostart_change(enabled, state.portable.is_portable())?;
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        let manager = app.autolaunch();
        if enabled {
            manager
                .enable()
                .map_err(|e| format!("could not enable start with Windows: {e}"))?;
        } else {
            manager
                .disable()
                .map_err(|e| format!("could not disable start with Windows: {e}"))?;
        }
        let actual = manager
            .is_enabled()
            .map_err(|e| format!("could not verify the Windows autostart state: {e}"))?;
        if actual != enabled {
            return Err(classify_error(format!(
                "Windows autostart state did not change (still {})",
                if actual { "enabled" } else { "disabled" }
            )));
        }
        // Persist the mirror. If that fails, roll the OS registration
        // back so the two never disagree silently.
        let db = state_manager(&state).db().clone();
        let mut settings = db.get_settings()?;
        settings.autostart_enabled = enabled;
        if let Err(e) = db.save_settings(&settings) {
            let _ = if enabled {
                manager.disable()
            } else {
                manager.enable()
            };
            return Err(classify_error(format!(
                "autostart changed but the setting could not be saved (rolled back): {e}"
            )));
        }
        Ok(AutostartStatus {
            supported: true,
            enabled: actual,
            portable: state.portable.is_portable(),
            error: None,
        })
    }
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        let _ = &app;
        return Err(classify_error(
            "start with Windows is not supported on this platform".to_string(),
        ));
    }
}

/// Stored last update-check result + when it ran (Unix seconds), so
/// Settings can show the last result without any network call and
/// the periodic gate can enforce the daily interval.
#[derive(serde::Serialize, serde::Deserialize)]
struct StoredUpdateCheck {
    checked_unix: i64,
    result: UpdateCheckResult,
}

fn load_stored_update_check(state: &AppState) -> Option<StoredUpdateCheck> {
    let raw = state
        .manager
        .db()
        .get_setting_value(weavon_gui_core::updates::LAST_CHECK_KEY)
        .ok()??;
    serde_json::from_str(&raw).ok()
}

/// The last update-check result, if any. No network.
#[tauri::command]
fn get_last_update_check(state: tauri::State<'_, AppState>) -> Option<UpdateCheckResult> {
    load_stored_update_check(&state).map(|stored| stored.result)
}

/// Check GitHub for the latest app/engine releases (notify only —
/// nothing is downloaded or installed, and the engine pin never
/// changes). A manual call (`periodic: false`) is consented by the
/// Settings button press. A periodic call is refused unless the
/// separate opt-in setting is on, and returns the cached result
/// without network when the daily interval has not elapsed.
#[tauri::command]
async fn check_for_updates(
    state: tauri::State<'_, AppState>,
    periodic: bool,
) -> Result<UpdateCheckResult, String> {
    let now_unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    if periodic {
        let settings = state_manager(&state).db().get_settings()?;
        if !settings.periodic_update_check {
            return Err(classify_error(
                "periodic update checks are off (enable them in Settings first)".to_string(),
            ));
        }
        if let Some(stored) = load_stored_update_check(&state)
            && !weavon_gui_core::updates::periodic_due(Some(stored.checked_unix), now_unix)
        {
            return Ok(stored.result);
        }
    }
    let result = tauri::async_runtime::spawn_blocking(|| {
        weavon_gui_core::updates::check_for_updates(env!("CARGO_PKG_VERSION"))
    })
    .await
    .map_err(|e| format!("update check task failed: {e}"))?;
    let stored = StoredUpdateCheck {
        checked_unix: now_unix,
        result: result.clone(),
    };
    if let Ok(json) = serde_json::to_string(&stored) {
        // Best-effort cache: a failed cache write must not fail a
        // check the user just watched succeed.
        let _ = state
            .manager
            .db()
            .set_setting_value(weavon_gui_core::updates::LAST_CHECK_KEY, &json);
    }
    Ok(result).map_err(classify_error)
}

/// Open the fixed GitHub releases page for `target` ("app" /
/// "engine") in the default browser. The URL is built in core from
/// hard-coded repositories — no frontend-supplied URL is trusted.
#[tauri::command]
fn open_releases_page(app: tauri::AppHandle, target: String) -> Result<(), String> {
    let url = weavon_gui_core::updates::releases_page_url(&target)
        .ok_or_else(|| format!("unknown releases target: {target:?}"))?;
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| format!("cannot open releases page: {e}"))
        .map_err(classify_error)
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
    settings.global_hotkey = weavon_gui_core::hotkey::normalize_shortcut(&settings.global_hotkey)
        .map_err(classify_error)?;
    // Enum-like fields are validated against the UI's allowlists so a
    // bad value cannot be persisted and silently fall back elsewhere.
    for (field, value, allowed) in [
        (
            "theme",
            settings.theme.as_str(),
            &["system", "dark", "amoled", "light"][..],
        ),
        ("language", settings.language.as_str(), &["en", "ar"][..]),
        (
            "density",
            settings.density.as_str(),
            &["comfortable", "compact"][..],
        ),
    ] {
        if !allowed.contains(&value) {
            return Err(classify_error(format!(
                "invalid {field} setting: {value:?}"
            )));
        }
    }
    let accent = settings.accent.trim();
    let accent_ok = accent == "indigo"
        || (accent.len() == 7
            && accent.starts_with('#')
            && accent[1..].chars().all(|c| c.is_ascii_hexdigit()));
    if !accent_ok {
        return Err(classify_error(format!(
            "invalid accent setting: {:?}",
            settings.accent
        )));
    }

    let db = state_manager(&state).db().clone();
    let old = db.get_settings().map_err(classify_error)?;
    // The autostart mirror is owned solely by `set_autostart` (which
    // registers with the OS first); a whole-object settings save must
    // never desync it from the OS registration (APP-7).
    settings.autostart_enabled = old.autostart_enabled;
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

    if needs_apply
        && let Err(e) = apply_hotkey(
            &app,
            settings.global_hotkey_enabled,
            &settings.global_hotkey,
        )
    {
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
        return Err(classify_error(e));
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
        return Err(classify_error(e));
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
    // Engine network policy reaches the live job worker immediately
    // (shared flag on the engine clones); no restart needed.
    state
        .manager
        .set_allow_engine_network(settings.allow_engine_network);
    // Tray menu labels are native strings: rebuild them in the new
    // language immediately, no restart needed.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    if old.language != settings.language {
        refresh_tray_language(&app, &settings.language);
    }
    Ok(()).map_err(classify_error)
}

#[tauri::command]
fn list_presets(state: tauri::State<'_, AppState>) -> Result<Vec<Preset>, String> {
    state_manager(&state)
        .db()
        .list_presets()
        .map_err(classify_error)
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
    Ok(preset).map_err(classify_error)
}

#[tauri::command]
fn delete_preset(state: tauri::State<'_, AppState>, id: String) -> Result<bool, String> {
    state_manager(&state)
        .db()
        .delete_preset(&id)
        .map_err(classify_error)
}

#[tauri::command]
fn list_recent(state: tauri::State<'_, AppState>, limit: u32) -> Result<Vec<RecentFile>, String> {
    state_manager(&state)
        .db()
        .list_recent(limit.min(500))
        .map_err(classify_error)
}

#[tauri::command]
fn list_library(state: tauri::State<'_, AppState>) -> Result<Vec<LibraryItem>, String> {
    state_manager(&state)
        .db()
        .list_library()
        .map_err(classify_error)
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
    Ok(item).map_err(classify_error)
}

#[tauri::command]
fn remove_library_item(state: tauri::State<'_, AppState>, id: String) -> Result<bool, String> {
    state_manager(&state)
        .db()
        .remove_library_item(&id)
        .map_err(classify_error)
}

// ---------------------------------------------------------------------------
// Files
// ---------------------------------------------------------------------------

/// Editor/read cap: ~2 MiB. Reads never allocate past it (APP-3).
const MAX_DOCUMENT_BYTES: usize = 2 * 1024 * 1024;

/// Read a text file, capped at ~2 MB (`truncated = true` beyond that).
#[tauri::command]
fn read_text_file(path: String) -> Result<TextFileContent, String> {
    let doc = weavon_gui_core::documents::read_document_capped(
        PathBuf::from(&path).as_path(),
        MAX_DOCUMENT_BYTES,
    )
    .map_err(classify_error)?;
    Ok(TextFileContent {
        content: doc.content,
        truncated: doc.truncated,
    })
}

#[tauri::command]
fn reveal_in_folder(app: tauri::AppHandle, path: String) -> Result<(), String> {
    app.opener()
        .reveal_item_in_dir(path)
        .map_err(|e| format!("cannot reveal in folder: {e}"))
        .map_err(classify_error)
}

#[tauri::command]
fn open_file(app: tauri::AppHandle, path: String) -> Result<(), String> {
    // Defence in depth (APP-11): outputs are documents; never launch
    // an executable/script a conversion output path happens to name.
    let ext = PathBuf::from(&path)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if [
        "exe", "bat", "cmd", "com", "scr", "msi", "lnk", "ps1", "vbs", "js", "jse", "wsf", "wsh",
        "hta", "jar", "reg",
    ]
    .contains(&ext.as_str())
    {
        return Err(classify_error(format!(
            "refusing to open an executable file: {path}"
        )));
    }
    app.opener()
        .open_path(path, None::<&str>)
        .map_err(|e| format!("cannot open file: {e}"))
        .map_err(classify_error)
}

// ---------------------------------------------------------------------------
// Documents (Phase 2)
// ---------------------------------------------------------------------------

/// Read a document, capped at ~2 MB. `read_only` is true when the
/// file is larger than the cap or not valid UTF-8: the returned text
/// is then partial/lossy and must never be written back (APP-1).
/// `hash` is the FNV-1a hash of the returned text; for an editable
/// document it is the guard `save_document` verifies before writing.
#[tauri::command]
fn get_document(path: String) -> Result<DocumentContent, String> {
    let doc = weavon_gui_core::documents::read_document_capped(
        PathBuf::from(&path).as_path(),
        MAX_DOCUMENT_BYTES,
    )
    .map_err(classify_error)?;
    Ok(DocumentContent {
        content: doc.content,
        hash: doc.hash,
        truncated: doc.truncated,
        read_only: doc.read_only,
    })
}

/// Save an edited document. `expected_hash` is the hash from when it
/// was loaded (or last saved): if the file changed on disk since,
/// grew past the cap, or is not valid UTF-8, the save is refused
/// and nothing is written (APP-1/FE-2).
#[tauri::command]
fn save_document(path: String, content: String, expected_hash: String) -> Result<String, String> {
    weavon_gui_core::documents::write_document_guarded(
        PathBuf::from(&path).as_path(),
        &content,
        &expected_hash,
        MAX_DOCUMENT_BYTES,
    )
    .map_err(classify_error)
}

/// Plain write for exports to a user-picked target (the save dialog
/// is the overwrite consent there). Editor saves use the guarded
/// `save_document` instead and can never take this path.
#[tauri::command]
fn write_text_file(path: String, content: String) -> Result<String, String> {
    weavon_gui_core::documents::write_document(PathBuf::from(&path).as_path(), &content)
        .map_err(classify_error)
}

#[tauri::command]
fn render_markdown_text(
    state: tauri::State<'_, AppState>,
    text: String,
    from_format: String,
    diagrams: Option<bool>,
    charts: Option<bool>,
) -> Result<PreviewResult, String> {
    jobs::ops::render_markdown_text_op(
        state.manager.engine(),
        &text,
        &from_format,
        diagrams.unwrap_or(false),
        charts.unwrap_or(false),
    )
    .map_err(classify_error)
}

#[tauri::command]
fn get_document_outline(path: String) -> Result<Vec<Heading>, String> {
    let (content, _) = weavon_gui_core::documents::read_document(PathBuf::from(&path).as_path())?;
    Ok(weavon_gui_core::markdown::extract_outline(&content)).map_err(classify_error)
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
        read_only: false,
    })
}

#[tauri::command]
fn parse_frontmatter(path: String) -> Result<Frontmatter, String> {
    let (content, _) = weavon_gui_core::documents::read_document(PathBuf::from(&path).as_path())?;
    let (fields, raw) = weavon_gui_core::markdown::parse_frontmatter_fields(&content);
    Ok(Frontmatter { fields, raw }).map_err(classify_error)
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
    Ok(true).map_err(classify_error)
}

#[tauri::command]
fn list_snapshots(
    state: tauri::State<'_, AppState>,
    path: String,
) -> Result<Vec<SnapshotInfo>, String> {
    state_manager(&state)
        .db()
        .list_snapshots(&path)
        .map_err(classify_error)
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
    .map_err(classify_error)
}

#[tauri::command]
fn restore_snapshot(state: tauri::State<'_, AppState>, id: String) -> Result<bool, String> {
    weavon_gui_core::documents::restore_snapshot(state_manager(&state).db(), &id)
        .map_err(classify_error)
}

// ---------------------------------------------------------------------------
// Collections / library extras (Phase 2)
// ---------------------------------------------------------------------------

#[tauri::command]
fn list_collections(state: tauri::State<'_, AppState>) -> Result<Vec<Collection>, String> {
    state_manager(&state)
        .db()
        .list_collections()
        .map_err(classify_error)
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
    Ok(collection).map_err(classify_error)
}

#[tauri::command]
fn delete_collection(state: tauri::State<'_, AppState>, id: String) -> Result<bool, String> {
    state_manager(&state)
        .db()
        .delete_collection(&id)
        .map_err(classify_error)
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
        .map_err(classify_error)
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
        .map_err(classify_error)
}

#[tauri::command]
fn tag_library_item(
    state: tauri::State<'_, AppState>,
    id: String,
    tag: String,
) -> Result<bool, String> {
    state_manager(&state)
        .db()
        .tag_library_item(&id, &tag)
        .map_err(classify_error)
}

#[tauri::command]
fn untag_library_item(
    state: tauri::State<'_, AppState>,
    id: String,
    tag: String,
) -> Result<bool, String> {
    state_manager(&state)
        .db()
        .untag_library_item(&id, &tag)
        .map_err(classify_error)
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
        .map_err(classify_error)
}

#[tauri::command]
fn list_templates(state: tauri::State<'_, AppState>) -> Result<Vec<UserTemplate>, String> {
    state_manager(&state)
        .db()
        .list_templates()
        .map_err(classify_error)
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
    Ok(template).map_err(classify_error)
}

#[tauri::command]
fn delete_template(state: tauri::State<'_, AppState>, id: String) -> Result<bool, String> {
    state_manager(&state)
        .db()
        .delete_template(&id)
        .map_err(classify_error)
}

/// Write a user template's content to `dir/name` and return the full path.
#[tauri::command]
fn apply_template(
    state: tauri::State<'_, AppState>,
    id: String,
    dir: String,
    name: String,
) -> Result<String, String> {
    // Reject separators, Windows reserved device names, trailing
    // dot/space (Win32 strips them, writing a different file than
    // shown), ':' (alternate data streams) and overlong names.
    let stem = name.split('.').next().unwrap_or("").to_uppercase();
    let reserved = matches!(
        stem.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    );
    if name.trim().is_empty()
        || name.contains('/')
        || name.contains('\\')
        || name.contains(':')
        || name.contains('\0')
        || name == "."
        || name == ".."
        || name.ends_with('.')
        || name.ends_with(' ')
        || name.chars().count() > 200
        || reserved
    {
        return Err(classify_error(format!(
            "invalid template output file name: {name:?}"
        )));
    }
    let template = state_manager(&state)
        .db()
        .get_template(&id)
        .map_err(classify_error)?
        .ok_or_else(|| classify_error(format!("template not found: {id}")))?;
    let dir = PathBuf::from(&dir);
    std::fs::create_dir_all(&dir)
        .map_err(|e| classify_error(format!("cannot create directory {}: {e}", dir.display())))?;
    let out = dir.join(&name);
    if out.exists() {
        return Err(classify_error(format!(
            "output already exists: {}",
            out.display()
        )));
    }
    weavon_gui_core::documents::write_document(&out, &template.content).map_err(classify_error)?;
    Ok(out.display().to_string())
}

// ---------------------------------------------------------------------------
// Merge / split / build jobs (Phase 2)
// ---------------------------------------------------------------------------

#[tauri::command]
fn submit_merge(state: tauri::State<'_, AppState>, req: MergeRequest) -> Result<Job, String> {
    state_manager(&state)
        .submit_merge(req)
        .map_err(classify_error)
}

#[tauri::command]
fn submit_split(state: tauri::State<'_, AppState>, req: SplitRequest) -> Result<Job, String> {
    state_manager(&state)
        .submit_split(req)
        .map_err(classify_error)
}

#[tauri::command]
fn submit_build(state: tauri::State<'_, AppState>, req: BuildRequest) -> Result<Job, String> {
    state_manager(&state)
        .submit_build(req)
        .map_err(classify_error)
}

// ---------------------------------------------------------------------------
// Watch folders (Phase 2)
// ---------------------------------------------------------------------------

#[tauri::command]
fn list_watch_folders(state: tauri::State<'_, AppState>) -> Result<Vec<WatchFolder>, String> {
    state_manager(&state)
        .db()
        .list_watch_folders()
        .map_err(classify_error)
}

#[tauri::command]
fn add_watch_folder(
    state: tauri::State<'_, AppState>,
    path: String,
) -> Result<WatchFolder, String> {
    let dir = PathBuf::from(&path);
    if !dir.is_dir() {
        return Err(classify_error(format!(
            "watch folder is not a directory: {path}"
        )));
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
    Ok(folder).map_err(classify_error)
}

#[tauri::command]
fn remove_watch_folder(state: tauri::State<'_, AppState>, id: String) -> Result<bool, String> {
    state_manager(&state)
        .db()
        .delete_watch_folder(&id)
        .map_err(classify_error)
}

#[tauri::command]
fn scan_watch_folder(
    state: tauri::State<'_, AppState>,
    id: String,
) -> Result<Vec<WatchEvent>, String> {
    weavon_gui_core::watch::scan_watch_folder(state_manager(&state).db(), &id)
        .map_err(classify_error)
}

// ---------------------------------------------------------------------------
// Workflows (Phase 2)
// ---------------------------------------------------------------------------

#[tauri::command]
fn list_workflows(state: tauri::State<'_, AppState>) -> Result<Vec<WorkflowDef>, String> {
    state_manager(&state)
        .db()
        .list_workflows()
        .map_err(classify_error)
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
    Ok(def).map_err(classify_error)
}

#[tauri::command]
fn delete_workflow(state: tauri::State<'_, AppState>, id: String) -> Result<bool, String> {
    state_manager(&state)
        .db()
        .delete_workflow(&id)
        .map_err(classify_error)
}

#[tauri::command]
fn run_workflow(
    state: tauri::State<'_, AppState>,
    id: String,
    ai_consent: bool,
) -> Result<Job, String> {
    state_manager(&state)
        .submit_workflow(&id, ai_consent)
        .map_err(classify_error)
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
    .map_err(classify_error)
}

#[tauri::command]
fn import_backup(state: tauri::State<'_, AppState>, path: String) -> Result<BackupSummary, String> {
    weavon_gui_core::backup::import_backup(
        state_manager(&state).db(),
        PathBuf::from(&path).as_path(),
    )
    .map_err(classify_error)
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
    state_manager(&state)
        .submit_ocr(req)
        .map_err(classify_error)
}

#[tauri::command]
fn citation_keys(bib_path: String) -> Result<Vec<CitationKey>, String> {
    weavon_gui_core::citations::citation_keys(PathBuf::from(&bib_path).as_path())
        .map_err(classify_error)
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
    .map_err(classify_error)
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
    .map_err(classify_error)
}

/// Deep citeproc (item 13): local cross-check, lockfile display,
/// update plan for the consent dialog, and the deep render. The
/// check/plan/lockfile reads touch neither network nor writes; the
/// render's update mode refuses without per-operation consent.
#[tauri::command]
fn citation_check(
    input_path: String,
    bib_paths: Vec<String>,
    lockfile_path: Option<String>,
) -> Result<CitationCheck, String> {
    let bibs: Vec<PathBuf> = bib_paths.iter().map(PathBuf::from).collect();
    weavon_gui_core::citations::check_citations(
        PathBuf::from(&input_path).as_path(),
        &bibs,
        lockfile_path.as_deref().map(PathBuf::from).as_deref(),
    )
    .map_err(classify_error)
}

#[tauri::command]
fn citation_lockfile(lockfile_path: String) -> Result<CitationLockfile, String> {
    weavon_gui_core::citations::read_lockfile(PathBuf::from(&lockfile_path).as_path())
        .map_err(classify_error)
}

#[tauri::command]
fn citation_update_plan(
    input_path: String,
    lockfile_path: String,
) -> Result<CitationUpdatePlan, String> {
    weavon_gui_core::citations::citation_update_plan(
        PathBuf::from(&input_path).as_path(),
        PathBuf::from(&lockfile_path).as_path(),
    )
    .map_err(classify_error)
}

#[tauri::command]
fn render_citations_deep(
    state: tauri::State<'_, AppState>,
    req: RenderCitationsRequest,
) -> Result<RenderCitationsResult, String> {
    weavon_gui_core::citations::render_citations_deep(state.manager.engine(), &req)
        .map_err(classify_error)
}

#[tauri::command]
fn regex_preview(
    path: String,
    pattern: String,
    replacement: String,
) -> Result<RegexPreviewResult, String> {
    let (content, _) = weavon_gui_core::documents::read_document(PathBuf::from(&path).as_path())?;
    weavon_gui_core::regex_tools::preview_replacement(&content, &pattern, &replacement)
        .map_err(classify_error)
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
    .map_err(classify_error)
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
    .map_err(classify_error)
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
    .map_err(classify_error)
}

#[tauri::command]
fn sanitize_preview(path: String) -> Result<SanitizeResult, String> {
    let (content, _) = weavon_gui_core::documents::read_document(PathBuf::from(&path).as_path())?;
    Ok(weavon_gui_core::sanitize::sanitize_html(&content)).map_err(classify_error)
}

#[tauri::command]
fn sanitize_apply(path: String) -> Result<SanitizeResult, String> {
    let file = PathBuf::from(&path);
    let (content, _) = weavon_gui_core::documents::read_document(file.as_path())?;
    let result = weavon_gui_core::sanitize::sanitize_html(&content);
    if result.changed {
        weavon_gui_core::documents::write_document(file.as_path(), &result.sanitized)?;
    }
    Ok(result).map_err(classify_error)
}

#[tauri::command]
fn package_repo(state: tauri::State<'_, AppState>, req: PackageRepoRequest) -> Result<Job, String> {
    state_manager(&state)
        .submit_package_repo(req)
        .map_err(classify_error)
}

#[tauri::command]
fn search_fulltext(
    state: tauri::State<'_, AppState>,
    query: String,
    limit: u32,
) -> Result<Vec<SearchResult>, String> {
    weavon_gui_core::search::search_fulltext(state_manager(&state).db(), &query, limit)
        .map_err(classify_error)
}

#[tauri::command]
fn search_reindex(state: tauri::State<'_, AppState>) -> Result<SearchIndexStats, String> {
    weavon_gui_core::search::reindex(state_manager(&state).db()).map_err(classify_error)
}

#[tauri::command]
fn ai_list_providers(state: tauri::State<'_, AppState>) -> Result<Vec<AiProvider>, String> {
    weavon_gui_core::ai::list_providers(state_manager(&state).db()).map_err(classify_error)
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
    .map_err(classify_error)
}

#[tauri::command]
fn ai_delete_key(provider_id: String) -> Result<bool, String> {
    let store = KeyringSecretStore::new();
    weavon_gui_core::ai::delete_provider_key(&store, &provider_id).map_err(classify_error)
}

#[tauri::command]
fn ai_key_status(provider_id: String) -> Result<AiKeyStatus, String> {
    let store = KeyringSecretStore::new();
    weavon_gui_core::ai::key_status(&store, &provider_id).map_err(classify_error)
}

#[tauri::command]
fn ai_diagnostics(state: tauri::State<'_, AppState>) -> Result<AiDiagnostics, String> {
    weavon_gui_core::ai::ai_diagnostics(state_manager(&state).db()).map_err(classify_error)
}

/// Async + spawn_blocking: a real provider call is blocking HTTP and
/// must never freeze the UI thread. The key is read from the OS
/// credential store inside the core call, at call time only.
#[tauri::command]
async fn ai_preview_edit(
    state: tauri::State<'_, AppState>,
    provider_id: String,
    path: String,
    text: String,
    instruction: String,
) -> Result<AiEditPreview, String> {
    let edits = Arc::clone(&state.ai_edits);
    let db = Arc::clone(state_manager(&state).db());
    tauri::async_runtime::spawn_blocking(move || {
        let secrets = KeyringSecretStore::new();
        weavon_gui_core::ai::preview_edit(
            &edits,
            &db,
            &secrets,
            &provider_id,
            &path,
            &text,
            &instruction,
        )
    })
    .await
    .map_err(|e| format!("AI preview task failed: {e}"))?
    .map_err(classify_error)
}

#[tauri::command]
fn ai_accept_edit(
    state: tauri::State<'_, AppState>,
    edit_id: String,
) -> Result<AiEditDecision, String> {
    weavon_gui_core::ai::accept_edit(&state.ai_edits, &edit_id).map_err(classify_error)
}

#[tauri::command]
fn ai_reject_edit(
    state: tauri::State<'_, AppState>,
    edit_id: String,
) -> Result<AiEditDecision, String> {
    weavon_gui_core::ai::reject_edit(&state.ai_edits, &edit_id).map_err(classify_error)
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
    state_manager(&state)
        .submit_publish_export(req)
        .map_err(classify_error)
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
    .map_err(classify_error)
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
    .map_err(classify_error)
}

// ---------------------------------------------------------------------------
// Plugins (Phase 4): list installed plugins + edit the permission policy.
//
// These two commands only read/write the policy file through the
// existing `PolicyStore` API; the allow/deny evaluation itself is
// untouched (explicit-deny-wins, default deny). No plugin code is
// loaded or executed here. Plugins live as `manifest.json` files in
// `<data-dir>/plugins/<plugin-id>/manifest.json`; the policy lives in
// `<data-dir>/plugin-policy.json` (data-dir = AppData installed,
// `data/` next to the exe portable).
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

/// Plugins live under the resolved data directory, so portable runs
/// keep them in `data/plugins/` next to the exe and installed runs
/// keep them in AppData — exactly like the database.
fn plugins_dir(state: &AppState) -> PathBuf {
    PathBuf::from(&state.portable.data_dir).join("plugins")
}

fn plugin_policy_path(state: &AppState) -> PathBuf {
    PathBuf::from(&state.portable.data_dir).join("plugin-policy.json")
}

fn load_policy(state: &AppState) -> Result<PolicyStore, String> {
    let path = plugin_policy_path(state);
    match std::fs::read_to_string(&path) {
        Ok(json) => PolicyStore::from_json(&json),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(PolicyStore::new()),
        Err(e) => Err(format!("cannot read policy file {}: {e}", path.display())),
    }
}

fn save_policy(state: &AppState, store: &PolicyStore) -> Result<(), String> {
    let path = plugin_policy_path(state);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
    }
    let json = store.to_json()?;
    // Temp file + rename: a crash mid-write must not corrupt the
    // policy file (which would break list/grant entirely).
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, &path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("cannot write {}: {e}", path.display())
    })
}

#[tauri::command]
fn list_plugins(state: tauri::State<'_, AppState>) -> Result<Vec<PluginInfo>, String> {
    list_plugins_inner(&state)
}

fn list_plugins_inner(state: &AppState) -> Result<Vec<PluginInfo>, String> {
    let dir = plugins_dir(state);
    let entries = match std::fs::read_dir(&dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => {
            return Err(classify_error(format!(
                "cannot list plugins in {}: {e}",
                dir.display()
            )));
        }
    };
    let policy = load_policy(state).map_err(classify_error)?;
    let mut plugins = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| classify_error(format!("cannot list plugins: {e}")))?;
        let manifest_path = entry.path().join("manifest.json");
        let Ok(json) = std::fs::read_to_string(&manifest_path) else {
            continue; // Not a plugin folder; skip it.
        };
        let Ok(manifest) = PluginManifest::from_json(&json) else {
            continue; // Invalid manifest; not a loadable plugin.
        };
        // Duplicate ids: grants key on id alone, so a second folder
        // with the same id would share the first one's grant state.
        // List only the first; the duplicate is not loadable as a
        // distinct plugin.
        if plugins.iter().any(|p: &PluginInfo| p.id == manifest.id) {
            continue;
        }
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
    state: tauri::State<'_, AppState>,
    plugin_id: String,
    permission: String,
    allow: bool,
) -> Result<bool, String> {
    let perm = Permission::parse(&permission)
        .ok_or_else(|| classify_error(format!("unknown plugin permission: {permission:?}")))?;
    if allow {
        // A grant must name an installed plugin: pre-authorising an
        // id nothing owns would let a future folder dropped into
        // plugins/ inherit permissions nobody granted it (APP-6).
        // Deny/revoke stays unconditional so stale grants can always
        // be cleaned up.
        let installed = list_plugins_inner(&state)?;
        if !installed.iter().any(|p| p.id == plugin_id) {
            return Err(classify_error(format!(
                "cannot grant permission to unknown plugin: {plugin_id}"
            )));
        }
    }
    let mut policy = load_policy(&state).map_err(classify_error)?;
    if allow {
        policy.grant(&plugin_id, perm);
    } else {
        policy.deny(&plugin_id, perm);
    }
    save_policy(&state, &policy).map_err(classify_error)?;
    Ok(true)
}

// ---------------------------------------------------------------------------
// App entry point
// ---------------------------------------------------------------------------

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    // Single instance, registered FIRST (plugins run in registration
    // order, and this one must claim the instance before anything else
    // starts): a second launch — e.g. double-clicking another .md
    // file in Explorer — focuses the running window and forwards its
    // file arguments to it instead of opening a duplicate app.
    // Rust-side only: no JavaScript bindings, no capability grants.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, argv, cwd| {
        // An autostart launch that finds the app already running must
        // not yank the window to the foreground (core `autostart`).
        if weavon_gui_core::autostart::second_launch_should_show(&argv) {
            show_main_window(app);
        }
        queue_open_files(app, weavon_gui_core::tray::file_args_from_argv(&argv, &cwd));
    }));
    let builder = builder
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
    // Start with Windows (item 15, opt-in, default off): official
    // plugin, Rust-only, no frontend capability permissions. The
    // registration always passes `--autostart`; whether that launch
    // starts hidden is decided at launch from the
    // `autostart_minimized` setting (see setup), so toggling the
    // preference never needs a re-registration.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let builder = builder.plugin(tauri_plugin_autostart::init(
        tauri_plugin_autostart::MacosLauncher::LaunchAgent,
        Some(vec![weavon_gui_core::autostart::AUTOSTART_ARG]),
    ));
    // Close/minimize-to-tray (both opt-in, default off — see core
    // `tray`): the decision is re-read from persisted settings on each
    // event, so toggling the setting applies immediately. Hiding
    // additionally requires a live tray icon; without one, close quits
    // and minimize is normal, so the user is never trapped. Tray Quit
    // and the global hotkey always provide exit/return.
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let builder = builder.on_window_event(|window, event| {
        if window.label() != "main" {
            return;
        }
        let app = window.app_handle();
        let Some(state) = app.try_state::<AppState>() else {
            return;
        };
        match event {
            tauri::WindowEvent::CloseRequested { api, .. } => {
                let settings = state.manager.db().get_settings().unwrap_or_default();
                if weavon_gui_core::tray::decide_close(
                    settings.close_to_tray,
                    state.tray_available.load(Ordering::Relaxed),
                ) == weavon_gui_core::tray::CloseDecision::HideToTray
                {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
            // Tauri surfaces minimize as a resize; the real minimized
            // state decides, so restores and ordinary resizes (the
            // common case while dragging) never hide the window.
            tauri::WindowEvent::Resized(_) if window.is_minimized().unwrap_or(false) => {
                let settings = state.manager.db().get_settings().unwrap_or_default();
                if weavon_gui_core::tray::decide_minimize(
                    settings.minimize_to_tray,
                    state.tray_available.load(Ordering::Relaxed),
                    true,
                ) == weavon_gui_core::tray::MinimizeDecision::HideToTray
                {
                    let _ = window.hide();
                }
            }
            _ => {}
        }
    });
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

            // Storage layout: installed = platform app-data dir
            // (unchanged); portable (marker file next to the exe,
            // shipped in the portable zip, or env override) = `data/`
            // next to the exe. A read-only portable folder falls back
            // to app-data with a surfaced warning — never silent data
            // loss. See core `portable` + documentation/PORTABLE.md.
            let installed_data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| std::env::temp_dir());
            let portable = weavon_gui_core::portable::resolve_current(&installed_data_dir);
            if let Some(warning) = &portable.warning {
                eprintln!("weavon-GUI: {warning}");
            }
            // Conversions/builds get --data-dir=<resolved data dir>
            // from the spawn gate, so the engine finds font packs
            // under <data dir>/fonts (portable runs keep the Arabic
            // font next to the exe). Clones share it.
            engine.set_data_dir(PathBuf::from(&portable.data_dir));
            let db_path = PathBuf::from(&portable.data_dir).join("weavon-gui.db");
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
            let live = Arc::new(LiveManager::new(engine.clone()));
            let registry = Arc::new(CapabilityRegistry::new(engine));

            // Register the stored global hotkey. A failure (another app
            // already owns the combination, or a hand-edited invalid
            // value) must not stop the app starting: it is recorded in
            // the status, shown in Settings, and toasted on load.
            let stored = db.get_settings().unwrap_or_default();
            // Stored engine-network policy (default offline) applies from
            // the first job; save_settings updates it live afterwards.
            manager.set_allow_engine_network(stored.allow_engine_network);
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

            let tray_available = Arc::new(AtomicBool::new(false));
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
                tray_available: Arc::clone(&tray_available),
                pending_open_files: Arc::new(Mutex::new(Vec::new())),
                live,
                portable: portable.clone(),
            });

            let launch_argv: Vec<String> = std::env::args_os()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            #[cfg(any(target_os = "android", target_os = "ios"))]
            let _ = &launch_argv;
            // Main window. `create: false` in tauri.conf.json: the
            // window is built here from the same config so portable
            // runs can point the WebView2 profile at
            // `data/webview2/` instead of LocalAppData. Installed
            // runs pass no override, so Tauri's default profile
            // location is exactly what it was before portable mode.
            {
                let window_config = app
                    .config()
                    .app
                    .windows
                    .first()
                    .cloned()
                    .ok_or("tauri.conf.json declares no main window")?;
                let mut window_builder =
                    tauri::WebviewWindowBuilder::from_config(app.handle(), &window_config)
                        .map_err(|e| format!("cannot build main window: {e}"))?;
                // Start hidden only for an autostart launch with the
                // explicit start-hidden preference (core `autostart`).
                // The tray is created right after; if tray creation
                // fails the window is shown below, so the user is
                // never trapped with an invisible app.
                let start_hidden_candidate =
                    weavon_gui_core::autostart::is_autostart_launch(&launch_argv)
                        && stored.autostart_minimized;
                if start_hidden_candidate {
                    window_builder = window_builder.visible(false);
                }
                if let Some(webview_dir) = portable.webview_data_dir() {
                    window_builder = window_builder.data_directory(webview_dir);
                }
                window_builder
                    .build()
                    .map_err(|e| format!("cannot create main window: {e}"))?;
            }

            // System tray, in the stored language. Failure must not
            // stop the app starting — but it is logged, and
            // `tray_available` stays false so close/minimize keep
            // their normal behaviour instead of hiding the window
            // with no tray to return from.
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            {
                match setup_tray(app.handle(), &stored.language) {
                    Ok(()) => tray_available.store(true, Ordering::Relaxed),
                    Err(e) => eprintln!("weavon-GUI: {e}"),
                }
                // Start-hidden was requested but there is no tray to
                // come back from: show the window instead of trapping
                // the user (same rule as close/minimize-to-tray).
                if !weavon_gui_core::autostart::should_start_hidden(
                    &launch_argv,
                    stored.autostart_minimized,
                    tray_available.load(Ordering::Relaxed),
                ) && weavon_gui_core::autostart::is_autostart_launch(&launch_argv)
                    && stored.autostart_minimized
                {
                    show_main_window(app.handle());
                }
                // Files passed at first launch (Explorer "Open with" /
                // the .md association): queue them for the frontend,
                // which drains the queue once it has loaded. A second
                // launch forwards through the single-instance plugin.
                let argv: Vec<String> = launch_argv.clone();
                let cwd = std::env::current_dir()
                    .map(|dir| dir.to_string_lossy().into_owned())
                    .unwrap_or_default();
                queue_open_files(
                    app.handle(),
                    weavon_gui_core::tray::file_args_from_argv(&argv, &cwd),
                );
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            engine_status,
            engine_capabilities,
            engine_doctor,
            arabic_font_status,
            arabic_font_install_network,
            arabic_font_install_from_folder,
            submit_convert,
            submit_chunk,
            run_diff,
            redact_document,
            lint_document,
            lint_sarif_export,
            inspect_section,
            audit_document,
            extract_document,
            read_pdf_document,
            preview_mail_merge,
            submit_mail_merge,
            inspect_project,
            set_project_trust,
            submit_project_build,
            emit_llms_txt,
            live_start_watch,
            live_start_preview,
            live_stop,
            live_list,
            live_sync_line,
            live_cursor,
            live_open_preview,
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
            get_portable_status,
            get_autostart_status,
            set_autostart,
            check_for_updates,
            get_last_update_check,
            open_releases_page,
            take_pending_open_files,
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
            write_text_file,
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
            citation_check,
            citation_lockfile,
            citation_update_plan,
            render_citations_deep,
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
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|app, event| {
            // Live watch/preview engine processes must never
            // outlive the app (item 11): kill them all on exit,
            // however the exit was triggered (window close, tray
            // Quit, OS shutdown request).
            if matches!(
                event,
                tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit
            ) && let Some(state) = app.try_state::<AppState>()
            {
                state.live.stop_all();
            }
        });
}
