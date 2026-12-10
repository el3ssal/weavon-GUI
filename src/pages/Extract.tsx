import { useEffect, useState } from "react";
import {
  api,
  basename,
  errMessage,
  fileExtension,
  type EmitLlmsTxtResult,
  type ExtractResult,
  type OcrDiagnostics,
} from "../api";
import { useApp } from "../app-context";
import { pickFile, pickFiles, pickFolder, pickSaveFile } from "../dialog";
import { useI18n } from "../i18n";
import { Button } from "../components/Button";
import { EmptyState } from "../components/EmptyState";
import { FileRow } from "../components/FileRow";
import { Checkbox } from "../components/Input";
import {
  OcrLanguageSelect,
  defaultOcrLanguage,
} from "../components/OcrLanguageSelect";
import { Select } from "../components/Select";
import { Spinner } from "../components/Spinner";
import { IconCopy } from "../components/icons";

/**
 * Clean extraction (item 8): engine `extract` to Markdown / LLM
 * Markdown / JSON, main-content for HTML, scanned-PDF OCR through
 * the guided local Tesseract, and the engine's real
 * `build --emit-llms-txt`. Everything runs on this device.
 */
export function Extract() {
  const { pushToast, pendingDrop, consumeDrop } = useApp();
  const { t } = useI18n();

  const [path, setPath] = useState<string | null>(null);
  const [outputFormat, setOutputFormat] = useState("markdown");
  const [clean, setClean] = useState(true);
  const [mainContent, setMainContent] = useState(false);
  const [ocr, setOcr] = useState(false);
  const [language, setLanguage] = useState("eng");
  const [diag, setDiag] = useState<OcrDiagnostics | null>(null);
  const [running, setRunning] = useState(false);
  const [result, setResult] = useState<ExtractResult | null>(null);
  const [error, setError] = useState<string | null>(null);

  const [llmsFiles, setLlmsFiles] = useState<string[]>([]);
  const [llmsDir, setLlmsDir] = useState<string | null>(null);
  const [llmsFormat, setLlmsFormat] = useState("html");
  const [llmsClean, setLlmsClean] = useState(true);
  const [llmsMain, setLlmsMain] = useState(false);
  const [llmsRunning, setLlmsRunning] = useState(false);
  const [llmsResult, setLlmsResult] = useState<EmitLlmsTxtResult | null>(null);
  const [llmsError, setLlmsError] = useState<string | null>(null);

  // A file dropped on this page lands in the extractor.
  useEffect(() => {
    const dropped = consumeDrop("extract");
    if (dropped && dropped.length > 0) {
      setPath(dropped[0]);
      setResult(null);
      setError(null);
    }
  }, [pendingDrop, consumeDrop]);

  // Tesseract detection only matters for PDF OCR; probe once.
  useEffect(() => {
    let cancelled = false;
    void api
      .ocrDiagnostics()
      .then((d) => {
        if (cancelled) return;
        setDiag(d);
        setLanguage((prev) =>
          prev && prev.split("+").every((p) => d.languages.includes(p))
            ? prev
            : defaultOcrLanguage(d),
        );
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, []);

  const ext = path ? fileExtension(path) : "";
  const isHtml = ext === "html" || ext === "htm";
  const isPdf = ext === "pdf";
  const ocrBlocked = ocr && isPdf && diag !== null && !diag.available;

  const choose = async () => {
    try {
      const picked = await pickFile();
      if (picked) {
        setPath(picked);
        setResult(null);
        setError(null);
        // Sensible defaults per file kind; the user can change them.
        const pickedExt = fileExtension(picked);
        setMainContent(pickedExt === "html" || pickedExt === "htm");
        setOcr(pickedExt === "pdf");
      }
    } catch (err) {
      setError(errMessage(err));
    }
  };

  const run = async () => {
    if (!path || running) return;
    setRunning(true);
    setError(null);
    try {
      const extracted = await api.extractDocument({
        input_path: path,
        from_format: isPdf ? "pdf" : null,
        output_format: outputFormat,
        clean,
        main_content: mainContent && isHtml,
        ocr_scanned_pdf: ocr && isPdf,
        ocr_language: ocr && isPdf ? language : null,
        output_path: null,
      });
      setResult(extracted);
    } catch (err) {
      setError(errMessage(err));
    } finally {
      setRunning(false);
    }
  };

  const copyText = async () => {
    if (!result?.text) return;
    try {
      await navigator.clipboard.writeText(result.text);
      pushToast(t("toastCopied"), "success");
    } catch {
      pushToast(t("toastCopyFailed"), "error");
    }
  };

  const saveText = async () => {
    if (!path || !result) return;
    try {
      const stem = basename(path).replace(/\.[^.]+$/, "");
      const extension = outputFormat === "json" ? "json" : "md";
      const target = await pickSaveFile(`${stem}.extracted.${extension}`, [
        { name: extension.toUpperCase(), extensions: [extension] },
      ]);
      if (!target) return;
      const saved = await api.extractDocument({
        input_path: path,
        from_format: isPdf ? "pdf" : null,
        output_format: outputFormat,
        clean,
        main_content: mainContent && isHtml,
        ocr_scanned_pdf: ocr && isPdf,
        ocr_language: ocr && isPdf ? language : null,
        output_path: target,
      });
      setResult(saved);
      pushToast(t("extractSaved"), "success");
    } catch (err) {
      setError(errMessage(err));
    }
  };

  const addLlmsFiles = async () => {
    try {
      const picked = await pickFiles();
      if (picked.length > 0) {
        setLlmsFiles((prev) => [...new Set([...prev, ...picked])]);
        setLlmsResult(null);
        setLlmsError(null);
      }
    } catch (err) {
      setLlmsError(errMessage(err));
    }
  };

  const chooseLlmsDir = async () => {
    try {
      const picked = await pickFolder();
      if (picked) setLlmsDir(picked);
    } catch (err) {
      setLlmsError(errMessage(err));
    }
  };

  const runLlms = async () => {
    if (llmsFiles.length === 0 || !llmsDir || llmsRunning) return;
    setLlmsRunning(true);
    setLlmsError(null);
    try {
      const built = await api.emitLlmsTxt({
        input_paths: llmsFiles,
        output_dir: llmsDir,
        page_format: llmsFormat,
        clean_markup: llmsClean,
        main_content: llmsMain,
      });
      setLlmsResult(built);
      pushToast(t("llmsDone"), "success");
    } catch (err) {
      setLlmsError(errMessage(err));
    } finally {
      setLlmsRunning(false);
    }
  };

  const otherDiagnostics = (result?.diagnostics ?? []).filter(
    (d) => d.code !== "W_PDF_SCANNED_PAGE_NEEDS_OCR",
  );

  return (
    <div className="page page-wide">
      <div className="page-header">
        <h1>{t("extractTitle")}</h1>
        <p>{t("extractSubtitle")}</p>
      </div>

      <section className="card">
        <h2 className="card-title">{t("extractFile")}</h2>
        <p className="card-sub" style={{ marginTop: 4 }}>{t("extractFileHint")}</p>
        <div className="row-wrap" style={{ marginTop: 12 }}>
          <Button variant="primary" onClick={() => void choose()} disabled={running}>
            {t("commonChooseFile")}
          </Button>
          {path ? (
            <Button
              variant="primary"
              onClick={() => void run()}
              disabled={running || ocrBlocked}
              reason={ocrBlocked ? t("extractOcrNoEngine") : undefined}
            >
              {running ? <Spinner /> : null} {running ? t("extractRunning") : t("extractRun")}
            </Button>
          ) : null}
        </div>
        {path ? <FileRow path={path} /> : null}

        <div
          style={{
            display: "grid",
            gridTemplateColumns: "repeat(auto-fit, minmax(240px, 1fr))",
            gap: 16,
            marginTop: 16,
          }}
        >
          <Select
            label={t("extractOutputFormat")}
            hint={t("extractFormatHint")}
            value={outputFormat}
            options={[
              { value: "markdown", label: t("extractFormatMarkdown") },
              { value: "llm-markdown", label: t("extractFormatLlm") },
              { value: "json", label: t("extractFormatJson") },
            ]}
            onChange={(e) => setOutputFormat(e.currentTarget.value)}
            disabled={running}
          />
          <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
            <Checkbox
              label={t("extractClean")}
              hint={t("extractCleanHint")}
              checked={clean}
              onChange={setClean}
              disabled={running}
            />
            <Checkbox
              label={t("extractMainContent")}
              hint={isHtml || !path ? t("extractMainContentHint") : t("extractMainContentNa")}
              checked={mainContent && isHtml}
              onChange={setMainContent}
              disabled={running || (!!path && !isHtml)}
            />
            <Checkbox
              label={t("extractOcr")}
              hint={isPdf || !path ? t("extractOcrHint") : t("extractOcrNa")}
              checked={ocr && isPdf}
              onChange={setOcr}
              disabled={running || (!!path && !isPdf)}
            />
          </div>
          {ocr && isPdf ? (
            <OcrLanguageSelect
              diag={diag}
              value={language}
              onChange={setLanguage}
              disabled={running}
            />
          ) : null}
        </div>
        {ocrBlocked ? (
          <div className="banner" role="note" style={{ marginTop: 12 }}>
            <div className="banner-body">
              <p>{t("extractOcrNoEngine")}</p>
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
      </section>

      <section className="card" aria-live="polite">
        <div className="row-wrap" style={{ justifyContent: "space-between" }}>
          <h2 className="card-title">{t("extractResult")}</h2>
          {result && result.text ? (
            <div className="row-wrap">
              <Button size="sm" onClick={() => void copyText()}>
                <IconCopy /> {t("extractCopy")}
              </Button>
              <Button size="sm" onClick={() => void saveText()} disabled={running}>
                {t("extractSave")}
              </Button>
            </div>
          ) : null}
        </div>
        {!result ? (
          <div style={{ marginTop: 8 }}>
            <EmptyState title={t("extractNoResult")} hint={t("extractNoResultHint")} />
          </div>
        ) : (
          <>
            <dl className="kv" style={{ marginTop: 12 }}>
              <dt>{t("extractDetected")}</dt>
              <dd dir="ltr">{result.format || "—"}</dd>
              {result.title ? (
                <>
                  <dt>{t("extractDocTitle")}</dt>
                  <dd>{result.title}</dd>
                </>
              ) : null}
              <dt>{t("commonWords")} / {t("commonChars")}</dt>
              <dd>
                <span dir="ltr">{result.words} / {result.chars}</span>
              </dd>
              <dt>{t("extractCounts")}</dt>
              <dd>
                <span dir="ltr">
                  {result.link_count} / {result.table_count} / {result.code_block_count}
                </span>
              </dd>
              {result.output_path ? (
                <>
                  <dt>{t("extractSave")}</dt>
                  <dd className="path" dir="ltr">{result.output_path}</dd>
                </>
              ) : null}
            </dl>
            {result.ocr_used ? (
              <p className="card-sub" style={{ marginTop: 8 }}>{t("extractOcrUsed")}</p>
            ) : null}
            {result.scanned_pages.length > 0 ? (
              <div className="banner" role="note" style={{ marginTop: 12 }}>
                <div className="banner-body">
                  <div className="banner-title">
                    {t("extractScannedTitle")}:{" "}
                    <span dir="ltr">{result.scanned_pages.join(", ")}</span>
                  </div>
                  <p>
                    {result.ocr_used
                      ? t("extractScannedOcrFailed")
                      : t("extractScannedHint")}
                  </p>
                </div>
              </div>
            ) : null}
            {otherDiagnostics.length > 0 ? (
              <div style={{ marginTop: 12 }}>
                <h3 className="section-title">{t("extractDiagnostics")}</h3>
                <ul className="outline-list">
                  {otherDiagnostics.map((d, i) => (
                    <li key={`${d.code}-${i}`}>
                      <span className="outline-item">
                        <span dir="ltr">{d.severity}[{d.code}]</span> {d.message}
                      </span>
                    </li>
                  ))}
                </ul>
              </div>
            ) : null}
            {result.headings.length > 0 ? (
              <div style={{ marginTop: 12 }}>
                <h3 className="section-title">{t("extractOutline")}</h3>
                <ul className="outline-list">
                  {result.headings.map((h, i) => (
                    <li key={`${i}-${h.text}`} style={{ paddingInlineStart: (h.level - 1) * 16 }}>
                      <span className="outline-item">{h.text}</span>
                    </li>
                  ))}
                </ul>
              </div>
            ) : null}
            {result.text.trim() === "" ? (
              <p className="muted" style={{ fontSize: 13, marginTop: 12 }}>
                {t("extractEmpty")}
              </p>
            ) : (
              <pre
                className="mono-block"
                dir="auto"
                style={{ marginTop: 12, whiteSpace: "pre-wrap", maxHeight: 520, overflow: "auto" }}
              >
                {result.text}
              </pre>
            )}
            {result.truncated_stdout || result.truncated_stderr ? (
              <p className="error-text" style={{ marginTop: 8 }}>{t("readerTruncated")}</p>
            ) : null}
          </>
        )}
      </section>

      <section className="card">
        <h2 className="card-title">{t("llmsTitle")}</h2>
        <p className="card-sub" style={{ marginTop: 4 }}>{t("llmsHint")}</p>
        <div className="row-wrap" style={{ marginTop: 12 }}>
          <Button onClick={() => void addLlmsFiles()} disabled={llmsRunning}>
            {t("llmsAddFiles")}
          </Button>
          <Button onClick={() => void chooseLlmsDir()} disabled={llmsRunning}>
            {t("commonChooseFolder")}
          </Button>
          {llmsFiles.length > 0 && llmsDir ? (
            <Button
              variant="primary"
              onClick={() => void runLlms()}
              disabled={llmsRunning}
            >
              {llmsRunning ? <Spinner /> : null} {llmsRunning ? t("llmsRunning") : t("llmsRun")}
            </Button>
          ) : null}
        </div>
        {llmsFiles.map((file) => (
          <FileRow
            key={file}
            path={file}
            actions={
              <Button
                size="sm"
                variant="ghost"
                aria-label={t("commonRemove")}
                onClick={() => setLlmsFiles((prev) => prev.filter((f) => f !== file))}
              >
                ×
              </Button>
            }
          />
        ))}
        {llmsDir ? (
          <dl className="kv" style={{ marginTop: 12 }}>
            <dt>{t("llmsOutputDir")}</dt>
            <dd className="path" dir="ltr">{llmsDir}</dd>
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
            label={t("llmsPageFormat")}
            value={llmsFormat}
            options={[
              { value: "html", label: "HTML" },
              { value: "llm-markdown", label: t("extractFormatLlm") },
            ]}
            onChange={(e) => setLlmsFormat(e.currentTarget.value)}
            disabled={llmsRunning}
          />
          <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
            <Checkbox
              label={t("llmsCleanMarkup")}
              checked={llmsClean}
              onChange={setLlmsClean}
              disabled={llmsRunning}
            />
            <Checkbox
              label={t("llmsMainContent")}
              checked={llmsMain}
              onChange={setLlmsMain}
              disabled={llmsRunning}
            />
          </div>
        </div>
        {llmsError ? <p className="error-text" style={{ marginTop: 12 }}>{llmsError}</p> : null}
        {llmsResult ? (
          <>
            <dl className="kv" style={{ marginTop: 12 }}>
              <dt>{t("llmsPages")}</dt>
              <dd>{llmsResult.page_count}</dd>
              <dt>llms.txt</dt>
              <dd className="path" dir="ltr">{llmsResult.llms_txt_path}</dd>
              <dt>llms-full.txt</dt>
              <dd className="path" dir="ltr">{llmsResult.llms_full_txt_path}</dd>
              <dt>{t("llmsFullSize")}</dt>
              <dd>{llmsResult.llms_full_chars}</dd>
            </dl>
            <h3 className="section-title" style={{ marginTop: 12 }}>{t("llmsPreview")}</h3>
            <pre
              className="mono-block"
              dir="auto"
              style={{ marginTop: 8, whiteSpace: "pre-wrap", maxHeight: 320, overflow: "auto" }}
            >
              {llmsResult.llms_txt}
            </pre>
          </>
        ) : null}
      </section>
    </div>
  );
}
