import { useCallback, useEffect, useState } from "react";
import {
  api,
  errMessage,
  pollJob,
  type Job,
  type WorkflowDef,
  type WorkflowStep,
} from "../api";
import { useApp } from "../app-context";
import { useI18n } from "../i18n";
import { Button } from "../components/Button";
import { EmptyState } from "../components/EmptyState";
import { Input } from "../components/Input";
import { Modal } from "../components/Modal";
import { Select } from "../components/Select";
import { Spinner } from "../components/Spinner";
import { StatusPill } from "../components/StatusPill";

type StepKind = "convert" | "chunk" | "merge" | "split" | "build";

const KINDS: StepKind[] = ["convert", "chunk", "merge", "split", "build"];

interface DraftStep {
  key: string;
  kind: StepKind;
  params: Record<string, string>;
}

function defaultParams(kind: StepKind): Record<string, string> {
  switch (kind) {
    case "convert":
      return { input_path: "", from_format: "md", to_format: "html", output_path: "" };
    case "chunk":
      return { input_path: "", max_tokens: "512", output_path: "" };
    case "merge":
      return { input_paths: "", separator: "\n\n---\n\n", output_path: "" };
    case "split":
      return { input_path: "", level: "2", output_dir: "" };
    case "build":
      return { inputs: "", output_dir: "", target: "" };
  }
}

function kindLabel(kind: StepKind, t: (k: "workflowsKindConvert" | "workflowsKindChunk" | "workflowsKindMerge" | "workflowsKindSplit" | "workflowsKindBuild") => string): string {
  switch (kind) {
    case "convert": return t("workflowsKindConvert");
    case "chunk": return t("workflowsKindChunk");
    case "merge": return t("workflowsKindMerge");
    case "split": return t("workflowsKindSplit");
    case "build": return t("workflowsKindBuild");
  }
}

/** Serialize draft params to the stored params_json shape (per-kind request fields). */
function serializeStep(step: DraftStep): WorkflowStep {
  const p = step.params;
  let obj: Record<string, unknown>;
  switch (step.kind) {
    case "convert":
      obj = { input_path: p.input_path, from_format: p.from_format, to_format: p.to_format, output_path: p.output_path || null };
      break;
    case "chunk":
      obj = { input_path: p.input_path, max_tokens: Number(p.max_tokens) || 512, output_path: p.output_path || null };
      break;
    case "merge":
      obj = { input_paths: p.input_paths.split(",").map((s) => s.trim()).filter(Boolean), separator: p.separator, output_path: p.output_path };
      break;
    case "split":
      obj = { input_path: p.input_path, level: Number(p.level) || 2, output_dir: p.output_dir };
      break;
    case "build":
      obj = { inputs: p.inputs.split(",").map((s) => s.trim()).filter(Boolean), output_dir: p.output_dir, target: p.target || null };
      break;
  }
  return { kind: step.kind, params_json: JSON.stringify(obj) };
}

/** Parse a stored step back into draft params (stringified values). */
function deserializeStep(step: WorkflowStep): DraftStep {
  let raw: Record<string, unknown> = {};
  try {
    raw = JSON.parse(step.params_json) as Record<string, unknown>;
  } catch {
    raw = {};
  }
  const params: Record<string, string> = {};
  for (const [k, v] of Object.entries(raw)) {
    params[k] = Array.isArray(v) ? v.join(", ") : v === null || v === undefined ? "" : String(v);
  }
  const kind = (KINDS as string[]).includes(step.kind) ? (step.kind as StepKind) : "convert";
  return { key: `${Date.now()}-${Math.random().toString(36).slice(2)}`, kind, params: { ...defaultParams(kind), ...params } };
}

interface StepResult {
  kind?: string;
  status?: string;
  error?: string;
  output_path?: string;
  truncated_stdout?: boolean;
  truncated_stderr?: boolean;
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
  const [deleteBusy, setDeleteBusy] = useState(false);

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

  const save = async () => {
    if (!name.trim() || steps.length === 0) return;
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
    } catch (err) {
      pushToast(errMessage(err), "error");
    } finally {
      setSaving(false);
    }
  };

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

  const run = async (def: WorkflowDef) => {
    setRunningId(def.id);
    setRunJob(null);
    try {
      const job = await api.runWorkflow(def.id);
      const done = await pollJob(job.id, { onUpdate: setRunJob });
      setRunJob(done);
      if (done.status === "succeeded") pushToast(t("workflowsRunDone"), "success");
      else pushToast(done.error ?? t("workflowsRunFailed"), "error");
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
      await api.deleteWorkflow(deleteTarget.id);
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
                        {idx + 1}. {kindLabel(step.kind, t)}
                      </strong>
                      <div className="row-wrap">
                        <Button size="sm" variant="ghost" disabled={idx === 0} onClick={() => moveStep(step.key, true)} aria-label={t("workflowsMoveUp")}>↑</Button>
                        <Button size="sm" variant="ghost" disabled={idx === steps.length - 1} onClick={() => moveStep(step.key, false)} aria-label={t("workflowsMoveDown")}>↓</Button>
                        <Button size="sm" variant="ghost" onClick={() => setSteps((prev) => prev.filter((s) => s.key !== step.key))}>
                          {t("workflowsRemoveStep")}
                        </Button>
                      </div>
                    </div>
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
                          <Input label={t("workflowsParamOutput")} value={step.params.output_path ?? ""} onChange={(e) => updateParam(step.key, "output_path", e.currentTarget.value)} />
                        </>
                      ) : null}
                      {step.kind === "merge" ? (
                        <>
                          <Input label={t("workflowsParamInput")} hint={t("workflowsParamInputHint")} value={step.params.input_paths ?? ""} onChange={(e) => updateParam(step.key, "input_paths", e.currentTarget.value)} />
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
                          <Input label={t("workflowsParamInput")} hint={t("workflowsParamInputHint")} value={step.params.inputs ?? ""} onChange={(e) => updateParam(step.key, "inputs", e.currentTarget.value)} />
                          <Input label={t("workflowsParamOutput")} value={step.params.output_dir ?? ""} onChange={(e) => updateParam(step.key, "output_dir", e.currentTarget.value)} />
                          <Input label={t("workflowsParamTarget")} value={step.params.target ?? ""} onChange={(e) => updateParam(step.key, "target", e.currentTarget.value)} />
                        </>
                      ) : null}
                    </div>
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
                    {w.steps.length} {t("workflowsSteps")} · {w.steps.map((s) => kindLabel((KINDS as string[]).includes(s.kind) ? (s.kind as StepKind) : "convert", t)).join(" → ")} · {new Date(w.created_at).toLocaleString()}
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
              {runJob.error ? <span className="error-text">{runJob.error}</span> : null}
              {runJob.output_path ? <span className="path" style={{ fontSize: 12 }}>{runJob.output_path}</span> : null}
            </div>
            {stepResults ? (
              <div className="stack" style={{ marginTop: 8 }}>
                {stepResults.map((r, i) => (
                  <div key={i} className="file-row">
                    <div className="file-row-main">
                      <div className="file-row-name">{r.kind ?? `Step ${i + 1}`}</div>
                      <div className="file-row-meta">{r.status ?? ""}{r.error ? ` · ${r.error}` : ""}{r.output_path ? ` · ${r.output_path}` : ""}{r.truncated_stdout || r.truncated_stderr ? ` · ${t("engineOutputTruncated")}` : ""}</div>
                    </div>
                  </div>
                ))}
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
