import { useEffect, useState } from "react";
import {
  api,
  errMessage,
  pollJob,
  type Job,
  type OcrDiagnostics,
  type OcrJobResult,
} from "../api";
import { useApp } from "../app-context";
import { pickFile } from "../dialog";
import { useI18n } from "../i18n";
import { Button } from "../components/Button";
import { EmptyState } from "../components/EmptyState";
import { FileRow } from "../components/FileRow";
import { Input } from "../components/Input";
import { Spinner } from "../components/Spinner";
import { StatusPill } from "../components/StatusPill";
import { IconCopy } from "../components/icons";

export function Ocr() {
  const { pushToast, setActiveJobs } = useApp();
  const { t } = useI18n();

  const [diag, setDiag] = useState<OcrDiagnostics | null>(null);
  const [diagLoading, setDiagLoading] = useState(true);
  const [diagError, setDiagError] = useState<string | null>(null);

  const [imagePath, setImagePath] = useState<string | null>(null);
  const [language, setLanguage] = useState("eng");
  const [running, setRunning] = useState(false);
  const [job, setJob] = useState<Job | null>(null);
  const [result, setResult] = useState<OcrJobResult | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const d = await api.ocrDiagnostics();
        if (!cancelled) setDiag(d);
      } catch (err) {
        if (!cancelled) setDiagError(errMessage(err));
      } finally {
        if (!cancelled) setDiagLoading(false);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    setActiveJobs(running ? 1 : 0);
    return () => setActiveJobs(0);
  }, [running, setActiveJobs]);

  const pickImage = async () => {
    try {
      const picked = await pickFile([
        {
          name: "Images",
          extensions: ["png", "jpg", "jpeg", "webp", "gif", "bmp", "tif", "tiff"],
        },
      ]);
      if (picked) {
        setImagePath(picked);
        setResult(null);
        setJob(null);
        setError(null);
      }
    } catch (err) {
      setError(errMessage(err));
    }
  };

  const runOcr = async () => {
    if (!imagePath || !language.trim()) return;
    setRunning(true);
    setError(null);
    setResult(null);
    setJob(null);
    try {
      const submitted = await api.ocrImage({
        image_path: imagePath,
        language: language.trim(),
      });
      const done = await pollJob(submitted.id, { onUpdate: setJob });
      setJob(done);
      if (done.status === "succeeded") {
        try {
          const parsed = JSON.parse(done.result_json ?? "{}") as Partial<OcrJobResult>;
          setResult({
            text: typeof parsed.text === "string" ? parsed.text : "",
            chars: typeof parsed.chars === "number" ? parsed.chars : 0,
            truncated: parsed.truncated === true,
          });
        } catch {
          setResult({ text: "", chars: 0, truncated: false });
        }
      } else {
        setError(done.error ?? t("ocrJobFailed"));
      }
    } catch (err) {
      setError(errMessage(err));
    } finally {
      setRunning(false);
    }
  };

  const copyText = async () => {
    if (!result) return;
    try {
      await navigator.clipboard.writeText(result.text);
      pushToast(t("toastCopied"), "success");
    } catch {
      pushToast(t("toastCopyFailed"), "error");
    }
  };

  const canRun = !!imagePath && language.trim() !== "" && !!diag?.available && !running;

  return (
    <div className="page">
      <div className="page-header">
        <h1>{t("ocrTitle")}</h1>
        <p>{t("ocrSubtitle")}</p>
      </div>

      <section className="card">
        <h2 className="card-title">{t("ocrDiagnostics")}</h2>
        {diagLoading ? (
          <div style={{ padding: 16, display: "flex", justifyContent: "center" }}>
            <Spinner />
          </div>
        ) : diagError ? (
          <p className="error-text" style={{ marginTop: 8 }}>{diagError}</p>
        ) : diag ? (
          <>
            <div style={{ marginTop: 8 }}>
              {diag.available ? (
                <span className="pill pill-success">{t("ocrAvailable")}</span>
              ) : (
                <span className="pill pill-warning">{t("statusUnavailable")}</span>
              )}
            </div>
            {!diag.available ? (
              <div className="banner banner-error" role="alert" style={{ marginTop: 12 }}>
                <div className="banner-body">
                  <div className="banner-title">{t("ocrNotAvailable")}</div>
                  <p>{diag.reason}</p>
                </div>
              </div>
            ) : null}
            <dl className="kv" style={{ marginTop: 12 }}>
              <dt>{t("ocrEngine")}</dt>
              <dd>{diag.engine ?? t("commonUnknown")}</dd>
              <dt>{t("ocrVersion")}</dt>
              <dd>{diag.version ?? t("commonUnknown")}</dd>
              <dt>{t("ocrLanguages")}</dt>
              <dd>
                {diag.languages.length > 0 ? diag.languages.join(", ") : t("ocrLanguagesNone")}
              </dd>
              <dt>{t("ocrPdftotext")}</dt>
              <dd>{diag.pdftotext_available ? t("commonYes") : t("commonNo")}</dd>
            </dl>
            <p className="card-sub" style={{ marginTop: 8 }}>{t("ocrPdftotextHint")}</p>
          </>
        ) : null}
      </section>

      <section className="card">
        <h2 className="card-title">{t("ocrRun")}</h2>
        <div className="row-wrap" style={{ marginTop: 12 }}>
          <Button variant="primary" onClick={() => void pickImage()} disabled={running}>
            {t("commonChooseFile")}
          </Button>
          {imagePath ? (
            <Button
              variant="primary"
              onClick={() => void runOcr()}
              disabled={!canRun}
              reason={!diag?.available ? t("ocrNotAvailable") : !imagePath ? t("ocrRunHint") : undefined}
            >
              {running ? <Spinner /> : null} {t("ocrRunButton")}
            </Button>
          ) : null}
        </div>
        {imagePath ? <FileRow path={imagePath} /> : null}
        <div style={{ marginTop: 12, maxWidth: 320 }}>
          <Input
            label={t("ocrLanguage")}
            hint={t("ocrLanguageHint")}
            value={language}
            onChange={(e) => setLanguage(e.currentTarget.value)}
            disabled={running}
          />
        </div>
        {!imagePath ? (
          <p className="muted" style={{ fontSize: 13, marginTop: 12 }}>{t("ocrRunHint")}</p>
        ) : null}
        {error ? <p className="error-text" style={{ marginTop: 12 }}>{error}</p> : null}
        {job ? (
          <div className="row-wrap" style={{ marginTop: 12 }}>
            <StatusPill status={job.status} />
            {job.error ? <span className="error-text">{job.error}</span> : null}
          </div>
        ) : null}
        {job?.log ? (
          <pre className="mono-block" style={{ marginTop: 12 }}>{job.log}</pre>
        ) : null}
      </section>

      <section className="card">
        <div className="row-wrap" style={{ justifyContent: "space-between" }}>
          <h2 className="card-title">{t("ocrResult")}</h2>
          {result && result.text ? (
            <Button size="sm" onClick={() => void copyText()}>
              <IconCopy /> {t("ocrCopyText")}
            </Button>
          ) : null}
        </div>
        {!result ? (
          <div style={{ marginTop: 8 }}>
            <EmptyState title={t("ocrResult")} hint={t("ocrRunHint")} />
          </div>
        ) : result.text === "" ? (
          <p className="muted" style={{ fontSize: 13, marginTop: 8 }}>{t("ocrResultEmpty")}</p>
        ) : (
          <>
            <p className="muted" style={{ fontSize: 12, marginTop: 8 }}>
              {result.chars} {t("ocrChars")}
              {result.truncated ? ` · ${t("ocrTruncated")}` : ""}
            </p>
            <pre className="mono-block" style={{ marginTop: 8, whiteSpace: "pre-wrap" }}>
              {result.text}
            </pre>
          </>
        )}
      </section>
    </div>
  );
}
