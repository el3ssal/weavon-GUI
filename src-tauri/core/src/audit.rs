//! Conversion loss reporting: the engine `audit` subcommand and the
//! convert `--loss-report=json` stderr report (same JSON schema).
//!
//! Verified live against the pinned engine v0.3.0 (2026-12-10):
//! - `audit INPUT --to FORMAT --format json` writes ONE JSON object
//!   to stdout: `{version, source_format, target_format,
//!   summary{events,dropped,degraded,flattened,categories,
//!   fidelity_score,status}, events[{code,severity,category,origin,
//!   message,subject,node_path,node_kind,location,count}]}`.
//! - `--fail-on` defaults to `dropped` (exit 1 when a dropped event
//!   exists); `never` always exits 0. This app defaults to `never`:
//!   the audit informs, it never blocks a conversion.
//! - audit accepts `--compat=native` only from the hardening set;
//!   `--no-config` / `--offline` / `--diagnostics` exit 6.
//! - Convert with `--loss-report=json --diagnostics=json` writes the
//!   loss JSON as ONE stderr line FIRST, then the diagnostics JSON
//!   array line; human warning lines may precede both. The loss
//!   report never changes the conversion exit code.

use crate::argv::audit_argv;
use crate::engine::{Engine, QUICK_TIMEOUT};
use crate::models::{AuditRequest, AuditResult, LossReport};
use crate::security;
use std::path::Path;

/// Parse one loss-report JSON document (audit stdout, or the loss
/// line of convert stderr). Returns `None` for anything that is not
/// the documented schema — callers keep the raw text as fallback.
pub fn parse_loss_report(text: &str) -> Option<LossReport> {
    let value: serde_json::Value = serde_json::from_str(text.trim()).ok()?;
    // Shape gate: a diagnostics array or unrelated JSON must not
    // deserialize into an empty report by accident.
    let object = value.as_object()?;
    if !object.contains_key("summary") || !object.contains_key("events") {
        return None;
    }
    serde_json::from_value(value).ok()
}

/// Split convert stderr into (loss report, remaining stderr). The
/// loss JSON is a single line starting with `{`; diagnostics JSON
/// is an array line and human warnings are plain lines — both stay
/// in the remainder for `format_engine_stderr`. When no loss line
/// parses, the stderr is returned unchanged.
pub fn extract_loss_report(stderr: &str) -> (Option<LossReport>, String) {
    let mut report = None;
    let mut kept: Vec<&str> = Vec::new();
    for line in stderr.lines() {
        let trimmed = line.trim();
        if report.is_none()
            && trimmed.starts_with('{')
            && let Some(parsed) = parse_loss_report(trimmed)
        {
            report = Some(parsed);
            continue;
        }
        kept.push(line);
    }
    if report.is_none() {
        return (None, stderr.to_string());
    }
    (report, kept.join("\n"))
}

/// Run `weavon audit` for one file. A parsed report is returned
/// even when the engine exits 1 under `--fail-on`; a hard engine
/// failure (unreadable input, unknown format) is an `Err` with the
/// engine's own message. Unparseable stdout keeps `raw` with
/// `report: None` instead of failing.
pub fn audit_document(engine: &Engine, req: &AuditRequest) -> Result<AuditResult, String> {
    let input = security::absolutize_input(Path::new(&req.input_path))?;
    security::validate_format_token(&req.to_format)?;
    if let Some(from) = &req.from_format
        && !from.is_empty()
    {
        security::validate_format_token(from)?;
    }
    let fail_on = req.fail_on.as_deref().unwrap_or("never");
    if !matches!(fail_on, "dropped" | "degraded" | "any" | "never") {
        return Err(format!(
            "audit fail-on must be dropped, degraded, any or never, got {fail_on}"
        ));
    }
    let argv = audit_argv(
        &input.display().to_string(),
        req.from_format.as_deref().filter(|f| !f.is_empty()),
        &req.to_format,
        fail_on,
    );
    let out = engine.run(&argv, QUICK_TIMEOUT)?;
    let report = parse_loss_report(&out.stdout);
    if report.is_none() && !out.status.success() {
        let detail = out.error_detail();
        return Err(format!(
            "audit failed (exit {}): {}",
            out.status,
            if detail.is_empty() {
                "no error output".to_string()
            } else {
                detail
            }
        ));
    }
    Ok(AuditResult {
        report,
        raw: out.stdout,
        exit_code: out.status.code(),
        truncated_stdout: out.truncated_stdout,
        truncated_stderr: out.truncated_stderr,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Real engine v0.3.0 output captured live 2026-12-10 (markdown
    // with footnote/table/code/div/math/link/image -> plain).
    const AUDIT_LOSS: &str = include_str!("../tests/fixtures/audit-loss.json");
    const AUDIT_LOSSLESS: &str = include_str!("../tests/fixtures/audit-lossless.json");
    // Convert stderr: loss JSON line, then diagnostics `[]` line.
    const LOSS_STDERR: &str = include_str!("../tests/fixtures/loss-stderr.txt");
    // Convert stderr with a human warning BEFORE the loss JSON.
    const LOSS_STDERR_WARNING: &str = include_str!("../tests/fixtures/loss-stderr-warning.txt");

    #[test]
    fn parses_real_audit_loss_report() {
        let report = parse_loss_report(AUDIT_LOSS).expect("real audit JSON parses");
        assert_eq!(report.version, 1);
        assert_eq!(report.source_format, "markdown");
        assert_eq!(report.target_format, "plain");
        assert_eq!(report.summary.events, 9);
        assert_eq!(report.summary.dropped, 2);
        assert_eq!(report.summary.degraded, 2);
        assert_eq!(report.summary.flattened, 5);
        assert_eq!(report.summary.fidelity_score, 67);
        assert_eq!(report.summary.status, "dropped");
        assert_eq!(report.events.len(), 9);
        let image = report
            .events
            .iter()
            .find(|e| e.code == "image-dropped")
            .expect("image event");
        assert_eq!(image.severity, "dropped");
        assert_eq!(image.subject.as_deref(), Some("pic.png"));
        let loc = image.location.as_ref().expect("location");
        assert_eq!(loc.start_line, Some(21));
    }

    #[test]
    fn parses_real_audit_lossless_report() {
        let report = parse_loss_report(AUDIT_LOSSLESS).expect("lossless parses");
        assert_eq!(report.summary.events, 0);
        assert_eq!(report.summary.fidelity_score, 100);
        assert_eq!(report.summary.status, "lossless");
        assert!(report.events.is_empty());
    }

    #[test]
    fn rejects_non_report_json() {
        assert!(parse_loss_report("[]").is_none());
        assert!(parse_loss_report("{}").is_none());
        assert!(parse_loss_report("not json").is_none());
        assert!(
            parse_loss_report(r#"[{"code":"W_X","message":"m"}]"#).is_none(),
            "diagnostics array is not a loss report"
        );
    }

    #[test]
    fn extracts_loss_line_from_convert_stderr() {
        let (report, rest) = extract_loss_report(LOSS_STDERR);
        let report = report.expect("loss line extracted");
        assert_eq!(report.summary.dropped, 2);
        // Diagnostics array stays for format_engine_stderr.
        assert_eq!(rest.trim(), "[]");
    }

    #[test]
    fn extracts_loss_line_after_human_warning() {
        let (report, rest) = extract_loss_report(LOSS_STDERR_WARNING);
        let report = report.expect("loss line extracted");
        assert_eq!(report.summary.status, "lossless");
        assert!(rest.contains("[WARNING] Deprecated: --self-contained"));
        assert!(rest.contains("[]"));
        assert!(!rest.contains("\"fidelity_score\""));
    }

    #[test]
    fn no_loss_line_leaves_stderr_unchanged() {
        let (report, rest) = extract_loss_report("[]\n");
        assert!(report.is_none());
        assert_eq!(rest, "[]\n");
        let (report, rest) = extract_loss_report("");
        assert!(report.is_none());
        assert_eq!(rest, "");
    }
}
