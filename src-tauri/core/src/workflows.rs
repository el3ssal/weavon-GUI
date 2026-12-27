//! Saved multi-step workflows: sequential execution of convert /
//! chunk / merge / split / build steps, plus (medium tier, item 12)
//! diff / lint / fmt(check) / inspect / audit / extract / ocr / ai
//! report-and-gate steps.
//!
//! Step parameters come from each step's `params_json`:
//!
//! - convert: `{input_path, from_format, to_format, output_path?, …}`
//! - chunk:   `{input_path, max_tokens, overlap?, output_path?}` —
//!   `overlap` defaults to 0 when absent, so workflows saved before
//!   item 12 (which forced overlap 0) run unchanged; new steps set
//!   it explicitly (UI default 64, the engine/Chunk-page default).
//!   `overlap` must be < `max_tokens` (engine exit 6 otherwise).
//! - merge:   `{input_paths, separator, output_path}`
//! - split:   `{input_path, level, output_dir}`
//! - build:   `{inputs, output_dir, target?}` — null/absent target omits `-t`.
//! - diff:    `{a_path, b_path, format?, word_level?, author?,
//!   date?, output_path?, fail_on_diff?}` — differing documents are
//!   a report by default; only `fail_on_diff: true` makes exit 1 a
//!   step failure (the report is kept either way).
//! - lint:    `{input_path, disabled_rules?, fail_on?,
//!   fail_on_findings?}` — findings at/above `fail_on` fail the
//!   step only when `fail_on_findings` is true.
//! - fmt:     `{input_path, wrap?, columns?, fail_on_findings?}` —
//!   `fmt --check` only; a workflow never rewrites a file with
//!   `fmt --write`.
//! - inspect: `{input_path, section?}` — `json` (default) / `meta`
//!   / `ast` / `extensions`; report only.
//! - audit:   `{input_path, from_format?, to_format, fail_on?,
//!   fail_on_findings?}` — the engine always runs `--fail-on=never`
//!   so the full loss report survives; the gate is judged here
//!   from the report summary against `fail_on`
//!   (dropped|degraded|any|never).
//! - extract: `{input_path, from_format?, output_format?, clean?,
//!   main_content?, ocr_scanned_pdf?, ocr_language?, output_path?,
//!   fail_on_scanned_pages?}` — scanned-PDF OCR uses only the
//!   backend-built fixed helper command (item 8).
//! - ocr:     `{input_path, language?, output_path?}` — image OCR
//!   through the detected local Tesseract.
//! - ai:      `{input_path, provider_id?, instruction,
//!   output_path?}` — a non-stub provider sends the document text
//!   to the user's configured endpoint, so it requires explicit
//!   per-run consent (`ai_consent`, granted in the run dialog for
//!   that run only; never stored in the workflow or the job, so a
//!   retry from History cannot silently re-send). The offline
//!   `local-stub` provider needs no consent and is labelled as a
//!   stub in the result. The proposal is written only to a chosen
//!   `output_path`, never over the input.
//!
//! Mail-merge and project-build/profile steps are deliberately NOT
//! workflow steps yet: both write many files and (for profiles)
//! depend on a content-bound config-trust grant that must be
//! reviewed per run; they stay on their own pages.
//!
//! A missing field gets a sensible default where one exists
//! (`from_format` → "markdown", `max_tokens` → 512, `level` → 2,
//! `separator` → default merge separator, `output_path` → derived
//! from the input, every gate defaults to report-only); otherwise
//! the step fails with a clear error — never a panic. Saved
//! workflows from before item 12 therefore keep their exact
//! behaviour: no new field is required and no gate turns on.
//!
//! Execution is sequential; the first failure stops the workflow
//! and the remaining steps are reported "skipped". A gate failure
//! still carries its report in `result`. The job's `result_json`
//! is a JSON ARRAY of step results (not `{"steps": [...]}`):
//! `[{"kind","status","error","output_path","result",…}, ...]`
//! with status one of `"succeeded" | "failed" | "skipped"`.
//! `result` is the step-kind report (diff/lint/inspect/audit/
//! extract/ocr/ai payloads, text capped) or null.

use crate::argv::{
    audit_argv, build_argv, chunk_argv, diff_argv, extract_argv, fmt_argv, inspect_argv, lint_argv,
};
use crate::db::Database;
use crate::documents::write_document;
use crate::engine::Engine;
use crate::jobs::spawn_and_wait;
use crate::markdown::{merge_documents, slugify, split_by_heading};
use crate::models::WorkflowDef;
use crate::models::{
    AuditResult, ConvertRequest, DiffRequest, DiffResult, ExtractRequest, ExtractResult,
    FormatOptions, InspectSectionResult, LintOptions, LintResult, OcrRequest,
};
use crate::security;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// One step's outcome, serialized into the workflow job's `result_json`
/// array. `error` and `output_path` serialize as `null` when absent.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StepResult {
    pub kind: String,
    pub status: String,
    pub error: Option<String>,
    pub output_path: Option<String>,
    /// Engine output hit the capture cap during this step.
    #[serde(default)]
    pub truncated_stdout: bool,
    #[serde(default)]
    pub truncated_stderr: bool,
    /// Loss report for convert steps (`--loss-report=json`), when
    /// the engine produced one. Never affects step success.
    #[serde(default)]
    pub loss_report: Option<crate::models::LossReport>,
    /// Step-kind report payload (item 12): diff / lint / fmt /
    /// inspect / audit / extract / ocr / ai results, mirroring the
    /// standalone DTOs with long text capped. `None` for the
    /// original step kinds and for hard failures with no report.
    /// `#[serde(default)]` so step results stored before item 12
    /// still deserialize.
    #[serde(default)]
    pub result: Option<serde_json::Value>,
}

/// Every workflow step kind this build can run (UI + docs mirror).
pub const WORKFLOW_STEP_KINDS: &[&str] = &[
    "convert", "chunk", "merge", "split", "build", "diff", "lint", "fmt", "inspect", "audit",
    "extract", "ocr", "ai",
];

impl StepResult {
    fn succeeded(kind: &str, output_path: Option<String>) -> Self {
        Self {
            kind: kind.to_string(),
            status: "succeeded".to_string(),
            error: None,
            output_path,
            truncated_stdout: false,
            truncated_stderr: false,
            loss_report: None,
            result: None,
        }
    }

    fn failed(kind: &str, error: String) -> Self {
        Self {
            kind: kind.to_string(),
            status: "failed".to_string(),
            error: Some(error),
            output_path: None,
            truncated_stdout: false,
            truncated_stderr: false,
            loss_report: None,
            result: None,
        }
    }

    fn skipped(kind: &str) -> Self {
        Self {
            kind: kind.to_string(),
            status: "skipped".to_string(),
            error: None,
            output_path: None,
            truncated_stdout: false,
            truncated_stderr: false,
            loss_report: None,
            result: None,
        }
    }
}

fn succeeded_with_output(kind: &str, output: &str) -> StepResult {
    StepResult::succeeded(kind, Some(output.to_string()))
}

fn succeeded_engine(kind: &str, output: &str, out: &crate::engine::ChildOutcome) -> StepResult {
    let mut result = succeeded_with_output(kind, output);
    result.truncated_stdout = out.truncated_stdout;
    result.truncated_stderr = out.truncated_stderr;
    result
}

/// Cap a report text field so one step cannot bloat the job's
/// `result_json` (the full text still lands in `output_path` when
/// the step writes a file). Returns (text, was_truncated).
const RESULT_TEXT_CAP: usize = 128 * 1024;
fn cap_text(text: &str) -> (String, bool) {
    if text.chars().count() <= RESULT_TEXT_CAP {
        return (text.to_string(), false);
    }
    (text.chars().take(RESULT_TEXT_CAP).collect(), true)
}

/// Build a report step's result: succeeded, or failed-at-the-gate
/// with the report preserved when the step's explicit failure
/// policy says findings stop the workflow.
fn report_result(
    kind: &str,
    output_path: Option<String>,
    out: Option<&crate::engine::ChildOutcome>,
    result: serde_json::Value,
    gate_failed: bool,
    gate_error: String,
) -> StepResult {
    let mut step = if gate_failed {
        StepResult::failed(kind, gate_error)
    } else {
        StepResult::succeeded(kind, output_path.clone())
    };
    step.output_path = output_path;
    if let Some(out) = out {
        step.truncated_stdout = out.truncated_stdout;
        step.truncated_stderr = out.truncated_stderr;
    }
    step.result = Some(result);
    step
}

fn engine_exit_error(kind: &str, out: &crate::engine::ChildOutcome) -> String {
    let detail = out.error_detail();
    format!(
        "{kind} failed (exit {}): {}",
        out.status,
        if detail.is_empty() {
            "no error output".to_string()
        } else {
            detail
        }
    )
}

// -- params_json helpers ----------------------------------------------------

fn req_string(params: &serde_json::Value, kind: &str, key: &str) -> Result<String, String> {
    params
        .get(key)
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| format!("{kind} step is missing required field {key:?}"))
}

fn opt_string(params: &serde_json::Value, key: &str) -> Option<String> {
    params
        .get(key)
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn req_string_list(
    params: &serde_json::Value,
    kind: &str,
    key: &str,
) -> Result<Vec<String>, String> {
    let arr = params
        .get(key)
        .and_then(|v| v.as_array())
        .ok_or_else(|| format!("{kind} step is missing required field {key:?}"))?;
    let mut out = Vec::new();
    for item in arr {
        if let Some(s) = item.as_str()
            && !s.is_empty()
        {
            out.push(s.to_string());
        }
    }
    if out.is_empty() {
        return Err(format!("{kind} step has an empty {key:?} list"));
    }
    Ok(out)
}

fn opt_u32(params: &serde_json::Value, key: &str, default: u32) -> u32 {
    params
        .get(key)
        .and_then(|v| v.as_u64())
        .map(|v| v as u32)
        .unwrap_or(default)
}

fn opt_bool(params: &serde_json::Value, key: &str) -> bool {
    params.get(key).and_then(|v| v.as_bool()).unwrap_or(false)
}

fn opt_u32_value(params: &serde_json::Value, key: &str) -> Option<u32> {
    params
        .get(key)
        .and_then(|v| v.as_u64())
        .and_then(|v| u32::try_from(v).ok())
}

/// Optional `metadata: [{key, value}, …]` step param; malformed
/// entries are dropped here and the shared validator judges the rest.
fn opt_metadata(params: &serde_json::Value) -> Vec<crate::models::MetadataEntry> {
    params
        .get("metadata")
        .and_then(|v| v.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|item| {
                    Some(crate::models::MetadataEntry {
                        key: item.get("key")?.as_str()?.to_string(),
                        value: item.get("value")?.as_str()?.to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

// -- step executors ---------------------------------------------------------

fn run_convert_step(
    engine: &Engine,
    db: &Database,
    params: &serde_json::Value,
    cancel: &AtomicBool,
) -> Result<StepResult, String> {
    let input_path = req_string(params, "convert", "input_path")?;
    let from_format = opt_string(params, "from_format").unwrap_or_else(|| "markdown".to_string());
    let to_format = req_string(params, "convert", "to_format")?;
    let input = security::absolutize_input(Path::new(&input_path))?;
    let input_path = input.display().to_string();
    let output = match opt_string(params, "output_path") {
        Some(p) => PathBuf::from(p),
        None => security::default_output_path(&input, &to_format, None),
    };
    let output = security::absolutize_output(&input, &output)?;
    // Same shared builder as convert jobs. Steps carry the convert
    // options their params name (all optional, absent = off, so
    // pre-C workflow definitions run unchanged); the shared
    // validator rejects inapplicable/invalid combinations.
    let reference_doc = opt_string(params, "reference_doc").map(|p| {
        security::absolutize_input(Path::new(&p))
            .map(|abs| abs.display().to_string())
            .unwrap_or(p)
    });
    let req = ConvertRequest {
        input_path: input_path.clone(),
        from_format: from_format.clone(),
        to_format: to_format.clone(),
        output_path: Some(output.display().to_string()),
        output_dir: None,
        overwrite: true,
        pdf_engine: None,
        standalone: opt_bool(params, "standalone"),
        toc: opt_bool(params, "toc"),
        pdf_watermark: None,
        pdf_page_numbers: None,
        fail_if_warnings: opt_bool(params, "fail_if_warnings") && to_format == "pdf",
        pdf_preset: opt_string(params, "pdf_preset"),
        pdf_standard: opt_string(params, "pdf_standard"),
        pdf_notes_endnotes: opt_bool(params, "pdf_notes_endnotes"),
        pdf_max_image_mib: opt_u32_value(params, "pdf_max_image_mib"),
        toc_depth: opt_u32_value(params, "toc_depth"),
        number_sections: opt_bool(params, "number_sections"),
        embed_resources: opt_bool(params, "embed_resources"),
        wrap: opt_string(params, "wrap"),
        eol: opt_string(params, "eol"),
        dpi: opt_u32_value(params, "dpi"),
        math_svg: opt_bool(params, "math_svg"),
        reference_doc,
        metadata: opt_metadata(params),
        // Loss reporting defaults on, like convert jobs; a step may
        // opt out with `"loss_report": false`.
        loss_report: params
            .get("loss_report")
            .and_then(|v| v.as_bool())
            .unwrap_or(true),
        // Diagrams/charts (item 14), absent = off like every other
        // step option; external chart data needs its own explicit
        // param, exactly like the Convert consent.
        diagrams: opt_bool(params, "diagrams"),
        charts: opt_bool(params, "charts"),
        chart_external_sources: opt_bool(params, "chart_external_sources"),
    };
    security::validate_convert_options(&req)?;
    if req.charts && !req.chart_external_sources {
        crate::diagrams::check_file_chart_external_sources(&input)?;
    }
    let argv = crate::argv::convert_argv(&req, &output.display().to_string());
    let out = spawn_and_wait(engine, &argv, cancel)?;
    if out.cancelled {
        return Err("cancelled by user".to_string());
    }
    let (loss_report, stderr_rest) = crate::audit::extract_loss_report(&out.stderr);
    if !out.status.success() {
        let cleaned = crate::engine::ChildOutcome {
            stderr: stderr_rest,
            ..out
        };
        return Err(format!(
            "engine exited with {}: {}",
            cleaned.status,
            cleaned.error_detail()
        ));
    }
    // Upstream #603 LaTeX data-URI line-break guard (see latex_guard).
    crate::latex_guard::guard_latex_output(&input, &output, &to_format);
    let _ = db.record_recent(&input_path, Some(&from_format));
    let mut result = succeeded_engine("convert", &output.display().to_string(), &out);
    result.loss_report = loss_report;
    Ok(result)
}

fn run_chunk_step(
    engine: &Engine,
    db: &Database,
    params: &serde_json::Value,
    cancel: &AtomicBool,
) -> Result<StepResult, String> {
    let input_path = req_string(params, "chunk", "input_path")?;
    let max_tokens = opt_u32_value(params, "max_tokens").unwrap_or(512);
    // Absent overlap = 0: workflows saved before item 12 forced 0
    // and must run unchanged. New steps store it explicitly.
    let overlap = opt_u32_value(params, "overlap").unwrap_or(0);
    validate_chunk_params(max_tokens, overlap)?;
    let input = security::absolutize_input(Path::new(&input_path))?;
    let input_path = input.display().to_string();
    let output = match opt_string(params, "output_path") {
        Some(p) => PathBuf::from(p),
        None => {
            let stem = input
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "output".to_string());
            input
                .parent()
                .map(|d| d.join(format!("{stem}.jsonl")))
                .unwrap_or_else(|| PathBuf::from(format!("{stem}.jsonl")))
        }
    };
    let output = security::absolutize_output(&input, &output)?;
    // Same shared builder as chunk jobs.
    let argv = chunk_argv(
        &input_path,
        max_tokens,
        overlap,
        &output.display().to_string(),
    );
    let out = spawn_and_wait(engine, &argv, cancel)?;
    if out.cancelled {
        return Err("cancelled by user".to_string());
    }
    if !out.status.success() {
        return Err(format!(
            "engine exited with {}: {}",
            out.status,
            out.error_detail()
        ));
    }
    let _ = db.record_recent(&input_path, None);
    Ok(succeeded_engine(
        "chunk",
        &output.display().to_string(),
        &out,
    ))
}

fn run_merge_step(params: &serde_json::Value) -> Result<StepResult, String> {
    let input_paths = req_string_list(params, "merge", "input_paths")?;
    let separator = opt_string(params, "separator").unwrap_or_default();
    let output_path = req_string(params, "merge", "output_path")?;
    let mut docs = Vec::new();
    let mut abs_inputs: Vec<PathBuf> = Vec::new();
    for p in &input_paths {
        let path = security::absolutize_input(Path::new(p))?;
        abs_inputs.push(path.clone());
        docs.push(
            std::fs::read_to_string(&path)
                .map_err(|e| format!("cannot read {}: {e}", path.display()))?,
        );
    }
    let merged = merge_documents(&docs, &separator);
    let first = abs_inputs[0].clone();
    let output = security::absolutize_output(&first, Path::new(&output_path))?;
    let output_path = output.display().to_string();
    for p in &abs_inputs[1..] {
        if p == &output {
            return Err("output path must not be the same file as an input".to_string());
        }
    }
    let _hash = write_document(&output, &merged)?;
    Ok(succeeded_with_output("merge", &output_path))
}

fn run_split_step(params: &serde_json::Value) -> Result<StepResult, String> {
    let input_path = req_string(params, "split", "input_path")?;
    let level = opt_u32(params, "level", 2);
    let output_dir = req_string(params, "split", "output_dir")?;
    let input = security::absolutize_input(Path::new(&input_path))?;
    let text = std::fs::read_to_string(&input)
        .map_err(|e| format!("cannot read {}: {e}", input.display()))?;
    let parts = split_by_heading(&text, level);
    let dir = security::absolutize_dir(Path::new(&output_dir), true)?;
    let output_dir = dir.display().to_string();
    let mut used_names: Vec<String> = Vec::new();
    for (i, (title, content)) in parts.iter().enumerate() {
        let slug = slugify(title);
        let base = if slug.is_empty() {
            format!("part-{}", i + 1)
        } else {
            slug
        };
        let mut name = format!("{base}.md");
        let mut n = 2;
        while used_names.contains(&name) {
            name = format!("{base}-{n}.md");
            n += 1;
        }
        used_names.push(name.clone());
        let out_path = dir.join(&name);
        write_document(&out_path, content)?;
    }
    Ok(succeeded_with_output("split", &output_dir))
}

fn run_build_step(
    engine: &Engine,
    params: &serde_json::Value,
    cancel: &AtomicBool,
) -> Result<StepResult, String> {
    let inputs = req_string_list(params, "build", "inputs")?;
    let output_dir = req_string(params, "build", "output_dir")?;
    let target = opt_string(params, "target");
    let mut abs_inputs: Vec<String> = Vec::new();
    for input in &inputs {
        abs_inputs.push(
            security::absolutize_input(Path::new(input))?
                .display()
                .to_string(),
        );
    }
    let dir = security::absolutize_dir(Path::new(&output_dir), true)?;
    let output_dir = dir.display().to_string();
    // Same shared builder as build jobs. NEVER --trust-config.
    let argv = build_argv(&abs_inputs, &output_dir, target.as_deref());
    let out = spawn_and_wait(engine, &argv, cancel)?;
    if out.cancelled {
        return Err("cancelled by user".to_string());
    }
    if !out.status.success() {
        return Err(format!(
            "engine exited with {}: {}",
            out.status,
            out.error_detail()
        ));
    }
    Ok(succeeded_engine("build", &output_dir, &out))
}

/// Chunk parameter contract: `max_tokens` ≥ 1 and `overlap` <
/// `max_tokens` (the engine exits 6 otherwise — fail here with the
/// app's own message instead).
fn validate_chunk_params(max_tokens: u32, overlap: u32) -> Result<(), String> {
    if max_tokens == 0 {
        return Err("chunk step max_tokens must be at least 1".to_string());
    }
    if overlap >= max_tokens {
        return Err(format!(
            "chunk step overlap ({overlap}) must be smaller than max_tokens ({max_tokens})"
        ));
    }
    Ok(())
}

/// Audit gate judged from the loss summary: `dropped` fails on any
/// dropped event, `degraded` on dropped-or-degraded, `any` on any
/// event (flattened included), `never` never fails.
fn audit_gate_failed(summary: &crate::models::LossSummary, fail_on: &str) -> bool {
    match fail_on {
        "dropped" => summary.dropped > 0,
        "degraded" => summary.dropped + summary.degraded > 0,
        "any" => summary.events > 0,
        _ => false,
    }
}

fn run_diff_step(
    engine: &Engine,
    params: &serde_json::Value,
    cancel: &AtomicBool,
) -> Result<StepResult, String> {
    let req = DiffRequest {
        a_path: req_string(params, "diff", "a_path")?,
        b_path: req_string(params, "diff", "b_path")?,
        format: opt_string(params, "format").unwrap_or_else(|| "criticmarkup".to_string()),
        word_level: params.get("word_level").and_then(|v| v.as_bool()),
        author: opt_string(params, "author"),
        date: opt_string(params, "date"),
        output_path: opt_string(params, "output_path"),
    };
    crate::deep_tools::validate_diff_request(&req)?;
    let a = security::absolutize_input(Path::new(&req.a_path))?;
    let b = security::absolutize_input(Path::new(&req.b_path))?;
    let output: Option<PathBuf> = match &req.output_path {
        Some(path) => {
            let resolved = security::absolutize_output(&a, Path::new(path))?;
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
        req.author.as_deref().filter(|v| !v.trim().is_empty()),
        req.date.as_deref().filter(|v| !v.is_empty()),
        output
            .as_deref()
            .map(|v| v.display().to_string())
            .as_deref(),
    );
    let out = spawn_and_wait(engine, &argv, cancel)?;
    if out.cancelled {
        return Err("cancelled by user".to_string());
    }
    // Exit 1 under --exit-code means "documents differ": a result.
    if !out.status.success() && out.status.code() != Some(1) {
        return Err(engine_exit_error("diff", &out));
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
    let differs = out.status.code() == Some(1);
    let (output_text, output_truncated) = if output.is_some() {
        (String::new(), false)
    } else {
        cap_text(&out.stdout)
    };
    let result = DiffResult {
        output: output_text,
        added: stats.added,
        removed: stats.removed,
        unchanged: stats.unchanged,
        modified: stats.modified,
        words_added: stats.words_added,
        words_removed: stats.words_removed,
        format: req.format.clone(),
        differs,
        exit_code: out.status.code(),
        output_path: output.as_ref().map(|v| v.display().to_string()),
        truncated_stdout: out.truncated_stdout,
        truncated_stderr: out.truncated_stderr,
    };
    let mut payload = serde_json::to_value(&result).unwrap_or_default();
    payload["output_truncated"] = serde_json::json!(output_truncated);
    let gate = differs && opt_bool(params, "fail_on_diff");
    Ok(report_result(
        "diff",
        result.output_path.clone(),
        Some(&out),
        payload,
        gate,
        "diff step gate: documents differ and fail_on_diff is on".to_string(),
    ))
}

fn run_lint_step(
    engine: &Engine,
    params: &serde_json::Value,
    cancel: &AtomicBool,
) -> Result<StepResult, String> {
    let input_path = req_string(params, "lint", "input_path")?;
    let disabled_rules: Vec<String> = match params.get("disabled_rules") {
        Some(serde_json::Value::Array(items)) => items
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect(),
        Some(serde_json::Value::String(text)) => text
            .split(',')
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .collect(),
        _ => Vec::new(),
    };
    let options = LintOptions {
        disabled_rules,
        fail_on: Some(opt_string(params, "fail_on").unwrap_or_else(|| "warning".to_string())),
    };
    crate::deep_tools::validate_lint_options(&options)?;
    let input = security::absolutize_input(Path::new(&input_path))?;
    let argv = lint_argv(
        &input.display().to_string(),
        "json",
        &options.disabled_rules,
        options.fail_on.as_deref(),
    );
    let out = spawn_and_wait(engine, &argv, cancel)?;
    if out.cancelled {
        return Err("cancelled by user".to_string());
    }
    // Exit 1 = findings reached fail-on: a successful lint.
    if !out.status.success() && out.status.code() != Some(1) {
        return Err(engine_exit_error("lint", &out));
    }
    out.ensure_stdout_complete("lint")?;
    let diagnostics = crate::deep_tools::parse_lint_diagnostics(&out.stdout).unwrap_or_default();
    let finding_count = diagnostics.len();
    let (raw, raw_truncated) = cap_text(if out.stdout.is_empty() {
        &out.stderr
    } else {
        &out.stdout
    });
    let result = LintResult {
        diagnostics,
        raw,
        exit_code: out.status.code(),
        truncated_stdout: out.truncated_stdout,
        truncated_stderr: out.truncated_stderr,
    };
    let mut payload = serde_json::to_value(&result).unwrap_or_default();
    payload["raw_truncated"] = serde_json::json!(raw_truncated);
    payload["fail_on"] = serde_json::json!(options.fail_on);
    let gate = out.status.code() == Some(1) && opt_bool(params, "fail_on_findings");
    Ok(report_result(
        "lint",
        None,
        Some(&out),
        payload,
        gate,
        format!(
            "lint step gate: {finding_count} finding(s) reached fail-on={} and fail_on_findings is on",
            options.fail_on.as_deref().unwrap_or("warning")
        ),
    ))
}

fn run_fmt_step(
    engine: &Engine,
    params: &serde_json::Value,
    cancel: &AtomicBool,
) -> Result<StepResult, String> {
    let input_path = req_string(params, "fmt", "input_path")?;
    let options = FormatOptions {
        wrap: opt_string(params, "wrap"),
        columns: opt_u32_value(params, "columns"),
    };
    crate::deep_tools::validate_format_options(&options)?;
    let input = security::absolutize_input(Path::new(&input_path))?;
    // --check only, never --write: a saved workflow must not
    // silently rewrite a document's formatting.
    let argv = fmt_argv(
        &input.display().to_string(),
        true,
        options.wrap.as_deref(),
        options.columns,
    );
    let out = spawn_and_wait(engine, &argv, cancel)?;
    if out.cancelled {
        return Err("cancelled by user".to_string());
    }
    if !out.status.success() && out.status.code() != Some(1) {
        return Err(engine_exit_error("fmt --check", &out));
    }
    let needs_format = out.status.code() == Some(1);
    let (check_raw, raw_truncated) = cap_text(&out.stdout);
    let payload = serde_json::json!({
        "needs_format": needs_format,
        "check_raw": check_raw,
        "raw_truncated": raw_truncated,
        "wrap": options.wrap,
        "columns": options.columns,
        "exit_code": out.status.code(),
    });
    let gate = needs_format && opt_bool(params, "fail_on_findings");
    Ok(report_result(
        "fmt",
        None,
        Some(&out),
        payload,
        gate,
        "fmt step gate: document would be reformatted and fail_on_findings is on".to_string(),
    ))
}

fn run_inspect_step(
    engine: &Engine,
    params: &serde_json::Value,
    cancel: &AtomicBool,
) -> Result<StepResult, String> {
    let input_path = req_string(params, "inspect", "input_path")?;
    let section = opt_string(params, "section").unwrap_or_else(|| "json".to_string());
    if !matches!(section.as_str(), "json" | "meta" | "ast" | "extensions") {
        return Err(format!(
            "inspect step section must be json, meta, ast or extensions, got {section}"
        ));
    }
    let input = security::absolutize_input(Path::new(&input_path))?;
    let argv = inspect_argv(&input.display().to_string(), &section);
    let out = spawn_and_wait(engine, &argv, cancel)?;
    if out.cancelled {
        return Err("cancelled by user".to_string());
    }
    if !out.status.success() {
        return Err(engine_exit_error("inspect", &out));
    }
    out.ensure_stdout_complete("inspect")?;
    let (raw, raw_truncated) = cap_text(&out.stdout);
    let payload = if section == "json" {
        let mut result = crate::jobs::ops::parse_inspect_json(&out.stdout)
            .unwrap_or_else(|| crate::jobs::ops::parse_inspect_human(&out.stdout));
        result.raw = raw;
        result.truncated_stdout = out.truncated_stdout;
        result.truncated_stderr = out.truncated_stderr;
        let mut payload = serde_json::to_value(&result).unwrap_or_default();
        payload["section"] = serde_json::json!("json");
        payload["raw_truncated"] = serde_json::json!(raw_truncated);
        payload
    } else {
        let (items, ast) = crate::deep_tools::parse_inspect_section(&section, &out.stdout);
        let result = InspectSectionResult {
            section: section.clone(),
            items,
            ast,
            raw,
            truncated_stdout: out.truncated_stdout,
            truncated_stderr: out.truncated_stderr,
        };
        let mut payload = serde_json::to_value(&result).unwrap_or_default();
        payload["raw_truncated"] = serde_json::json!(raw_truncated);
        payload
    };
    Ok(report_result(
        "inspect",
        None,
        Some(&out),
        payload,
        false,
        String::new(),
    ))
}

fn run_audit_step(
    engine: &Engine,
    params: &serde_json::Value,
    cancel: &AtomicBool,
) -> Result<StepResult, String> {
    let input_path = req_string(params, "audit", "input_path")?;
    let to_format = req_string(params, "audit", "to_format")?;
    let from_format = opt_string(params, "from_format");
    let fail_on = opt_string(params, "fail_on").unwrap_or_else(|| "never".to_string());
    if !matches!(fail_on.as_str(), "dropped" | "degraded" | "any" | "never") {
        return Err(format!(
            "audit step fail_on must be dropped, degraded, any or never, got {fail_on}"
        ));
    }
    security::validate_format_token(&to_format)?;
    if let Some(from) = &from_format {
        security::validate_format_token(from)?;
    }
    let input = security::absolutize_input(Path::new(&input_path))?;
    // Always --fail-on=never at the engine: the report is the
    // product, and the gate below is judged from its summary so a
    // gate failure still carries the full report.
    let argv = audit_argv(
        &input.display().to_string(),
        from_format.as_deref(),
        &to_format,
        "never",
    );
    let out = spawn_and_wait(engine, &argv, cancel)?;
    if out.cancelled {
        return Err("cancelled by user".to_string());
    }
    let report = crate::audit::parse_loss_report(&out.stdout);
    if report.is_none() && !out.status.success() {
        return Err(engine_exit_error("audit", &out));
    }
    let gate_requested = opt_bool(params, "fail_on_findings");
    let (gate, gate_error) = match &report {
        Some(report) if gate_requested && audit_gate_failed(&report.summary, &fail_on) => (
            true,
            format!(
                "audit step gate: conversion to {to_format} loses content at fail_on={fail_on} \
                 ({} dropped, {} degraded, {} flattened) and fail_on_findings is on",
                report.summary.dropped, report.summary.degraded, report.summary.flattened
            ),
        ),
        None if gate_requested => (
            true,
            "audit step gate: engine report could not be parsed, so the gate cannot pass"
                .to_string(),
        ),
        _ => (false, String::new()),
    };
    let (raw, raw_truncated) = cap_text(&out.stdout);
    let result = AuditResult {
        report,
        raw,
        exit_code: out.status.code(),
        truncated_stdout: out.truncated_stdout,
        truncated_stderr: out.truncated_stderr,
    };
    let mut payload = serde_json::to_value(&result).unwrap_or_default();
    payload["raw_truncated"] = serde_json::json!(raw_truncated);
    payload["fail_on"] = serde_json::json!(fail_on);
    Ok(report_result(
        "audit",
        None,
        Some(&out),
        payload,
        gate,
        gate_error,
    ))
}

fn run_extract_step(
    engine: &Engine,
    params: &serde_json::Value,
    cancel: &AtomicBool,
    helper_exe: &Path,
) -> Result<StepResult, String> {
    let req = ExtractRequest {
        input_path: req_string(params, "extract", "input_path")?,
        from_format: opt_string(params, "from_format"),
        output_format: opt_string(params, "output_format")
            .unwrap_or_else(|| "markdown".to_string()),
        clean: opt_bool(params, "clean"),
        main_content: opt_bool(params, "main_content"),
        ocr_scanned_pdf: opt_bool(params, "ocr_scanned_pdf"),
        ocr_language: opt_string(params, "ocr_language"),
        output_path: opt_string(params, "output_path"),
    };
    crate::extract::validate_extract_request(&req)?;
    let input = security::absolutize_input(Path::new(&req.input_path))?;
    // Fixed backend-built OCR command only (item 8): a saved
    // workflow can toggle OCR and name a language, never a command.
    let ocr_command = if req.ocr_scanned_pdf {
        Some(crate::extract::fixed_ocr_command(
            req.ocr_language.as_deref().unwrap_or("").trim(),
            helper_exe,
        )?)
    } else {
        None
    };
    let engine_format = if req.output_format == "llm-markdown" {
        "llm-markdown"
    } else {
        "json"
    };
    let argv = extract_argv(
        &input.display().to_string(),
        req.from_format.as_deref(),
        engine_format,
        req.clean,
        req.main_content,
        ocr_command.as_deref(),
    );
    let out = spawn_and_wait(engine, &argv, cancel)?;
    if out.cancelled {
        return Err("cancelled by user".to_string());
    }
    if !out.status.success() {
        return Err(engine_exit_error("extract", &out));
    }
    out.ensure_stdout_complete("extract")?;
    let (format, title, text, headings, links, tables, code_blocks, diagnostics) = if engine_format
        == "json"
    {
        let parsed = crate::extract::parse_extract_json(&out.stdout)?;
        let text = if req.output_format == "json" {
            serde_json::from_str::<serde_json::Value>(out.stdout.trim())
                .map(|v| serde_json::to_string_pretty(&v).unwrap_or_else(|_| out.stdout.clone()))
                .unwrap_or_else(|_| out.stdout.clone())
        } else {
            parsed.markdown.clone()
        };
        (
            parsed.format,
            parsed.title,
            text,
            parsed.headings,
            parsed.link_count,
            parsed.table_count,
            parsed.code_block_count,
            parsed.diagnostics,
        )
    } else {
        (
            req.from_format.clone().unwrap_or_default(),
            None,
            out.stdout.clone(),
            Vec::new(),
            0,
            0,
            0,
            crate::extract::parse_stderr_warnings(&out.stderr),
        )
    };
    let scanned_pages = crate::extract::scanned_pages_from_diagnostics(&diagnostics);
    let output_path = match &req.output_path {
        Some(path) => {
            let output = security::absolutize_output(&input, Path::new(path))?;
            write_document(&output, &text)?;
            Some(output.display().to_string())
        }
        None => None,
    };
    let (capped_text, text_truncated) = cap_text(&text);
    let result = ExtractResult {
        format,
        title,
        text: capped_text,
        headings,
        link_count: links,
        table_count: tables,
        code_block_count: code_blocks,
        diagnostics,
        scanned_pages: scanned_pages.clone(),
        ocr_used: ocr_command.is_some(),
        chars: text.chars().count() as u64,
        words: text.split_whitespace().count() as u64,
        output_path: output_path.clone(),
        exit_code: out.status.code(),
        truncated_stdout: out.truncated_stdout,
        truncated_stderr: out.truncated_stderr,
    };
    let mut payload = serde_json::to_value(&result).unwrap_or_default();
    payload["text_truncated"] = serde_json::json!(text_truncated);
    let gate = !scanned_pages.is_empty() && opt_bool(params, "fail_on_scanned_pages");
    Ok(report_result(
        "extract",
        output_path,
        Some(&out),
        payload,
        gate,
        format!(
            "extract step gate: scanned page(s) {scanned_pages:?} need OCR and \
             fail_on_scanned_pages is on"
        ),
    ))
}

fn run_ocr_step(params: &serde_json::Value, cancel: &AtomicBool) -> Result<StepResult, String> {
    let input_path = match opt_string(params, "input_path") {
        Some(path) => path,
        None => req_string(params, "ocr", "image_path")?,
    };
    let language = opt_string(params, "language").unwrap_or_else(|| "eng".to_string());
    let input = security::absolutize_input(Path::new(&input_path))?;
    if cancel.load(Ordering::Relaxed) {
        return Err("cancelled by user".to_string());
    }
    let text = crate::ocr::ocr_image_text(&OcrRequest {
        image_path: input.display().to_string(),
        language: language.clone(),
    })?;
    if cancel.load(Ordering::Relaxed) {
        return Err("cancelled by user".to_string());
    }
    let output_path = match opt_string(params, "output_path") {
        Some(path) => {
            let output = security::absolutize_output(&input, Path::new(&path))?;
            write_document(&output, &text)?;
            Some(output.display().to_string())
        }
        None => None,
    };
    let (capped_text, text_truncated) = cap_text(&text);
    let payload = serde_json::json!({
        "text": capped_text,
        "text_truncated": text_truncated,
        "chars": text.chars().count(),
        "language": language,
    });
    Ok(report_result(
        "ocr",
        output_path,
        None,
        payload,
        false,
        String::new(),
    ))
}

/// Largest document an AI step will send (characters). The
/// interactive AI page edits selections; a workflow step sends the
/// whole file, so the bound is explicit and fails before any
/// network call.
const AI_STEP_MAX_CHARS: usize = 256_000;

fn run_ai_step(
    db: &Database,
    params: &serde_json::Value,
    cancel: &AtomicBool,
    ai_consent: bool,
) -> Result<StepResult, String> {
    let input_path = req_string(params, "ai", "input_path")?;
    let instruction = req_string(params, "ai", "instruction")?;
    let provider_id =
        opt_string(params, "provider_id").unwrap_or_else(|| crate::ai::LOCAL_STUB_ID.to_string());
    let is_stub = provider_id == crate::ai::LOCAL_STUB_ID;
    // Consent contract: a real provider means document text leaves
    // the machine. That needs explicit consent for THIS run,
    // granted in the run dialog; it is never stored in the saved
    // workflow or the job, so retries/saved definitions cannot
    // send silently. Checked before reading the file or the key.
    if !is_stub && !ai_consent {
        return Err(
            "ai step needs per-run network consent: this workflow sends document text to \
             the configured AI provider, so run it from the Workflows page and approve \
             the AI step for this run"
                .to_string(),
        );
    }
    let input = security::absolutize_input(Path::new(&input_path))?;
    let text = std::fs::read_to_string(&input)
        .map_err(|e| format!("cannot read {}: {e}", input.display()))?;
    if text.chars().count() > AI_STEP_MAX_CHARS {
        return Err(format!(
            "ai step document is {} characters; the workflow AI limit is {AI_STEP_MAX_CHARS}",
            text.chars().count()
        ));
    }
    if cancel.load(Ordering::Relaxed) {
        return Err("cancelled by user".to_string());
    }
    let client = crate::ai::client_for_provider(db, &crate::ai::KeyringSecretStore, &provider_id)?;
    let proposed = client.propose_edit(&text, &instruction)?;
    if cancel.load(Ordering::Relaxed) {
        return Err("cancelled by user".to_string());
    }
    // The proposal lands only in a chosen output file, never over
    // the input: accepting an AI edit in place stays an interactive
    // decision on the AI page.
    let output_path = match opt_string(params, "output_path") {
        Some(path) => {
            let output = security::absolutize_output(&input, Path::new(&path))?;
            write_document(&output, &proposed)?;
            Some(output.display().to_string())
        }
        None => None,
    };
    let (capped_proposed, proposed_truncated) = cap_text(&proposed);
    let (diff, diff_truncated) = cap_text(&crate::ai::line_diff(&text, &proposed));
    let payload = serde_json::json!({
        "provider_id": provider_id,
        "local_stub": is_stub,
        "instruction": instruction,
        "proposed_text": capped_proposed,
        "proposed_truncated": proposed_truncated,
        "diff": diff,
        "diff_truncated": diff_truncated,
        "chars": proposed.chars().count(),
    });
    Ok(report_result(
        "ai",
        output_path,
        None,
        payload,
        false,
        String::new(),
    ))
}

/// Run the steps of `def` sequentially against the real engine.
///
/// `ai_consent` is the per-run approval for AI steps that send
/// document text to a configured provider (never persisted);
/// `helper_exe` is this app's binary for the fixed scanned-PDF OCR
/// command. Returns `(results, first_error)`: `first_error` is
/// `Some` when a step failed or its gate tripped (or the workflow
/// was cancelled); steps after the failure are reported "skipped".
/// The caller serializes `results` as the job's `result_json`
/// (a JSON array).
pub fn run_workflow_steps(
    engine: &Engine,
    db: &Database,
    def: &WorkflowDef,
    cancel: &AtomicBool,
    ai_consent: bool,
    helper_exe: &Path,
) -> (Vec<StepResult>, Option<String>) {
    let mut results: Vec<StepResult> = Vec::new();
    let mut first_error: Option<String> = None;
    for (idx, step) in def.steps.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            first_error = Some("cancelled by user".to_string());
            for step in &def.steps[idx..] {
                results.push(StepResult::skipped(&step.kind));
            }
            break;
        }
        let params: serde_json::Value = match serde_json::from_str(&step.params_json) {
            Ok(v) => v,
            Err(e) => {
                let err = format!("{} step has invalid params_json: {e}", step.kind);
                results.push(StepResult::failed(&step.kind, err.clone()));
                first_error = Some(err);
                for step in &def.steps[idx + 1..] {
                    results.push(StepResult::skipped(&step.kind));
                }
                break;
            }
        };
        let outcome: Result<StepResult, String> = match step.kind.as_str() {
            "convert" => run_convert_step(engine, db, &params, cancel),
            "chunk" => run_chunk_step(engine, db, &params, cancel),
            "merge" => run_merge_step(&params),
            "split" => run_split_step(&params),
            "build" => run_build_step(engine, &params, cancel),
            "diff" => run_diff_step(engine, &params, cancel),
            "lint" => run_lint_step(engine, &params, cancel),
            "fmt" => run_fmt_step(engine, &params, cancel),
            "inspect" => run_inspect_step(engine, &params, cancel),
            "audit" => run_audit_step(engine, &params, cancel),
            "extract" => run_extract_step(engine, &params, cancel, helper_exe),
            "ocr" => run_ocr_step(&params, cancel),
            "ai" => run_ai_step(db, &params, cancel, ai_consent),
            other => Err(format!("unknown workflow step kind {other:?}")),
        };
        match outcome {
            // A gate failure is an Ok(StepResult) with status
            // "failed" so its report survives; it still stops the
            // workflow exactly like a hard failure.
            Ok(result) if result.status == "failed" => {
                let err = result
                    .error
                    .clone()
                    .unwrap_or_else(|| format!("{} step gate failed", step.kind));
                results.push(result);
                first_error = Some(err);
                for step in &def.steps[idx + 1..] {
                    results.push(StepResult::skipped(&step.kind));
                }
                break;
            }
            Ok(result) => results.push(result),
            Err(e) => {
                results.push(StepResult::failed(&step.kind, e.clone()));
                first_error = Some(e);
                for step in &def.steps[idx + 1..] {
                    results.push(StepResult::skipped(&step.kind));
                }
                break;
            }
        }
    }
    (results, first_error)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn params(json: &str) -> serde_json::Value {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn missing_required_field_fails_with_clear_error() {
        let p = params(r#"{"from_format":"markdown","to_format":"html"}"#);
        let err = req_string(&p, "convert", "input_path").unwrap_err();
        assert!(err.contains("input_path"));
        assert!(err.contains("convert"));
    }

    #[test]
    fn defaults_apply_for_optional_fields() {
        let p = params(r#"{"input_path":"/tmp/x.md"}"#);
        assert_eq!(
            opt_string(&p, "from_format").unwrap_or_else(|| "markdown".to_string()),
            "markdown"
        );
        assert_eq!(opt_u32(&p, "max_tokens", 512), 512);
        assert_eq!(opt_u32(&p, "level", 2), 2);
        assert!(opt_string(&p, "target").is_none());
    }

    #[test]
    fn step_result_serializes_to_contract_shape() {
        let results = vec![
            StepResult::succeeded("convert", Some("/tmp/out.html".to_string())),
            StepResult::failed("chunk", "boom".to_string()),
            StepResult::skipped("merge"),
        ];
        let json = serde_json::to_string(&results).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert!(parsed.is_array());
        assert_eq!(parsed[0]["kind"], "convert");
        assert_eq!(parsed[0]["status"], "succeeded");
        assert_eq!(parsed[0]["output_path"], "/tmp/out.html");
        assert!(parsed[0]["error"].is_null());
        assert_eq!(parsed[1]["status"], "failed");
        assert_eq!(parsed[1]["error"], "boom");
        assert!(parsed[1]["output_path"].is_null());
        assert_eq!(parsed[2]["status"], "skipped");
    }

    #[test]
    fn unknown_step_kind_fails() {
        let engine = Engine::from_path(PathBuf::from("weavon"));
        let db = Database::open_in_memory().unwrap();
        let def = WorkflowDef {
            id: "wf-1".to_string(),
            name: "bad".to_string(),
            steps: vec![crate::models::WorkflowStep {
                kind: "teleport".to_string(),
                params_json: "{}".to_string(),
            }],
            created_at: crate::now_iso(),
        };
        let cancel = AtomicBool::new(false);
        let (results, err) =
            run_workflow_steps(&engine, &db, &def, &cancel, false, Path::new("weavon-gui"));
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].status, "failed");
        assert!(err.unwrap().contains("teleport"));
    }

    #[test]
    fn merge_and_split_steps_run_without_engine() {
        let dir = std::env::temp_dir().join("weavon-gui-wf-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("a.md");
        let b = dir.join("b.md");
        std::fs::write(&a, "# A\n\na\n").unwrap();
        std::fs::write(&b, "# B\n\nb\n").unwrap();
        let engine = Engine::from_path(PathBuf::from("weavon"));
        let db = Database::open_in_memory().unwrap();
        let def = WorkflowDef {
            id: "wf-2".to_string(),
            name: "merge-split".to_string(),
            steps: vec![
                crate::models::WorkflowStep {
                    kind: "merge".to_string(),
                    params_json: serde_json::json!({
                        "input_paths": [a.display().to_string(), b.display().to_string()],
                        "separator": "\n",
                        "output_path": dir.join("merged.md").display().to_string(),
                    })
                    .to_string(),
                },
                crate::models::WorkflowStep {
                    kind: "split".to_string(),
                    params_json: serde_json::json!({
                        "input_path": dir.join("merged.md").display().to_string(),
                        "level": 1,
                        "output_dir": dir.join("parts").display().to_string(),
                    })
                    .to_string(),
                },
            ],
            created_at: crate::now_iso(),
        };
        let cancel = AtomicBool::new(false);
        let (results, err) =
            run_workflow_steps(&engine, &db, &def, &cancel, false, Path::new("weavon-gui"));
        assert!(err.is_none(), "{results:?}");
        assert_eq!(results.len(), 2);
        assert!(results.iter().all(|r| r.status == "succeeded"));
        assert!(dir.join("parts").join("a.md").is_file());
        assert!(dir.join("parts").join("b.md").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn chunk_overlap_contract_and_legacy_default() {
        // Legacy params (no overlap) keep the forced-0 behaviour.
        let legacy = params(r#"{"input_path":"/tmp/x.md","max_tokens":512}"#);
        assert_eq!(opt_u32_value(&legacy, "overlap").unwrap_or(0), 0);
        assert!(validate_chunk_params(512, 64).is_ok());
        assert!(validate_chunk_params(512, 0).is_ok());
        let err = validate_chunk_params(512, 512).unwrap_err();
        assert!(err.contains("overlap"), "{err}");
        assert!(validate_chunk_params(64, 128).is_err());
        assert!(validate_chunk_params(0, 0).is_err());
    }

    #[test]
    fn audit_gate_levels() {
        let summary = crate::models::LossSummary {
            events: 3,
            dropped: 1,
            degraded: 1,
            flattened: 1,
            ..Default::default()
        };
        assert!(audit_gate_failed(&summary, "dropped"));
        assert!(audit_gate_failed(&summary, "degraded"));
        assert!(audit_gate_failed(&summary, "any"));
        assert!(!audit_gate_failed(&summary, "never"));
        let flat_only = crate::models::LossSummary {
            events: 1,
            flattened: 1,
            ..Default::default()
        };
        assert!(!audit_gate_failed(&flat_only, "dropped"));
        assert!(!audit_gate_failed(&flat_only, "degraded"));
        assert!(audit_gate_failed(&flat_only, "any"));
    }

    #[test]
    fn gate_failure_keeps_report_and_old_results_still_parse() {
        let step = report_result(
            "lint",
            None,
            None,
            serde_json::json!({"diagnostics": [], "exit_code": 1}),
            true,
            "gate".to_string(),
        );
        assert_eq!(step.status, "failed");
        assert_eq!(step.result.as_ref().unwrap()["exit_code"], 1);
        // Step results stored before item 12 have no `result` field.
        let old: StepResult = serde_json::from_str(
            r#"{"kind":"convert","status":"succeeded","error":null,"output_path":"/tmp/o.html"}"#,
        )
        .unwrap();
        assert!(old.result.is_none());
        assert!(!old.truncated_stdout);
    }

    fn workflow_def(steps: Vec<(&str, serde_json::Value)>) -> WorkflowDef {
        WorkflowDef {
            id: "wf-item12".to_string(),
            name: "item12".to_string(),
            steps: steps
                .into_iter()
                .map(|(kind, params)| crate::models::WorkflowStep {
                    kind: kind.to_string(),
                    params_json: params.to_string(),
                })
                .collect(),
            created_at: crate::now_iso(),
        }
    }

    #[test]
    fn ai_step_refuses_without_per_run_consent() {
        let dir = std::env::temp_dir().join("weavon-gui-wf-ai-consent");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let input = dir.join("doc.md");
        std::fs::write(&input, "hello\n").unwrap();
        let engine = Engine::from_path(PathBuf::from("weavon"));
        let db = Database::open_in_memory().unwrap();
        // A real (non-stub) provider with no consent for this run:
        // refuses before any file/key/network access, later steps skip.
        let def = workflow_def(vec![
            (
                "ai",
                serde_json::json!({
                    "input_path": input.display().to_string(),
                    "provider_id": "my-provider",
                    "instruction": "summarize",
                }),
            ),
            (
                "merge",
                serde_json::json!({
                    "input_paths": [input.display().to_string()],
                    "output_path": dir.join("m.md").display().to_string(),
                }),
            ),
        ]);
        let cancel = AtomicBool::new(false);
        let (results, err) =
            run_workflow_steps(&engine, &db, &def, &cancel, false, Path::new("weavon-gui"));
        assert_eq!(results[0].status, "failed");
        assert!(
            err.unwrap().contains("per-run network consent"),
            "{results:?}"
        );
        assert_eq!(results[1].status, "skipped");
        assert!(!dir.join("m.md").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ai_stub_step_runs_offline_and_never_overwrites_input() {
        let dir = std::env::temp_dir().join("weavon-gui-wf-ai-stub");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let input = dir.join("doc.md");
        std::fs::write(&input, "hello world\n").unwrap();
        let output = dir.join("doc.ai.md");
        let engine = Engine::from_path(PathBuf::from("weavon"));
        let db = Database::open_in_memory().unwrap();
        let def = workflow_def(vec![(
            "ai",
            serde_json::json!({
                "input_path": input.display().to_string(),
                "provider_id": "local-stub",
                "instruction": "uppercase",
                "output_path": output.display().to_string(),
            }),
        )]);
        let cancel = AtomicBool::new(false);
        // No consent needed: the stub is offline and labelled.
        let (results, err) =
            run_workflow_steps(&engine, &db, &def, &cancel, false, Path::new("weavon-gui"));
        assert!(err.is_none(), "{results:?}");
        assert_eq!(results[0].status, "succeeded");
        let payload = results[0].result.as_ref().unwrap();
        assert_eq!(payload["local_stub"], true);
        assert_eq!(std::fs::read_to_string(&output).unwrap(), "HELLO WORLD\n");
        assert_eq!(std::fs::read_to_string(&input).unwrap(), "hello world\n");
        // Output == input is refused by the shared output guard.
        let def = workflow_def(vec![(
            "ai",
            serde_json::json!({
                "input_path": input.display().to_string(),
                "instruction": "uppercase",
                "output_path": input.display().to_string(),
            }),
        )]);
        let (results, err) =
            run_workflow_steps(&engine, &db, &def, &cancel, false, Path::new("weavon-gui"));
        assert_eq!(results[0].status, "failed");
        assert!(err.is_some());
        assert_eq!(std::fs::read_to_string(&input).unwrap(), "hello world\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn invalid_gate_params_fail_before_engine() {
        let engine = Engine::from_path(PathBuf::from("weavon"));
        let db = Database::open_in_memory().unwrap();
        let cancel = AtomicBool::new(false);
        for (kind, params, needle) in [
            (
                "chunk",
                serde_json::json!({"input_path": "/tmp/x.md", "max_tokens": 64, "overlap": 64}),
                "overlap",
            ),
            (
                "inspect",
                serde_json::json!({"input_path": "/tmp/x.md", "section": "everything"}),
                "section",
            ),
            (
                "audit",
                serde_json::json!({"input_path": "/tmp/x.md", "to_format": "plain", "fail_on": "sometimes"}),
                "fail_on",
            ),
            (
                "lint",
                serde_json::json!({"input_path": "/tmp/x.md", "fail_on": "loud"}),
                "fail-on",
            ),
            (
                "fmt",
                serde_json::json!({"input_path": "/tmp/x.md", "wrap": "spiral"}),
                "wrap",
            ),
            (
                "extract",
                serde_json::json!({"input_path": "/tmp/x.md", "output_format": "docx"}),
                "output format",
            ),
        ] {
            let def = workflow_def(vec![(kind, params)]);
            let (results, err) =
                run_workflow_steps(&engine, &db, &def, &cancel, false, Path::new("weavon-gui"));
            assert_eq!(results[0].status, "failed", "{kind}");
            assert!(err.unwrap().contains(needle), "{kind}: {results:?}");
        }
    }
}
