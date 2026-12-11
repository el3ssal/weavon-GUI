import { useEffect, useState } from "react";
import {
  api,
  basename,
  errMessage,
  jobErrorMessage,
  isTerminalJob,
  pollJob,
  type Job,
} from "../api";
import { useApp } from "../app-context";
import { pickFile, pickSaveFile } from "../dialog";
import { useI18n } from "../i18n";
import { Button } from "../components/Button";
import { EmptyState } from "../components/EmptyState";
import { FileRow } from "../components/FileRow";
import { Input } from "../components/Input";
import { Spinner } from "../components/Spinner";
import { StatusPill } from "../components/StatusPill";
import { IconCopy, IconFolder } from "../components/icons";

interface ChunkItem {
  index: number;
  text: string;
  tokens?: number;
  heading?: string;
  raw: string;
}

/**
 * Parse JSONL (one JSON object per line) into chunk cards.
 * Real Weavon `chunk` schema (verified against weavon 0.2.0):
 * { index, heading_path, markdown, token_estimate, char_count, ... }.
 * The `markdown` / `text` / `content` and `token_estimate` / `tokens` /
 * `token_count` fallbacks keep older/alternate shapes working.
 */
function parseChunks(resultJson: string | null, fallbackText: string | null): ChunkItem[] {
  const source = resultJson ?? fallbackText ?? "";
  const lines = source.split(/\r?\n/).filter((l) => l.trim() !== "");
  const items: ChunkItem[] = [];
  lines.forEach((line, i) => {
    try {
      const obj = JSON.parse(line) as Record<string, unknown>;
      const text =
        typeof obj.markdown === "string"
          ? obj.markdown
          : typeof obj.text === "string"
            ? obj.text
            : typeof obj.content === "string"
              ? obj.content
              : line;
      const tokens =
        typeof obj.token_estimate === "number"
          ? obj.token_estimate
          : typeof obj.tokens === "number"
            ? obj.tokens
            : typeof obj.token_count === "number"
              ? obj.token_count
              : undefined;
      const heading = Array.isArray(obj.heading_path)
        ? (obj.heading_path as unknown[]).filter((h) => typeof h === "string").join(" / ")
        : undefined;
      const index = typeof obj.index === "number" ? obj.index : i;
      items.push({ index, text, tokens, heading: heading || undefined, raw: line });
    } catch {
      items.push({ index: i, text: line, raw: line });
    }
  });
  return items;
}

export function Chunk() {
  const { pushToast, setActiveJobs } = useApp();
  const { t } = useI18n();
  const [path, setPath] = useState<string | null>(null);
  const [maxTokens, setMaxTokens] = useState(512);
  const [overlap, setOverlap] = useState(64);
  const [outputPath, setOutputPath] = useState<string | null>(null);
  const [job, setJob] = useState<Job | null>(null);
  const [chunks, setChunks] = useState<ChunkItem[]>([]);
  const [running, setRunning] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setActiveJobs(job && !isTerminalJob(job) ? 1 : 0);
  }, [job, setActiveJobs]);

  const pick = async () => {
    try {
      const picked = await pickFile();
      if (picked) {
        setPath(picked);
        setJob(null);
        setChunks([]);
        setError(null);
      }
    } catch (err) {
      setError(errMessage(err));
    }
  };

  const pickOutput = async () => {
    try {
      const picked = await pickSaveFile(undefined, [
        { name: "JSONL", extensions: ["jsonl"] },
      ]);
      if (picked) setOutputPath(picked);
    } catch (err) {
      pushToast(errMessage(err), "error");
    }
  };

  const start = async () => {
    if (!path) return;
    setRunning(true);
    setError(null);
    setChunks([]);
    try {
      const submitted = await api.submitChunk({
        input_path: path,
        max_tokens: maxTokens,
        overlap,
        output_path: outputPath,
      });
      setJob(submitted);
      const finished = await pollJob(submitted.id, { onUpdate: setJob });
      if (finished.status === "succeeded") {
        let parsed = parseChunks(finished.result_json, null);
        if (parsed.length === 0 && finished.output_path) {
          // Fall back to reading the output file the engine wrote.
          const file = await api.readTextFile(finished.output_path);
          parsed = parseChunks(null, file.content);
        }
        setChunks(parsed);
      } else {
        setError(finished.error ? jobErrorMessage(finished.error) : t("toastJobFailed"));
      }
    } catch (err) {
      setError(errMessage(err));
    } finally {
      setRunning(false);
    }
  };

  const copyChunk = async (text: string) => {
    try {
      await navigator.clipboard.writeText(text);
      pushToast(t("toastCopied"), "success");
    } catch {
      pushToast(t("toastCopyFailed"), "error");
    }
  };

  const exportJsonl = () => {
    const blob = new Blob([chunks.map((c) => c.raw).join("\n") + "\n"], {
      type: "application/jsonl",
    });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `${basename(path ?? "chunks")}.jsonl`;
    a.click();
    URL.revokeObjectURL(url);
    pushToast(t("chunkExported"), "success");
  };

  return (
    <div className="page">
      <div className="page-header">
        <h1>{t("chunkTitle")}</h1>
        <p>{t("chunkSubtitle")}</p>
      </div>

      <section className="card">
        {path ? (
          <FileRow
            path={path}
            status={job ? <StatusPill status={job.status} /> : null}
            actions={
              <Button size="sm" onClick={() => void pick()}>
                {t("commonChooseFile")}
              </Button>
            }
          />
        ) : (
          <EmptyState
            title={t("chunkNoResult")}
            hint={t("chunkNoResultHint")}
            action={
              <Button variant="primary" onClick={() => void pick()}>
                {t("commonChooseFile")}
              </Button>
            }
          />
        )}
        {error ? <p className="error-text" style={{ marginTop: 10 }}>{error}</p> : null}
        {job?.error ? <p className="error-text" style={{ marginTop: 10 }}>{jobErrorMessage(job.error)}</p> : null}
      </section>

      <section className="card">
        <div className="form-grid">
          <Input
            label={t("chunkMaxTokens")}
            type="number"
            min={1}
            value={maxTokens}
            onChange={(e) => setMaxTokens(Math.max(1, Number(e.currentTarget.value) || 1))}
          />
          <Input
            label={t("chunkOverlap")}
            type="number"
            min={0}
            value={overlap}
            onChange={(e) => setOverlap(Math.max(0, Number(e.currentTarget.value) || 0))}
          />
        </div>
        <div className="field" style={{ marginTop: 12 }}>
          <span className="field-label">{t("chunkOutput")}</span>
          <div className="row-wrap">
            <span className="path" style={{ flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
              {outputPath ?? t("chunkOutputHint")}
            </span>
            <Button size="sm" onClick={() => void pickOutput()}>
              <IconFolder size={14} /> {t("commonBrowse")}
            </Button>
            {outputPath ? (
              <Button size="sm" variant="ghost" onClick={() => setOutputPath(null)}>
                {t("commonRemove")}
              </Button>
            ) : null}
          </div>
        </div>
        <div className="row-wrap" style={{ marginTop: 16 }}>
          <Button
            variant="primary"
            onClick={() => void start()}
            disabled={!path || running}
            reason={!path ? t("chunkStartHint") : undefined}
          >
            {running ? <Spinner /> : null}
            {t("chunkStart")}
          </Button>
          {chunks.length > 0 ? (
            <Button onClick={exportJsonl}>{t("chunkExport")}</Button>
          ) : null}
        </div>
      </section>

      {chunks.length > 0 ? (
        <section>
          <h2 className="section-title">
            {chunks.length} {t("chunkCount")}
          </h2>
          <div className="stack">
            {chunks.map((c) => (
              <article key={c.index} className="chunk-card">
                <div className="chunk-card-head">
                  <span>
                    #{c.index + 1}
                    {c.tokens !== undefined ? ` · ${c.tokens} ${t("chunkTokens")}` : ""}
                  </span>
                  <Button size="sm" variant="ghost" onClick={() => void copyChunk(c.text)}>
                    <IconCopy /> {t("chunkCopy")}
                  </Button>
                </div>
                <div className="chunk-card-text">{c.text}</div>
                {c.heading ? <div className="chunk-card-heading">{c.heading}</div> : null}
              </article>
            ))}
          </div>
        </section>
      ) : job?.status === "succeeded" && !running ? (
        <div className="card">
          <EmptyState title={t("chunkNoResult")} hint={t("chunkNoResultHint")} />
        </div>
      ) : null}

      {job?.log ? (
        <section className="card">
          <h2 className="card-title">{t("historyJobLog")}</h2>
          <pre className="mono-block" style={{ marginTop: 8 }}>
            {job.log}
          </pre>
        </section>
      ) : null}
    </div>
  );
}
