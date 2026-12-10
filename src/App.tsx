import { useCallback, useEffect, useRef, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { listen } from "@tauri-apps/api/event";
import { api, basename, fileExtension } from "./api";
import { AppProvider, useApp } from "./app-context";
import { I18nProvider, useI18n } from "./i18n";
import { NavRail } from "./components/NavRail";
import { TopBar } from "./components/TopBar";
import { StatusBar } from "./components/StatusBar";
import { CommandPalette } from "./components/CommandPalette";
import { ToastHost } from "./components/Toast";
import { Home } from "./pages/Home";
import { Convert } from "./pages/Convert";
import { Reader } from "./pages/Reader";
import { Compare } from "./pages/Compare";
import { Chunk } from "./pages/Chunk";
import { Extract } from "./pages/Extract";
import { MailMerge } from "./pages/MailMerge";
import { Project } from "./pages/Project";
import { Live } from "./pages/Live";
import { Inspect } from "./pages/Inspect";
import { History } from "./pages/History";
import { Editor } from "./pages/Editor";
import { Library } from "./pages/Library";
import { Templates } from "./pages/Templates";
import { Workflows } from "./pages/Workflows";
import { Ocr } from "./pages/Ocr";
import { Search } from "./pages/Search";
import { Ai } from "./pages/Ai";
import { Publish } from "./pages/Publish";
import { Settings } from "./pages/Settings";
import type { Language } from "./api";
import "./styles/tokens.css";
import "./components/components.css";
import "./styles/layout.css";

function Shell() {
  const { page, navigate, statusInfo, openInReader, queueDrop, pushToast } = useApp();
  const { t } = useI18n();
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [dragPaths, setDragPaths] = useState<string[] | null>(null);
  const pageRef = useRef(page);
  pageRef.current = page;

  /** Route files dropped anywhere on the window to the current page. */
  const handleDrop = useCallback(
    (paths: string[]) => {
      if (paths.length === 0) return;
      const current = pageRef.current;
      if (current === "convert") {
        queueDrop(current, paths);
        pushToast(`${t("dropAdded")}: ${paths.length}`, "success");
      } else if (current === "extract") {
        queueDrop(current, paths.slice(0, 1));
        if (paths.length > 1) pushToast(t("dropFirstOnly"), "info");
      } else if (current === "mail-merge") {
        // Template + data: the page routes each by extension.
        queueDrop(current, paths.slice(0, 2));
        if (paths.length > 2) pushToast(t("dropFirstOnly"), "info");
      } else if (current === "library") {
        // Library itself toasts how many were actually added.
        queueDrop(current, paths);
      } else if (current === "compare") {
        queueDrop("compare", paths.slice(0, 2));
        if (paths.length > 2) pushToast(t("dropCompareExtra"), "info");
      } else if (
        current === "editor" &&
        ["md", "markdown"].includes(fileExtension(paths[0]))
      ) {
        queueDrop("editor", [paths[0]]);
        if (paths.length > 1) pushToast(t("dropFirstOnly"), "info");
      } else if (paths.length === 1) {
        openInReader(paths[0]);
      } else if (current === "reader" || current === "editor") {
        openInReader(paths[0]);
        pushToast(t("dropFirstOnly"), "info");
      } else {
        // Several files from Home (or anywhere else) go to Convert.
        queueDrop("convert", paths);
        pushToast(`${t("dropAdded")}: ${paths.length}`, "success");
      }
    },
    [openInReader, queueDrop, pushToast, t],
  );

  // Native Tauri drag-and-drop: gives real filesystem paths (HTML5 drop
  // cannot). Outside Tauri (plain `vite dev`) this simply never fires.
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    try {
      void getCurrentWebview()
        .onDragDropEvent((event) => {
          const payload = event.payload;
          if (payload.type === "enter") setDragPaths(payload.paths);
          else if (payload.type === "leave") setDragPaths(null);
          else if (payload.type === "drop") {
            setDragPaths(null);
            handleDrop(payload.paths);
          }
        })
        .then((fn) => {
          if (cancelled) fn();
          else unlisten = fn;
        })
        .catch(() => undefined);
    } catch {
      // Not running inside Tauri — no native drop events.
    }
    // Never let a stray HTML5 file drop navigate the webview away.
    const prevent = (e: DragEvent) => {
      if (e.dataTransfer?.types.includes("Files")) e.preventDefault();
    };
    window.addEventListener("dragover", prevent);
    window.addEventListener("drop", prevent);
    return () => {
      cancelled = true;
      unlisten?.();
      window.removeEventListener("dragover", prevent);
      window.removeEventListener("drop", prevent);
    };
  }, [handleDrop]);

  // Files from the launch arguments or a second launch (Explorer
  // "Open with", forwarded by the single-instance plugin) are queued
  // in Rust; drain the queue on startup and on every "open-files"
  // signal, routing them exactly like dropped files. The tray menu's
  // "Open Convert" arrives as a "navigate" event. Outside Tauri
  // (plain `vite dev`) none of this fires.
  useEffect(() => {
    let cancelled = false;
    const unlisteners: Array<() => void> = [];
    const drain = async () => {
      try {
        const paths = await api.takePendingOpenFiles();
        if (!cancelled && paths.length > 0) handleDrop(paths);
      } catch {
        // Not running inside Tauri — no queued files.
      }
    };
    void drain();
    try {
      void listen("open-files", () => void drain())
        .then((fn) => {
          if (cancelled) fn();
          else unlisteners.push(fn);
        })
        .catch(() => undefined);
      void listen<string>("navigate", (event) => {
        if (event.payload === "convert") navigate("convert");
      })
        .then((fn) => {
          if (cancelled) fn();
          else unlisteners.push(fn);
        })
        .catch(() => undefined);
    } catch {
      // Not running inside Tauri — no native events.
    }
    return () => {
      cancelled = true;
      unlisteners.forEach((fn) => fn());
    };
  }, [handleDrop, navigate]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setPaletteOpen((v) => !v);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  return (
    <div className="app-shell">
      <NavRail />
      <div className="app-main">
        <TopBar onOpenPalette={() => setPaletteOpen(true)} />
        <main className="page-scroll">
          {page === "home" ? <Home /> : null}
          {page === "convert" ? <Convert /> : null}
          {page === "reader" ? <Reader /> : null}
          {page === "compare" ? <Compare /> : null}
          {page === "chunk" ? <Chunk /> : null}
          {page === "extract" ? <Extract /> : null}
          {page === "mail-merge" ? <MailMerge /> : null}
          {page === "project" ? <Project /> : null}
          {page === "live" ? <Live /> : null}
          {page === "inspect" ? <Inspect /> : null}
          {page === "history" ? <History /> : null}
          {page === "editor" ? <Editor /> : null}
          {page === "library" ? <Library /> : null}
          {page === "templates" ? <Templates /> : null}
          {page === "workflows" ? <Workflows /> : null}
          {page === "ocr" ? <Ocr /> : null}
          {page === "search" ? <Search /> : null}
          {page === "ai" ? <Ai /> : null}
          {page === "publish" ? <Publish /> : null}
          {page === "settings" ? <Settings /> : null}
        </main>
        <StatusBar format={statusInfo.format} wordCount={statusInfo.wordCount} />
      </div>
      <CommandPalette open={paletteOpen} onClose={() => setPaletteOpen(false)} />
      <ToastHost />
      {dragPaths ? (
        <div className="drop-overlay" aria-hidden="true">
          <div className="drop-overlay-card">
            <div className="drop-overlay-title">{t("dropTitle")}</div>
            <div className="drop-overlay-hint">{t("dropHint")}</div>
            <div className="drop-overlay-files">
              {dragPaths.slice(0, 4).map((path) => (
                <span key={path} className="drop-overlay-file">
                  {basename(path)}
                </span>
              ))}
              {dragPaths.length > 4 ? (
                <span className="drop-overlay-file">+{dragPaths.length - 4}</span>
              ) : null}
            </div>
          </div>
        </div>
      ) : null}
    </div>
  );
}

export default function App() {
  const [language, setLanguage] = useState<Language>("en");
  return (
    <I18nProvider language={language} onLanguageChange={setLanguage}>
      <AppProvider>
        <Shell />
      </AppProvider>
    </I18nProvider>
  );
}
