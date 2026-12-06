import { useCallback, useEffect, useState } from "react";
import {
  api,
  basename,
  errMessage,
  type EngineTemplate,
  type UserTemplate,
} from "../api";
import { useApp } from "../app-context";
import { pickFolder } from "../dialog";
import { useI18n } from "../i18n";
import { Button } from "../components/Button";
import { EmptyState } from "../components/EmptyState";
import { Input, TextArea } from "../components/Input";
import { Modal } from "../components/Modal";
import { Spinner } from "../components/Spinner";

export function Templates() {
  const { pushToast } = useApp();
  const { t } = useI18n();

  const [engineTemplates, setEngineTemplates] = useState<EngineTemplate[] | null>(null);
  const [engineError, setEngineError] = useState<string | null>(null);
  const [userTemplates, setUserTemplates] = useState<UserTemplate[] | null>(null);
  const [userError, setUserError] = useState<string | null>(null);
  const [newName, setNewName] = useState("");
  const [newContent, setNewContent] = useState("");
  const [saving, setSaving] = useState(false);
  const [busyName, setBusyName] = useState<string | null>(null);
  const [scaffoldResult, setScaffoldResult] = useState<{ name: string; dir: string; files: string[] } | null>(null);
  const [applyTarget, setApplyTarget] = useState<UserTemplate | null>(null);
  const [applyDir, setApplyDir] = useState<string | null>(null);
  const [applyName, setApplyName] = useState("");
  const [applyBusy, setApplyBusy] = useState(false);
  const [applyResult, setApplyResult] = useState<string | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<UserTemplate | null>(null);
  const [deleteBusy, setDeleteBusy] = useState(false);

  const load = useCallback(async () => {
    try {
      setEngineTemplates(await api.listEngineTemplates());
      setEngineError(null);
    } catch (err) {
      setEngineError(errMessage(err));
    }
    try {
      setUserTemplates(await api.listTemplates());
      setUserError(null);
    } catch (err) {
      setUserError(errMessage(err));
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const scaffold = async (tpl: EngineTemplate) => {
    try {
      const dir = await pickFolder();
      if (!dir) return;
      setBusyName(tpl.name);
      const result = await api.scaffoldTemplate(tpl.name, dir);
      setScaffoldResult({ name: tpl.name, dir: result.dir, files: result.files });
      pushToast(t("templatesScaffolded"), "success");
    } catch (err) {
      pushToast(errMessage(err), "error");
    } finally {
      setBusyName(null);
    }
  };

  const createTemplate = async () => {
    if (!newName.trim() || !newContent.trim()) return;
    setSaving(true);
    try {
      const tpl = await api.saveTemplate(newName.trim(), newContent);
      setUserTemplates((prev) => (prev ? [...prev, tpl] : [tpl]));
      setNewName("");
      setNewContent("");
      pushToast(t("templatesTemplateCreated"), "success");
    } catch (err) {
      pushToast(errMessage(err), "error");
    } finally {
      setSaving(false);
    }
  };

  const openApply = (tpl: UserTemplate) => {
    setApplyTarget(tpl);
    setApplyDir(null);
    setApplyName(`${tpl.name}.md`);
    setApplyResult(null);
  };

  const doApply = async () => {
    if (!applyTarget || !applyDir || !applyName.trim()) return;
    setApplyBusy(true);
    try {
      const out = await api.applyTemplate(applyTarget.id, applyDir, applyName.trim());
      setApplyResult(out);
      pushToast(t("templatesApplied"), "success");
    } catch (err) {
      pushToast(errMessage(err), "error");
    } finally {
      setApplyBusy(false);
    }
  };

  const doDelete = async () => {
    if (!deleteTarget) return;
    setDeleteBusy(true);
    try {
      await api.deleteTemplate(deleteTarget.id);
      setUserTemplates((prev) => prev?.filter((x) => x.id !== deleteTarget.id) ?? null);
      setDeleteTarget(null);
      pushToast(t("templatesTemplateDeleted"), "success");
    } catch (err) {
      pushToast(errMessage(err), "error");
    } finally {
      setDeleteBusy(false);
    }
  };

  return (
    <div className="page">
      <div className="page-header">
        <h1>{t("templatesTitle")}</h1>
        <p>{t("templatesSubtitle")}</p>
      </div>

      <section className="card">
        <div className="row-wrap" style={{ justifyContent: "space-between" }}>
          <h2 className="card-title">{t("templatesEngine")}</h2>
          <Button size="sm" variant="ghost" onClick={() => void load()}>{t("commonRefresh")}</Button>
        </div>
        {engineError ? (
          <p className="error-text" style={{ marginTop: 8 }}>{engineError}</p>
        ) : engineTemplates === null ? (
          <div style={{ padding: 20, display: "flex", justifyContent: "center" }}><Spinner /></div>
        ) : engineTemplates.length === 0 ? (
          <EmptyState title={t("templatesEngineEmpty")} />
        ) : (
          <div className="page-grid" style={{ marginTop: 10 }}>
            {engineTemplates.map((tpl) => (
              <div key={tpl.name} className="card">
                <h3 className="card-title">{tpl.name}</h3>
                <p className="card-sub">{tpl.description}</p>
                <div className="row-wrap" style={{ marginTop: 12 }}>
                  <Button
                    size="sm"
                    variant="primary"
                    onClick={() => void scaffold(tpl)}
                    disabled={busyName !== null}
                  >
                    {busyName === tpl.name ? <Spinner /> : null} {t("templatesScaffold")}
                  </Button>
                </div>
              </div>
            ))}
          </div>
        )}
        {scaffoldResult ? (
          <div className="banner banner-info" style={{ marginTop: 12 }}>
            <div className="banner-body">
              <div className="banner-title">{t("templatesScaffolded")}</div>
              <p>
                {scaffoldResult.name} · <span dir="ltr">{scaffoldResult.dir}</span>
              </p>
              {scaffoldResult.files.map((f) => (
                <p key={f} style={{ fontSize: 12 }} dir="ltr">{basename(f)}</p>
              ))}
            </div>
          </div>
        ) : null}
      </section>

      <section className="card">
        <h2 className="card-title">{t("templatesUser")}</h2>
        {userError ? (
          <p className="error-text" style={{ marginTop: 8 }}>{userError}</p>
        ) : userTemplates === null ? (
          <div style={{ padding: 16 }}><Spinner /></div>
        ) : userTemplates.length === 0 ? (
          <EmptyState title={t("templatesUserEmpty")} />
        ) : (
          <div className="stack" style={{ marginTop: 10 }}>
            {userTemplates.map((tpl) => (
              <div key={tpl.id} className="file-row">
                <div className="file-row-main">
                  <div className="file-row-name">{tpl.name}</div>
                  <div className="file-row-meta">{new Date(tpl.created_at).toLocaleString()}</div>
                </div>
                <div className="file-row-actions">
                  <Button size="sm" variant="primary" onClick={() => openApply(tpl)}>
                    {t("templatesApply")}
                  </Button>
                  <Button size="sm" variant="ghost" onClick={() => setDeleteTarget(tpl)}>
                    {t("commonDelete")}
                  </Button>
                </div>
              </div>
            ))}
          </div>
        )}
      </section>

      <section className="card">
        <h2 className="card-title">{t("templatesCreate")}</h2>
        <div className="stack" style={{ marginTop: 10 }}>
          <Input
            label={t("templatesName")}
            value={newName}
            onChange={(e) => setNewName(e.currentTarget.value)}
            placeholder={t("templatesName")}
          />
          <TextArea
            label={t("templatesContent")}
            value={newContent}
            onChange={(e) => setNewContent(e.currentTarget.value)}
            placeholder={t("templatesContent")}
            rows={8}
          />
          <div className="row-wrap">
            <Button
              variant="primary"
              onClick={() => void createTemplate()}
              disabled={!newName.trim() || !newContent.trim() || saving}
            >
              {saving ? <Spinner /> : null} {t("templatesCreateTemplate")}
            </Button>
          </div>
        </div>
      </section>

      <Modal
        open={applyTarget !== null}
        title={t("templatesApplyTitle")}
        onClose={() => setApplyTarget(null)}
        footer={
          <>
            <Button onClick={() => setApplyTarget(null)}>{t("commonCancel")}</Button>
            <Button variant="primary" onClick={() => void doApply()} disabled={!applyDir || !applyName.trim() || applyBusy}>
              {applyBusy ? <Spinner /> : null} {t("templatesApply")}
            </Button>
          </>
        }
      >
        <div className="stack">
          {applyTarget ? <p><strong>{applyTarget.name}</strong></p> : null}
          <div className="field">
            <span className="field-label">{t("templatesPickDir")}</span>
            <div className="row-wrap">
              <span className="path" style={{ flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                {applyDir ?? t("convertOutputDirPlaceholder")}
              </span>
              <Button
                size="sm"
                onClick={() => {
                  pickFolder().then((d) => { if (d) setApplyDir(d); }).catch((err: unknown) => pushToast(errMessage(err), "error"));
                }}
              >
                {t("commonBrowse")}
              </Button>
            </div>
          </div>
          <Input
            label={t("templatesFileName")}
            value={applyName}
            onChange={(e) => setApplyName(e.currentTarget.value)}
          />
          {applyResult ? (
            <p className="muted" style={{ fontSize: 13 }} dir="ltr">{applyResult}</p>
          ) : null}
        </div>
      </Modal>

      <Modal
        open={deleteTarget !== null}
        title={t("templatesDeleteTitle")}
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
        <p>{t("templatesDeleteBody")}</p>
        {deleteTarget ? <p className="muted" style={{ marginTop: 8 }}>{deleteTarget.name}</p> : null}
      </Modal>
    </div>
  );
}
