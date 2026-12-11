import { useCallback, useEffect, useState } from "react";
import {
  api,
  errMessage,
  jobErrorMessage,
  type Job,
  type LibraryItem,
  type RecentFile,
} from "../api";
import { useApp } from "../app-context";
import { pickFile } from "../dialog";
import { useI18n } from "../i18n";
import { Button } from "../components/Button";
import { EmptyState } from "../components/EmptyState";
import { FileRow } from "../components/FileRow";
import { JobRow } from "../components/JobRow";
import { Spinner } from "../components/Spinner";
import { IconClose } from "../components/icons";

export function History() {
  const { pushToast, openInReader } = useApp();
  const { t } = useI18n();
  const [jobs, setJobs] = useState<Job[] | null>(null);
  const [jobsError, setJobsError] = useState<string | null>(null);
  const [recent, setRecent] = useState<RecentFile[] | null>(null);
  const [library, setLibrary] = useState<LibraryItem[] | null>(null);
  const [expanded, setExpanded] = useState<string | null>(null);
  const [busyId, setBusyId] = useState<string | null>(null);

  const load = useCallback(async () => {
    try {
      setJobs(await api.listJobs(50));
      setJobsError(null);
    } catch (err) {
      setJobsError(errMessage(err));
    }
    try {
      setRecent(await api.listRecent(20));
    } catch (err) {
      pushToast(errMessage(err), "error");
    }
    try {
      setLibrary(await api.listLibrary());
    } catch (err) {
      pushToast(errMessage(err), "error");
    }
  }, [pushToast]);

  useEffect(() => {
    void load();
  }, [load]);

  const retry = async (job: Job) => {
    setBusyId(job.id);
    try {
      const retried = await api.retryJob(job.id);
      setJobs((prev) => prev?.map((j) => (j.id === job.id ? retried : j)) ?? null);
      pushToast(t("historyRetried"), "success");
    } catch (err) {
      pushToast(errMessage(err), "error");
    } finally {
      setBusyId(null);
    }
  };

  const cancel = async (job: Job) => {
    setBusyId(job.id);
    try {
      const cancelled = await api.cancelJob(job.id);
      const updated = await api.getJob(job.id);
      if (updated) {
        setJobs((prev) => prev?.map((j) => (j.id === job.id ? updated : j)) ?? null);
      }
      if (cancelled) pushToast(t("historyCancelled"), "success");
      else pushToast(t("toastJobFailed"), "error");
    } catch (err) {
      pushToast(errMessage(err), "error");
    } finally {
      setBusyId(null);
    }
  };

  const addToLibrary = async () => {
    try {
      const picked = await pickFile();
      if (!picked) return;
      const item = await api.addLibraryItem(picked);
      setLibrary((prev) => (prev ? [...prev, item] : [item]));
    } catch (err) {
      pushToast(errMessage(err), "error");
    }
  };

  const removeFromLibrary = async (id: string) => {
    try {
      await api.removeLibraryItem(id);
      setLibrary((prev) => prev?.filter((i) => i.id !== id) ?? null);
    } catch (err) {
      pushToast(errMessage(err), "error");
    }
  };

  return (
    <div className="page">
      <div className="page-header">
        <h1>{t("historyTitle")}</h1>
        <p>{t("historyJobs")}</p>
      </div>

      <section className="card">
        <div className="row-wrap" style={{ justifyContent: "space-between" }}>
          <h2 className="card-title">{t("historyJobs")}</h2>
          <Button size="sm" variant="ghost" onClick={() => void load()}>
            {t("commonRefresh")}
          </Button>
        </div>
        {jobsError ? (
          <p className="error-text" style={{ marginTop: 8 }}>{jobsError}</p>
        ) : jobs === null ? (
          <div style={{ padding: 20, display: "flex", justifyContent: "center" }}>
            <Spinner />
          </div>
        ) : jobs.length === 0 ? (
          <EmptyState title={t("historyJobsEmpty")} />
        ) : (
          <div className="stack" style={{ marginTop: 10 }}>
            {jobs.map((job) => (
              <JobRow
                key={job.id}
                job={job}
                expanded={expanded === job.id}
                onToggle={() => setExpanded(expanded === job.id ? null : job.id)}
                actions={
                  <>
                    {job.status === "failed" || job.status === "cancelled" ? (
                      <Button size="sm" onClick={() => void retry(job)} disabled={busyId === job.id}>
                        {t("historyRetry")}
                      </Button>
                    ) : null}
                    {job.status === "queued" || job.status === "running" ? (
                      <Button size="sm" variant="danger" onClick={() => void cancel(job)} disabled={busyId === job.id}>
                        {t("historyCancel")}
                      </Button>
                    ) : null}
                    {job.output_path && job.status === "succeeded" ? (
                      <Button
                        size="sm"
                        onClick={() => {
                          api.openFile(job.output_path!).catch((err: unknown) =>
                            pushToast(errMessage(err), "error"),
                          );
                        }}
                      >
                        {t("commonOpen")}
                      </Button>
                    ) : null}
                  </>
                }
              >
                <dl className="kv">
                  <dt>{t("historyJobKind")}</dt>
                  <dd>{job.kind}</dd>
                  <dt>{t("historyJobInput")}</dt>
                  <dd className="path">{job.input_path}</dd>
                  {job.output_path ? (
                    <>
                      <dt>{t("historyJobOutput")}</dt>
                      <dd className="path">{job.output_path}</dd>
                    </>
                  ) : null}
                  <dt>{t("historyJobStarted")}</dt>
                  <dd>{job.started_at ?? "—"}</dd>
                  <dt>{t("historyJobFinished")}</dt>
                  <dd>{job.finished_at ?? "—"}</dd>
                  {job.exit_code !== null ? (
                    <>
                      <dt>{t("historyJobExitCode")}</dt>
                      <dd>{job.exit_code}</dd>
                    </>
                  ) : null}
                  {job.error ? (
                    <>
                      <dt>{t("historyJobError")}</dt>
                      <dd style={{ color: "var(--danger)" }}>{jobErrorMessage(job.error)}</dd>
                    </>
                  ) : null}
                </dl>
                {job.log ? (
                  <pre className="mono-block" style={{ marginTop: 8 }}>
                    {job.log}
                  </pre>
                ) : null}
              </JobRow>
            ))}
          </div>
        )}
      </section>

      <div className="page-grid">
        <section className="card">
          <h2 className="card-title">{t("historyRecent")}</h2>
          {recent === null ? (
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
          <div className="row-wrap" style={{ justifyContent: "space-between" }}>
            <h2 className="card-title">{t("historyLibrary")}</h2>
            <Button size="sm" onClick={() => void addToLibrary()}>
              {t("historyAddToLibrary")}
            </Button>
          </div>
          {library === null ? (
            <Spinner />
          ) : library.length === 0 ? (
            <EmptyState title={t("historyLibraryEmpty")} />
          ) : (
            <div className="stack" style={{ marginTop: 10 }}>
              {library.map((item) => (
                <FileRow
                  key={item.id}
                  path={item.path}
                  meta={new Date(item.added_at).toLocaleString()}
                  actions={
                    <>
                      <Button size="sm" onClick={() => openInReader(item.path)}>
                        {t("commonOpen")}
                      </Button>
                      <Button
                        size="sm"
                        variant="ghost"
                        onClick={() => void removeFromLibrary(item.id)}
                        aria-label={t("historyRemoveFromLibrary")}
                      >
                        <IconClose />
                      </Button>
                    </>
                  }
                />
              ))}
            </div>
          )}
        </section>
      </div>
    </div>
  );
}
