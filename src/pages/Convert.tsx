import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  api,
  errMessage,
  fileExtension,
  isTerminalJob,
  pollJob,
  type Job,
  type PackageRepoJobResult,
  type Preset,
  type RenderCitationsResult,
} from "../api";
import { useApp } from "../app-context";
import { pickFile, pickFiles, pickFolder, pickSaveFile } from "../dialog";
import { useI18n } from "../i18n";
import { Button } from "../components/Button";
import { Checkbox, Input } from "../components/Input";
import { Modal } from "../components/Modal";
import { Select } from "../components/Select";
import { EmptyState } from "../components/EmptyState";
import { FileRow } from "../components/FileRow";
import { StatusPill } from "../components/StatusPill";
import { Spinner } from "../components/Spinner";
import { IconClose, IconExternal, IconFolder } from "../components/icons";

interface FileEntry {
  path: string;
  job?: Job;
  error?: string;
}

interface PresetOptions {
  standalone?: boolean;
  toc?: boolean;
  pdf_engine?: string | null;
  pdf_watermark?: string | null;
  pdf_page_numbers?: { style: string; start: number } | null;
  fail_if_warnings?: boolean;
}

const PAGE_NUMBER_STYLES = ["plain", "page", "arabic", "padded"] as const;
type PageNumberStyle = (typeof PAGE_NUMBER_STYLES)[number];

/** Preview text for a page-number style/start (mirrors the engine spec). */
function pageNumberPreview(style: PageNumberStyle, start: number): string {
  switch (style) {
    case "page":
      return `Page ${start}`;
    case "arabic":
      return `صفحة ${start}`;
    case "padded":
      return String(start).padStart(3, "0");
    default:
      return String(start);
  }
}

/** Arabic-script ranges: watermark text in these needs the engine's
 * Arabic font, otherwise the PDF shows ? (see the warning in the UI). */
const ARABIC_SCRIPT = /[\u0600-\u06FF\u0750-\u077F\u08A0-\u08FF\uFB50-\uFDFF\uFE70-\uFEFF]/;

export function Convert() {
  const {
    capabilities,
    capabilitiesError,
    reloadCapabilities,
    settings,
    pushToast,
    setActiveJobs,
    pendingDrop,
    consumeDrop,
    navigate,
    arabicFont,
    arabicFontError,
  } = useApp();
  const { t } = useI18n();

  const [files, setFiles] = useState<FileEntry[]>([]);
  const [fromFormat, setFromFormat] = useState("");
  const [toFormat, setToFormat] = useState("");
  const [outputDir, setOutputDir] = useState<string | null>(settings.default_output_dir);
  const [standalone, setStandalone] = useState(false);
  const [toc, setToc] = useState(false);
  const [pdfEngine, setPdfEngine] = useState("");
  const [watermarkOn, setWatermarkOn] = useState(false);
  const [watermarkText, setWatermarkText] = useState("");
  const [pageNumbersOn, setPageNumbersOn] = useState(false);
  const [pageNumberStyle, setPageNumberStyle] = useState<PageNumberStyle>("plain");
  const [pageNumberStart, setPageNumberStart] = useState("1");
  const [failIfWarnings, setFailIfWarnings] = useState(false);
  const [presets, setPresets] = useState<Preset[]>([]);
  const [presetName, setPresetName] = useState("");
  const [busy, setBusy] = useState(false);
  const [pickError, setPickError] = useState<string | null>(null);
  const [confirmOpen, setConfirmOpen] = useState(false);
  const [expandedJob, setExpandedJob] = useState<string | null>(null);
  const runId = useRef(0);

  /* --- Render with citations --- */
  const [citeInput, setCiteInput] = useState<string | null>(null);
  const [citeBib, setCiteBib] = useState<string | null>(null);
  const [citeCsl, setCiteCsl] = useState<string | null>(null);
  const [citeToFormat, setCiteToFormat] = useState("");
  const [citeOutput, setCiteOutput] = useState<string | null>(null);
  const [citeRunning, setCiteRunning] = useState(false);
  const [citeResult, setCiteResult] = useState<RenderCitationsResult | null>(null);
  const [citeError, setCiteError] = useState<string | null>(null);

  /* --- Package a repository --- */
  const [pkgDir, setPkgDir] = useState<string | null>(null);
  const [pkgOutput, setPkgOutput] = useState<string | null>(null);
  const [pkgMaxBytes, setPkgMaxBytes] = useState("");
  const [pkgRunning, setPkgRunning] = useState(false);
  const [pkgJob, setPkgJob] = useState<Job | null>(null);
  const [pkgResult, setPkgResult] = useState<PackageRepoJobResult | null>(null);
  const [pkgError, setPkgError] = useState<string | null>(null);

  const loadPresets = useCallback(async () => {
    try {
      setPresets(await api.listPresets());
    } catch (err) {
      pushToast(errMessage(err), "error");
    }
  }, [pushToast]);

  useEffect(() => {
    void loadPresets();
  }, [loadPresets]);

  const inputFormats = useMemo(() => capabilities?.input_formats ?? [], [capabilities]);
  const outputFormats = useMemo(() => capabilities?.output_formats ?? [], [capabilities]);
  const pdfEngines = useMemo(() => capabilities?.pdf_engines ?? [], [capabilities]);

  const runningCount = files.filter((f) => f.job && !isTerminalJob(f.job)).length;
  useEffect(() => {
    setActiveJobs(runningCount);
  }, [runningCount, setActiveJobs]);

  const addPaths = useCallback(
    (picked: string[]) => {
      if (picked.length === 0) return;
      setFiles((prev) => {
        const existing = new Set(prev.map((f) => f.path));
        return [...prev, ...picked.filter((p) => !existing.has(p)).map((path) => ({ path }))];
      });
      // Pre-select the input format from the first new file's extension.
      const ext = fileExtension(picked[0]);
      if (ext && inputFormats.includes(ext)) setFromFormat(ext);
    },
    [inputFormats],
  );

  const addFiles = async () => {
    setPickError(null);
    try {
      addPaths(await pickFiles());
    } catch (err) {
      setPickError(errMessage(err));
    }
  };

  // Files dropped on the window while Convert is (or becomes) current.
  useEffect(() => {
    const dropped = consumeDrop("convert");
    if (dropped) addPaths(dropped);
  }, [pendingDrop, consumeDrop, addPaths]);

  const removeFile = (path: string) => {
    setFiles((prev) => prev.filter((f) => f.path !== path));
  };

  const pickOutputDir = async () => {
    try {
      const dir = await pickFolder();
      if (dir) setOutputDir(dir);
    } catch (err) {
      pushToast(errMessage(err), "error");
    }
  };

  const applyPreset = (preset: Preset) => {
    setFromFormat(preset.from_format);
    setToFormat(preset.to_format);
    try {
      const opts = JSON.parse(preset.options_json) as PresetOptions;
      if (typeof opts.standalone === "boolean") setStandalone(opts.standalone);
      if (typeof opts.toc === "boolean") setToc(opts.toc);
      if (typeof opts.pdf_engine === "string") setPdfEngine(opts.pdf_engine);
      if (typeof opts.pdf_watermark === "string" && opts.pdf_watermark) {
        setWatermarkOn(true);
        setWatermarkText(opts.pdf_watermark);
      } else {
        setWatermarkOn(false);
      }
      if (
        opts.pdf_page_numbers &&
        (PAGE_NUMBER_STYLES as readonly string[]).includes(opts.pdf_page_numbers.style) &&
        Number.isInteger(opts.pdf_page_numbers.start)
      ) {
        setPageNumbersOn(true);
        setPageNumberStyle(opts.pdf_page_numbers.style as PageNumberStyle);
        setPageNumberStart(String(opts.pdf_page_numbers.start));
      } else {
        setPageNumbersOn(false);
      }
      setFailIfWarnings(opts.fail_if_warnings === true);
    } catch {
      // A preset with unparseable options still applies its formats.
    }
  };

  const saveCurrentPreset = async () => {
    if (!presetName.trim() || !fromFormat || !toFormat) return;
    try {
      const options: PresetOptions = {
        standalone,
        toc,
        pdf_engine: pdfEngine || null,
        pdf_watermark: watermarkOn && watermarkText.trim() ? watermarkText.trim() : null,
        pdf_page_numbers:
          pageNumbersOn &&
          Number.isInteger(Number(pageNumberStart)) &&
          Number(pageNumberStart) >= 1 &&
          Number(pageNumberStart) <= 999999
            ? { style: pageNumberStyle, start: Number(pageNumberStart) }
            : null,
        fail_if_warnings: failIfWarnings && toFormat === "pdf",
      };
      await api.savePreset({
        name: presetName.trim(),
        from_format: fromFormat,
        to_format: toFormat,
        options_json: JSON.stringify(options),
      });
      setPresetName("");
      await loadPresets();
      pushToast(t("convertPresetSaved"), "success");
    } catch (err) {
      pushToast(errMessage(err), "error");
    }
  };

  const deletePresetById = async (id: string) => {
    try {
      await api.deletePreset(id);
      await loadPresets();
      pushToast(t("convertPresetDeleted"), "success");
    } catch (err) {
      pushToast(errMessage(err), "error");
    }
  };

  const watermarkActive = watermarkOn && toFormat === "pdf";
  const watermarkMissingText = watermarkActive && watermarkText.trim() === "";
  const pageNumbersActive = pageNumbersOn && toFormat === "pdf";
  const pageNumberStartValue = Number(pageNumberStart);
  const pageNumberStartValid =
    Number.isInteger(pageNumberStartValue) &&
    pageNumberStartValue >= 1 &&
    pageNumberStartValue <= 999999;
  const pageNumbersInvalid = pageNumbersActive && !pageNumberStartValid;

  const canConvert =
    files.length > 0 &&
    fromFormat !== "" &&
    toFormat !== "" &&
    !busy &&
    !!capabilities &&
    !watermarkMissingText &&
    !pageNumbersInvalid;

  const convertReason = !capabilities
    ? t("convertNoCaps")
    : files.length === 0 || fromFormat === "" || toFormat === ""
      ? t("convertStartHint")
      : watermarkMissingText
        ? t("convertWatermarkEmpty")
        : pageNumbersInvalid
          ? t("convertPageNumbersInvalidStart")
          : undefined;

  const doConvert = useCallback(async () => {
    setConfirmOpen(false);
    setBusy(true);
    const myRun = ++runId.current;
    const jobs: Job[] = [];
    try {
      // Submit one job per file, then poll all of them concurrently.
      const submitted = await Promise.all(
        files.map(async (f) => {
          try {
            const job = await api.submitConvert({
              input_path: f.path,
              from_format: fromFormat,
              to_format: toFormat,
              output_path: null,
              output_dir: outputDir,
              // The overwrite confirmation (when enabled) already happened
              // in the modal before this runs; when disabled, overwrite
              // directly without asking.
              overwrite: true,
              pdf_engine: pdfEngine || null,
              standalone,
              toc,
              pdf_watermark: watermarkActive ? watermarkText.trim() : null,
              pdf_page_numbers: pageNumbersActive
                ? { style: pageNumberStyle, start: pageNumberStartValue }
                : null,
              fail_if_warnings: failIfWarnings && toFormat === "pdf",
            });
            jobs.push(job);
            setFiles((prev) => prev.map((e) => (e.path === f.path ? { ...e, job } : e)));
            return job;
          } catch (err) {
            const message = errMessage(err);
            setFiles((prev) =>
              prev.map((e) => (e.path === f.path ? { ...e, error: message } : e)),
            );
            return null;
          }
        }),
      );
      await Promise.all(
        submitted
          .filter((j): j is Job => j !== null)
          .map((job) =>
            pollJob(job.id, {
              onUpdate: (updated) => {
                if (runId.current !== myRun) return;
                setFiles((prev) =>
                  prev.map((e) => (e.path === updated.input_path ? { ...e, job: updated } : e)),
                );
              },
            }).catch((err: unknown) => {
              setFiles((prev) =>
                prev.map((e) =>
                  e.job?.id === job.id ? { ...e, error: errMessage(err) } : e,
                ),
              );
            }),
          ),
      );
    } finally {
      if (runId.current === myRun) setBusy(false);
    }
  }, [files, fromFormat, toFormat, outputDir, pdfEngine, standalone, toc, watermarkActive, watermarkText, pageNumbersActive, pageNumberStyle, pageNumberStartValue, failIfWarnings]);

  const startConvert = () => {
    if (!canConvert) return;
    if (settings.confirm_overwrite) {
      setConfirmOpen(true);
    } else {
      void doConvert();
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

  const runRenderCitations = async () => {
    if (!citeInput || !citeBib || !citeToFormat || !citeOutput) return;
    setCiteRunning(true);
    setCiteError(null);
    setCiteResult(null);
    try {
      const result = await api.renderWithCitations(
        citeInput,
        citeBib,
        citeCsl,
        citeToFormat,
        citeOutput,
      );
      setCiteResult(result);
      pushToast(t("convertCitationsDone"), "success");
    } catch (err) {
      setCiteError(errMessage(err));
    } finally {
      setCiteRunning(false);
    }
  };

  const runPackageRepo = async () => {
    if (!pkgDir || !pkgOutput) return;
    setPkgRunning(true);
    setPkgError(null);
    setPkgJob(null);
    setPkgResult(null);
    try {
      const max = pkgMaxBytes.trim() === "" ? null : Math.max(0, Number(pkgMaxBytes) || 0);
      const job = await api.packageRepo({
        dir_path: pkgDir,
        output_path: pkgOutput,
        max_file_bytes: max,
      });
      const done = await pollJob(job.id, { onUpdate: setPkgJob });
      setPkgJob(done);
      if (done.status === "succeeded") {
        try {
          const parsed = JSON.parse(done.result_json ?? "{}") as Partial<PackageRepoJobResult>;
          setPkgResult({
            output_path: typeof parsed.output_path === "string" ? parsed.output_path : pkgOutput,
            files: Array.isArray(parsed.files) ? parsed.files : [],
            skipped: Array.isArray(parsed.skipped) ? parsed.skipped : [],
          });
        } catch {
          setPkgResult({ output_path: pkgOutput, files: [], skipped: [] });
        }
        pushToast(t("convertPackageDone"), "success");
      } else {
        setPkgError(done.error ?? t("toastJobFailed"));
      }
    } catch (err) {
      setPkgError(errMessage(err));
    } finally {
      setPkgRunning(false);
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

  return (
    <div className="page">
      <div className="page-header">
        <h1>{t("convertTitle")}</h1>
        <p>{t("convertSubtitle")}</p>
      </div>

      {capabilitiesError ? (
        <div className="banner banner-error" role="alert">
          <div className="banner-body">
            <div className="banner-title">{t("convertNoCaps")}</div>
            <p>{capabilitiesError}</p>
            <p>{t("convertNoCapsHint")}</p>
            <div className="row-wrap" style={{ marginTop: 10 }}>
              <Button size="sm" onClick={() => void reloadCapabilities()}>
                {t("commonRetry")}
              </Button>
            </div>
          </div>
        </div>
      ) : null}

      <section className="card">
        <h2 className="card-title">{t("convertFiles")}</h2>
        {pickError ? <p className="error-text">{pickError}</p> : null}
        {files.length === 0 ? (
          <EmptyState
            title={t("convertNoFiles")}
            hint={t("convertNoFilesHint")}
            action={
              <Button variant="primary" onClick={() => void addFiles()}>
                {t("convertAddFiles")}
              </Button>
            }
          />
        ) : (
          <div className="stack" style={{ marginTop: 10 }}>
            {files.map((f) => (
              <FileRow
                key={f.path}
                path={f.path}
                meta={f.job ? `${f.job.kind} · ${f.job.from_format} → ${f.job.to_format ?? "?"}` : fileExtension(f.path)}
                status={f.job ? <StatusPill status={f.job.status} /> : f.error ? <span className="error-text">{f.error}</span> : null}
                actions={
                  <>
                    {f.job?.output_path && f.job.status === "succeeded" ? (
                      <>
                        <Button size="sm" onClick={() => void openOutput(f.job!)}>
                          <IconExternal size={14} /> {t("convertOpenOutput")}
                        </Button>
                        <Button size="sm" onClick={() => void revealOutput(f.job!)}>
                          <IconFolder size={14} /> {t("commonReveal")}
                        </Button>
                      </>
                    ) : null}
                    {f.job ? (
                      <Button size="sm" variant="ghost" onClick={() => setExpandedJob(expandedJob === f.job!.id ? null : f.job!.id)}>
                        {t("convertJobLog")}
                      </Button>
                    ) : null}
                    {!f.job || isTerminalJob(f.job) ? (
                      <Button size="sm" variant="ghost" onClick={() => removeFile(f.path)} aria-label={t("commonRemove")}>
                        <IconClose />
                      </Button>
                    ) : (
                      <Spinner />
                    )}
                  </>
                }
              />
            ))}
            {files.map((f) =>
              f.job && expandedJob === f.job.id ? (
                <div key={`log-${f.job.id}`} className="card" style={{ marginTop: -4 }}>
                  <h3 className="card-title">{t("convertJobLog")}</h3>
                  {f.job.error ? <p className="error-text">{f.job.error}</p> : null}
                  <pre className="mono-block">{f.job.log || "—"}</pre>
                  {f.job.output_path ? (
                    <p style={{ marginTop: 8, fontSize: 13 }}>
                      {t("convertOutput")}: <span className="path">{f.job.output_path}</span>
                    </p>
                  ) : null}
                </div>
              ) : null,
            )}
            <div className="row-wrap">
              <Button onClick={() => void addFiles()}>{t("convertAddFiles")}</Button>
              <Button variant="ghost" onClick={() => setFiles([])} disabled={busy}>
                {t("convertClear")}
              </Button>
            </div>
          </div>
        )}
      </section>

      <section className="card">
        <div className="form-grid">
          <Select
            label={t("convertFrom")}
            value={fromFormat}
            disabled={!capabilities || busy}
            onChange={(e) => setFromFormat(e.currentTarget.value)}
            options={inputFormats.map((f) => ({ value: f, label: f }))}
            placeholder={t("convertFromPlaceholder")}
          />
          <Select
            label={t("convertTo")}
            value={toFormat}
            disabled={!capabilities || busy}
            onChange={(e) => setToFormat(e.currentTarget.value)}
            options={outputFormats.map((f) => ({ value: f, label: f }))}
            placeholder={t("convertToPlaceholder")}
          />
          <Select
            label={t("convertPdfEngine")}
            value={pdfEngine}
            disabled={!capabilities || busy || pdfEngines.length === 0}
            onChange={(e) => setPdfEngine(e.currentTarget.value)}
            options={pdfEngines.map((f) => ({ value: f, label: f }))}
            placeholder={pdfEngines.length === 0 ? t("commonOptional") : undefined}
          />
        </div>
        <div style={{ marginTop: 12 }} className="stack">
          <div className="field">
            <span className="field-label">{t("convertOutputDir")}</span>
            <div className="row-wrap">
              <span className="path" style={{ flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                {outputDir ?? t("convertOutputDirPlaceholder")}
              </span>
              <Button size="sm" onClick={() => void pickOutputDir()}>
                <IconFolder size={14} /> {t("commonBrowse")}
              </Button>
              {outputDir ? (
                <Button size="sm" variant="ghost" onClick={() => setOutputDir(null)}>
                  {t("commonRemove")}
                </Button>
              ) : null}
            </div>
            <span className="field-hint">{t("convertOutputDirHint")}</span>
          </div>
          <Checkbox label={t("convertStandalone")} hint={t("convertStandaloneHint")} checked={standalone} onChange={setStandalone} />
          <Checkbox label={t("convertToc")} hint={t("convertTocHint")} checked={toc} onChange={setToc} />
          <Checkbox
            label={t("convertWatermark")}
            hint={toFormat === "pdf" ? t("convertWatermarkHint") : t("convertWatermarkPdfOnly")}
            checked={watermarkOn}
            onChange={setWatermarkOn}
            disabled={busy || toFormat !== "pdf"}
          />
          {watermarkOn && toFormat === "pdf" ? (
            <div className="watermark-row">
              <div style={{ flex: 1, minWidth: 220 }}>
                <Input
                  label={t("convertWatermarkText")}
                  value={watermarkText}
                  maxLength={60}
                  disabled={busy}
                  onChange={(e) => setWatermarkText(e.currentTarget.value)}
                  placeholder={t("convertWatermarkPlaceholder")}
                />
                {ARABIC_SCRIPT.test(watermarkText) ? (
                  <p className="field-hint" role="note" style={{ marginTop: 6 }}>
                    {t("convertWatermarkArabicWarning")}
                  </p>
                ) : null}
              </div>
              <div>
                <span className="field-label">{t("convertWatermarkPreview")}</span>
                <div className="watermark-preview" aria-hidden="true">
                  <span className="watermark-preview-text">
                    {watermarkText.trim() || t("convertWatermarkPlaceholder")}
                  </span>
                </div>
              </div>
            </div>
          ) : null}
          <Checkbox
            label={t("convertPageNumbers")}
            hint={toFormat === "pdf" ? t("convertPageNumbersHint") : t("convertPageNumbersPdfOnly")}
            checked={pageNumbersOn}
            onChange={setPageNumbersOn}
            disabled={busy || toFormat !== "pdf"}
          />
          {pageNumbersOn && toFormat === "pdf" ? (
            <div className="watermark-row">
              <div style={{ flex: 1, minWidth: 220 }} className="stack">
                <Select
                  label={t("convertPageNumbersStyle")}
                  value={pageNumberStyle}
                  disabled={busy}
                  onChange={(e) => setPageNumberStyle(e.currentTarget.value as PageNumberStyle)}
                  options={[
                    { value: "plain", label: t("convertPageNumbersStylePlain") },
                    { value: "page", label: t("convertPageNumbersStylePage") },
                    { value: "arabic", label: t("convertPageNumbersStyleArabic") },
                    { value: "padded", label: t("convertPageNumbersStylePadded") },
                  ]}
                />
                <Input
                  label={t("convertPageNumbersStart")}
                  type="number"
                  min={1}
                  max={999999}
                  step={1}
                  value={pageNumberStart}
                  disabled={busy}
                  onChange={(e) => setPageNumberStart(e.currentTarget.value)}
                />
                {pageNumbersInvalid ? (
                  <p className="error-text" role="alert">
                    {t("convertPageNumbersInvalidStart")}
                  </p>
                ) : null}
                {pageNumberStyle === "arabic" ? (
                  <p className="field-hint" role="note">
                    {t("convertPageNumbersArabicWarning")}
                  </p>
                ) : null}
              </div>
              <div>
                <span className="field-label">{t("convertWatermarkPreview")}</span>
                <div className="page-number-preview" aria-hidden="true" dir="ltr">
                  <span className="page-number-preview-text">
                    {pageNumberPreview(
                      pageNumberStyle,
                      pageNumberStartValid ? pageNumberStartValue : 1,
                    )}
                  </span>
                </div>
              </div>
            </div>
          ) : null}
          <Checkbox
            label={t("convertFailIfWarnings")}
            hint={
              toFormat === "pdf"
                ? t("convertFailIfWarningsHint")
                : t("convertFailIfWarningsPdfOnly")
            }
            checked={failIfWarnings}
            onChange={setFailIfWarnings}
            disabled={busy || toFormat !== "pdf"}
          />
          {toFormat === "pdf" && arabicFont && !arabicFont.installed ? (
            <div className="row-wrap" role="note">
              <span className="pill pill-warning">{t("fontArabicNotInstalled")}</span>
              <span style={{ fontSize: 13 }}>{t("convertArabicFontMissing")}</span>
              <Button size="sm" variant="ghost" onClick={() => navigate("settings")}>
                {t("convertArabicFontOpenSettings")}
              </Button>
            </div>
          ) : toFormat === "pdf" && arabicFontError ? (
            <div className="row-wrap" role="note">
              <span style={{ fontSize: 13 }}>{t("convertArabicFontCheckFailed")}</span>
              <Button size="sm" variant="ghost" onClick={() => navigate("settings")}>
                {t("convertArabicFontOpenSettings")}
              </Button>
            </div>
          ) : null}
        </div>
        <div className="row-wrap" style={{ marginTop: 16 }}>
          <Button variant="primary" onClick={startConvert} disabled={!canConvert} reason={convertReason}>
            {busy ? <Spinner /> : null}
            {busy ? t("convertConverting") : t("convertStart")}
          </Button>
        </div>
      </section>

      <section className="card">
        <h2 className="card-title">{t("convertPresets")}</h2>
        {presets.length === 0 ? (
          <p className="card-sub">{t("convertPresetEmpty")}</p>
        ) : (
          <div className="stack" style={{ marginTop: 10 }}>
            {presets.map((p) => (
              <div key={p.id} className="file-row">
                <div className="file-row-main">
                  <div className="file-row-name">{p.name}</div>
                  <div className="file-row-meta">
                    {p.from_format} → {p.to_format}
                  </div>
                </div>
                <div className="file-row-actions">
                  <Button size="sm" onClick={() => applyPreset(p)}>
                    {t("commonApply")}
                  </Button>
                  <Button size="sm" variant="ghost" onClick={() => void deletePresetById(p.id)}>
                    {t("commonDelete")}
                  </Button>
                </div>
              </div>
            ))}
          </div>
        )}
        <div className="row-wrap" style={{ marginTop: 12 }}>
          <Input
            label={t("convertPresetName")}
            value={presetName}
            onChange={(e) => setPresetName(e.currentTarget.value)}
            placeholder={t("convertPresetName")}
          />
          <Button
            onClick={() => void saveCurrentPreset()}
            disabled={!presetName.trim() || !fromFormat || !toFormat}
            reason={!fromFormat || !toFormat ? t("convertPickFromFirst") : undefined}
          >
            {t("convertSavePreset")}
          </Button>
        </div>
      </section>

      <section className="card">
        <h2 className="card-title">{t("convertCitations")}</h2>
        <p className="card-sub" style={{ marginTop: 4 }}>{t("convertCitationsHint")}</p>
        <div className="stack" style={{ marginTop: 12 }}>
          <div className="field">
            <span className="field-label">{t("publishInput")}</span>
            <div className="row-wrap">
              <span className="path" style={{ flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                {citeInput ?? t("commonChooseFile")}
              </span>
              <Button
                size="sm"
                onClick={() => {
                  pickFile()
                    .then((p) => {
                      if (p) setCiteInput(p);
                    })
                    .catch((err: unknown) => pushToast(errMessage(err), "error"));
                }}
              >
                {t("commonBrowse")}
              </Button>
            </div>
          </div>
          <div className="field">
            <span className="field-label">{t("convertBib")}</span>
            <div className="row-wrap">
              <span className="path" style={{ flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                {citeBib ?? t("commonChooseFile")}
              </span>
              <Button
                size="sm"
                onClick={() => {
                  pickFile([{ name: "BibTeX", extensions: ["bib"] }])
                    .then((p) => {
                      if (p) setCiteBib(p);
                    })
                    .catch((err: unknown) => pushToast(errMessage(err), "error"));
                }}
              >
                {t("commonBrowse")}
              </Button>
            </div>
          </div>
          <div className="field">
            <span className="field-label">{t("convertCsl")}</span>
            <div className="row-wrap">
              <span className="path" style={{ flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                {citeCsl ?? t("convertCslHint")}
              </span>
              <Button
                size="sm"
                onClick={() => {
                  pickFile([{ name: "CSL", extensions: ["csl"] }])
                    .then((p) => {
                      if (p) setCiteCsl(p);
                    })
                    .catch((err: unknown) => pushToast(errMessage(err), "error"));
                }}
              >
                {t("commonBrowse")}
              </Button>
              {citeCsl ? (
                <Button size="sm" variant="ghost" onClick={() => setCiteCsl(null)}>
                  {t("commonRemove")}
                </Button>
              ) : null}
            </div>
          </div>
          <div className="form-grid">
            <Select
              label={t("convertTo")}
              value={citeToFormat}
              disabled={!capabilities}
              onChange={(e) => setCiteToFormat(e.currentTarget.value)}
              options={outputFormats.map((f) => ({ value: f, label: f }))}
              placeholder={t("convertToPlaceholder")}
            />
            <div className="field">
              <span className="field-label">{t("publishOutput")}</span>
              <div className="row-wrap">
                <span className="path" style={{ flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                  {citeOutput ?? t("commonChooseFile")}
                </span>
                <Button
                  size="sm"
                  onClick={() => {
                    pickSaveFile(undefined)
                      .then((p) => {
                        if (p) setCiteOutput(p);
                      })
                      .catch((err: unknown) => pushToast(errMessage(err), "error"));
                  }}
                >
                  {t("commonBrowse")}
                </Button>
              </div>
            </div>
          </div>
          <div className="row-wrap">
            <Button
              variant="primary"
              onClick={() => void runRenderCitations()}
              disabled={!citeInput || !citeBib || !citeToFormat || !citeOutput || citeRunning}
            >
              {citeRunning ? <Spinner /> : null} {t("convertRenderCitations")}
            </Button>
          </div>
          {citeError ? <p className="error-text">{citeError}</p> : null}
          {citeResult ? (
            <dl className="kv">
              <dt>{t("convertOutput")}</dt>
              <dd className="path" dir="ltr">{citeResult.output_path}</dd>
              <dt>{t("convertCitationsEngineNote")}</dt>
              <dd>
                {citeResult.supported_by_engine
                  ? citeResult.engine_note
                  : t("convertCitationsFallback")}
              </dd>
            </dl>
          ) : null}
        </div>
      </section>

      <section className="card">
        <h2 className="card-title">{t("convertPackage")}</h2>
        <p className="card-sub" style={{ marginTop: 4 }}>{t("convertPackageHint")}</p>
        <div className="stack" style={{ marginTop: 12 }}>
          <div className="field">
            <span className="field-label">{t("convertRepoDir")}</span>
            <div className="row-wrap">
              <span className="path" style={{ flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                {pkgDir ?? t("commonChooseFolder")}
              </span>
              <Button
                size="sm"
                onClick={() => {
                  pickFolder()
                    .then((d) => {
                      if (d) setPkgDir(d);
                    })
                    .catch((err: unknown) => pushToast(errMessage(err), "error"));
                }}
              >
                {t("commonBrowse")}
              </Button>
            </div>
          </div>
          <div className="field">
            <span className="field-label">{t("convertPackageOutput")}</span>
            <div className="row-wrap">
              <span className="path" style={{ flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                {pkgOutput ?? t("commonChooseFile")}
              </span>
              <Button
                size="sm"
                onClick={() => {
                  pickSaveFile("repo.md", [{ name: "Markdown", extensions: ["md"] }])
                    .then((p) => {
                      if (p) setPkgOutput(p);
                    })
                    .catch((err: unknown) => pushToast(errMessage(err), "error"));
                }}
              >
                {t("commonBrowse")}
              </Button>
            </div>
          </div>
          <div style={{ maxWidth: 320 }}>
            <Input
              label={t("convertMaxFileBytes")}
              hint={t("convertMaxFileBytesHint")}
              type="number"
              min={0}
              value={pkgMaxBytes}
              onChange={(e) => setPkgMaxBytes(e.currentTarget.value)}
            />
          </div>
          <div className="row-wrap">
            <Button
              variant="primary"
              onClick={() => void runPackageRepo()}
              disabled={!pkgDir || !pkgOutput || pkgRunning}
            >
              {pkgRunning ? <Spinner /> : null} {t("convertPackageRun")}
            </Button>
          </div>
          {pkgError ? <p className="error-text">{pkgError}</p> : null}
          {pkgJob ? (
            <div className="row-wrap">
              <StatusPill status={pkgJob.status} />
              {pkgJob.error ? <span className="error-text">{pkgJob.error}</span> : null}
            </div>
          ) : null}
          {pkgJob?.log ? <pre className="mono-block">{pkgJob.log}</pre> : null}
          {pkgResult ? (
            <dl className="kv">
              <dt>{t("convertOutput")}</dt>
              <dd className="path" dir="ltr">{pkgResult.output_path}</dd>
              <dt>{t("convertPackageFiles")}</dt>
              <dd>{pkgResult.files.length}</dd>
              <dt>{t("convertPackageSkipped")}</dt>
              <dd>{pkgResult.skipped.length}</dd>
            </dl>
          ) : null}
        </div>
      </section>

      <Modal
        open={confirmOpen}
        title={t("convertOverwriteTitle")}
        onClose={() => setConfirmOpen(false)}
        footer={
          <>
            <Button onClick={() => setConfirmOpen(false)}>{t("commonCancel")}</Button>
            <Button variant="primary" onClick={() => void doConvert()}>
              {t("convertOverwriteContinue")}
            </Button>
          </>
        }
      >
        <p>{t("convertOverwriteBody")}</p>
      </Modal>
    </div>
  );
}
