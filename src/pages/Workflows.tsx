import { useCallback, useEffect, useState } from "react";
import {
  api,
  errMessage,
  jobErrorMessage,
  pollJob,
  type Job,
  type WorkflowDef,
} from "../api";
import { useApp } from "../app-context";
import {
  KINDS,
  defaultParams,
  deserializeStep,
  needsAiConsent,
  serializeStep,
  stepProblem,
  type DraftStep,
  type StepKind,
} from "../workflow-steps";
import { useI18n } from "../i18n";
import { Button } from "../components/Button";
import { EmptyState } from "../components/EmptyState";
import { Checkbox, Input, TextArea } from "../components/Input";
import { Modal } from "../components/Modal";
import { Select } from "../components/Select";
import { Spinner } from "../components/Spinner";
import { StatusPill } from "../components/StatusPill";

const KIND_LABEL_KEYS = {
  convert: "workflowsKindConvert",
  chunk: "workflowsKindChunk",
  merge: "workflowsKindMerge",
  split: "workflowsKindSplit",
  build: "workflowsKindBuild",
  diff: "workflowsKindDiff",
  lint: "workflowsKindLint",
  fmt: "workflowsKindFmt",
  inspect: "workflowsKindInspect",
  audit: "workflowsKindAudit",
  extract: "workflowsKindExtract",
  ocr: "workflowsKindOcr",
  ai: "workflowsKindAi",
} as const;

function kindLabel(kind: StepKind, t: (k: (typeof KIND_LABEL_KEYS)[StepKind]) => string): string {
  return t(KIND_LABEL_KEYS[kind]);
}

interface StepResult {
  kind?: string;
  status?: string;
  error?: string;
  output_path?: string;
  truncated_stdout?: boolean;
  truncated_stderr?: boolean;
  result?: Record<string, unknown> | null;
  loss_report?: { summary?: Record<string, unknown> } | null;
}

function parseStepResults(resultJson: string | null): StepResult[] | null {
  if (!resultJson) return null;
  try {
    const parsed: unknown = JSON.parse(resultJson);
    if (Array.isArray(parsed)) {
      return parsed.map((entry) => {
        if (entry && typeof entry === "object") {
          const o = entry as Record<string, unknown>;
          return {
            kind: typeof o.kind === "string" ? o.kind : undefined,
            status: typeof o.status === "string" ? o.status : undefined,
            error: typeof o.error === "string" ? o.error : undefined,
            output_path: typeof o.output_path === "string" ? o.output_path : undefined,
            truncated_stdout: o.truncated_stdout === true,
            truncated_stderr: o.truncated_stderr === true,
            result:
              o.result && typeof o.result === "object"
                ? (o.result as Record<string, unknown>)
                : null,
            loss_report:
              o.loss_report && typeof o.loss_report === "object"
                ? (o.loss_report as StepResult["loss_report"])
                : null,
          };
        }
        return {};
      });
    }
    return null;
  } catch {
    return null;
  }
}

type ReportT = (
  k:
    | "workflowsReportDiffers" | "workflowsReportIdentical" | "workflowsReportFindings"
    | "workflowsReportNeedsFormat" | "workflowsReportFormatted"
    | "workflowsReportScannedPages" | "workflowsReportLoss" | "workflowsReportChars"
    | "workflowsReportStub",
) => string;

function num(v: unknown): number {
  return typeof v === "number" ? v : 0;
}

/** One-line structured summary of a step report payload. */
function reportSummary(r: StepResult, t: ReportT): string | null {
  const p = r.result;
  if (!p) {
    const summary = r.loss_report?.summary;
    if (summary) {
      return `${t("workflowsReportLoss")}: ${num(summary.dropped)} / ${num(summary.degraded)} / ${num(summary.flattened)}`;
    }
    return null;
  }
  switch (r.kind) {
    case "diff":
      return `${p.differs ? t("workflowsReportDiffers") : t("workflowsReportIdentical")} · +${num(p.added)} −${num(p.removed)}`;
    case "lint": {
      const count = Array.isArray(p.diagnostics) ? p.diagnostics.length : 0;
      return `${count} ${t("workflowsReportFindings")}`;
    }
    case "fmt":
      return p.needs_format ? t("workflowsReportNeedsFormat") : t("workflowsReportFormatted");
    case "inspect":
      return typeof p.format === "string" && p.format
        ? p.format
        : typeof p.section === "string"
          ? p.section
          : null;
    case "audit": {
      const report = p.report as { summary?: Record<string, unknown> } | null;
      const summary = report?.summary;
      return summary
        ? `${t("workflowsReportLoss")}: ${num(summary.dropped)} / ${num(summary.degraded)} / ${num(summary.flattened)}`
        : null;
    }
    case "extract": {
      const scanned = Array.isArray(p.scanned_pages) ? p.scanned_pages : [];
      const base = `${num(p.chars)} ${t("workflowsReportChars")}`;
      return scanned.length
        ? `${base} · ${t("workflowsReportScannedPages")}: ${scanned.join(", ")}`
        : base;
    }
    case "ocr":
      return `${num(p.chars)} ${t("workflowsReportChars")}`;
    case "ai":
      return `${num(p.chars)} ${t("workflowsReportChars")}${p.local_stub ? ` · ${t("workflowsReportStub")}` : ""}`;
    default:
      return null;
  }
}

/** Expandable report body: the step's own text/diagnostics, never
 * a re-rendered invention. Long text is capped by the backend. */
function reportBody(r: StepResult): string | null {
  const p = r.result;
  if (!p) return null;
  const text = (k: string) => (typeof p[k] === "string" && p[k] ? (p[k] as string) : null);
  switch (r.kind) {
    case "diff":
      return text("output");
    case "lint": {
      const diags = Array.isArray(p.diagnostics) ? p.diagnostics : [];
      if (diags.length === 0) return text("raw");
      return diags
        .map((d) => {
          const o = d as Record<string, unknown>;
          const line = typeof o.line === "number" ? `:${o.line}` : "";
          return `${String(o.severity ?? "")}[${String(o.rule ?? "")}]${line} ${String(o.message ?? "")}`;
        })
        .join("\n");
    }
    case "fmt":
      return text("check_raw");
    case "inspect":
      return text("raw");
    case "audit":
      return text("raw");
    case "extract":
      return text("text");
    case "ocr":
      return text("text");
    case "ai":
      return text("diff") ?? text("proposed_text");
    default:
      return null;
  }
}

export function Workflows() {
  const { pushToast, setActiveJobs } = useApp();
  const { t } = useI18n();

  const [saved, setSaved] = useState<WorkflowDef[] | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [name, setName] = useState("");
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editingCreatedAt, setEditingCreatedAt] = useState<string | null>(null);
  const [steps, setSteps] = useState<DraftStep[]>([]);
  const [newKind, setNewKind] = useState<StepKind>("convert");
  const [saving, setSaving] = useState(false);
  const [runningId, setRunningId] = useState<string | null>(null);
  const [runJob, setRunJob] = useState<Job | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<WorkflowDef | null>(null);
  const [consentTarget, setConsentTarget] = useState<WorkflowDef | null>(null);
  const [aiProviders, setAiProviders] = useState<{ id: string; label: string }[]>([
    { id: "local-stub", label: "" },
  ]);
  const [deleteBusy, setDeleteBusy] = useState(false);
  /* Saved workflow the user asked to run while the builder holds
   * unsaved edits of it (FE-4). */
  const [unsavedRunTarget, setUnsavedRunTarget] = useState<WorkflowDef | null>(null);

  const load = useCallback(async () => {
    try {
      setSaved(await api.listWorkflows());
      setLoadError(null);
    } catch (err) {
      setLoadError(errMessage(err));
    }
  }, []);

  useEffect(() => {
    void load();
    // Provider choices for AI steps; the stub is always available
    // offline even if this call fails.
    api
      .aiListProviders()
      .then((providers) =>
        setAiProviders(
          providers.map((provider) => ({
            id: provider.id,
            label:
              provider.id === "local-stub"
                ? ""
                : `${provider.provider} · ${provider.model}${provider.enabled ? "" : " (disabled)"}`,
          })),
        ),
      )
      .catch(() => undefined);
  }, [load]);

  useEffect(() => {
    setActiveJobs(runningId ? 1 : 0);
  }, [runningId, setActiveJobs]);

  const updateStep = (key: string, patch: Partial<DraftStep>) => {
    setSteps((prev) => prev.map((s) => (s.key === key ? { ...s, ...patch } : s)));
  };

  const updateParam = (key: string, field: string, value: string) => {
    setSteps((prev) =>
      prev.map((s) => (s.key === key ? { ...s, params: { ...s.params, [field]: value } } : s)),
    );
  };

  const moveStep = (key: string, up: boolean) => {
    setSteps((prev) => {
      const i = prev.findIndex((s) => s.key === key);
      const j = up ? i - 1 : i + 1;
      if (i < 0 || j < 0 || j >= prev.length) return prev;
      const next = [...prev];
      [next[i], next[j]] = [next[j], next[i]];
      return next;
    });
  };

  const save = async (): Promise<WorkflowDef | null> => {
    if (!name.trim() || steps.length === 0) return null;
    const badIndex = steps.findIndex((step) => stepProblem(step) !== null);
    if (badIndex >= 0) {
      pushToast(
        `${t("workflowsStepInvalid")}: ${badIndex + 1}. ${kindLabel(steps[badIndex].kind, t)} (${stepProblem(steps[badIndex])})`,
        "error",
      );
      return null;
    }
    setSaving(true);
    try {
      const def: WorkflowDef = {
        id: editingId ?? crypto.randomUUID(),
        name: name.trim(),
        steps: steps.map(serializeStep),
        created_at: editingCreatedAt ?? new Date().toISOString(),
      };
      const savedDef = await api.saveWorkflow(def);
      setSaved((prev) => {
        const rest = (prev ?? []).filter((w) => w.id !== savedDef.id);
        return [...rest, savedDef];
      });
      setEditingId(savedDef.id);
      setEditingCreatedAt(savedDef.created_at);
      pushToast(t("workflowsSaved"), "success");
      return savedDef;
    } catch (err) {
      pushToast(errMessage(err), "error");
      return null;
    } finally {
      setSaving(false);
    }
  };

  /* True when the builder differs from the saved definition being
   * edited, so Run would silently execute the old version. */
  const builderDirty = (() => {
    if (!editingId) return false;
    const savedDef = saved?.find((w) => w.id === editingId);
    if (!savedDef) return false;
    // Normalise the saved side through the same round trip, so
    // legacy defaults filled in on load do not read as edits.
    const savedNormalised = savedDef.steps.map((step) =>
      serializeStep(deserializeStep(step)),
    );
    return (
      name.trim() !== savedDef.name ||
      JSON.stringify(steps.map(serializeStep)) !== JSON.stringify(savedNormalised)
    );
  })();

  const loadIntoBuilder = (def: WorkflowDef) => {
    setName(def.name);
    setEditingId(def.id);
    setEditingCreatedAt(def.created_at);
    setSteps(def.steps.map(deserializeStep));
  };

  const resetBuilder = () => {
    setName("");
    setEditingId(null);
    setEditingCreatedAt(null);
    setSteps([]);
  };

  const run = async (def: WorkflowDef, aiConsent = false, skipUnsavedCheck = false) => {
    // Unsaved builder edits are not what Run executes: ask first.
    if (!skipUnsavedCheck && def.id === editingId && builderDirty) {
      setUnsavedRunTarget(def);
      return;
    }
    // A real-provider AI step sends document text out: ask first,
    // every run. Approval covers this run only and is not stored.
    if (!aiConsent && needsAiConsent(def)) {
      setConsentTarget(def);
      return;
    }
    setRunningId(def.id);
    setRunJob(null);
    try {
      const job = await api.runWorkflow(def.id, aiConsent);
      const done = await pollJob(job.id, { onUpdate: setRunJob });
      setRunJob(done);
      if (done.status === "succeeded") pushToast(t("workflowsRunDone"), "success");
      else pushToast(done.error ? jobErrorMessage(done.error) : t("workflowsRunFailed"), "error");
    } catch (err) {
      pushToast(errMessage(err), "error");
    } finally {
      setRunningId(null);
    }
  };

  const doDelete = async () => {
    if (!deleteTarget) return;
    setDeleteBusy(true);
    try {
      const deleted = await api.deleteWorkflow(deleteTarget.id);
      if (!deleted) throw new Error(t("workflowsDelete"));
      setSaved((prev) => prev?.filter((w) => w.id !== deleteTarget.id) ?? null);
      if (editingId === deleteTarget.id) resetBuilder();
      setDeleteTarget(null);
    } catch (err) {
      pushToast(errMessage(err), "error");
    } finally {
      setDeleteBusy(false);
    }
  };

  const stepResults = parseStepResults(runJob?.result_json ?? null);

  return (
    <div className="page">
      <div className="page-header">
        <h1>{t("workflowsTitle")}</h1>
        <p>{t("workflowsSubtitle")}</p>
      </div>

      {loadError ? (
        <div className="banner banner-error" role="alert">
          <div className="banner-body">
            <div className="banner-title">{t("commonError")}</div>
            <p>{loadError}</p>
            <div className="row-wrap" style={{ marginTop: 10 }}>
              <Button size="sm" onClick={() => void load()}>{t("commonRetry")}</Button>
            </div>
          </div>
        </div>
      ) : null}

      <section className="card">
        <h2 className="card-title">{t("workflowsBuilder")}</h2>
        <div className="stack" style={{ marginTop: 10 }}>
          <Input
            label={t("workflowsName")}
            value={name}
            onChange={(e) => setName(e.currentTarget.value)}
            placeholder={t("workflowsNamePlaceholder")}
          />
          <div>
            <span className="field-label">{t("workflowsSteps")}</span>
            {steps.length === 0 ? (
              <p className="muted" style={{ fontSize: 13, marginTop: 6 }}>{t("workflowsNoSteps")}</p>
            ) : (
              <div className="stack" style={{ marginTop: 8 }}>
                {steps.map((step, idx) => (
                  <div key={step.key} className="card" style={{ padding: 12 }}>
                    <div className="row-wrap" style={{ justifyContent: "space-between" }}>
                      <strong style={{ fontSize: 13 }}>
                        {idx + 1}.{" "}
                        {step.rawKind !== undefined
                          ? `${step.rawKind} · ${t("workflowsUnknownStep")}`
                          : kindLabel(step.kind, t)}
                      </strong>
                      <div className="row-wrap">
                        <Button size="sm" variant="ghost" disabled={idx === 0} onClick={() => moveStep(step.key, true)} aria-label={t("workflowsMoveUp")}>↑</Button>
                        <Button size="sm" variant="ghost" disabled={idx === steps.length - 1} onClick={() => moveStep(step.key, false)} aria-label={t("workflowsMoveDown")}>↓</Button>
                        <Button size="sm" variant="ghost" onClick={() => setSteps((prev) => prev.filter((s) => s.key !== step.key))}>
                          {t("workflowsRemoveStep")}
                        </Button>
                      </div>
                    </div>
                    {step.rawKind !== undefined ? (
                      <p className="muted" role="note" style={{ fontSize: 13, marginTop: 10 }}>
                        {t("workflowsUnknownStepHint")}
                      </p>
                    ) : (
                    <div className="form-grid" style={{ marginTop: 10 }}>
                      <Select
                        label={t("workflowsStepKind")}
                        value={step.kind}
                        onChange={(e) => {
                          const kind = e.currentTarget.value as StepKind;
                          updateStep(step.key, { kind, params: defaultParams(kind) });
                        }}
                        options={KINDS.map((k) => ({ value: k, label: kindLabel(k, t) }))}
                      />
                      {step.kind === "convert" ? (
                        <>
                          <Input label={t("workflowsParamInput")} value={step.params.input_path ?? ""} onChange={(e) => updateParam(step.key, "input_path", e.currentTarget.value)} />
                          <Input label={t("workflowsParamFrom")} value={step.params.from_format ?? ""} onChange={(e) => updateParam(step.key, "from_format", e.currentTarget.value)} />
                          <Input label={t("workflowsParamTo")} value={step.params.to_format ?? ""} onChange={(e) => updateParam(step.key, "to_format", e.currentTarget.value)} />
                          <Input label={t("workflowsParamOutput")} value={step.params.output_path ?? ""} onChange={(e) => updateParam(step.key, "output_path", e.currentTarget.value)} />
                        </>
                      ) : null}
                      {step.kind === "chunk" ? (
                        <>
                          <Input label={t("workflowsParamInput")} value={step.params.input_path ?? ""} onChange={(e) => updateParam(step.key, "input_path", e.currentTarget.value)} />
                          <Input label={t("workflowsParamMaxTokens")} type="number" min={1} value={step.params.max_tokens ?? "512"} onChange={(e) => updateParam(step.key, "max_tokens", e.currentTarget.value)} />
                          <Input label={t("workflowsParamOverlap")} hint={t("workflowsParamOverlapHint")} type="number" min={0} value={step.params.overlap ?? "0"} onChange={(e) => updateParam(step.key, "overlap", e.currentTarget.value)} />
                          <Input label={t("workflowsParamOutput")} value={step.params.output_path ?? ""} onChange={(e) => updateParam(step.key, "output_path", e.currentTarget.value)} />
                        </>
                      ) : null}
                      {step.kind === "merge" ? (
                        <>
                          <TextArea label={t("workflowsParamInput")} hint={t("workflowsParamInputHint")} rows={3} value={step.params.input_paths ?? ""} onChange={(e) => updateParam(step.key, "input_paths", e.currentTarget.value)} />
                          <Input label={t("workflowsParamSeparator")} value={step.params.separator ?? ""} onChange={(e) => updateParam(step.key, "separator", e.currentTarget.value)} />
                          <Input label={t("workflowsParamOutput")} value={step.params.output_path ?? ""} onChange={(e) => updateParam(step.key, "output_path", e.currentTarget.value)} />
                        </>
                      ) : null}
                      {step.kind === "split" ? (
                        <>
                          <Input label={t("workflowsParamInput")} value={step.params.input_path ?? ""} onChange={(e) => updateParam(step.key, "input_path", e.currentTarget.value)} />
                          <Input label={t("workflowsParamLevel")} type="number" min={1} max={6} value={step.params.level ?? "2"} onChange={(e) => updateParam(step.key, "level", e.currentTarget.value)} />
                          <Input label={t("workflowsParamOutput")} value={step.params.output_dir ?? ""} onChange={(e) => updateParam(step.key, "output_dir", e.currentTarget.value)} />
                        </>
                      ) : null}
                      {step.kind === "build" ? (
                        <>
                          <TextArea label={t("workflowsParamInput")} hint={t("workflowsParamInputHint")} rows={3} value={step.params.inputs ?? ""} onChange={(e) => updateParam(step.key, "inputs", e.currentTarget.value)} />
                          <Input label={t("workflowsParamOutput")} value={step.params.output_dir ?? ""} onChange={(e) => updateParam(step.key, "output_dir", e.currentTarget.value)} />
                          <Input label={t("workflowsParamTarget")} value={step.params.target ?? ""} onChange={(e) => updateParam(step.key, "target", e.currentTarget.value)} />
                        </>
                      ) : null}
                      {step.kind === "diff" || step.kind === "lint" || step.kind === "fmt" || step.kind === "audit" || step.kind === "extract" ? (
                        <Select
                          label={t("workflowsParamPolicy")}
                          hint={t("workflowsPolicyHint")}
                          value={step.params.policy ?? "report"}
                          onChange={(e) => updateParam(step.key, "policy", e.currentTarget.value)}
                          options={[
                            { value: "report", label: t("workflowsPolicyReport") },
                            { value: "fail", label: t("workflowsPolicyFail") },
                          ]}
                        />
                      ) : null}
                      {step.kind === "diff" ? (
                        <>
                          <Input label={t("workflowsParamAPath")} value={step.params.a_path ?? ""} onChange={(e) => updateParam(step.key, "a_path", e.currentTarget.value)} />
                          <Input label={t("workflowsParamBPath")} value={step.params.b_path ?? ""} onChange={(e) => updateParam(step.key, "b_path", e.currentTarget.value)} />
                          <Select label={t("workflowsParamFormat")} value={step.params.format ?? "criticmarkup"} onChange={(e) => updateParam(step.key, "format", e.currentTarget.value)} options={["criticmarkup", "html", "markdown", "json", "docx", "pdf"].map((f) => ({ value: f, label: f }))} />
                          <Checkbox label={t("workflowsParamWordLevel")} checked={step.params.word_level !== "false"} onChange={(v) => updateParam(step.key, "word_level", String(v))} />
                          <Input label={t("workflowsParamAuthor")} value={step.params.author ?? ""} onChange={(e) => updateParam(step.key, "author", e.currentTarget.value)} />
                          <Input label={t("workflowsParamDate")} value={step.params.date ?? ""} onChange={(e) => updateParam(step.key, "date", e.currentTarget.value)} />
                          <Input label={t("workflowsParamOutput")} value={step.params.output_path ?? ""} onChange={(e) => updateParam(step.key, "output_path", e.currentTarget.value)} />
                        </>
                      ) : null}
                      {step.kind === "lint" ? (
                        <>
                          <Input label={t("workflowsParamInput")} value={step.params.input_path ?? ""} onChange={(e) => updateParam(step.key, "input_path", e.currentTarget.value)} />
                          <Select label={t("workflowsParamFailOn")} value={step.params.fail_on ?? "warning"} onChange={(e) => updateParam(step.key, "fail_on", e.currentTarget.value)} options={["error", "warning", "never"].map((f) => ({ value: f, label: f }))} />
                          <Input label={t("workflowsParamDisabledRules")} hint={t("workflowsParamDisabledRulesHint")} value={step.params.disabled_rules ?? ""} onChange={(e) => updateParam(step.key, "disabled_rules", e.currentTarget.value)} />
                        </>
                      ) : null}
                      {step.kind === "fmt" ? (
                        <>
                          <Input label={t("workflowsParamInput")} hint={t("workflowsFmtNote")} value={step.params.input_path ?? ""} onChange={(e) => updateParam(step.key, "input_path", e.currentTarget.value)} />
                          <Select label={t("workflowsParamWrap")} value={step.params.wrap ?? ""} onChange={(e) => updateParam(step.key, "wrap", e.currentTarget.value)} options={[{ value: "", label: "—" }, ...["preserve", "auto", "none"].map((f) => ({ value: f, label: f }))]} />
                          <Input label={t("workflowsParamColumns")} type="number" min={20} max={500} value={step.params.columns ?? ""} onChange={(e) => updateParam(step.key, "columns", e.currentTarget.value)} />
                        </>
                      ) : null}
                      {step.kind === "inspect" ? (
                        <>
                          <Input label={t("workflowsParamInput")} value={step.params.input_path ?? ""} onChange={(e) => updateParam(step.key, "input_path", e.currentTarget.value)} />
                          <Select label={t("workflowsParamSection")} value={step.params.section ?? "json"} onChange={(e) => updateParam(step.key, "section", e.currentTarget.value)} options={["json", "meta", "ast", "extensions"].map((f) => ({ value: f, label: f }))} />
                        </>
                      ) : null}
                      {step.kind === "audit" ? (
                        <>
                          <Input label={t("workflowsParamInput")} value={step.params.input_path ?? ""} onChange={(e) => updateParam(step.key, "input_path", e.currentTarget.value)} />
                          <Input label={t("workflowsParamFrom")} value={step.params.from_format ?? ""} onChange={(e) => updateParam(step.key, "from_format", e.currentTarget.value)} />
                          <Input label={t("workflowsParamTo")} value={step.params.to_format ?? "plain"} onChange={(e) => updateParam(step.key, "to_format", e.currentTarget.value)} />
                          <Select label={t("workflowsParamFailOn")} value={step.params.fail_on ?? "dropped"} onChange={(e) => updateParam(step.key, "fail_on", e.currentTarget.value)} options={["dropped", "degraded", "any", "never"].map((f) => ({ value: f, label: f }))} />
                        </>
                      ) : null}
                      {step.kind === "extract" ? (
                        <>
                          <Input label={t("workflowsParamInput")} value={step.params.input_path ?? ""} onChange={(e) => updateParam(step.key, "input_path", e.currentTarget.value)} />
                          <Input label={t("workflowsParamFrom")} value={step.params.from_format ?? ""} onChange={(e) => updateParam(step.key, "from_format", e.currentTarget.value)} />
                          <Select label={t("workflowsParamFormat")} value={step.params.output_format ?? "markdown"} onChange={(e) => updateParam(step.key, "output_format", e.currentTarget.value)} options={["markdown", "llm-markdown", "json"].map((f) => ({ value: f, label: f }))} />
                          <Checkbox label={t("workflowsParamClean")} checked={step.params.clean === "true"} onChange={(v) => updateParam(step.key, "clean", String(v))} />
                          <Checkbox label={t("workflowsParamMainContent")} checked={step.params.main_content === "true"} onChange={(v) => updateParam(step.key, "main_content", String(v))} />
                          <Checkbox label={t("workflowsParamOcrScanned")} checked={step.params.ocr_scanned_pdf === "true"} onChange={(v) => updateParam(step.key, "ocr_scanned_pdf", String(v))} />
                          {step.params.ocr_scanned_pdf === "true" ? (
                            <Input label={t("workflowsParamOcrLanguage")} value={step.params.ocr_language ?? "ara+eng"} onChange={(e) => updateParam(step.key, "ocr_language", e.currentTarget.value)} />
                          ) : null}
                          <Input label={t("workflowsParamOutput")} value={step.params.output_path ?? ""} onChange={(e) => updateParam(step.key, "output_path", e.currentTarget.value)} />
                        </>
                      ) : null}
                      {step.kind === "ocr" ? (
                        <>
                          <Input label={t("workflowsParamInput")} value={step.params.input_path ?? ""} onChange={(e) => updateParam(step.key, "input_path", e.currentTarget.value)} />
                          <Input label={t("workflowsParamLanguage")} value={step.params.language ?? "eng"} onChange={(e) => updateParam(step.key, "language", e.currentTarget.value)} />
                          <Input label={t("workflowsParamOutput")} value={step.params.output_path ?? ""} onChange={(e) => updateParam(step.key, "output_path", e.currentTarget.value)} />
                        </>
                      ) : null}
                      {step.kind === "ai" ? (
                        <>
                          <Input label={t("workflowsParamInput")} hint={t("workflowsAiWarning")} value={step.params.input_path ?? ""} onChange={(e) => updateParam(step.key, "input_path", e.currentTarget.value)} />
                          <Select
                            label={t("workflowsParamProvider")}
                            value={step.params.provider_id ?? "local-stub"}
                            onChange={(e) => updateParam(step.key, "provider_id", e.currentTarget.value)}
                            options={[
                              ...aiProviders.map((provider) => ({
                                value: provider.id,
                                label: provider.id === "local-stub" ? t("workflowsProviderStub") : provider.label || provider.id,
                              })),
                              // Keep a saved-but-deleted provider visible
                              // instead of silently switching it on save.
                              ...(aiProviders.some((provider) => provider.id === step.params.provider_id)
                                ? []
                                : [{ value: step.params.provider_id ?? "local-stub", label: step.params.provider_id ?? "local-stub" }]),
                            ]}
                          />
                          <Input label={t("workflowsParamInstruction")} value={step.params.instruction ?? ""} onChange={(e) => updateParam(step.key, "instruction", e.currentTarget.value)} />
                          <Input label={t("workflowsParamOutput")} value={step.params.output_path ?? ""} onChange={(e) => updateParam(step.key, "output_path", e.currentTarget.value)} />
                        </>
                      ) : null}
                    </div>
                    )}
                  </div>
                ))}
              </div>
            )}
          </div>
          <div className="row-wrap">
            <Select
              label={t("workflowsStepKind")}
              value={newKind}
              onChange={(e) => setNewKind(e.currentTarget.value as StepKind)}
              options={KINDS.map((k) => ({ value: k, label: kindLabel(k, t) }))}
            />
            <Button
              onClick={() => setSteps((prev) => [...prev, { key: `${Date.now()}-${Math.random().toString(36).slice(2)}`, kind: newKind, params: defaultParams(newKind) }])}
            >
              {t("workflowsAddStep")}
            </Button>
          </div>
          <div className="row-wrap">
            <Button
              variant="primary"
              onClick={() => void save()}
              disabled={!name.trim() || steps.length === 0 || saving}
            >
              {saving ? <Spinner /> : null} {t("workflowsSave")}
            </Button>
            {editingId ? (
              <Button variant="ghost" onClick={resetBuilder}>{t("commonCancel")}</Button>
            ) : null}
          </div>
        </div>
      </section>

      <section className="card">
        <div className="row-wrap" style={{ justifyContent: "space-between" }}>
          <h2 className="card-title">{t("workflowsSavedList")}</h2>
          <Button size="sm" variant="ghost" onClick={() => void load()}>{t("commonRefresh")}</Button>
        </div>
        {saved === null ? (
          <div style={{ padding: 20, display: "flex", justifyContent: "center" }}><Spinner /></div>
        ) : saved.length === 0 ? (
          <EmptyState title={t("workflowsNoWorkflows")} />
        ) : (
          <div className="stack" style={{ marginTop: 10 }}>
            {saved.map((w) => (
              <div key={w.id} className="file-row">
                <div className="file-row-main">
                  <div className="file-row-name">{w.name}</div>
                  <div className="file-row-meta">
                    {w.steps.length} {t("workflowsSteps")} · {w.steps.map((s) => ((KINDS as string[]).includes(s.kind) ? kindLabel(s.kind as StepKind, t) : s.kind)).join(" → ")} · {new Date(w.created_at).toLocaleString()}
                  </div>
                </div>
                <div className="file-row-actions">
                  <Button size="sm" variant="ghost" onClick={() => loadIntoBuilder(w)}>{t("workflowsLoad")}</Button>
                  <Button size="sm" variant="primary" onClick={() => void run(w)} disabled={runningId !== null}>
                    {runningId === w.id ? <Spinner /> : null} {runningId === w.id ? t("workflowsRunning") : t("workflowsRun")}
                  </Button>
                  <Button size="sm" variant="ghost" onClick={() => setDeleteTarget(w)}>{t("workflowsDelete")}</Button>
                </div>
              </div>
            ))}
          </div>
        )}
        {runJob ? (
          <div style={{ marginTop: 12 }}>
            <h3 className="card-title">{t("workflowsStepResults")}</h3>
            <div className="row-wrap" style={{ marginTop: 8 }}>
              <StatusPill status={runJob.status} />
              {runJob.error ? <span className="error-text">{jobErrorMessage(runJob.error)}</span> : null}
              {runJob.output_path ? <span className="path" style={{ fontSize: 12 }}>{runJob.output_path}</span> : null}
            </div>
            {stepResults ? (
              <div className="stack" style={{ marginTop: 8 }}>
                {stepResults.map((r, i) => {
                  const summary = reportSummary(r, t);
                  const body = reportBody(r);
                  const kindName =
                    r.kind && (KINDS as string[]).includes(r.kind)
                      ? kindLabel(r.kind as StepKind, t)
                      : (r.kind ?? `Step ${i + 1}`);
                  return (
                    <div key={i} className="file-row">
                      <div className="file-row-main">
                        <div className="file-row-name">{i + 1}. {kindName}</div>
                        <div className="file-row-meta">{r.status ?? ""}{summary ? ` · ${summary}` : ""}{r.error ? ` · ${jobErrorMessage(r.error)}` : ""}{r.output_path ? ` · ${r.output_path}` : ""}{r.truncated_stdout || r.truncated_stderr ? ` · ${t("engineOutputTruncated")}` : ""}</div>
                        {body ? (
                          <details style={{ marginTop: 6 }}>
                            <summary style={{ cursor: "pointer", fontSize: 13 }}>{t("workflowsStepReport")}</summary>
                            <pre className="mono-block" style={{ marginTop: 6, maxHeight: 320, overflow: "auto" }}>{body}</pre>
                          </details>
                        ) : null}
                      </div>
                    </div>
                  );
                })}
              </div>
            ) : runJob.result_json ? (
              <pre className="mono-block" style={{ marginTop: 8 }}>{runJob.result_json}</pre>
            ) : runJob.log ? (
              <pre className="mono-block" style={{ marginTop: 8 }}>{runJob.log}</pre>
            ) : null}
          </div>
        ) : null}
      </section>

      <Modal
        open={unsavedRunTarget !== null}
        title={t("workflowsUnsavedTitle")}
        onClose={() => setUnsavedRunTarget(null)}
        footer={
          <>
            <Button onClick={() => setUnsavedRunTarget(null)}>{t("commonCancel")}</Button>
            <Button
              onClick={() => {
                const target = unsavedRunTarget;
                setUnsavedRunTarget(null);
                // Run the saved definition exactly as stored.
                if (target) void run(target, false, true);
              }}
            >
              {t("workflowsRunSaved")}
            </Button>
            <Button
              variant="primary"
              onClick={() => {
                setUnsavedRunTarget(null);
                void (async () => {
                  const savedDef = await save();
                  if (savedDef) void run(savedDef, false, true);
                })();
              }}
            >
              {t("workflowsSaveAndRun")}
            </Button>
          </>
        }
      >
        <p>{t("workflowsUnsavedBody")}</p>
        {unsavedRunTarget ? (
          <p className="muted" style={{ marginTop: 8 }}>{unsavedRunTarget.name}</p>
        ) : null}
      </Modal>

      <Modal
        open={consentTarget !== null}
        title={t("workflowsAiConsentTitle")}
        onClose={() => setConsentTarget(null)}
        footer={
          <>
            <Button onClick={() => setConsentTarget(null)}>{t("commonCancel")}</Button>
            <Button
              variant="primary"
              onClick={() => {
                const target = consentTarget;
                setConsentTarget(null);
                if (target) void run(target, true);
              }}
            >
              {t("workflowsAiConsentApprove")}
            </Button>
          </>
        }
      >
        <p>{t("workflowsAiConsentBody")}</p>
        {consentTarget ? <p className="muted" style={{ marginTop: 8 }}>{consentTarget.name}</p> : null}
      </Modal>

      <Modal
        open={deleteTarget !== null}
        title={t("workflowsDeleteTitle")}
        onClose={() => setDeleteTarget(null)}
        footer={
          <>
            <Button onClick={() => setDeleteTarget(null)}>{t("commonCancel")}</Button>
            <Button variant="danger" onClick={() => void doDelete()} disabled={deleteBusy}>
              {deleteBusy ? <Spinner /> : null} {t("commonDelete")}
            </Button>
          </>
        }
      >
        <p>{t("workflowsDeleteBody")}</p>
        {deleteTarget ? <p className="muted" style={{ marginTop: 8 }}>{deleteTarget.name}</p> : null}
      </Modal>
    </div>
  );
}
