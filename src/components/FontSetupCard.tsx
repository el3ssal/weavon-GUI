import { useState } from "react";
import { api, errMessage } from "../api";
import { useApp } from "../app-context";
import { pickFolder } from "../dialog";
import { useI18n } from "../i18n";
import { Button } from "./Button";
import { Modal } from "./Modal";
import { Spinner } from "./Spinner";
import { IconFolder } from "./icons";

/**
 * Guided Arabic font setup (Settings, after the Engine card).
 *
 * Four states, kept distinct: checking / not installed / installed /
 * check failed. A failed probe is never shown as "not installed".
 * The download needs explicit per-operation consent in a modal
 * (what, from where, and the equal offline alternative); it never
 * flips the standing engine-network setting. Installing from a
 * folder is fully offline — the engine verifies the pinned SHA-256
 * either way. Progress is an indeterminate spinner only; the engine
 * reports no progress and none is invented.
 */
export function FontSetupCard() {
  const {
    arabicFont,
    arabicFontError,
    arabicFontChecking,
    reloadArabicFont,
    setArabicFont,
    pushToast,
  } = useApp();
  const { t } = useI18n();
  const [consentOpen, setConsentOpen] = useState(false);
  const [busy, setBusy] = useState<"download" | "folder" | null>(null);
  const [result, setResult] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  const finish = async (run: () => Promise<{ status: typeof arabicFont; message: string }>) => {
    setError(null);
    setResult(null);
    try {
      const install = await run();
      if (install.status) setArabicFont(install.status);
      setResult(install.message);
      pushToast(t("fontArabicInstalledToast"), "success");
    } catch (err) {
      setError(errMessage(err));
    } finally {
      setBusy(null);
    }
  };

  const download = () => {
    setConsentOpen(false);
    setBusy("download");
    void finish(() => api.arabicFontInstallNetwork(true));
  };

  const fromFolder = async () => {
    let dir: string | null = null;
    try {
      dir = await pickFolder();
    } catch (err) {
      setError(errMessage(err));
      return;
    }
    if (!dir) return;
    setBusy("folder");
    void finish(() => api.arabicFontInstallFromFolder(dir));
  };

  const checking = arabicFontChecking && !arabicFont && !arabicFontError;
  const checkFailed = !arabicFont && !!arabicFontError && !arabicFontChecking;

  return (
    <section className="card">
      <h2 className="card-title">{t("fontArabicTitle")}</h2>
      <p className="card-sub" style={{ marginTop: 6 }}>
        {t("fontArabicHint")}
      </p>

      <div aria-live="polite">
        {checking ? (
          <div className="row-wrap" style={{ marginTop: 12 }}>
            <Spinner />
            <span>{t("fontArabicChecking")}</span>
          </div>
        ) : checkFailed ? (
          <>
            <p className="error-text" style={{ marginTop: 12 }}>
              {t("fontArabicCheckFailed")}
            </p>
            <p className="error-text" dir="ltr" style={{ marginTop: 4, textAlign: "start" }}>
              {arabicFontError}
            </p>
            <div className="row-wrap" style={{ marginTop: 12 }}>
              <Button onClick={() => void reloadArabicFont()}>{t("fontArabicRetry")}</Button>
            </div>
          </>
        ) : arabicFont?.installed ? (
          <>
            <div style={{ marginTop: 12 }}>
              <span className="pill pill-success">{t("fontArabicInstalled")}</span>
            </div>
            <dl className="kv" style={{ marginTop: 12 }}>
              <dt>{t("fontArabicPath")}</dt>
              <dd className="path" dir="ltr">
                {arabicFont.font_path}
              </dd>
            </dl>
            <div className="row-wrap" style={{ marginTop: 12 }}>
              <Button variant="ghost" onClick={() => void reloadArabicFont()}>
                {t("commonRefresh")}
              </Button>
            </div>
          </>
        ) : arabicFont ? (
          <>
            <div style={{ marginTop: 12 }}>
              <span className="pill pill-warning">{t("fontArabicNotInstalled")}</span>
            </div>
            <dl className="kv" style={{ marginTop: 12 }}>
              <dt>{t("fontArabicPath")}</dt>
              <dd className="path" dir="ltr">
                {arabicFont.font_path}
              </dd>
            </dl>
            <div className="row-wrap" style={{ marginTop: 12 }}>
              <Button
                variant="primary"
                disabled={busy !== null}
                onClick={() => setConsentOpen(true)}
              >
                {busy === "download" ? <Spinner /> : null} {t("fontArabicDownload")}
              </Button>
              <Button disabled={busy !== null} onClick={() => void fromFolder()}>
                {busy === "folder" ? <Spinner /> : <IconFolder size={14} />}{" "}
                {t("fontArabicFromFolder")}
              </Button>
              <Button
                variant="ghost"
                disabled={busy !== null}
                onClick={() => void reloadArabicFont()}
              >
                {t("commonRefresh")}
              </Button>
            </div>
            <p className="card-sub" style={{ marginTop: 8 }}>
              {t("fontArabicFromFolderHint")}
            </p>
          </>
        ) : null}

        {busy !== null ? (
          <div className="row-wrap" style={{ marginTop: 12 }}>
            <Spinner />
            <span>{t("fontArabicInstalling")}</span>
          </div>
        ) : null}
        {result ? (
          <p className="card-sub" dir="ltr" style={{ marginTop: 12, textAlign: "start" }}>
            {result}
          </p>
        ) : null}
        {error ? (
          <p className="error-text" dir="ltr" style={{ marginTop: 12, textAlign: "start" }}>
            {error}
          </p>
        ) : null}
      </div>

      <Modal
        open={consentOpen}
        title={t("fontArabicConsentTitle")}
        onClose={() => setConsentOpen(false)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setConsentOpen(false)}>
              {t("commonCancel")}
            </Button>
            <Button variant="primary" onClick={download}>
              {t("fontArabicConsentConfirm")}
            </Button>
          </>
        }
      >
        <p>{t("fontArabicConsentWhat")}</p>
        {arabicFont ? (
          <dl className="kv" style={{ marginTop: 12 }}>
            <dt>{t("fontArabicConsentFrom")}</dt>
            <dd className="path" dir="ltr">
              {arabicFont.download_url}
            </dd>
            <dt>SHA-256</dt>
            <dd className="path" dir="ltr">
              {arabicFont.sha256}
            </dd>
          </dl>
        ) : null}
        <p style={{ marginTop: 12 }}>{t("fontArabicConsentOnce")}</p>
        <p style={{ marginTop: 8 }}>{t("fontArabicConsentOffline")}</p>
      </Modal>
    </section>
  );
}
