//! Serde types shared with the TypeScript frontend.
//!
//! Field names are snake_case and must match the TS contract exactly.
//! `Option<T>` fields serialize as `null` when absent (no `skip_serializing_if`),
//! so the frontend always sees the same shape.

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Jobs
// ---------------------------------------------------------------------------

/// A conversion or chunk job. Status is one of
/// `"queued" | "running" | "succeeded" | "failed" | "cancelled"`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    pub id: String,
    pub kind: String,
    pub status: String,
    pub input_path: String,
    pub output_path: Option<String>,
    pub from_format: String,
    pub to_format: Option<String>,
    pub created_at: String,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
    pub exit_code: Option<i32>,
    pub log: String,
    pub error: Option<String>,
    pub result_json: Option<String>,
}

impl Job {
    /// A new job in `queued` state. `now` must be an ISO-8601 UTC timestamp.
    pub fn new(
        id: String,
        kind: &str,
        input_path: String,
        from_format: String,
        now: String,
    ) -> Self {
        Self {
            id,
            kind: kind.to_string(),
            status: "queued".to_string(),
            input_path,
            output_path: None,
            from_format,
            to_format: None,
            created_at: now,
            started_at: None,
            finished_at: None,
            exit_code: None,
            log: String::new(),
            error: None,
            result_json: None,
        }
    }
}

/// Request body for `submit_convert`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConvertRequest {
    pub input_path: String,
    pub from_format: String,
    pub to_format: String,
    pub output_path: Option<String>,
    pub output_dir: Option<String>,
    pub overwrite: bool,
    pub pdf_engine: Option<String>,
    pub standalone: bool,
    pub toc: bool,
    /// Optional diagonal text watermark for PDF output (engine
    /// `--pdf-watermark=TEXT`, embedded PDF engine only). `serde(default)`
    /// keeps pre-watermark job requests (retry) deserializable.
    #[serde(default)]
    pub pdf_watermark: Option<String>,
    /// Optional page numbers for PDF output (engine `--pdf-bates=SPEC`,
    /// embedded PDF engine only). `serde(default)` keeps older job
    /// requests (retry) deserializable.
    #[serde(default)]
    pub pdf_page_numbers: Option<PageNumbers>,
    /// Fail the conversion when the engine emits any warning
    /// (`--fail-if-warnings`, PDF only in this app). Guards against a
    /// silently glyph-less Arabic PDF (`W_PDF_GLYPH_MISSING`) when the
    /// Arabic font pack is not installed. `serde(default)` keeps older
    /// job requests (retry) deserializable.
    #[serde(default)]
    pub fail_if_warnings: bool,
    /// Embedded-PDF layout preset (`--pdf-preset`, PDF only):
    /// article | report | book | letter | resume | slides (v0.3.0).
    #[serde(default)]
    pub pdf_preset: Option<String>,
    /// PDF standard (`--pdf-standard`, PDF only):
    /// a-2b | a-2u | ua-1 (v0.3.0; `none` is the engine default and is
    /// never sent).
    #[serde(default)]
    pub pdf_standard: Option<String>,
    /// Footnotes as endnotes (`--variable=pdf-notes=endnotes`,
    /// PDF only). Engine v0.3.1 defaults to page-bottom footnotes
    /// in native mode; this opts back into a closing notes
    /// section. `serde(default)` keeps older job requests
    /// (retry) deserializable.
    #[serde(default)]
    pub pdf_notes_endnotes: bool,
    /// Embedded-PDF image budget in MiB
    /// (`--variable=pdf-max-image-mib=N`, PDF only, 1..=4096).
    /// Engine v0.3.1 default is 256 MiB of stored image bytes
    /// with no silent downscale; `None` keeps that default.
    #[serde(default)]
    pub pdf_max_image_mib: Option<u32>,
    /// TOC depth 1..=6 (`--toc-depth`); only meaningful with `toc`.
    #[serde(default)]
    pub toc_depth: Option<u32>,
    /// Number headings (`--number-sections`).
    #[serde(default)]
    pub number_sections: bool,
    /// Embed local resources as data URIs (`--embed-resources`,
    /// HTML output only; `--self-contained` is deprecated upstream).
    #[serde(default)]
    pub embed_resources: bool,
    /// Text wrapping (`--wrap`): auto | none | preserve.
    #[serde(default)]
    pub wrap: Option<String>,
    /// Line endings (`--eol`): lf | crlf | native.
    #[serde(default)]
    pub eol: Option<String>,
    /// Image DPI (`--dpi`), integer > 0.
    #[serde(default)]
    pub dpi: Option<u32>,
    /// Render TeX math to inline SVG (`--math-svg`, HTML output only).
    #[serde(default)]
    pub math_svg: bool,
    /// Reference document for docx/pptx/odt output
    /// (`--reference-doc=<absolute path>`); extension must match
    /// `to_format`.
    #[serde(default)]
    pub reference_doc: Option<String>,
    /// Document metadata (`--metadata=key=value`, repeatable).
    #[serde(default)]
    pub metadata: Vec<MetadataEntry>,
    /// Ask the engine for a loss report (`--loss-report=json` on
    /// stderr). Never affects the conversion exit code (v0.3.0);
    /// defaults ON so every conversion reports what it dropped.
    #[serde(default = "default_loss_report")]
    pub loss_report: bool,
    /// Render diagram fences (mermaid/dot/d2) to SVG via the
    /// engine's native `x_diagrams` reader extension (item 14).
    /// Markdown-family input only; the backend builds the
    /// `+x_diagrams` spec from this boolean — the user format token
    /// itself can never carry `+`.
    #[serde(default)]
    pub diagrams: bool,
    /// Render chart fences (inline data) to SVG via `x_charts`.
    /// Markdown-family input only, same spec construction.
    #[serde(default)]
    pub charts: bool,
    /// Separate explicit consent for chart blocks that read an
    /// external data file (`source:`/`file:` CSV/TSV/XLSX/JSON
    /// beside the document). Without it the backend refuses such
    /// conversions, so an untrusted document cannot silently embed
    /// local data (see `diagrams` module docs). Needs `charts`.
    #[serde(default)]
    pub chart_external_sources: bool,
}

fn default_loss_report() -> bool {
    true
}

impl Default for ConvertRequest {
    fn default() -> Self {
        Self {
            input_path: String::new(),
            from_format: String::new(),
            to_format: String::new(),
            output_path: None,
            output_dir: None,
            overwrite: false,
            pdf_engine: None,
            standalone: false,
            toc: false,
            pdf_watermark: None,
            pdf_page_numbers: None,
            fail_if_warnings: false,
            pdf_preset: None,
            pdf_standard: None,
            pdf_notes_endnotes: false,
            pdf_max_image_mib: None,
            toc_depth: None,
            number_sections: false,
            embed_resources: false,
            wrap: None,
            eol: None,
            dpi: None,
            math_svg: false,
            reference_doc: None,
            metadata: Vec::new(),
            loss_report: true,
            diagrams: false,
            charts: false,
            chart_external_sources: false,
        }
    }
}

/// One `--metadata=key=value` pair. Keys are validated in
/// `security::validate_convert_options` (identifier-shaped, unique).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MetadataEntry {
    pub key: String,
    pub value: String,
}

/// Request body for `audit_document` (engine `audit` subcommand:
/// what would converting to `to_format` drop/degrade/flatten?).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditRequest {
    pub input_path: String,
    #[serde(default)]
    pub from_format: Option<String>,
    pub to_format: String,
    /// dropped | degraded | any | never. Defaults to `never`: the
    /// audit informs, it never blocks a conversion.
    #[serde(default)]
    pub fail_on: Option<String>,
}

/// One loss event from the engine audit / loss report (v0.3.0 JSON
/// schema, captured live; unknown fields are ignored).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LossEvent {
    #[serde(default)]
    pub code: String,
    /// dropped | degraded | flattened.
    #[serde(default)]
    pub severity: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub origin: Option<String>,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub subject: Option<String>,
    #[serde(default)]
    pub node_kind: Option<String>,
    #[serde(default)]
    pub location: Option<LossLocation>,
    #[serde(default = "default_one")]
    pub count: u32,
}

fn default_one() -> u32 {
    1
}

/// Source location of a loss event, when the engine knows it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LossLocation {
    #[serde(default)]
    pub file: Option<String>,
    #[serde(default)]
    pub start_line: Option<u32>,
    #[serde(default)]
    pub start_col: Option<u32>,
    #[serde(default)]
    pub end_line: Option<u32>,
    #[serde(default)]
    pub end_col: Option<u32>,
}

/// Aggregated loss counts + fidelity score (0..=100).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct LossSummary {
    #[serde(default)]
    pub events: u32,
    #[serde(default)]
    pub dropped: u32,
    #[serde(default)]
    pub degraded: u32,
    #[serde(default)]
    pub flattened: u32,
    #[serde(default)]
    pub categories: std::collections::BTreeMap<String, u32>,
    #[serde(default)]
    pub fidelity_score: u32,
    /// lossless | flattened | degraded | dropped.
    #[serde(default)]
    pub status: String,
}

/// Structured loss report (engine `audit --format json` stdout, or
/// `--loss-report=json` on convert stderr; same schema).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LossReport {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub source_format: String,
    #[serde(default)]
    pub target_format: String,
    #[serde(default)]
    pub summary: LossSummary,
    #[serde(default)]
    pub events: Vec<LossEvent>,
}

/// Result of `audit_document`. `report` is `None` when the engine
/// output did not parse as the documented schema; `raw` always keeps
/// the engine's own stdout so nothing is hidden.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditResult {
    pub report: Option<LossReport>,
    pub raw: String,
    pub exit_code: Option<i32>,
    #[serde(default)]
    pub truncated_stdout: bool,
    #[serde(default)]
    pub truncated_stderr: bool,
}

/// Page-number style/start for PDF output. The engine's Bates stamp is
/// fixed at the bottom-right corner with no position/size/total-pages
/// options (verified v0.3.0), so only style and start are exposed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PageNumbers {
    /// "plain" (1), "page" (Page 1), "arabic" (صفحة 1), "padded" (001).
    pub style: String,
    /// First page's number, 1..=999999.
    pub start: u32,
}

/// Request body for `submit_chunk`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChunkRequest {
    pub input_path: String,
    pub max_tokens: u32,
    pub overlap: u32,
    pub output_path: Option<String>,
}

/// Request body for `run_diff`. Phase D options are optional so older
/// callers (and stored payloads) keep working: `word_level` defaults
/// to true (the engine default; `--no-word-level` is sent only when
/// explicitly false), `author`/`date` annotate tracked changes, and
/// `output_path` exports through the engine to a file (required for
/// the binary `docx`/`pdf` formats, allowed for text formats too).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffRequest {
    pub a_path: String,
    pub b_path: String,
    pub format: String,
    #[serde(default)]
    pub word_level: Option<bool>,
    #[serde(default)]
    pub author: Option<String>,
    #[serde(default)]
    pub date: Option<String>,
    #[serde(default)]
    pub output_path: Option<String>,
}

// ---------------------------------------------------------------------------
// Engine
// ---------------------------------------------------------------------------

/// Result of `engine_status`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineStatus {
    pub available: bool,
    pub version: Option<String>,
    pub path: Option<String>,
    pub features: Vec<String>,
    pub error: Option<String>,
}

/// Runtime-discovered capabilities. Format lists are NEVER hard-coded;
/// they come from `weavon --list-input-formats` / `--list-output-formats`.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Capabilities {
    pub version: String,
    pub input_formats: Vec<String>,
    pub output_formats: Vec<String>,
    pub subcommands: Vec<String>,
    pub pdf_engines: Vec<String>,
}

/// Result of `run_diff`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffResult {
    pub output: String,
    /// Blocks added / removed (from the engine `--stats` line; falls back
    /// to counting CriticMarkup spans when stats are unavailable).
    pub added: u32,
    pub removed: u32,
    #[serde(default)]
    pub unchanged: u32,
    #[serde(default)]
    pub modified: u32,
    #[serde(default)]
    pub words_added: u32,
    #[serde(default)]
    pub words_removed: u32,
    pub format: String,
    /// True when the documents differ (engine `--exit-code` semantics:
    /// exit 1 = differ, 0 = identical; differing is NOT an error).
    #[serde(default)]
    pub differs: bool,
    /// Engine exit code (0 identical / 1 differ under `--exit-code`).
    #[serde(default)]
    pub exit_code: Option<i32>,
    /// File the engine wrote when `output_path` was requested.
    #[serde(default)]
    pub output_path: Option<String>,
    /// Engine stdout hit the capture cap (parser paths fail instead of
    /// returning partial data, so this is normally false there).
    #[serde(default)]
    pub truncated_stdout: bool,
    /// Engine stderr hit the capture cap; warnings may be incomplete.
    #[serde(default)]
    pub truncated_stderr: bool,
}

/// Source span of one engine diagnostic (`location` in the engine's
/// diagnostics JSON; verified live v0.3.0). Lines/columns are 1-based.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiagnosticSpan {
    #[serde(default)]
    pub file: Option<String>,
    #[serde(default)]
    pub start_line: Option<u32>,
    #[serde(default)]
    pub start_col: Option<u32>,
    #[serde(default)]
    pub end_line: Option<u32>,
    #[serde(default)]
    pub end_col: Option<u32>,
}

/// Structured engine diagnostic (the deferred A1 DTO): one entry of
/// the engine's `--diagnostics=json` array — lint stdout and
/// convert/build stderr share this schema (verified live v0.3.0):
/// `{code, severity, message, location|null, secondary[], help,
/// suggestion}`. `help`/`suggestion` are null when the engine has
/// none; the raw message is never rewritten.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineDiagnostic {
    pub code: String,
    pub severity: String,
    pub message: String,
    #[serde(default)]
    pub span: Option<DiagnosticSpan>,
    #[serde(default)]
    pub help: Option<String>,
    #[serde(default)]
    pub suggestion: Option<String>,
}

/// One lint diagnostic. `rule`/`line` are kept for older UI code;
/// `span` carries the full location and `help`/`suggestion` the
/// engine's own guidance (phase D).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LintDiagnostic {
    pub rule: String,
    pub message: String,
    pub line: Option<u32>,
    pub severity: String,
    #[serde(default)]
    pub span: Option<DiagnosticSpan>,
    #[serde(default)]
    pub help: Option<String>,
    #[serde(default)]
    pub suggestion: Option<String>,
}

/// Options for `lint_document` / `lint_sarif_export` (phase D):
/// disabled rule codes (`W001`..`W010`) and the `--fail-on` level
/// (`error` | `warning` | `never`; engine default `warning`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LintOptions {
    #[serde(default)]
    pub disabled_rules: Vec<String>,
    #[serde(default)]
    pub fail_on: Option<String>,
}

/// Result of `lint_document`. `raw` always keeps the engine's own output.
/// Exit 1 with findings at/above the fail-on level is a successful
/// lint (verified v0.3.0), surfaced via `exit_code`, never an error.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LintResult {
    pub diagnostics: Vec<LintDiagnostic>,
    pub raw: String,
    #[serde(default)]
    pub exit_code: Option<i32>,
    /// Engine stdout hit the capture cap (parser paths fail instead of
    /// returning partial data, so this is normally false there).
    #[serde(default)]
    pub truncated_stdout: bool,
    /// Engine stderr hit the capture cap; warnings may be incomplete.
    #[serde(default)]
    pub truncated_stderr: bool,
}

/// Element counts from `weavon inspect --json` (`counts` object).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InspectCounts {
    #[serde(default)]
    pub blocks: u64,
    #[serde(default)]
    pub inlines: u64,
    #[serde(default)]
    pub headings: u64,
    #[serde(default)]
    pub tables: u64,
    #[serde(default)]
    pub code_blocks: u64,
    #[serde(default)]
    pub images: u64,
    #[serde(default)]
    pub links: u64,
}

/// One outline entry (heading level + title) from `inspect --json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutlineEntry {
    pub level: u32,
    pub title: String,
}

/// Result of `inspect_document`. `raw` keeps the engine's own output.
/// Fields beyond `format`/`headings` mirror what the pinned engine
/// (v0.3.0) actually emits in `inspect --json`: mode, config, extensions,
/// metadata keys, element counts and the leveled outline.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InspectResult {
    pub raw: String,
    pub format: Option<String>,
    pub headings: Vec<String>,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub config: Option<String>,
    #[serde(default)]
    pub extensions: Vec<String>,
    #[serde(default)]
    pub metadata_keys: Vec<String>,
    #[serde(default)]
    pub counts: Option<InspectCounts>,
    #[serde(default)]
    pub outline: Vec<OutlineEntry>,
    /// Engine stdout hit the capture cap (parser paths fail instead of
    /// returning partial data, so this is normally false there).
    #[serde(default)]
    pub truncated_stdout: bool,
    /// Engine stderr hit the capture cap; warnings may be incomplete.
    #[serde(default)]
    pub truncated_stderr: bool,
}

/// One link or image found in a document (engine JSON AST).
/// `category`: external | anchor | local | email | embedded | other.
/// `status`: ok | missing | anchor-ok | anchor-missing | unchecked.
/// External/email/other targets are never fetched (no network calls);
/// they are reported `unchecked`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentLink {
    /// "link" or "image".
    pub kind: String,
    pub text: String,
    pub target: String,
    pub title: String,
    pub category: String,
    pub status: String,
    pub resolved_path: Option<String>,
    pub size_bytes: Option<u64>,
}

/// Result of `document_links`: every link/image plus honest tallies.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentLinksResult {
    pub links: Vec<DocumentLink>,
    pub broken: u32,
    pub unchecked: u32,
    /// Engine stdout hit the capture cap (parser paths fail instead of
    /// returning partial data, so this is normally false there).
    #[serde(default)]
    pub truncated_stdout: bool,
    /// Engine stderr hit the capture cap; warnings may be incomplete.
    #[serde(default)]
    pub truncated_stderr: bool,
}

/// One file written by asset extraction.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractedAsset {
    pub path: String,
    pub size_bytes: u64,
}

/// Result of `extract_assets` (engine `--extract-media`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractAssetsResult {
    pub output_dir: String,
    pub assets: Vec<ExtractedAsset>,
    /// Engine stderr warnings (e.g. a referenced image that is missing).
    pub warnings: String,
    /// Engine stdout hit the capture cap (parser paths fail instead of
    /// returning partial data, so this is normally false there).
    #[serde(default)]
    pub truncated_stdout: bool,
    /// Engine stderr hit the capture cap; warnings may be incomplete.
    #[serde(default)]
    pub truncated_stderr: bool,
}

// ---------------------------------------------------------------------------
// Settings / presets / library / recent
// ---------------------------------------------------------------------------

/// App settings, stored as one JSON value under the `settings` key.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    pub theme: String,
    pub language: String,
    pub accent: String,
    pub density: String,
    pub default_output_dir: Option<String>,
    pub confirm_overwrite: bool,
    /// Global show/hide hotkey. `#[serde(default)]` so settings stored
    /// by older versions (without these fields) still load.
    #[serde(default = "default_true")]
    pub global_hotkey_enabled: bool,
    #[serde(default = "default_global_hotkey")]
    pub global_hotkey: String,
    /// Close button hides to the system tray instead of quitting.
    /// Opt-in: defaults to false so closing quits normally and nobody
    /// is trapped with an invisible running app. `#[serde(default)]`
    /// so settings stored by older versions still load.
    #[serde(default)]
    pub close_to_tray: bool,
    /// Minimize hides to the system tray instead of the taskbar.
    /// Opt-in, same reasoning as `close_to_tray`.
    #[serde(default)]
    pub minimize_to_tray: bool,
    /// Allow the engine to use the network (remote images/includes in
    /// documents). Default OFF: conversions/builds run with `--offline`
    /// where the engine accepts it. Turning this on only drops
    /// `--offline`; `--allow-network` stays forbidden. `#[serde(default)]`
    /// so settings stored by older versions load as offline.
    #[serde(default)]
    pub allow_engine_network: bool,
    /// Start with Windows (autostart). Opt-in, default OFF. This is a
    /// mirror of the OS registration for display/backup; the live
    /// `is_enabled()` state is the source of truth (see
    /// `crate::autostart`). Changed only through the dedicated
    /// autostart command, which does the OS registration first.
    #[serde(default)]
    pub autostart_enabled: bool,
    /// When started by Windows autostart, start hidden in the tray.
    /// Separate explicit opt-in, default OFF: an autostart launch
    /// shows the window normally unless this is on (and a tray icon
    /// exists). Manual launches always show the window.
    #[serde(default)]
    pub autostart_minimized: bool,
    /// Periodic update checks (at most once a day). Opt-in, default
    /// OFF, and separate from `allow_engine_network`: this governs
    /// only the app asking GitHub for the latest app/engine release
    /// versions. A manual check in Settings is consented by the
    /// button press itself. Checks never download or install.
    #[serde(default)]
    pub periodic_update_check: bool,
}

fn default_true() -> bool {
    true
}

fn default_global_hotkey() -> String {
    crate::hotkey::DEFAULT_GLOBAL_HOTKEY.to_string()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "system".to_string(),
            language: "en".to_string(),
            accent: "indigo".to_string(),
            density: "comfortable".to_string(),
            default_output_dir: None,
            confirm_overwrite: true,
            global_hotkey_enabled: true,
            global_hotkey: default_global_hotkey(),
            close_to_tray: false,
            minimize_to_tray: false,
            allow_engine_network: false,
            autostart_enabled: false,
            autostart_minimized: false,
            periodic_update_check: false,
        }
    }
}

/// Live registration state of the global hotkey, as shown in Settings.
/// `error` carries the validation or OS registration failure (e.g. the
/// combination is already claimed by another app) — never swallowed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HotkeyStatus {
    /// False on platforms without global shortcuts (Android/iOS).
    pub supported: bool,
    pub enabled: bool,
    /// Canonical shortcut spelling (see `hotkey::normalize_shortcut`).
    pub shortcut: String,
    /// True only when the OS actually accepted the registration.
    pub registered: bool,
    pub error: Option<String>,
}

/// A saved conversion preset.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Preset {
    pub id: String,
    pub name: String,
    pub from_format: String,
    pub to_format: String,
    pub options_json: String,
}

/// Request body for `save_preset`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavePresetRequest {
    pub name: String,
    pub from_format: String,
    pub to_format: String,
    pub options_json: String,
}

/// One entry of `list_recent`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecentFile {
    pub path: String,
    pub last_opened: String,
    pub from_format: Option<String>,
}

/// One entry of `list_library` / `add_library_item`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryItem {
    pub id: String,
    pub path: String,
    pub added_at: String,
    /// Owning collection id (migration v2). `#[serde(default)]` so rows and
    /// JSON written before v2 still deserialize.
    #[serde(default)]
    pub collection_id: Option<String>,
    /// Starred in the library (migration v2).
    #[serde(default)]
    pub favorite: bool,
    /// Tags attached to the item (from `library_item_tags`, migration v2).
    #[serde(default)]
    pub tags: Vec<String>,
}

/// Result of `read_text_file`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TextFileContent {
    pub content: String,
    pub truncated: bool,
}

/// Request body for `render_preview`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderPreviewRequest {
    pub input_path: String,
    pub from_format: String,
    /// Render diagram fences in the preview (item 14). External
    /// chart data is never consented in previews — see `diagrams`.
    #[serde(default)]
    pub diagrams: bool,
    /// Render inline-data chart fences in the preview (item 14).
    #[serde(default)]
    pub charts: bool,
}

/// Result of `render_preview` / `render_markdown_text`: the HTML
/// for the sandboxed preview iframe plus the engine diagnostics
/// (e.g. `W_DIAGRAM_UNSUPPORTED` / `W_CHART_UNSUPPORTED`) so the UI
/// can say why a block stayed a code block.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PreviewResult {
    pub html: String,
    #[serde(default)]
    pub diagnostics: Vec<EngineDiagnostic>,
}

/// Options for `format_preview` (phase D): `--wrap`
/// (`preserve`|`auto`|`none`, engine default `preserve`) and
/// `--columns` (line width for wrap=auto; engine default 80).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FormatOptions {
    #[serde(default)]
    pub wrap: Option<String>,
    #[serde(default)]
    pub columns: Option<u32>,
}

/// Result of `format_preview`. `needs_format` comes from a separate
/// `fmt --check` run with the same options (exit 1 = would reformat,
/// verified v0.3.0); it is a status pill only — this app never runs
/// `fmt --write` from the preview.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FormatPreviewResult {
    pub formatted: String,
    pub changed: bool,
    #[serde(default)]
    pub needs_format: bool,
    #[serde(default)]
    pub check_raw: String,
    /// Engine stdout hit the capture cap (parser paths fail instead of
    /// returning partial data, so this is normally false there).
    #[serde(default)]
    pub truncated_stdout: bool,
    /// Engine stderr hit the capture cap; warnings may be incomplete.
    #[serde(default)]
    pub truncated_stderr: bool,
}

/// Result of `engine_doctor`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoctorResult {
    pub raw: String,
}

// ---------------------------------------------------------------------------
// Phase D: redact / SARIF export / inspect sections
// ---------------------------------------------------------------------------

/// Request body for `redact_document`. With `output_path: None` this
/// is a preview (`--dry-run --report=json`, writes nothing); with a
/// path the engine writes the redacted document there (never the
/// input file itself) and `--verify` may re-read it for leaks.
/// `profile`: `pii` | `secrets` | `metadata` | `all` (engine default
/// `all`). `terms` are literal strings, `patterns` engine globs
/// (`*`, `?`, `\d`, `\w`, `[a-z]` — verified live v0.3.0).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedactRequest {
    pub input_path: String,
    pub profile: String,
    #[serde(default)]
    pub terms: Vec<String>,
    #[serde(default)]
    pub patterns: Vec<String>,
    #[serde(default)]
    pub ignore_case: bool,
    #[serde(default)]
    pub scrub_metadata: bool,
    #[serde(default)]
    pub verify: bool,
    #[serde(default)]
    pub output_path: Option<String>,
}

/// One leak found by `redact --verify`. Category + location only —
/// the engine never echoes the matched value (verified live v0.3.0),
/// and neither does this DTO.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactLeak {
    pub location: String,
    pub category: String,
    pub detail: String,
}

/// `verification` object of the redact report (present only with
/// `--verify`): pass/fail, output format, checks run, leaks found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactVerification {
    pub passed: bool,
    #[serde(default)]
    pub format: Option<String>,
    #[serde(default)]
    pub checks: Vec<String>,
    #[serde(default)]
    pub leaks: Vec<RedactLeak>,
}

/// Parsed `redact --report=json` (verified live v0.3.0): COUNTS ONLY
/// per category (`email`, `card`, `secret`, `term`, `pattern`, …)
/// plus metadata KEY NAMES — never matched values. The UI shows
/// counts; there is nothing sensitive in this shape to display.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactReport {
    #[serde(default)]
    pub counts: std::collections::BTreeMap<String, u64>,
    #[serde(default)]
    pub metadata_keys: Vec<String>,
    #[serde(default)]
    pub exif_images: u64,
    #[serde(default)]
    pub other_scrubbed_images: u64,
    #[serde(default)]
    pub skipped_images: u64,
    #[serde(default)]
    pub comments: u64,
    #[serde(default)]
    pub verification: Option<RedactVerification>,
}

/// Result of `redact_document`. A failed `--verify` (exit 1, output
/// NOT published by the engine — verified live v0.3.0) is returned
/// as a result with `report.verification.passed == false`, not an
/// error, so the UI can show the explicit failure banner.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RedactResult {
    pub report: Option<RedactReport>,
    pub raw: String,
    pub output_path: Option<String>,
    pub exit_code: Option<i32>,
    #[serde(default)]
    pub truncated_stdout: bool,
    #[serde(default)]
    pub truncated_stderr: bool,
}

/// Result of `lint_sarif_export`: the SARIF 2.1.0 document the
/// engine printed to stdout, written by the backend to the chosen
/// file (never the input document).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SarifExportResult {
    pub output_path: String,
    pub exit_code: Option<i32>,
    pub bytes: u64,
    #[serde(default)]
    pub truncated_stdout: bool,
    #[serde(default)]
    pub truncated_stderr: bool,
}

/// One line of an `inspect --ast` block tree (indent depth + block
/// type name, e.g. depth 1 `Plain` under `BulletList`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AstLine {
    pub depth: u32,
    pub label: String,
}

/// Result of `inspect_section` (`meta` | `ast` | `extensions`).
/// `items` holds metadata key names / extension names; `ast` holds
/// the block tree for the `ast` section. `raw` always keeps the
/// engine's own output as the fallback view.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InspectSectionResult {
    pub section: String,
    pub items: Vec<String>,
    pub ast: Vec<AstLine>,
    pub raw: String,
    #[serde(default)]
    pub truncated_stdout: bool,
    #[serde(default)]
    pub truncated_stderr: bool,
}

// ---------------------------------------------------------------------------
// Extract / PDF reader / llms.txt (medium tier, item 8)
// ---------------------------------------------------------------------------

/// Request body for `extract_document` (engine `extract` subcommand:
/// clean Markdown / LLM Markdown / JSON from a document, HTML page or
/// PDF). URL input is never accepted — the app passes local files
/// only and `--allow-network` stays forbidden.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractRequest {
    pub input_path: String,
    #[serde(default)]
    pub from_format: Option<String>,
    /// markdown | llm-markdown | json.
    #[serde(default = "default_extract_format")]
    pub output_format: String,
    /// Engine `--clean` (remove markup wrappers for LLM/retrieval).
    #[serde(default)]
    pub clean: bool,
    /// Engine `--main-content` (main article of an HTML page only;
    /// a no-op for other inputs, verified live v0.3.0).
    #[serde(default)]
    pub main_content: bool,
    /// OCR scanned PDF pages through the guided local Tesseract.
    /// The engine `--ocr` command is built by the backend (this app's
    /// own fixed helper mode); the UI can never supply a command.
    #[serde(default)]
    pub ocr_scanned_pdf: bool,
    /// Tesseract language spec (`ara+eng`, …); required when
    /// `ocr_scanned_pdf` is set, validated against installed data.
    #[serde(default)]
    pub ocr_language: Option<String>,
    /// Also write the extracted text to this file (never the input).
    #[serde(default)]
    pub output_path: Option<String>,
}

fn default_extract_format() -> String {
    "markdown".to_string()
}

/// One heading from the engine `extract -t json` outline.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtractHeading {
    pub level: u32,
    pub text: String,
}

/// Result of `extract_document` / `read_pdf_document`. `text` is the
/// extracted Markdown (or the pretty JSON document for the json
/// output format). `scanned_pages` lists 1-based PDF pages the
/// engine reported as image-only (`W_PDF_SCANNED_PAGE_NEEDS_OCR`);
/// it is empty when every page had a text layer or OCR filled them.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtractResult {
    /// Engine-detected input format (`html`, `pdf`, `docx`, …).
    pub format: String,
    pub title: Option<String>,
    pub text: String,
    pub headings: Vec<ExtractHeading>,
    pub link_count: u32,
    pub table_count: u32,
    pub code_block_count: u32,
    pub diagnostics: Vec<EngineDiagnostic>,
    pub scanned_pages: Vec<u32>,
    /// True when the fixed OCR helper was passed to the engine.
    pub ocr_used: bool,
    pub chars: u64,
    pub words: u64,
    pub output_path: Option<String>,
    pub exit_code: Option<i32>,
    #[serde(default)]
    pub truncated_stdout: bool,
    #[serde(default)]
    pub truncated_stderr: bool,
}

/// Request body for `emit_llms_txt`: the engine's real
/// `build --emit-llms-txt` over chosen local documents. The build
/// also writes the converted pages into `output_dir` (that is how
/// the engine works — verified live v0.3.0); the UI says so plainly.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmitLlmsTxtRequest {
    pub input_paths: Vec<String>,
    pub output_dir: String,
    /// html | llm-markdown (page format written beside llms.txt).
    #[serde(default = "default_llms_page_format")]
    pub page_format: String,
    /// Engine build `--clean-markup`.
    #[serde(default)]
    pub clean_markup: bool,
    /// Engine build `--main-content` (HTML inputs).
    #[serde(default)]
    pub main_content: bool,
}

fn default_llms_page_format() -> String {
    "html".to_string()
}

/// Result of `emit_llms_txt`: the two files the engine wrote, read
/// back so the UI shows the real content, not a promise.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmitLlmsTxtResult {
    pub output_dir: String,
    pub llms_txt_path: String,
    pub llms_full_txt_path: String,
    pub llms_txt: String,
    pub llms_full_chars: u64,
    pub page_count: u32,
    pub exit_code: Option<i32>,
    #[serde(default)]
    pub truncated_stdout: bool,
    #[serde(default)]
    pub truncated_stderr: bool,
}

// ---------------------------------------------------------------------------
// Mail merge (medium tier, item 9) — engine `merge` subcommand.
// NOT the Editor's document merge (`MergeRequest` below, pure-Rust
// joining of Markdown files): mail merge renders ONE template once
// per data row into many output documents.
// ---------------------------------------------------------------------------

/// Request body for `preview_mail_merge` (dry-run) and
/// `submit_mail_merge` (background job). The backend always adds
/// `--sandbox --keep-going --json` and hardening's
/// `--compat=native`; `--css`/`--template` accept local files only
/// (a URL is refused — it is not an existing local file).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MailMergeRequest {
    /// Template document with Mustache placeholders (`{{field}}`).
    pub template_path: String,
    /// Dataset: CSV / TSV / JSON / YAML / XLSX (one row per output).
    pub data_path: String,
    /// Folder the generated documents are written into.
    pub output_dir: String,
    /// Output filename pattern, e.g. `{{name | slug}}-{{@index}}.pdf`.
    /// `None`/empty = engine default `row-{{@index}}.EXT`.
    #[serde(default)]
    pub filename_pattern: Option<String>,
    /// Template input format; `None` = engine detects from extension.
    #[serde(default)]
    pub from_format: Option<String>,
    /// Output format (`pdf`, `docx`, `html`, `markdown`, …).
    #[serde(default = "default_mail_merge_format")]
    pub to_format: String,
    /// Data format override: csv | tsv | json | yaml | yml | xlsx.
    /// `None` = detect from the data file extension.
    #[serde(default)]
    pub data_format: Option<String>,
    /// XLSX worksheet name or 1-based index (XLSX data only).
    #[serde(default)]
    pub sheet: Option<String>,
    /// XLSX cell range in A1 notation, e.g. `A1:D50` (XLSX only).
    #[serde(default)]
    pub range: Option<String>,
    /// Engine `--standalone` (complete documents, e.g. HTML).
    #[serde(default)]
    pub standalone: bool,
    /// Engine `--strict`: fail a row whose `{{placeholder}}` is
    /// undefined instead of rendering it blank. Default ON — a
    /// silently blank name on a letter is worse than an error;
    /// `{{#if}}` guards stay exempt (verified v0.3.0).
    #[serde(default = "default_true")]
    pub strict: bool,
    /// Optional local layout template file (engine `--template`).
    #[serde(default)]
    pub layout_template_path: Option<String>,
    /// Optional local stylesheet file (engine `--css`, HTML/PDF).
    /// Local `.css` file only — never a URL.
    #[serde(default)]
    pub css_path: Option<String>,
    /// Embedded-PDF layout preset (PDF output only).
    #[serde(default)]
    pub pdf_preset: Option<String>,
    /// PDF standard (PDF output only): a-2b | a-2u | ua-1.
    #[serde(default)]
    pub pdf_standard: Option<String>,
    /// Fingerprint of the previewed inputs (template/data/layout/css
    /// contents + options), copied from the dry-run result. The
    /// writing run refuses when it is absent or no longer matches,
    /// so content edited after the preview is never generated
    /// unpreviewed (FE-6).
    #[serde(default)]
    pub preview_fingerprint: Option<String>,
}

fn default_mail_merge_format() -> String {
    "pdf".to_string()
}

impl Default for MailMergeRequest {
    fn default() -> Self {
        Self {
            template_path: String::new(),
            data_path: String::new(),
            output_dir: String::new(),
            filename_pattern: None,
            from_format: None,
            to_format: default_mail_merge_format(),
            data_format: None,
            sheet: None,
            range: None,
            standalone: false,
            strict: true,
            layout_template_path: None,
            css_path: None,
            pdf_preset: None,
            pdf_standard: None,
            preview_fingerprint: None,
        }
    }
}

/// One planned/written mail-merge output file (engine `--json`
/// `files[]` entry). `index` is the 0-based data row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailMergeFile {
    pub index: u64,
    pub path: String,
    pub relative: String,
    pub format: String,
    pub bytes: u64,
}

/// One failed mail-merge row (engine `--json` `errors[]` entry).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MailMergeRowError {
    pub index: u64,
    pub path: String,
    pub error: String,
}

/// Result of a mail-merge dry-run preview or a finished mail-merge
/// job (the job stores this shape in `result_json`). A preview has
/// `dry_run: true` and wrote nothing; `files` is then the plan.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MailMergeResult {
    pub rendered: u64,
    pub failed: u64,
    pub total: u64,
    pub dry_run: bool,
    pub output_dir: String,
    pub elapsed_ms: u64,
    pub files: Vec<MailMergeFile>,
    #[serde(default)]
    pub errors: Vec<MailMergeRowError>,
    pub exit_code: Option<i32>,
    #[serde(default)]
    pub truncated_stdout: bool,
    #[serde(default)]
    pub truncated_stderr: bool,
    /// SHA-256 fingerprint of the input files + options this report
    /// was produced from (FE-6); empty in reports stored before it
    /// existed. The UI echoes it back as `preview_fingerprint`.
    #[serde(default)]
    pub input_fingerprint: String,
}

// ---------------------------------------------------------------------------
// Documents (Phase 2): headings, frontmatter, merge / split
// ---------------------------------------------------------------------------

/// One ATX heading in a Markdown document. `line` is 1-based.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Heading {
    pub level: u32,
    pub title: String,
    pub line: u32,
}

/// One flat `key: value` frontmatter field.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrontmatterField {
    pub key: String,
    pub value: String,
}

/// A document's frontmatter. `raw` is the inner text between the `---`
/// delimiters ("" when the document has no frontmatter).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Frontmatter {
    pub fields: Vec<FrontmatterField>,
    pub raw: String,
}

/// Result of `read_document` / `get_document`: full text plus its hash.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentContent {
    pub content: String,
    pub hash: String,
    pub truncated: bool,
    /// True when `content` is not a faithful, complete copy of the
    /// file (truncated at the read cap, or not valid UTF-8): the
    /// editor must not write it back over the original (APP-1).
    #[serde(default)]
    pub read_only: bool,
}

/// Request body for `submit_merge`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MergeRequest {
    pub input_paths: Vec<String>,
    pub output_path: String,
    pub separator: String,
}

/// Request body for `submit_split`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SplitRequest {
    pub input_path: String,
    pub level: u32,
    pub output_dir: String,
}

/// Request body for `submit_build`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildRequest {
    pub inputs: Vec<String>,
    pub output_dir: String,
    pub target: Option<String>,
}

// ---------------------------------------------------------------------------
// Project build / weavon.yaml profiles (item 10)
// ---------------------------------------------------------------------------

/// One dangerous `weavon.yaml` key found by our own scan, shown to
/// the user BEFORE any trust is granted. `scope` is `top-level`,
/// `profile:<name>` or `target:<format>`; `value_preview` is a
/// bounded rendering of the value (paths/commands the file would
/// make the engine run or write to once trusted).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DangerousKey {
    pub key: String,
    pub scope: String,
    pub value_preview: String,
}

/// One named profile declared in `weavon.yaml` (`profiles:` map).
/// `keys` are the option keys the profile sets; `dangerous_keys`
/// is the subset that only takes effect under trust.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectProfile {
    pub name: String,
    pub keys: Vec<String>,
    pub dangerous_keys: Vec<String>,
}

/// What `inspect_project` found in a folder (or a picked YAML
/// file). Parsed by THIS app from the file text — never by running
/// the engine on an untrusted config (`--print-config` is also
/// incomplete upstream: it omits css/template/citeproc keys).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectInfo {
    /// Folder the user opened (or the picked file's folder).
    pub project_dir: String,
    /// Absolute `weavon.yaml` path, `None` when the folder has none.
    pub config_path: Option<String>,
    /// True when the config was found in a parent folder (engine
    /// discovery walks upward) rather than the opened folder.
    pub config_in_parent: bool,
    pub title: Option<String>,
    pub chapters: Vec<String>,
    /// Declared book targets (`targets:` keys), e.g. pdf/epub.
    pub targets: Vec<String>,
    pub profiles: Vec<ProjectProfile>,
    pub dangerous_keys: Vec<DangerousKey>,
    /// Top-level keys this app does not recognize (the engine
    /// warns on unknown keys; `compat` is rejected by it).
    pub unknown_keys: Vec<String>,
    /// Bounded raw file text for display (never executed).
    pub config_text: Option<String>,
    pub config_truncated: bool,
    /// Trust recorded for THIS exact file content: `untrusted`,
    /// `trusted`, or `changed` (trusted before, file changed since
    /// — trust must be granted again for the new content).
    pub trust_state: String,
    /// SHA-256 of the config bytes the trust decision binds to.
    pub config_sha256: Option<String>,
    /// Non-fatal parse notes (our subset parser is display-only;
    /// the engine remains the authority at build time).
    pub parse_warnings: Vec<String>,
}

/// Request body for `submit_project_build` (item 10).
///
/// Modes: `book` (multi-target from `chapters`/`targets`, trusted
/// config only), `profile` (explicit inputs + a named profile,
/// trusted config only), `batch` (explicit inputs, `--no-config`
/// hardening — the only mode allowed without trust).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectBuildRequest {
    pub project_dir: String,
    /// Absolute config path from `inspect_project`; required for
    /// `book`/`profile`, ignored for `batch`.
    #[serde(default)]
    pub config_path: Option<String>,
    /// `book` | `profile` | `batch`.
    pub mode: String,
    /// Explicit input files (`profile`/`batch` modes).
    #[serde(default)]
    pub inputs: Vec<String>,
    /// Book targets to build (`book` mode), e.g. `["pdf","epub"]`.
    #[serde(default)]
    pub targets: Vec<String>,
    /// Named profile (`profile` mode, optional in `book` mode).
    #[serde(default)]
    pub profile: Option<String>,
    pub output_dir: String,
    /// Batch/profile output format (`-t`); `None` = engine default.
    #[serde(default)]
    pub to_format: Option<String>,
    #[serde(default)]
    pub standalone: bool,
    #[serde(default)]
    pub keep_going: bool,
    /// Parallel jobs (`-j`); `None` = engine default.
    #[serde(default)]
    pub jobs: Option<u32>,
    /// `default` (`.weavon-cache` beside the project — a visible
    /// side effect), `off` (`--no-cache`), or `dir` (`--cache-dir`).
    #[serde(default = "default_cache_mode")]
    pub cache_mode: String,
    #[serde(default)]
    pub cache_dir: Option<String>,
    /// `--clean-output`: remove previously planned outputs first.
    #[serde(default)]
    pub clean_output: bool,
    /// `--clean-markup` (batch/profile only).
    #[serde(default)]
    pub clean_markup: bool,
    /// `--main-content` (batch/profile only).
    #[serde(default)]
    pub main_content: bool,
    /// `--emit-llms-txt` (batch/profile only).
    #[serde(default)]
    pub emit_llms_txt: bool,
    /// `--verbose`: cache hit/miss statistics in the job log.
    #[serde(default)]
    pub verbose: bool,
}

fn default_cache_mode() -> String {
    "default".to_string()
}

impl Default for ProjectBuildRequest {
    fn default() -> Self {
        Self {
            project_dir: String::new(),
            config_path: None,
            mode: "batch".to_string(),
            inputs: Vec::new(),
            targets: Vec::new(),
            profile: None,
            output_dir: String::new(),
            to_format: None,
            standalone: false,
            keep_going: false,
            jobs: None,
            cache_mode: default_cache_mode(),
            cache_dir: None,
            clean_output: false,
            clean_markup: false,
            main_content: false,
            emit_llms_txt: false,
            verbose: false,
        }
    }
}

/// Parsed engine build summary (`--diagnostics=json` stdout line,
/// verified live v0.3.0) plus the output files found afterwards.
/// Stored in the job's `result_json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectBuildResult {
    /// `book` or `batch` as the engine reported it.
    pub mode: String,
    pub succeeded: u64,
    pub failed: u64,
    pub total: u64,
    pub elapsed_ms: u64,
    pub output_dir: String,
    pub cache_enabled: bool,
    pub cache_hits: Option<u64>,
    pub cache_misses: Option<u64>,
    /// Files present in the output folder after the build
    /// (relative names, bounded list).
    pub outputs: Vec<String>,
    pub outputs_truncated: bool,
}

// ---------------------------------------------------------------------------
// Collections, templates, workflows, watch folders, snapshots (Phase 2)
// ---------------------------------------------------------------------------

/// A user-created library collection.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Collection {
    pub id: String,
    pub name: String,
    pub created_at: String,
}

/// One of Weavon's built-in `init --template` templates.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineTemplate {
    pub name: String,
    pub description: String,
}

/// A user-saved document template (arbitrary Markdown content).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserTemplate {
    pub id: String,
    pub name: String,
    pub content: String,
    pub created_at: String,
}

/// One step of a saved workflow. `params_json` holds the step's parameters
/// as JSON (shape depends on `kind`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowStep {
    pub kind: String,
    pub params_json: String,
}

/// A saved multi-step workflow definition.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowDef {
    pub id: String,
    pub name: String,
    pub steps: Vec<WorkflowStep>,
    pub created_at: String,
}

/// A folder the watcher polls for new/changed Markdown files.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchFolder {
    pub id: String,
    pub path: String,
    pub added_at: String,
    pub last_scan_at: Option<String>,
}

/// One change detected by a watch-folder scan.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchEvent {
    pub kind: String,
    pub path: String,
}

/// One entry of `list_snapshots`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotInfo {
    pub id: String,
    pub path: String,
    pub hash: String,
    pub created_at: String,
}

/// Result of `scaffold_template`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScaffoldResult {
    pub dir: String,
    pub files: Vec<String>,
    /// Engine stdout hit the capture cap (parser paths fail instead of
    /// returning partial data, so this is normally false there).
    #[serde(default)]
    pub truncated_stdout: bool,
    /// Engine stderr hit the capture cap; warnings may be incomplete.
    #[serde(default)]
    pub truncated_stderr: bool,
}

/// Result of `export_backup` / `import_backup`: counts per section.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupSummary {
    pub path: String,
    pub presets: u32,
    pub library_items: u32,
    pub templates: u32,
    pub workflows: u32,
    pub watch_folders: u32,
    pub recent: u32,
}

// ---------------------------------------------------------------------------
// Phase 3: OCR, citations, regex, metadata, sanitize, repo packaging,
// search, AI review, TTS, publishing, PDF tools, llms.txt
// ---------------------------------------------------------------------------

/// Result of `ocr_diagnostics`. `available` is false on this VM (no
/// tesseract installed) and the UI must say so — never claim OCR works
/// when no engine is present.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OcrDiagnostics {
    pub available: bool,
    pub engine: Option<String>,
    pub version: Option<String>,
    pub languages: Vec<String>,
    pub reason: String,
    /// Absolute path of the detected engine binary, when found.
    #[serde(default)]
    pub path: Option<String>,
    pub pdftotext_available: bool,
}

/// Request body for `ocr_image` (job-based).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OcrRequest {
    pub image_path: String,
    pub language: String,
}

/// One citation key parsed from a `.bib` file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CitationKey {
    pub key: String,
    pub entry_type: String,
    pub title: Option<String>,
}

/// Result of `insert_citation`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CitationInsertResult {
    pub content: String,
    pub inserted: bool,
}

/// Result of `render_with_citations`. `supported_by_engine` is true for
/// Weavon v0.2.0 (`--citeproc --bibliography` verified by a real run);
/// when false, `output_path` holds the core-side rendering instead.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderCitationsResult {
    pub output_path: String,
    pub supported_by_engine: bool,
    pub engine_note: String,
    /// Engine stdout hit the capture cap (parser paths fail instead of
    /// returning partial data, so this is normally false there).
    #[serde(default)]
    pub truncated_stdout: bool,
    /// Engine stderr hit the capture cap; warnings may be incomplete.
    #[serde(default)]
    pub truncated_stderr: bool,
}

/// One `.bib` file in the citation library (item 13): its parsed keys
/// and the keys defined more than once inside this one file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CitationLibraryFile {
    pub path: String,
    pub keys: Vec<CitationKey>,
    pub duplicate_keys: Vec<String>,
}

/// An external-identifier citation (`@doi:…`, `@arxiv:…`, `@pmid:…`,
/// `@isbn:…`) the engine can resolve through its citations lockfile.
/// `service_host` is the ONLY host the identifier is sent to, and only
/// during a consented `--resolve-citations=update` run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalCitation {
    /// Full key as written, e.g. `doi:10.1000/xyz123`.
    pub key: String,
    /// `doi` | `arxiv` | `pmid` | `isbn`.
    pub kind: String,
    pub identifier: String,
    pub service_host: String,
    pub in_lockfile: bool,
}

/// Cross-check of a document against the `.bib` library (item 13).
/// Purely local: nothing is fetched and nothing is written.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CitationCheck {
    pub library: Vec<CitationLibraryFile>,
    /// Every distinct key cited in the document, in first-use order.
    pub document_keys: Vec<String>,
    /// Cited keys no library file defines (external keys excluded —
    /// those resolve through the lockfile, not a `.bib`).
    pub missing_keys: Vec<String>,
    /// Keys defined more than once across the whole library.
    pub duplicate_keys: Vec<String>,
    /// Library keys the document never cites.
    pub unused_keys: Vec<String>,
    pub external: Vec<ExternalCitation>,
}

/// One entry of the engine citations lockfile, for display. Fields are
/// best-effort: the lockfile stores bounded CSL fields, not full CSL.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CitationLockfileEntry {
    pub key: String,
    pub kind: Option<String>,
    pub entry_type: Option<String>,
    pub title: Option<String>,
    pub author: Option<String>,
    pub year: Option<String>,
}

/// The citations lockfile as read from disk (item 13). `exists` is
/// false for a path the engine has not created yet (an update run
/// creates it); reading never creates or modifies the file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CitationLockfile {
    pub path: String,
    pub exists: bool,
    pub version: Option<u64>,
    pub entries: Vec<CitationLockfileEntry>,
}

/// What a consented update WOULD do, shown before any network use:
/// which identifiers would be sent to which service, and which file
/// would be written. Building the plan touches neither network nor disk.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CitationUpdatePlan {
    pub input_path: String,
    pub lockfile_path: String,
    pub lockfile_exists: bool,
    /// External citations missing from the lockfile — exactly the
    /// identifiers an update run would send out, one request each.
    pub to_fetch: Vec<ExternalCitation>,
    /// External citations already locked; an update never re-fetches them.
    pub already_locked: Vec<ExternalCitation>,
}

/// Deep citeproc render request (item 13). `resolve_mode` is
/// `off` | `lockfile` (read-only, offline) | `update` (network, only
/// with `network_confirmed` — explicit per-operation consent).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenderCitationsRequest {
    pub input_path: String,
    pub bib_paths: Vec<String>,
    pub csl_path: Option<String>,
    pub lockfile_path: Option<String>,
    pub resolve_mode: String,
    pub network_confirmed: bool,
    pub to_format: String,
    pub output_path: String,
}

/// One regex match with line/column context (line and column are 1-based).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegexMatch {
    pub line: u32,
    pub column: u32,
    pub matched: String,
    pub line_text: String,
}

/// Result of `regex_preview`: matches plus a before/after diff preview.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegexPreviewResult {
    pub matches: Vec<RegexMatch>,
    pub preview: String,
    pub replacement_count: usize,
}

/// Result of `regex_apply` (writes the file in place).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegexApplyResult {
    pub replacements: usize,
    pub output_path: String,
}

/// One metadata item found in a document.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetadataItem {
    pub kind: String,
    pub key: String,
    pub value: String,
}

/// Result of `metadata_preview`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetadataPreview {
    pub items: Vec<MetadataItem>,
    pub redact_report: String,
    pub would_remove_frontmatter: bool,
    /// Engine stdout hit the capture cap (parser paths fail instead of
    /// returning partial data, so this is normally false there).
    #[serde(default)]
    pub truncated_stdout: bool,
    /// Engine stderr hit the capture cap; warnings may be incomplete.
    #[serde(default)]
    pub truncated_stderr: bool,
}

/// Result of `metadata_strip`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetadataStripResult {
    pub removed: Vec<String>,
    pub output_path: String,
    /// Engine stdout hit the capture cap (parser paths fail instead of
    /// returning partial data, so this is normally false there).
    #[serde(default)]
    pub truncated_stdout: bool,
    /// Engine stderr hit the capture cap; warnings may be incomplete.
    #[serde(default)]
    pub truncated_stderr: bool,
}

/// Result of `sanitize_preview` / `sanitize_apply`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SanitizeResult {
    pub sanitized: String,
    pub removed: Vec<String>,
    pub changed: bool,
}

/// Request body for `package_repo` (job-based).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageRepoRequest {
    pub dir_path: String,
    pub output_path: String,
    pub max_file_bytes: Option<u64>,
}

/// One full-text search hit.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchResult {
    pub item_id: String,
    pub path: String,
    pub snippet: String,
    pub rank: f64,
}

/// Result of `search_reindex`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchIndexStats {
    pub fts_available: bool,
    pub indexed_items: usize,
    pub fallback_like: bool,
}

/// An AI provider configuration. The API key is NEVER stored here — it
/// lives in the OS credential store via the `keyring` crate (see `ai.rs`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiProvider {
    pub id: String,
    pub provider: String,
    pub model: String,
    pub endpoint: Option<String>,
    pub enabled: bool,
}

/// Result of `ai_key_status`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiKeyStatus {
    pub provider_id: String,
    pub has_key: bool,
    pub backend: String,
}

/// Result of `ai_diagnostics`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiDiagnostics {
    pub keyring_available: bool,
    pub backend: String,
    pub reason: String,
    pub providers: Vec<AiProvider>,
}

/// Result of `ai_preview_edit`: the proposed text plus a line diff.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiEditPreview {
    pub edit_id: String,
    pub diff: String,
    pub proposed_text: String,
}

/// Result of `ai_accept_edit` / `ai_reject_edit`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AiEditDecision {
    pub accepted: bool,
    pub output_path: Option<String>,
}

/// Result of `tts_diagnostics` (evaluation only — see `tts.rs`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TtsDiagnostics {
    pub available: bool,
    pub engines: Vec<String>,
    pub reason: String,
    pub translation_available: bool,
    pub translation_note: String,
}

/// One publishing target for `publish_list_targets`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublishTarget {
    pub id: String,
    pub label: String,
    pub format: String,
    pub engine_supported: bool,
}

/// Request body for `publish_export` (job-based, uses convert).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublishExportRequest {
    pub input_path: String,
    pub from_format: String,
    pub target_id: String,
    pub output_path: Option<String>,
}

/// Result of `print_preview_html`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrintPreview {
    pub html: String,
    pub source_path: String,
}

/// Result of `pdf_diagnostics` (evaluation only — see `pdf_tools.rs`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PdfDiagnostics {
    pub compress_available: bool,
    pub encrypt_available: bool,
    pub engine_pdf: bool,
    pub tools: Vec<String>,
    pub reason: String,
}

/// Result of `llms_txt_generate`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmsTxtResult {
    pub output_path: String,
    pub entries: usize,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_without_network_field_load_as_offline() {
        // Regression (A1): settings stored before allow_engine_network
        // existed must load with engine network access OFF.
        let old = r#"{"theme":"system","language":"en","accent":"indigo",
            "density":"comfortable","default_output_dir":null,
            "confirm_overwrite":true}"#;
        let settings: Settings = serde_json::from_str(old).unwrap();
        let value = serde_json::to_value(&settings).unwrap();
        assert_eq!(value["allow_engine_network"], serde_json::json!(false));
    }
}
