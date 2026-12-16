import { invoke } from "@tauri-apps/api/core";
import { ar } from "./i18n/ar";
import { en, type Dict } from "./i18n/en";
import { localiseError } from "./errors";

/* ------------------------------------------------------------------ */
/* Types — field names are snake_case exactly as the Tauri contract.   */
/* ------------------------------------------------------------------ */

export type JobStatus =
  | "queued"
  | "running"
  | "succeeded"
  | "failed"
  | "cancelled";

export interface Job {
  id: string;
  kind: string;
  status: JobStatus;
  input_path: string;
  output_path: string | null;
  from_format: string;
  to_format: string | null;
  created_at: string;
  started_at: string | null;
  finished_at: string | null;
  exit_code: number | null;
  log: string;
  error: string | null;
  result_json: string | null;
}

export interface EngineStatus {
  available: boolean;
  version: string | null;
  path: string | null;
  features: string[];
  error: string | null;
}

export interface Capabilities {
  version: string;
  input_formats: string[];
  output_formats: string[];
  subcommands: string[];
  pdf_engines: string[];
}

export interface DoctorResult {
  raw: string;
}

/** Arabic font state, built by the backend from the resolved data
 * dir (the frontend never constructs paths). A failed probe rejects
 * — it is never reported as `installed: false`. */
export interface ArabicFontStatus {
  installed: boolean;
  fonts_dir: string;
  font_path: string;
  file_name: string;
  download_url: string;
  download_bytes: number;
  license: string;
  sha256: string;
}

export interface ArabicFontInstall {
  status: ArabicFontStatus;
  /** The engine's own success line. */
  message: string;
}

export interface DiffResult {
  output: string;
  /** True when the documents differ (engine --exit-code 1; not an error). */
  differs: boolean;
  exit_code: number | null;
  /** File written when the diff was exported through the engine. */
  output_path: string | null;
  /** Blocks added / removed (engine --stats; CriticMarkup spans as fallback). */
  added: number;
  removed: number;
  unchanged: number;
  modified: number;
  words_added: number;
  words_removed: number;
  format: string;
  /** Engine stdout hit the 8 MiB capture cap. */
  truncated_stdout?: boolean;
  /** Engine stderr hit the 8 MiB capture cap; warnings may be incomplete. */
  truncated_stderr?: boolean;
}

export interface DiagnosticSpan {
  file: string | null;
  start_line: number | null;
  start_col: number | null;
  end_line: number | null;
  end_col: number | null;
}

/** Structured engine diagnostic (--diagnostics=json entry). */
export interface EngineDiagnostic {
  code: string;
  severity: string;
  message: string;
  span: DiagnosticSpan | null;
  help: string | null;
  suggestion: string | null;
}

export interface LintDiagnostic {
  rule: string;
  message: string;
  line: number | null;
  severity: string;
  span: DiagnosticSpan | null;
  help: string | null;
  suggestion: string | null;
}

export interface LintOptions {
  disabled_rules: string[];
  fail_on: string | null;
}

export interface LintResult {
  diagnostics: LintDiagnostic[];
  raw: string;
  /** 1 = findings at/above fail-on (a successful lint), 0 = clean/below. */
  exit_code: number | null;
  /** Engine stdout hit the 8 MiB capture cap. */
  truncated_stdout?: boolean;
  /** Engine stderr hit the 8 MiB capture cap; warnings may be incomplete. */
  truncated_stderr?: boolean;
}

export interface InspectCounts {
  blocks: number;
  inlines: number;
  headings: number;
  tables: number;
  code_blocks: number;
  images: number;
  links: number;
}

export interface OutlineEntry {
  level: number;
  title: string;
}

export interface InspectResult {
  raw: string;
  format: string | null;
  headings: string[];
  mode: string | null;
  config: string | null;
  extensions: string[];
  metadata_keys: string[];
  counts: InspectCounts | null;
  outline: OutlineEntry[];
  /** Engine stdout hit the 8 MiB capture cap. */
  truncated_stdout?: boolean;
  /** Engine stderr hit the 8 MiB capture cap; warnings may be incomplete. */
  truncated_stderr?: boolean;
}

export interface DocumentLink {
  kind: "link" | "image";
  text: string;
  target: string;
  title: string;
  category: "external" | "anchor" | "local" | "email" | "embedded" | "other";
  status: "ok" | "missing" | "anchor-ok" | "anchor-missing" | "unchecked";
  resolved_path: string | null;
  size_bytes: number | null;
}

export interface DocumentLinksResult {
  links: DocumentLink[];
  broken: number;
  unchecked: number;
  /** Engine stdout hit the 8 MiB capture cap. */
  truncated_stdout?: boolean;
  /** Engine stderr hit the 8 MiB capture cap; warnings may be incomplete. */
  truncated_stderr?: boolean;
}

export interface ExtractedAsset {
  path: string;
  size_bytes: number;
}

export interface ExtractAssetsResult {
  output_dir: string;
  assets: ExtractedAsset[];
  warnings: string;
  /** Engine stdout hit the 8 MiB capture cap. */
  truncated_stdout?: boolean;
  /** Engine stderr hit the 8 MiB capture cap; warnings may be incomplete. */
  truncated_stderr?: boolean;
}

export interface FormatOptions {
  wrap: string | null;
  columns: number | null;
}

export interface FormatPreviewResult {
  formatted: string;
  changed: boolean;
  /** From `fmt --check` (exit 1 = would reformat). Status only, no write. */
  needs_format: boolean;
  check_raw: string;
  /** Engine stdout hit the 8 MiB capture cap. */
  truncated_stdout?: boolean;
  /** Engine stderr hit the 8 MiB capture cap; warnings may be incomplete. */
  truncated_stderr?: boolean;
}

export type Theme = "system" | "dark" | "amoled" | "light";
export type Language = "en" | "ar";
export type Density = "comfortable" | "compact";

export interface Settings {
  theme: Theme;
  language: Language;
  accent: string;
  density: Density;
  default_output_dir: string | null;
  confirm_overwrite: boolean;
  global_hotkey_enabled: boolean;
  /** Canonical shortcut spelling, e.g. "Ctrl+Alt+W". */
  global_hotkey: string;
  /** Close hides to the system tray instead of quitting (opt-in). */
  close_to_tray: boolean;
  /** Minimize hides to the system tray instead of the taskbar (opt-in). */
  minimize_to_tray: boolean;
  /**
   * Allow the engine to use the network (remote images/includes).
   * Default false: conversions/builds run with --offline where accepted.
   */
  allow_engine_network: boolean;
  /** Start with Windows (opt-in). Mirror of the OS registration;
   *  the live status from getAutostartStatus is the truth. */
  autostart_enabled: boolean;
  /** Autostart launches start hidden in the tray (opt-in). */
  autostart_minimized: boolean;
  /** Periodic (daily) update checks (opt-in, notify only). */
  periodic_update_check: boolean;
}

/** Live start-with-Windows state (OS registration, not the mirror). */
export interface AutostartStatus {
  supported: boolean;
  enabled: boolean;
  /** Portable run: enabling is refused, disabling still works. */
  portable: boolean;
  error: string | null;
}

/** One target's latest-release comparison (notify only). */
export interface ReleaseCheck {
  target: "app" | "engine";
  repo: string;
  current_version: string;
  latest_version: string | null;
  state: "no_release" | "up_to_date" | "update_available" | "newer_than_latest" | "error";
  update_available: boolean;
  release_url: string | null;
  published_at: string | null;
  error: string | null;
}

/** Result of one update check (app + pinned engine). */
export interface UpdateCheckResult {
  checked_at: string;
  app: ReleaseCheck;
  engine: ReleaseCheck;
}

/** Live registration state of the global show/hide hotkey. */
export interface HotkeyStatus {
  supported: boolean;
  enabled: boolean;
  shortcut: string;
  registered: boolean;
  error: string | null;
}

/** Storage layout for this run: installed AppData vs portable. */
export interface PortableStatus {
  mode: "installed" | "portable" | "portable-fallback";
  data_dir: string;
  exe_dir: string | null;
  marker_present: boolean;
  warning: string | null;
}

export interface Preset {
  id: string;
  name: string;
  from_format: string;
  to_format: string;
  options_json: string;
}

export interface RecentFile {
  path: string;
  last_opened: string;
  from_format: string | null;
}

export interface LibraryItem {
  id: string;
  path: string;
  added_at: string;
  collection_id: string | null;
  favorite: boolean;
  tags: string[];
}

/* Phase 2 types — snake_case exactly as the Tauri contract. */

export interface Heading {
  level: number;
  title: string;
  line: number;
}

export interface FrontmatterField {
  key: string;
  value: string;
}

export interface Frontmatter {
  fields: FrontmatterField[];
  raw: string;
}

export interface Collection {
  id: string;
  name: string;
  created_at: string;
}

export interface EngineTemplate {
  name: string;
  description: string;
}

export interface UserTemplate {
  id: string;
  name: string;
  content: string;
  created_at: string;
}

export interface WorkflowStep {
  kind: string;
  params_json: string;
}

export interface WorkflowDef {
  id: string;
  name: string;
  steps: WorkflowStep[];
  created_at: string;
}

export interface WatchFolder {
  id: string;
  path: string;
  added_at: string;
  last_scan_at: string | null;
}

export interface WatchEvent {
  kind: string;
  path: string;
}

export interface SnapshotInfo {
  id: string;
  path: string;
  hash: string;
  created_at: string;
}

export interface DocumentContent {
  content: string;
  hash: string;
  truncated: boolean;
  /** True when content is partial (over the read cap) or lossy
   * (not valid UTF-8): never write it back over the file. */
  read_only: boolean;
}

export interface MergeRequest {
  input_paths: string[];
  output_path: string;
  separator: string;
}

export interface SplitRequest {
  input_path: string;
  level: number;
  output_dir: string;
}

export interface BuildRequest {
  inputs: string[];
  output_dir: string;
  target: string | null;
}

export interface BackupSummary {
  path: string;
  presets: number;
  library_items: number;
  templates: number;
  workflows: number;
  watch_folders: number;
  recent: number;
}

export interface ScaffoldResult {
  dir: string;
  files: string[];
  /** Engine stdout hit the 8 MiB capture cap. */
  truncated_stdout?: boolean;
  /** Engine stderr hit the 8 MiB capture cap; warnings may be incomplete. */
  truncated_stderr?: boolean;
}

export interface TextFile {
  content: string;
  truncated: boolean;
}

export interface RenderPreviewResult {
  html: string;
  /** Engine diagnostics for the render (e.g. W_DIAGRAM_UNSUPPORTED). */
  diagnostics: EngineDiagnostic[];
}

/* Phase 3 types — snake_case exactly as the Tauri contract. */

export interface OcrDiagnostics {
  available: boolean;
  engine: string | null;
  version: string | null;
  languages: string[];
  reason: string;
  path: string | null;
  pdftotext_available: boolean;
}

export interface OcrRequest {
  image_path: string;
  language: string;
}

export interface OcrJobResult {
  text: string;
  chars: number;
  truncated: boolean;
}

export interface CitationKey {
  key: string;
  entry_type: string;
  title: string | null;
}

export interface CitationInsertResult {
  content: string;
  inserted: boolean;
}

export interface RenderCitationsResult {
  output_path: string;
  supported_by_engine: boolean;
  engine_note: string;
  /** Engine stdout hit the 8 MiB capture cap. */
  truncated_stdout?: boolean;
  /** Engine stderr hit the 8 MiB capture cap; warnings may be incomplete. */
  truncated_stderr?: boolean;
}

export interface CitationLibraryFile {
  path: string;
  keys: CitationKey[];
  duplicate_keys: string[];
}

export interface ExternalCitation {
  key: string;
  kind: string;
  identifier: string;
  service_host: string;
  in_lockfile: boolean;
}

export interface CitationCheck {
  library: CitationLibraryFile[];
  document_keys: string[];
  missing_keys: string[];
  duplicate_keys: string[];
  unused_keys: string[];
  external: ExternalCitation[];
}

export interface CitationLockfileEntry {
  key: string;
  kind: string | null;
  entry_type: string | null;
  title: string | null;
  author: string | null;
  year: string | null;
}

export interface CitationLockfile {
  path: string;
  exists: boolean;
  version: number | null;
  entries: CitationLockfileEntry[];
}

export interface CitationUpdatePlan {
  input_path: string;
  lockfile_path: string;
  lockfile_exists: boolean;
  to_fetch: ExternalCitation[];
  already_locked: ExternalCitation[];
}

export type CitationResolveMode = "off" | "lockfile" | "update";

export interface RenderCitationsRequest {
  input_path: string;
  bib_paths: string[];
  csl_path: string | null;
  lockfile_path: string | null;
  resolve_mode: CitationResolveMode;
  network_confirmed: boolean;
  to_format: string;
  output_path: string;
}

export interface RegexMatch {
  line: number;
  column: number;
  matched: string;
  line_text: string;
}

export interface RegexPreviewResult {
  matches: RegexMatch[];
  preview: string;
  replacement_count: number;
}

export interface RegexApplyResult {
  replacements: number;
  output_path: string;
}

export interface MetadataItem {
  kind: string;
  key: string;
  value: string;
}

export interface MetadataPreview {
  items: MetadataItem[];
  redact_report: string;
  would_remove_frontmatter: boolean;
  /** Engine stdout hit the 8 MiB capture cap. */
  truncated_stdout?: boolean;
  /** Engine stderr hit the 8 MiB capture cap; warnings may be incomplete. */
  truncated_stderr?: boolean;
}

export interface MetadataStripResult {
  removed: string[];
  output_path: string;
  /** Engine stdout hit the 8 MiB capture cap. */
  truncated_stdout?: boolean;
  /** Engine stderr hit the 8 MiB capture cap; warnings may be incomplete. */
  truncated_stderr?: boolean;
}

export interface SanitizeResult {
  sanitized: string;
  removed: string[];
  changed: boolean;
}

export interface PackageRepoRequest {
  dir_path: string;
  output_path: string;
  max_file_bytes: number | null;
}

export interface PackageRepoJobResult {
  output_path: string;
  files: string[];
  skipped: string[];
}

export interface SearchResult {
  item_id: string;
  path: string;
  snippet: string;
  rank: number;
}

export interface SearchIndexStats {
  fts_available: boolean;
  indexed_items: number;
  fallback_like: boolean;
}

export interface AiProvider {
  id: string;
  provider: string;
  model: string;
  endpoint: string | null;
  enabled: boolean;
}

export interface AiKeyStatus {
  provider_id: string;
  has_key: boolean;
  backend: string;
}

export interface AiDiagnostics {
  keyring_available: boolean;
  backend: string;
  reason: string;
  providers: AiProvider[];
}

export interface AiEditPreview {
  edit_id: string;
  diff: string;
  proposed_text: string;
}

export interface AiEditDecision {
  accepted: boolean;
  output_path: string | null;
}

export interface TtsDiagnostics {
  available: boolean;
  engines: string[];
  reason: string;
  translation_available: boolean;
  translation_note: string;
}

export interface PublishTarget {
  id: string;
  label: string;
  format: string;
  engine_supported: boolean;
}

export interface PublishExportRequest {
  input_path: string;
  from_format: string;
  target_id: string;
  output_path: string | null;
}

export interface PrintPreview {
  html: string;
  source_path: string;
}

export interface PdfDiagnostics {
  compress_available: boolean;
  encrypt_available: boolean;
  engine_pdf: boolean;
  tools: string[];
  reason: string;
}

export interface LlmsTxtResult {
  output_path: string;
  entries: number;
}

/** One installed plugin with its requested permissions and grants. */
export interface PluginInfo {
  id: string;
  name: string;
  version: string;
  permissions: string[];
  /** Permissions explicitly granted in the policy (default is deny). */
  granted: string[];
  entry_point: string;
}

export interface MetadataEntry {
  key: string;
  value: string;
}

export interface ConvertRequest {
  input_path: string;
  from_format: string;
  to_format: string;
  output_path: string | null;
  output_dir: string | null;
  overwrite: boolean;
  pdf_engine: string | null;
  standalone: boolean;
  toc: boolean;
  pdf_watermark: string | null;
  pdf_page_numbers: { style: string; start: number } | null;
  /** PDF only: fail the conversion on any engine warning
   * (e.g. missing Arabic glyphs) instead of writing a broken PDF. */
  fail_if_warnings: boolean;
  /** PDF only: article | report | book | letter | resume | slides. */
  pdf_preset: string | null;
  /** PDF only: a-2b | a-2u | ua-1. */
  pdf_standard: string | null;
  /** PDF only: footnotes as endnotes instead of page-bottom. */
  pdf_notes_endnotes: boolean;
  /** PDF only: embedded-PDF image budget MiB 1–4096; null = 256. */
  pdf_max_image_mib: number | null;
  /** 1–6, only with toc. */
  toc_depth: number | null;
  number_sections: boolean;
  /** HTML only: embed local resources as data URIs. */
  embed_resources: boolean;
  /** auto | none | preserve. */
  wrap: string | null;
  /** lf | crlf | native. */
  eol: string | null;
  dpi: number | null;
  /** HTML only: render TeX math to inline SVG. */
  math_svg: boolean;
  /** docx/pptx/odt only; extension must match to_format. */
  reference_doc: string | null;
  metadata: MetadataEntry[];
  /** Engine loss report on stderr; never blocks the conversion. */
  loss_report: boolean;
  /** Render mermaid/dot/d2 fences to SVG (x_diagrams, Markdown-family input). */
  diagrams: boolean;
  /** Render inline-data chart fences to SVG (x_charts, Markdown-family input). */
  charts: boolean;
  /** Separate consent: charts may read source:/file: data beside the document. */
  chart_external_sources: boolean;
}

/** One loss event (engine audit / --loss-report=json schema). */
export interface LossEvent {
  code: string;
  severity: string;
  category: string;
  origin: string | null;
  message: string;
  subject: string | null;
  node_kind: string | null;
  location: {
    file: string | null;
    start_line: number | null;
    start_col: number | null;
    end_line: number | null;
    end_col: number | null;
  } | null;
  count: number;
}

export interface LossSummary {
  events: number;
  dropped: number;
  degraded: number;
  flattened: number;
  categories: Record<string, number>;
  fidelity_score: number;
  status: string;
}

export interface LossReport {
  version: number;
  source_format: string;
  target_format: string;
  summary: LossSummary;
  events: LossEvent[];
}

export interface AuditRequest {
  input_path: string;
  from_format: string | null;
  to_format: string;
  fail_on: string | null;
}

export interface AuditResult {
  report: LossReport | null;
  raw: string;
  exit_code: number | null;
  truncated_stdout: boolean;
  truncated_stderr: boolean;
}

export interface ChunkRequest {
  input_path: string;
  max_tokens: number;
  overlap: number;
  output_path: string | null;
}

export interface DiffRequest {
  a_path: string;
  b_path: string;
  format: string;
  /** Default true; false sends --no-word-level. */
  word_level?: boolean | null;
  author?: string | null;
  date?: string | null;
  /** Engine export target (required for docx/pdf). */
  output_path?: string | null;
}

export interface RedactRequest {
  input_path: string;
  profile: string;
  terms: string[];
  patterns: string[];
  ignore_case: boolean;
  scrub_metadata: boolean;
  verify: boolean;
  /** Null = preview (dry-run, writes nothing). */
  output_path: string | null;
}

export interface RedactLeak {
  location: string;
  category: string;
  detail: string;
}

export interface RedactVerification {
  passed: boolean;
  format: string | null;
  checks: string[];
  leaks: RedactLeak[];
}

/** Counts only + metadata key names — never matched values. */
export interface RedactReport {
  counts: Record<string, number>;
  metadata_keys: string[];
  exif_images: number;
  other_scrubbed_images: number;
  skipped_images: number;
  comments: number;
  verification: RedactVerification | null;
}

export interface RedactResult {
  report: RedactReport | null;
  raw: string;
  output_path: string | null;
  exit_code: number | null;
  truncated_stdout: boolean;
  truncated_stderr: boolean;
}

export interface SarifExportResult {
  output_path: string;
  exit_code: number | null;
  bytes: number;
  truncated_stdout: boolean;
  truncated_stderr: boolean;
}

export interface AstLine {
  depth: number;
  label: string;
}

export interface InspectSectionResult {
  section: string;
  items: string[];
  ast: AstLine[];
  raw: string;
  truncated_stdout: boolean;
  truncated_stderr: boolean;
}

/* --- Item 8: extract / PDF reader / llms.txt --- */

export interface ExtractRequest {
  input_path: string;
  from_format?: string | null;
  /** markdown | llm-markdown | json */
  output_format: string;
  clean: boolean;
  main_content: boolean;
  /** OCR scanned PDF pages via the guided local Tesseract. The
   * engine --ocr command is built by the backend; never UI input. */
  ocr_scanned_pdf: boolean;
  ocr_language?: string | null;
  output_path?: string | null;
}

export interface ExtractHeading {
  level: number;
  text: string;
}

export interface ExtractResult {
  format: string;
  title: string | null;
  text: string;
  headings: ExtractHeading[];
  link_count: number;
  table_count: number;
  code_block_count: number;
  diagnostics: EngineDiagnostic[];
  /** 1-based image-only PDF pages still needing OCR. */
  scanned_pages: number[];
  ocr_used: boolean;
  chars: number;
  words: number;
  output_path: string | null;
  exit_code: number | null;
  truncated_stdout: boolean;
  truncated_stderr: boolean;
}

export interface EmitLlmsTxtRequest {
  input_paths: string[];
  output_dir: string;
  /** html | llm-markdown */
  page_format: string;
  clean_markup: boolean;
  main_content: boolean;
}

export interface EmitLlmsTxtResult {
  output_dir: string;
  llms_txt_path: string;
  llms_full_txt_path: string;
  llms_txt: string;
  llms_full_chars: number;
  page_count: number;
  exit_code: number | null;
  truncated_stdout: boolean;
  truncated_stderr: boolean;
}

/* --- Item 9: mail merge (engine `merge`; NOT the Editor's
 * document merge above) --- */

export interface MailMergeRequest {
  template_path: string;
  data_path: string;
  output_dir: string;
  /** e.g. "{{name | slug}}-{{@index}}.pdf"; null = engine default. */
  filename_pattern?: string | null;
  from_format?: string | null;
  to_format: string;
  /** csv | tsv | json | yaml | yml | xlsx; null = from extension. */
  data_format?: string | null;
  /** XLSX only: worksheet name or 1-based index. */
  sheet?: string | null;
  /** XLSX only: A1 notation, e.g. "A1:D50". */
  range?: string | null;
  standalone: boolean;
  /** Fail rows with undefined {{placeholders}} (default on). */
  strict: boolean;
  /** Local layout template file only (never a URL). */
  layout_template_path?: string | null;
  /** Local .css file only (never a URL). */
  css_path?: string | null;
  pdf_preset?: string | null;
  pdf_standard?: string | null;
  /** Copied from the preview result; the writing run refuses when
   * the template/data contents changed since the preview. */
  preview_fingerprint?: string | null;
}

export interface MailMergeFile {
  index: number;
  path: string;
  relative: string;
  format: string;
  bytes: number;
}

export interface MailMergeRowError {
  index: number;
  path: string;
  error: string;
}

export interface MailMergeResult {
  rendered: number;
  failed: number;
  total: number;
  dry_run: boolean;
  output_dir: string;
  elapsed_ms: number;
  files: MailMergeFile[];
  errors: MailMergeRowError[];
  exit_code: number | null;
  truncated_stdout: boolean;
  truncated_stderr: boolean;
  /** Fingerprint of the previewed input contents + options. */
  input_fingerprint: string;
}


/* --- Item 10: project build / weavon.yaml profiles --- */

export interface DangerousKey {
  key: string;
  /** "top-level" | "profile:<name>" | "target:<format>" | "file" */
  scope: string;
  value_preview: string;
}

export interface ProjectProfile {
  name: string;
  keys: string[];
  dangerous_keys: string[];
}

export interface ProjectInfo {
  project_dir: string;
  config_path: string | null;
  config_in_parent: boolean;
  title: string | null;
  chapters: string[];
  targets: string[];
  profiles: ProjectProfile[];
  dangerous_keys: DangerousKey[];
  unknown_keys: string[];
  config_text: string | null;
  config_truncated: boolean;
  /** "untrusted" | "trusted" | "changed" (file edited since grant) */
  trust_state: string;
  config_sha256: string | null;
  parse_warnings: string[];
}

export interface ProjectBuildRequest {
  project_dir: string;
  config_path?: string | null;
  /** "book" | "profile" | "batch" */
  mode: string;
  inputs: string[];
  targets: string[];
  profile?: string | null;
  output_dir: string;
  to_format?: string | null;
  standalone: boolean;
  keep_going: boolean;
  jobs?: number | null;
  /** "default" (.weavon-cache beside project) | "off" | "dir" */
  cache_mode: string;
  cache_dir?: string | null;
  clean_output: boolean;
  clean_markup: boolean;
  main_content: boolean;
  emit_llms_txt: boolean;
  verbose: boolean;
}

export interface ProjectBuildResult {
  mode: string;
  succeeded: number;
  failed: number;
  total: number;
  elapsed_ms: number;
  output_dir: string;
  cache_enabled: boolean;
  cache_hits: number | null;
  cache_misses: number | null;
  outputs: string[];
  outputs_truncated: boolean;
}


/* Live watch / preview sessions (item 11). Long-lived engine
 * processes owned by the backend, not jobs: no timeout, explicit
 * stop, killed on app exit. */
export type LiveKind = "watch" | "preview";
export type LiveState = "starting" | "running" | "stopping" | "exited" | "failed";

export interface LiveSession {
  id: string;
  kind: LiveKind;
  state: LiveState;
  input_path: string;
  output_path: string | null;
  format: string | null;
  /** Validated http://127.0.0.1:<port>/ (preview only). */
  url: string | null;
  started_at: string;
  rebuild_count: number;
  last_event: string | null;
  last_event_at: string | null;
  last_error: string | null;
  exit_code: number | null;
  log_tail: string[];
}

export interface WatchRequest {
  input_path: string;
  output_path: string;
  from_format?: string | null;
  to_format?: string | null;
  interval_ms?: number | null;
  standalone?: boolean;
}

export interface PreviewRequest {
  input_path: string;
  from_format?: string | null;
  format?: string | null;
  /** Slides only: explicit acceptance that the browser loads
   * reveal.js from unpkg (network). Backend refuses without it. */
  acknowledge_network?: boolean;
}

export interface PreviewCursor {
  line: number | null;
  end_line: number | null;
  file: string | null;
}

/* ------------------------------------------------------------------ */
/* Invoke wrappers                                                     */
/* ------------------------------------------------------------------ */

export const api = {
  engineStatus: () => invoke<EngineStatus>("engine_status"),
  engineCapabilities: () => invoke<Capabilities>("engine_capabilities"),
  engineDoctor: () => invoke<DoctorResult>("engine_doctor"),
  arabicFontStatus: () => invoke<ArabicFontStatus>("arabic_font_status"),
  /** `confirmed` is the explicit per-operation consent from the
   * download dialog; the backend refuses without it. */
  arabicFontInstallNetwork: (confirmed: boolean) =>
    invoke<ArabicFontInstall>("arabic_font_install_network", { confirmed }),
  arabicFontInstallFromFolder: (from_dir: string) =>
    invoke<ArabicFontInstall>("arabic_font_install_from_folder", { fromDir: from_dir }),

  submitConvert: (req: ConvertRequest) => invoke<Job>("submit_convert", { req }),
  liveStartWatch: (req: WatchRequest) => invoke<LiveSession>("live_start_watch", { req }),
  liveStartPreview: (req: PreviewRequest) =>
    invoke<LiveSession>("live_start_preview", { req }),
  liveStop: (id: string) => invoke<LiveSession>("live_stop", { id }),
  liveList: () => invoke<LiveSession[]>("live_list"),
  liveSyncLine: (id: string, line: number) => invoke<void>("live_sync_line", { id, line }),
  liveCursor: (id: string) => invoke<PreviewCursor>("live_cursor", { id }),
  /** Opens the session's validated loopback URL in the browser. */
  liveOpenPreview: (id: string) => invoke<string>("live_open_preview", { id }),
  /** Loss audit before converting; informational, never blocks. */
  auditDocument: (req: AuditRequest) => invoke<AuditResult>("audit_document", { req }),
  submitChunk: (req: ChunkRequest) => invoke<Job>("submit_chunk", { req }),
  runDiff: (req: DiffRequest) => invoke<DiffResult>("run_diff", { req }),
  redactDocument: (req: RedactRequest) => invoke<RedactResult>("redact_document", { req }),
  lintDocument: (path: string, options?: LintOptions) =>
    invoke<LintResult>("lint_document", { path, options: options ?? null }),
  lintSarifExport: (path: string, options: LintOptions, output_path: string) =>
    invoke<SarifExportResult>("lint_sarif_export", { path, options, outputPath: output_path }),
  inspectSection: (path: string, section: string) =>
    invoke<InspectSectionResult>("inspect_section", { path, section }),
  /** Clean extraction (item 8): Markdown / LLM Markdown / JSON. */
  extractDocument: (req: ExtractRequest) =>
    invoke<ExtractResult>("extract_document", { req }),
  /** Born-digital PDF reading for the Reader; pass a language to
   * OCR scanned pages through the guided local Tesseract. */
  readPdfDocument: (path: string, ocr_language?: string | null) =>
    invoke<ExtractResult>("read_pdf_document", {
      path,
      ocrLanguage: ocr_language ?? null,
    }),
  /** The engine's real build --emit-llms-txt (item 8). */
  emitLlmsTxt: (req: EmitLlmsTxtRequest) =>
    invoke<EmitLlmsTxtResult>("emit_llms_txt", { req }),
  /** Mail-merge dry-run preview (item 9): planned files + row
   * errors, writes nothing. */
  previewMailMerge: (req: MailMergeRequest) =>
    invoke<MailMergeResult>("preview_mail_merge", { req }),
  /** The writing mail-merge run as a background job (item 9). */
  submitMailMerge: (req: MailMergeRequest) =>
    invoke<Job>("submit_mail_merge", { req }),
  /** Inspect a project folder / YAML file (item 10): our own parse
   * of weavon.yaml + recorded trust state. Engine never runs on an
   * untrusted config. */
  inspectProject: (path: string) =>
    invoke<ProjectInfo>("inspect_project", { path }),
  /** Grant/revoke trust bound to the config's exact current bytes. */
  setProjectTrust: (config_path: string, trusted: boolean) =>
    invoke<ProjectInfo>("set_project_trust", { configPath: config_path, trusted }),
  /** Project build job (item 10): book/profile need recorded
   * trust; plain batch runs with --no-config. */
  submitProjectBuild: (req: ProjectBuildRequest) =>
    invoke<Job>("submit_project_build", { req }),
  inspectDocument: (path: string) => invoke<InspectResult>("inspect_document", { path }),
  documentLinks: (path: string) => invoke<DocumentLinksResult>("document_links", { path }),
  extractAssets: (path: string, output_dir: string) =>
    invoke<ExtractAssetsResult>("extract_assets", { path, outputDir: output_dir }),
  formatPreview: (path: string, options?: FormatOptions) =>
    invoke<FormatPreviewResult>("format_preview", { path, options: options ?? null }),

  getJob: (id: string) => invoke<Job | null>("get_job", { id }),
  listJobs: (limit: number) => invoke<Job[]>("list_jobs", { limit }),
  cancelJob: (id: string) => invoke<boolean>("cancel_job", { id }),
  retryJob: (id: string) => invoke<Job>("retry_job", { id }),

  getSettings: () => invoke<Settings>("get_settings"),
  // Rust arg name is `settings` (not `s`).
  saveSettings: (settings: Settings) => invoke<void>("save_settings", { settings }),
  getHotkeyStatus: () => invoke<HotkeyStatus>("get_hotkey_status"),
  getPortableStatus: () => invoke<PortableStatus>("get_portable_status"),
  getAutostartStatus: () => invoke<AutostartStatus>("get_autostart_status"),
  setAutostart: (enabled: boolean) =>
    invoke<AutostartStatus>("set_autostart", { enabled }),
  /** Manual (periodic=false, consented by the press) or periodic
   *  (opt-in + daily interval enforced in Rust) update check. */
  checkForUpdates: (periodic: boolean) =>
    invoke<UpdateCheckResult>("check_for_updates", { periodic }),
  getLastUpdateCheck: () =>
    invoke<UpdateCheckResult | null>("get_last_update_check"),
  openReleasesPage: (target: "app" | "engine") =>
    invoke<void>("open_releases_page", { target }),
  /** Drain file paths queued from launch args / a second launch. */
  takePendingOpenFiles: () => invoke<string[]>("take_pending_open_files"),

  listPresets: () => invoke<Preset[]>("list_presets"),
  savePreset: (req: { name: string; from_format: string; to_format: string; options_json: string }) =>
    invoke<Preset>("save_preset", { req }),
  deletePreset: (id: string) => invoke<boolean>("delete_preset", { id }),

  listRecent: (limit: number) => invoke<RecentFile[]>("list_recent", { limit }),
  listLibrary: () => invoke<LibraryItem[]>("list_library"),
  addLibraryItem: (path: string) => invoke<LibraryItem>("add_library_item", { path }),
  removeLibraryItem: (id: string) => invoke<boolean>("remove_library_item", { id }),

  readTextFile: (path: string) => invoke<TextFile>("read_text_file", { path }),
  renderPreview: (req: {
    input_path: string;
    from_format: string;
    diagrams?: boolean;
    charts?: boolean;
  }) => invoke<RenderPreviewResult>("render_preview", { req }),

  revealInFolder: (path: string) => invoke<void>("reveal_in_folder", { path }),
  openFile: (path: string) => invoke<void>("open_file", { path }),

  /* --- Phase 2: editor --- */
  getDocument: (path: string) => invoke<DocumentContent>("get_document", { path }),
  /** `expectedHash` is the hash from load/last save; the backend
   * refuses when the file changed on disk since (no clobber). */
  saveDocument: (path: string, content: string, expectedHash: string) =>
    invoke<string>("save_document", { path, content, expectedHash }),
  /** Plain export write to a user-picked target (save-dialog consent). */
  writeTextFile: (path: string, content: string) =>
    invoke<string>("write_text_file", { path, content }),
  renderMarkdownText: (
    text: string,
    from_format: string,
    diagrams = false,
    charts = false,
  ) =>
    invoke<RenderPreviewResult>("render_markdown_text", {
      text,
      fromFormat: from_format,
      diagrams,
      charts,
    }),
  getDocumentOutline: (path: string) => invoke<Heading[]>("get_document_outline", { path }),
  moveHeadingBlock: (path: string, line: number, up: boolean) =>
    invoke<DocumentContent>("move_heading_block", { path, line, up }),
  parseFrontmatter: (path: string) => invoke<Frontmatter>("parse_frontmatter", { path }),
  saveFrontmatter: (path: string, fields: FrontmatterField[]) =>
    invoke<boolean>("save_frontmatter", { path, fields }),
  listSnapshots: (path: string) => invoke<SnapshotInfo[]>("list_snapshots", { path }),
  createSnapshot: (path: string) => invoke<SnapshotInfo>("create_snapshot", { path }),
  restoreSnapshot: (id: string) => invoke<boolean>("restore_snapshot", { id }),

  /* --- Phase 2: library / collections --- */
  listCollections: () => invoke<Collection[]>("list_collections"),
  createCollection: (name: string) => invoke<Collection>("create_collection", { name }),
  deleteCollection: (id: string) => invoke<boolean>("delete_collection", { id }),
  setLibraryItemCollection: (id: string, collection_id: string | null) =>
    invoke<boolean>("set_library_item_collection", { id, collectionId: collection_id }),
  setLibraryItemFavorite: (id: string, favorite: boolean) =>
    invoke<boolean>("set_library_item_favorite", { id, favorite }),
  tagLibraryItem: (id: string, tag: string) => invoke<boolean>("tag_library_item", { id, tag }),
  untagLibraryItem: (id: string, tag: string) =>
    invoke<boolean>("untag_library_item", { id, tag }),

  /* --- Phase 2: templates --- */
  listEngineTemplates: () => invoke<EngineTemplate[]>("list_engine_templates"),
  scaffoldTemplate: (name: string, dir: string) =>
    invoke<ScaffoldResult>("scaffold_template", { name, dir }),
  listTemplates: () => invoke<UserTemplate[]>("list_templates"),
  saveTemplate: (name: string, content: string) =>
    invoke<UserTemplate>("save_template", { name, content }),
  deleteTemplate: (id: string) => invoke<boolean>("delete_template", { id }),
  applyTemplate: (id: string, dir: string, name: string) =>
    invoke<string>("apply_template", { id, dir, name }),

  /* --- Phase 2: merge / split / build jobs --- */
  submitMerge: (req: MergeRequest) => invoke<Job>("submit_merge", { req }),
  submitSplit: (req: SplitRequest) => invoke<Job>("submit_split", { req }),
  submitBuild: (req: BuildRequest) => invoke<Job>("submit_build", { req }),

  /* --- Phase 2: watch folders --- */
  listWatchFolders: () => invoke<WatchFolder[]>("list_watch_folders"),
  addWatchFolder: (path: string) => invoke<WatchFolder>("add_watch_folder", { path }),
  removeWatchFolder: (id: string) => invoke<boolean>("remove_watch_folder", { id }),
  scanWatchFolder: (id: string) => invoke<WatchEvent[]>("scan_watch_folder", { id }),

  /* --- Phase 2: workflows --- */
  listWorkflows: () => invoke<WorkflowDef[]>("list_workflows"),
  saveWorkflow: (def: WorkflowDef) => invoke<WorkflowDef>("save_workflow", { def }),
  deleteWorkflow: (id: string) => invoke<boolean>("delete_workflow", { id }),
  runWorkflow: (id: string, ai_consent = false) =>
    invoke<Job>("run_workflow", { id, aiConsent: ai_consent }),

  /* --- Phase 2: backup --- */
  exportBackup: (path: string) => invoke<BackupSummary>("export_backup", { path }),
  importBackup: (path: string) => invoke<BackupSummary>("import_backup", { path }),

  /* --- Phase 3: OCR --- */
  ocrDiagnostics: () => invoke<OcrDiagnostics>("ocr_diagnostics"),
  ocrImage: (req: OcrRequest) => invoke<Job>("ocr_image", { req }),

  /* --- Phase 3: citations --- */
  citationKeys: (bib_path: string) => invoke<CitationKey[]>("citation_keys", { bibPath: bib_path }),
  insertCitation: (path: string, key: string, line: number | null) =>
    invoke<CitationInsertResult>("insert_citation", { path, key, line }),
  renderWithCitations: (
    input_path: string,
    bib_path: string,
    csl_path: string | null,
    to_format: string,
    output_path: string,
  ) =>
    invoke<RenderCitationsResult>("render_with_citations", {
      inputPath: input_path,
      bibPath: bib_path,
      cslPath: csl_path,
      toFormat: to_format,
      outputPath: output_path,
    }),

  citationCheck: (
    input_path: string,
    bib_paths: string[],
    lockfile_path: string | null,
  ) => invoke<CitationCheck>("citation_check", { inputPath: input_path, bibPaths: bib_paths, lockfilePath: lockfile_path }),
  citationLockfile: (lockfile_path: string) =>
    invoke<CitationLockfile>("citation_lockfile", { lockfilePath: lockfile_path }),
  citationUpdatePlan: (input_path: string, lockfile_path: string) =>
    invoke<CitationUpdatePlan>("citation_update_plan", { inputPath: input_path, lockfilePath: lockfile_path }),
  renderCitationsDeep: (req: RenderCitationsRequest) =>
    invoke<RenderCitationsResult>("render_citations_deep", { req }),

  /* --- Phase 3: regex / metadata / sanitize --- */
  regexPreview: (path: string, pattern: string, replacement: string) =>
    invoke<RegexPreviewResult>("regex_preview", { path, pattern, replacement }),
  regexApply: (path: string, pattern: string, replacement: string) =>
    invoke<RegexApplyResult>("regex_apply", { path, pattern, replacement }),
  metadataPreview: (path: string) => invoke<MetadataPreview>("metadata_preview", { path }),
  metadataStrip: (path: string, output_path: string) =>
    invoke<MetadataStripResult>("metadata_strip", { path, outputPath: output_path }),
  sanitizePreview: (path: string) => invoke<SanitizeResult>("sanitize_preview", { path }),
  sanitizeApply: (path: string) => invoke<SanitizeResult>("sanitize_apply", { path }),

  /* --- Phase 3: repo packaging --- */
  packageRepo: (req: PackageRepoRequest) => invoke<Job>("package_repo", { req }),

  /* --- Phase 3: full-text search --- */
  searchFulltext: (query: string, limit: number) =>
    invoke<SearchResult[]>("search_fulltext", { query, limit }),
  searchReindex: () => invoke<SearchIndexStats>("search_reindex"),

  /* --- Phase 3: AI providers / edit review --- */
  aiListProviders: () => invoke<AiProvider[]>("ai_list_providers"),
  // `api_key` is passed only for this call and never stored in state.
  aiSaveProvider: (provider: AiProvider, api_key: string | null) =>
    invoke<AiProvider>("ai_save_provider", { provider, apiKey: api_key }),
  aiDeleteKey: (provider_id: string) => invoke<boolean>("ai_delete_key", { providerId: provider_id }),
  aiKeyStatus: (provider_id: string) => invoke<AiKeyStatus>("ai_key_status", { providerId: provider_id }),
  aiDiagnostics: () => invoke<AiDiagnostics>("ai_diagnostics"),
  aiPreviewEdit: (provider_id: string, path: string, text: string, instruction: string) =>
    invoke<AiEditPreview>("ai_preview_edit", { providerId: provider_id, path, text, instruction }),
  aiAcceptEdit: (edit_id: string) => invoke<AiEditDecision>("ai_accept_edit", { editId: edit_id }),
  aiRejectEdit: (edit_id: string) => invoke<AiEditDecision>("ai_reject_edit", { editId: edit_id }),

  /* --- Phase 3: TTS / publishing / PDF / llms.txt --- */
  ttsDiagnostics: () => invoke<TtsDiagnostics>("tts_diagnostics"),
  publishListTargets: () => invoke<PublishTarget[]>("publish_list_targets"),
  publishExport: (req: PublishExportRequest) => invoke<Job>("publish_export", { req }),
  printPreviewHtml: (input_path: string, from_format: string) =>
    invoke<PrintPreview>("print_preview_html", { inputPath: input_path, fromFormat: from_format }),
  pdfDiagnostics: () => invoke<PdfDiagnostics>("pdf_diagnostics"),
  llmsTxtGenerate: (output_path: string) =>
    invoke<LlmsTxtResult>("llms_txt_generate", { outputPath: output_path }),

  /* --- Phase 4: plugins --- */
  listPlugins: () => invoke<PluginInfo[]>("list_plugins"),
  setPluginPermission: (plugin_id: string, permission: string, allow: boolean) =>
    invoke<boolean>("set_plugin_permission", { pluginId: plugin_id, permission, allow }),
};

/* ------------------------------------------------------------------ */
/* Helpers                                                             */
/* ------------------------------------------------------------------ */

export const TERMINAL_JOB_STATUSES: JobStatus[] = [
  "succeeded",
  "failed",
  "cancelled",
];

export function isTerminalJob(job: Job): boolean {
  return TERMINAL_JOB_STATUSES.includes(job.status);
}

/** Poll get_job until the job reaches a terminal status. Throws on timeout. */
export async function pollJob(
  id: string,
  opts: { intervalMs?: number; timeoutMs?: number; onUpdate?: (job: Job) => void } = {},
): Promise<Job> {
  const intervalMs = opts.intervalMs ?? 1000;
  const timeoutMs = opts.timeoutMs ?? 10 * 60 * 1000;
  const started = Date.now();
  for (;;) {
    const job = await api.getJob(id);
    if (!job) throw new Error(`Job ${id} not found`);
    opts.onUpdate?.(job);
    if (isTerminalJob(job)) return job;
    if (Date.now() - started > timeoutMs) {
      throw new Error(`Timed out waiting for job ${id}`);
    }
    await new Promise((r) => setTimeout(r, intervalMs));
  }
}

/** File name (last path segment) without mangling the path. */
export function basename(path: string): string {
  const parts = path.replace(/\\/g, "/").split("/");
  return parts[parts.length - 1] || path;
}

/** Extension (lower-cased, without the dot) of a file name, or "" if none. */
export function fileExtension(path: string): string {
  const name = basename(path);
  const i = name.lastIndexOf(".");
  return i > 0 ? name.slice(i + 1).toLowerCase() : "";
}

/** Guess the weavon input format from a file extension. Only used to
 *  pre-select the "from" picker; the user can always change it. */
export function guessFormatFromPath(path: string): string {
  return fileExtension(path);
}

/** Word count for a plain-text document. */
export function wordCount(text: string): number {
  const trimmed = text.trim();
  if (!trimmed) return 0;
  return trimmed.split(/\s+/).length;
}

/**
 * Dictionary used to localise backend errors (item 16). The i18n
 * provider keeps this in sync with the UI language so every
 * `errMessage` call site gets structured-error translation without
 * threading `t` through 100+ handlers.
 */
let errorDict: Dict = en;

export function setErrorLanguage(lang: Language): void {
  errorDict = lang === "ar" ? ar : en;
}

/** Localised message for a job's stored error string (FE-14):
 * job errors go through the same localisation as invoke errors. */
export function jobErrorMessage(error: string | null | undefined): string {
  return error ? errMessage(error) : "";
}

/** Human-readable, localised error message from an unknown thrown value. */
export function errMessage(err: unknown): string {
  const raw =
    err instanceof Error ? err.message : typeof err === "string" ? err : String(err);
  return localiseError(raw, errorDict);
}
