import { useState } from "react";
import { api, basename, errMessage, type SearchIndexStats, type SearchResult } from "../api";
import { useApp } from "../app-context";
import { useI18n } from "../i18n";
import { Button } from "../components/Button";
import { EmptyState } from "../components/EmptyState";
import { Input } from "../components/Input";
import { Spinner } from "../components/Spinner";

export function Search() {
  const { openInReader, pushToast } = useApp();
  const { t } = useI18n();

  const [query, setQuery] = useState("");
  const [results, setResults] = useState<SearchResult[] | null>(null);
  const [searched, setSearched] = useState(false);
  const [searching, setSearching] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [stats, setStats] = useState<SearchIndexStats | null>(null);
  const [reindexing, setReindexing] = useState(false);
  const [reindexError, setReindexError] = useState<string | null>(null);

  const runSearch = async () => {
    const q = query.trim();
    if (!q) return;
    setSearching(true);
    setError(null);
    try {
      const hits = await api.searchFulltext(q, 50);
      setResults(hits);
      setSearched(true);
    } catch (err) {
      setError(errMessage(err));
    } finally {
      setSearching(false);
    }
  };

  const reindex = async () => {
    setReindexing(true);
    setReindexError(null);
    try {
      const s = await api.searchReindex();
      setStats(s);
      pushToast(t("searchReindex"), "success");
    } catch (err) {
      setReindexError(errMessage(err));
    } finally {
      setReindexing(false);
    }
  };

  return (
    <div className="page">
      <div className="page-header">
        <h1>{t("searchTitle")}</h1>
        <p>{t("searchSubtitle")}</p>
      </div>

      <section className="card">
        <form
          onSubmit={(e) => {
            e.preventDefault();
            void runSearch();
          }}
        >
          <div className="row-wrap" style={{ alignItems: "end" }}>
            <div style={{ flex: 1, minWidth: 220 }}>
              <Input
                label={t("searchBox")}
                placeholder={t("searchBoxPlaceholder")}
                value={query}
                onChange={(e) => setQuery(e.currentTarget.value)}
                disabled={searching}
              />
            </div>
            <Button
              variant="primary"
              type="submit"
              disabled={query.trim() === "" || searching}
              reason={query.trim() === "" ? t("searchRunHint") : undefined}
            >
              {searching ? <Spinner /> : null} {t("searchRun")}
            </Button>
            <Button onClick={() => void reindex()} disabled={reindexing}>
              {reindexing ? <Spinner /> : null} {t("searchReindex")}
            </Button>
          </div>
        </form>
        {reindexError ? <p className="error-text" style={{ marginTop: 8 }}>{reindexError}</p> : null}
        {stats ? (
          <p className="muted" style={{ fontSize: 13, marginTop: 8 }}>
            {stats.fts_available ? t("searchFtsAvailable") : t("searchFallback")} ·{" "}
            {stats.indexed_items} {t("searchIndexed")}
          </p>
        ) : null}
        {error ? <p className="error-text" style={{ marginTop: 8 }}>{error}</p> : null}
      </section>

      <section className="card">
        <h2 className="card-title">{t("searchResults")}</h2>
        {!searched ? (
          <div style={{ marginTop: 8 }}>
            <EmptyState title={t("searchNoQuery")} hint={t("searchNoQueryHint")} />
          </div>
        ) : searching ? (
          <div style={{ padding: 24, display: "flex", justifyContent: "center" }}>
            <Spinner large />
          </div>
        ) : results && results.length === 0 ? (
          <p className="muted" style={{ fontSize: 13, marginTop: 8 }}>{t("searchNoResults")}</p>
        ) : (
          <div className="stack" style={{ marginTop: 10 }}>
            {results?.map((r) => (
              <div key={r.item_id} className="file-row">
                <div className="file-row-main">
                  <div className="file-row-name">{basename(r.path)}</div>
                  <div className="file-row-meta" dir="ltr">
                    <span className="path">{r.path}</span> · {t("searchRank")}:{" "}
                    {r.rank.toFixed(2)}
                  </div>
                  <div className="muted" style={{ fontSize: 13, marginTop: 4 }}>
                    {r.snippet}
                  </div>
                </div>
                <div className="file-row-actions">
                  <Button size="sm" onClick={() => openInReader(r.path)}>
                    {t("commonOpen")}
                  </Button>
                </div>
              </div>
            ))}
          </div>
        )}
      </section>
    </div>
  );
}
