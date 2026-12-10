import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import {
  api,
  basename,
  errMessage,
  fileExtension,
  guessFormatFromPath,
  wordCount,
  type ExtractResult,
  type OcrDiagnostics,
} from "../api";
import { useApp } from "../app-context";
import { pickFile } from "../dialog";
import { useI18n } from "../i18n";
import { Button } from "../components/Button";
import { EmptyState } from "../components/EmptyState";
import { Spinner } from "../components/Spinner";
import { Tabs } from "../components/Tabs";
import {
  OcrLanguageSelect,
  defaultOcrLanguage,
} from "../components/OcrLanguageSelect";
import { findMatches, highlightPreviewHtml } from "../find";

export function Reader() {
  const { capabilities, consumeReaderPath, pendingReaderPath, setStatusInfo } = useApp();
  const { t } = useI18n();

  const [path, setPath] = useState<string | null>(null);
  const [format, setFormat] = useState<string>("");
  const [source, setSource] = useState<string | null>(null);
  const [truncated, setTruncated] = useState(false);
  const [previewHtml, setPreviewHtml] = useState<string | null>(null);
  const [previewError, setPreviewError] = useState<string | null>(null);
  const [headings, setHeadings] = useState<string[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [tab, setTab] = useState<"preview" | "source">("preview");
  // PDF mode (item 8): born-digital text via engine extract, with
  // scanned-page reporting + optional local-Tesseract OCR.
  const [pdfResult, setPdfResult] = useState<ExtractResult | null>(null);
  const [ocrDiag, setOcrDiag] = useState<OcrDiagnostics | null>(null);
  const [ocrLanguage, setOcrLanguage] = useState("eng");
  const [ocrRunning, setOcrRunning] = useState(false);
  const [zoom, setZoom] = useState(1);
  const [focus, setFocus] = useState(false);
  const [findOpen, setFindOpen] = useState(false);
  const [findQuery, setFindQuery] = useState("");
  const [debouncedQuery, setDebouncedQuery] = useState("");
  const [findCase, setFindCase] = useState(false);
  const [activeMatch, setActiveMatch] = useState(0);
  const findInputRef = useRef<HTMLInputElement>(null);
  const sourceRef = useRef<HTMLDivElement>(null);
  const loadToken = useRef(0);

  const loadFile = useCallback(
    async (filePath: string) => {
      const token = ++loadToken.current;
      setPath(filePath);
      setLoading(true);
      setError(null);
      setPreviewHtml(null);
      setPreviewError(null);
      setSource(null);
      setHeadings([]);
      setActiveMatch(0);
      const fmt = guessFormatFromPath(filePath);
      setFormat(fmt);
      setPdfResult(null);
      try {
        if (fileExtension(filePath) === "pdf") {
          // Born-digital PDF: the engine's PDF reader returns the
          // text layer as Markdown with an outline; scanned pages
          // come back as structured diagnostics, not silent gaps.
          const pdf = await api.readPdfDocument(filePath);
          if (loadToken.current !== token) return;
          setPdfResult(pdf);
          setSource(pdf.text);
          setTruncated(pdf.truncated_stdout);
          setHeadings(pdf.headings.map((h) => h.text));
          setStatusInfo({ format: "pdf", wordCount: pdf.words });
          if (pdf.scanned_pages.length > 0) {
            void api
              .ocrDiagnostics()
              .then((d) => {
                if (loadToken.current !== token) return;
                setOcrDiag(d);
                setOcrLanguage(defaultOcrLanguage(d));
              })
              .catch(() => undefined);
          }
          try {
            const rendered = await api.renderMarkdownText(pdf.text, "markdown");
            if (loadToken.current !== token) return;
            setPreviewHtml(rendered.html);
          } catch (err) {
            if (loadToken.current !== token) return;
            setPreviewError(errMessage(err));
          }
          return;
        }
        const [text, inspect] = await Promise.all([
          api.readTextFile(filePath),
          api.inspectDocument(filePath).catch(() => null),
        ]);
        if (loadToken.current !== token) return;
        setSource(text.content);
        setTruncated(text.truncated);
        setStatusInfo({ format: inspect?.format ?? fmt, wordCount: wordCount(text.content) });
        if (inspect) setHeadings(inspect.headings);
        try {
          const rendered = await api.renderPreview({ input_path: filePath, from_format: fmt });
          if (loadToken.current !== token) return;
          setPreviewHtml(rendered.html);
        } catch (err) {
          if (loadToken.current !== token) return;
          setPreviewError(errMessage(err));
        }
      } catch (err) {
        if (loadToken.current !== token) return;
        setError(errMessage(err));
      } finally {
        if (loadToken.current === token) setLoading(false);
      }
    },
    [setStatusInfo],
  );

  // A file opened from Home / History lands here.
  useEffect(() => {
    const pending = consumeReaderPath();
    if (pending) void loadFile(pending);
  }, [pendingReaderPath, consumeReaderPath, loadFile]);

  useEffect(() => {
    return () => setStatusInfo({});
  }, [setStatusInfo]);

  const browse = async () => {
    try {
      const picked = await pickFile();
      if (picked) void loadFile(picked);
    } catch (err) {
      setError(errMessage(err));
    }
  };

  const runPdfOcr = async () => {
    if (!path || ocrRunning) return;
    setOcrRunning(true);
    setError(null);
    try {
      const pdf = await api.readPdfDocument(path, ocrLanguage);
      setPdfResult(pdf);
      setSource(pdf.text);
      setHeadings(pdf.headings.map((h) => h.text));
      setStatusInfo({ format: "pdf", wordCount: pdf.words });
      try {
        const rendered = await api.renderMarkdownText(pdf.text, "markdown");
        setPreviewHtml(rendered.html);
        setPreviewError(null);
      } catch (err) {
        setPreviewError(errMessage(err));
      }
    } catch (err) {
      setError(errMessage(err));
    } finally {
      setOcrRunning(false);
    }
  };

  const zoomIn = () => setZoom((z) => Math.min(2, +(z + 0.1).toFixed(2)));
  const zoomOut = () => setZoom((z) => Math.max(0.5, +(z - 0.1).toFixed(2)));

  /* --- In-document find (Ctrl+F) --- */
  const sourceMatches = useMemo(
    () => (source ? findMatches(source, findQuery, findCase) : []),
    [source, findQuery, findCase],
  );
  // Preview highlighting rebuilds the iframe srcDoc, so debounce typing.
  useEffect(() => {
    const timer = window.setTimeout(() => setDebouncedQuery(findQuery), 300);
    return () => window.clearTimeout(timer);
  }, [findQuery]);
  const previewFind = useMemo(
    () =>
      previewHtml && findOpen
        ? highlightPreviewHtml(previewHtml, debouncedQuery, findCase, activeMatch)
        : { html: previewHtml ?? "", count: 0 },
    [previewHtml, findOpen, debouncedQuery, findCase, activeMatch],
  );
  const matchCount = tab === "source" ? sourceMatches.length : previewFind.count;

  const stepMatch = useCallback(
    (delta: number) => {
      if (matchCount === 0) return;
      setActiveMatch((i) => (i + delta + matchCount) % matchCount);
    },
    [matchCount],
  );

  const openFind = useCallback(() => {
    setFindOpen(true);
    window.requestAnimationFrame(() => {
      findInputRef.current?.focus();
      findInputRef.current?.select();
    });
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "f") {
        e.preventDefault();
        openFind();
      } else if (e.key === "F3") {
        e.preventDefault();
        if (!findOpen) openFind();
        else stepMatch(e.shiftKey ? -1 : 1);
      } else if (e.key === "Escape" && findOpen) {
        setFindOpen(false);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [findOpen, openFind, stepMatch]);

  // Keep the active match visible in the Source tab.
  useEffect(() => {
    if (tab !== "source" || !findOpen) return;
    sourceRef.current
      ?.querySelector(`[data-find-index="${activeMatch}"]`)
      ?.scrollIntoView({ block: "center" });
  }, [tab, findOpen, activeMatch, findQuery, findCase]);

  const highlightedSource = useMemo<ReactNode>(() => {
    if (!source) return "";
    if (!findOpen || sourceMatches.length === 0) return source;
    const nodes: ReactNode[] = [];
    let last = 0;
    sourceMatches.forEach((match, i) => {
      if (match.start > last) nodes.push(source.slice(last, match.start));
      nodes.push(
        <mark
          key={i}
          data-find-index={i}
          className={i === activeMatch ? "find-mark find-mark-active" : "find-mark"}
        >
          {source.slice(match.start, match.end)}
        </mark>,
      );
      last = match.end;
    });
    if (last < source.length) nodes.push(source.slice(last));
    return nodes;
  }, [source, findOpen, sourceMatches, activeMatch]);

  const canPreview =
    !!capabilities && (capabilities.input_formats.includes(format) || format === "");

  return (
    <div className="page page-wide" style={{ height: "100%" }}>
      <div className="page-header">
        <h1>{t("readerTitle")}</h1>
        <p>{t("readerSubtitle")}</p>
      </div>

      <div className="row-wrap">
        <Button variant="primary" onClick={() => void browse()}>
          {t("commonChooseFile")}
        </Button>
        {path ? (
          <span className="path" style={{ fontSize: 13, color: "var(--text-secondary)" }}>
            {basename(path)} · <span style={{ direction: "ltr" }}>{path}</span>
          </span>
        ) : null}
        <span style={{ flex: 1 }} />
        {path ? (
          <>
            <Button size="sm" onClick={zoomOut} disabled={zoom <= 0.5} aria-label={t("readerZoomOut")}>
              −
            </Button>
            <span style={{ fontSize: 12, minWidth: 44, textAlign: "center" }}>
              {Math.round(zoom * 100)}%
            </span>
            <Button size="sm" onClick={zoomIn} disabled={zoom >= 2} aria-label={t("readerZoomIn")}>
              +
            </Button>
            <Button size="sm" onClick={() => setZoom(1)} disabled={zoom === 1}>
              {t("readerZoomReset")}
            </Button>
            <Button size="sm" onClick={openFind} aria-label={t("readerFind")}>
              {t("readerFind")} (Ctrl+F)
            </Button>
            <Button size="sm" onClick={() => setFocus((f) => !f)}>
              {focus ? t("readerExitFocus") : t("readerFocusMode")}
            </Button>
          </>
        ) : null}
      </div>

      {findOpen && path ? (
        <div className="find-bar" role="search">
          <input
            ref={findInputRef}
            className="input find-input"
            value={findQuery}
            placeholder={t("readerFindPlaceholder")}
            aria-label={t("readerFind")}
            onChange={(e) => {
              setFindQuery(e.target.value);
              setActiveMatch(0);
            }}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                stepMatch(e.shiftKey ? -1 : 1);
              }
            }}
          />
          <span className="find-count" aria-live="polite">
            {findQuery
              ? matchCount > 0
                ? `${Math.min(activeMatch + 1, matchCount)} / ${matchCount}`
                : t("readerFindNoResults")
              : ""}
          </span>
          <Button
            size="sm"
            onClick={() => stepMatch(-1)}
            disabled={matchCount === 0}
            aria-label={t("readerFindPrev")}
          >
            ↑
          </Button>
          <Button
            size="sm"
            onClick={() => stepMatch(1)}
            disabled={matchCount === 0}
            aria-label={t("readerFindNext")}
          >
            ↓
          </Button>
          <Button
            size="sm"
            variant={findCase ? "primary" : "secondary"}
            onClick={() => {
              setFindCase((v) => !v);
              setActiveMatch(0);
            }}
            aria-pressed={findCase}
            aria-label={t("readerFindCase")}
            title={t("readerFindCase")}
          >
            Aa
          </Button>
          <Button size="sm" variant="ghost" onClick={() => setFindOpen(false)} aria-label={t("commonClose")}>
            ×
          </Button>
        </div>
      ) : null}

      {error ? (
        <div className="banner banner-error" role="alert">
          <div className="banner-body">
            <div className="banner-title">{t("commonError")}</div>
            <p>{error}</p>
          </div>
        </div>
      ) : null}

      {!path ? (
        <div className="card">
          <EmptyState
            title={t("readerNoFile")}
            hint={t("readerNoFileHint")}
            action={
              <Button variant="primary" onClick={() => void browse()}>
                {t("commonChooseFile")}
              </Button>
            }
          />
        </div>
      ) : (
        <>
        {pdfResult ? (
          <div className="card" style={{ marginBottom: 12 }}>
            <div className="row-wrap" style={{ justifyContent: "space-between" }}>
              <h2 className="card-title">{t("readerPdf")}</h2>
              {pdfResult.title ? <span className="muted">{pdfResult.title}</span> : null}
            </div>
            <p className="card-sub" style={{ marginTop: 4 }}>{t("readerPdfHint")}</p>
            {pdfResult.text.trim() === "" && pdfResult.scanned_pages.length === 0 ? (
              <p className="muted" style={{ fontSize: 13, marginTop: 8 }}>
                {t("readerPdfEmpty")}
              </p>
            ) : null}
            {pdfResult.scanned_pages.length > 0 ? (
              <div className="banner" role="note" style={{ marginTop: 12 }}>
                <div className="banner-body">
                  <div className="banner-title">
                    {t("readerPdfScanned")}:{" "}
                    <span dir="ltr">{pdfResult.scanned_pages.join(", ")}</span>
                  </div>
                  <p>
                    {pdfResult.ocr_used
                      ? t("extractScannedOcrFailed")
                      : t("readerPdfOcrHint")}
                  </p>
                  {ocrDiag && !ocrDiag.available ? (
                    <p style={{ marginTop: 8 }}>{t("readerPdfOcrNoEngine")}</p>
                  ) : (
                    <div
                      className="row-wrap"
                      style={{ marginTop: 12, alignItems: "flex-end", gap: 12 }}
                    >
                      <div style={{ minWidth: 220 }}>
                        <OcrLanguageSelect
                          diag={ocrDiag}
                          value={ocrLanguage}
                          onChange={setOcrLanguage}
                          disabled={ocrRunning}
                        />
                      </div>
                      <Button
                        variant="primary"
                        onClick={() => void runPdfOcr()}
                        disabled={ocrRunning || !ocrDiag?.available}
                      >
                        {ocrRunning ? <Spinner /> : null} {t("readerPdfOcr")}
                      </Button>
                    </div>
                  )}
                </div>
              </div>
            ) : null}
            {pdfResult.ocr_used && pdfResult.scanned_pages.length === 0 ? (
              <p className="card-sub" style={{ marginTop: 8 }}>{t("extractOcrUsed")}</p>
            ) : null}
          </div>
        ) : null}
        <div className="reader-shell">
          <Tabs
            tabs={[
              { id: "preview", label: t("readerPreview") },
              {
                id: "source",
                label: pdfResult ? t("readerExtractedText") : t("readerSource"),
              },
            ]}
            active={tab}
            onChange={(id) => setTab(id as "preview" | "source")}
          />
          <div style={{ display: "flex", flex: 1, minHeight: 0, gap: 16, marginTop: 12 }}>
            {!focus ? (
              <aside
                className="card"
                style={{ width: 240, flexShrink: 0, overflowY: "auto", padding: 12 }}
                aria-label={t("readerOutline")}
              >
                <h2 className="section-title">{t("readerOutline")}</h2>
                {headings.length === 0 ? (
                  <p className="muted" style={{ fontSize: 13 }}>
                    {t("readerNoOutline")}
                  </p>
                ) : (
                  <ul className="outline-list">
                    {headings.map((h, i) => (
                      <li key={`${i}-${h}`}>
                        <span className="outline-item">{h}</span>
                      </li>
                    ))}
                  </ul>
                )}
              </aside>
            ) : null}
            <div className="reader-doc" style={{ flex: 1, minWidth: 0 }}>
              {loading ? (
                <div style={{ padding: 40, display: "flex", justifyContent: "center" }}>
                  <Spinner large />
                </div>
              ) : tab === "source" ? (
                <div
                  ref={sourceRef}
                  className="reader-serif"
                  style={{ fontSize: `${1.05 * zoom}em`, overflow: "auto", maxHeight: "100%" }}
                >
                  <pre
                    style={{
                      fontFamily: "var(--font-mono)",
                      fontSize: 13,
                      whiteSpace: "pre-wrap",
                      wordBreak: "break-word",
                      margin: 0,
                    }}
                  >
                    {highlightedSource}
                  </pre>
                  {truncated ? (
                    <p className="muted" style={{ fontSize: 12, marginTop: 12 }}>
                      {t("readerTruncated")}
                    </p>
                  ) : null}
                </div>
              ) : previewHtml ? (
                <iframe
                  title={basename(path)}
                  sandbox=""
                  srcDoc={previewFind.html}
                  style={{ zoom }}
                />
              ) : previewError ? (
                <div style={{ padding: 24 }}>
                  <p className="error-text">{t("readerPreviewUnavailable")}</p>
                  <p className="muted" style={{ fontSize: 13, marginTop: 4 }}>
                    {previewError}
                  </p>
                  <div style={{ marginTop: 12 }}>
                    <Button size="sm" onClick={() => setTab("source")}>
                      {t("readerSource")}
                    </Button>
                  </div>
                </div>
              ) : (
                <div style={{ padding: 24 }}>
                  <p className="muted">{t("readerPreviewUnavailable")}</p>
                  {!canPreview ? (
                    <p className="error-text" style={{ marginTop: 4 }}>
                      {t("convertNoCaps")}
                    </p>
                  ) : null}
                </div>
              )}
            </div>
          </div>
        </div>
        </>
      )}
    </div>
  );
}
