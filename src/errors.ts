/**
 * Structured error localisation (item 16).
 *
 * Backend commands return plain strings, but structured failures use
 * a machine-readable prefix the UI can translate:
 *
 *   ai_error:<code>:<detail>    AI provider failures (core ai module)
 *   app_error:<code>:<detail>   classified at the Tauri boundary
 *                               (src-tauri/src/lib.rs `app_error`)
 *
 * The localised sentence comes from the i18n dictionary; the detail
 * (paths, engine/provider wording) is kept verbatim after it. Raw
 * unprefixed messages from the core are classified by conservative
 * patterns as a fallback; anything unrecognised is shown unchanged —
 * never hidden, never invented.
 */
import type { Dict } from "./i18n/en";

const AI_ERROR_KEYS: Record<string, keyof Dict> = {
  auth: "aiErrAuth",
  not_found: "aiErrNotFound",
  rate_limit: "aiErrRateLimit",
  server: "aiErrServer",
  http: "aiErrHttp",
  network: "aiErrNetwork",
  timeout: "aiErrTimeout",
  malformed: "aiErrMalformed",
  empty_response: "aiErrEmptyResponse",
  insecure_endpoint: "aiErrInsecureEndpoint",
  invalid_endpoint: "aiErrInvalidEndpoint",
  missing_key: "aiErrMissingKey",
  disabled: "aiErrDisabled",
  unknown_provider: "aiErrUnknownProvider",
  keyring: "aiErrKeyring",
};

const APP_ERROR_KEYS: Record<string, keyof Dict> = {
  not_found: "appErrNotFound",
  permission: "appErrPermission",
  already_exists: "appErrAlreadyExists",
  invalid_input: "appErrInvalidInput",
  unsupported: "appErrUnsupported",
  engine_missing: "appErrEngineMissing",
  engine_failed: "appErrEngineFailed",
  io: "appErrIo",
  network: "appErrNetwork",
  timeout: "appErrTimeout",
  cancelled: "appErrCancelled",
  internal: "appErrInternal",
  changed_on_disk: "appErrChangedOnDisk",
};

/**
 * Conservative patterns for raw core messages, mirroring the Rust
 * classifier in lib.rs. Order matters: specific before generic.
 */
const RAW_PATTERNS: [RegExp, keyof Dict][] = [
  [/changed on disk/i, "appErrChangedOnDisk"],
  [/engine (binary )?(not found|missing)|weavon (binary )?(not found|missing)/i, "appErrEngineMissing"],
  [/permission denied|access is denied|operation not permitted/i, "appErrPermission"],
  [/already exists/i, "appErrAlreadyExists"],
  [/no such file|not found|does not exist/i, "appErrNotFound"],
  [/timed out|timeout/i, "appErrTimeout"],
  [/cancelled|canceled/i, "appErrCancelled"],
  [/not supported|unsupported/i, "appErrUnsupported"],
  [/invalid|malformed/i, "appErrInvalidInput"],
];

/** Localise one backend error message against a dictionary. */
export function localiseError(message: string, dict: Dict): string {
  const structured = /^(ai_error|app_error):([a-z_]+):([\s\S]*)$/.exec(message);
  if (structured) {
    const table = structured[1] === "ai_error" ? AI_ERROR_KEYS : APP_ERROR_KEYS;
    const key = table[structured[2]];
    if (!key) return message;
    const detail = structured[3].trim();
    return detail ? `${dict[key]} (${detail})` : dict[key];
  }
  for (const [pattern, key] of RAW_PATTERNS) {
    if (pattern.test(message)) return `${dict[key]} (${message})`;
  }
  return message;
}

/** Known engine diagnostic codes -> dictionary keys (item 16). */
const DIAGNOSTIC_KEYS: Record<string, keyof Dict> = {
  W_DIAGRAM_UNSUPPORTED: "diagWDiagramUnsupported",
  W_CHART_UNSUPPORTED: "diagWChartUnsupported",
  W_COULD_NOT_FETCH_RESOURCE: "diagWCouldNotFetchResource",
  W_PDF_GLYPH_MISSING: "diagWPdfGlyphMissing",
  W_PDF_IMAGE_FALLBACK: "diagWPdfImageFallback",
  W_PDF_SCANNED_PAGE_NEEDS_OCR: "diagWPdfScannedPageNeedsOcr",
  E_CITATION_FETCH: "diagECitationFetch",
  E_CITATION_UNLOCKED: "diagECitationUnlocked",
  E_PARSE: "diagEParse",
};

/** Localised explanation for a diagnostic code, or null if unknown. */
export function localiseDiagnostic(code: string, dict: Dict): string | null {
  const key = DIAGNOSTIC_KEYS[code];
  return key ? dict[key] : null;
}
