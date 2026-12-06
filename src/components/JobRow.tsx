import type { ReactNode } from "react";
import { basename, type Job } from "../api";
import { StatusPill } from "./StatusPill";

export function JobRow({
  job,
  actions,
  expanded,
  onToggle,
  children,
}: {
  job: Job;
  actions?: ReactNode;
  expanded?: boolean;
  onToggle?: () => void;
  children?: ReactNode;
}) {
  return (
    <div className="job-row" style={{ flexDirection: "column", alignItems: "stretch", gap: 4 }}>
      <div style={{ display: "flex", alignItems: "center", gap: 12 }}>
        <div className="job-row-main">
          <div className="job-row-name" title={job.input_path}>
            {job.kind} — {basename(job.input_path)}
          </div>
          <div className="job-row-meta">
            <span className="path">{job.input_path}</span>
            {job.to_format ? ` → ${job.to_format}` : ""}
            {job.output_path ? ` · ${basename(job.output_path)}` : ""}
          </div>
        </div>
        <StatusPill status={job.status} />
        {actions ? <div className="job-row-actions">{actions}</div> : null}
        {onToggle ? (
          <button
            type="button"
            className="btn btn-ghost btn-sm"
            onClick={onToggle}
            aria-expanded={expanded}
          >
            {expanded ? "▴" : "▾"}
          </button>
        ) : null}
      </div>
      {expanded && children ? (
        <div style={{ borderTop: "1px solid var(--border)", paddingTop: 8 }}>{children}</div>
      ) : null}
    </div>
  );
}
