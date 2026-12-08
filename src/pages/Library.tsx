import { useCallback, useEffect, useState } from "react";
import {
  api,
  errMessage,
  type Collection,
  type LibraryItem,
  type RecentFile,
  type WatchEvent,
  type WatchFolder,
} from "../api";
import { useApp } from "../app-context";
import { pickFile, pickFolder } from "../dialog";
import { useI18n } from "../i18n";
import { Button } from "../components/Button";
import { EmptyState } from "../components/EmptyState";
import { FileRow } from "../components/FileRow";
import { Input } from "../components/Input";
import { Modal } from "../components/Modal";
import { Select } from "../components/Select";
import { Spinner } from "../components/Spinner";
import { IconClose } from "../components/icons";

export function Library() {
  const { pushToast, openInReader, pendingDrop, consumeDrop } = useApp();
  const { t } = useI18n();

  const [collections, setCollections] = useState<Collection[] | null>(null);
  const [items, setItems] = useState<LibraryItem[] | null>(null);
  const [recent, setRecent] = useState<RecentFile[] | null>(null);
  const [watchFolders, setWatchFolders] = useState<WatchFolder[] | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [filter, setFilter] = useState<string>("all");
  const [newCollection, setNewCollection] = useState("");
  const [creatingCollection, setCreatingCollection] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState<Collection | null>(null);
  const [deleteBusy, setDeleteBusy] = useState(false);
  const [tagInputs, setTagInputs] = useState<Record<string, string>>({});
  const [scanResults, setScanResults] = useState<Record<string, WatchEvent[]>>({});
  const [scanningId, setScanningId] = useState<string | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);

  const scanFolder = useCallback(
    async (id: string) => {
      setScanningId(id);
      try {
        const events = await api.scanWatchFolder(id);
        setScanResults((prev) => ({ ...prev, [id]: events }));
        setWatchFolders((prev) =>
          prev?.map((f) => (f.id === id ? { ...f, last_scan_at: new Date().toISOString() } : f)) ?? null,
        );
        pushToast(t("watchScanned"), "success");
      } catch (err) {
        pushToast(errMessage(err), "error");
      } finally {
        setScanningId(null);
      }
    },
    [pushToast, t],
  );

  const load = useCallback(async () => {
    try {
      setCollections(await api.listCollections());
      setLoadError(null);
    } catch (err) {
      setLoadError(errMessage(err));
    }
    try {
      setItems(await api.listLibrary());
    } catch (err) {
      pushToast(errMessage(err), "error");
    }
    try {
      setRecent(await api.listRecent(20));
    } catch (err) {
      pushToast(errMessage(err), "error");
    }
    try {
      const folders = await api.listWatchFolders();
      setWatchFolders(folders);
      // Scan runs on page open too: run each folder's scan once.
      for (const f of folders) {
        try {
          const events = await api.scanWatchFolder(f.id);
          setScanResults((prev) => ({ ...prev, [f.id]: events }));
        } catch {
          // A single folder failing to scan must not block the page.
        }
      }
    } catch (err) {
      pushToast(errMessage(err), "error");
    }
  }, [pushToast]);

  useEffect(() => {
    void load();
  }, [load]);

  // Files dropped on the window are added to the library.
  useEffect(() => {
    const dropped = consumeDrop("library");
    if (!dropped) return;
    void (async () => {
      let added = 0;
      for (const path of dropped) {
        try {
          await api.addLibraryItem(path);
          added += 1;
        } catch (err) {
          pushToast(errMessage(err), "error");
        }
      }
      if (added > 0) {
        pushToast(`${t("dropAdded")}: ${added}`, "success");
        await load();
      }
    })();
  }, [pendingDrop, consumeDrop, load, pushToast, t]);

  const createCollection = async () => {
    if (!newCollection.trim()) return;
    setCreatingCollection(true);
    try {
      const c = await api.createCollection(newCollection.trim());
      setCollections((prev) => (prev ? [...prev, c] : [c]));
      setNewCollection("");
      pushToast(t("libraryCollectionCreated"), "success");
    } catch (err) {
      pushToast(errMessage(err), "error");
    } finally {
      setCreatingCollection(false);
    }
  };

  const doDeleteCollection = async () => {
    if (!deleteTarget) return;
    setDeleteBusy(true);
    try {
      await api.deleteCollection(deleteTarget.id);
      setCollections((prev) => prev?.filter((c) => c.id !== deleteTarget.id) ?? null);
      setItems((prev) =>
        prev?.map((i) => (i.collection_id === deleteTarget.id ? { ...i, collection_id: null } : i)) ?? null,
      );
      if (filter === deleteTarget.id) setFilter("all");
      setDeleteTarget(null);
      pushToast(t("libraryCollectionDeleted"), "success");
    } catch (err) {
      pushToast(errMessage(err), "error");
    } finally {
      setDeleteBusy(false);
    }
  };

  const addItem = async () => {
    try {
      const picked = await pickFile();
      if (!picked) return;
      const item = await api.addLibraryItem(picked);
      setItems((prev) => (prev ? [...prev, item] : [item]));
      pushToast(t("libraryItemAdded"), "success");
    } catch (err) {
      pushToast(errMessage(err), "error");
    }
  };

  const removeItem = async (id: string) => {
    setBusyId(id);
    try {
      await api.removeLibraryItem(id);
      setItems((prev) => prev?.filter((i) => i.id !== id) ?? null);
      pushToast(t("libraryItemRemoved"), "success");
    } catch (err) {
      pushToast(errMessage(err), "error");
    } finally {
      setBusyId(null);
    }
  };

  const toggleFavorite = async (item: LibraryItem) => {
    try {
      await api.setLibraryItemFavorite(item.id, !item.favorite);
      setItems((prev) => prev?.map((i) => (i.id === item.id ? { ...i, favorite: !i.favorite } : i)) ?? null);
    } catch (err) {
      pushToast(errMessage(err), "error");
    }
  };

  const setItemCollection = async (item: LibraryItem, collectionId: string) => {
    const next = collectionId === "" ? null : collectionId;
    try {
      await api.setLibraryItemCollection(item.id, next);
      setItems((prev) => prev?.map((i) => (i.id === item.id ? { ...i, collection_id: next } : i)) ?? null);
    } catch (err) {
      pushToast(errMessage(err), "error");
    }
  };

  const addTag = async (item: LibraryItem) => {
    const tag = (tagInputs[item.id] ?? "").trim();
    if (!tag || item.tags.includes(tag)) return;
    try {
      await api.tagLibraryItem(item.id, tag);
      setItems((prev) => prev?.map((i) => (i.id === item.id ? { ...i, tags: [...i.tags, tag] } : i)) ?? null);
      setTagInputs((prev) => ({ ...prev, [item.id]: "" }));
    } catch (err) {
      pushToast(errMessage(err), "error");
    }
  };

  const removeTag = async (item: LibraryItem, tag: string) => {
    try {
      await api.untagLibraryItem(item.id, tag);
      setItems((prev) => prev?.map((i) => (i.id === item.id ? { ...i, tags: i.tags.filter((x) => x !== tag) } : i)) ?? null);
    } catch (err) {
      pushToast(errMessage(err), "error");
    }
  };

  const addWatch = async () => {
    try {
      const dir = await pickFolder();
      if (!dir) return;
      const folder = await api.addWatchFolder(dir);
      setWatchFolders((prev) => (prev ? [...prev, folder] : [folder]));
      pushToast(t("watchAdded"), "success");
      void scanFolder(folder.id);
    } catch (err) {
      pushToast(errMessage(err), "error");
    }
  };

  const removeWatch = async (id: string) => {
    try {
      await api.removeWatchFolder(id);
      setWatchFolders((prev) => prev?.filter((f) => f.id !== id) ?? null);
      pushToast(t("watchRemoved"), "success");
    } catch (err) {
      pushToast(errMessage(err), "error");
    }
  };

  const visibleItems = (items ?? []).filter((i) => {
    if (filter === "all") return true;
    if (filter === "favorites") return i.favorite;
    return i.collection_id === filter;
  });

  const eventLabel = (kind: string) =>
    kind === "added" ? t("watchEventAdded") : kind === "modified" ? t("watchEventModified") : t("watchEventRemoved");

  return (
    <div className="page">
      <div className="page-header">
        <h1>{t("libraryTitle")}</h1>
        <p>{t("librarySubtitle")}</p>
      </div>

      {loadError ? (
        <div className="banner banner-error" role="alert">
          <div className="banner-body">
            <div className="banner-title">{t("commonError")}</div>
            <p>{loadError}</p>
            <div className="row-wrap" style={{ marginTop: 10 }}>
              <Button size="sm" onClick={() => void load()}>{t("commonRetry")}</Button>
            </div>
          </div>
        </div>
      ) : null}

      <div className="page-grid">
        <section className="card">
          <h2 className="card-title">{t("libraryCollections")}</h2>
          {collections === null ? (
            <div style={{ padding: 16 }}><Spinner /></div>
          ) : collections.length === 0 ? (
            <p className="muted" style={{ fontSize: 13, marginTop: 8 }}>{t("libraryNoCollections")}</p>
          ) : (
            <div className="stack" style={{ marginTop: 10 }}>
              {collections.map((c) => (
                <div key={c.id} className="file-row">
                  <div className="file-row-main">
                    <div className="file-row-name">{c.name}</div>
                    <div className="file-row-meta">{new Date(c.created_at).toLocaleString()}</div>
                  </div>
                  <div className="file-row-actions">
                    <Button size="sm" variant="ghost" onClick={() => setFilter(c.id)}>
                      {t("commonOpen")}
                    </Button>
                    <Button size="sm" variant="ghost" onClick={() => setDeleteTarget(c)} aria-label={t("commonDelete")}>
                      <IconClose />
                    </Button>
                  </div>
                </div>
              ))}
            </div>
          )}
          <div className="row-wrap" style={{ marginTop: 12 }}>
            <Input
              label={t("libraryCollectionName")}
              value={newCollection}
              onChange={(e) => setNewCollection(e.currentTarget.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") void createCollection();
              }}
            />
            <Button onClick={() => void createCollection()} disabled={!newCollection.trim() || creatingCollection}>
              {creatingCollection ? <Spinner /> : null} {t("libraryNewCollection")}
            </Button>
          </div>
        </section>

        <section className="card">
          <h2 className="card-title">{t("libraryRecent")}</h2>
          {recent === null ? (
            <div style={{ padding: 16 }}><Spinner /></div>
          ) : recent.length === 0 ? (
            <EmptyState title={t("libraryRecentEmpty")} />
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
      </div>

      <section className="card">
        <div className="row-wrap" style={{ justifyContent: "space-between" }}>
          <h2 className="card-title">{t("libraryItems")}</h2>
          <div className="row-wrap">
            <Select
              label={t("libraryCollection")}
              value={filter}
              onChange={(e) => setFilter(e.currentTarget.value)}
              options={[
                { value: "all", label: t("libraryAll") },
                { value: "favorites", label: t("libraryFavorite") },
                ...(collections ?? []).map((c) => ({ value: c.id, label: c.name })),
              ]}
            />
            <Button size="sm" onClick={() => void addItem()}>{t("libraryAddItem")}</Button>
            <Button size="sm" variant="ghost" onClick={() => void load()}>{t("commonRefresh")}</Button>
          </div>
        </div>
        {items === null ? (
          <div style={{ padding: 20, display: "flex", justifyContent: "center" }}><Spinner /></div>
        ) : visibleItems.length === 0 ? (
          <EmptyState
            title={t("libraryNoItems")}
            hint={t("libraryNoItemsHint")}
            action={
              <Button variant="primary" onClick={() => void addItem()}>{t("libraryAddItem")}</Button>
            }
          />
        ) : (
          <div className="stack" style={{ marginTop: 10 }}>
            {visibleItems.map((item) => (
              <div key={item.id} className="file-row" style={{ flexDirection: "column", alignItems: "stretch" }}>
                <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
                  <div className="file-row-main">
                    <div className="file-row-name">{item.path.split(/[\\/]/).pop() ?? item.path}</div>
                    <div className="file-row-meta" dir="ltr">{item.path}</div>
                  </div>
                  <div className="file-row-actions">
                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={() => void toggleFavorite(item)}
                      aria-label={item.favorite ? t("libraryUnfavorite") : t("libraryFavorite")}
                      title={item.favorite ? t("libraryUnfavorite") : t("libraryFavorite")}
                    >
                      {item.favorite ? "★" : "☆"}
                    </Button>
                    <Button size="sm" onClick={() => openInReader(item.path)}>{t("commonOpen")}</Button>
                    <Button size="sm" variant="ghost" onClick={() => void removeItem(item.id)} disabled={busyId === item.id} aria-label={t("commonDelete")}>
                      <IconClose />
                    </Button>
                  </div>
                </div>
                <div className="row-wrap">
                  <Select
                    label={t("libraryCollection")}
                    value={item.collection_id ?? ""}
                    onChange={(e) => void setItemCollection(item, e.currentTarget.value)}
                    options={[
                      { value: "", label: t("libraryNoCollection") },
                      ...(collections ?? []).map((c) => ({ value: c.id, label: c.name })),
                    ]}
                  />
                  <div className="field">
                    <span className="field-label">{t("libraryTags")}</span>
                    <div className="row-wrap">
                      {item.tags.map((tag) => (
                        <span key={tag} className="pill pill-muted">
                          {tag}
                          <button type="button" className="toast-close" onClick={() => void removeTag(item, tag)} aria-label={`${t("commonRemove")} ${tag}`}>
                            ×
                          </button>
                        </span>
                      ))}
                      <input
                        className="input"
                        style={{ width: 140 }}
                        value={tagInputs[item.id] ?? ""}
                        placeholder={t("libraryTagPlaceholder")}
                        onChange={(e) => setTagInputs((prev) => ({ ...prev, [item.id]: e.currentTarget.value }))}
                        onKeyDown={(e) => {
                          if (e.key === "Enter") void addTag(item);
                        }}
                        aria-label={t("libraryAddTag")}
                      />
                      <Button size="sm" onClick={() => void addTag(item)} disabled={!(tagInputs[item.id] ?? "").trim()}>
                        {t("libraryAddTag")}
                      </Button>
                    </div>
                  </div>
                </div>
              </div>
            ))}
          </div>
        )}
      </section>

      <section className="card">
        <div className="row-wrap" style={{ justifyContent: "space-between" }}>
          <h2 className="card-title">{t("watchTitle")}</h2>
          <Button size="sm" onClick={() => void addWatch()}>{t("watchAdd")}</Button>
        </div>
        {watchFolders === null ? (
          <div style={{ padding: 16 }}><Spinner /></div>
        ) : watchFolders.length === 0 ? (
          <EmptyState title={t("watchTitle")} hint={t("watchEmpty")} />
        ) : (
          <div className="stack" style={{ marginTop: 10 }}>
            {watchFolders.map((f) => {
              const events = scanResults[f.id];
              return (
                <div key={f.id} className="file-row" style={{ flexDirection: "column", alignItems: "stretch" }}>
                  <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
                    <div className="file-row-main">
                      <div className="file-row-name">{f.path}</div>
                      <div className="file-row-meta">
                        {t("watchLastScan")}: {f.last_scan_at ? new Date(f.last_scan_at).toLocaleString() : "—"}
                      </div>
                    </div>
                    <div className="file-row-actions">
                      <Button size="sm" onClick={() => void scanFolder(f.id)} disabled={scanningId === f.id}>
                        {scanningId === f.id ? <Spinner /> : null} {t("watchScan")}
                      </Button>
                      <Button size="sm" variant="ghost" onClick={() => void removeWatch(f.id)}>
                        {t("watchRemove")}
                      </Button>
                    </div>
                  </div>
                  {events === undefined ? null : events.length === 0 ? (
                    <p className="muted" style={{ fontSize: 13 }}>{t("watchNoEvents")}</p>
                  ) : (
                    <div className="stack" style={{ gap: 4 }}>
                      {events.map((ev, i) => (
                        <div key={`${ev.path}-${i}`} className="file-row-meta">
                          {eventLabel(ev.kind)} · <span dir="ltr">{ev.path}</span>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </section>

      <Modal
        open={deleteTarget !== null}
        title={t("libraryDeleteCollectionTitle")}
        onClose={() => setDeleteTarget(null)}
        footer={
          <>
            <Button onClick={() => setDeleteTarget(null)}>{t("commonCancel")}</Button>
            <Button variant="danger" onClick={() => void doDeleteCollection()} disabled={deleteBusy}>
              {deleteBusy ? <Spinner /> : null} {t("commonDelete")}
            </Button>
          </>
        }
      >
        <p>{t("libraryDeleteCollectionBody")}</p>
        {deleteTarget ? <p className="muted" style={{ marginTop: 8 }}>{deleteTarget.name}</p> : null}
      </Modal>
    </div>
  );
}
