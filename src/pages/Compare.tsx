import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import { api, basename, errMessage } from "../api";
import { pickFile } from "../dialog";
import { useI18n } from "../i18n";
import { useApp } from "../app-context";
import { Button } from "../components/Button";
import { EmptyState } from "../components/EmptyState";
import { SplitPane } from "../components/SplitPane";
import { Spinner } from "../components/Spinner";
import type { DiffResult } from "../api";

/**
 * Render CriticMarkup inline: {++added++}, {--removed--},
 * {~~old~>new~~}, {==highlight==}, {>>comment<<}.
 * Anything unrecognised is shown as plain text.
 */
export function renderCriticMarkup(text: string): ReactNode[] {
  const nodes: ReactNode[] = [];
  const re =
    /\{\+\+([\s\S]*?)\+\+\}|\{--([\s\S]*?)--\}|\{~~([\s\S]*?)~>([\s\S]*?)~~\}|\{==([\s\S]*?)==\}|\{>>([\s\S]*?)<<\}/g;
  let last = 0;
  let m: RegExpExecArray | null;
  let key = 0;
  while ((m = re.exec(text)) !== null) {
    if (m.index > last) nodes.push(text.slice(last, m.index));
    if (m[1] !== undefined) {
      nodes.push(
        <span key={key++} className="diff-added-text">
          {m[1]}
        </span>,
      );
    } else if (m[2] !== undefined) {
      nodes.push(
        <span key={key++} className="diff-removed-text">
          {m[2]}
        </span>,
      );
    } else if (m[3] !== undefined) {
      nodes.push(
        <span key={key++} className="diff-removed-text">
          {m[3]}
        </span>,
      );
      nodes.push(
        <span key={key++} className="diff-added-text">
          {m[4]}
        </span>,
      );
    } else if (m[5] !== undefined) {
      nodes.push(
        <span key={key++} className="diff-moved-text">
          {m[5]}
        </span>,
      );
    } else if (m[6] !== undefined) {
      nodes.push(
        <span key={key++} className="diff-moved-text">
          {m[6]}
        </span>,
      );
    }
    last = m.index + m[0].length;
  }
  if (last < text.length) nodes.push(text.slice(last));
  return nodes;
}

export function Compare() {
  const { t } = useI18n();
  const { pendingDrop, consumeDrop } = useApp();
  const [aPath, setAPath] = useState<string | null>(null);
  const [bPath, setBPath] = useState<string | null>(null);
  const [aText, setAText] = useState<string | null>(null);
  const [bText, setBText] = useState<string | null>(null);
  const [result, setResult] = useState<DiffResult | null>(null);
  const [running, setRunning] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const loadSide = useCallback(async (which: "a" | "b", picked: string) => {
    if (which === "a") {
      setAPath(picked);
      setAText(null);
    } else {
      setBPath(picked);
      setBText(null);
    }
    setResult(null);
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
    try {
      // The engine's diff output is CriticMarkup, which this page renders
      // with added/removed highlighting below.
      const res = await api.runDiff({ a_path: aPath, b_path: bPath, format: "criticmarkup" });
      setResult(res);
    } catch (err) {
      setError(errMessage(err));
    } finally {
      setRunning(false);
    }
  };

  const merged = useMemo(() => (result ? renderCriticMarkup(result.output) : null), [result]);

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
      </div>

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
            <div className="diff-count">
              <div className="diff-count-num" style={{ color: "var(--diff-added)" }}>
                +{result.added}
              </div>
              <div className="diff-count-label">{t("compareAdded")}</div>
            </div>
            <div className="diff-count">
              <div className="diff-count-num" style={{ color: "var(--diff-removed)" }}>
                −{result.removed}
              </div>
              <div className="diff-count-label">{t("compareRemoved")}</div>
            </div>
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
          <h2 className="card-title">{t("compareMerged")}</h2>
          <div className="diff-pane" style={{ border: "1px solid var(--border)", borderRadius: "var(--radius-md)", marginTop: 10 }}>
            {merged}
          </div>
        </section>
      ) : null}
    </div>
  );
}
