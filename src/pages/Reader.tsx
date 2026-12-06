import { useCallback, useEffect, useRef, useState } from "react";
import {
  api,
  basename,
  errMessage,
  guessFormatFromPath,
  wordCount,
} from "../api";
import { useApp } from "../app-context";
import { pickFile } from "../dialog";
import { useI18n } from "../i18n";
import { Button } from "../components/Button";
import { EmptyState } from "../components/EmptyState";
import { Spinner } from "../components/Spinner";
import { Tabs } from "../components/Tabs";

export function Reader() {
  const { capabilities, consumeReaderPath, setStatusInfo } = useApp();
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
  const [zoom, setZoom] = useState(1);
  const [focus, setFocus] = useState(false);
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
      const fmt = guessFormatFromPath(filePath);
      setFormat(fmt);
      try {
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
    // Only on mount / when the reader is first shown.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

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

  const zoomIn = () => setZoom((z) => Math.min(2, +(z + 0.1).toFixed(2)));
  const zoomOut = () => setZoom((z) => Math.max(0.5, +(z - 0.1).toFixed(2)));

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
            <Button size="sm" onClick={() => setFocus((f) => !f)}>
              {focus ? t("readerExitFocus") : t("readerFocusMode")}
            </Button>
          </>
        ) : null}
      </div>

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
        <div className="reader-shell">
          <Tabs
            tabs={[
              { id: "preview", label: t("readerPreview") },
              { id: "source", label: t("readerSource") },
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
                    {source ?? ""}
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
                  srcDoc={previewHtml}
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
      )}
    </div>
  );
}
