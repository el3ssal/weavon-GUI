import type { ReactNode } from "react";
import { IconFile } from "./icons";

export function EmptyState({
  title,
  hint,
  action,
  icon,
}: {
  title: string;
  hint?: string;
  action?: ReactNode;
  icon?: ReactNode;
}) {
  return (
    <div className="empty-state">
      <span className="empty-state-icon">{icon ?? <IconFile size={28} />}</span>
      <span className="empty-state-title">{title}</span>
      {hint ? <span className="empty-state-hint">{hint}</span> : null}
      {action}
    </div>
  );
}
