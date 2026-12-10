import { useState } from "react";
import {
  api,
  errMessage,
  type CitationCheck,
  type CitationLockfile,
  type CitationResolveMode,
  type CitationUpdatePlan,
  type RenderCitationsResult,
} from "../api";
import { useApp } from "../app-context";
import { pickFile, pickFiles, pickSaveFile } from "../dialog";
import { useI18n } from "../i18n";
import { Button } from "./Button";
import { Modal } from "./Modal";
import { Select } from "./Select";
import { Spinner } from "./Spinner";

function basename(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

/** A bounded key list: first 50 shown, the rest counted, never hidden. */
function KeyList({ keys, emptyLabel }: { keys: string[]; emptyLabel: string }) {
  if (keys.length === 0) return <span className="muted">{emptyLabel}</span>;
  const shown = keys.slice(0, 50);
  return (
    <span className="cite-key-list">
      {shown.map((k) => (
        <code key={k} className="cite-key" dir="ltr">
          {k}
        </code>
      ))}
      {keys.length > shown.length ? (
        <span className="muted">
          +<bdi>{keys.length - shown.length}</bdi>
        </span>
      ) : null}
    </span>
  );
}

/**
 * Deep citeproc (item 13), in Convert: a .bib library (the engine
 * merges repeated --bibliography files), a local missing/duplicate/
 * unused check, and the citations lockfile for DOI/arXiv/PMID/ISBN
 * keys. Lockfile mode is read-only and offline. Update mode shows
 * the exact identifiers and services in a consent modal before any
 * network use — the identifiers themselves leave the device, and
 * the modal says so. Consent covers one update and never flips the
 * standing engine-network setting.
 */
export function CitationsPanel({ outputFormats }: { outputFormats: string[] }) {
  const { pushToast } = useApp();
  const { t } = useI18n();

  const [input, setInput] = useState<string | null>(null);
  const [bibs, setBibs] = useState<string[]>([]);
  const [csl, setCsl] = useState<string | null>(null);
  const [mode, setMode] = useState<CitationResolveMode>("off");
  const [lockfilePath, setLockfilePath] = useState<string | null>(null);
  const [lockfile, setLockfile] = useState<CitationLockfile | null>(null);
  const [toFormat, setToFormat] = useState("");
  const [output, setOutput] = useState<string | null>(null);
  const [check, setCheck] = useState<CitationCheck | null>(null);
  const [checking, setChecking] = useState(false);
  const [running, setRunning] = useState(false);
  const [result, setResult] = useState<RenderCitationsResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [plan, setPlan] = useState<CitationUpdatePlan | null>(null);

  const fail = (err: unknown) => pushToast(errMessage(err), "error");

  const loadLockfile = async (path: string) => {
    setLockfilePath(path);
    setLockfile(null);
    try {
      setLockfile(await api.citationLockfile(path));
    } catch (err) {
      fail(err);
    }
  };

  const runCheck = async () => {
    if (!input) return;
    setChecking(true);
    setError(null);
    try {
      setCheck(
        await api.citationCheck(input, bibs, mode === "off" ? null : lockfilePath),
      );
    } catch (err) {
      setError(errMessage(err));
    } finally {
      setChecking(false);
    }
  };

  const render = async (resolveMode: CitationResolveMode, confirmed: boolean) => {
    if (!input || !toFormat || !output) return;
    setRunning(true);
    setError(null);
    setResult(null);
    try {
      const rendered = await api.renderCitationsDeep({
        input_path: input,
        bib_paths: bibs,
        csl_path: csl,
        lockfile_path: resolveMode === "off" ? null : lockfilePath,
        resolve_mode: resolveMode,
        network_confirmed: confirmed,
        to_format: toFormat,
        output_path: output,
      });
      setResult(rendered);
      pushToast(t("convertCitationsDone"), "success");
      if (lockfilePath && resolveMode !== "off") {
        setLockfile(await api.citationLockfile(lockfilePath));
      }
    } catch (err) {
      setError(errMessage(err));
    } finally {
      setRunning(false);
    }
  };

  const startRender = async () => {
    if (mode !== "update") {
      void render(mode, false);
      return;
    }
    if (!input || !lockfilePath) return;
    setError(null);
    try {
      // The plan is read-only; the modal is the consent gate.
      setPlan(await api.citationUpdatePlan(input, lockfilePath));
    } catch (err) {
      setError(errMessage(err));
    }
  };

  const confirmUpdate = () => {
    const nothingToFetch = plan !== null && plan.to_fetch.length === 0;
    setPlan(null);
    // Nothing missing: render read-only instead of enabling the
    // network for a run that would fetch nothing.
    void render(nothingToFetch ? "lockfile" : "update", !nothingToFetch);
  };

  const canRender =
    input !== null &&
    toFormat !== "" &&
    output !== null &&
    !running &&
    (mode === "off" ? bibs.length > 0 : lockfilePath !== null);

  const keysFor = (path: string) =>
    check?.library.find((f) => f.path === path)?.keys.length;

  return (
    <section className="card">
      <h2 className="card-title">{t("convertCitations")}</h2>
      <p className="card-sub" style={{ marginTop: 4 }}>
        {t("convertCitationsHint")}
      </p>
      <div className="stack" style={{ marginTop: 12 }}>
        <div className="field">
          <span className="field-label">{t("publishInput")}</span>
          <div className="row-wrap">
            <span className="path cite-path">{input ?? t("commonChooseFile")}</span>
            <Button
              size="sm"
              onClick={() =>
                pickFile()
                  .then((p) => {
                    if (p) {
                      setInput(p);
                      setCheck(null);
                    }
                  })
                  .catch(fail)
              }
            >
              {t("commonBrowse")}
            </Button>
          </div>
        </div>

        <div className="field">
          <span className="field-label">{t("citeLibrary")}</span>
          <p className="field-hint">{t("citeLibraryHint")}</p>
          {bibs.length === 0 ? (
            <p className="muted">{t("citeLibraryEmpty")}</p>
          ) : (
            <ul className="cite-file-list">
              {bibs.map((bib) => (
                <li key={bib} className="cite-file-row">
                  <span className="path cite-path" title={bib}>
                    {basename(bib)}
                  </span>
                  {keysFor(bib) !== undefined ? (
                    <span className="pill pill-muted">
                      <bdi>{keysFor(bib)}</bdi> {t("citeKeysCount")}
                    </span>
                  ) : null}
                  <Button
                    size="sm"
                    variant="ghost"
                    onClick={() => {
                      setBibs(bibs.filter((b) => b !== bib));
                      setCheck(null);
                    }}
                  >
                    {t("commonRemove")}
                  </Button>
                </li>
              ))}
            </ul>
          )}
          <div className="row-wrap">
            <Button
              size="sm"
              onClick={() =>
                pickFiles([{ name: "BibTeX", extensions: ["bib", "bibtex"] }])
                  .then((picked) => {
                    if (picked.length > 0) {
                      setBibs([...new Set([...bibs, ...picked])].slice(0, 16));
                      setCheck(null);
                    }
                  })
                  .catch(fail)
              }
            >
              {t("citeLibraryAdd")}
            </Button>
            <Button
              size="sm"
              onClick={() => void runCheck()}
              disabled={!input || checking}
            >
              {checking ? <Spinner /> : null} {t("citeCheck")}
            </Button>
          </div>
          <p className="field-hint">{t("citeCheckHint")}</p>
        </div>

        {check ? (
          <dl className="kv cite-check">
            <dt>{t("citeCheckMissing")}</dt>
            <dd>
              <KeyList keys={check.missing_keys} emptyLabel={t("citeCheckOk")} />
            </dd>
            <dt>{t("citeCheckDuplicates")}</dt>
            <dd>
              <KeyList keys={check.duplicate_keys} emptyLabel={t("citeCheckNone")} />
            </dd>
            <dt>{t("citeCheckUnused")}</dt>
            <dd>
              <KeyList keys={check.unused_keys} emptyLabel={t("citeCheckNone")} />
            </dd>
            <dt>{t("citeCheckExternal")}</dt>
            <dd>
              {check.external.length === 0 ? (
                <span className="muted">{t("citeCheckNone")}</span>
              ) : (
                <span className="cite-key-list">
                  {check.external.map((e) => (
                    <code key={e.key} className="cite-key" dir="ltr">
                      {e.key}
                      {" · "}
                      {e.in_lockfile ? t("citeInLockfile") : t("citeNotInLockfile")}
                    </code>
                  ))}
                </span>
              )}
            </dd>
          </dl>
        ) : null}

        <div className="field">
          <span className="field-label">{t("convertCsl")}</span>
          <div className="row-wrap">
            <span className="path cite-path">{csl ?? t("convertCslHint")}</span>
            <Button
              size="sm"
              onClick={() =>
                pickFile([{ name: "CSL", extensions: ["csl"] }])
                  .then((p) => {
                    if (p) setCsl(p);
                  })
                  .catch(fail)
              }
            >
              {t("commonBrowse")}
            </Button>
            {csl ? (
              <Button size="sm" variant="ghost" onClick={() => setCsl(null)}>
                {t("commonRemove")}
              </Button>
            ) : null}
          </div>
        </div>

        <Select
          label={t("citeResolveMode")}
          hint={t("citeResolveHint")}
          value={mode}
          onChange={(e) => setMode(e.currentTarget.value as CitationResolveMode)}
          options={[
            { value: "off", label: t("citeResolveOff") },
            { value: "lockfile", label: t("citeResolveLockfile") },
            { value: "update", label: t("citeResolveUpdate") },
          ]}
        />

        {mode !== "off" ? (
          <div className="field">
            <span className="field-label">{t("citeLockfile")}</span>
            <p className="field-hint">{t("citeLockfileHint")}</p>
            <div className="row-wrap">
              <span className="path cite-path">
                {lockfilePath ?? t("commonChooseFile")}
              </span>
              <Button
                size="sm"
                onClick={() =>
                  pickFile([{ name: "JSON", extensions: ["json"] }])
                    .then((p) => {
                      if (p) void loadLockfile(p);
                    })
                    .catch(fail)
                }
              >
                {t("citeLockfilePick")}
              </Button>
              <Button
                size="sm"
                onClick={() =>
                  pickSaveFile("weavon-citations.lock.json", [
                    { name: "JSON", extensions: ["json"] },
                  ])
                    .then((p) => {
                      if (p) void loadLockfile(p);
                    })
                    .catch(fail)
                }
              >
                {t("citeLockfileNew")}
              </Button>
            </div>
            {lockfile && !lockfile.exists ? (
              <p className="field-hint">{t("citeLockfileMissing")}</p>
            ) : null}
            {lockfile?.exists ? (
              <div className="cite-lockfile">
                <span className="field-label">
                  {t("citeLockfileEntries")} (<bdi>{lockfile.entries.length}</bdi>)
                </span>
                {lockfile.entries.length === 0 ? (
                  <p className="muted">{t("citeLockfileEmpty")}</p>
                ) : (
                  <ul className="cite-entry-list">
                    {lockfile.entries.slice(0, 100).map((entry) => (
                      <li key={entry.key} className="cite-entry">
                        <code className="cite-key" dir="ltr">
                          {entry.key}
                        </code>
                        <span className="cite-entry-meta">
                          {[entry.author, entry.year, entry.title]
                            .filter(Boolean)
                            .join(" · ")}
                        </span>
                      </li>
                    ))}
                  </ul>
                )}
              </div>
            ) : null}
          </div>
        ) : null}

        <div className="form-grid">
          <Select
            label={t("convertTo")}
            value={toFormat}
            disabled={outputFormats.length === 0}
            onChange={(e) => setToFormat(e.currentTarget.value)}
            options={outputFormats.map((f) => ({ value: f, label: f }))}
            placeholder={t("convertToPlaceholder")}
          />
          <div className="field">
            <span className="field-label">{t("publishOutput")}</span>
            <div className="row-wrap">
              <span className="path cite-path">{output ?? t("commonChooseFile")}</span>
              <Button
                size="sm"
                onClick={() =>
                  pickSaveFile(undefined)
                    .then((p) => {
                      if (p) setOutput(p);
                    })
                    .catch(fail)
                }
              >
                {t("commonBrowse")}
              </Button>
            </div>
          </div>
        </div>

        <div className="row-wrap">
          <Button
            variant="primary"
            onClick={() => void startRender()}
            disabled={!canRender}
          >
            {running ? <Spinner /> : null} {t("convertRenderCitations")}
          </Button>
        </div>
        {error ? <p className="error-text">{error}</p> : null}
        {result ? (
          <dl className="kv">
            <dt>{t("convertOutput")}</dt>
            <dd className="path" dir="ltr">
              {result.output_path}
            </dd>
            <dt>{t("convertCitationsEngineNote")}</dt>
            <dd>
              {result.supported_by_engine
                ? result.engine_note
                : t("convertCitationsFallback")}
            </dd>
          </dl>
        ) : null}
      </div>

      <Modal
        open={plan !== null}
        title={t("citeConsentTitle")}
        onClose={() => setPlan(null)}
        footer={
          <>
            <Button onClick={() => setPlan(null)}>{t("commonCancel")}</Button>
            <Button variant="primary" onClick={confirmUpdate}>
              {t("citeConsentConfirm")}
            </Button>
          </>
        }
      >
        {plan ? (
          <div className="stack">
            {plan.to_fetch.length === 0 ? (
              <p>{t("citeConsentNothing")}</p>
            ) : (
              <>
                <p>{t("citeConsentBody")}</p>
                <ul className="cite-entry-list">
                  {plan.to_fetch.map((item) => (
                    <li key={item.key} className="cite-entry">
                      <code className="cite-key" dir="ltr">
                        {item.key}
                      </code>
                      <span className="cite-entry-meta" dir="ltr">
                        {item.service_host}
                      </span>
                    </li>
                  ))}
                </ul>
                <p>{t("citeConsentPrivacy")}</p>
                <p>
                  {t("citeConsentWrites")}{" "}
                  <span className="path" dir="ltr">
                    {plan.lockfile_path}
                  </span>
                </p>
              </>
            )}
            {plan.already_locked.length > 0 ? (
              <p className="muted">
                {t("citeConsentAlready")}: <bdi>{plan.already_locked.length}</bdi>
              </p>
            ) : null}
            <p className="muted">{t("citeConsentScope")}</p>
          </div>
        ) : null}
      </Modal>
    </section>
  );
}
