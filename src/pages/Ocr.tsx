import { useEffect, useState } from "react";
import {
  api,
  errMessage,
  jobErrorMessage,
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
import {
  OcrLanguageSelect,
  defaultOcrLanguage,
} from "../components/OcrLanguageSelect";
import { Spinner } from "../components/Spinner";
import { StatusPill } from "../components/StatusPill";
import { IconCopy } from "../components/icons";
import { openUrl } from "@tauri-apps/plugin-opener";

const TESSERACT_INSTALLER_URL = "https://github.com/UB-Mannheim/tesseract/wiki";
const WINGET_COMMAND = "winget install -e --id UB-Mannheim.TesseractOCR";

export function Ocr() {
  const { pushToast, setActiveJobs, navigate } = useApp();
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

  const loadDiag = async () => {
    setDiagLoading(true);
    setDiagError(null);
    try {
      const d = await api.ocrDiagnostics();
      setDiag(d);
      setLanguage((prev) =>
        prev && prev.split("+").every((part) => d.languages.includes(part))
          ? prev
          : defaultOcrLanguage(d),
      );
    } catch (err) {
      setDiagError(errMessage(err));
    } finally {
      setDiagLoading(false);
    }
  };

  useEffect(() => {
    void loadDiag();
    // eslint-disable-next-line react-hooks/exhaustive-deps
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
        setError(done.error ? jobErrorMessage(done.error) : t("ocrJobFailed"));
      }
    } catch (err) {
      setError(errMessage(err));
    } finally {
      setRunning(false);
    }
  };

  const copyText = async (text?: string) => {
    const value = text ?? result?.text;
    if (!value) return;
    try {
      await navigator.clipboard.writeText(value);
      pushToast(t("toastCopied"), "success");
    } catch {
      pushToast(t("toastCopyFailed"), "error");
    }
  };

  const canRun = !!imagePath && language.trim() !== "" && !!diag?.available && !running;

  const installed = diag?.languages ?? [];
  const arabicMissing = !!diag?.available && !installed.includes("ara");

  return (
    <div className="page">
      <div className="page-header">
        <h1>{t("ocrTitle")}</h1>
        <p>{t("ocrSubtitle")}</p>
      </div>

      <section className="card">
        <div className="row-wrap" style={{ justifyContent: "space-between" }}>
          <h2 className="card-title">{t("ocrDiagnostics")}</h2>
          <Button size="sm" onClick={() => void loadDiag()} disabled={diagLoading}>
            {t("ocrRecheck")}
          </Button>
        </div>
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
              {diag.path ? (
                <>
                  <dt>{t("ocrEnginePath")}</dt>
                  <dd>{diag.path}</dd>
                </>
              ) : null}
              <dt>{t("ocrPdftotext")}</dt>
              <dd>{diag.pdftotext_available ? t("commonYes") : t("commonNo")}</dd>
            </dl>
            <p className="card-sub" style={{ marginTop: 8 }}>{t("ocrPdftotextHint")}</p>
            {!diag.available ? (
              <div style={{ marginTop: 16 }}>
                <h3 className="card-title">{t("ocrSetupTitle")}</h3>
                <p className="card-sub" style={{ marginTop: 8 }}>{t("ocrSetupIntro")}</p>
                <p className="card-sub" style={{ marginTop: 12 }}>{t("ocrSetupWinget")}</p>
                <div className="row-wrap" style={{ marginTop: 8, alignItems: "center" }}>
                  <code dir="ltr">{WINGET_COMMAND}</code>
                  <Button size="sm" onClick={() => void copyText(WINGET_COMMAND)}>
                    <IconCopy /> {t("ocrCopyCommand")}
                  </Button>
                </div>
                <p className="card-sub" style={{ marginTop: 12 }}>{t("ocrSetupInstaller")}</p>
                <div className="row-wrap" style={{ marginTop: 8 }}>
                  <Button
                    size="sm"
                    onClick={() =>
                      void openUrl(TESSERACT_INSTALLER_URL).catch((err: unknown) =>
                        pushToast(errMessage(err), "error"),
                      )
                    }
                  >
                    {t("ocrOpenInstaller")}
                  </Button>
                </div>
                <p className="card-sub" style={{ marginTop: 12 }}>{t("ocrSetupRecheckHint")}</p>
              </div>
            ) : null}
            {arabicMissing ? (
              <div className="banner" role="note" style={{ marginTop: 12 }}>
                <div className="banner-body">
                  <p>{t("ocrArabicMissing")}</p>
                </div>
              </div>
            ) : null}
          </>
        ) : null}
      </section>

      <section className="card">
        <h2 className="card-title">{t("ocrRun")}</h2>
        <div className="row-wrap" style={{ marginTop: 12 }}>
          <Button
            variant="primary"
            onClick={() => void pickImage()}
            disabled={running || !diag?.available}
            reason={!diag?.available ? t("ocrNotAvailable") : undefined}
          >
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
          <OcrLanguageSelect
            diag={diag}
            value={language}
            onChange={setLanguage}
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
            {job.error ? <span className="error-text">{jobErrorMessage(job.error)}</span> : null}
          </div>
        ) : null}
        {job?.log ? (
          <pre className="mono-block" style={{ marginTop: 12 }}>{job.log}</pre>
        ) : null}
      </section>

      <section className="card">
        <h2 className="card-title">{t("ocrPdfTitle")}</h2>
        <p className="card-sub" style={{ marginTop: 8 }}>{t("ocrPdfHint")}</p>
        <div className="row-wrap" style={{ marginTop: 12 }}>
          <Button onClick={() => navigate("extract")}>{t("ocrPdfOpenExtract")}</Button>
          <Button onClick={() => navigate("reader")}>{t("navReader")}</Button>
        </div>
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
