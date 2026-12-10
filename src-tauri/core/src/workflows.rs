//! Saved multi-step workflows: sequential execution of convert / chunk /
//! merge / split / build steps.
//!
//! Step parameters come from each step's `params_json`, parsed exactly to
//! the frontend contract (Worker B):
//!
//! - convert: `{input_path, from_format, to_format, output_path?}`
//! - chunk:   `{input_path, max_tokens, output_path?}` — NO `overlap`
//!   field is sent; overlap defaults to 0 on this side.
//! - merge:   `{input_paths, separator, output_path}`
//! - split:   `{input_path, level, output_dir}`
//! - build:   `{inputs, output_dir, target?}` — null/absent target omits `-t`.
//!
//! A missing field gets a sensible default where one exists
//! (`from_format` → "markdown", `max_tokens` → 512, `level` → 2,
//! `separator` → default merge separator, `output_path` → derived from
//! the input); otherwise the step fails with a clear error — never a panic.
//!
//! Execution is sequential; the first failure stops the workflow and the
//! remaining steps are reported "skipped". The job's `result_json` is a
//! JSON ARRAY of step results (not `{"steps": [...]}`):
//! `[{"kind","status","error","output_path"}, ...]` with status one of
//! `"succeeded" | "failed" | "skipped"`.

use crate::argv::{build_argv, chunk_argv};
use crate::db::Database;
use crate::documents::write_document;
use crate::engine::Engine;
use crate::jobs::spawn_and_wait;
use crate::markdown::{merge_documents, slugify, split_by_heading};
use crate::models::ConvertRequest;
use crate::models::WorkflowDef;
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
}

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
    };
    security::validate_convert_options(&req)?;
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
    let max_tokens = opt_u32(params, "max_tokens", 512);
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
    // Overlap is not part of the frontend contract; the engine gets 0.
    // Same shared builder as chunk jobs.
    let argv = chunk_argv(&input_path, max_tokens, 0, &output.display().to_string());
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

/// Run the steps of `def` sequentially against the real engine.
///
/// Returns `(results, first_error)`: `first_error` is `Some` when a step
/// failed (or the workflow was cancelled); steps after the failure are
/// reported "skipped". The caller serializes `results` as the job's
/// `result_json` (a JSON array).
pub fn run_workflow_steps(
    engine: &Engine,
    db: &Database,
    def: &WorkflowDef,
    cancel: &AtomicBool,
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
            other => Err(format!("unknown workflow step kind {other:?}")),
        };
        match outcome {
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
        let (results, err) = run_workflow_steps(&engine, &db, &def, &cancel);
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
        let (results, err) = run_workflow_steps(&engine, &db, &def, &cancel);
        assert!(err.is_none(), "{results:?}");
        assert_eq!(results.len(), 2);
        assert!(results.iter().all(|r| r.status == "succeeded"));
        assert!(dir.join("parts").join("a.md").is_file());
        assert!(dir.join("parts").join("b.md").is_file());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
