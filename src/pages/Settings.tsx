import { useEffect, useState } from "react";
import {
  api,
  errMessage,
  type AutostartStatus,
  type BackupSummary,
  type Density,
  type HotkeyStatus,
  type Language,
  type PdfDiagnostics,
  type PluginInfo,
  type PortableStatus,
  type Theme,
  type ReleaseCheck,
  type TtsDiagnostics,
  type UpdateCheckResult,
} from "../api";
import { resolveAccent, useApp } from "../app-context";
import { pickFile, pickFolder, pickSaveFile } from "../dialog";
import { useI18n } from "../i18n";
import { Button } from "../components/Button";
import { Checkbox, Input } from "../components/Input";
import { Select } from "../components/Select";
import { Spinner } from "../components/Spinner";
import { FontSetupCard } from "../components/FontSetupCard";
import { IconFolder } from "../components/icons";

const ACCENTS = ["#5B4BE0", "#2563EB", "#0F766E", "#B45309", "#BE123C", "#334155"];

export function Settings() {
  const { settings, updateSettings, engine, reloadEngine, pushToast } = useApp();
  const { t, language, setLanguage } = useI18n();
  const [doctorRaw, setDoctorRaw] = useState<string | null>(null);
  const [doctorRunning, setDoctorRunning] = useState(false);
  const [doctorError, setDoctorError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [backupSummary, setBackupSummary] = useState<{ mode: "export" | "import"; summary: BackupSummary } | null>(null);
  const [backupBusy, setBackupBusy] = useState<"export" | "import" | null>(null);
  const [backupError, setBackupError] = useState<string | null>(null);

  const [tts, setTts] = useState<TtsDiagnostics | null>(null);
  const [ttsLoading, setTtsLoading] = useState(true);
  const [ttsError, setTtsError] = useState<string | null>(null);
  const [pdf, setPdf] = useState<PdfDiagnostics | null>(null);
  const [pdfLoading, setPdfLoading] = useState(true);
  const [pdfError, setPdfError] = useState<string | null>(null);
  const [hotkeyStatus, setHotkeyStatus] = useState<HotkeyStatus | null>(null);
  const [hotkeyInput, setHotkeyInput] = useState(settings.global_hotkey);
  const [hotkeyError, setHotkeyError] = useState<string | null>(null);
  const [hotkeyBusy, setHotkeyBusy] = useState(false);
  const [plugins, setPlugins] = useState<PluginInfo[]>([]);
  const [pluginsLoading, setPluginsLoading] = useState(true);
  const [pluginsError, setPluginsError] = useState<string | null>(null);
  const [pluginBusy, setPluginBusy] = useState<string | null>(null);
  const [portable, setPortable] = useState<PortableStatus | null>(null);
  const [autostart, setAutostart] = useState<AutostartStatus | null>(null);
  const [autostartBusy, setAutostartBusy] = useState(false);
  const [autostartError, setAutostartError] = useState<string | null>(null);
  const [updateCheck, setUpdateCheck] = useState<UpdateCheckResult | null>(null);
  const [updateChecking, setUpdateChecking] = useState(false);
  const [updateError, setUpdateError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    (async () => {
      try {
        const d = await api.ttsDiagnostics();
        if (!cancelled) setTts(d);
      } catch (err) {
        if (!cancelled) setTtsError(errMessage(err));
      } finally {
        if (!cancelled) setTtsLoading(false);
      }
      try {
        const d = await api.pdfDiagnostics();
        if (!cancelled) setPdf(d);
      } catch (err) {
        if (!cancelled) setPdfError(errMessage(err));
      } finally {
        if (!cancelled) setPdfLoading(false);
      }
      try {
        const list = await api.listPlugins();
        if (!cancelled) setPlugins(list);
      } catch (err) {
        if (!cancelled) setPluginsError(errMessage(err));
      } finally {
        if (!cancelled) setPluginsLoading(false);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  // Keep the shortcut field in sync with the saved (canonical) value,
  // e.g. after settings load or a rejected change reverts.
  useEffect(() => {
    setHotkeyInput(settings.global_hotkey);
  }, [settings.global_hotkey]);

  const refreshHotkeyStatus = async () => {
    try {
      setHotkeyStatus(await api.getHotkeyStatus());
    } catch {
      setHotkeyStatus(null);
    }
  };

  useEffect(() => {
    void refreshHotkeyStatus();
    api.getPortableStatus().then(setPortable).catch(() => setPortable(null));
    // Autostart truth comes from the OS registration, and the last
    // update-check result is read from local storage — neither
    // touches the network.
    api.getAutostartStatus().then(setAutostart).catch(() => setAutostart(null));
    api.getLastUpdateCheck().then(setUpdateCheck).catch(() => setUpdateCheck(null));
  }, []);

  const applyHotkey = async (patch: Partial<typeof settings>) => {
    setHotkeyBusy(true);
    setHotkeyError(null);
    try {
      await updateSettings(patch);
      pushToast(t("settingsSaved"), "success");
    } catch (err) {
      // Invalid combination or registration conflict: the backend kept
      // the previous shortcut; show exactly why, inline and as a toast.
      const message = errMessage(err);
      setHotkeyError(message);
      pushToast(message, "error");
    } finally {
      setHotkeyBusy(false);
      await refreshHotkeyStatus();
    }
  };

  const reloadPlugins = async () => {
    setPluginsLoading(true);
    setPluginsError(null);
    try {
      setPlugins(await api.listPlugins());
    } catch (err) {
      setPluginsError(errMessage(err));
    } finally {
      setPluginsLoading(false);
    }
  };

  const togglePluginPermission = async (plugin: PluginInfo, permission: string, allow: boolean) => {
    const key = `${plugin.id}:${permission}`;
    setPluginBusy(key);
    try {
      const applied = await api.setPluginPermission(plugin.id, permission, allow);
      if (!applied) throw new Error(t("settingsSaveFailed"));
      pushToast(t("settingsPluginsSaved"), "success");
      await reloadPlugins();
    } catch (err) {
      pushToast(errMessage(err), "error");
    } finally {
      setPluginBusy(null);
    }
  };

  const doExportBackup = async () => {
    setBackupError(null);
    try {
      const target = await pickSaveFile("weavon-backup.json", [{ name: "JSON", extensions: ["json"] }]);
      if (!target) return;
      setBackupBusy("export");
      const summary = await api.exportBackup(target);
      setBackupSummary({ mode: "export", summary });
      pushToast(t("backupExported"), "success");
    } catch (err) {
      setBackupError(errMessage(err));
    } finally {
      setBackupBusy(null);
    }
  };

  const doImportBackup = async () => {
    setBackupError(null);
    try {
      const source = await pickFile([{ name: "JSON", extensions: ["json"] }]);
      if (!source) return;
      setBackupBusy("import");
      const summary = await api.importBackup(source);
      setBackupSummary({ mode: "import", summary });
      pushToast(t("backupImported"), "success");
    } catch (err) {
      setBackupError(errMessage(err));
    } finally {
      setBackupBusy(null);
    }
  };

  const toggleAutostart = async (enabled: boolean) => {
    setAutostartBusy(true);
    setAutostartError(null);
    try {
      // Dedicated command: OS registration first, mirror persisted
      // by the backend. Then sync local settings state.
      const status = await api.setAutostart(enabled);
      setAutostart(status);
      await updateSettings({ autostart_enabled: status.enabled });
      pushToast(t("settingsSaved"), "success");
    } catch (err) {
      const message = errMessage(err);
      setAutostartError(message);
      pushToast(message, "error");
      api.getAutostartStatus().then(setAutostart).catch(() => undefined);
    } finally {
      setAutostartBusy(false);
    }
  };

  const runUpdateCheck = async () => {
    setUpdateChecking(true);
    setUpdateError(null);
    try {
      // Manual check: this button press is the explicit consent.
      setUpdateCheck(await api.checkForUpdates(false));
    } catch (err) {
      setUpdateError(errMessage(err));
    } finally {
      setUpdateChecking(false);
    }
  };

  const save = async (patch: Partial<typeof settings>) => {
    setSaving(true);
    try {
      await updateSettings(patch);
      pushToast(t("settingsSaved"), "success");
    } catch (err) {
      pushToast(errMessage(err), "error");
    } finally {
      setSaving(false);
    }
  };

  const runDoctor = async () => {
    setDoctorRunning(true);
    setDoctorError(null);
    try {
      setDoctorRaw((await api.engineDoctor()).raw);
      await reloadEngine();
    } catch (err) {
      setDoctorError(errMessage(err));
    } finally {
      setDoctorRunning(false);
    }
  };

  const pickOutputDir = async () => {
    try {
      const dir = await pickFolder();
      if (dir) void save({ default_output_dir: dir });
    } catch (err) {
      pushToast(errMessage(err), "error");
    }
  };

  return (
    <div className="page">
      <div className="page-header">
        <h1>{t("settingsTitle")}</h1>
      </div>

      <section className="card">
        <h2 className="card-title">{t("settingsAppearance")}</h2>
        <div className="form-grid" style={{ marginTop: 12 }}>
          <Select
            label={t("settingsTheme")}
            value={settings.theme}
            disabled={saving}
            onChange={(e) => void save({ theme: e.currentTarget.value as Theme })}
            options={[
              { value: "system", label: t("settingsThemeSystem") },
              { value: "dark", label: t("settingsThemeDark") },
              { value: "amoled", label: t("settingsThemeAmoled") },
              { value: "light", label: t("settingsThemeLight") },
            ]}
          />
          <Select
            label={t("settingsLanguage")}
            value={language}
            disabled={saving}
            onChange={(e) => {
              const next = e.currentTarget.value as Language;
              setLanguage(next);
              void save({ language: next });
            }}
            options={[
              { value: "en", label: "English" },
              { value: "ar", label: "العربية" },
            ]}
          />
          <Select
            label={t("settingsDensity")}
            value={settings.density}
            disabled={saving}
            onChange={(e) => void save({ density: e.currentTarget.value as Density })}
            options={[
              { value: "comfortable", label: t("settingsDensityComfortable") },
              { value: "compact", label: t("settingsDensityCompact") },
            ]}
          />
        </div>
        <div className="field" style={{ marginTop: 12 }}>
          <span className="field-label">{t("settingsAccent")}</span>
          <div className="accent-row">
            {ACCENTS.map((color) => (
              <button
                key={color}
                type="button"
                className={`accent-swatch ${resolveAccent(settings.accent) === color ? "accent-swatch-selected" : ""}`}
                style={{ background: color }}
                aria-label={color}
                title={color}
                onClick={() => void save({ accent: color })}
              />
            ))}
          </div>
        </div>
      </section>

      <section className="card">
        <h2 className="card-title">{t("settingsOutput")}</h2>
        <div className="field" style={{ marginTop: 12 }}>
          <span className="field-label">{t("settingsDefaultOutputDir")}</span>
          <div className="row-wrap">
            <span
              className="path"
              style={{ flex: 1, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}
            >
              {settings.default_output_dir ?? t("convertOutputDirPlaceholder")}
            </span>
            <Button size="sm" onClick={() => void pickOutputDir()}>
              <IconFolder size={14} /> {t("commonBrowse")}
            </Button>
            {settings.default_output_dir ? (
              <Button size="sm" variant="ghost" onClick={() => void save({ default_output_dir: null })}>
                {t("commonRemove")}
              </Button>
            ) : null}
          </div>
        </div>
        <div style={{ marginTop: 12 }}>
          <Checkbox
            label={t("settingsConfirmOverwrite")}
            checked={settings.confirm_overwrite}
            onChange={(v) => void save({ confirm_overwrite: v })}
          />
        </div>
      </section>

      <section className="card">
        <h2 className="card-title">{t("settingsHotkey")}</h2>
        <p className="card-sub" style={{ marginTop: 6 }}>{t("settingsHotkeyHint")}</p>
        <div style={{ marginTop: 12 }}>
          <Checkbox
            label={t("settingsHotkeyEnabled")}
            checked={settings.global_hotkey_enabled}
            disabled={hotkeyBusy}
            onChange={(v) => void applyHotkey({ global_hotkey_enabled: v })}
          />
        </div>
        <div className="row-wrap" style={{ marginTop: 12, alignItems: "flex-end" }}>
          <div style={{ flex: 1, minWidth: 220 }}>
            <Input
              label={t("settingsHotkeyShortcut")}
              hint={t("settingsHotkeyShortcutHint")}
              value={hotkeyInput}
              dir="ltr"
              disabled={hotkeyBusy || !settings.global_hotkey_enabled}
              onChange={(e) => setHotkeyInput(e.currentTarget.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  void applyHotkey({ global_hotkey: hotkeyInput });
                }
              }}
            />
          </div>
          <Button
            onClick={() => void applyHotkey({ global_hotkey: hotkeyInput })}
            disabled={hotkeyBusy || !settings.global_hotkey_enabled}
          >
            {hotkeyBusy ? <Spinner /> : null} {t("settingsHotkeyApply")}
          </Button>
          <Button
            variant="ghost"
            onClick={() => void applyHotkey({ global_hotkey: "Ctrl+Alt+W" })}
            disabled={hotkeyBusy || !settings.global_hotkey_enabled}
          >
            {t("settingsHotkeyReset")}
          </Button>
        </div>
        <div className="row-wrap" style={{ marginTop: 12 }}>
          {hotkeyStatus === null ? null : !hotkeyStatus.supported ? (
            <span className="pill pill-muted">{t("settingsHotkeyUnsupported")}</span>
          ) : !hotkeyStatus.enabled ? (
            <span className="pill pill-muted">{t("settingsHotkeyDisabled")}</span>
          ) : hotkeyStatus.registered ? (
            <span className="pill pill-success">
              {t("settingsHotkeyRegistered")}: <span dir="ltr">{hotkeyStatus.shortcut}</span>
            </span>
          ) : (
            <span className="pill pill-danger">
              {t("settingsHotkeyFailed")}: <span dir="ltr">{hotkeyStatus.shortcut}</span>
            </span>
          )}
        </div>
        {hotkeyError ? (
          <p className="error-text" style={{ marginTop: 8 }}>{hotkeyError}</p>
        ) : hotkeyStatus?.error ? (
          <p className="error-text" style={{ marginTop: 8 }}>{hotkeyStatus.error}</p>
        ) : null}
        <p className="card-sub" style={{ marginTop: 8 }}>{t("settingsHotkeyConflictHint")}</p>
      </section>

      <section className="card">
        <h2 className="card-title">{t("settingsTray")}</h2>
        <p className="card-sub" style={{ marginTop: 6 }}>{t("settingsTrayHint")}</p>
        <div style={{ marginTop: 12 }}>
          <Checkbox
            label={t("settingsTrayCloseToTray")}
            checked={settings.close_to_tray}
            disabled={saving}
            onChange={(v) => void save({ close_to_tray: v })}
          />
        </div>
        <div style={{ marginTop: 8 }}>
          <Checkbox
            label={t("settingsTrayMinimizeToTray")}
            checked={settings.minimize_to_tray}
            disabled={saving}
            onChange={(v) => void save({ minimize_to_tray: v })}
          />
        </div>
        <p className="card-sub" style={{ marginTop: 8 }}>{t("settingsTrayNote")}</p>
      </section>

      <section className="card">
        <h2 className="card-title">{t("settingsStartup")}</h2>
        <p className="card-sub" style={{ marginTop: 6 }}>{t("settingsStartupHint")}</p>
        <div style={{ marginTop: 12 }}>
          <Checkbox
            label={t("settingsAutostart")}
            checked={autostart?.enabled ?? settings.autostart_enabled}
            disabled={
              autostartBusy ||
              autostart === null ||
              !autostart.supported ||
              (autostart.portable && !autostart.enabled)
            }
            onChange={(v) => void toggleAutostart(v)}
          />
        </div>
        <div style={{ marginTop: 8 }}>
          <Checkbox
            label={t("settingsAutostartMinimized")}
            checked={settings.autostart_minimized}
            disabled={saving || !(autostart?.enabled ?? settings.autostart_enabled)}
            onChange={(v) => void save({ autostart_minimized: v })}
          />
        </div>
        <p className="card-sub" style={{ marginTop: 8 }}>
          {t("settingsAutostartMinimizedHint")}
        </p>
        <div className="row-wrap" style={{ marginTop: 12 }}>
          {autostart === null ? null : !autostart.supported ? (
            <span className="pill pill-muted">{t("settingsAutostartUnsupported")}</span>
          ) : autostart.enabled ? (
            <span className="pill pill-success">{t("settingsAutostartOn")}</span>
          ) : (
            <span className="pill pill-muted">{t("settingsAutostartOff")}</span>
          )}
        </div>
        {autostart?.portable ? (
          <p className="card-sub" style={{ marginTop: 8 }}>{t("settingsAutostartPortable")}</p>
        ) : null}
        {autostartError ? (
          <p className="error-text" style={{ marginTop: 8 }}>{autostartError}</p>
        ) : autostart?.error ? (
          <p className="error-text" style={{ marginTop: 8 }}>{autostart.error}</p>
        ) : null}

        <h3 className="card-title" style={{ marginTop: 20 }}>{t("settingsUpdates")}</h3>
        <p className="card-sub" style={{ marginTop: 6 }}>{t("settingsUpdatesHint")}</p>
        <div style={{ marginTop: 12 }}>
          <Checkbox
            label={t("settingsUpdatePeriodic")}
            checked={settings.periodic_update_check}
            disabled={saving}
            onChange={(v) => void save({ periodic_update_check: v })}
          />
        </div>
        <p className="card-sub" style={{ marginTop: 8 }}>{t("settingsUpdatePeriodicHint")}</p>
        <div className="row-wrap" style={{ marginTop: 12 }}>
          <Button onClick={() => void runUpdateCheck()} disabled={updateChecking}>
            {updateChecking ? <Spinner /> : null}
            {updateChecking ? t("settingsUpdateChecking") : t("settingsUpdateCheckNow")}
          </Button>
        </div>
        {updateError ? <p className="error-text" style={{ marginTop: 8 }}>{updateError}</p> : null}
        {updateCheck === null ? (
          <p className="card-sub" style={{ marginTop: 8 }}>{t("settingsUpdateNeverChecked")}</p>
        ) : (
          <>
            <p className="card-sub" style={{ marginTop: 8 }}>
              {t("settingsUpdateLastChecked")}:{" "}
              <span dir="ltr">{updateCheck.checked_at}</span>
            </p>
            {[updateCheck.app, updateCheck.engine].map((check) => (
              <UpdateCheckRow
                key={check.target}
                check={check}
                label={
                  check.target === "app" ? t("settingsUpdateApp") : t("settingsUpdateEngine")
                }
                stateLabel={
                  check.state === "no_release"
                    ? t("settingsUpdateNoRelease")
                    : check.state === "up_to_date"
                      ? t("settingsUpdateUpToDate")
                      : check.state === "update_available"
                        ? t("settingsUpdateAvailable")
                        : check.state === "newer_than_latest"
                          ? t("settingsUpdateNewer")
                          : t("settingsUpdateError")
                }
                currentLabel={t("settingsUpdateCurrent")}
                latestLabel={t("settingsUpdateLatest")}
                openLabel={t("settingsUpdateOpenReleases")}
                onOpen={() =>
                  void api
                    .openReleasesPage(check.target)
                    .catch((err) => pushToast(errMessage(err), "error"))
                }
              />
            ))}
          </>
        )}
      </section>

      <section className="card">
        <h2 className="card-title">{t("settingsEngine")}</h2>
        <dl className="kv" style={{ marginTop: 8 }}>
          <dt>{t("homeEngineVersion")}</dt>
          <dd>{engine?.version ?? t("commonUnknown")}</dd>
          <dt>{t("homeEnginePath")}</dt>
          <dd className="path">{engine?.path ?? t("commonUnknown")}</dd>
          <dt>{t("homeEngineFeatures")}</dt>
          <dd>{engine?.features.length ? engine.features.join(", ") : "—"}</dd>
        </dl>
        <div style={{ marginTop: 12 }}>
          <Checkbox
            label={t("settingsEngineNetwork")}
            checked={settings.allow_engine_network}
            disabled={saving}
            onChange={(v) => void save({ allow_engine_network: v })}
          />
        </div>
        <p className="card-sub" style={{ marginTop: 8 }}>{t("settingsEngineNetworkHint")}</p>
        <div className="row-wrap" style={{ marginTop: 12 }}>
          <Button onClick={() => void runDoctor()} disabled={doctorRunning}>
            {doctorRunning ? <Spinner /> : null}
            {t("settingsRunDoctor")}
          </Button>
          <Button variant="ghost" onClick={() => void reloadEngine()}>
            {t("commonRefresh")}
          </Button>
        </div>
        {doctorError ? <p className="error-text" style={{ marginTop: 8 }}>{doctorError}</p> : null}
        {doctorRaw !== null ? (
          <>
            <h3 className="card-title" style={{ marginTop: 16 }}>
              {t("settingsEngineDoctor")}
            </h3>
            <p className="card-sub">{t("settingsEngineDoctorHint")}</p>
            <pre className="mono-block" style={{ marginTop: 8 }}>
              {doctorRaw}
            </pre>
          </>
        ) : null}
      </section>

      <FontSetupCard />

      <section className="card">
        <h2 className="card-title">{t("backupTitle")}</h2>
        <p className="card-sub" style={{ marginTop: 6 }}>{t("backupExportHint")}</p>
        <p className="card-sub" style={{ marginTop: 4 }}>{t("backupImportHint")}</p>
        <div className="row-wrap" style={{ marginTop: 12 }}>
          <Button onClick={() => void doExportBackup()} disabled={backupBusy !== null}>
            {backupBusy === "export" ? <Spinner /> : null} {t("backupExport")}
          </Button>
          <Button onClick={() => void doImportBackup()} disabled={backupBusy !== null}>
            {backupBusy === "import" ? <Spinner /> : null} {t("backupImport")}
          </Button>
        </div>
        {backupError ? <p className="error-text" style={{ marginTop: 8 }}>{backupError}</p> : null}
        {backupSummary ? (
          <div style={{ marginTop: 12 }}>
            <h3 className="card-title">
              {backupSummary.mode === "export" ? t("backupExported") : t("backupImported")}
            </h3>
            <dl className="kv" style={{ marginTop: 8 }}>
              <dt>{t("backupCounts")}</dt>
              <dd className="path" dir="ltr">{backupSummary.summary.path}</dd>
              <dt>{t("backupPresets")}</dt>
              <dd>{backupSummary.summary.presets}</dd>
              <dt>{t("backupLibraryItems")}</dt>
              <dd>{backupSummary.summary.library_items}</dd>
              <dt>{t("backupTemplates")}</dt>
              <dd>{backupSummary.summary.templates}</dd>
              <dt>{t("backupWorkflows")}</dt>
              <dd>{backupSummary.summary.workflows}</dd>
              <dt>{t("backupWatchFolders")}</dt>
              <dd>{backupSummary.summary.watch_folders}</dd>
              <dt>{t("backupRecent")}</dt>
              <dd>{backupSummary.summary.recent}</dd>
            </dl>
          </div>
        ) : null}
      </section>

      <section className="card">
        <h2 className="card-title">{t("settingsWindowsTitle")}</h2>
        <p className="card-sub" style={{ marginTop: 6 }}>{t("settingsWindowsBody")}</p>
        <ul style={{ marginTop: 8, paddingInlineStart: 18, fontSize: 13, color: "var(--text-secondary)", display: "flex", flexDirection: "column", gap: 4 }}>
          <li>{t("settingsWindowsContextMenu")}</li>
          <li>{t("settingsWindowsSendTo")}</li>
          <li>{t("settingsWindowsAssociations")}</li>
        </ul>
        <p className="card-sub" style={{ marginTop: 8 }}>{t("settingsWindowsNote")}</p>
      </section>

      <section className="card">
        <h2 className="card-title">{t("settingsTts")}</h2>
        <p className="card-sub" style={{ marginTop: 6 }}>{t("settingsTtsHint")}</p>
        {ttsLoading ? (
          <div style={{ padding: 16, display: "flex", justifyContent: "center" }}>
            <Spinner />
          </div>
        ) : ttsError ? (
          <p className="error-text" style={{ marginTop: 8 }}>{ttsError}</p>
        ) : tts ? (
          <>
            <div style={{ marginTop: 12 }}>
              {tts.available ? (
                <span className="pill pill-success">{t("statusAvailable")}</span>
              ) : (
                <span className="pill pill-warning">{t("statusUnavailable")}</span>
              )}
            </div>
            <dl className="kv" style={{ marginTop: 12 }}>
              <dt>{t("settingsTtsEngines")}</dt>
              <dd>{tts.engines.length > 0 ? tts.engines.join(", ") : t("settingsTtsEnginesNone")}</dd>
              <dt>{t("settingsTtsTranslation")}</dt>
              <dd>{tts.translation_available ? t("commonYes") : t("commonNo")}</dd>
              <dt>{t("settingsTtsTranslationNote")}</dt>
              <dd>{tts.translation_note}</dd>
            </dl>
            <p className="card-sub" style={{ marginTop: 8 }}>{tts.reason}</p>
          </>
        ) : null}
      </section>

      <section className="card">
        <h2 className="card-title">{t("settingsPdf")}</h2>
        <p className="card-sub" style={{ marginTop: 6 }}>{t("settingsPdfHint")}</p>
        {pdfLoading ? (
          <div style={{ padding: 16, display: "flex", justifyContent: "center" }}>
            <Spinner />
          </div>
        ) : pdfError ? (
          <p className="error-text" style={{ marginTop: 8 }}>{pdfError}</p>
        ) : pdf ? (
          <>
            <dl className="kv" style={{ marginTop: 12 }}>
              <dt>{t("settingsPdfCompress")}</dt>
              <dd>{pdf.compress_available ? t("commonYes") : t("commonNo")}</dd>
              <dt>{t("settingsPdfEncrypt")}</dt>
              <dd>{pdf.encrypt_available ? t("commonYes") : t("commonNo")}</dd>
              <dt>{t("settingsPdfEngine")}</dt>
              <dd>{pdf.engine_pdf ? t("commonYes") : t("commonNo")}</dd>
              <dt>{t("settingsPdfTools")}</dt>
              <dd>{pdf.tools.length > 0 ? pdf.tools.join(", ") : t("settingsPdfToolsNone")}</dd>
            </dl>
            <p className="card-sub" style={{ marginTop: 8 }}>{pdf.reason}</p>
          </>
        ) : null}
      </section>

      <section className="card">
        <h2 className="card-title">{t("settingsMobile")}</h2>
        <h3 className="card-title" style={{ marginTop: 12 }}>{t("settingsAndroid")}</h3>
        <ul style={{ marginTop: 8, paddingInlineStart: 18, fontSize: 13, color: "var(--text-secondary)", display: "flex", flexDirection: "column", gap: 4 }}>
          <li>{t("settingsAndroidCore")}</li>
          <li>{t("settingsAndroidEngine")}</li>
          <li>{t("settingsAndroidVerification")}</li>
        </ul>
        <p className="card-sub" style={{ marginTop: 8 }}>{t("settingsAndroidNote")}</p>

        <h3 className="card-title" style={{ marginTop: 20 }}>{t("settingsPlugins")}</h3>
        <p className="card-sub" style={{ marginTop: 4 }}>{t("settingsPluginsHint")}</p>
        <p className="card-sub" style={{ marginTop: 4 }}>{t("settingsPluginsModel")}</p>
        <p className="card-sub" style={{ marginTop: 4 }}>{t("settingsPluginsPolicy")}</p>
        <div className="row-wrap" style={{ marginTop: 12 }}>
          <Button size="sm" onClick={() => void reloadPlugins()} disabled={pluginsLoading}>
            {pluginsLoading ? <Spinner /> : null} {t("commonRefresh")}
          </Button>
        </div>
        {pluginsError ? <p className="error-text" style={{ marginTop: 8 }}>{pluginsError}</p> : null}
        {pluginsLoading ? (
          <div style={{ padding: 16, display: "flex", justifyContent: "center" }}>
            <Spinner />
          </div>
        ) : plugins.length === 0 ? (
          <p className="muted" style={{ fontSize: 13, marginTop: 8 }}>{t("settingsPluginsEmpty")}</p>
        ) : (
          <div className="stack" style={{ marginTop: 12 }}>
            {plugins.map((plugin) => (
              <div key={plugin.id} className="file-row" style={{ alignItems: "flex-start" }}>
                <div className="file-row-main">
                  <div className="file-row-name">{plugin.name}</div>
                  <div className="file-row-meta" dir="ltr">
                    {plugin.id} · {plugin.version} · {t("settingsPluginEntryPoint")}: {plugin.entry_point}
                  </div>
                  <div className="stack" style={{ marginTop: 8 }}>
                    {plugin.permissions.map((perm) => {
                      const granted = plugin.granted.includes(perm);
                      const busy = pluginBusy === `${plugin.id}:${perm}`;
                      return (
                        <Checkbox
                          key={perm}
                          label={`${perm} — ${granted ? t("settingsPluginsGranted") : t("settingsPluginsDenied")}`}
                          checked={granted}
                          disabled={busy}
                          onChange={(v) => void togglePluginPermission(plugin, perm, v)}
                        />
                      );
                    })}
                  </div>
                </div>
              </div>
            ))}
          </div>
        )}
      </section>

      <section className="card">
        <h2 className="card-title">{t("settingsPortable")}</h2>
        <p className="card-sub" style={{ marginTop: 6 }}>{t("settingsPortableHint")}</p>
        {portable ? (
          <>
            <div className="row-wrap" style={{ marginTop: 12 }}>
              {portable.mode === "portable" ? (
                <span className="pill pill-success">{t("settingsPortableModePortable")}</span>
              ) : portable.mode === "portable-fallback" ? (
                <span className="pill pill-warning">{t("settingsPortableModeFallback")}</span>
              ) : (
                <span className="pill pill-muted">{t("settingsPortableModeInstalled")}</span>
              )}
            </div>
            <dl className="kv" style={{ marginTop: 12 }}>
              <dt>{t("settingsPortableDataDir")}</dt>
              <dd className="path" dir="ltr">{portable.data_dir}</dd>
            </dl>
            {portable.warning ? (
              <p className="error-text" style={{ marginTop: 8 }}>{portable.warning}</p>
            ) : null}
          </>
        ) : null}
      </section>

      <section className="card">
        <h2 className="card-title">{t("settingsAbout")}</h2>
        <p className="card-sub" style={{ marginTop: 6 }}>
          {t("settingsAboutText")}
        </p>
      </section>
    </div>
  );
}

function UpdateCheckRow({
  check,
  label,
  stateLabel,
  currentLabel,
  latestLabel,
  openLabel,
  onOpen,
}: {
  check: ReleaseCheck;
  label: string;
  stateLabel: string;
  currentLabel: string;
  latestLabel: string;
  openLabel: string;
  onOpen: () => void;
}) {
  return (
    <div style={{ marginTop: 12 }}>
      <div className="row-wrap" style={{ alignItems: "center" }}>
        <strong>{label}</strong>
        <span
          className={
            check.state === "update_available"
              ? "pill pill-success"
              : check.state === "error"
                ? "pill pill-danger"
                : "pill pill-muted"
          }
        >
          {stateLabel}
        </span>
        <span className="card-sub" dir="ltr">
          {currentLabel} {check.current_version}
          {check.latest_version ? ` · ${latestLabel} ${check.latest_version}` : ""}
        </span>
        <Button variant="ghost" onClick={onOpen}>
          {openLabel}
        </Button>
      </div>
      {check.error ? (
        <p className="error-text" style={{ marginTop: 6 }}>{check.error}</p>
      ) : null}
    </div>
  );
}
