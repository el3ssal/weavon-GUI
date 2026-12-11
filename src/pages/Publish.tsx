import { useEffect, useState } from "react";
import {
  api,
  basename,
  errMessage,
  jobErrorMessage,
  guessFormatFromPath,
  pollJob,
  type Job,
  type LlmsTxtResult,
  type PrintPreview,
  type PublishTarget,
} from "../api";
import { useApp } from "../app-context";
import { pickFile, pickSaveFile } from "../dialog";
import { useI18n } from "../i18n";
import { Button } from "../components/Button";
import { EmptyState } from "../components/EmptyState";
import { FileRow } from "../components/FileRow";
import { Select } from "../components/Select";
import { Spinner } from "../components/Spinner";
import { StatusPill } from "../components/StatusPill";
import { IconExternal, IconFolder } from "../components/icons";

export function Publish() {
  const { pushToast, setActiveJobs } = useApp();
  const { t } = useI18n();

  const [targets, setTargets] = useState<PublishTarget[]>([]);
  const [targetsLoading, setTargetsLoading] = useState(true);
  const [targetsError, setTargetsError] = useState<string | null>(null);

  const [inputPath, setInputPath] = useState<string | null>(null);
  const [targetId, setTargetId] = useState("");
  const [outputPath, setOutputPath] = useState<string | null>(null);
  const [exportRunning, setExportRunning] = useState(false);
  const [exportJob, setExportJob] = useState<Job | null>(null);
  const [exportError, setExportError] = useState<string | null>(null);

  const [printHtml, setPrintHtml] = useState<PrintPreview | null>(null);
  const [printRunning, setPrintRunning] = useState(false);
  const [printError, setPrintError] = useState<string | null>(null);

  const [llmsResult, setLlmsResult] = useState<LlmsTxtResult | null>(null);
  const [llmsRunning, setLlmsRunning] = useState(false);
  const [llmsError, setLlmsError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const list = await api.publishListTargets();
        if (!cancelled) {
          setTargets(list);
          if (list.length > 0) setTargetId(list[0].id);
        }
      } catch (err) {
        if (!cancelled) setTargetsError(errMessage(err));
      } finally {
        if (!cancelled) setTargetsLoading(false);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    setActiveJobs(exportRunning ? 1 : 0);
    return () => setActiveJobs(0);
  }, [exportRunning, setActiveJobs]);

  const pickInput = async () => {
    try {
      const picked = await pickFile();
      if (picked) {
        setInputPath(picked);
        setExportJob(null);
        setExportError(null);
        setPrintHtml(null);
        setPrintError(null);
      }
    } catch (err) {
      setExportError(errMessage(err));
    }
  };

  const runExport = async () => {
    if (!inputPath || !targetId) return;
    setExportRunning(true);
    setExportError(null);
    setExportJob(null);
    try {
      const job = await api.publishExport({
        input_path: inputPath,
        from_format: guessFormatFromPath(inputPath),
        target_id: targetId,
        output_path: outputPath,
      });
      const done = await pollJob(job.id, { onUpdate: setExportJob });
      setExportJob(done);
      if (done.status === "succeeded") pushToast(t("publishDone"), "success");
      else setExportError(done.error ? jobErrorMessage(done.error) : t("toastJobFailed"));
    } catch (err) {
      setExportError(errMessage(err));
    } finally {
      setExportRunning(false);
    }
  };

  const runPrintPreview = async () => {
    if (!inputPath) return;
    setPrintRunning(true);
    setPrintError(null);
    try {
      const preview = await api.printPreviewHtml(inputPath, guessFormatFromPath(inputPath));
      setPrintHtml(preview);
    } catch (err) {
      setPrintError(errMessage(err));
      setPrintHtml(null);
    } finally {
      setPrintRunning(false);
    }
  };

  const runLlms = async () => {
    try {
      const target = await pickSaveFile("llms.txt", [{ name: "Text", extensions: ["txt"] }]);
      if (!target) return;
      setLlmsRunning(true);
      setLlmsError(null);
      try {
        const result = await api.llmsTxtGenerate(target);
        setLlmsResult(result);
        pushToast(t("publishLlmsDone"), "success");
      } catch (err) {
        setLlmsError(errMessage(err));
      } finally {
        setLlmsRunning(false);
      }
    } catch (err) {
      setLlmsError(errMessage(err));
    }
  };

  const openOutput = async (job: Job) => {
    if (!job.output_path) return;
    try {
      await api.openFile(job.output_path);
    } catch (err) {
      pushToast(errMessage(err), "error");
    }
  };

  const revealOutput = async (job: Job) => {
    if (!job.output_path) return;
    try {
      await api.revealInFolder(job.output_path);
    } catch (err) {
      pushToast(errMessage(err), "error");
    }
  };

  const canExport = !!inputPath && targetId !== "" && !exportRunning;

  return (
    <div className="page">
      <div className="page-header">
        <h1>{t("publishTitle")}</h1>
        <p>{t("publishSubtitle")}</p>
      </div>

      <section className="card">
        <h2 className="card-title">{t("publishTargets")}</h2>
        {targetsLoading ? (
          <div style={{ padding: 16, display: "flex", justifyContent: "center" }}>
            <Spinner />
          </div>
        ) : targetsError ? (
          <p className="error-text" style={{ marginTop: 8 }}>{targetsError}</p>
        ) : targets.length === 0 ? (
          <p className="muted" style={{ fontSize: 13, marginTop: 8 }}>
            {t("publishTargetsEmpty")}
          </p>
        ) : (
          <div className="stack" style={{ marginTop: 10 }}>
            {targets.map((target) => (
              <div key={target.id} className="file-row">
                <div className="file-row-main">
                  <div className="file-row-name">{target.label}</div>
                  <div className="file-row-meta" dir="ltr">
                    {target.id} · {target.format}
                  </div>
                </div>
                <div className="file-row-actions">
                  {target.engine_supported ? (
                    <span className="pill pill-success">{t("statusAvailable")}</span>
                  ) : (
                    <span className="pill pill-warning">{t("publishTargetUnsupported")}</span>
                  )}
                </div>
              </div>
            ))}
          </div>
        )}
      </section>

      <section className="card">
        <h2 className="card-title">{t("publishExport")}</h2>
        <div className="row-wrap" style={{ marginTop: 12 }}>
          <Button variant="primary" onClick={() => void pickInput()} disabled={exportRunning}>
            {t("commonChooseFile")}
          </Button>
        </div>
        {inputPath ? <FileRow path={inputPath} /> : null}
        <div className="form-grid" style={{ marginTop: 12 }}>
          <Select
            label={t("publishTarget")}
            value={targetId}
            disabled={targets.length === 0 || exportRunning}
            onChange={(e) => setTargetId(e.currentTarget.value)}
            options={targets.map((target) => ({
              value: target.id,
              label: `${target.label} (${target.format})${target.engine_supported ? "" : " — " + t("publishTargetUnsupported")}`,
            }))}
          />
          <div className="field">
            <span className="field-label">{t("publishOutput")}</span>
            <div className="row-wrap">
              <span
                className="path"
                style={{ flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}
              >
                {outputPath ?? t("publishOutputHint")}
              </span>
              <Button
                size="sm"
                onClick={() => {
                  pickSaveFile(undefined)
                    .then((p) => {
                      if (p) setOutputPath(p);
                    })
                    .catch((err: unknown) => pushToast(errMessage(err), "error"));
                }}
              >
                {t("commonBrowse")}
              </Button>
              {outputPath ? (
                <Button size="sm" variant="ghost" onClick={() => setOutputPath(null)}>
                  {t("commonRemove")}
                </Button>
              ) : null}
            </div>
          </div>
        </div>
        <div className="row-wrap" style={{ marginTop: 12 }}>
          <Button
            variant="primary"
            onClick={() => void runExport()}
            disabled={!canExport}
            reason={!inputPath || !targetId ? t("publishRunHint") : undefined}
          >
            {exportRunning ? <Spinner /> : null} {t("publishRun")}
          </Button>
        </div>
        {exportError ? <p className="error-text" style={{ marginTop: 8 }}>{exportError}</p> : null}
        {exportJob ? (
          <div style={{ marginTop: 12 }}>
            <div className="row-wrap">
              <StatusPill status={exportJob.status} />
              {exportJob.error ? (
                <span className="error-text">{jobErrorMessage(exportJob.error)}</span>
              ) : null}
              {exportJob.output_path && exportJob.status === "succeeded" ? (
                <>
                  <Button size="sm" onClick={() => void openOutput(exportJob)}>
                    <IconExternal size={14} /> {t("convertOpenOutput")}
                  </Button>
                  <Button size="sm" onClick={() => void revealOutput(exportJob)}>
                    <IconFolder size={14} /> {t("commonReveal")}
                  </Button>
                </>
              ) : null}
            </div>
            <pre className="mono-block" style={{ marginTop: 8 }}>
              {exportJob.log || "—"}
            </pre>
          </div>
        ) : null}
      </section>

      <section className="card">
        <h2 className="card-title">{t("publishPrintPreview")}</h2>
        <p className="card-sub" style={{ marginTop: 4 }}>{t("publishPrintPreviewHint")}</p>
        <div className="row-wrap" style={{ marginTop: 12 }}>
          <Button onClick={() => void runPrintPreview()} disabled={!inputPath || printRunning}>
            {printRunning ? <Spinner /> : null} {t("publishPrintRun")}
          </Button>
        </div>
        {printError ? <p className="error-text" style={{ marginTop: 8 }}>{printError}</p> : null}
        {printHtml ? (
          <div className="reader-doc" style={{ marginTop: 12, height: 480 }}>
            <iframe title={basename(printHtml.source_path)} sandbox="" srcDoc={printHtml.html} />
          </div>
        ) : (
          <div style={{ marginTop: 8 }}>
            <EmptyState
              title={t("publishPrintEmpty")}
              hint={inputPath ? t("publishPrintUnavailable") : t("publishRunHint")}
            />
          </div>
        )}
      </section>

      <section className="card">
        <h2 className="card-title">{t("publishLlms")}</h2>
        <p className="card-sub" style={{ marginTop: 4 }}>{t("publishLlmsHint")}</p>
        <div className="row-wrap" style={{ marginTop: 12 }}>
          <Button onClick={() => void runLlms()} disabled={llmsRunning}>
            {llmsRunning ? <Spinner /> : null} {t("publishLlmsRun")}
          </Button>
        </div>
        {llmsError ? <p className="error-text" style={{ marginTop: 8 }}>{llmsError}</p> : null}
        {llmsResult ? (
          <dl className="kv" style={{ marginTop: 12 }}>
            <dt>{t("publishOutput")}</dt>
            <dd className="path" dir="ltr">{llmsResult.output_path}</dd>
            <dt>{t("publishLlmsEntries")}</dt>
            <dd>{llmsResult.entries}</dd>
          </dl>
        ) : null}
      </section>
    </div>
  );
}
