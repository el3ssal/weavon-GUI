import { useCallback, useEffect, useRef, useState } from "react";
import {
  api,
  basename,
  errMessage,
  fileExtension,
  type LiveSession,
} from "../api";
import { useApp } from "../app-context";
import { pickFile, pickSaveFile } from "../dialog";
import { useI18n } from "../i18n";
import { Button } from "../components/Button";
import { Checkbox, Input } from "../components/Input";
import { Select } from "../components/Select";
import { Pill } from "../components/StatusPill";
import { Spinner } from "../components/Spinner";
import { IconExternal, IconFolder, IconLive } from "../components/icons";

/* Live watch / preview (item 11). Sessions are long-lived engine
 * processes owned by the backend: this page starts/stops them and
 * polls their honest state once a second. Preview security facts
 * (no token — any local process can read it; slides loads unpkg)
 * are stated before start, never after. */

const WATCH_TO_FORMATS = ["html", "pdf", "docx", "markdown", "epub", "latex", "plain"];
const PREVIEW_FORMATS = ["html", "pdf", "slides"];

function stateTone(state: LiveSession["state"]) {
  switch (state) {
    case "running":
      return "success" as const;
    case "starting":
    case "stopping":
      return "warning" as const;
    case "failed":
      return "danger" as const;
    default:
      return "muted" as const;
  }
}

export function Live() {
  const { pushToast } = useApp();
  const { t } = useI18n();

  const [sessions, setSessions] = useState<LiveSession[]>([]);
  const [watchInput, setWatchInput] = useState<string | null>(null);
  const [watchOutput, setWatchOutput] = useState<string | null>(null);
  const [watchTo, setWatchTo] = useState("html");
  const [watchInterval, setWatchInterval] = useState("250");
  const [watchStandalone, setWatchStandalone] = useState(true);
  const [watchBusy, setWatchBusy] = useState(false);

  const [previewInput, setPreviewInput] = useState<string | null>(null);
  const [previewFormat, setPreviewFormat] = useState("html");
  const [slidesAck, setSlidesAck] = useState(false);
  const [previewBusy, setPreviewBusy] = useState(false);
  const [stoppingId, setStoppingId] = useState<string | null>(null);

  const mounted = useRef(true);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  const refresh = useCallback(async () => {
    try {
      const list = await api.liveList();
      if (mounted.current) setSessions(list);
    } catch {
      // Outside Tauri (vite dev) there are no sessions to list.
    }
  }, []);

  useEffect(() => {
    void refresh();
    const timer = window.setInterval(() => void refresh(), 1000);
    return () => window.clearInterval(timer);
  }, [refresh]);

  const chooseWatchInput = async () => {
    const path = await pickFile();
    if (!path) return;
    setWatchInput(path);
    setWatchOutput((prev) => prev ?? path.replace(/\.[^.\\/]+$/, `.${watchTo}`));
  };

  const chooseWatchOutput = async () => {
    const path = await pickSaveFile(
      watchInput ? `${basename(watchInput).replace(/\.[^.]+$/, "")}.${watchTo}` : undefined,
    );
    if (path) setWatchOutput(path);
  };

  const startWatch = async () => {
    if (!watchInput || !watchOutput) return;
    const interval = Number.parseInt(watchInterval, 10);
    setWatchBusy(true);
    try {
      await api.liveStartWatch({
        input_path: watchInput,
        output_path: watchOutput,
        from_format: fileExtension(watchInput) || null,
        to_format: watchTo,
        interval_ms: Number.isFinite(interval) ? interval : null,
        standalone: watchStandalone,
      });
      pushToast(t("liveWatchStarted"), "success");
      await refresh();
    } catch (err) {
      pushToast(errMessage(err), "error");
    } finally {
      if (mounted.current) setWatchBusy(false);
    }
  };

  const startPreview = async () => {
    if (!previewInput) return;
    setPreviewBusy(true);
    try {
      const session = await api.liveStartPreview({
        input_path: previewInput,
        from_format: fileExtension(previewInput) || null,
        format: previewFormat,
        acknowledge_network: previewFormat === "slides" ? slidesAck : false,
      });
      pushToast(t("livePreviewStarted"), "success");
      await refresh();
      await api.liveOpenPreview(session.id).catch((err) =>
        pushToast(errMessage(err), "error"),
      );
    } catch (err) {
      pushToast(errMessage(err), "error");
    } finally {
      if (mounted.current) setPreviewBusy(false);
    }
  };

  const stop = async (id: string) => {
    setStoppingId(id);
    try {
      await api.liveStop(id);
      await refresh();
    } catch (err) {
      pushToast(errMessage(err), "error");
    } finally {
      if (mounted.current) setStoppingId(null);
    }
  };

  const openPreview = async (id: string) => {
    try {
      await api.liveOpenPreview(id);
    } catch (err) {
      pushToast(errMessage(err), "error");
    }
  };

  const stateLabel = (state: LiveSession["state"]) =>
    state === "running"
      ? t("liveStateRunning")
      : state === "starting"
        ? t("liveStateStarting")
        : state === "stopping"
          ? t("liveStateStopping")
          : state === "failed"
            ? t("liveStateFailed")
            : t("liveStateExited");

  return (
    <div className="page page-wide">
      <div className="page-header">
        <h1>{t("liveTitle")}</h1>
        <p>{t("liveSubtitle")}</p>
      </div>

      <div className="page-grid">
        <section className="card">
          <h2 className="card-title">{t("liveWatchTitle")}</h2>
          <p className="card-sub" style={{ marginTop: 4 }}>
            {t("liveWatchHint")}
          </p>
          <div className="stack" style={{ marginTop: 12 }}>
            <div className="row-wrap">
              <Button onClick={() => void chooseWatchInput()}>
                <IconFolder /> {t("liveChooseInput")}
              </Button>
              {watchInput ? (
                <span className="path" dir="ltr">
                  {watchInput}
                </span>
              ) : null}
            </div>
            <div className="row-wrap">
              <Button onClick={() => void chooseWatchOutput()} disabled={!watchInput}>
                <IconFolder /> {t("liveChooseOutput")}
              </Button>
              {watchOutput ? (
                <span className="path" dir="ltr">
                  {watchOutput}
                </span>
              ) : null}
            </div>
            <div className="row-wrap">
              <Select
                label={t("liveToFormat")}
                value={watchTo}
                onChange={(e) => setWatchTo(e.currentTarget.value)}
                options={WATCH_TO_FORMATS.map((f) => ({ value: f, label: f }))}
              />
              <Input
                label={t("liveInterval")}
                type="number"
                min={50}
                max={60000}
                step={50}
                value={watchInterval}
                onChange={(e) => setWatchInterval(e.currentTarget.value)}
                hint={t("liveIntervalHint")}
              />
            </div>
            <Checkbox
              label={t("liveStandalone")}
              checked={watchStandalone}
              onChange={setWatchStandalone}
            />
            <div>
              <Button
                variant="primary"
                onClick={() => void startWatch()}
                disabled={!watchInput || !watchOutput || watchBusy}
              >
                {watchBusy ? <Spinner /> : <IconLive />} {t("liveStartWatch")}
              </Button>
            </div>
          </div>
        </section>

        <section className="card">
          <h2 className="card-title">{t("livePreviewTitle")}</h2>
          <p className="card-sub" style={{ marginTop: 4 }}>
            {t("livePreviewHint")}
          </p>
          <div className="banner banner-warning" role="note" style={{ marginTop: 12 }}>
            <div className="banner-body">
              <div className="banner-title">{t("livePreviewSecurityTitle")}</div>
              <p>{t("livePreviewSecurity")}</p>
            </div>
          </div>
          <div className="stack" style={{ marginTop: 12 }}>
            <div className="row-wrap">
              <Button
                onClick={() =>
                  void pickFile().then((path) => path && setPreviewInput(path))
                }
              >
                <IconFolder /> {t("liveChooseInput")}
              </Button>
              {previewInput ? (
                <span className="path" dir="ltr">
                  {previewInput}
                </span>
              ) : null}
            </div>
            <Select
              label={t("livePreviewFormat")}
              value={previewFormat}
              onChange={(e) => setPreviewFormat(e.currentTarget.value)}
              options={PREVIEW_FORMATS.map((f) => ({
                value: f,
                label: t(
                  f === "html"
                    ? "liveFormatHtml"
                    : f === "pdf"
                      ? "liveFormatPdf"
                      : "liveFormatSlides",
                ),
              }))}
            />
            {previewFormat === "pdf" ? (
              <p className="muted" style={{ fontSize: 13 }}>
                {t("livePdfNoSync")}
              </p>
            ) : null}
            {previewFormat === "slides" ? (
              <>
                <div className="banner banner-warning" role="note">
                  <div className="banner-body">
                    <p>{t("liveSlidesNetwork")}</p>
                  </div>
                </div>
                <Checkbox
                  label={t("liveSlidesAck")}
                  checked={slidesAck}
                  onChange={setSlidesAck}
                />
              </>
            ) : null}
            <div>
              <Button
                variant="primary"
                onClick={() => void startPreview()}
                disabled={
                  !previewInput ||
                  previewBusy ||
                  (previewFormat === "slides" && !slidesAck)
                }
              >
                {previewBusy ? <Spinner /> : <IconLive />} {t("liveStartPreview")}
              </Button>
            </div>
          </div>
        </section>
      </div>

      <section className="card" style={{ marginTop: 16 }}>
        <h2 className="card-title">{t("liveSessions")}</h2>
        {sessions.length === 0 ? (
          <p className="muted" style={{ marginTop: 8, fontSize: 13 }}>
            {t("liveNoSessions")}
          </p>
        ) : (
          <div className="stack" style={{ marginTop: 12 }}>
            {sessions.map((session) => (
              <div key={session.id} className="file-row" style={{ alignItems: "flex-start" }}>
                <div className="file-row-main">
                  <div className="file-row-name">
                    {session.kind === "watch" ? t("liveWatchTitle") : t("livePreviewTitle")}
                    {" · "}
                    {basename(session.input_path)}
                    {session.format ? ` · ${session.format}` : ""}
                  </div>
                  <div className="file-row-meta">
                    <span dir="ltr">{session.input_path}</span>
                    {session.output_path ? (
                      <>
                        {" → "}
                        <span dir="ltr">{session.output_path}</span>
                      </>
                    ) : null}
                  </div>
                  {session.url ? (
                    <div className="file-row-meta" dir="ltr">
                      {session.url}
                    </div>
                  ) : null}
                  {session.kind === "watch" ? (
                    <div className="file-row-meta">
                      {t("liveRebuilds")}: {session.rebuild_count}
                      {session.last_event ? ` · ${session.last_event}` : ""}
                    </div>
                  ) : session.last_event ? (
                    <div className="file-row-meta">{session.last_event}</div>
                  ) : null}
                  {session.last_error ? (
                    <div className="error-text" style={{ fontSize: 13 }}>
                      {session.last_error}
                    </div>
                  ) : null}
                  {session.state === "exited" && session.exit_code !== null ? (
                    <div className="file-row-meta">
                      {t("liveExitCode")}: {session.exit_code}
                    </div>
                  ) : null}
                  {session.log_tail.length > 0 ? (
                    <pre
                      dir="ltr"
                      style={{
                        marginTop: 8,
                        fontSize: 12,
                        whiteSpace: "pre-wrap",
                        wordBreak: "break-word",
                      }}
                    >
                      {session.log_tail.slice(-6).join("\n")}
                    </pre>
                  ) : null}
                </div>
                <div className="file-row-actions">
                  <Pill tone={stateTone(session.state)}>{stateLabel(session.state)}</Pill>
                  {session.kind === "preview" && session.state === "running" ? (
                    <Button size="sm" onClick={() => void openPreview(session.id)}>
                      <IconExternal /> {t("liveOpenPreview")}
                    </Button>
                  ) : null}
                  {session.state === "running" || session.state === "starting" ? (
                    <Button
                      size="sm"
                      variant="danger"
                      disabled={stoppingId === session.id}
                      onClick={() => void stop(session.id)}
                    >
                      {stoppingId === session.id ? <Spinner /> : null} {t("liveStop")}
                    </Button>
                  ) : null}
                </div>
              </div>
            ))}
          </div>
        )}
      </section>
    </div>
  );
}
