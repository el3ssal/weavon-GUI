//! Deep document tools (phase D): redact, extended diff, lint
//! options + SARIF export, fmt options + `--check`, inspect
//! sections. Every engine shape here was verified live against the
//! pinned engine v0.3.0 (2026-12-10) before implementation:
//!
//! - `redact --dry-run --report=json` prints COUNTS ONLY per
//!   category plus metadata key names — never matched values.
//!   `--verify` cannot combine with `--dry-run` (exit 6); a failed
//!   verify exits 1 and the output file is NOT published. The engine
//!   happily overwrites its own input with `-o`, so this module
//!   refuses output == input before spawning.
//! - `diff --exit-code`: exit 1 = documents differ, 0 = identical
//!   (differing is a result, not an error). `--stats` counts ride on
//!   stderr. `docx` (tracked changes, author/date embedded) and
//!   `pdf` are binary: they go to an output file, never stdout text.
//!   `--author`/`--date` annotate html/markdown/json/docx; plain
//!   criticmarkup ignores them (verified: no author in output).
//! - `lint --diagnostics=json|sarif` prints to stdout; exit 1 when
//!   findings reach `--fail-on` (default warning) is a successful
//!   lint. `--disable=W001,W002`; unknown rules exit 6. SARIF rule
//!   names exist only for rules that fired — the UI shows codes.
//! - `fmt --check` prints `would reformat FILE` + exit 1, or
//!   nothing + exit 0. `--wrap=preserve|auto|none`, `--columns=N`.
//!   This app never runs `fmt --write` from the preview.
//! - `inspect --meta` prints key names only; `--extensions` the
//!   extension list; `--ast` the full report plus an indented
//!   block-type tree after an `ast:` line.

use crate::argv::{diff_argv, fmt_argv, inspect_argv, lint_argv, redact_argv};
use crate::engine::{Engine, QUICK_TIMEOUT, parse_engine_diagnostics};
use crate::models::{
    AstLine, DiffRequest, DiffResult, FormatOptions, FormatPreviewResult, InspectSectionResult,
    LintDiagnostic, LintOptions, LintResult, RedactReport, RedactRequest, RedactResult,
    SarifExportResult,
};
use crate::security;
use std::path::{Path, PathBuf};

fn engine_error(what: &str, out: &crate::engine::ChildOutcome) -> String {
    let detail = out.error_detail();
    format!(
        "{what} failed (exit {}): {}",
        out.status,
        if detail.is_empty() {
            "no error output".to_string()
        } else {
            detail
        }
    )
}

// ---------------------------------------------------------------------------
// Redact
// ---------------------------------------------------------------------------

/// Validate a redact request at the boundary (values the engine
/// would reject with exit 6, or silently misapply, fail here with
/// the app's own message).
pub fn validate_redact_request(req: &RedactRequest) -> Result<(), String> {
    if !matches!(req.profile.as_str(), "pii" | "secrets" | "metadata" | "all") {
        return Err(format!(
            "redact profile must be pii, secrets, metadata or all, got {}",
            req.profile
        ));
    }
    if req.terms.len() > 64 || req.patterns.len() > 64 {
        return Err("at most 64 redact terms and 64 patterns are allowed".to_string());
    }
    for term in &req.terms {
        security::validate_redact_needle("term", term)?;
    }
    for pattern in &req.patterns {
        security::validate_redact_needle("pattern", pattern)?;
    }
    if req.verify && req.output_path.is_none() {
        return Err(
            "verify needs an output file: it re-reads the written document, \
             so it cannot run in preview (dry-run) mode"
                .to_string(),
        );
    }
    Ok(())
}

/// Parse `redact --report=json`. Shape-gated on `counts` so an
/// unrelated JSON object never becomes an empty report.
pub fn parse_redact_report(text: &str) -> Option<RedactReport> {
    let value: serde_json::Value = serde_json::from_str(text.trim()).ok()?;
    let object = value.as_object()?;
    if !object.contains_key("counts") {
        return None;
    }
    serde_json::from_value(value).ok()
}

/// Run redact: preview (`output_path: None`, dry-run, writes
/// nothing) or write to the chosen file (never the input itself),
/// optionally with `--verify`. A failed verify is a result
/// (`verification.passed == false`, exit 1, no file published),
/// not an `Err`.
pub fn redact_document(engine: &Engine, req: &RedactRequest) -> Result<RedactResult, String> {
    validate_redact_request(req)?;
    let input = security::absolutize_input(Path::new(&req.input_path))?;
    let output: Option<PathBuf> = match &req.output_path {
        Some(path) => Some(security::absolutize_output(&input, Path::new(path))?),
        None => None,
    };
    let argv = redact_argv(
        &input.display().to_string(),
        &req.profile,
        &req.terms,
        &req.patterns,
        req.ignore_case,
        req.scrub_metadata,
        output
            .as_deref()
            .map(|p| p.display().to_string())
            .as_deref(),
        req.verify,
    );
    let out = engine.run(&argv, QUICK_TIMEOUT)?;
    out.ensure_stdout_complete("redact")?;
    let report = parse_redact_report(&out.stdout);
    // Exit 1 is meaningful ONLY as a failed verification with a
    // parsed report; anything else non-zero is a real failure.
    let verify_failed = out.status.code() == Some(1)
        && report
            .as_ref()
            .and_then(|r| r.verification.as_ref())
            .is_some_and(|v| !v.passed);
    if !out.status.success() && !verify_failed {
        return Err(engine_error("redact", &out));
    }
    Ok(RedactResult {
        report,
        raw: out.stdout.clone(),
        output_path: if verify_failed {
            None // engine did not publish the output
        } else {
            output.map(|p| p.display().to_string())
        },
        exit_code: out.status.code(),
        truncated_stdout: out.truncated_stdout,
        truncated_stderr: out.truncated_stderr,
    })
}

// ---------------------------------------------------------------------------
// Diff
// ---------------------------------------------------------------------------

/// Validate diff author/date: author is free text (bounded, no
/// control chars — enforced again in the allowlist); date must be
/// `YYYY-MM-DD` (the shape the engine embeds in tracked changes).
pub fn validate_diff_request(req: &DiffRequest) -> Result<(), String> {
    security::validate_diff_format(&req.format)?;
    if let Some(author) = &req.author
        && (author.trim().is_empty()
            || author.chars().count() > 120
            || author.chars().any(|c| c.is_control()))
    {
        return Err("diff author must be 1–120 characters with no control characters".to_string());
    }
    if let Some(date) = &req.date
        && !is_iso_date(date)
    {
        return Err(format!("diff date must be YYYY-MM-DD, got {date}"));
    }
    // Binary formats must land in a file: capturing docx/pdf bytes
    // as text stdout would corrupt them.
    if matches!(req.format.as_str(), "docx" | "pdf") && req.output_path.is_none() {
        return Err(format!(
            "diff format {} is binary and needs an output file",
            req.format
        ));
    }
    Ok(())
}

fn is_iso_date(date: &str) -> bool {
    let bytes = date.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let num = |range: std::ops::Range<usize>| date[range].parse::<u32>().ok();
    match (num(0..4), num(5..7), num(8..10)) {
        (Some(year), Some(month), Some(day)) => {
            (1970..=2100).contains(&year) && (1..=12).contains(&month) && (1..=31).contains(&day)
        }
        _ => false,
    }
}

/// Run `weavon diff` with the phase-D options. Differing documents
/// (exit 1 under `--exit-code`) are a successful result with
/// `differs: true`. With `output_path`, the engine writes the file
/// (guarded against both inputs) and `output` stays empty.
pub fn run_diff_request(engine: &Engine, req: &DiffRequest) -> Result<DiffResult, String> {
    validate_diff_request(req)?;
    let a = security::absolutize_input(Path::new(&req.a_path))?;
    let b = security::absolutize_input(Path::new(&req.b_path))?;
    let output: Option<PathBuf> = match &req.output_path {
        Some(path) => {
            let resolved = security::absolutize_output(&a, Path::new(path))?;
            // Guard the second input too: exporting over either
            // document would destroy a comparison side.
            security::validate_output_path(&b, &resolved)?;
            Some(resolved)
        }
        None => None,
    };
    let argv = diff_argv(
        &a.display().to_string(),
        &b.display().to_string(),
        &req.format,
        req.word_level.unwrap_or(true),
        req.author.as_deref().filter(|s| !s.trim().is_empty()),
        req.date.as_deref().filter(|s| !s.is_empty()),
        output
            .as_deref()
            .map(|p| p.display().to_string())
            .as_deref(),
    );
    let out = engine.run(&argv, QUICK_TIMEOUT)?;
    let exit_code = out.status.code();
    if !out.status.success() && exit_code != Some(1) {
        return Err(engine_error("diff", &out));
    }
    out.ensure_stdout_complete("diff")?;
    let stats = crate::jobs::ops::parse_diff_stats(&out.stderr).unwrap_or_else(|| {
        let (added, removed) = crate::jobs::ops::count_critic_markup(&out.stdout);
        crate::jobs::ops::DiffStats {
            added,
            removed,
            ..Default::default()
        }
    });
    Ok(DiffResult {
        output: if output.is_some() {
            String::new()
        } else {
            out.stdout.clone()
        },
        added: stats.added,
        removed: stats.removed,
        unchanged: stats.unchanged,
        modified: stats.modified,
        words_added: stats.words_added,
        words_removed: stats.words_removed,
        format: req.format.clone(),
        differs: exit_code == Some(1),
        exit_code,
        output_path: output.map(|p| p.display().to_string()),
        truncated_stdout: out.truncated_stdout,
        truncated_stderr: out.truncated_stderr,
    })
}

// ---------------------------------------------------------------------------
// Lint (+ SARIF export)
// ---------------------------------------------------------------------------

pub fn validate_lint_options(options: &LintOptions) -> Result<(), String> {
    if !options.disabled_rules.is_empty() {
        security::validate_disable_list(&options.disabled_rules.join(","))?;
    }
    if let Some(level) = &options.fail_on
        && !matches!(level.as_str(), "error" | "warning" | "never")
    {
        return Err(format!(
            "lint fail-on must be error, warning or never, got {level}"
        ));
    }
    Ok(())
}

/// Parse lint `--diagnostics=json` into UI diagnostics (full span +
/// help via the shared EngineDiagnostic DTO).
pub fn parse_lint_diagnostics(stdout: &str) -> Option<Vec<LintDiagnostic>> {
    let diagnostics = parse_engine_diagnostics(stdout)?;
    Some(
        diagnostics
            .into_iter()
            .map(|d| LintDiagnostic {
                line: d.span.as_ref().and_then(|s| s.start_line),
                rule: d.code,
                message: d.message,
                severity: d.severity,
                span: d.span,
                help: d.help,
                suggestion: d.suggestion,
            })
            .collect(),
    )
}

/// Run lint with options. Exit 1 (findings at/above fail-on) is a
/// successful lint; unparsable stdout keeps `raw` with no items.
pub fn lint_document_with_options(
    engine: &Engine,
    path: &Path,
    options: &LintOptions,
) -> Result<LintResult, String> {
    validate_lint_options(options)?;
    let path = security::absolutize_input(path)?;
    let argv = lint_argv(
        &path.display().to_string(),
        "json",
        &options.disabled_rules,
        options.fail_on.as_deref(),
    );
    let out = engine.run(&argv, QUICK_TIMEOUT)?;
    if !out.status.success() && out.status.code() != Some(1) {
        return Err(engine_error("lint", &out));
    }
    out.ensure_stdout_complete("lint")?;
    let diagnostics = parse_lint_diagnostics(&out.stdout).unwrap_or_default();
    Ok(LintResult {
        diagnostics,
        raw: if out.stdout.is_empty() {
            out.stderr.clone()
        } else {
            out.stdout.clone()
        },
        exit_code: out.status.code(),
        truncated_stdout: out.truncated_stdout,
        truncated_stderr: out.truncated_stderr,
    })
}

/// Export lint results as SARIF 2.1.0 to a chosen file. The engine
/// prints SARIF to stdout (verified); the backend writes it —
/// never over the input document. Exit 1 (findings) still exports.
pub fn lint_sarif_export(
    engine: &Engine,
    path: &Path,
    options: &LintOptions,
    output_path: &Path,
) -> Result<SarifExportResult, String> {
    validate_lint_options(options)?;
    let input = security::absolutize_input(path)?;
    let output = security::absolutize_output(&input, output_path)?;
    let argv = lint_argv(
        &input.display().to_string(),
        "sarif",
        &options.disabled_rules,
        options.fail_on.as_deref(),
    );
    let out = engine.run(&argv, QUICK_TIMEOUT)?;
    if !out.status.success() && out.status.code() != Some(1) {
        return Err(engine_error("lint SARIF export", &out));
    }
    out.ensure_stdout_complete("lint SARIF export")?;
    // Shape gate: only write what is recognisably SARIF.
    let value: serde_json::Value = serde_json::from_str(out.stdout.trim())
        .map_err(|_| "engine returned unparsable SARIF output".to_string())?;
    if value.get("version").and_then(|v| v.as_str()) != Some("2.1.0")
        || value.get("runs").and_then(|v| v.as_array()).is_none()
    {
        return Err("engine output is not SARIF 2.1.0; refusing to write it".to_string());
    }
    std::fs::write(&output, &out.stdout)
        .map_err(|e| format!("cannot write {}: {e}", output.display()))?;
    Ok(SarifExportResult {
        output_path: output.display().to_string(),
        exit_code: out.status.code(),
        bytes: out.stdout.len() as u64,
        truncated_stdout: out.truncated_stdout,
        truncated_stderr: out.truncated_stderr,
    })
}

// ---------------------------------------------------------------------------
// Fmt
// ---------------------------------------------------------------------------

pub fn validate_format_options(options: &FormatOptions) -> Result<(), String> {
    if let Some(wrap) = &options.wrap
        && !matches!(wrap.as_str(), "preserve" | "auto" | "none")
    {
        return Err(format!(
            "fmt wrap must be preserve, auto or none, got {wrap}"
        ));
    }
    if let Some(columns) = options.columns
        && !(20..=500).contains(&columns)
    {
        return Err(format!("fmt columns must be 20–500, got {columns}"));
    }
    Ok(())
}

/// Format preview + `--check` status with the same options. Two
/// engine runs, neither writes: the formatted text (stdout) and
/// the check verdict (exit 1 = would reformat).
pub fn format_preview_with_options(
    engine: &Engine,
    path: &Path,
    options: &FormatOptions,
) -> Result<FormatPreviewResult, String> {
    validate_format_options(options)?;
    let path = security::absolutize_input(path)?;
    let original = std::fs::read_to_string(&path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let input = path.display().to_string();
    let out = engine.run(
        &fmt_argv(&input, false, options.wrap.as_deref(), options.columns),
        QUICK_TIMEOUT,
    )?;
    if !out.status.success() {
        return Err(engine_error("fmt", &out));
    }
    out.ensure_stdout_complete("fmt")?;
    let check = engine.run(
        &fmt_argv(&input, true, options.wrap.as_deref(), options.columns),
        QUICK_TIMEOUT,
    )?;
    if !check.status.success() && check.status.code() != Some(1) {
        return Err(engine_error("fmt --check", &check));
    }
    Ok(FormatPreviewResult {
        changed: out.stdout != original,
        formatted: out.stdout.clone(),
        needs_format: check.status.code() == Some(1),
        check_raw: check.stdout.clone(),
        truncated_stdout: out.truncated_stdout || check.truncated_stdout,
        truncated_stderr: out.truncated_stderr || check.truncated_stderr,
    })
}

// ---------------------------------------------------------------------------
// Inspect sections
// ---------------------------------------------------------------------------

/// Parse one inspect section's stdout. `meta`: `metadata: a, b`
/// (key names only); `extensions`: `extensions: a b c`; `ast`: the
/// indented block tree after the `ast:` line (2 spaces per level).
/// Unknown shapes yield empty items — `raw` is the fallback.
pub fn parse_inspect_section(section: &str, stdout: &str) -> (Vec<String>, Vec<AstLine>) {
    match section {
        "meta" => {
            for line in stdout.lines() {
                if let Some(rest) = line.strip_prefix("metadata:") {
                    return (
                        rest.split(',')
                            .map(|k| k.trim().to_string())
                            .filter(|k| !k.is_empty())
                            .collect(),
                        Vec::new(),
                    );
                }
            }
            (Vec::new(), Vec::new())
        }
        "extensions" => {
            for line in stdout.lines() {
                if let Some(rest) = line.strip_prefix("extensions:") {
                    return (
                        rest.split_whitespace().map(str::to_string).collect(),
                        Vec::new(),
                    );
                }
            }
            (Vec::new(), Vec::new())
        }
        "ast" => {
            let mut ast = Vec::new();
            let mut in_ast = false;
            for line in stdout.lines() {
                if line.trim() == "ast:" {
                    in_ast = true;
                    continue;
                }
                if in_ast {
                    if line.trim().is_empty() {
                        continue;
                    }
                    let indent = line.len() - line.trim_start().len();
                    ast.push(AstLine {
                        depth: (indent / 2).saturating_sub(1) as u32,
                        label: line.trim().to_string(),
                    });
                }
            }
            (Vec::new(), ast)
        }
        _ => (Vec::new(), Vec::new()),
    }
}

/// Run `inspect --meta|--ast|--extensions` for one section tab.
pub fn inspect_section(
    engine: &Engine,
    path: &Path,
    section: &str,
) -> Result<InspectSectionResult, String> {
    if !matches!(section, "meta" | "ast" | "extensions") {
        return Err(format!(
            "inspect section must be meta, ast or extensions, got {section}"
        ));
    }
    let path = security::absolutize_input(path)?;
    let argv = inspect_argv(&path.display().to_string(), section);
    let out = engine.run(&argv, QUICK_TIMEOUT)?;
    if !out.status.success() {
        return Err(engine_error("inspect", &out));
    }
    out.ensure_stdout_complete("inspect")?;
    let (items, ast) = parse_inspect_section(section, &out.stdout);
    Ok(InspectSectionResult {
        section: section.to_string(),
        items,
        ast,
        raw: out.stdout.clone(),
        truncated_stdout: out.truncated_stdout,
        truncated_stderr: out.truncated_stderr,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Real engine v0.3.0 output shapes captured live 2026-12-10
    // (fake documents only; values verbatim).
    const LINT_JSON: &str = include_str!("../tests/fixtures/lint-diagnostics.json");
    const REDACT_REPORT: &str = include_str!("../tests/fixtures/redact-report.json");
    const REDACT_VERIFY_FAILED: &str = include_str!("../tests/fixtures/redact-verify-failed.json");
    const INSPECT_AST: &str = include_str!("../tests/fixtures/inspect-ast.txt");

    #[test]
    fn lint_fixture_parses_full_span_and_help() {
        let diags = parse_lint_diagnostics(LINT_JSON).unwrap();
        assert_eq!(diags.len(), 4);
        assert_eq!(diags[0].rule, "W001");
        assert_eq!(diags[0].line, Some(3));
        let span = diags[0].span.as_ref().unwrap();
        assert_eq!(
            (span.start_line, span.start_col, span.end_line, span.end_col),
            (Some(3), Some(1), Some(3), Some(18))
        );
        assert_eq!(span.file.as_deref(), Some("lint2.md"));
        assert!(diags[0].help.as_deref().unwrap().contains("H2"));
        assert_eq!(diags[3].rule, "E_PARSE");
        assert_eq!(diags[3].severity, "error");
        assert!(diags[3].help.is_none());
        assert!(parse_lint_diagnostics("[]").unwrap().is_empty());
        assert!(parse_lint_diagnostics("not json").is_none());
        assert!(parse_lint_diagnostics(r#"[{"code":"W001"}]"#).is_none());
    }

    #[test]
    fn redact_report_fixture_is_counts_only() {
        let report = parse_redact_report(REDACT_REPORT).unwrap();
        assert_eq!(report.counts.get("email"), Some(&1));
        assert_eq!(report.counts.get("term"), Some(&1));
        assert_eq!(report.counts.get("pattern"), Some(&1));
        assert_eq!(report.metadata_keys, vec!["author", "title"]);
        assert!(report.verification.is_none());
        // No matched value can hide in the fixture shape.
        assert!(!REDACT_REPORT.contains('@'));
    }

    #[test]
    fn redact_verify_failed_fixture_parses_leaks_without_values() {
        let report = parse_redact_report(REDACT_VERIFY_FAILED).unwrap();
        let verification = report.verification.unwrap();
        assert!(!verification.passed);
        assert_eq!(verification.leaks.len(), 1);
        assert_eq!(verification.leaks[0].category, "EMAIL");
        assert_eq!(verification.leaks[0].location, "markdown:output");
        assert!(parse_redact_report("{}").is_none());
        assert!(parse_redact_report("[]").is_none());
    }

    #[test]
    fn redact_request_validation() {
        let base = RedactRequest {
            input_path: "/tmp/in.md".to_string(),
            profile: "all".to_string(),
            terms: vec![],
            patterns: vec![],
            ignore_case: false,
            scrub_metadata: false,
            verify: false,
            output_path: None,
        };
        assert!(validate_redact_request(&base).is_ok());
        // Verify in preview mode is refused before spawning.
        let bad = RedactRequest {
            verify: true,
            ..base.clone()
        };
        assert!(validate_redact_request(&bad).is_err());
        let bad = RedactRequest {
            profile: "everything".to_string(),
            ..base.clone()
        };
        assert!(validate_redact_request(&bad).is_err());
        let bad = RedactRequest {
            terms: vec!["a\nb".to_string()],
            ..base.clone()
        };
        assert!(validate_redact_request(&bad).is_err());
        let ok = RedactRequest {
            verify: true,
            output_path: Some("/tmp/out.md".to_string()),
            ..base
        };
        assert!(validate_redact_request(&ok).is_ok());
    }

    #[test]
    fn diff_request_validation() {
        let base = DiffRequest {
            a_path: "/tmp/a.md".to_string(),
            b_path: "/tmp/b.md".to_string(),
            format: "criticmarkup".to_string(),
            word_level: None,
            author: None,
            date: None,
            output_path: None,
        };
        assert!(validate_diff_request(&base).is_ok());
        // Binary formats need an output file.
        let bad = DiffRequest {
            format: "docx".to_string(),
            ..base.clone()
        };
        assert!(validate_diff_request(&bad).is_err());
        let ok = DiffRequest {
            format: "pdf".to_string(),
            output_path: Some("/tmp/d.pdf".to_string()),
            author: Some("Fake Author".to_string()),
            date: Some("2026-01-02".to_string()),
            ..base.clone()
        };
        assert!(validate_diff_request(&ok).is_ok());
        for bad_date in ["2026-13-01", "02/01/2026", "2026-1-2", ""] {
            let bad = DiffRequest {
                date: Some(bad_date.to_string()),
                ..base.clone()
            };
            assert!(validate_diff_request(&bad).is_err(), "{bad_date}");
        }
        let bad = DiffRequest {
            format: "latex".to_string(),
            ..base
        };
        assert!(validate_diff_request(&bad).is_err());
    }

    #[test]
    fn lint_and_format_option_validation() {
        assert!(validate_lint_options(&LintOptions::default()).is_ok());
        assert!(
            validate_lint_options(&LintOptions {
                disabled_rules: vec!["W001".to_string(), "W010".to_string()],
                fail_on: Some("never".to_string()),
            })
            .is_ok()
        );
        assert!(
            validate_lint_options(&LintOptions {
                disabled_rules: vec!["W999".to_string()],
                fail_on: None,
            })
            .is_err()
        );
        assert!(
            validate_lint_options(&LintOptions {
                disabled_rules: vec![],
                fail_on: Some("dropped".to_string()), // audit level, not lint
            })
            .is_err()
        );
        assert!(validate_format_options(&FormatOptions::default()).is_ok());
        assert!(
            validate_format_options(&FormatOptions {
                wrap: Some("auto".to_string()),
                columns: Some(80),
            })
            .is_ok()
        );
        assert!(
            validate_format_options(&FormatOptions {
                wrap: Some("bogus".to_string()),
                columns: None,
            })
            .is_err()
        );
        assert!(
            validate_format_options(&FormatOptions {
                wrap: None,
                columns: Some(0),
            })
            .is_err()
        );
    }

    #[test]
    fn inspect_section_fixtures_parse() {
        let (items, ast) = parse_inspect_section("ast", INSPECT_AST);
        assert!(items.is_empty());
        let labels: Vec<(&str, u32)> = ast.iter().map(|l| (l.label.as_str(), l.depth)).collect();
        assert_eq!(
            labels,
            vec![
                ("Header", 0),
                ("Para", 0),
                ("Header", 0),
                ("BulletList", 0),
                ("Plain", 1),
                ("Plain", 1),
                ("CodeBlock", 0),
                ("Table", 0),
            ]
        );
        let (items, _) = parse_inspect_section("meta", "metadata: author, tags, title\n");
        assert_eq!(items, vec!["author", "tags", "title"]);
        let (items, _) = parse_inspect_section("extensions", "extensions: pipe_tables smart\n");
        assert_eq!(items, vec!["pipe_tables", "smart"]);
        // Garbage keeps the raw fallback: empty items, no panic.
        let (items, ast) = parse_inspect_section("ast", "no tree here\n");
        assert!(items.is_empty() && ast.is_empty());
    }
}
