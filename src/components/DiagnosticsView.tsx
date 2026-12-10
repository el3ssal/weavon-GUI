import type { EngineDiagnostic } from "../api";
import { useI18n } from "../i18n";

/** Structured engine diagnostics (item 14): W_DIAGRAM_UNSUPPORTED /
 * W_CHART_UNSUPPORTED and friends, with the engine's own message
 * (dir=ltr — it names the exact block) and line:col when known.
 * The block that could not be drawn stays in the output as a code
 * block; this list is how the user finds out why. */
export function DiagnosticsView({
  diagnostics,
}: {
  diagnostics: EngineDiagnostic[];
}) {
  const { t } = useI18n();
  if (diagnostics.length === 0) return null;
  return (
    <div className="stack" style={{ gap: 6 }} aria-live="polite">
      <div className="row-wrap">
        <span className="pill pill-warning" style={{ fontVariantNumeric: "tabular-nums" }}>
          {diagnostics.length} {t("engineDiagnostics")}
        </span>
      </div>
      <ul style={{ margin: 0, paddingInlineStart: 18 }}>
        {diagnostics.map((d, i) => (
          <li key={`${d.code}-${i}`} style={{ fontSize: 13 }}>
            <span dir="ltr" className="path">
              {d.code}
            </span>{" "}
            <span dir="ltr">{d.message}</span>
            {d.span?.start_line ? (
              <span
                dir="ltr"
                style={{ fontVariantNumeric: "tabular-nums", opacity: 0.75 }}
              >
                {" "}
                ({d.span.start_line}:{d.span.start_col ?? 0})
              </span>
            ) : null}
            {d.help ? (
              <span dir="ltr" style={{ opacity: 0.75 }}>
                {" "}
                — {d.help}
              </span>
            ) : null}
          </li>
        ))}
      </ul>
    </div>
  );
}

/** Parse the diagnostics list out of a convert job's result_json. */
export function diagnosticsFromJob(
  resultJson: string | null,
): EngineDiagnostic[] {
  if (!resultJson) return [];
  try {
    const parsed = JSON.parse(resultJson) as {
      diagnostics?: EngineDiagnostic[];
    };
    return Array.isArray(parsed.diagnostics) ? parsed.diagnostics : [];
  } catch {
    return [];
  }
}
