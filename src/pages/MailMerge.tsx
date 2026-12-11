import { useEffect, useMemo, useState } from "react";
import {
  api,
  errMessage,
  fileExtension,
  isTerminalJob,
  jobErrorMessage,
  pollJob,
  type Job,
  type MailMergeRequest,
  type MailMergeResult,
} from "../api";
import { useApp } from "../app-context";
import { duplicateValues } from "../paths";
import { pickFile, pickFolder } from "../dialog";
import { useI18n } from "../i18n";
import { Button } from "../components/Button";
import { EmptyState } from "../components/EmptyState";
import { FileRow } from "../components/FileRow";
import { Checkbox, Input } from "../components/Input";
import { Select } from "../components/Select";
import { Spinner } from "../components/Spinner";
import { StatusPill } from "../components/StatusPill";
import { IconFolder } from "../components/icons";

const DATA_EXTENSIONS = ["csv", "tsv", "json", "yaml", "yml", "xlsx"];
const FALLBACK_FORMATS = [
  "pdf",
  "docx",
  "html",
  "markdown",
  "odt",
  "epub",
  "latex",
  "plain",
  "rtf",
  "pptx",
];
const FROM_FORMATS = [
  "markdown",
  "commonmark",
  "gfm",
  "html",
  "plain",
  "latex",
  "rst",
  "org",
  "asciidoc",
  "typst",
  "djot",
  "textile",
];
/** Planned/written files listed before the "+N more" line. */
const FILE_LIST_CAP = 200;

/**
 * Mail merge (item 9): engine `merge` — one template rendered once
 * per data row (CSV/TSV/JSON/YAML/XLSX) into many documents.
 * Distinct from the Editor's document merge, which joins files
 * into one. The flow is preview-first by design: a dry run lists
 * the planned files and row errors and writes nothing; generation
 * (a background job) unlocks only for exactly the previewed setup,
 * because the engine overwrites same-named outputs without asking.
 * Everything runs sandboxed and offline on this device.
 */
export function MailMerge() {
  const { pushToast, pendingDrop, consumeDrop, capabilities, setActiveJobs } =
    useApp();
  const { t } = useI18n();

  const [templatePath, setTemplatePath] = useState<string | null>(null);
  const [dataPath, setDataPath] = useState<string | null>(null);
  const [outputDir, setOutputDir] = useState<string | null>(null);
  const [filenamePattern, setFilenamePattern] = useState("");
  const [fromFormat, setFromFormat] = useState("");
  const [toFormat, setToFormat] = useState("pdf");
  const [dataFormat, setDataFormat] = useState("");
  const [sheet, setSheet] = useState("");
  const [range, setRange] = useState("");
  const [standalone, setStandalone] = useState(false);
  const [strict, setStrict] = useState(true);
  const [layoutPath, setLayoutPath] = useState<string | null>(null);
  const [cssPath, setCssPath] = useState<string | null>(null);
  const [pdfPreset, setPdfPreset] = useState("letter");
  const [pdfStandard, setPdfStandard] = useState("");

  const [previewing, setPreviewing] = useState(false);
  const [preview, setPreview] = useState<MailMergeResult | null>(null);
  /** Fingerprint of the request the current preview belongs to. */
  const [previewFingerprint, setPreviewFingerprint] = useState<string | null>(
    null,
  );
  const [job, setJob] = useState<Job | null>(null);
  const [result, setResult] = useState<MailMergeResult | null>(null);
  const [error, setError] = useState<string | null>(null);

  const running = job !== null && !isTerminalJob(job);
  const busy = previewing || running;

  useEffect(() => {
    setActiveJobs(running ? 1 : 0);
  }, [running, setActiveJobs]);

  // Files dropped on this page: a data file lands in Data, anything
  // else in Template (the two slots a drop can sensibly fill).
  useEffect(() => {
    const dropped = consumeDrop("mail-merge");
    if (!dropped) return;
    for (const path of dropped.slice(0, 2)) {
      if (DATA_EXTENSIONS.includes(fileExtension(path))) {
        setDataPath(path);
      } else {
        setTemplatePath(path);
      }
    }
    setError(null);
  }, [pendingDrop, consumeDrop]);

  const effectiveDataFormat =
    dataFormat || (dataPath ? fileExtension(dataPath) : "");
  const isXlsx = effectiveDataFormat === "xlsx";
  const isPdf = toFormat === "pdf";
  const ready = Boolean(templatePath && dataPath && outputDir);

  const request = useMemo<MailMergeRequest | null>(() => {
    if (!templatePath || !dataPath || !outputDir) return null;
    return {
      template_path: templatePath,
      data_path: dataPath,
      output_dir: outputDir,
      filename_pattern: filenamePattern.trim() || null,
      from_format: fromFormat || null,
      to_format: toFormat,
      data_format: dataFormat || null,
      sheet: isXlsx ? sheet.trim() || null : null,
      range: isXlsx ? range.trim() || null : null,
      standalone,
      strict,
      layout_template_path: layoutPath,
      css_path: cssPath,
      pdf_preset: isPdf ? pdfPreset || null : null,
      pdf_standard: isPdf ? pdfStandard || null : null,
    };
  }, [
    templatePath,
    dataPath,
    outputDir,
    filenamePattern,
    fromFormat,
    toFormat,
    dataFormat,
    isXlsx,
    sheet,
    range,
    standalone,
    strict,
    layoutPath,
    cssPath,
    isPdf,
    pdfPreset,
    pdfStandard,
  ]);

  const fingerprint = request ? JSON.stringify(request) : null;
  const previewCurrent =
    preview !== null && fingerprint !== null && fingerprint === previewFingerprint;
  const previewStale = preview !== null && !previewCurrent;

  const outputFormats = useMemo(() => {
    const formats = capabilities?.output_formats?.length
      ? capabilities.output_formats
      : FALLBACK_FORMATS;
    return formats.includes(toFormat) ? formats : [toFormat, ...formats];
  }, [capabilities, toFormat]);

  const choose = async (
    apply: (path: string) => void,
    filters?: { name: string; extensions: string[] }[],
  ) => {
    try {
      const picked = await pickFile(filters);
      if (picked) {
        apply(picked);
        setError(null);
      }
    } catch (err) {
      setError(errMessage(err));
    }
  };

  const chooseOutputDir = async () => {
    try {
      const picked = await pickFolder();
      if (picked) {
        setOutputDir(picked);
        setError(null);
      }
    } catch (err) {
      setError(errMessage(err));
    }
  };

  const runPreview = async () => {
    if (!request || busy) return;
    setPreviewing(true);
    setError(null);
    setResult(null);
    try {
      const report = await api.previewMailMerge(request);
      setPreview(report);
      setPreviewFingerprint(JSON.stringify(request));
    } catch (err) {
      setPreview(null);
      setPreviewFingerprint(null);
      setError(errMessage(err));
    } finally {
      setPreviewing(false);
    }
  };

  /* Duplicate planned names would overwrite each other in one run. */
  const duplicateOutputs = preview
    ? duplicateValues(preview.files.map((f) => f.relative))
    : [];

  const runGenerate = async () => {
    if (!request || !previewCurrent || busy || duplicateOutputs.length > 0) return;
    setError(null);
    setResult(null);
    try {
      /* Bind generation to the previewed file contents: the backend
       * refuses if template/data/layout/css changed since (FE-6). */
      const submitted = await api.submitMailMerge({
        ...request,
        preview_fingerprint: preview?.input_fingerprint ?? null,
      });
      setJob(submitted);
      const done = await pollJob(submitted.id, { onUpdate: setJob });
      if (done.result_json) {
        try {
          setResult(JSON.parse(done.result_json) as MailMergeResult);
        } catch {
          // A corrupt result_json never hides the job outcome below.
        }
      }
      if (done.status === "succeeded") {
        pushToast(t("mailMergeDone"), "success");
      } else if (done.status === "cancelled") {
        pushToast(t("mailMergeCancelled"), "info");
      } else if (done.status === "failed") {
        pushToast(t("mailMergePartial"), "error");
        if (done.error) setError(jobErrorMessage(done.error));
      }
    } catch (err) {
      setError(errMessage(err));
    }
  };

  const cancel = async () => {
    if (!job) return;
    try {
      const cancelled = await api.cancelJob(job.id);
      if (!cancelled) pushToast(t("toastJobFailed"), "error");
    } catch (err) {
      pushToast(errMessage(err), "error");
    }
  };

  const openFolder = async () => {
    if (!outputDir) return;
    try {
      await api.revealInFolder(outputDir);
    } catch (err) {
      pushToast(errMessage(err), "error");
    }
  };

  const report = result ?? preview;
  const reportIsPreview = result === null && preview !== null;

  return (
    <div className="page page-wide">
      <div className="page-header">
        <h1>{t("mailMergeTitle")}</h1>
        <p>{t("mailMergeSubtitle")}</p>
      </div>

      <section className="card">
        <h2 className="card-title">
          <span dir="ltr">1.</span> {t("mailMergeTemplate")} + {t("mailMergeData")}
        </h2>
        <div
          style={{
            display: "grid",
            gridTemplateColumns: "repeat(auto-fit, minmax(280px, 1fr))",
            gap: 16,
            marginTop: 12,
          }}
        >
          <div>
            <p className="card-sub">{t("mailMergeTemplateHint")}</p>
            <div className="row-wrap" style={{ marginTop: 8 }}>
              <Button
                onClick={() => void choose(setTemplatePath)}
                disabled={busy}
              >
                {t("mailMergeChooseTemplate")}
              </Button>
            </div>
            {templatePath ? <FileRow path={templatePath} /> : null}
          </div>
          <div>
            <p className="card-sub">{t("mailMergeDataHint")}</p>
            <div className="row-wrap" style={{ marginTop: 8 }}>
              <Button
                onClick={() =>
                  void choose(setDataPath, [
                    { name: "Data", extensions: DATA_EXTENSIONS },
                    { name: t("commonAllFiles"), extensions: ["*"] },
                  ])
                }
                disabled={busy}
              >
                {t("mailMergeChooseData")}
              </Button>
            </div>
            {dataPath ? <FileRow path={dataPath} /> : null}
          </div>
        </div>

        <div
          style={{
            display: "grid",
            gridTemplateColumns: "repeat(auto-fit, minmax(220px, 1fr))",
            gap: 16,
            marginTop: 16,
          }}
        >
          <Select
            label={t("mailMergeFromFormat")}
            value={fromFormat}
            options={[
              { value: "", label: t("mailMergeFromAuto") },
              ...FROM_FORMATS.map((f) => ({ value: f, label: f })),
            ]}
            onChange={(e) => setFromFormat(e.currentTarget.value)}
            disabled={busy}
          />
          <Select
            label={t("mailMergeDataFormat")}
            value={dataFormat}
            options={[
              { value: "", label: t("mailMergeDataFormatAuto") },
              ...DATA_EXTENSIONS.map((f) => ({
                value: f,
                label: f.toUpperCase(),
              })),
            ]}
            onChange={(e) => setDataFormat(e.currentTarget.value)}
            disabled={busy}
          />
          <Input
            label={t("mailMergeSheet")}
            hint={t("mailMergeSheetHint")}
            value={sheet}
            placeholder="Sheet1"
            dir="ltr"
            onChange={(e) => setSheet(e.currentTarget.value)}
            disabled={busy || !isXlsx}
          />
          <Input
            label={t("mailMergeRange")}
            hint={t("mailMergeRangeHint")}
            value={range}
            placeholder="A1:D50"
            dir="ltr"
            onChange={(e) => setRange(e.currentTarget.value)}
            disabled={busy || !isXlsx}
          />
        </div>
      </section>

      <section className="card">
        <h2 className="card-title">
          <span dir="ltr">2.</span> {t("mailMergeOutputDir")}
        </h2>
        <p className="card-sub" style={{ marginTop: 4 }}>
          {t("mailMergeOutputHint")}
        </p>
        <div className="row-wrap" style={{ marginTop: 12 }}>
          <Button onClick={() => void chooseOutputDir()} disabled={busy}>
            {t("commonChooseFolder")}
          </Button>
          {outputDir ? (
            <Button onClick={() => void openFolder()} disabled={busy}>
              <IconFolder /> {t("mailMergeOpenFolder")}
            </Button>
          ) : null}
        </div>
        {outputDir ? (
          <dl className="kv" style={{ marginTop: 12 }}>
            <dt>{t("mailMergeOutputDir")}</dt>
            <dd className="path" dir="ltr">
              {outputDir}
            </dd>
          </dl>
        ) : null}

        <div
          style={{
            display: "grid",
            gridTemplateColumns: "repeat(auto-fit, minmax(240px, 1fr))",
            gap: 16,
            marginTop: 16,
          }}
        >
          <Select
            label={t("mailMergeToFormat")}
            value={toFormat}
            options={outputFormats.map((f) => ({ value: f, label: f }))}
            onChange={(e) => setToFormat(e.currentTarget.value)}
            disabled={busy}
          />
          <Input
            label={t("mailMergeFilename")}
            hint={t("mailMergeFilenameHint")}
            value={filenamePattern}
            placeholder={"{{name | slug}}-{{@index}}.pdf"}
            dir="ltr"
            onChange={(e) => setFilenamePattern(e.currentTarget.value)}
            disabled={busy}
          />
          {isPdf ? (
            <>
              <Select
                label={t("convertPdfPreset")}
                hint={t("convertPdfPresetHint")}
                value={pdfPreset}
                options={[
                  { value: "", label: t("convertDefaultOption") },
                  ...["article", "report", "book", "letter", "resume", "slides"].map(
                    (p) => ({ value: p, label: p }),
                  ),
                ]}
                onChange={(e) => setPdfPreset(e.currentTarget.value)}
                disabled={busy}
              />
              <Select
                label={t("convertPdfStandard")}
                hint={t("convertPdfStandardHint")}
                value={pdfStandard}
                options={[
                  { value: "", label: t("convertDefaultOption") },
                  ...["a-2b", "a-2u", "ua-1"].map((s) => ({
                    value: s,
                    label: s,
                  })),
                ]}
                onChange={(e) => setPdfStandard(e.currentTarget.value)}
                disabled={busy}
              />
            </>
          ) : null}
          <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
            <Checkbox
              label={t("mailMergeStrict")}
              hint={t("mailMergeStrictHint")}
              checked={strict}
              onChange={setStrict}
              disabled={busy}
            />
            <Checkbox
              label={t("mailMergeStandalone")}
              hint={t("mailMergeStandaloneHint")}
              checked={standalone}
              onChange={setStandalone}
              disabled={busy}
            />
          </div>
        </div>

        {isPdf ? (
          <div className="banner" role="note" style={{ marginTop: 12 }}>
            <div className="banner-body">
              <p>{t("mailMergePdfFontNote")}</p>
            </div>
          </div>
        ) : null}

        <div
          style={{
            display: "grid",
            gridTemplateColumns: "repeat(auto-fit, minmax(280px, 1fr))",
            gap: 16,
            marginTop: 16,
          }}
        >
          <div>
            <h3 className="section-title">{t("mailMergeLayout")}</h3>
            <p className="card-sub" style={{ marginTop: 4 }}>
              {t("mailMergeLayoutHint")}
            </p>
            <div className="row-wrap" style={{ marginTop: 8 }}>
              <Button
                size="sm"
                onClick={() => void choose(setLayoutPath)}
                disabled={busy}
              >
                {t("mailMergeChooseLayout")}
              </Button>
              {layoutPath ? (
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => setLayoutPath(null)}
                  disabled={busy}
                >
                  {t("commonRemove")}
                </Button>
              ) : null}
            </div>
            {layoutPath ? <FileRow path={layoutPath} /> : null}
          </div>
          <div>
            <h3 className="section-title">{t("mailMergeCss")}</h3>
            <p className="card-sub" style={{ marginTop: 4 }}>
              {t("mailMergeCssHint")}
            </p>
            <div className="row-wrap" style={{ marginTop: 8 }}>
              <Button
                size="sm"
                onClick={() =>
                  void choose(setCssPath, [
                    { name: "CSS", extensions: ["css"] },
                  ])
                }
                disabled={busy}
              >
                {t("mailMergeChooseCss")}
              </Button>
              {cssPath ? (
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => setCssPath(null)}
                  disabled={busy}
                >
                  {t("commonRemove")}
                </Button>
              ) : null}
            </div>
            {cssPath ? <FileRow path={cssPath} /> : null}
          </div>
        </div>
        <p className="card-sub" style={{ marginTop: 16 }}>
          {t("mailMergeSandboxNote")}
        </p>
      </section>

      <section className="card" aria-live="polite">
        <h2 className="card-title">
          <span dir="ltr">3.</span> {t("mailMergeReport")}
        </h2>
        <p className="card-sub" style={{ marginTop: 4 }}>
          {t("mailMergePreviewHint")} {t("mailMergeRunHint")}
        </p>
        <div className="row-wrap" style={{ marginTop: 12 }}>
          <Button
            variant="primary"
            onClick={() => void runPreview()}
            disabled={!ready || busy}
            reason={!ready ? t("mailMergeNeedFiles") : undefined}
          >
            {previewing ? <Spinner /> : null}{" "}
            {previewing ? t("mailMergePreviewing") : t("mailMergePreview")}
          </Button>
          <Button
            variant="primary"
            onClick={() => void runGenerate()}
            disabled={!previewCurrent || busy || duplicateOutputs.length > 0}
            reason={
              duplicateOutputs.length > 0
                ? t("mailMergeDuplicateOutputs")
                : previewStale
                  ? t("mailMergePreviewStale")
                  : !preview
                    ? t("mailMergePreviewFirst")
                    : undefined
            }
          >
            {running ? <Spinner /> : null}{" "}
            {running ? t("mailMergeRunning") : t("mailMergeRun")}
          </Button>
          {running ? (
            <Button onClick={() => void cancel()}>{t("commonCancel")}</Button>
          ) : null}
          {job ? <StatusPill status={job.status} /> : null}
        </div>
        {!ready ? (
          <p className="card-sub" style={{ marginTop: 8 }}>
            {t("mailMergeNeedFiles")}
          </p>
        ) : previewStale ? (
          <div className="banner banner-warning" role="note" style={{ marginTop: 12 }}>
            <div className="banner-body">
              <p>{t("mailMergePreviewStale")}</p>
            </div>
          </div>
        ) : !preview && !result ? (
          <p className="card-sub" style={{ marginTop: 8 }}>
            {t("mailMergePreviewFirst")}
          </p>
        ) : null}
        {duplicateOutputs.length > 0 && reportIsPreview ? (
          <div className="banner banner-warning" role="alert" style={{ marginTop: 12 }}>
            <div className="banner-body">
              <p>{t("mailMergeDuplicateOutputs")}</p>
              <ul className="outline-list" style={{ marginTop: 6 }}>
                {duplicateOutputs.map((name) => (
                  <li key={name}>
                    <span className="path" dir="ltr">{name}</span>
                  </li>
                ))}
              </ul>
            </div>
          </div>
        ) : null}
        {error ? (
          <div className="banner banner-error" role="alert" style={{ marginTop: 12 }}>
            <div className="banner-body">
              <div className="banner-title">{t("commonError")}</div>
              <p>{error}</p>
            </div>
          </div>
        ) : null}

        {!report ? (
          <div style={{ marginTop: 12 }}>
            <EmptyState
              title={t("mailMergeNoReport")}
              hint={t("mailMergeNoReportHint")}
            />
          </div>
        ) : (
          <>
            <dl className="kv" style={{ marginTop: 12 }}>
              <dt>
                {t("mailMergeRendered")} / {t("mailMergeFailed")} /{" "}
                {t("mailMergeTotal")}
              </dt>
              <dd>
                <span dir="ltr">
                  {report.rendered} / {report.failed} / {report.total}
                </span>
              </dd>
              <dt>{t("mailMergeOutputDir")}</dt>
              <dd className="path" dir="ltr">
                {report.output_dir}
              </dd>
            </dl>
            {report.errors.length > 0 ? (
              <div style={{ marginTop: 12 }}>
                <h3 className="section-title">{t("mailMergeRowErrors")}</h3>
                <ul className="outline-list">
                  {report.errors.slice(0, FILE_LIST_CAP).map((e) => (
                    <li key={`err-${e.index}`}>
                      <span className="outline-item">
                        {t("mailMergeRow")}{" "}
                        <span dir="ltr">{e.index + 1}</span>:{" "}
                        <span dir="auto">{e.error}</span>
                      </span>
                    </li>
                  ))}
                </ul>
                {report.errors.length > FILE_LIST_CAP ? (
                  <p className="card-sub" style={{ marginTop: 4 }}>
                    <span dir="ltr">
                      +{report.errors.length - FILE_LIST_CAP}
                    </span>{" "}
                    {t("mailMergeMoreFiles")}
                  </p>
                ) : null}
              </div>
            ) : null}
            <div style={{ marginTop: 12 }}>
              <h3 className="section-title">
                {reportIsPreview
                  ? t("mailMergePlanned")
                  : t("mailMergeWritten")}
              </h3>
              <ul className="outline-list">
                {report.files.slice(0, FILE_LIST_CAP).map((f) => (
                  <li key={`file-${f.index}-${f.relative}`}>
                    <span className="outline-item">
                      <span dir="ltr">{f.index + 1}.</span>{" "}
                      <span className="path" dir="ltr">
                        {f.relative}
                      </span>{" "}
                      <span className="muted" dir="ltr">
                        {f.format} · {f.bytes}
                      </span>
                    </span>
                  </li>
                ))}
              </ul>
              {report.files.length > FILE_LIST_CAP ? (
                <p className="card-sub" style={{ marginTop: 4 }}>
                  <span dir="ltr">+{report.files.length - FILE_LIST_CAP}</span>{" "}
                  {t("mailMergeMoreFiles")}
                </p>
              ) : null}
            </div>
            {report.truncated_stdout || report.truncated_stderr ? (
              <p className="error-text" style={{ marginTop: 8 }}>
                {t("readerTruncated")}
              </p>
            ) : null}
          </>
        )}
      </section>
    </div>
  );
}
