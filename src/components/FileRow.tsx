import type { ReactNode } from "react";
import { basename, fileExtension } from "../api";

export function FileRow({
  path,
  meta,
  status,
  actions,
}: {
  path: string;
  meta?: string;
  status?: ReactNode;
  actions?: ReactNode;
}) {
  return (
    <div className="file-row">
      <span className="file-row-icon" aria-hidden>
        {fileExtension(path) || "·"}
      </span>
      <div className="file-row-main">
        <div className="file-row-name" title={path}>
          {basename(path)}
        </div>
        <div className="file-row-meta" dir="ltr">
          <span className="path">{path}</span>
          {meta ? ` · ${meta}` : ""}
        </div>
      </div>
      {status}
      {actions ? <div className="file-row-actions">{actions}</div> : null}
    </div>
  );
}
