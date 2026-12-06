import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";

interface SplitPaneProps {
  /** First pane content. */
  first: ReactNode;
  /** Second pane content. */
  second: ReactNode;
  /** Initial split as a fraction (0..1) of the first pane. Default 0.5. */
  initialSplit?: number;
  direction?: "horizontal" | "vertical";
  min?: number;
  max?: number;
}

/**
 * Two resizable panes with a draggable divider.
 * Sizes are fractions of the container; the divider clamps to [min, max].
 */
export function SplitPane({
  first,
  second,
  initialSplit = 0.5,
  direction = "horizontal",
  min = 0.2,
  max = 0.8,
}: SplitPaneProps) {
  const containerRef = useRef<HTMLDivElement>(null);
  const [split, setSplit] = useState(initialSplit);
  const [dragging, setDragging] = useState(false);
  const dragRef = useRef(false);

  const onPointerMove = useCallback(
    (e: PointerEvent) => {
      if (!dragRef.current || !containerRef.current) return;
      const rect = containerRef.current.getBoundingClientRect();
      const pos =
        direction === "horizontal"
          ? (e.clientX - rect.left) / rect.width
          : (e.clientY - rect.top) / rect.height;
      setSplit(Math.min(max, Math.max(min, pos)));
    },
    [direction, min, max],
  );

  const stopDrag = useCallback(() => {
    dragRef.current = false;
    setDragging(false);
    window.removeEventListener("pointermove", onPointerMove);
  }, [onPointerMove]);

  useEffect(() => () => window.removeEventListener("pointermove", onPointerMove), [onPointerMove]);

  const startDrag = (e: React.PointerEvent) => {
    e.preventDefault();
    dragRef.current = true;
    setDragging(true);
    window.addEventListener("pointermove", onPointerMove);
    window.addEventListener("pointerup", stopDrag, { once: true });
  };

  const isRtl = typeof document !== "undefined" && document.documentElement.dir === "rtl";

  return (
    <div
      ref={containerRef}
      className={`split-pane split-pane-${direction}`}
      dir={direction === "horizontal" && isRtl ? "rtl" : undefined}
    >
      <div className="split-pane-panel" style={{ flex: `0 0 ${split * 100}%` }}>
        {first}
      </div>
      <div
        className={`split-divider split-divider-${direction} ${dragging ? "split-divider-dragging" : ""}`}
        role="separator"
        aria-orientation={direction === "horizontal" ? "vertical" : "horizontal"}
        aria-valuenow={Math.round(split * 100)}
        onPointerDown={startDrag}
      />
      <div className="split-pane-panel" style={{ flex: "1 1 0" }}>
        {second}
      </div>
    </div>
  );
}
