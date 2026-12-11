import { useApp } from "../app-context";
import { useI18n } from "../i18n";

export function StatusBar({
  format,
  wordCount,
}: {
  format?: string | null;
  wordCount?: number | null;
}) {
  const { engine, settings, updateSettings, activeJobs, pushToast } = useApp();
  const { t, language } = useI18n();

  const toggleTheme = () => {
    // Existing cycle unchanged (dark/system -> light/dark as before);
    // AMOLED, being a dark theme, toggles to light like dark does.
    const next =
      settings.theme === "dark" || settings.theme === "amoled"
        ? "light"
        : "dark";
    updateSettings({ theme: next }).catch(() => pushToast(t("settingsSaveFailed"), "error"));
  };

  const toggleLanguage = () => {
    // Persist through settings (app-context applies + reverts on
    // failure); in-memory only would reset on restart (FE-8).
    updateSettings({ language: language === "en" ? "ar" : "en" }).catch(() =>
      pushToast(t("settingsSaveFailed"), "error"),
    );
  };

  return (
    <footer className="status-bar">
      <span className="status-item">
        <span
          className={`health-dot ${engine?.available ? "health-dot-ok" : "health-dot-bad"}`}
          aria-hidden
        />
        {t("statusBarEngine")}
        {": "}
        {engine?.available
          ? (engine.version ?? t("statusAvailable"))
          : t("statusBarEngineMissing")}
      </span>
      {format ? (
        <>
          <span className="status-sep" aria-hidden />
          <span className="status-item">
            {t("statusBarFormat")}: {format}
          </span>
        </>
      ) : null}
      {wordCount != null ? (
        <>
          <span className="status-sep" aria-hidden />
          <span className="status-item">
            {wordCount.toLocaleString()} {t("commonWords")}
          </span>
        </>
      ) : null}
      <span className="status-sep" aria-hidden />
      <span className="status-item">
        {t("statusBarJobs")}: {activeJobs > 0 ? `${activeJobs} ${t("statusRunning")}` : t("statusBarReady")}
      </span>
      <span className="status-spacer" />
      <button type="button" className="status-item status-toggle" onClick={toggleTheme} title={t("settingsTheme")}>
        {settings.theme === "dark" || settings.theme === "amoled" ? "☾" : settings.theme === "light" ? "☀" : "◐"} {t("settingsTheme")}
      </button>
      <button
        type="button"
        className="status-item status-toggle"
        onClick={toggleLanguage}
        title={t("settingsLanguage")}
      >
        {language === "en" ? "English" : "العربية"}
      </button>
    </footer>
  );
}
