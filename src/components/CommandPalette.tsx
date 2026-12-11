import { useEffect, useMemo, useRef, useState } from "react";
import { api, errMessage } from "../api";
import { useApp, type PageId } from "../app-context";
import { useI18n } from "../i18n";
import { IconSearch } from "./icons";

interface Command {
  id: string;
  group: string;
  label: string;
  hint?: string;
  run: () => void;
}

export function CommandPalette({
  open,
  onClose,
}: {
  open: boolean;
  onClose: () => void;
}) {
  const { navigate, settings, updateSettings, pushToast, reloadEngine } = useApp();
  const { t, language } = useI18n();
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (open) {
      setQuery("");
      setSelected(0);
      window.setTimeout(() => inputRef.current?.focus(), 0);
    }
  }, [open ]);

  const commands = useMemo<Command[]>(() => {
    const pages: { id: PageId; label: string }[] = [
      { id: "home", label: t("navHome") },
      { id: "convert", label: t("navConvert") },
      { id: "reader", label: t("navReader") },
      { id: "compare", label: t("navCompare") },
      { id: "chunk", label: t("navChunk") },
      { id: "extract", label: t("navExtract") },
      { id: "mail-merge", label: t("navMailMerge") },
      { id: "project", label: t("navProject") },
      { id: "live", label: t("navLive") },
      { id: "inspect", label: t("navInspect") },
      { id: "history", label: t("navHistory") },
      { id: "editor", label: t("navEditor") },
      { id: "library", label: t("navLibrary") },
      { id: "templates", label: t("navTemplates") },
      { id: "workflows", label: t("navWorkflows") },
      { id: "ocr", label: t("navOcr") },
      { id: "search", label: t("navSearch") },
      { id: "ai", label: t("navAi") },
      { id: "publish", label: t("navPublish") },
      { id: "settings", label: t("navSettings") },
    ];
    return [
      ...pages.map((p) => ({
        id: `go-${p.id}`,
        group: t("paletteNavigate"),
        label: p.label,
        run: () => navigate(p.id),
      })),
      {
        id: "new-conversion",
        group: t("paletteAction"),
        label: t("paletteNewConversion"),
        run: () => navigate("convert"),
      },
      {
        id: "toggle-theme",
        group: t("paletteAction"),
        label: t("paletteToggleTheme"),
        run: () => {
          const next =
            settings.theme === "dark" || settings.theme === "amoled"
              ? "light"
              : "dark";
          updateSettings({ theme: next }).catch(() =>
            pushToast(t("settingsSaveFailed"), "error"),
          );
        },
      },
      {
        id: "toggle-language",
        group: t("paletteAction"),
        label: t("paletteToggleLanguage"),
        run: () => {
          updateSettings({ language: language === "en" ? "ar" : "en" }).catch(() =>
            pushToast(t("settingsSaveFailed"), "error"),
          );
        },
      },
      {
        id: "open-settings",
        group: t("paletteAction"),
        label: t("paletteOpenSettings"),
        run: () => navigate("settings"),
      },
      {
        id: "run-diagnostics",
        group: t("paletteAction"),
        label: t("paletteRunDiagnostics"),
        run: () => {
          navigate("settings");
          void (async () => {
            try {
              await api.engineDoctor();
              await reloadEngine();
            } catch (err) {
              pushToast(errMessage(err), "error");
            }
          })();
        },
      },
    ];
  }, [t, navigate, settings.theme, updateSettings, pushToast, language, reloadEngine]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return commands;
    return commands.filter((c) => c.label.toLowerCase().includes(q));
  }, [commands, query]);

  useEffect(() => {
    setSelected(0);
  }, [query]);

  if (!open) return null;

  const run = (cmd: Command) => {
    cmd.run();
    onClose();
  };

  const groups = [...new Set(filtered.map((c) => c.group))];

  return (
    <div
      className="palette-backdrop"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div className="palette" role="dialog" aria-modal="true" aria-label={t("paletteTitle")}>
        <div className="palette-input-row">
          <IconSearch size={16} />
          <input
            ref={inputRef}
            className="palette-input"
            value={query}
            onChange={(e) => setQuery(e.currentTarget.value)}
            onKeyDown={(e) => {
              if (e.key === "ArrowDown") {
                e.preventDefault();
                setSelected((s) => Math.min(filtered.length - 1, s + 1));
              } else if (e.key === "ArrowUp") {
                e.preventDefault();
                setSelected((s) => Math.max(0, s - 1));
              } else if (e.key === "Enter") {
                const cmd = filtered[selected];
                if (cmd) run(cmd);
              } else if (e.key === "Escape") {
                onClose();
              }
            }}
            placeholder={t("palettePlaceholder")}
            aria-label={t("palettePlaceholder")}
          />
          <kbd>Esc</kbd>
        </div>
        <div className="palette-list">
          {filtered.length === 0 ? (
            <div className="empty-state">
              <span className="empty-state-title">{t("paletteNoResults")}</span>
            </div>
          ) : (
            groups.map((group) => (
              <div key={group}>
                <div className="palette-group">{group}</div>
                {filtered
                  .filter((c) => c.group === group)
                  .map((cmd) => {
                    const idx = filtered.indexOf(cmd);
                    return (
                      <button
                        key={cmd.id}
                        type="button"
                        className={`palette-item ${idx === selected ? "palette-item-selected" : ""}`}
                        onMouseEnter={() => setSelected(idx)}
                        onClick={() => run(cmd)}
                      >
                        {cmd.label}
                      </button>
                    );
                  })}
              </div>
            ))
          )}
        </div>
      </div>
    </div>
  );
}
