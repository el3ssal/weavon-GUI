import { useId, useState, type ReactNode } from "react";

/** Collapsible section with a quiet active-count badge. The toggle
 * is a real button with aria-expanded; content stays mounted only
 * while open so hidden controls never take focus. */
export function Disclosure({
  title,
  activeCount,
  activeLabel,
  defaultOpen = false,
  children,
}: {
  title: string;
  activeCount?: number;
  activeLabel?: string;
  defaultOpen?: boolean;
  children: ReactNode;
}) {
  const [open, setOpen] = useState(defaultOpen);
  const panelId = useId();
  return (
    <div className="disclosure">
      <button
        type="button"
        className="disclosure-toggle"
        aria-expanded={open}
        aria-controls={panelId}
        onClick={() => setOpen((v) => !v)}
      >
        <span aria-hidden="true">{open ? "▾" : "▸"}</span>
        <span>{title}</span>
        {activeCount ? (
          <span className="pill pill-info" style={{ fontVariantNumeric: "tabular-nums" }}>
            {activeCount} {activeLabel ?? ""}
          </span>
        ) : null}
      </button>
      {open ? (
        <div id={panelId} className="stack" style={{ marginTop: 10 }}>
          {children}
        </div>
      ) : null}
    </div>
  );
}
