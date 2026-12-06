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
  const { t, language, setLanguage } = useI18n();

  const toggleTheme = () => {
    const next = settings.theme === "dark" ? "light" : "dark";
    updateSettings({ theme: next }).catch(() => pushToast(t("settingsSaveFailed"), "error"));
  };

  const toggleLanguage = () => {
    setLanguage(language === "en" ? "ar" : "en");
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
        {settings.theme === "dark" ? "☾" : settings.theme === "light" ? "☀" : "◐"} {t("settingsTheme")}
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
