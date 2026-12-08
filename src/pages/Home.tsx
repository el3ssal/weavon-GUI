import { useCallback, useEffect, useState } from "react";
import { api, errMessage, type LibraryItem, type RecentFile } from "../api";
import { useApp } from "../app-context";
import { useI18n } from "../i18n";
import { Button } from "../components/Button";
import { EmptyState } from "../components/EmptyState";
import { FileRow } from "../components/FileRow";
import { Spinner } from "../components/Spinner";
import { IconAlert, IconChunk, IconCompare, IconConvert, IconReader } from "../components/icons";

export function Home() {
  const { navigate, engine, engineError, reloadEngine, openInReader } = useApp();
  const { t } = useI18n();
  const [recent, setRecent] = useState<RecentFile[] | null>(null);
  const [recentError, setRecentError] = useState<string | null>(null);
  const [library, setLibrary] = useState<LibraryItem[] | null>(null);
  const [libraryError, setLibraryError] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      setRecent(await api.listRecent(10));
      setRecentError(null);
    } catch (err) {
      setRecentError(errMessage(err));
    }
    try {
      setLibrary(await api.listLibrary());
      setLibraryError(null);
    } catch (err) {
      setLibraryError(errMessage(err));
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const quickActions = [
    {
      id: "convert" as const,
      icon: <IconConvert />,
      title: t("homeQuickConvert"),
      desc: t("homeQuickConvertDesc"),
    },
    {
      id: "reader" as const,
      icon: <IconReader />,
      title: t("homeQuickReader"),
      desc: t("homeQuickReaderDesc"),
    },
    {
      id: "compare" as const,
      icon: <IconCompare />,
      title: t("homeQuickCompare"),
      desc: t("homeQuickCompareDesc"),
    },
    {
      id: "chunk" as const,
      icon: <IconChunk />,
      title: t("homeQuickChunk"),
      desc: t("homeQuickChunkDesc"),
    },
  ];

  return (
    <div className="page">
      <div className="page-header">
        <h1>{t("homeTitle")}</h1>
        <p>{t("homeWelcome")} {t("dropHint")}</p>
      </div>

      {!engine?.available ? (
        <div className="banner banner-error" role="alert">
          <IconAlert />
          <div className="banner-body">
            <div className="banner-title">{t("homeEngineMissing")}</div>
            <p>{engine?.error ?? engineError ?? t("homeEngineMissingHint")}</p>
            <p style={{ marginTop: 6 }}>{t("homeEngineMissingHint")}</p>
            <div className="row-wrap" style={{ marginTop: 10 }}>
              <Button size="sm" onClick={() => void reloadEngine()}>
                {t("commonRetry")}
              </Button>
              <Button size="sm" onClick={() => navigate("settings")}>
                {t("homeOpenDiagnostics")}
              </Button>
            </div>
          </div>
        </div>
      ) : null}

      <div className="page-grid">
        <section className="card">
          <h2 className="card-title">{t("homeEngineHealth")}</h2>
          {engineError ? (
            <p className="error-text">{engineError}</p>
          ) : engine ? (
            <dl className="kv" style={{ marginTop: 8 }}>
              <dt>{t("homeEngineVersion")}</dt>
              <dd>{engine.version ?? t("commonUnknown")}</dd>
              <dt>{t("homeEnginePath")}</dt>
              <dd className="path">{engine.path ?? t("commonUnknown")}</dd>
              <dt>{t("homeEngineFeatures")}</dt>
              <dd>{engine.features.length > 0 ? engine.features.join(", ") : "—"}</dd>
            </dl>
          ) : (
            <Spinner />
          )}
        </section>

        <section className="card">
          <h2 className="card-title">{t("homeQuickActions")}</h2>
          <div className="stack" style={{ marginTop: 10 }}>
            {quickActions.map((a) => (
              <button
                key={a.id}
                type="button"
                className="btn"
                style={{ justifyContent: "flex-start", padding: "10px 12px" }}
                onClick={() => navigate(a.id)}
              >
                <span style={{ color: "var(--accent)", display: "inline-flex" }}>{a.icon}</span>
                <span style={{ textAlign: "start" }}>
                  <span style={{ display: "block", fontWeight: 600 }}>{a.title}</span>
                  <span
                    style={{
                      display: "block",
                      fontWeight: 400,
                      fontSize: 12,
                      color: "var(--text-muted)",
                    }}
                  >
                    {a.desc}
                  </span>
                </span>
              </button>
            ))}
          </div>
        </section>
      </div>

      <section className="card">
        <h2 className="card-title">{t("homeRecent")}</h2>
        {recentError ? (
          <p className="error-text">{recentError}</p>
        ) : recent === null ? (
          <Spinner />
        ) : recent.length === 0 ? (
          <EmptyState title={t("homeRecentEmpty")} />
        ) : (
          <div className="stack" style={{ marginTop: 10 }}>
            {recent.map((f) => (
              <FileRow
                key={f.path}
                path={f.path}
                meta={f.from_format ?? undefined}
                actions={
                  <Button size="sm" onClick={() => openInReader(f.path)}>
                    {t("commonOpen")}
                  </Button>
                }
              />
            ))}
          </div>
        )}
      </section>

      <section className="card">
        <h2 className="card-title">{t("homeLibrary")}</h2>
        {libraryError ? (
          <p className="error-text">{libraryError}</p>
        ) : library === null ? (
          <Spinner />
        ) : library.length === 0 ? (
          <EmptyState title={t("homeLibraryEmpty")} />
        ) : (
          <div className="stack" style={{ marginTop: 10 }}>
            {library.map((item) => (
              <FileRow
                key={item.id}
                path={item.path}
                meta={new Date(item.added_at).toLocaleString()}
                actions={
                  <Button size="sm" onClick={() => openInReader(item.path)}>
                    {t("commonOpen")}
                  </Button>
                }
              />
            ))}
          </div>
        )}
      </section>
    </div>
  );
}
