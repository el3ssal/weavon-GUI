import type { JobStatus } from "../api";
import { useI18n } from "../i18n";

const STATUS_CLASS: Record<JobStatus, string> = {
  queued: "pill-queued",
  running: "pill-running",
  succeeded: "pill-succeeded",
  failed: "pill-failed",
  cancelled: "pill-cancelled",
};

export function StatusPill({ status }: { status: JobStatus }) {
  const { t } = useI18n();
  const label: Record<JobStatus, string> = {
    queued: t("statusQueued"),
    running: t("statusRunning"),
    succeeded: t("statusSucceeded"),
    failed: t("statusFailed"),
    cancelled: t("statusCancelled"),
  };
  return (
    <span className={`pill ${STATUS_CLASS[status]}`}>
      <span className="pill-dot" />
      {label[status]}
    </span>
  );
}

export function Pill({
  tone,
  children,
}: {
  tone: "success" | "warning" | "danger" | "info" | "muted";
  children: React.ReactNode;
}) {
  return <span className={`pill pill-${tone}`}>{children}</span>;
}
