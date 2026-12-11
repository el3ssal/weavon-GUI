/**
 * Workflow builder step (de)serialisation — pure, unit-tested.
 *
 * A step whose kind this version does not know (saved by a newer
 * version) or whose params do not parse is preserved verbatim:
 * loading and re-saving a workflow must never silently rewrite it
 * into a convert step or drop its params (FE-4). Unknown extra
 * params on a known kind are preserved the same way.
 */
import type { WorkflowDef, WorkflowStep } from "./api";

export type StepKind =
  | "convert" | "chunk" | "merge" | "split" | "build"
  | "diff" | "lint" | "fmt" | "inspect" | "audit" | "extract" | "ocr" | "ai";

export const KINDS: StepKind[] = [
  "convert", "chunk", "merge", "split", "build",
  "diff", "lint", "fmt", "inspect", "audit", "extract", "ocr", "ai",
];

export interface DraftStep {
  key: string;
  kind: StepKind;
  params: Record<string, string>;
  /** Set when the stored kind is unknown or its params do not
   * parse: the step is read-only in the builder and serialises
   * back byte-for-byte. */
  rawKind?: string;
  rawParamsJson?: string;
  /** Unknown extra params on a known kind, kept verbatim. */
  extraParams?: Record<string, unknown>;
}

export function defaultParams(kind: StepKind): Record<string, string> {
  switch (kind) {
    case "convert":
      return { input_path: "", from_format: "md", to_format: "html", output_path: "" };
    case "chunk":
      // New steps default to the engine/Chunk-page overlap (64);
      // steps saved before the option existed deserialize to 0.
      return { input_path: "", max_tokens: "512", overlap: "64", output_path: "" };
    case "merge":
      return { input_paths: "", separator: "\n\n---\n\n", output_path: "" };
    case "split":
      return { input_path: "", level: "2", output_dir: "" };
    case "build":
      return { inputs: "", output_dir: "", target: "" };
    case "diff":
      return { a_path: "", b_path: "", format: "criticmarkup", word_level: "true", author: "", date: "", output_path: "", policy: "report" };
    case "lint":
      return { input_path: "", disabled_rules: "", fail_on: "warning", policy: "report" };
    case "fmt":
      return { input_path: "", wrap: "", columns: "", policy: "report" };
    case "inspect":
      return { input_path: "", section: "json" };
    case "audit":
      return { input_path: "", from_format: "", to_format: "plain", fail_on: "dropped", policy: "report" };
    case "extract":
      return { input_path: "", from_format: "", output_format: "markdown", clean: "false", main_content: "false", ocr_scanned_pdf: "false", ocr_language: "ara+eng", output_path: "", policy: "report" };
    case "ocr":
      return { input_path: "", language: "eng", output_path: "" };
    case "ai":
      return { input_path: "", provider_id: "local-stub", instruction: "", output_path: "" };
  }
}

/** Path lists are one-per-line so paths containing commas survive. */
export function splitPathList(value: string): string[] {
  return value
    .split(/\r?\n/)
    .map((s) => s.trim())
    .filter(Boolean);
}

function intOr(value: string, fallback: number): number {
  const n = Number(value);
  return Number.isInteger(n) ? n : fallback;
}

/** Serialize draft params to the stored params_json shape (per-kind request fields). */
export function serializeStep(step: DraftStep): WorkflowStep {
  if (step.rawKind !== undefined) {
    return { kind: step.rawKind, params_json: step.rawParamsJson ?? "{}" };
  }
  const p = step.params;
  const gate = p.policy === "fail";
  let obj: Record<string, unknown>;
  switch (step.kind) {
    case "convert":
      obj = { input_path: p.input_path, from_format: p.from_format, to_format: p.to_format, output_path: p.output_path || null };
      break;
    case "chunk":
      obj = { input_path: p.input_path, max_tokens: intOr(p.max_tokens, 512), overlap: Math.max(0, intOr(p.overlap, 0)), output_path: p.output_path || null };
      break;
    case "merge":
      obj = { input_paths: splitPathList(p.input_paths), separator: p.separator, output_path: p.output_path };
      break;
    case "split":
      obj = { input_path: p.input_path, level: intOr(p.level, 2), output_dir: p.output_dir };
      break;
    case "build":
      obj = { inputs: splitPathList(p.inputs), output_dir: p.output_dir, target: p.target || null };
      break;
    case "diff":
      obj = { a_path: p.a_path, b_path: p.b_path, format: p.format || "criticmarkup", word_level: p.word_level !== "false", author: p.author || null, date: p.date || null, output_path: p.output_path || null, fail_on_diff: gate };
      break;
    case "lint":
      obj = { input_path: p.input_path, disabled_rules: (p.disabled_rules ?? "").split(",").map((s) => s.trim()).filter(Boolean), fail_on: p.fail_on || "warning", fail_on_findings: gate };
      break;
    case "fmt":
      obj = { input_path: p.input_path, wrap: p.wrap || null, columns: p.columns.trim() ? intOr(p.columns, 80) : null, fail_on_findings: gate };
      break;
    case "inspect":
      obj = { input_path: p.input_path, section: p.section || "json" };
      break;
    case "audit":
      obj = { input_path: p.input_path, from_format: p.from_format || null, to_format: p.to_format || "plain", fail_on: p.fail_on || "dropped", fail_on_findings: gate };
      break;
    case "extract":
      obj = { input_path: p.input_path, from_format: p.from_format || null, output_format: p.output_format || "markdown", clean: p.clean === "true", main_content: p.main_content === "true", ocr_scanned_pdf: p.ocr_scanned_pdf === "true", ocr_language: p.ocr_scanned_pdf === "true" ? p.ocr_language || null : null, output_path: p.output_path || null, fail_on_scanned_pages: gate };
      break;
    case "ocr":
      obj = { input_path: p.input_path, language: p.language || "eng", output_path: p.output_path || null };
      break;
    case "ai":
      obj = { input_path: p.input_path, provider_id: p.provider_id || "local-stub", instruction: p.instruction, output_path: p.output_path || null };
      break;
  }
  return {
    kind: step.kind,
    params_json: JSON.stringify({ ...(step.extraParams ?? {}), ...obj }),
  };
}

const GATE_KEYS = ["fail_on_diff", "fail_on_findings", "fail_on_scanned_pages"];

/** Parse a stored step back into draft params (stringified values). */
export function deserializeStep(step: WorkflowStep): DraftStep {
  const key = `${Date.now()}-${Math.random().toString(36).slice(2)}`;
  let raw: Record<string, unknown>;
  try {
    const parsed: unknown = JSON.parse(step.params_json);
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
      throw new Error("params are not an object");
    }
    raw = parsed as Record<string, unknown>;
  } catch {
    // Unparseable params: preserve the step exactly as stored.
    return {
      key,
      kind: "convert",
      params: {},
      rawKind: step.kind,
      rawParamsJson: step.params_json,
    };
  }
  if (!(KINDS as string[]).includes(step.kind)) {
    return {
      key,
      kind: "convert",
      params: {},
      rawKind: step.kind,
      rawParamsJson: step.params_json,
    };
  }
  const kind = step.kind as StepKind;
  const defaults = defaultParams(kind);
  const params: Record<string, string> = {};
  const extraParams: Record<string, unknown> = {};
  for (const [k, v] of Object.entries(raw)) {
    if (k in defaults || GATE_KEYS.includes(k)) {
      params[k] = Array.isArray(v)
        ? v.join(k === "disabled_rules" ? ", " : "\n")
        : v === null || v === undefined
          ? ""
          : String(v);
    } else {
      extraParams[k] = v;
    }
  }
  const merged = { ...defaults, ...params };
  // Legacy chunk steps have no overlap field: they ran with 0 and
  // must keep 0 when edited, not silently gain the new default.
  if (kind === "chunk" && raw.overlap === undefined) merged.overlap = "0";
  // Gate policy is stored per kind (fail_on_diff / fail_on_findings
  // / fail_on_scanned_pages); the builder shows one policy select.
  const gateOn =
    raw.fail_on_diff === true || raw.fail_on_findings === true || raw.fail_on_scanned_pages === true;
  if ("policy" in merged) merged.policy = gateOn ? "fail" : "report";
  return {
    key,
    kind,
    params: merged,
    ...(Object.keys(extraParams).length > 0 ? { extraParams } : {}),
  };
}

/** Required-field / integer validation for one draft step.
 * Returns a short problem description, or null when saveable.
 * Unknown (raw) steps are preserved as-is and always pass. */
export function stepProblem(step: DraftStep): string | null {
  if (step.rawKind !== undefined) return null;
  const p = step.params;
  const need = (value: string | undefined, label: string) =>
    value && value.trim() ? null : label;
  const intIn = (value: string, min: number, max: number, label: string) => {
    const n = Number(value);
    return Number.isInteger(n) && n >= min && n <= max ? null : label;
  };
  switch (step.kind) {
    case "convert":
      return need(p.input_path, "input_path") ?? need(p.from_format, "from_format") ?? need(p.to_format, "to_format");
    case "chunk":
      return (
        need(p.input_path, "input_path") ??
        intIn(p.max_tokens, 1, 1_000_000, "max_tokens") ??
        intIn(p.overlap, 0, 1_000_000, "overlap") ??
        (Number(p.overlap) < Number(p.max_tokens) ? null : "overlap")
      );
    case "merge":
      return splitPathList(p.input_paths).length === 0
        ? "input_paths"
        : need(p.output_path, "output_path");
    case "split":
      return need(p.input_path, "input_path") ?? intIn(p.level, 1, 6, "level") ?? need(p.output_dir, "output_dir");
    case "build":
      return splitPathList(p.inputs).length === 0 ? "inputs" : need(p.output_dir, "output_dir");
    case "diff":
      return need(p.a_path, "a_path") ?? need(p.b_path, "b_path");
    case "fmt":
      return (
        need(p.input_path, "input_path") ??
        (p.columns.trim() ? intIn(p.columns, 20, 500, "columns") : null)
      );
    case "audit":
      return need(p.input_path, "input_path") ?? need(p.to_format, "to_format");
    case "ai":
      return need(p.input_path, "input_path") ?? need(p.instruction, "instruction") ?? need(p.provider_id, "provider_id");
    default:
      return need(p.input_path, "input_path");
  }
}

/** True when a saved workflow has an AI step that would send text
 * to a real provider (anything but the offline local stub). */
export function needsAiConsent(def: WorkflowDef): boolean {
  return def.steps.some((step) => {
    if (step.kind !== "ai") return false;
    try {
      const raw = JSON.parse(step.params_json) as Record<string, unknown>;
      const provider = typeof raw.provider_id === "string" ? raw.provider_id : "local-stub";
      return provider !== "local-stub";
    } catch {
      return true;
    }
  });
}
