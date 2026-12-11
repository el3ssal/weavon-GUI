//! Mail merge (medium tier, item 9): one template rendered once per
//! data row into many documents, via the engine `merge` subcommand.
//!
//! Not the Editor's document merge (`markdown::merge_documents`,
//! pure-Rust joining of Markdown files into one) — the names are
//! kept distinct everywhere (`MailMerge*`, job kind `mail_merge`,
//! page "Mail merge") so the two features can never be confused.
//!
//! Engine behaviour verified live against the pinned v0.3.0 binary
//! (2026-12-10) before implementation:
//!
//! - `merge TEMPLATE --data DATA --output-dir DIR` (all three
//!   required) renders Mustache placeholders (`{{field}}`,
//!   `{{customer.name}}`, `{{#if}}…{{else}}…{{/if}}`,
//!   `{{#unless}}`, `{{#each}}`, filters `slug|upper|lower|trim`,
//!   `{{@index}}` 0-based) once per row of CSV/TSV/JSON/YAML/XLSX
//!   data (CSV needs a header row; JSON is an array or a
//!   `rows|records|items|data` wrapper; engine limits 64 MiB /
//!   50 000 rows).
//! - `--dry-run` renders and validates everything and writes
//!   nothing — the output folder is not even created. With
//!   `--json`, stdout is `{rendered, failed, total, dry_run,
//!   output_dir, elapsed_ms, files:[{index,path,relative,format,
//!   bytes}], errors?:[{index,path,error}]}`. Exit 0 when every
//!   row rendered, 1 when any row failed (the JSON report is still
//!   printed, with `--keep-going` listing every failure); usage /
//!   data errors exit 6/64 with no JSON.
//! - Output paths are planned and checked before any write:
//!   duplicate rendered filenames, `..` segments from data values
//!   and filenames that would overwrite an input are row errors.
//!   Subfolders in `--filename` (`letters/{{name}}.pdf`) are
//!   allowed. Writes are atomic and overwrite existing outputs
//!   without asking — which is why the UI always previews
//!   (dry-run) first and only then offers the real run.
//! - `--strict` fails a row with an undefined `{{placeholder}}`
//!   (blank otherwise, with a stderr warning); `{{#if}}` guards are
//!   exempt. `--sandbox` blocks external processes (an external
//!   `--pdf-engine` is refused), network and filesystem reads
//!   beyond the explicit inputs, and is always on here.
//! - Merge accepts `--compat=native` only from the hardening set:
//!   `--no-config`, `--offline`, `--diagnostics=json`,
//!   `--data-dir` and `--force` exit 6. Offline rides on
//!   `WEAVON_OFFLINE=1`. Because `--data-dir` is rejected, the
//!   Arabic font pack installed into the app data dir does NOT
//!   reach mail-merge PDFs (the engine uses its own default data
//!   dir) — stated in the UI; conversion PDFs are unaffected.
//! - `--css` accepts URLs upstream; this app passes local `.css`
//!   files only (the category gate refuses anything that is not an
//!   absolute local path). Same for `--template`.

use crate::argv::mail_merge_argv;
use crate::engine::{Engine, JOB_TIMEOUT, wait_child};
use crate::models::{MailMergeFile, MailMergeRequest, MailMergeResult, MailMergeRowError};
use crate::security;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

/// Data formats the engine reads for mail merge.
pub const DATA_FORMATS: &[&str] = &["csv", "tsv", "json", "yaml", "yml", "xlsx"];

fn trimmed(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(str::to_string)
}

/// Effective data format: the explicit override, else the data file
/// extension (lowercased). `None` when neither names a known format.
pub fn effective_data_format(req: &MailMergeRequest) -> Option<String> {
    if let Some(format) = trimmed(&req.data_format) {
        return Some(format.to_lowercase());
    }
    Path::new(&req.data_path)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .filter(|e| DATA_FORMATS.contains(&e.as_str()))
}

/// Validate a mail-merge request at the boundary: values the engine
/// would reject (exit 6) or silently misapply fail here, in the
/// app's own words. Path existence is checked in
/// [`prepare_mail_merge_request`].
pub fn validate_mail_merge_request(req: &MailMergeRequest) -> Result<(), String> {
    if req.template_path.trim().is_empty() {
        return Err("choose a template document first".to_string());
    }
    if req.data_path.trim().is_empty() {
        return Err("choose a data file (CSV, JSON, XLSX…) first".to_string());
    }
    if req.output_dir.trim().is_empty() {
        return Err("choose an output folder first".to_string());
    }
    security::validate_format_token(&req.to_format)?;
    if let Some(from) = trimmed(&req.from_format) {
        security::validate_format_token(&from)?;
    }
    if let Some(format) = trimmed(&req.data_format)
        && !DATA_FORMATS.contains(&format.to_lowercase().as_str())
    {
        return Err(format!(
            "data format must be csv, tsv, json, yaml, yml or xlsx, got {format}"
        ));
    }
    let effective = effective_data_format(req).ok_or_else(|| {
        "cannot tell the data format from the file extension; \
         pick CSV, TSV, JSON, YAML or XLSX explicitly"
            .to_string()
    })?;
    if (trimmed(&req.sheet).is_some() || trimmed(&req.range).is_some()) && effective != "xlsx" {
        return Err("sheet and range apply to XLSX data only".to_string());
    }
    if let Some(sheet) = trimmed(&req.sheet) {
        security::validate_sheet_name(&sheet)?;
    }
    if let Some(range) = trimmed(&req.range) {
        security::validate_xlsx_range(&range)?;
    }
    if let Some(pattern) = trimmed(&req.filename_pattern) {
        security::validate_filename_pattern(&pattern)?;
    }
    if req.pdf_preset.is_some() || req.pdf_standard.is_some() {
        if req.to_format != "pdf" {
            return Err(format!(
                "PDF preset/standard apply to PDF output only, not {}",
                req.to_format
            ));
        }
        if let Some(preset) = &req.pdf_preset
            && !matches!(
                preset.as_str(),
                "article" | "report" | "book" | "letter" | "resume" | "slides"
            )
        {
            return Err(format!("unknown PDF preset: {preset}"));
        }
        if let Some(standard) = &req.pdf_standard
            && !matches!(standard.as_str(), "a-2b" | "a-2u" | "ua-1")
        {
            return Err(format!("unknown PDF standard: {standard}"));
        }
    }
    Ok(())
}

/// Resolve the output folder to an absolute path. With `create`
/// false (dry-run preview) nothing is written: an existing folder
/// is canonicalized; a missing one is resolved through its parent
/// (which must exist) without creating it — the engine's dry-run
/// creates nothing, and neither do we.
fn resolve_output_dir(path: &Path, create: bool) -> Result<PathBuf, String> {
    if create {
        return security::absolutize_dir(path, true);
    }
    if path.is_dir() {
        return security::absolutize_dir(path, false);
    }
    if path.as_os_str().to_string_lossy().contains('\0') {
        return Err("output folder path contains a NUL byte".to_string());
    }
    let name = path
        .file_name()
        .ok_or_else(|| format!("output folder has no name: {}", path.display()))?;
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let parent = security::absolutize_dir(&parent, false).map_err(|_| {
        format!(
            "output folder does not exist and its parent cannot be resolved: {}",
            path.display()
        )
    })?;
    Ok(parent.join(name))
}

/// Prepare a request for the engine: validate values, absolutize
/// every path (template/data/layout/css must be existing local
/// files — a URL fails here as a missing file), normalize optional
/// fields (empty string = absent). `create_output_dir` is true only
/// for the real run; a preview writes nothing at all.
pub fn prepare_mail_merge_request(
    req: &MailMergeRequest,
    create_output_dir: bool,
) -> Result<MailMergeRequest, String> {
    validate_mail_merge_request(req)?;
    let mut prepared = req.clone();
    prepared.template_path = security::absolutize_input(Path::new(&req.template_path))?
        .display()
        .to_string();
    prepared.data_path = security::absolutize_input(Path::new(&req.data_path))?
        .display()
        .to_string();
    prepared.output_dir = resolve_output_dir(Path::new(&req.output_dir), create_output_dir)?
        .display()
        .to_string();
    prepared.filename_pattern = trimmed(&req.filename_pattern);
    prepared.from_format = trimmed(&req.from_format);
    prepared.data_format = trimmed(&req.data_format).map(|f| f.to_lowercase());
    prepared.sheet = trimmed(&req.sheet);
    prepared.range = trimmed(&req.range);
    if let Some(layout) = trimmed(&req.layout_template_path) {
        prepared.layout_template_path = Some(
            security::absolutize_input(Path::new(&layout))?
                .display()
                .to_string(),
        );
    } else {
        prepared.layout_template_path = None;
    }
    if let Some(css) = trimmed(&req.css_path) {
        let css_path = security::absolutize_input(Path::new(&css))?;
        if !css_path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("css"))
        {
            return Err("the stylesheet must be a local .css file".to_string());
        }
        prepared.css_path = Some(css_path.display().to_string());
    } else {
        prepared.css_path = None;
    }
    // The builder pins --pdf-engine=embedded for PDF output; preset
    // and standard were validated above. Non-PDF drops them (the
    // validator already refused that combination, so this is only
    // belt-and-braces for stored job requests).
    if prepared.to_format != "pdf" {
        prepared.pdf_preset = None;
        prepared.pdf_standard = None;
    }
    Ok(prepared)
}

/// SHA-256 fingerprint of everything a mail-merge run reads: the
/// prepared request (paths + options, fingerprint field cleared)
/// and the exact bytes of template, data, layout and css files,
/// streamed so a large dataset is never loaded whole. The preview
/// returns it; the writing run must present the same value, so
/// editing any input between preview and generate is refused
/// instead of generating unpreviewed documents (FE-6).
pub fn mail_merge_input_fingerprint(prepared: &MailMergeRequest) -> Result<String, String> {
    let mut hasher = Sha256::new();
    let mut bound = prepared.clone();
    bound.preview_fingerprint = None;
    // The output folder is excluded: preview resolves a missing
    // folder through its parent while the run creates and
    // canonicalizes it, so its spelling may legitimately differ.
    // (The UI fingerprint still binds the chosen folder.)
    bound.output_dir = String::new();
    let request_json = serde_json::to_string(&bound)
        .map_err(|e| format!("cannot fingerprint mail merge request: {e}"))?;
    hasher.update(request_json.as_bytes());
    for path in [
        Some(prepared.template_path.as_str()),
        Some(prepared.data_path.as_str()),
        prepared.layout_template_path.as_deref(),
        prepared.css_path.as_deref(),
    ]
    .into_iter()
    .flatten()
    {
        let mut file = std::fs::File::open(path)
            .map_err(|e| format!("cannot read {path} for mail merge preview check: {e}"))?;
        hasher.update(path.as_bytes());
        let mut buf = [0u8; 64 * 1024];
        loop {
            let n = file
                .read(&mut buf)
                .map_err(|e| format!("cannot read {path} for mail merge preview check: {e}"))?;
            if n == 0 {
                break;
            }
            hasher.update(&buf[..n]);
        }
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// Refuse a writing run whose inputs no longer match the preview.
fn verify_preview_fingerprint(prepared: &MailMergeRequest) -> Result<String, String> {
    let expected = prepared.preview_fingerprint.as_deref().ok_or(
        "mail merge needs a fresh preview before generating: \
         preview the current template and data first",
    )?;
    let actual = mail_merge_input_fingerprint(prepared)?;
    if actual != expected {
        return Err("template, data or options changed since the preview; \
             preview again before generating"
            .to_string());
    }
    Ok(actual)
}

/// Parse the engine `merge --json` summary. Unknown fields are
/// ignored; a shape mismatch is an error, never invented counts.
/// `exit_code`/truncation are filled in by the caller.
pub fn parse_mail_merge_json(stdout: &str) -> Result<MailMergeResult, String> {
    let value: serde_json::Value = serde_json::from_str(stdout.trim())
        .map_err(|e| format!("engine mail-merge JSON could not be parsed: {e}"))?;
    let count = |key: &str| -> Result<u64, String> {
        value
            .get(key)
            .and_then(|v| v.as_u64())
            .ok_or_else(|| format!("engine mail-merge JSON has no {key} count"))
    };
    let files = value
        .get("files")
        .and_then(|v| v.as_array())
        .ok_or("engine mail-merge JSON has no files list")?
        .iter()
        .map(|f| {
            Ok(MailMergeFile {
                index: f
                    .get("index")
                    .and_then(|v| v.as_u64())
                    .ok_or("mail-merge file entry has no index")?,
                path: f
                    .get("path")
                    .and_then(|v| v.as_str())
                    .ok_or("mail-merge file entry has no path")?
                    .to_string(),
                relative: f
                    .get("relative")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string(),
                format: f
                    .get("format")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default()
                    .to_string(),
                bytes: f.get("bytes").and_then(|v| v.as_u64()).unwrap_or(0),
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let errors = value
        .get("errors")
        .and_then(|v| v.as_array())
        .map(|items| {
            items
                .iter()
                .map(|e| MailMergeRowError {
                    index: e.get("index").and_then(|v| v.as_u64()).unwrap_or(0),
                    path: e
                        .get("path")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_string(),
                    error: e
                        .get("error")
                        .and_then(|v| v.as_str())
                        .unwrap_or_default()
                        .to_string(),
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(MailMergeResult {
        rendered: count("rendered")?,
        failed: count("failed")?,
        total: count("total")?,
        dry_run: value
            .get("dry_run")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        output_dir: value
            .get("output_dir")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string(),
        elapsed_ms: value
            .get("elapsed_ms")
            .and_then(|v| v.as_u64())
            .unwrap_or(0),
        files,
        errors,
        exit_code: None,
        truncated_stdout: false,
        truncated_stderr: false,
        input_fingerprint: String::new(),
    })
}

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

/// Dry-run preview: render + validate every row, write nothing.
/// Row failures are a result (exit 1 with the JSON report), not an
/// error; only usage/data failures (no JSON) return `Err`.
pub fn preview_mail_merge(
    engine: &Engine,
    req: &MailMergeRequest,
) -> Result<MailMergeResult, String> {
    let prepared = prepare_mail_merge_request(req, false)?;
    let fingerprint = mail_merge_input_fingerprint(&prepared)?;
    let argv = mail_merge_argv(&prepared, true);
    let out = engine.run(&argv, JOB_TIMEOUT)?;
    out.ensure_stdout_complete("mail merge preview")?;
    // Exit 0/1 carry the JSON report (1 = row failures); any other
    // exit is an engine failure even if stdout happens to parse
    // (CORE-22).
    if !matches!(out.status.code(), Some(0 | 1)) {
        return Err(engine_error("mail merge preview", &out));
    }
    match parse_mail_merge_json(&out.stdout) {
        Ok(mut result) => {
            // Inputs edited while the preview ran: the report may
            // not describe the files now on disk, so it must not
            // unlock generation.
            if mail_merge_input_fingerprint(&prepared)? != fingerprint {
                return Err(
                    "template or data changed during the preview; preview again".to_string()
                );
            }
            result.exit_code = out.status.code();
            result.truncated_stdout = out.truncated_stdout;
            result.truncated_stderr = out.truncated_stderr;
            result.input_fingerprint = fingerprint;
            Ok(result)
        }
        Err(_) => Err(engine_error("mail merge preview", &out)),
    }
}

/// Outcome of a real mail-merge run, for the job worker: the parsed
/// report when the engine printed one (exit 0 or 1), plus the raw
/// streams for the job log.
pub struct MailMergeRun {
    pub result: Option<MailMergeResult>,
    pub exit_code: Option<i32>,
    pub cancelled: bool,
    pub stdout: String,
    pub stderr: String,
    pub truncated_stdout: bool,
    pub truncated_stderr: bool,
}

/// Run the real mail merge (writes the documents), honouring the
/// job cancel flag. The request is re-prepared here so a stored /
/// retried request is validated exactly like a fresh one.
pub fn run_mail_merge(
    engine: &Engine,
    req: &MailMergeRequest,
    cancel: &AtomicBool,
) -> Result<MailMergeRun, String> {
    let prepared = prepare_mail_merge_request(req, true)?;
    // FE-6: only the exact previewed inputs may be generated.
    let fingerprint = verify_preview_fingerprint(&prepared)?;
    let argv = mail_merge_argv(&prepared, false);
    // Engine::command is the spawn gate: allowlist + category
    // validation + hardening + explicit working directory, always.
    let mut cmd = engine.command(&argv)?;
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("failed to start engine: {e}"))?;
    let out = wait_child(&mut child, JOB_TIMEOUT, Some(cancel))?;
    let result = if matches!(out.status.code(), Some(0 | 1)) {
        parse_mail_merge_json(&out.stdout).ok()
    } else {
        None
    }
    .map(|mut r| {
        r.exit_code = out.status.code();
        r.truncated_stdout = out.truncated_stdout;
        r.truncated_stderr = out.truncated_stderr;
        r.input_fingerprint = fingerprint.clone();
        r
    });
    Ok(MailMergeRun {
        result,
        exit_code: out.status.code(),
        cancelled: out.cancelled,
        stdout: out.stdout.clone(),
        stderr: out.stderr_for_log(),
        truncated_stdout: out.truncated_stdout,
        truncated_stderr: out.truncated_stderr,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req() -> MailMergeRequest {
        MailMergeRequest {
            template_path: "/tmp/letter.md".to_string(),
            data_path: "/tmp/people.csv".to_string(),
            output_dir: "/tmp/out".to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn validate_accepts_the_ui_shapes() {
        assert!(validate_mail_merge_request(&req()).is_ok());
        let xlsx = MailMergeRequest {
            data_path: "/tmp/people.xlsx".to_string(),
            sheet: Some("Sheet1".to_string()),
            range: Some("A1:D50".to_string()),
            filename_pattern: Some("letters/{{name | slug}}-{{@index}}.pdf".to_string()),
            pdf_preset: Some("letter".to_string()),
            ..req()
        };
        assert!(validate_mail_merge_request(&xlsx).is_ok());
        // Extensionless data file + explicit format.
        let explicit = MailMergeRequest {
            data_path: "/tmp/people".to_string(),
            data_format: Some("json".to_string()),
            to_format: "docx".to_string(),
            ..req()
        };
        assert!(validate_mail_merge_request(&explicit).is_ok());
    }

    #[test]
    fn validate_rejects_misapplied_options() {
        // Sheet/range on CSV data.
        let bad = MailMergeRequest {
            sheet: Some("Sheet1".to_string()),
            ..req()
        };
        assert!(validate_mail_merge_request(&bad).is_err());
        // PDF preset on DOCX output.
        let bad = MailMergeRequest {
            to_format: "docx".to_string(),
            pdf_preset: Some("letter".to_string()),
            ..req()
        };
        assert!(validate_mail_merge_request(&bad).is_err());
        // Unknown data extension without an override.
        let bad = MailMergeRequest {
            data_path: "/tmp/people.txt".to_string(),
            ..req()
        };
        assert!(validate_mail_merge_request(&bad).is_err());
        // Traversal / absolute filename patterns.
        for pattern in ["../{{name}}.pdf", "/tmp/{{name}}.pdf", "a//b.pdf", ""] {
            let bad = MailMergeRequest {
                filename_pattern: Some(pattern.to_string()),
                ..req()
            };
            if pattern.is_empty() {
                // Empty means "engine default", not an error.
                assert!(validate_mail_merge_request(&bad).is_ok());
            } else {
                assert!(
                    validate_mail_merge_request(&bad).is_err(),
                    "pattern {pattern:?}"
                );
            }
        }
        // Bad range / sheet / formats.
        for bad in [
            MailMergeRequest {
                data_path: "/tmp/p.xlsx".to_string(),
                range: Some("foo".to_string()),
                ..req()
            },
            MailMergeRequest {
                data_path: "/tmp/p.xlsx".to_string(),
                sheet: Some("0".to_string()),
                ..req()
            },
            MailMergeRequest {
                data_format: Some("xml".to_string()),
                ..req()
            },
            MailMergeRequest {
                to_format: "PDF".to_string(),
                ..req()
            },
        ] {
            assert!(validate_mail_merge_request(&bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn parse_engine_json_shapes() {
        // Success shape (verified live v0.3.0).
        let ok = parse_mail_merge_json(
            r#"{"rendered":2,"failed":0,"total":2,"dry_run":true,
                "output_dir":"/tmp/out","elapsed_ms":3,
                "files":[{"index":0,"path":"/tmp/out/alice.pdf",
                           "relative":"alice.pdf","format":"pdf","bytes":45}]}"#,
        )
        .unwrap();
        assert_eq!((ok.rendered, ok.failed, ok.total), (2, 0, 2));
        assert!(ok.dry_run);
        assert_eq!(ok.files[0].relative, "alice.pdf");
        assert!(ok.errors.is_empty());
        // Partial failure shape: errors[] present (verified live).
        let partial = parse_mail_merge_json(
            r#"{"rendered":1,"failed":1,"total":2,"dry_run":false,
                "output_dir":"/tmp/out","elapsed_ms":1,
                "files":[{"index":0,"path":"/tmp/out/a.md","relative":"a.md",
                           "format":"markdown","bytes":10}],
                "errors":[{"index":1,"path":"/tmp/out/row-2",
                            "error":"duplicate output filename"}]}"#,
        )
        .unwrap();
        assert_eq!(partial.errors[0].index, 1);
        assert!(partial.errors[0].error.contains("duplicate"));
        // No JSON (usage/data error) is an error, never invented.
        assert!(parse_mail_merge_json("weavon merge: boom").is_err());
        assert!(parse_mail_merge_json("{}").is_err());
    }

    #[test]
    fn preview_preparation_writes_nothing() {
        // Template + data exist; the output folder does not. A
        // preview preparation must not create it.
        let dir = std::env::temp_dir().join(format!("weavon-mm-prepare-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let template = dir.join("letter.md");
        let data = dir.join("people.csv");
        std::fs::write(&template, "Hi {{name}}").unwrap();
        std::fs::write(&data, "name\nAlice\n").unwrap();
        let out_dir = dir.join("letters-out");
        let request = MailMergeRequest {
            template_path: template.display().to_string(),
            data_path: data.display().to_string(),
            output_dir: out_dir.display().to_string(),
            css_path: Some("https://example.com/style.css".to_string()),
            ..Default::default()
        };
        // A CSS URL is refused as a missing local file.
        assert!(prepare_mail_merge_request(&request, false).is_err());
        let request = MailMergeRequest {
            css_path: None,
            ..request
        };
        let prepared = prepare_mail_merge_request(&request, false).unwrap();
        assert!(
            !out_dir.exists(),
            "preview must not create the output folder"
        );
        assert!(prepared.output_dir.ends_with("letters-out"));
        assert!(Path::new(&prepared.template_path).is_absolute());
        // The real run preparation creates it.
        let prepared = prepare_mail_merge_request(&request, true).unwrap();
        assert!(out_dir.is_dir());
        // The prepared path has the Windows verbatim prefix
        // stripped (security::strip_verbatim_prefix); compare
        // canonical forms so both sides match on every platform.
        assert_eq!(
            Path::new(&prepared.output_dir).canonicalize().unwrap(),
            out_dir.canonicalize().unwrap()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn fingerprint_covers_input_contents() {
        let dir = std::env::temp_dir().join(format!("weavon-mm-fp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let template = dir.join("letter.md");
        let data = dir.join("people.csv");
        std::fs::write(&template, "Hi {{name}}").unwrap();
        std::fs::write(&data, "name\nAlice\n").unwrap();
        let request = MailMergeRequest {
            template_path: template.display().to_string(),
            data_path: data.display().to_string(),
            output_dir: dir.join("out").display().to_string(),
            ..Default::default()
        };
        let prepared = prepare_mail_merge_request(&request, false).unwrap();
        let fingerprint = mail_merge_input_fingerprint(&prepared).unwrap();
        // No preview fingerprint presented: writing run refused.
        assert!(verify_preview_fingerprint(&prepared).is_err());
        let mut bound = prepared.clone();
        bound.preview_fingerprint = Some(fingerprint.clone());
        assert_eq!(verify_preview_fingerprint(&bound).unwrap(), fingerprint);
        // Editing the data after the preview breaks the binding.
        std::fs::write(&data, "name\nMallory\n").unwrap();
        assert!(verify_preview_fingerprint(&bound).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
