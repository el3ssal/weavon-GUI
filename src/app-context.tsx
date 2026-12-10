import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import {
  api,
  errMessage,
  type ArabicFontStatus,
  type Capabilities,
  type EngineStatus,
  type Language,
  type Settings,
} from "./api";
import { useI18n } from "./i18n";

export type PageId =
  | "home"
  | "convert"
  | "reader"
  | "compare"
  | "chunk"
  | "extract"
  | "mail-merge"
  | "project"
  | "live"
  | "inspect"
  | "history"
  | "editor"
  | "library"
  | "templates"
  | "workflows"
  | "ocr"
  | "search"
  | "ai"
  | "publish"
  | "settings";

export interface Toast {
  id: number;
  message: string;
  kind: "info" | "success" | "error";
}

export const DEFAULT_SETTINGS: Settings = {
  theme: "system",
  language: "en",
  accent: "#5B4BE0",
  density: "comfortable",
  default_output_dir: null,
  confirm_overwrite: true,
  global_hotkey_enabled: true,
  global_hotkey: "Ctrl+Alt+W",
  close_to_tray: false,
  minimize_to_tray: false,
  allow_engine_network: false,
  autostart_enabled: false,
  autostart_minimized: false,
  periodic_update_check: false,
};

/**
 * The Rust default accent is the name "indigo"; the UI stores hex colours.
 * Map the stored name to its hex so the CSS variable and swatch selection
 * stay consistent.
 */
export function resolveAccent(accent: string): string {
  return accent === "indigo" ? "#5B4BE0" : accent;
}

function resolveTheme(theme: Settings["theme"]): "dark" | "amoled" | "light" {
  if (theme === "dark") return "dark";
  if (theme === "amoled") return "amoled";
  if (theme === "light") return "light";
  return window.matchMedia("(prefers-color-scheme: dark)").matches
    ? "dark"
    : "light";
}

interface AppValue {
  page: PageId;
  navigate: (page: PageId) => void;
  settings: Settings;
  updateSettings: (patch: Partial<Settings>) => Promise<void>;
  capabilities: Capabilities | null;
  capabilitiesError: string | null;
  reloadCapabilities: () => Promise<void>;
  engine: EngineStatus | null;
  engineError: string | null;
  reloadEngine: () => Promise<void>;
  /** Arabic font probe result; null while checking or after a failed
   * check (see arabicFontError — a failed check is never "absent"). */
  arabicFont: ArabicFontStatus | null;
  arabicFontError: string | null;
  arabicFontChecking: boolean;
  reloadArabicFont: () => Promise<void>;
  /** Record a fresh status after an install, without re-probing. */
  setArabicFont: (status: ArabicFontStatus) => void;
  toasts: Toast[];
  pushToast: (message: string, kind?: Toast["kind"]) => void;
  dismissToast: (id: number) => void;
  /** Current running-job count (updated by pages that poll jobs). */
  activeJobs: number;
  setActiveJobs: (n: number) => void;
  /** File a page asked the Reader to open (consumed once by Reader). */
  pendingReaderPath: string | null;
  openInReader: (path: string) => void;
  consumeReaderPath: () => string | null;
  /** Files dropped on the window, routed to a page (consumed once by it). */
  pendingDrop: { target: PageId; paths: string[]; id: number } | null;
  queueDrop: (target: PageId, paths: string[]) => void;
  consumeDrop: (target: PageId) => string[] | null;
  /** Info the current page reports to the status bar. */
  statusInfo: { format?: string | null; wordCount?: number | null };
  setStatusInfo: (info: { format?: string | null; wordCount?: number | null }) => void;
}

const AppContext = createContext<AppValue | null>(null);

export function AppProvider({ children }: { children: ReactNode }) {
  const { setLanguage, t } = useI18n();
  const [page, setPage] = useState<PageId>("home");
  const [settings, setSettings] = useState<Settings>(DEFAULT_SETTINGS);
  const [capabilities, setCapabilities] = useState<Capabilities | null>(null);
  const [capabilitiesError, setCapabilitiesError] = useState<string | null>(null);
  const [engine, setEngine] = useState<EngineStatus | null>(null);
  const [engineError, setEngineError] = useState<string | null>(null);
  const [arabicFont, setArabicFontState] = useState<ArabicFontStatus | null>(null);
  const [arabicFontError, setArabicFontError] = useState<string | null>(null);
  const [arabicFontChecking, setArabicFontChecking] = useState(true);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [activeJobs, setActiveJobs] = useState(0);
  const [pendingReaderPath, setPendingReaderPath] = useState<string | null>(null);
  const [pendingDrop, setPendingDrop] = useState<AppValue["pendingDrop"]>(null);
  const dropId = useRef(0);
  const [statusInfo, setStatusInfo] = useState<{ format?: string | null; wordCount?: number | null }>({});
  const toastId = useRef(0);
  // Latest translator for the one-shot startup effect below.
  const tRef = useRef(t);
  tRef.current = t;

  const pushToast = useCallback((message: string, kind: Toast["kind"] = "info") => {
    const id = ++toastId.current;
    setToasts((prev) => [...prev, { id, message, kind }]);
    window.setTimeout(() => {
      setToasts((prev) => prev.filter((t) => t.id !== id));
    }, 5000);
  }, []);

  const dismissToast = useCallback((id: number) => {
    setToasts((prev) => prev.filter((t) => t.id !== id));
  }, []);

  const reloadCapabilities = useCallback(async () => {
    try {
      const caps = await api.engineCapabilities();
      setCapabilities(caps);
      setCapabilitiesError(null);
    } catch (err) {
      setCapabilities(null);
      setCapabilitiesError(errMessage(err));
    }
  }, []);

  const reloadEngine = useCallback(async () => {
    try {
      const status = await api.engineStatus();
      setEngine(status);
      setEngineError(null);
    } catch (err) {
      setEngine(null);
      setEngineError(errMessage(err));
    }
  }, []);

  const reloadArabicFont = useCallback(async () => {
    setArabicFontChecking(true);
    try {
      const status = await api.arabicFontStatus();
      setArabicFontState(status);
      setArabicFontError(null);
    } catch (err) {
      setArabicFontState(null);
      setArabicFontError(errMessage(err));
    } finally {
      setArabicFontChecking(false);
    }
  }, []);

  const setArabicFont = useCallback((status: ArabicFontStatus) => {
    setArabicFontState(status);
    setArabicFontError(null);
    setArabicFontChecking(false);
  }, []);

  // Load settings + engine state on start.
  useEffect(() => {
    let cancelled = false;
    (async () => {
      let periodicUpdateCheck = false;
      try {
        const s = await api.getSettings();
        periodicUpdateCheck = s.periodic_update_check === true;
        if (!cancelled) {
          // Merge over defaults so fields added in newer versions
          // (e.g. the global hotkey) always have a value.
          setSettings({ ...DEFAULT_SETTINGS, ...s });
          setLanguage(s.language);
        }
      } catch {
        // Keep defaults; pages surface errors where it matters.
      }
      // Surface a failed global-hotkey registration (e.g. another app
      // already owns the combination) instead of failing silently.
      try {
        const hotkey = await api.getHotkeyStatus();
        if (!cancelled && hotkey.supported && hotkey.enabled && hotkey.error) {
          pushToast(
            `${tRef.current("settingsHotkeyFailed")} (${hotkey.shortcut})`,
            "error",
          );
        }
      } catch {
        // Status is also shown in Settings; nothing else to do here.
      }
      // Periodic update check (item 15): only when the user opted
      // in; Rust enforces the opt-in and the once-a-day interval, so
      // this call is a cached no-op most launches. Notify only —
      // nothing is downloaded or installed. A failed check is shown
      // in Settings, not toasted on every launch.
      try {
        if (!cancelled && periodicUpdateCheck) {
          const result = await api.checkForUpdates(true);
          if (!cancelled && (result.app.update_available || result.engine.update_available)) {
            const which = result.app.update_available
              ? `${tRef.current("settingsUpdateApp")} ${result.app.latest_version ?? ""}`
              : `${tRef.current("settingsUpdateEngine")} ${result.engine.latest_version ?? ""}`;
            pushToast(`${tRef.current("settingsUpdateToast")}: ${which}`, "info");
          }
        }
      } catch {
        // Opt-in off / offline: Settings shows the last result.
      }
      await Promise.all([reloadCapabilities(), reloadEngine(), reloadArabicFont()]);
    })();
    return () => {
      cancelled = true;
    };
  }, [reloadCapabilities, reloadEngine, reloadArabicFont, setLanguage, pushToast]);

  // Apply theme / density / accent to <html>.
  useEffect(() => {
    const root = document.documentElement;
    root.dataset.theme = resolveTheme(settings.theme);
    root.dataset.density = settings.density;
    // AMOLED is strict monochrome (#000/#fff + greys), so the stored
    // accent colour is not applied while it is active; the token's
    // white takes over. The saved accent itself is untouched and
    // applies again unchanged in every other theme.
    if (settings.theme === "amoled") {
      root.style.removeProperty("--accent");
    } else {
      root.style.setProperty("--accent", resolveAccent(settings.accent));
    }
  }, [settings.theme, settings.density, settings.accent]);

  // Follow OS theme changes while theme == system.
  useEffect(() => {
    if (settings.theme !== "system") return;
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const onChange = () => {
      document.documentElement.dataset.theme = mq.matches ? "dark" : "light";
    };
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, [settings.theme]);

  const updateSettings = useCallback(
    async (patch: Partial<Settings>) => {
      const previous = settings;
      const next = { ...settings, ...patch };
      setSettings(next);
      if (patch.language) setLanguage(patch.language as Language);
      try {
        await api.saveSettings(next);
      } catch (err) {
        // The backend rejected the change (e.g. an invalid or
        // conflicting global hotkey): revert so the UI never shows
        // settings that were not actually saved.
        setSettings(previous);
        if (patch.language) setLanguage(previous.language);
        throw err;
      }
    },
    [settings, setLanguage],
  );

  const navigate = useCallback((next: PageId) => {
    setPage(next);
  }, []);

  const openInReader = useCallback((path: string) => {
    setPendingReaderPath(path);
    setPage("reader");
  }, []);

  const consumeReaderPath = useCallback(() => {
    const path = pendingReaderPath;
    if (path) setPendingReaderPath(null);
    return path;
  }, [pendingReaderPath]);

  const queueDrop = useCallback((target: PageId, paths: string[]) => {
    if (paths.length === 0) return;
    setPendingDrop({ target, paths, id: ++dropId.current });
    setPage(target);
  }, []);

  const consumeDrop = useCallback(
    (target: PageId) => {
      if (!pendingDrop || pendingDrop.target !== target) return null;
      const { paths } = pendingDrop;
      setPendingDrop(null);
      return paths;
    },
    [pendingDrop],
  );

  const value = useMemo<AppValue>(
    () => ({
      page,
      navigate,
      settings,
      updateSettings,
      capabilities,
      capabilitiesError,
      reloadCapabilities,
      engine,
      engineError,
      reloadEngine,
      arabicFont,
      arabicFontError,
      arabicFontChecking,
      reloadArabicFont,
      setArabicFont,
      toasts,
      pushToast,
      dismissToast,
      activeJobs,
      setActiveJobs,
      pendingReaderPath,
      openInReader,
      consumeReaderPath,
      pendingDrop,
      queueDrop,
      consumeDrop,
      statusInfo,
      setStatusInfo,
    }),
    [
      page,
      navigate,
      settings,
      updateSettings,
      capabilities,
      capabilitiesError,
      reloadCapabilities,
      engine,
      engineError,
      reloadEngine,
      arabicFont,
      arabicFontError,
      arabicFontChecking,
      reloadArabicFont,
      setArabicFont,
      toasts,
      pushToast,
      dismissToast,
      activeJobs,
      pendingReaderPath,
      openInReader,
      consumeReaderPath,
      pendingDrop,
      queueDrop,
      consumeDrop,
      statusInfo,
    ],
  );

  return <AppContext.Provider value={value}>{children}</AppContext.Provider>;
}

export function useApp(): AppValue {
  const ctx = useContext(AppContext);
  if (!ctx) throw new Error("useApp must be used inside <AppProvider>");
  return ctx;
}
