import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, basename, errMessage, fileExtension, type DiffResult } from "../api";
import { pickFile, pickSaveFile } from "../dialog";
import { useI18n } from "../i18n";
import { useApp } from "../app-context";
import { Button } from "../components/Button";
import { Checkbox, Input } from "../components/Input";
import { Modal } from "../components/Modal";
import { Select } from "../components/Select";
import { EmptyState } from "../components/EmptyState";
import { SplitPane } from "../components/SplitPane";
import { Spinner } from "../components/Spinner";
import {
  buildCompareReport,
  parseCriticMarkup,
  summarizeSegments,
  type DiffSegment,
} from "../diff";

/** Render parsed CriticMarkup segments with change navigation targets. */
export function renderSegments(segments: DiffSegment[], activeChange: number): ReactNode[] {
  return segments.map((seg, i) => {
    const active = seg.changeIndex !== undefined && seg.changeIndex === activeChange;
    const cls = (base: string) => (active ? `${base} diff-change-active` : base);
    switch (seg.kind) {
      case "added":
        return (
          <span key={i} data-change-index={seg.changeIndex} className={cls("diff-added-text")}>
            {seg.text}
          </span>
        );
      case "removed":
        return (
          <span key={i} data-change-index={seg.changeIndex} className={cls("diff-removed-text")}>
            {seg.text}
          </span>
        );
      case "substitution":
        return (
          <span
            key={i}
            data-change-index={seg.changeIndex}
            className={active ? "diff-change-active" : undefined}
          >
            <span className="diff-removed-text">{seg.oldText}</span>
            <span className="diff-added-text">{seg.newText}</span>
          </span>
        );
      case "highlight":
      case "comment":
        return (
          <span key={i} className="diff-moved-text">
            {seg.text}
          </span>
        );
      default:
        return seg.text;
    }
  });
}

export function Compare() {
  const { t } = useI18n();
  const { pendingDrop, consumeDrop, pushToast } = useApp();
  const [aPath, setAPath] = useState<string | null>(null);
  const [bPath, setBPath] = useState<string | null>(null);
  const [aText, setAText] = useState<string | null>(null);
  const [bText, setBText] = useState<string | null>(null);
  const [result, setResult] = useState<DiffResult | null>(null);
  const [running, setRunning] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [wordLevel, setWordLevel] = useState(true);
  const [author, setAuthor] = useState("");
  const [date, setDate] = useState("");
  const [exportOpen, setExportOpen] = useState(false);
  const [exportFormat, setExportFormat] = useState("docx");
  const [exportDone, setExportDone] = useState<string | null>(null);
  const [activeChange, setActiveChange] = useState(-1);
  const [error, setError] = useState<string | null>(null);
  const mergedRef = useRef<HTMLDivElement>(null);

  const loadSide = useCallback(async (which: "a" | "b", picked: string) => {
    if (which === "a") {
      setAPath(picked);
      setAText(null);
    } else {
      setBPath(picked);
      setBText(null);
    }
    setResult(null);
    setActiveChange(-1);
    const text = await api.readTextFile(picked);
    if (which === "a") setAText(text.content);
    else setBText(text.content);
  }, []);

  const pick = async (which: "a" | "b") => {
    try {
      const picked = await pickFile();
      if (picked) await loadSide(which, picked);
    } catch (err) {
      setError(errMessage(err));
    }
  };

  // Dropped files fill Original then Revised.
  useEffect(() => {
    const dropped = consumeDrop("compare");
    if (!dropped) return;
    void (async () => {
      try {
        if (dropped[0]) await loadSide("a", dropped[0]);
        if (dropped[1]) await loadSide("b", dropped[1]);
      } catch (err) {
        setError(errMessage(err));
      }
    })();
  }, [pendingDrop, consumeDrop, loadSide]);

  const run = async () => {
    if (!aPath || !bPath) return;
    setRunning(true);
    setError(null);
    setResult(null);
    setActiveChange(-1);
    try {
      // The engine's diff output is CriticMarkup, which this page renders
      // with added/removed highlighting below.
      const res = await api.runDiff({
        a_path: aPath,
        b_path: bPath,
        format: "criticmarkup",
        word_level: wordLevel,
        author: author.trim() || null,
        date: date || null,
      });
      setResult(res);
    } catch (err) {
      setError(errMessage(err));
    } finally {
      setRunning(false);
    }
  };

  const segments = useMemo(
    () => (result ? parseCriticMarkup(result.output) : []),
    [result],
  );
  const summary = useMemo(() => summarizeSegments(segments), [segments]);
  const merged = useMemo(
    () => (result ? renderSegments(segments, activeChange) : null),
    [result, segments, activeChange],
  );

  const stepChange = useCallback(
    (delta: number) => {
      if (summary.changes === 0) return;
      setActiveChange((i) => {
        if (i === -1) return delta > 0 ? 0 : summary.changes - 1;
        return (i + delta + summary.changes) % summary.changes;
      });
    },
    [summary.changes],
  );

  // Scroll the active change into view inside the merged pane.
  useEffect(() => {
    if (activeChange < 0) return;
    mergedRef.current
      ?.querySelector(`[data-change-index="${activeChange}"]`)
      ?.scrollIntoView({ block: "center", behavior: "smooth" });
  }, [activeChange]);

  // Alt+ArrowDown / Alt+ArrowUp step through changes.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!e.altKey) return;
      if (e.key === "ArrowDown") {
        e.preventDefault();
        stepChange(1);
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        stepChange(-1);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [stepChange]);

  const exportReport = async () => {
    if (!result || !aPath || !bPath) return;
    try {
      const target = await pickSaveFile("compare-report.md", [
        { name: "Markdown", extensions: ["md"] },
        { name: "Text", extensions: ["txt"] },
      ]);
      if (!target) return;
      const normalize = (p: string) => p.replace(/\\/g, "/").toLowerCase();
      if (normalize(target) === normalize(aPath) || normalize(target) === normalize(bPath)) {
        setError(t("compareExportSameFile"));
        return;
      }
      setExporting(true);
      const markdown = fileExtension(target) !== "txt";
      const report = buildCompareReport(
        {
          originalName: basename(aPath),
          revisedName: basename(bPath),
          date: new Date().toISOString().slice(0, 10),
          blocksAdded: result.added,
          blocksRemoved: result.removed,
          unchanged: result.unchanged,
          modified: result.modified,
          wordsAdded: result.words_added,
          wordsRemoved: result.words_removed,
          segments,
          criticMarkup: result.output,
        },
        markdown,
      );
      await api.writeTextFile(target, report);
      pushToast(t("compareExported"), "success");
    } catch (err) {
      setError(errMessage(err));
    } finally {
      setExporting(false);
    }
  };

  const exportViaEngine = async () => {
    if (!aPath || !bPath) return;
    const extensions: Record<string, string[]> = {
      criticmarkup: ["md", "txt"],
      html: ["html"],
      markdown: ["md"],
      docx: ["docx"],
      json: ["json"],
      pdf: ["pdf"],
    };
    try {
      const target = await pickSaveFile(`diff.${extensions[exportFormat][0]}`, [
        { name: exportFormat, extensions: extensions[exportFormat] },
      ]);
      if (!target) return;
      const normalize = (p: string) => p.replace(/\\/g, "/").toLowerCase();
      if (normalize(target) === normalize(aPath) || normalize(target) === normalize(bPath)) {
        setError(t("compareExportSameFile"));
        return;
      }
      setExporting(true);
      setError(null);
      const res = await api.runDiff({
        a_path: aPath,
        b_path: bPath,
        format: exportFormat,
        word_level: wordLevel,
        author: author.trim() || null,
        date: date || null,
        output_path: target,
      });
      setExportDone(res.output_path ?? target);
      setExportOpen(false);
      pushToast(t("compareExportDone"), "success");
    } catch (err) {
      setError(errMessage(err));
    } finally {
      setExporting(false);
    }
  };

  const summaryCards: { value: string; label: string; color?: string }[] = result
    ? [
        { value: String(summary.changes), label: t("compareChanges") },
        {
          value: `+${result.added}`,
          label: t("compareBlocksAdded"),
          color: "var(--diff-added)",
        },
        {
          value: `−${result.removed}`,
          label: t("compareBlocksRemoved"),
          color: "var(--diff-removed)",
        },
        { value: String(result.modified), label: t("compareModified") },
        { value: String(result.unchanged), label: t("compareUnchanged") },
        {
          value: `+${result.words_added}`,
          label: t("compareWordsAdded"),
          color: "var(--diff-added)",
        },
        {
          value: `−${result.words_removed}`,
          label: t("compareWordsRemoved"),
          color: "var(--diff-removed)",
        },
        { value: String(summary.substitutions), label: t("compareSubstitutions") },
      ]
    : [];

  return (
    <div className="page page-wide" style={{ height: "100%" }}>
      <div className="page-header">
        <h1>{t("compareTitle")}</h1>
        <p>{t("compareSubtitle")}</p>
      </div>

      <div className="row-wrap">
        <Button onClick={() => void pick("a")}>
          {aPath ? basename(aPath) : `${t("compareOriginal")} — ${t("commonChooseFile")}`}
        </Button>
        <Button onClick={() => void pick("b")}>
          {bPath ? basename(bPath) : `${t("compareRevised")} — ${t("commonChooseFile")}`}
        </Button>
        <Button
          variant="primary"
          onClick={() => void run()}
          disabled={!aPath || !bPath || running}
          reason={!aPath || !bPath ? t("compareRunHint") : undefined}
        >
          {running ? <Spinner /> : null}
          {t("compareRun")}
        </Button>
        {result ? (
          <Button onClick={() => void exportReport()} disabled={exporting}>
            {exporting ? <Spinner /> : null}
            {t("compareExport")}
          </Button>
        ) : null}
        <Button
          onClick={() => setExportOpen(true)}
          disabled={!aPath || !bPath || exporting}
          reason={!aPath || !bPath ? t("compareRunHint") : undefined}
        >
          {t("compareExportEngine")}
        </Button>
      </div>

      <section className="card">
        <div className="row-wrap" style={{ alignItems: "end" }}>
          <Checkbox
            label={t("compareWordLevel")}
            hint={t("compareWordLevelHint")}
            checked={wordLevel}
            onChange={setWordLevel}
          />
          <Input
            label={t("compareAuthor")}
            hint={t("compareAuthorHint")}
            value={author}
            onChange={(e) => setAuthor(e.currentTarget.value)}
          />
          <Input
            label={t("compareDate")}
            hint={t("compareDateHint")}
            type="date"
            value={date}
            onChange={(e) => setDate(e.currentTarget.value)}
            style={{ fontVariantNumeric: "tabular-nums" }}
          />
          {result ? (
            <span
              className={result.differs ? "pill pill-warning" : "pill pill-success"}
              aria-live="polite"
              style={{ fontVariantNumeric: "tabular-nums" }}
            >
              {result.differs ? t("compareDiffers") : t("compareIdentical")}
              {result.exit_code !== null
                ? ` · ${t("compareExitCode")}: ${result.exit_code}`
                : ""}
            </span>
          ) : null}
        </div>
        {exportDone ? (
          <p className="muted" style={{ fontSize: 13, marginTop: 10 }} aria-live="polite">
            {t("compareExportDone")} <span className="path">{exportDone}</span>
          </p>
        ) : null}
      </section>

      {error ? (
        <div className="banner banner-error" role="alert">
          <div className="banner-body">
            <div className="banner-title">{t("commonError")}</div>
            <p>{error}</p>
          </div>
        </div>
      ) : null}

      {result ? (
        <section className="card">
          <h2 className="card-title">{t("compareSummary")}</h2>
          <div className="diff-summary-grid" style={{ marginTop: 10 }}>
            {summaryCards.map((card) => (
              <div key={card.label} className="diff-count">
                <div className="diff-count-num" style={card.color ? { color: card.color } : undefined}>
                  {card.value}
                </div>
                <div className="diff-count-label">{card.label}</div>
              </div>
            ))}
          </div>
          <div className="diff-legend" style={{ marginTop: 12 }}>
            <span>
              <span className="diff-swatch" style={{ background: "var(--diff-added-bg)", border: "1px solid var(--diff-added)" }} />
              {t("compareLegendAdded")}
            </span>
            <span>
              <span className="diff-swatch" style={{ background: "var(--diff-removed-bg)", border: "1px solid var(--diff-removed)" }} />
              {t("compareLegendRemoved")}
            </span>
            <span>
              <span className="diff-swatch" style={{ background: "var(--diff-moved-bg)", border: "1px solid var(--diff-moved)" }} />
              {t("compareLegendMoved")}
            </span>
          </div>
        </section>
      ) : null}

      {aPath && bPath ? (
        <div className="card" style={{ flex: 1, minHeight: 320, display: "flex", flexDirection: "column", padding: 0, overflow: "hidden" }}>
          <SplitPane
            first={
              <div style={{ display: "flex", flexDirection: "column", height: "100%" }}>
                <div style={{ padding: "10px 16px", borderBottom: "1px solid var(--border)", fontWeight: 600, fontSize: 13 }}>
                  {t("compareOriginal")}: {basename(aPath)}
                </div>
                <div className="diff-pane" style={{ flex: 1 }}>
                  {aText ?? ""}
                </div>
              </div>
            }
            second={
              <div style={{ display: "flex", flexDirection: "column", height: "100%" }}>
                <div style={{ padding: "10px 16px", borderBottom: "1px solid var(--border)", fontWeight: 600, fontSize: 13 }}>
                  {t("compareRevised")}: {basename(bPath)}
                </div>
                <div className="diff-pane" style={{ flex: 1 }}>
                  {bText ?? ""}
                </div>
              </div>
            }
          />
        </div>
      ) : (
        <div className="card">
          <EmptyState title={t("compareNoResult")} hint={t("compareNoResultHint")} />
        </div>
      )}

      {result ? (
        <section className="card">
          <div className="row-wrap" style={{ alignItems: "center" }}>
            <h2 className="card-title">{t("compareMerged")}</h2>
            <span style={{ flex: 1 }} />
            <span className="find-count" aria-live="polite">
              {summary.changes === 0
                ? t("compareNoChanges")
                : `${Math.max(activeChange + 1, 0)} / ${summary.changes}`}
            </span>
            <Button
              size="sm"
              onClick={() => stepChange(-1)}
              disabled={summary.changes === 0}
              aria-label={t("comparePrevChange")}
            >
              ↑ {t("comparePrevChange")}
            </Button>
            <Button
              size="sm"
              onClick={() => stepChange(1)}
              disabled={summary.changes === 0}
              aria-label={t("compareNextChange")}
            >
              ↓ {t("compareNextChange")}
            </Button>
          </div>
          <div
            ref={mergedRef}
            className="diff-pane"
            style={{
              border: "1px solid var(--border)",
              borderRadius: "var(--radius-md)",
              marginTop: 10,
              maxHeight: 520,
            }}
          >
            {merged}
          </div>
        </section>
      ) : null}

      <Modal
        open={exportOpen}
        title={t("compareExportEngineTitle")}
        onClose={() => setExportOpen(false)}
        footer={
          <>
            <Button onClick={() => setExportOpen(false)}>{t("commonCancel")}</Button>
            <Button
              variant="primary"
              onClick={() => void exportViaEngine()}
              disabled={!aPath || !bPath || exporting}
              reason={!aPath || !bPath ? t("compareRunHint") : undefined}
            >
              {exporting ? <Spinner /> : null} {t("compareExportRun")}
            </Button>
          </>
        }
      >
        <Select
          label={t("compareExportFormat")}
          hint={t("compareExportFormatHint")}
          value={exportFormat}
          onChange={(e) => setExportFormat(e.currentTarget.value)}
          options={[
            { value: "criticmarkup", label: "CriticMarkup" },
            { value: "html", label: "HTML" },
            { value: "markdown", label: "Markdown" },
            { value: "docx", label: "DOCX (tracked changes)" },
            { value: "json", label: "JSON" },
            { value: "pdf", label: "PDF" },
          ]}
        />
        <p className="muted" style={{ fontSize: 13, marginTop: 10 }}>
          {t("compareWordLevel")}: {wordLevel ? "✓" : "—"}
          {author.trim() ? (
            <>
              {" · "}
              {t("compareAuthor")}: {author.trim()}
            </>
          ) : null}
          {date ? (
            <>
              {" · "}
              {t("compareDate")}: <span dir="ltr">{date}</span>
            </>
          ) : null}
        </p>
      </Modal>
    </div>
  );
}
