import type { ButtonHTMLAttributes, ReactNode } from "react";

type Variant = "primary" | "secondary" | "ghost" | "danger";
type Size = "md" | "sm" | "icon";

interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: Variant;
  size?: Size;
  /** Shown as the native tooltip and (for disabled buttons) the reason. */
  reason?: string;
  children: ReactNode;
}

export function Button({
  variant = "secondary",
  size = "md",
  reason,
  children,
  title,
  ...rest
}: ButtonProps) {
  const cls = [
    "btn",
    variant === "primary" ? "btn-primary" : "",
    variant === "ghost" ? "btn-ghost" : "",
    variant === "danger" ? "btn-danger" : "",
    size === "sm" ? "btn-sm" : "",
    size === "icon" ? "btn-icon" : "",
  ]
    .filter(Boolean)
    .join(" ");
  return (
    <button
      type="button"
      className={cls}
      title={title ?? reason}
      aria-disabled={rest.disabled ? true : undefined}
      {...rest}
    >
      {children}
    </button>
  );
}
