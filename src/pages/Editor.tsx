import { useCallback, useEffect, useRef, useState } from "react";
import {
  api,
  basename,
  errMessage,
  jobErrorMessage,
  pollJob,
  wordCount,
  type CitationKey,
  type DocumentContent,
  type EngineDiagnostic,
  type FrontmatterField,
  type Heading,
  type Job,
  type LiveSession,
  type SnapshotInfo,
} from "../api";
import { useApp } from "../app-context";
import { pickFile, pickFiles, pickFolder, pickSaveFile } from "../dialog";
import { useI18n } from "../i18n";
import { Button } from "../components/Button";
import { EmptyState } from "../components/EmptyState";
import { Checkbox, Input, TextArea } from "../components/Input";
import { DiagnosticsView } from "../components/DiagnosticsView";
import { Modal } from "../components/Modal";
import { Spinner } from "../components/Spinner";
import { SplitPane } from "../components/SplitPane";
import { StatusPill } from "../components/StatusPill";
import { IconClose } from "../components/icons";

type SaveStatus = "idle" | "saving" | "saved" | "error";

export function Editor() {
  const { pushToast, setStatusInfo, setActiveJobs, pendingDrop, consumeDrop } = useApp();
  const { t } = useI18n();

  const [path, setPath] = useState<string | null>(null);
  const [content, setContent] = useState("");
  const [savedContent, setSavedContent] = useState("");
  const [docHash, setDocHash] = useState<string | null>(null);
  const [saveStatus, setSaveStatus] = useState<SaveStatus>("idle");
  const [savedAt, setSavedAt] = useState<string | null>(null);
  const [previewHtml, setPreviewHtml] = useState<string | null>(null);
  const [previewError, setPreviewError] = useState<string | null>(null);
  /* Diagrams/charts in the preview (item 14), opt-in; external
   * chart data is refused by the backend here (Convert consent). */
  const [previewDiagrams, setPreviewDiagrams] = useState(false);
  const [previewCharts, setPreviewCharts] = useState(false);
  const [previewDiagnostics, setPreviewDiagnostics] = useState<EngineDiagnostic[]>([]);
  const [outline, setOutline] = useState<Heading[]>([]);
  const [outlineError, setOutlineError] = useState<string | null>(null);
  const [fmFields, setFmFields] = useState<FrontmatterField[]>([]);
  const [fmLoaded, setFmLoaded] = useState(false);
  const [fmSaving, setFmSaving] = useState(false);
  const [snapshots, setSnapshots] = useState<SnapshotInfo[] | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [truncated, setTruncated] = useState(false);
  /* Partial/lossy load (over cap or non-UTF-8): never editable,
   * never autosaved over the original (APP-1/FE-1). */
  const [readOnly, setReadOnly] = useState(false);
  /* File the user asked to open while edits are unsaved (FE-2). */
  const [pendingOpen, setPendingOpen] = useState<string | null>(null);
  const [snapshotBusy, setSnapshotBusy] = useState(false);
  const [restoreTarget, setRestoreTarget] = useState<SnapshotInfo | null>(null);
  const [restoreBusy, setRestoreBusy] = useState(false);

  const [mergeOpen, setMergeOpen] = useState(false);
  const [mergeFiles, setMergeFiles] = useState<string[]>([]);
  const [mergeSeparator, setMergeSeparator] = useState("\n\n---\n\n");
  const [mergeOutput, setMergeOutput] = useState<string | null>(null);
  const [mergeJob, setMergeJob] = useState<Job | null>(null);
  const [mergeRunning, setMergeRunning] = useState(false);

  const [splitOpen, setSplitOpen] = useState(false);
  const [splitLevel, setSplitLevel] = useState(2);
  const [splitDir, setSplitDir] = useState<string | null>(null);
  const [splitJob, setSplitJob] = useState<Job | null>(null);
  const [splitRunning, setSplitRunning] = useState(false);

  const [bibPath, setBibPath] = useState<string | null>(null);
  const [citeKeys, setCiteKeys] = useState<CitationKey[] | null>(null);
  const [citeLoading, setCiteLoading] = useState(false);
  const [citeError, setCiteError] = useState<string | null>(null);
  const [citeLine, setCiteLine] = useState("");
  const [citeBusyKey, setCiteBusyKey] = useState<string | null>(null);

  const loadToken = useRef(0);
  const savingRef = useRef(false);
  /* Latest editor state for unmount flush / async guards. */
  const stateRef = useRef({ path, content, savedContent, docHash, readOnly });
  stateRef.current = { path, content, savedContent, docHash, readOnly };
  const dirty = path !== null && !readOnly && content !== savedContent;
  /* flushSave is defined below the live-preview callbacks. */
  const flushSaveRef = useRef<() => Promise<boolean>>(async () => true);

  /* Live preview (item 11): engine preview session for the open
   * file, with editor→preview scroll sync on cursor move and a
   * preview→editor cursor readout. The session is backend-owned;
   * leaving this page does not stop it (stop here or in Live). */
  const [liveSession, setLiveSession] = useState<LiveSession | null>(null);
  // The editor path the session was started for (the backend
  // canonicalizes its own copy, so compare against this).
  const [liveForPath, setLiveForPath] = useState<string | null>(null);
  const [liveBusy, setLiveBusy] = useState(false);
  const [liveCursorLine, setLiveCursorLine] = useState<number | null>(null);
  const liveSyncTimer = useRef<number | undefined>(undefined);
  const liveLastLine = useRef(0);

  const toggleLivePreview = useCallback(async () => {
    if (!path) return;
    // The preview session reads the file from disk: flush first so
    // it cannot show (or sync against) a stale version.
    if (!(await flushSaveRef.current())) return;
    setLiveBusy(true);
    try {
      if (liveSession && liveForPath === path && liveSession.state === "running") {
        await api.liveStop(liveSession.id);
        setLiveSession(null);
        setLiveForPath(null);
        setLiveCursorLine(null);
      } else {
        const session = await api.liveStartPreview({
          input_path: path,
          from_format: "markdown",
          format: "html",
          acknowledge_network: false,
        });
        setLiveSession(session);
        setLiveForPath(path);
        await api.liveOpenPreview(session.id);
      }
    } catch (err) {
      pushToast(errMessage(err), "error");
    } finally {
      setLiveBusy(false);
    }
  }, [path, liveSession, liveForPath, pushToast]);

  const syncLiveLine = useCallback(
    (textarea: HTMLTextAreaElement) => {
      if (!liveSession || liveSession.state !== "running") return;
      const upto = textarea.value.slice(0, textarea.selectionStart ?? 0);
      const line = upto.split("\n").length;
      if (line === liveLastLine.current) return;
      liveLastLine.current = line;
      window.clearTimeout(liveSyncTimer.current);
      liveSyncTimer.current = window.setTimeout(() => {
        void api.liveSyncLine(liveSession.id, line).catch(() => undefined);
      }, 250);
    },
    [liveSession],
  );

  useEffect(() => {
    if (!liveSession || liveSession.state !== "running") return;
    const timer = window.setInterval(() => {
      void api
        .liveCursor(liveSession.id)
        .then((cursor) => setLiveCursorLine(cursor.line))
        .catch(() => undefined);
    }, 2000);
    return () => window.clearInterval(timer);
  }, [liveSession]);

  const loadOutline = useCallback(async (filePath: string) => {
    try {
      setOutline(await api.getDocumentOutline(filePath));
      setOutlineError(null);
    } catch (err) {
      setOutlineError(errMessage(err));
    }
  }, []);

  const loadFrontmatter = useCallback(async (filePath: string) => {
    setFmLoaded(false);
    try {
      const fm = await api.parseFrontmatter(filePath);
      setFmFields(fm.fields);
    } catch {
      setFmFields([]);
    } finally {
      setFmLoaded(true);
    }
  }, []);

  const loadSnapshots = useCallback(async (filePath: string) => {
    try {
      setSnapshots(await api.listSnapshots(filePath));
    } catch (err) {
      pushToast(errMessage(err), "error");
    }
  }, [pushToast]);

  const applyDocument = useCallback((doc: DocumentContent) => {
    setContent(doc.content);
    setSavedContent(doc.content);
    setDocHash(doc.hash);
    setTruncated(doc.truncated);
    setReadOnly(doc.read_only);
    setSaveStatus("idle");
  }, []);

  const loadFileNow = useCallback(
    async (filePath: string) => {
      const token = ++loadToken.current;
      setPath(filePath);
      setLoading(true);
      setError(null);
      setPreviewHtml(null);
      setPreviewError(null);
      try {
        const doc = await api.getDocument(filePath);
        if (loadToken.current !== token) return;
        applyDocument(doc);
        setSavedAt(new Date().toLocaleTimeString());
        void loadOutline(filePath);
        void loadFrontmatter(filePath);
        void loadSnapshots(filePath);
      } catch (err) {
        if (loadToken.current !== token) return;
        setError(errMessage(err));
      } finally {
        if (loadToken.current === token) setLoading(false);
      }
    },
    [applyDocument, loadOutline, loadFrontmatter, loadSnapshots],
  );

  /* Save pending edits now; resolves false (and toasts) when the
   * save is refused, e.g. the file changed on disk (FE-2). */
  const flushSave = useCallback(async (): Promise<boolean> => {
    const cur = stateRef.current;
    if (!cur.path || cur.readOnly || cur.content === cur.savedContent) return true;
    if (!cur.docHash || savingRef.current) return false;
    savingRef.current = true;
    setSaveStatus("saving");
    try {
      const hash = await api.saveDocument(cur.path, cur.content, cur.docHash);
      if (stateRef.current.path === cur.path) {
        setDocHash(hash);
        setSavedContent(cur.content);
        setSavedAt(new Date().toLocaleTimeString());
        setSaveStatus("saved");
      }
      return true;
    } catch (err) {
      setSaveStatus("error");
      pushToast(`${t("editorSaveFailed")}: ${errMessage(err)}`, "error");
      return false;
    } finally {
      savingRef.current = false;
    }
  }, [pushToast, t]);

  flushSaveRef.current = flushSave;

  /* Opening another file with unsaved edits asks first instead of
   * silently discarding them when the autosave timer is cancelled. */
  const loadFile = useCallback(
    (filePath: string) => {
      const cur = stateRef.current;
      if (
        cur.path &&
        cur.path !== filePath &&
        !cur.readOnly &&
        cur.content !== cur.savedContent
      ) {
        setPendingOpen(filePath);
        return;
      }
      void loadFileNow(filePath);
    },
    [loadFileNow],
  );

  /* Leaving the page flushes a pending autosave instead of
   * cancelling it with the timer cleanup. */
  useEffect(
    () => () => {
      const cur = stateRef.current;
      if (cur.path && !cur.readOnly && cur.docHash && cur.content !== cur.savedContent) {
        void api
          .saveDocument(cur.path, cur.content, cur.docHash)
          .catch((err: unknown) =>
            pushToast(`${t("editorSaveFailed")}: ${errMessage(err)}`, "error"),
          );
      }
    },
    [pushToast, t],
  );

  // A Markdown file dropped on the window opens here.
  useEffect(() => {
    const dropped = consumeDrop("editor");
    if (dropped?.[0]) loadFile(dropped[0]);
  }, [pendingDrop, consumeDrop, loadFile]);

  const browse = async () => {
    try {
      const picked = await pickFile([{ name: "Markdown", extensions: ["md", "markdown"] }]);
      if (picked) loadFile(picked);
    } catch (err) {
      setError(errMessage(err));
    }
  };

  /* Word count in the status bar. */
  useEffect(() => {
    setStatusInfo({ wordCount: path ? wordCount(content) : null, format: path ? "md" : null });
  }, [content, path, setStatusInfo]);
  useEffect(() => () => setStatusInfo({}), [setStatusInfo]);

  /* Autosave ~1.5s after the last keystroke, only when changed.
   * Read-only (partial/lossy) documents never autosave, and every
   * save carries the loaded hash so an external edit is refused
   * instead of clobbered (APP-1/FE-1/FE-2). */
  useEffect(() => {
    if (!path || readOnly || !docHash) return;
    if (content === savedContent) return;
    setSaveStatus("idle");
    const timer = window.setTimeout(() => {
      void flushSave();
    }, 1500);
    return () => window.clearTimeout(timer);
  }, [content, savedContent, path, readOnly, docHash, flushSave]);

  /* Live preview, debounced ~800ms. */
  useEffect(() => {
    if (!path) return;
    const timer = window.setTimeout(() => {
      if (!content.trim()) {
        setPreviewHtml(null);
        setPreviewError(null);
        setPreviewDiagnostics([]);
        return;
      }
      /* The `md` alias draws no diagrams/charts (verified live
       * v0.3.0), so the opt-in preview renders as `markdown`;
       * with both off the render is exactly as before. */
      const draw = previewDiagrams || previewCharts;
      api
        .renderMarkdownText(
          content,
          draw ? "markdown" : "md",
          previewDiagrams,
          previewCharts,
        )
        .then((r) => {
          setPreviewHtml(r.html);
          setPreviewDiagnostics(r.diagnostics ?? []);
          setPreviewError(null);
        })
        .catch((err: unknown) => {
          setPreviewError(errMessage(err));
          setPreviewDiagnostics([]);
        });
    }, 800);
    return () => window.clearTimeout(timer);
  }, [content, path, previewDiagrams, previewCharts]);

  const runningJobs = (mergeRunning ? 1 : 0) + (splitRunning ? 1 : 0);
  useEffect(() => {
    setActiveJobs(runningJobs);
  }, [runningJobs, setActiveJobs]);

  const moveHeading = async (heading: Heading, up: boolean) => {
    if (!path || readOnly) return;
    if (!(await flushSave())) return;
    try {
      const doc = await api.moveHeadingBlock(path, heading.line, up);
      applyDocument(doc);
      void loadOutline(path);
      pushToast(t("editorSaved"), "success");
    } catch (err) {
      pushToast(errMessage(err), "error");
    }
  };

  const updateFmField = (index: number, patch: Partial<FrontmatterField>) => {
    setFmFields((prev) => prev.map((f, i) => (i === index ? { ...f, ...patch } : f)));
  };

  const saveFm = async () => {
    if (!path || readOnly) return;
    if (!(await flushSave())) return;
    setFmSaving(true);
    try {
      const ok = await api.saveFrontmatter(path, fmFields);
      if (!ok) throw new Error(t("editorSaveFailed"));
      const doc = await api.getDocument(path);
      applyDocument(doc);
      pushToast(t("editorFrontmatterSaved"), "success");
    } catch (err) {
      pushToast(errMessage(err), "error");
    } finally {
      setFmSaving(false);
    }
  };

  const createSnap = async () => {
    if (!path) return;
    setSnapshotBusy(true);
    try {
      const snap = await api.createSnapshot(path);
      setSnapshots((prev) => (prev ? [snap, ...prev] : [snap]));
      pushToast(t("editorSnapshotCreated"), "success");
    } catch (err) {
      pushToast(errMessage(err), "error");
    } finally {
      setSnapshotBusy(false);
    }
  };

  const doRestore = async () => {
    if (!restoreTarget || !path) return;
    setRestoreBusy(true);
    try {
      const ok = await api.restoreSnapshot(restoreTarget.id);
      if (!ok) throw new Error(t("editorSaveFailed"));
      setRestoreTarget(null);
      await loadFileNow(path);
      pushToast(t("editorRestored"), "success");
    } catch (err) {
      pushToast(errMessage(err), "error");
    } finally {
      setRestoreBusy(false);
    }
  };

  const runMerge = async () => {
    if (mergeFiles.length === 0 || !mergeOutput) return;
    setMergeRunning(true);
    setMergeJob(null);
    try {
      const job = await api.submitMerge({
        input_paths: mergeFiles,
        output_path: mergeOutput,
        separator: mergeSeparator,
      });
      const done = await pollJob(job.id, { onUpdate: setMergeJob });
      setMergeJob(done);
      if (done.status === "succeeded") pushToast(t("editorMergeDone"), "success");
      else pushToast(done.error ? jobErrorMessage(done.error) : t("toastJobFailed"), "error");
    } catch (err) {
      pushToast(errMessage(err), "error");
    } finally {
      setMergeRunning(false);
    }
  };

  const runSplit = async () => {
    if (!path || !splitDir) return;
    if (!(await flushSave())) return;
    setSplitRunning(true);
    setSplitJob(null);
    try {
      const job = await api.submitSplit({
        input_path: path,
        level: splitLevel,
        output_dir: splitDir,
      });
      const done = await pollJob(job.id, { onUpdate: setSplitJob });
      setSplitJob(done);
      if (done.status === "succeeded") pushToast(t("editorSplitDone"), "success");
      else pushToast(done.error ? jobErrorMessage(done.error) : t("toastJobFailed"), "error");
    } catch (err) {
      pushToast(errMessage(err), "error");
    } finally {
      setSplitRunning(false);
    }
  };

  const pickBib = async () => {
    try {
      const picked = await pickFile([{ name: "BibTeX", extensions: ["bib"] }]);
      if (!picked) return;
      setBibPath(picked);
      setCiteLoading(true);
      setCiteError(null);
      try {
        setCiteKeys(await api.citationKeys(picked));
      } catch (err) {
        setCiteError(errMessage(err));
        setCiteKeys(null);
      } finally {
        setCiteLoading(false);
      }
    } catch (err) {
      setCiteError(errMessage(err));
    }
  };

  const insertCitation = async (key: string) => {
    if (!path || readOnly) return;
    if (!(await flushSave())) return;
    setCiteBusyKey(key);
    try {
      const line = citeLine.trim() === "" ? null : Math.max(1, Number(citeLine) || 1);
      const result = await api.insertCitation(path, key, line);
      if (!result.inserted) {
        pushToast(t("citeAlreadyPresent"), "info");
        return;
      }
      // The backend wrote the file; reload so hash + preview stay in sync.
      const doc = await api.getDocument(path);
      applyDocument(doc);
      void loadOutline(path);
      pushToast(t("citeInserted"), "success");
    } catch (err) {
      pushToast(errMessage(err), "error");
    } finally {
      setCiteBusyKey(null);
    }
  };

  const saveLabel =
    saveStatus === "saving"
      ? t("editorSaving")
      : saveStatus === "saved"
        ? `${t("editorSaved")}${savedAt ? ` ${savedAt}` : ""}`
        : saveStatus === "error"
          ? t("editorSaveFailed")
          : dirty
            ? t("editorUnsavedTitle")
            : savedAt
              ? `${t("editorSaved")} ${savedAt}`
              : "";

  return (
    <div className="page page-wide" style={{ height: "100%" }}>
      <div className="page-header">
        <h1>{t("editorTitle")}</h1>
        <p>{t("editorSubtitle")}</p>
      </div>

      <div className="row-wrap">
        <Button variant="primary" onClick={() => void browse()}>
          {t("editorOpenFile")}
        </Button>
        {path ? (
          <span className="path" style={{ fontSize: 13, color: "var(--text-secondary)" }}>
            {basename(path)} · <span style={{ direction: "ltr" }}>{path}</span>
          </span>
        ) : null}
        <span style={{ flex: 1 }} />
        {path ? (
          <>
            <span className="muted" style={{ fontSize: 12 }}>
              {saveLabel}
              {docHash ? ` · ${docHash.slice(0, 8)}` : ""}
              {` · ${wordCount(content)} ${t("editorWords")}`}
            </span>
            <Button size="sm" onClick={() => void toggleLivePreview()} disabled={liveBusy}>
              {liveBusy ? <Spinner /> : null}{" "}
              {liveSession && liveForPath === path && liveSession.state === "running"
                ? t("liveEditorStop")
                : t("liveEditorPreview")}
            </Button>
            {liveSession && liveForPath === path && liveCursorLine ? (
              <span className="muted" style={{ fontSize: 12 }}>
                {t("liveEditorCursor")}: {liveCursorLine}
              </span>
            ) : null}
            <Button size="sm" onClick={() => setMergeOpen(true)} disabled={mergeRunning}>
              {t("editorMerge")}
            </Button>
            <Button size="sm" onClick={() => setSplitOpen(true)} disabled={splitRunning}>
              {t("editorSplit")}
            </Button>
          </>
        ) : null}
      </div>

      {error ? (
        <div className="banner banner-error" role="alert" style={{ marginTop: 12 }}>
          <div className="banner-body">
            <div className="banner-title">{t("commonError")}</div>
            <p>{error}</p>
          </div>
        </div>
      ) : null}

      {!path ? (
        <div className="card" style={{ marginTop: 12 }}>
          <EmptyState
            title={t("editorNoFile")}
            hint={t("editorNoFileHint")}
            action={
              <Button variant="primary" onClick={() => void browse()}>
                {t("editorOpenFile")}
              </Button>
            }
          />
        </div>
      ) : loading ? (
        <div style={{ padding: 40, display: "flex", justifyContent: "center" }}>
          <Spinner large />
        </div>
      ) : (
        <>
          <div style={{ height: 480, marginTop: 12 }}>
            <SplitPane
              first={
                <div className="card" style={{ height: "100%", display: "flex", flexDirection: "column" }}>
                  <h2 className="card-title">{t("editorEditor")}</h2>
                  <textarea
                    className="textarea"
                    style={{ flex: 1, minHeight: 0, fontFamily: "var(--font-mono)", resize: "none" }}
                    value={content}
                    readOnly={readOnly}
                    onChange={(e) => {
                      setContent(e.currentTarget.value);
                      syncLiveLine(e.currentTarget);
                    }}
                    onSelect={(e) => syncLiveLine(e.currentTarget)}
                    onClick={(e) => syncLiveLine(e.currentTarget)}
                    onKeyUp={(e) => syncLiveLine(e.currentTarget)}
                    dir="auto"
                    aria-label={t("editorEditor")}
                  />
                  {readOnly ? (
                    <p className="muted" role="note" style={{ fontSize: 12, marginTop: 8 }}>
                      {t(truncated ? "editorTruncated" : "editorReadOnlyEncoding")}
                    </p>
                  ) : null}
                </div>
              }
              second={
                <div className="card reader-doc" style={{ height: "100%", display: "flex", flexDirection: "column" }}>
                  <div className="row-wrap" style={{ alignItems: "center" }}>
                    <h2 className="card-title" style={{ margin: 0 }}>{t("editorPreview")}</h2>
                    <span style={{ flex: 1 }} />
                    <Checkbox
                      label={t("editorDiagrams")}
                      checked={previewDiagrams}
                      onChange={setPreviewDiagrams}
                    />
                    <Checkbox
                      label={t("editorCharts")}
                      checked={previewCharts}
                      onChange={setPreviewCharts}
                    />
                  </div>
                  {previewDiagrams || previewCharts ? (
                    <p className="field-hint" role="note" style={{ marginTop: 6 }}>
                      {t("editorDiagramsHint")}
                    </p>
                  ) : null}
                  {previewDiagnostics.length > 0 ? (
                    <div style={{ marginTop: 8 }}>
                      <DiagnosticsView diagnostics={previewDiagnostics} />
                    </div>
                  ) : null}
                  {previewError ? (
                    <div style={{ padding: 12 }}>
                      <p className="error-text">{t("editorPreviewError")}</p>
                      <p className="muted" style={{ fontSize: 13 }}>{previewError}</p>
                    </div>
                  ) : previewHtml ? (
                    <iframe title={t("editorPreview")} sandbox="" srcDoc={previewHtml} style={{ flex: 1, width: "100%", border: "none", minHeight: 0 }} />
                  ) : (
                    <p className="muted" style={{ padding: 12, fontSize: 13 }}>
                      {t("editorPreview")}
                    </p>
                  )}
                </div>
              }
            />
          </div>

          <div className="page-grid" style={{ marginTop: 16 }}>
            <section className="card">
              <h2 className="card-title">{t("editorOutline")}</h2>
              {outlineError ? (
                <p className="error-text" style={{ marginTop: 8 }}>{outlineError}</p>
              ) : outline.length === 0 ? (
                <p className="muted" style={{ fontSize: 13, marginTop: 8 }}>{t("editorNoOutline")}</p>
              ) : (
                <div className="stack" style={{ marginTop: 10 }}>
                  {outline.map((h, i) => (
                    <div key={`${h.line}-${h.title}`} className="file-row">
                      <div className="file-row-main">
                        <div className="file-row-name">
                          {"#".repeat(Math.max(1, Math.min(6, h.level)))} {h.title}
                        </div>
                        <div className="file-row-meta">
                          {t("commonLines")}: {h.line}
                        </div>
                      </div>
                      <div className="file-row-actions">
                        <Button size="sm" variant="ghost" disabled={i === 0 || readOnly} onClick={() => void moveHeading(h, true)} aria-label={t("editorMoveUp")}>
                          ↑
                        </Button>
                        <Button size="sm" variant="ghost" disabled={i === outline.length - 1 || readOnly} onClick={() => void moveHeading(h, false)} aria-label={t("editorMoveDown")}>
                          ↓
                        </Button>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </section>

            <section className="card">
              <h2 className="card-title">{t("editorFrontmatter")}</h2>
              <p className="card-sub">{t("editorFrontmatterHint")}</p>
              {!fmLoaded ? (
                <div style={{ padding: 16 }}><Spinner /></div>
              ) : fmFields.length === 0 ? (
                <p className="muted" style={{ fontSize: 13, marginTop: 8 }}>{t("editorNoFrontmatter")}</p>
              ) : (
                <div className="stack" style={{ marginTop: 10 }}>
                  {fmFields.map((f, i) => (
                    <div key={i} className="row-wrap">
                      <Input
                        label={t("editorKey")}
                        value={f.key}
                        onChange={(e) => updateFmField(i, { key: e.currentTarget.value })}
                      />
                      <Input
                        label={t("editorValue")}
                        value={f.value}
                        onChange={(e) => updateFmField(i, { value: e.currentTarget.value })}
                      />
                      <Button size="sm" variant="ghost" onClick={() => setFmFields((prev) => prev.filter((_, j) => j !== i))} aria-label={t("commonRemove")}>
                        <IconClose />
                      </Button>
                    </div>
                  ))}
                </div>
              )}
              <div className="row-wrap" style={{ marginTop: 12 }}>
                <Button size="sm" disabled={readOnly} onClick={() => setFmFields((prev) => [...prev, { key: "", value: "" }])}>
                  {t("editorAddField")}
                </Button>
                <Button size="sm" variant="primary" onClick={() => void saveFm()} disabled={fmSaving || !fmLoaded || readOnly}>
                  {fmSaving ? <Spinner /> : null} {t("editorSaveFrontmatter")}
                </Button>
              </div>
            </section>

            <section className="card">
              <div className="row-wrap" style={{ justifyContent: "space-between" }}>
                <h2 className="card-title">{t("editorSnapshots")}</h2>
                <Button size="sm" onClick={() => void createSnap()} disabled={snapshotBusy}>
                  {snapshotBusy ? <Spinner /> : null} {t("editorCreateSnapshot")}
                </Button>
              </div>
              {snapshots === null ? (
                <div style={{ padding: 16 }}><Spinner /></div>
              ) : snapshots.length === 0 ? (
                <p className="muted" style={{ fontSize: 13, marginTop: 8 }}>{t("editorNoSnapshots")}</p>
              ) : (
                <div className="stack" style={{ marginTop: 10 }}>
                  {snapshots.map((s) => (
                    <div key={s.id} className="file-row">
                      <div className="file-row-main">
                        <div className="file-row-name">{new Date(s.created_at).toLocaleString()}</div>
                        <div className="file-row-meta">{s.hash.slice(0, 12)} · <span dir="ltr">{s.path}</span></div>
                      </div>
                      <div className="file-row-actions">
                        <Button size="sm" onClick={() => setRestoreTarget(s)}>
                          {t("editorRestore")}
                        </Button>
                      </div>
                    </div>
                  ))}
                </div>
              )}
            </section>

            <section className="card">
              <h2 className="card-title">{t("citeTitle")}</h2>
              <p className="card-sub">{t("citeSubtitle")}</p>
              <div className="row-wrap" style={{ marginTop: 12 }}>
                <Button size="sm" onClick={() => void pickBib()} disabled={citeLoading}>
                  {citeLoading ? <Spinner /> : null} {t("citeBib")}
                </Button>
                {bibPath ? (
                  <span className="path" style={{ fontSize: 12, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                    {basename(bibPath)}
                  </span>
                ) : null}
              </div>
              {citeError ? <p className="error-text" style={{ marginTop: 8 }}>{citeError}</p> : null}
              {citeKeys === null ? (
                <p className="muted" style={{ fontSize: 13, marginTop: 8 }}>{t("citeKeysHint")}</p>
              ) : citeKeys.length === 0 ? (
                <p className="muted" style={{ fontSize: 13, marginTop: 8 }}>{t("citeKeysEmpty")}</p>
              ) : (
                <>
                  <div style={{ marginTop: 12, maxWidth: 200 }}>
                    <Input
                      label={t("citeLine")}
                      hint={t("citeLineHint")}
                      type="number"
                      min={1}
                      value={citeLine}
                      onChange={(e) => setCiteLine(e.currentTarget.value)}
                    />
                  </div>
                  <div className="stack" style={{ marginTop: 10 }}>
                    {citeKeys.map((k) => (
                      <div key={k.key} className="file-row">
                        <div className="file-row-main">
                          <div className="file-row-name mono">[@{k.key}]</div>
                          <div className="file-row-meta">
                            {k.entry_type}
                            {k.title ? ` · ${k.title}` : ""}
                          </div>
                        </div>
                        <div className="file-row-actions">
                          <Button
                            size="sm"
                            onClick={() => void insertCitation(k.key)}
                            disabled={citeBusyKey !== null || readOnly}
                          >
                            {citeBusyKey === k.key ? <Spinner /> : null} {t("citeInsert")}
                          </Button>
                        </div>
                      </div>
                    ))}
                  </div>
                </>
              )}
            </section>
          </div>
        </>
      )}

      <Modal
        open={mergeOpen}
        title={t("editorMergeTitle")}
        onClose={() => setMergeOpen(false)}
        footer={
          <>
            <Button onClick={() => setMergeOpen(false)}>{t("commonCancel")}</Button>
            <Button
              variant="primary"
              onClick={() => void runMerge()}
              disabled={mergeFiles.length === 0 || !mergeOutput || mergeRunning}
            >
              {mergeRunning ? <Spinner /> : null} {t("editorMergeRun")}
            </Button>
          </>
        }
      >
        <div className="stack">
          <div className="field">
            <span className="field-label">{t("editorMergeFiles")}</span>
            {mergeFiles.length === 0 ? (
              <p className="muted" style={{ fontSize: 13 }}>{t("convertNoFiles")}</p>
            ) : (
              mergeFiles.map((f) => (
                <div key={f} className="file-row">
                  <div className="file-row-main"><div className="file-row-name">{basename(f)}</div><div className="file-row-meta" dir="ltr">{f}</div></div>
                  <div className="file-row-actions">
                    <Button size="sm" variant="ghost" onClick={() => setMergeFiles((prev) => prev.filter((x) => x !== f))} aria-label={t("commonRemove")}><IconClose /></Button>
                  </div>
                </div>
              ))
            )}
            <Button
              size="sm"
              onClick={() => {
                pickFiles().then((picked) => {
                  if (picked.length) setMergeFiles((prev) => [...prev, ...picked.filter((p) => !prev.includes(p))]);
                }).catch((err: unknown) => pushToast(errMessage(err), "error"));
              }}
            >
              {t("convertAddFiles")}
            </Button>
          </div>
          <TextArea
            label={t("editorMergeSeparator")}
            value={mergeSeparator}
            onChange={(e) => setMergeSeparator(e.currentTarget.value)}
          />
          <div className="field">
            <span className="field-label">{t("editorMergeOutput")}</span>
            <div className="row-wrap">
              <span className="path" style={{ flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                {mergeOutput ?? t("convertOutputDirPlaceholder")}
              </span>
              <Button
                size="sm"
                onClick={() => {
                  pickSaveFile(undefined, [{ name: "Markdown", extensions: ["md"] }])
                    .then((p) => { if (p) setMergeOutput(p); })
                    .catch((err: unknown) => pushToast(errMessage(err), "error"));
                }}
              >
                {t("commonBrowse")}
              </Button>
            </div>
          </div>
          {mergeJob ? (
            <div className="row-wrap">
              <StatusPill status={mergeJob.status} />
              {mergeJob.error ? <span className="error-text">{jobErrorMessage(mergeJob.error)}</span> : null}
              {mergeJob.output_path ? <span className="path" style={{ fontSize: 12 }}>{mergeJob.output_path}</span> : null}
            </div>
          ) : null}
        </div>
      </Modal>

      <Modal
        open={splitOpen}
        title={t("editorSplitTitle")}
        onClose={() => setSplitOpen(false)}
        footer={
          <>
            <Button onClick={() => setSplitOpen(false)}>{t("commonCancel")}</Button>
            <Button variant="primary" onClick={() => void runSplit()} disabled={!splitDir || splitRunning}>
              {splitRunning ? <Spinner /> : null} {t("editorSplitRun")}
            </Button>
          </>
        }
      >
        <div className="stack">
          <Input
            label={t("editorSplitLevel")}
            type="number"
            min={1}
            max={6}
            value={splitLevel}
            onChange={(e) => setSplitLevel(Math.max(1, Math.min(6, Number(e.currentTarget.value) || 1)))}
          />
          <div className="field">
            <span className="field-label">{t("editorSplitOutputDir")}</span>
            <div className="row-wrap">
              <span className="path" style={{ flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                {splitDir ?? t("convertOutputDirPlaceholder")}
              </span>
              <Button
                size="sm"
                onClick={() => {
                  pickFolder().then((d) => { if (d) setSplitDir(d); }).catch((err: unknown) => pushToast(errMessage(err), "error"));
                }}
              >
                {t("commonBrowse")}
              </Button>
            </div>
          </div>
          {splitJob ? (
            <div className="row-wrap">
              <StatusPill status={splitJob.status} />
              {splitJob.error ? <span className="error-text">{jobErrorMessage(splitJob.error)}</span> : null}
              {splitJob.output_path ? <span className="path" style={{ fontSize: 12 }}>{splitJob.output_path}</span> : null}
            </div>
          ) : null}
        </div>
      </Modal>

      <Modal
        open={pendingOpen !== null}
        title={t("editorUnsavedTitle")}
        onClose={() => setPendingOpen(null)}
        footer={
          <>
            <Button onClick={() => setPendingOpen(null)}>{t("commonCancel")}</Button>
            <Button
              variant="danger"
              onClick={() => {
                const target = pendingOpen;
                setPendingOpen(null);
                if (target) void loadFileNow(target);
              }}
            >
              {t("editorDiscardChanges")}
            </Button>
            <Button
              variant="primary"
              onClick={() => {
                const target = pendingOpen;
                void (async () => {
                  if (await flushSave()) {
                    setPendingOpen(null);
                    if (target) void loadFileNow(target);
                  }
                })();
              }}
            >
              {t("commonSave")}
            </Button>
          </>
        }
      >
        <p>{t("editorUnsavedBody")}</p>
        {path ? (
          <p className="muted" style={{ marginTop: 8, fontSize: 13 }}>
            <span dir="ltr">{path}</span>
          </p>
        ) : null}
      </Modal>

      <Modal
        open={restoreTarget !== null}
        title={t("editorRestoreTitle")}
        onClose={() => setRestoreTarget(null)}
        footer={
          <>
            <Button onClick={() => setRestoreTarget(null)}>{t("commonCancel")}</Button>
            <Button variant="danger" onClick={() => void doRestore()} disabled={restoreBusy}>
              {restoreBusy ? <Spinner /> : null} {t("editorRestore")}
            </Button>
          </>
        }
      >
        <p>{t("editorRestoreBody")}</p>
        {restoreTarget ? (
          <p className="muted" style={{ marginTop: 8, fontSize: 13 }}>
            {new Date(restoreTarget.created_at).toLocaleString()} · {restoreTarget.hash.slice(0, 12)}
          </p>
        ) : null}
      </Modal>
    </div>
  );
}
