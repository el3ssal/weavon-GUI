import type { LossReport } from "../api";
import { useI18n } from "../i18n";

const SEVERITIES = ["dropped", "degraded", "flattened"] as const;

/** Structured loss report: fidelity + severity counters, events
 * grouped by severity (dropped first). Engine messages stay in the
 * engine's own words (dir=ltr) — they name the exact element. */
export function LossReportView({ report }: { report: LossReport }) {
  const { t } = useI18n();
  const { summary } = report;
  if (summary.events === 0) {
    return (
      <p style={{ fontSize: 13 }} role="status">
        {t("convertAuditLossless")}{" "}
        <span dir="ltr" style={{ fontVariantNumeric: "tabular-nums" }}>
          {t("convertAuditFidelity")} {summary.fidelity_score}/100
        </span>
      </p>
    );
  }
  const labels: Record<string, string> = {
    dropped: t("convertDropped"),
    degraded: t("convertDegraded"),
    flattened: t("convertFlattened"),
  };
  return (
    <div className="stack" style={{ gap: 8 }}>
      <div className="row-wrap" style={{ fontVariantNumeric: "tabular-nums" }}>
        <span className="pill pill-warning">
          {t("convertAuditFidelity")} {summary.fidelity_score}/100
        </span>
        {SEVERITIES.map((sev) =>
          summary[sev] > 0 ? (
            <span key={sev} className="pill pill-muted">
              {summary[sev]} {labels[sev]}
            </span>
          ) : null,
        )}
        <span dir="ltr" style={{ fontSize: 12 }}>
          {report.source_format} → {report.target_format}
        </span>
      </div>
      {SEVERITIES.map((sev) => {
        const events = report.events.filter((e) => e.severity === sev);
        if (events.length === 0) return null;
        return (
          <div key={sev}>
            <div style={{ fontWeight: 600, fontSize: 13 }}>
              {labels[sev]}{" "}
              <span style={{ fontVariantNumeric: "tabular-nums" }}>({events.length})</span>
            </div>
            <ul style={{ margin: "4px 0 0", paddingInlineStart: 18 }}>
              {events.map((e, i) => (
                <li key={`${e.code}-${i}`} style={{ fontSize: 13 }}>
                  <span dir="ltr">{e.message}</span>
                  {e.location?.start_line ? (
                    <span
                      dir="ltr"
                      style={{ fontVariantNumeric: "tabular-nums", opacity: 0.75 }}
                    >
                      {" "}
                      ({e.location.start_line}:{e.location.start_col ?? 0})
                    </span>
                  ) : null}
                </li>
              ))}
            </ul>
          </div>
        );
      })}
    </div>
  );
}

/** Parse the loss report out of a convert job's result_json. */
export function lossReportFromJob(resultJson: string | null): LossReport | null {
  if (!resultJson) return null;
  try {
    const parsed = JSON.parse(resultJson) as { loss_report?: LossReport | null };
    const report = parsed.loss_report;
    if (report && typeof report === "object" && report.summary && Array.isArray(report.events)) {
      return report;
    }
  } catch {
    // Not a convert result shape; no loss section.
  }
  return null;
}
