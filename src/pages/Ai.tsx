import { useCallback, useEffect, useState } from "react";
import {
  api,
  errMessage,
  type AiDiagnostics,
  type AiEditDecision,
  type AiEditPreview,
  type AiKeyStatus,
  type AiProvider,
} from "../api";
import { useApp } from "../app-context";
import { pickFile } from "../dialog";
import { useI18n } from "../i18n";
import { Button } from "../components/Button";
import { Checkbox, Input, TextArea } from "../components/Input";
import { Select } from "../components/Select";
import { Modal } from "../components/Modal";
import { Spinner } from "../components/Spinner";

const LOCAL_STUB_ID = "local-stub";

interface ProviderForm {
  id: string;
  provider: string;
  model: string;
  endpoint: string;
  enabled: boolean;
}

function emptyForm(): ProviderForm {
  return {
    id: `provider-${crypto.randomUUID().slice(0, 8)}`,
    provider: "",
    model: "",
    endpoint: "",
    enabled: true,
  };
}

export function Ai() {
  const { pushToast } = useApp();
  const { t } = useI18n();

  const [providers, setProviders] = useState<AiProvider[]>([]);
  const [keyStatuses, setKeyStatuses] = useState<Record<string, AiKeyStatus>>({});
  const [diag, setDiag] = useState<AiDiagnostics | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const [form, setForm] = useState<ProviderForm>(emptyForm());
  const [editingId, setEditingId] = useState<string | null>(null);
  // API key: held only while the form is being filled, cleared on submit.
  const [apiKey, setApiKey] = useState("");
  const [saving, setSaving] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);
  const [keyBusy, setKeyBusy] = useState<string | null>(null);

  const [reviewProviderId, setReviewProviderId] = useState(LOCAL_STUB_ID);
  const [reviewPath, setReviewPath] = useState<string | null>(null);
  const [reviewText, setReviewText] = useState("");
  const [instruction, setInstruction] = useState("");
  const [preview, setPreview] = useState<AiEditPreview | null>(null);
  const [previewing, setPreviewing] = useState(false);
  const [previewError, setPreviewError] = useState<string | null>(null);
  const [decision, setDecision] = useState<AiEditDecision | null>(null);
  const [resolving, setResolving] = useState<"accept" | "reject" | null>(null);
  const [decisionError, setDecisionError] = useState<string | null>(null);
  const [consentOpen, setConsentOpen] = useState(false);

  const loadAll = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [list, d] = await Promise.all([api.aiListProviders(), api.aiDiagnostics()]);
      setProviders(list);
      setDiag(d);
      const statuses: Record<string, AiKeyStatus> = {};
      for (const p of list) {
        try {
          statuses[p.id] = await api.aiKeyStatus(p.id);
        } catch {
          // A single key-status failure must not hide the provider list.
        }
      }
      setKeyStatuses(statuses);
    } catch (err) {
      setError(errMessage(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void loadAll();
  }, [loadAll]);

  const startEdit = (p: AiProvider) => {
    setEditingId(p.id);
    setForm({
      id: p.id,
      provider: p.provider,
      model: p.model,
      endpoint: p.endpoint ?? "",
      enabled: p.enabled,
    });
    setApiKey("");
    setSaveError(null);
  };

  const startAdd = () => {
    setEditingId(null);
    setForm(emptyForm());
    setApiKey("");
    setSaveError(null);
  };

  const saveProvider = async () => {
    const keyToSend = apiKey; // captured once; cleared right after the call.
    setSaving(true);
    setSaveError(null);
    try {
      const provider: AiProvider = {
        id: form.id.trim(),
        provider: form.provider.trim(),
        model: form.model.trim(),
        endpoint: form.endpoint.trim() || null,
        enabled: form.enabled,
      };
      await api.aiSaveProvider(provider, keyToSend === "" ? null : keyToSend);
      setApiKey("");
      pushToast(t("aiProviderSaved"), "success");
      startAdd();
      await loadAll();
    } catch (err) {
      // Keep the typed key so a transient failure does not force
      // re-entering it; it is cleared on success / form reset.
      setSaveError(errMessage(err));
    } finally {
      setSaving(false);
    }
  };

  const deleteKey = async (providerId: string) => {
    setKeyBusy(providerId);
    try {
      await api.aiDeleteKey(providerId);
      pushToast(t("aiApiKeyDeleted"), "success");
      await loadAll();
    } catch (err) {
      pushToast(errMessage(err), "error");
    } finally {
      setKeyBusy(null);
    }
  };

  const pickReviewFile = async () => {
    try {
      const picked = await pickFile([
        { name: "Markdown", extensions: ["md", "markdown", "txt"] },
      ]);
      if (picked) {
        setReviewPath(picked);
        setPreview(null);
        setDecision(null);
      }
    } catch (err) {
      setPreviewError(errMessage(err));
    }
  };

  const requestPreview = () => {
    if (!reviewPath || !instruction.trim() || !reviewText.trim()) return;
    // A real provider receives the text: explicit per-preview
    // consent, like fonts/citations/workflows (FE-7). The local
    // stub never leaves the device.
    if (reviewProviderId !== LOCAL_STUB_ID) {
      setConsentOpen(true);
      return;
    }
    void runPreview();
  };

  const runPreview = async () => {
    if (!reviewPath || !instruction.trim() || !reviewText.trim()) return;
    setPreviewing(true);
    setPreviewError(null);
    setPreview(null);
    setDecision(null);
    try {
      const p = await api.aiPreviewEdit(
        reviewProviderId,
        reviewPath,
        reviewText,
        instruction.trim(),
      );
      setPreview(p);
    } catch (err) {
      setPreviewError(errMessage(err));
    } finally {
      setPreviewing(false);
    }
  };

  const resolveEdit = async (accept: boolean) => {
    if (!preview || resolving) return;
    setResolving(accept ? "accept" : "reject");
    setDecisionError(null);
    try {
      const d = accept
        ? await api.aiAcceptEdit(preview.edit_id)
        : await api.aiRejectEdit(preview.edit_id);
      setDecision(d);
      pushToast(accept ? t("aiAccepted") : t("aiRejected"), "success");
    } catch (err) {
      setDecisionError(errMessage(err));
    } finally {
      setResolving(null);
    }
  };

  const formValid =
    form.id.trim() !== "" && form.provider.trim() !== "" && form.model.trim() !== "";
  const reviewProvider = providers.find((p) => p.id === reviewProviderId);
  const canPreview =
    !!reviewPath &&
    instruction.trim() !== "" &&
    reviewText.trim() !== "" &&
    !previewing &&
    (reviewProviderId === LOCAL_STUB_ID || reviewProvider?.enabled === true);
  const resolved = decision !== null;

  return (
    <div className="page">
      <div className="page-header">
        <h1>{t("aiTitle")}</h1>
        <p>{t("aiSubtitle")}</p>
      </div>

      <div className="banner" role="note" style={{ marginBottom: 16 }}>
        <div className="banner-body">
          <div className="banner-title">{t("aiProviderLocal")}</div>
          <p>{t("aiStubNotice")}</p>
        </div>
      </div>

      {error ? (
        <div className="banner banner-error" role="alert" style={{ marginBottom: 16 }}>
          <div className="banner-body">
            <div className="banner-title">{t("commonError")}</div>
            <p>{error}</p>
          </div>
        </div>
      ) : null}

      <section className="card">
        <div className="row-wrap" style={{ justifyContent: "space-between" }}>
          <h2 className="card-title">{t("aiDiagnostics")}</h2>
          <Button size="sm" onClick={() => void loadAll()} disabled={loading}>
            {t("commonRefresh")}
          </Button>
        </div>
        {loading ? (
          <div style={{ padding: 16, display: "flex", justifyContent: "center" }}>
            <Spinner />
          </div>
        ) : diag ? (
          <dl className="kv" style={{ marginTop: 8 }}>
            <dt>{t("aiKeyBackend")}</dt>
            <dd>{diag.backend}</dd>
            <dt>{t("aiDiagnostics")}</dt>
            <dd>
              {diag.keyring_available ? t("aiKeyringAvailable") : t("aiKeyringUnavailable")} —{" "}
              {diag.reason}
            </dd>
          </dl>
        ) : null}
      </section>

      <section className="card">
        <h2 className="card-title">{t("aiProviders")}</h2>
        {loading ? (
          <div style={{ padding: 16, display: "flex", justifyContent: "center" }}>
            <Spinner />
          </div>
        ) : providers.length === 0 ? (
          <p className="muted" style={{ fontSize: 13, marginTop: 8 }}>{t("aiProviderEmpty")}</p>
        ) : (
          <div className="stack" style={{ marginTop: 10 }}>
            {providers.map((p) => {
              const isStub = p.id === LOCAL_STUB_ID;
              const status = keyStatuses[p.id];
              return (
                <div key={p.id} className="file-row">
                  <div className="file-row-main">
                    <div className="file-row-name">
                      {isStub ? t("aiProviderLocal") : p.provider} ·{" "}
                      <span className="mono">{p.model}</span>
                      {!p.enabled ? ` · ${t("commonNo")}` : ""}
                    </div>
                    <div className="file-row-meta" dir="ltr">
                      {p.id}
                      {p.endpoint ? ` · ${p.endpoint}` : ""}
                    </div>
                    <div className="muted" style={{ fontSize: 12, marginTop: 4 }}>
                      {isStub ? (
                        t("aiProviderLocalDesc")
                      ) : (
                        <>
                          {status
                            ? status.has_key
                              ? t("aiApiKeySet")
                              : t("aiApiKeyNotSet")
                            : ""}
                          {status?.has_key && p.enabled
                            ? ` · ${t("aiProviderConnected")}`
                            : ""}
                          {!p.enabled ? ` · ${t("aiDisabled")}` : ""}
                        </>
                      )}
                    </div>
                  </div>
                  <div className="file-row-actions">
                    {!isStub ? (
                      <>
                        <Button size="sm" variant="ghost" onClick={() => startEdit(p)}>
                          {t("aiEditProvider")}
                        </Button>
                        {status?.has_key ? (
                          <Button
                            size="sm"
                            variant="ghost"
                            onClick={() => void deleteKey(p.id)}
                            disabled={keyBusy === p.id}
                          >
                            {keyBusy === p.id ? <Spinner /> : null} {t("aiApiKeyDelete")}
                          </Button>
                        ) : null}
                      </>
                    ) : null}
                  </div>
                </div>
              );
            })}
          </div>
        )}

        <h3 className="card-title" style={{ marginTop: 20 }}>
          {editingId ? t("aiEditProvider") : t("aiAddProvider")}
        </h3>
        <div className="form-grid" style={{ marginTop: 10 }}>
          <Input
            label={t("aiProviderId")}
            value={form.id}
            disabled={editingId !== null}
            onChange={(e) => setForm((f) => ({ ...f, id: e.currentTarget.value }))}
          />
          <Input
            label={t("aiProviderName")}
            hint={t("aiProviderNameHint")}
            placeholder="OpenRouter"
            value={form.provider}
            onChange={(e) => setForm((f) => ({ ...f, provider: e.currentTarget.value }))}
          />
          <Input
            label={t("aiProviderModel")}
            hint={t("aiModelHint")}
            placeholder="gpt-4o-mini"
            dir="ltr"
            value={form.model}
            onChange={(e) => setForm((f) => ({ ...f, model: e.currentTarget.value }))}
          />
          <Input
            label={t("aiProviderEndpoint")}
            hint={t("aiEndpointHint")}
            placeholder="https://openrouter.ai/api/v1"
            dir="ltr"
            value={form.endpoint}
            onChange={(e) => setForm((f) => ({ ...f, endpoint: e.currentTarget.value }))}
          />
        </div>
        <div style={{ marginTop: 12, maxWidth: 420 }}>
          <Input
            label={t("aiApiKey")}
            hint={t("aiApiKeyHint")}
            type="password"
            autoComplete="off"
            value={apiKey}
            onChange={(e) => setApiKey(e.currentTarget.value)}
          />
        </div>
        <div style={{ marginTop: 12 }}>
          <Checkbox
            label={t("aiProviderEnabled")}
            checked={form.enabled}
            onChange={(v) => setForm((f) => ({ ...f, enabled: v }))}
          />
        </div>
        {saveError ? <p className="error-text" style={{ marginTop: 8 }}>{saveError}</p> : null}
        <div className="row-wrap" style={{ marginTop: 12 }}>
          <Button variant="primary" onClick={() => void saveProvider()} disabled={!formValid || saving}>
            {saving ? <Spinner /> : null} {t("aiSaveProvider")}
          </Button>
          {editingId ? (
            <Button onClick={startAdd}>{t("aiAddProvider")}</Button>
          ) : null}
        </div>
      </section>

      <section className="card">
        <h2 className="card-title">{t("aiReview")}</h2>
        <p className="card-sub" style={{ marginTop: 4 }}>{t("aiReviewHint")}</p>
        <div className="form-grid" style={{ marginTop: 12 }}>
          <Select
            label={t("aiReviewProvider")}
            value={reviewProviderId}
            onChange={(e) => {
              setReviewProviderId(e.currentTarget.value);
              setPreview(null);
              setDecision(null);
            }}
            options={
              providers.length === 0
                ? [{ value: LOCAL_STUB_ID, label: t("aiProviderLocal") }]
                : providers.map((p) => ({
                    value: p.id,
                    label:
                      p.id === LOCAL_STUB_ID
                        ? t("aiProviderLocal")
                        : `${p.provider} (${p.model})${p.enabled ? "" : ` (${t("aiDisabled")})`}`,
                    disabled: !p.enabled && p.id !== LOCAL_STUB_ID,
                  }))
            }
          />
          <div className="field">
            <span className="field-label">{t("aiReviewFile")}</span>
            <div className="row-wrap">
              <span
                className="path"
                style={{ flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}
              >
                {reviewPath ?? t("commonChooseFile")}
              </span>
              <Button size="sm" onClick={() => void pickReviewFile()}>
                {t("commonBrowse")}
              </Button>
            </div>
          </div>
        </div>
        <div style={{ marginTop: 12 }}>
          <TextArea
            label={t("aiReviewText")}
            value={reviewText}
            rows={6}
            onChange={(e) => {
              setReviewText(e.currentTarget.value);
              setPreview(null);
              setDecision(null);
            }}
          />
        </div>
        <div style={{ marginTop: 12, maxWidth: 560 }}>
          <Input
            label={t("aiReviewInstruction")}
            hint={t("aiReviewInstructionHint")}
            value={instruction}
            onChange={(e) => {
              setInstruction(e.currentTarget.value);
              setPreview(null);
              setDecision(null);
            }}
          />
        </div>
        <div className="row-wrap" style={{ marginTop: 12 }}>
          <Button variant="primary" onClick={requestPreview} disabled={!canPreview}>
            {previewing ? <Spinner /> : null} {t("aiPreviewEdit")}
          </Button>
        </div>
        {previewError ? <p className="error-text" style={{ marginTop: 8 }}>{previewError}</p> : null}

        {preview ? (
          <>
            <h3 className="card-title" style={{ marginTop: 20 }}>{t("aiDiff")}</h3>
            <pre className="mono-block" style={{ marginTop: 8, whiteSpace: "pre-wrap" }}>
              {preview.diff}
            </pre>
            <h3 className="card-title" style={{ marginTop: 16 }}>{t("aiProposed")}</h3>
            <pre className="mono-block" style={{ marginTop: 8, whiteSpace: "pre-wrap" }}>
              {preview.proposed_text}
            </pre>
            {resolved ? (
              <p className="muted" style={{ fontSize: 13, marginTop: 12 }}>
                {t("aiResolved")}{" "}
                {decision?.accepted
                  ? `${t("aiAccepted")} ${decision.output_path ?? ""}`
                  : t("aiRejected")}
              </p>
            ) : (
              <div className="row-wrap" style={{ marginTop: 12 }}>
                <Button
                  variant="primary"
                  onClick={() => void resolveEdit(true)}
                  disabled={resolving !== null}
                >
                  {resolving === "accept" ? <Spinner /> : null} {t("aiAccept")}
                </Button>
                <Button
                  variant="danger"
                  onClick={() => void resolveEdit(false)}
                  disabled={resolving !== null}
                >
                  {resolving === "reject" ? <Spinner /> : null} {t("aiReject")}
                </Button>
              </div>
            )}
            {decisionError ? (
              <p className="error-text" style={{ marginTop: 8 }}>{decisionError}</p>
            ) : null}
          </>
        ) : (
          <p className="muted" style={{ fontSize: 13, marginTop: 12 }}>{t("aiNoPreview")}</p>
        )}
      </section>

      <Modal
        open={consentOpen}
        title={t("aiConsentTitle")}
        onClose={() => setConsentOpen(false)}
        footer={
          <>
            <Button onClick={() => setConsentOpen(false)}>{t("commonCancel")}</Button>
            <Button
              variant="primary"
              onClick={() => {
                setConsentOpen(false);
                void runPreview();
              }}
            >
              {t("aiConsentApprove")}
            </Button>
          </>
        }
      >
        <p>{t("aiConsentBody")}</p>
        {reviewProvider ? (
          <p className="muted" style={{ marginTop: 8, fontSize: 13 }}>
            {reviewProvider.provider} · <span className="mono">{reviewProvider.model}</span>
            {reviewProvider.endpoint ? (
              <>
                {" · "}
                <span dir="ltr">{reviewProvider.endpoint}</span>
              </>
            ) : null}
            {" · "}
            {reviewText.length} {t("commonChars")}
          </p>
        ) : null}
      </Modal>
    </div>
  );
}
