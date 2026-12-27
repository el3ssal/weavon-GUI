//! Background job manager: conversion and chunk jobs run on one worker
//! thread, persist every transition to SQLite, and support cancellation
//! (the running child process is killed).
//!
//! Lifecycle: `queued → running → succeeded | failed | cancelled`.
//! On startup the caller should invoke
//! [`Database::mark_stale_jobs_failed`] so jobs interrupted by a restart
//! do not stay `queued`/`running` forever.

use crate::argv::{build_argv, chunk_argv, convert_argv, render_argv};
use crate::db::Database;
use crate::documents::write_document;
use crate::engine::{Engine, JOB_TIMEOUT, wait_child};
use crate::markdown::{merge_documents, slugify, split_by_heading};
use crate::models::{
    BuildRequest, ChunkRequest, ConvertRequest, Job, MailMergeRequest, MergeRequest, OcrRequest,
    PackageRepoRequest, ProjectBuildRequest, PublishExportRequest, SplitRequest,
};
use crate::now_iso;
use crate::security;
use crate::workflows::run_workflow_steps;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

/// Maximum log text kept per job (tail is kept when exceeded).
const MAX_JOB_LOG_CHARS: usize = 32_000;

static JOB_COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn new_job_id() -> String {
    let millis = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let n = JOB_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("job-{millis}-{n}")
}

pub fn new_id(prefix: &str) -> String {
    format!("{prefix}-{}", new_job_id().trim_start_matches("job-"))
}

enum JobMessage {
    Convert {
        job_id: String,
        // Boxed: the advanced options made ConvertRequest the
        // largest variant by far (clippy::large_enum_variant).
        req: Box<ConvertRequest>,
    },
    Chunk {
        job_id: String,
        req: ChunkRequest,
    },
    Merge {
        job_id: String,
        req: MergeRequest,
    },
    /// Mail merge (item 9): engine `merge`, one document per data
    /// row. Distinct from `Merge` (Editor document joining).
    MailMerge {
        job_id: String,
        req: Box<MailMergeRequest>,
    },
    Split {
        job_id: String,
        req: SplitRequest,
    },
    Build {
        job_id: String,
        req: BuildRequest,
    },
    /// Project build (item 10): book/profile/batch from a project
    /// folder; trust is re-verified in the worker at spawn time.
    ProjectBuild {
        job_id: String,
        req: Box<ProjectBuildRequest>,
    },
    Workflow {
        job_id: String,
        workflow_id: String,
        /// Per-run consent for AI steps that send document text to
        /// a configured provider. In-memory only: never written to
        /// the job's request_json, so a History retry runs without
        /// consent and the AI step refuses until re-approved.
        ai_consent: bool,
    },
    Ocr {
        job_id: String,
        req: OcrRequest,
    },
    PackageRepo {
        job_id: String,
        req: PackageRepoRequest,
    },
    PublishExport {
        job_id: String,
        req: PublishExportRequest,
    },
}

/// Small extension → format guess, used for chunk jobs (the engine infers
/// the input format itself; this only fills the `Job.from_format` field).
pub fn guess_format_from_extension(path: &Path) -> String {
    match path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .as_deref()
    {
        Some("md") | Some("markdown") | Some("mdown") | Some("mkd") => "markdown".to_string(),
        Some("html") | Some("htm") => "html".to_string(),
        Some("tex") | Some("latex") => "latex".to_string(),
        Some("rst") => "rst".to_string(),
        Some("txt") => "plain".to_string(),
        Some("docx") => "docx".to_string(),
        Some("epub") => "epub".to_string(),
        Some("odt") => "odt".to_string(),
        Some("pdf") => "pdf".to_string(),
        Some("json") => "json".to_string(),
        Some("texi") => "texinfo".to_string(),
        Some("org") => "org".to_string(),
        _ => "auto".to_string(),
    }
}

fn append_log(job: &mut Job, text: &str) {
    if text.is_empty() {
        return;
    }
    if !job.log.is_empty() {
        job.log.push('\n');
    }
    job.log.push_str(text);
    if job.log.len() > MAX_JOB_LOG_CHARS {
        // Find a char boundary BEFORE slicing (CORE-6): slicing at
        // a byte offset inside a multibyte character (routine in
        // Arabic logs) panicked and killed the only worker thread.
        let mut cut = job.log.len() - MAX_JOB_LOG_CHARS;
        while cut < job.log.len() && !job.log.is_char_boundary(cut) {
            cut += 1;
        }
        job.log = format!("…(truncated)\n{}", &job.log[cut..]);
    }
}

/// Absolutize a path string at the submit boundary. On failure the
/// original string is kept so the existing validation path reports it as
/// a failed job with the precise reason (never a thrown error here).
fn abs_input_str(path: &str) -> String {
    security::absolutize_input(Path::new(path))
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| path.to_string())
}

fn abs_dir_str(path: &str, create: bool) -> String {
    security::absolutize_dir(Path::new(path), create)
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| path.to_string())
}

fn abs_output_str(input: &str, output: &str) -> String {
    security::absolutize_output(Path::new(input), Path::new(output))
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| output.to_string())
}

pub struct JobManager {
    engine: Engine,
    db: Arc<Database>,
    tx: mpsc::Sender<JobMessage>,
    cancel_flags: Arc<Mutex<std::collections::HashMap<String, Arc<AtomicBool>>>>,
}

impl JobManager {
    pub fn new(engine: Engine, db: Arc<Database>) -> Self {
        let (tx, rx) = mpsc::channel::<JobMessage>();
        let cancel_flags: Arc<Mutex<std::collections::HashMap<String, Arc<AtomicBool>>>> =
            Arc::new(Mutex::new(std::collections::HashMap::new()));
        let worker_engine = engine.clone();
        let worker_db = Arc::clone(&db);
        let worker_flags = Arc::clone(&cancel_flags);
        std::thread::spawn(move || {
            worker_loop(worker_engine, worker_db, worker_flags, rx);
        });
        Self {
            engine,
            db,
            tx,
            cancel_flags,
        }
    }

    pub fn db(&self) -> &Arc<Database> {
        &self.db
    }

    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    /// Apply the Settings engine-network policy to the live worker.
    /// The worker holds a clone of the same engine and clones share the
    /// policy flag, so this takes effect on the next job/op, no restart.
    pub fn set_allow_engine_network(&self, allow: bool) {
        self.engine.set_allow_network(allow);
    }

    fn register_cancel_flag(&self, job_id: &str) -> Arc<AtomicBool> {
        let flag = Arc::new(AtomicBool::new(false));
        self.cancel_flags
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(job_id.to_string(), Arc::clone(&flag));
        flag
    }

    /// Hand a job to the worker. If the worker is gone (channel
    /// closed), the job is marked failed and persisted instead of
    /// sitting `queued` forever while submit reports success
    /// (CORE-6).
    fn enqueue(&self, msg: JobMessage, job: Job) -> Result<Job, String> {
        match self.tx.send(msg) {
            Ok(()) => Ok(job),
            Err(_) => {
                let mut job = job;
                let message = "job worker is not running; the job was not started".to_string();
                job.status = "failed".to_string();
                job.finished_at = Some(now_iso());
                job.error = Some(message.clone());
                append_log(&mut job, &format!("error: {message}"));
                let _ = self.db.update_job(&job);
                Ok(job)
            }
        }
    }

    /// Submit a conversion. Returns the created `Job` (in `queued` state),
    /// or a job already marked `failed` when validation rejects the request
    /// (e.g. output exists and `overwrite` is false).
    pub fn submit_convert(&self, req: ConvertRequest) -> Result<Job, String> {
        let mut req = req;
        req.input_path = abs_input_str(&req.input_path);
        if let Some(dir) = &req.output_dir {
            req.output_dir = Some(abs_dir_str(dir, true));
        }
        if let Some(out) = &req.output_path {
            req.output_path = Some(abs_output_str(&req.input_path, out));
        }
        if let Some(reference) = &req.reference_doc {
            // Absolute like every other engine path; a missing file
            // keeps its original spelling so validation reports it.
            req.reference_doc = Some(abs_input_str(reference));
        }
        let input = PathBuf::from(&req.input_path);
        let mut job = Job::new(
            new_job_id(),
            "convert",
            req.input_path.clone(),
            req.from_format.clone(),
            now_iso(),
        );
        job.to_format = Some(req.to_format.clone());
        let request_json = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_string());

        // Validation failures become a failed job, not a thrown error, so
        // the frontend always gets a Job back with a clear message.
        let fail = |job: &mut Job, message: String| -> Result<Job, String> {
            job.status = "failed".to_string();
            job.finished_at = Some(now_iso());
            job.error = Some(message.clone());
            append_log(job, &format!("error: {message}"));
            let _ = self.db.insert_job(job, &request_json);
            Ok(job.clone())
        };

        if let Err(e) = security::validate_input_path(&input) {
            return fail(&mut job, e);
        }
        if let Some(pdf_engine) = &req.pdf_engine
            && pdf_engine != "embedded"
        {
            return fail(
                &mut job,
                format!("only --pdf-engine=embedded is allowed, got {pdf_engine}"),
            );
        }
        if let Some(watermark) = &req.pdf_watermark {
            // The engine rejects --pdf-watermark for non-PDF output and
            // without the embedded PDF engine (verified v0.3.0); fail
            // early with a clear message instead of an engine exit code.
            if req.to_format != "pdf" {
                return fail(
                    &mut job,
                    format!(
                        "watermark is only available for PDF output, not {}",
                        req.to_format
                    ),
                );
            }
            if let Err(e) = security::validate_watermark_text(watermark) {
                return fail(&mut job, e);
            }
        }
        if let Some(page_numbers) = &req.pdf_page_numbers {
            // Same engine constraint as the watermark: PDF output with
            // the embedded engine only (verified v0.3.0, exit 6 for
            // HTML/DOCX/EPUB); fail early with a clear message.
            if req.to_format != "pdf" {
                return fail(
                    &mut job,
                    format!(
                        "page numbers are only available for PDF output, not {}",
                        req.to_format
                    ),
                );
            }
            if let Err(e) = security::page_number_spec(&page_numbers.style, page_numbers.start) {
                return fail(&mut job, e);
            }
        }
        if req.fail_if_warnings && req.to_format != "pdf" {
            // Exposed as a PDF glyph guard only; failing early beats
            // silently ignoring a guard the user asked for.
            return fail(
                &mut job,
                format!(
                    "fail-if-warnings is only available for PDF output, not {}",
                    req.to_format
                ),
            );
        }
        // Advanced options (C): enum/range/format-applicability
        // checks, so an option the engine would silently ignore
        // fails here with a clear message instead.
        if let Err(e) = security::validate_convert_options(&req) {
            return fail(&mut job, e);
        }
        // External chart data (item 14): without the separate
        // consent, a chart block reading a file beside the document
        // refuses the conversion up front (re-checked in the worker,
        // the file may change before it runs).
        if req.charts
            && !req.chart_external_sources
            && let Err(e) = crate::diagrams::check_file_chart_external_sources(&input)
        {
            return fail(&mut job, e);
        }

        let output = self.resolve_convert_output(&req, &input);
        let output = match output {
            Ok(p) => p,
            Err(e) => return fail(&mut job, e),
        };
        if output.exists() && !req.overwrite {
            return fail(
                &mut job,
                format!(
                    "output already exists: {} (enable overwrite to replace it)",
                    output.display()
                ),
            );
        }
        job.output_path = Some(output.display().to_string());

        self.db.insert_job(&job, &request_json)?;
        self.register_cancel_flag(&job.id);
        self.enqueue(
            JobMessage::Convert {
                job_id: job.id.clone(),
                req: Box::new(req),
            },
            job,
        )
    }

    /// Resolve the effective output path for a conversion, validating it.
    /// - Explicit `output_path` wins (`-o`).
    /// - Else `output_dir` wins: verified engine behaviour is that
    ///   `--output-dir DIR` writes `DIR/<input-stem>.<to>` (the `-o` name
    ///   is ignored when `--output-dir` is given), so we use that path.
    /// - Else alongside the input: `<input-stem>.<to>`.
    fn resolve_convert_output(
        &self,
        req: &ConvertRequest,
        input: &Path,
    ) -> Result<PathBuf, String> {
        if let Some(p) = &req.output_path {
            let out = PathBuf::from(p);
            return security::absolutize_output(input, &out);
        }
        if let Some(dir) = &req.output_dir {
            let dir = PathBuf::from(dir);
            if !dir.exists() {
                std::fs::create_dir_all(&dir).map_err(|e| {
                    format!("cannot create output directory {}: {e}", dir.display())
                })?;
            }
            let stem = input
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "output".to_string());
            let out = dir.join(format!("{stem}.{}", req.to_format));
            return security::absolutize_output(input, &out);
        }
        let out = security::default_output_path(input, &req.to_format, None);
        security::absolutize_output(input, &out)
    }

    /// Submit a chunk job. Returns the created `Job` (or a failed one on
    /// validation error, mirroring [`JobManager::submit_convert`]).
    pub fn submit_chunk(&self, req: ChunkRequest) -> Result<Job, String> {
        let mut req = req;
        req.input_path = abs_input_str(&req.input_path);
        if let Some(out) = &req.output_path {
            req.output_path = Some(abs_output_str(&req.input_path, out));
        }
        let input = PathBuf::from(&req.input_path);
        let mut job = Job::new(
            new_job_id(),
            "chunk",
            req.input_path.clone(),
            guess_format_from_extension(&input),
            now_iso(),
        );
        let request_json = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_string());

        let fail = |job: &mut Job, message: String| -> Result<Job, String> {
            job.status = "failed".to_string();
            job.finished_at = Some(now_iso());
            job.error = Some(message.clone());
            append_log(job, &format!("error: {message}"));
            let _ = self.db.insert_job(job, &request_json);
            Ok(job.clone())
        };

        if let Err(e) = security::validate_input_path(&input) {
            return fail(&mut job, e);
        }
        let output = match &req.output_path {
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
        let output = match security::absolutize_output(&input, &output) {
            Ok(p) => p,
            Err(e) => return fail(&mut job, e),
        };
        job.output_path = Some(output.display().to_string());

        self.db.insert_job(&job, &request_json)?;
        self.register_cancel_flag(&job.id);
        self.enqueue(
            JobMessage::Chunk {
                job_id: job.id.clone(),
                req,
            },
            job,
        )
    }

    /// Submit a merge job (pure-Rust merge of Markdown documents).
    /// Mirrors [`JobManager::submit_convert`]: validation failures become
    /// a failed job, not a thrown error.
    pub fn submit_merge(&self, req: MergeRequest) -> Result<Job, String> {
        let mut req = req;
        req.input_paths = req.input_paths.iter().map(|p| abs_input_str(p)).collect();
        if let Some(first) = req.input_paths.first().cloned() {
            req.output_path = abs_output_str(&first, &req.output_path);
        }
        let mut job = Job::new(
            new_job_id(),
            "merge",
            req.input_paths.first().cloned().unwrap_or_default(),
            "markdown".to_string(),
            now_iso(),
        );
        job.output_path = Some(req.output_path.clone());
        let request_json = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_string());

        let fail = |job: &mut Job, message: String| -> Result<Job, String> {
            job.status = "failed".to_string();
            job.finished_at = Some(now_iso());
            job.error = Some(message.clone());
            append_log(job, &format!("error: {message}"));
            let _ = self.db.insert_job(job, &request_json);
            Ok(job.clone())
        };

        if req.input_paths.is_empty() {
            return fail(
                &mut job,
                "merge needs at least one input document".to_string(),
            );
        }
        for p in &req.input_paths {
            if let Err(e) = security::validate_input_path(Path::new(p)) {
                return fail(&mut job, e);
            }
        }
        let output = PathBuf::from(&req.output_path);
        let first = PathBuf::from(&req.input_paths[0]);
        if let Err(e) = security::validate_output_path(&first, &output) {
            return fail(&mut job, e);
        }
        for p in &req.input_paths[1..] {
            if Path::new(p) == output.as_path() {
                return fail(
                    &mut job,
                    "output path must not be the same file as an input".to_string(),
                );
            }
        }

        self.db.insert_job(&job, &request_json)?;
        self.register_cancel_flag(&job.id);
        self.enqueue(
            JobMessage::Merge {
                job_id: job.id.clone(),
                req,
            },
            job,
        )
    }

    /// Submit a mail-merge job (item 9; engine `merge`: one output
    /// document per data row). The UI always dry-run previews first;
    /// this is the writing run. Validation failures become a failed
    /// job, mirroring [`JobManager::submit_convert`]. The stored
    /// request is the prepared one (absolute paths), so retry runs
    /// exactly what was submitted.
    pub fn submit_mail_merge(&self, req: MailMergeRequest) -> Result<Job, String> {
        // Prepare without creating the output folder yet: a rejected
        // request must not leave an empty folder behind.
        let prepared = crate::mail_merge::prepare_mail_merge_request(&req, false);
        let stored = prepared.clone().unwrap_or_else(|_| req.clone());
        let mut job = Job::new(
            new_job_id(),
            "mail_merge",
            stored.template_path.clone(),
            stored
                .from_format
                .clone()
                .unwrap_or_else(|| guess_format_from_extension(Path::new(&stored.template_path))),
            now_iso(),
        );
        job.output_path = Some(stored.output_dir.clone());
        job.to_format = Some(stored.to_format.clone());
        let request_json = serde_json::to_string(&stored).unwrap_or_else(|_| "{}".to_string());
        if let Err(e) = prepared {
            job.status = "failed".to_string();
            job.finished_at = Some(now_iso());
            job.error = Some(e.clone());
            append_log(&mut job, &format!("error: {e}"));
            let _ = self.db.insert_job(&job, &request_json);
            return Ok(job);
        }
        self.db.insert_job(&job, &request_json)?;
        self.register_cancel_flag(&job.id);
        self.enqueue(
            JobMessage::MailMerge {
                job_id: job.id.clone(),
                req: Box::new(stored),
            },
            job,
        )
    }

    /// Submit a split job (pure-Rust split by heading level).
    pub fn submit_split(&self, req: SplitRequest) -> Result<Job, String> {
        let mut req = req;
        req.input_path = abs_input_str(&req.input_path);
        req.output_dir = abs_dir_str(&req.output_dir, true);
        let mut job = Job::new(
            new_job_id(),
            "split",
            req.input_path.clone(),
            "markdown".to_string(),
            now_iso(),
        );
        job.output_path = Some(req.output_dir.clone());
        let request_json = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_string());

        let fail = |job: &mut Job, message: String| -> Result<Job, String> {
            job.status = "failed".to_string();
            job.finished_at = Some(now_iso());
            job.error = Some(message.clone());
            append_log(job, &format!("error: {message}"));
            let _ = self.db.insert_job(job, &request_json);
            Ok(job.clone())
        };

        if let Err(e) = security::validate_input_path(Path::new(&req.input_path)) {
            return fail(&mut job, e);
        }
        if req.level == 0 || req.level > 6 {
            return fail(
                &mut job,
                format!("split level must be 1–6, got {}", req.level),
            );
        }
        let dir = PathBuf::from(&req.output_dir);
        if let Err(e) = std::fs::create_dir_all(&dir)
            .map_err(|e| format!("cannot create output directory {}: {e}", dir.display()))
        {
            return fail(&mut job, e);
        }

        self.db.insert_job(&job, &request_json)?;
        self.register_cancel_flag(&job.id);
        self.enqueue(
            JobMessage::Split {
                job_id: job.id.clone(),
                req,
            },
            job,
        )
    }

    /// Submit a batch build job (`weavon build` over explicit inputs).
    pub fn submit_build(&self, req: BuildRequest) -> Result<Job, String> {
        let mut req = req;
        req.inputs = req.inputs.iter().map(|p| abs_input_str(p)).collect();
        req.output_dir = abs_dir_str(&req.output_dir, true);
        let mut job = Job::new(
            new_job_id(),
            "build",
            req.inputs.first().cloned().unwrap_or_default(),
            "markdown".to_string(),
            now_iso(),
        );
        job.output_path = Some(req.output_dir.clone());
        let request_json = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_string());

        let fail = |job: &mut Job, message: String| -> Result<Job, String> {
            job.status = "failed".to_string();
            job.finished_at = Some(now_iso());
            job.error = Some(message.clone());
            append_log(job, &format!("error: {message}"));
            let _ = self.db.insert_job(job, &request_json);
            Ok(job.clone())
        };

        if req.inputs.is_empty() {
            return fail(&mut job, "build needs at least one input".to_string());
        }
        for p in &req.inputs {
            if let Err(e) = security::validate_input_path(Path::new(p)) {
                return fail(&mut job, e);
            }
        }
        let dir = PathBuf::from(&req.output_dir);
        if let Err(e) = std::fs::create_dir_all(&dir)
            .map_err(|e| format!("cannot create output directory {}: {e}", dir.display()))
        {
            return fail(&mut job, e);
        }

        self.db.insert_job(&job, &request_json)?;
        self.register_cancel_flag(&job.id);
        self.enqueue(
            JobMessage::Build {
                job_id: job.id.clone(),
                req,
            },
            job,
        )
    }

    /// Submit a project build job (item 10): book multi-target,
    /// profile batch, or plain batch. Validation + trust
    /// verification run here AND again in the worker (the config
    /// could change between queueing and spawning; the grant binds
    /// to exact bytes).
    pub fn submit_project_build(&self, req: ProjectBuildRequest) -> Result<Job, String> {
        let prepared = crate::project::prepare_project_build(&self.db, &req);
        let stored = prepared
            .as_ref()
            .map(|p| p.req.clone())
            .unwrap_or_else(|_| req.clone());
        let mut job = Job::new(
            new_job_id(),
            "project_build",
            stored.project_dir.clone(),
            "markdown".to_string(),
            now_iso(),
        );
        job.output_path = Some(stored.output_dir.clone());
        job.to_format = Some(match stored.mode.as_str() {
            "book" => stored.targets.join(","),
            _ => stored.to_format.clone().unwrap_or_else(|| "html".into()),
        });
        let request_json = serde_json::to_string(&stored).unwrap_or_else(|_| "{}".to_string());
        if let Err(e) = prepared {
            job.status = "failed".to_string();
            job.finished_at = Some(now_iso());
            job.error = Some(e.clone());
            append_log(&mut job, &format!("error: {e}"));
            let _ = self.db.insert_job(&job, &request_json);
            return Ok(job);
        }
        self.db.insert_job(&job, &request_json)?;
        self.register_cancel_flag(&job.id);
        self.enqueue(
            JobMessage::ProjectBuild {
                job_id: job.id.clone(),
                req: Box::new(stored),
            },
            job,
        )
    }

    /// Submit a saved workflow for execution. The job's `request_json`
    /// stores `{"workflow_id": ...}` so `retry_job` can resubmit it.
    pub fn submit_workflow(&self, workflow_id: &str, ai_consent: bool) -> Result<Job, String> {
        let mut job = Job::new(
            new_job_id(),
            "workflow",
            String::new(),
            "markdown".to_string(),
            now_iso(),
        );
        let request_json = serde_json::json!({ "workflow_id": workflow_id }).to_string();
        let fail = |job: &mut Job, message: String| -> Result<Job, String> {
            job.status = "failed".to_string();
            job.finished_at = Some(now_iso());
            job.error = Some(message.clone());
            append_log(job, &format!("error: {message}"));
            let _ = self.db.insert_job(job, &request_json);
            Ok(job.clone())
        };

        match self.db.get_workflow(workflow_id) {
            Ok(Some(def)) => {
                if def.steps.is_empty() {
                    return fail(&mut job, format!("workflow {workflow_id} has no steps"));
                }
                job.input_path = def.name.clone();
            }
            Ok(None) => {
                return fail(&mut job, format!("workflow not found: {workflow_id}"));
            }
            Err(e) => return fail(&mut job, e),
        }

        self.db.insert_job(&job, &request_json)?;
        self.register_cancel_flag(&job.id);
        self.enqueue(
            JobMessage::Workflow {
                job_id: job.id.clone(),
                workflow_id: workflow_id.to_string(),
                ai_consent,
            },
            job,
        )
    }

    /// Submit an OCR job (external Tesseract; fails honestly when no
    /// engine is present). The recognized text lands in `result_json`
    /// (`{"text": ...}`, capped).
    pub fn submit_ocr(&self, req: OcrRequest) -> Result<Job, String> {
        let mut req = req;
        req.image_path = abs_input_str(&req.image_path);
        let mut job = Job::new(
            new_job_id(),
            "ocr",
            req.image_path.clone(),
            "image".to_string(),
            now_iso(),
        );
        let request_json = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_string());
        let fail = |job: &mut Job, message: String| -> Result<Job, String> {
            job.status = "failed".to_string();
            job.finished_at = Some(now_iso());
            job.error = Some(message.clone());
            append_log(job, &format!("error: {message}"));
            let _ = self.db.insert_job(job, &request_json);
            Ok(job.clone())
        };
        if let Err(e) = security::validate_input_path(Path::new(&req.image_path)) {
            return fail(&mut job, e);
        }
        self.db.insert_job(&job, &request_json)?;
        self.register_cancel_flag(&job.id);
        self.enqueue(
            JobMessage::Ocr {
                job_id: job.id.clone(),
                req,
            },
            job,
        )
    }

    /// Submit a repo-packaging job (pure Rust; per-file progress in the
    /// job log, file lists in `result_json`).
    pub fn submit_package_repo(&self, req: PackageRepoRequest) -> Result<Job, String> {
        let mut req = req;
        req.dir_path = abs_dir_str(&req.dir_path, false);
        req.output_path = abs_output_str(&req.dir_path, &req.output_path);
        let mut job = Job::new(
            new_job_id(),
            "package_repo",
            req.dir_path.clone(),
            "markdown".to_string(),
            now_iso(),
        );
        job.output_path = Some(req.output_path.clone());
        let request_json = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_string());
        let fail = |job: &mut Job, message: String| -> Result<Job, String> {
            job.status = "failed".to_string();
            job.finished_at = Some(now_iso());
            job.error = Some(message.clone());
            append_log(job, &format!("error: {message}"));
            let _ = self.db.insert_job(job, &request_json);
            Ok(job.clone())
        };
        if !Path::new(&req.dir_path).is_dir() {
            return fail(
                &mut job,
                format!("repo directory does not exist: {}", req.dir_path),
            );
        }
        let output = PathBuf::from(&req.output_path);
        let first = PathBuf::from(&req.dir_path);
        if let Err(e) = security::validate_output_path(&first, &output) {
            return fail(&mut job, e);
        }
        self.db.insert_job(&job, &request_json)?;
        self.register_cancel_flag(&job.id);
        self.enqueue(
            JobMessage::PackageRepo {
                job_id: job.id.clone(),
                req,
            },
            job,
        )
    }

    /// Submit a publish export: resolves the target id to a format and
    /// reuses the conversion path (see `run_publish_export`).
    pub fn submit_publish_export(&self, req: PublishExportRequest) -> Result<Job, String> {
        let mut req = req;
        req.input_path = abs_input_str(&req.input_path);
        if let Some(out) = &req.output_path {
            req.output_path = Some(abs_output_str(&req.input_path, out));
        }
        let mut job = Job::new(
            new_job_id(),
            "publish_export",
            req.input_path.clone(),
            req.from_format.clone(),
            now_iso(),
        );
        let request_json = serde_json::to_string(&req).unwrap_or_else(|_| "{}".to_string());
        let fail = |job: &mut Job, message: String| -> Result<Job, String> {
            job.status = "failed".to_string();
            job.finished_at = Some(now_iso());
            job.error = Some(message.clone());
            append_log(job, &format!("error: {message}"));
            let _ = self.db.insert_job(job, &request_json);
            Ok(job.clone())
        };
        if let Err(e) = security::validate_input_path(Path::new(&req.input_path)) {
            return fail(&mut job, e);
        }
        let format = match crate::publish::target_format(&req.target_id) {
            Ok(f) => f.to_string(),
            Err(e) => return fail(&mut job, e),
        };
        job.to_format = Some(format.clone());
        let input = PathBuf::from(&req.input_path);
        let output = match &req.output_path {
            Some(p) => PathBuf::from(p),
            None => security::default_output_path(&input, &format, None),
        };
        let output = match security::validate_output_path(&input, &output) {
            Ok(p) => p,
            Err(e) => return fail(&mut job, e),
        };
        job.output_path = Some(output.display().to_string());
        self.db.insert_job(&job, &request_json)?;
        self.register_cancel_flag(&job.id);
        self.enqueue(
            JobMessage::PublishExport {
                job_id: job.id.clone(),
                req,
            },
            job,
        )
    }

    /// Request cancellation of a job. Returns `true` when the job existed
    /// and was still queued or running. A queued job is marked `cancelled`
    /// immediately; a running job's child process is killed by the worker.
    pub fn cancel_job(&self, id: &str) -> Result<bool, String> {
        let job = match self.db.get_job(id)? {
            Some(j) => j,
            None => return Ok(false),
        };
        if job.status != "queued" && job.status != "running" {
            return Ok(false);
        }
        if let Some(flag) = self
            .cancel_flags
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
        {
            flag.store(true, Ordering::Relaxed);
        }
        if job.status == "queued" {
            let mut job = job;
            job.status = "cancelled".to_string();
            job.finished_at = Some(now_iso());
            job.error = Some("cancelled by user".to_string());
            append_log(&mut job, "cancelled by user before start");
            self.db.update_job(&job)?;
        }
        Ok(true)
    }

    /// Retry a job as a new job with the same request. Returns the new job.
    pub fn retry_job(&self, id: &str) -> Result<Job, String> {
        let job = self
            .db
            .get_job(id)?
            .ok_or_else(|| format!("job not found: {id}"))?;
        let request_json = self
            .db
            .get_job_request_json(id)?
            .ok_or_else(|| format!("job not found: {id}"))?;
        match job.kind.as_str() {
            "convert" => {
                let req: ConvertRequest = serde_json::from_str(&request_json)
                    .map_err(|e| format!("stored convert request is corrupt: {e}"))?;
                self.submit_convert(req)
            }
            "chunk" => {
                let req: ChunkRequest = serde_json::from_str(&request_json)
                    .map_err(|e| format!("stored chunk request is corrupt: {e}"))?;
                self.submit_chunk(req)
            }
            "merge" => {
                let req: MergeRequest = serde_json::from_str(&request_json)
                    .map_err(|e| format!("stored merge request is corrupt: {e}"))?;
                self.submit_merge(req)
            }
            "mail_merge" => {
                let req: MailMergeRequest = serde_json::from_str(&request_json)
                    .map_err(|e| format!("stored mail merge request is corrupt: {e}"))?;
                self.submit_mail_merge(req)
            }
            "split" => {
                let req: SplitRequest = serde_json::from_str(&request_json)
                    .map_err(|e| format!("stored split request is corrupt: {e}"))?;
                self.submit_split(req)
            }
            "build" => {
                let req: BuildRequest = serde_json::from_str(&request_json)
                    .map_err(|e| format!("stored build request is corrupt: {e}"))?;
                self.submit_build(req)
            }
            "project_build" => {
                let req: ProjectBuildRequest = serde_json::from_str(&request_json)
                    .map_err(|e| format!("stored project build request is corrupt: {e}"))?;
                self.submit_project_build(req)
            }
            "workflow" => {
                let value: serde_json::Value = serde_json::from_str(&request_json)
                    .map_err(|e| format!("stored workflow request is corrupt: {e}"))?;
                let workflow_id = value
                    .get("workflow_id")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "stored workflow request has no workflow_id".to_string())?;
                self.submit_workflow(workflow_id, false) // retry: consent is per-run, never replayed
            }
            "ocr" => {
                let req: OcrRequest = serde_json::from_str(&request_json)
                    .map_err(|e| format!("stored ocr request is corrupt: {e}"))?;
                self.submit_ocr(req)
            }
            "package_repo" => {
                let req: PackageRepoRequest = serde_json::from_str(&request_json)
                    .map_err(|e| format!("stored package_repo request is corrupt: {e}"))?;
                self.submit_package_repo(req)
            }
            "publish_export" => {
                let req: PublishExportRequest = serde_json::from_str(&request_json)
                    .map_err(|e| format!("stored publish_export request is corrupt: {e}"))?;
                self.submit_publish_export(req)
            }
            other => Err(format!("cannot retry job of kind {other}")),
        }
    }
}

fn take_flag(
    flags: &Arc<Mutex<std::collections::HashMap<String, Arc<AtomicBool>>>>,
    job_id: &str,
) -> Arc<AtomicBool> {
    flags
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(job_id)
        .cloned()
        .unwrap_or_else(|| Arc::new(AtomicBool::new(false)))
}

fn drop_flag(flags: &Arc<Mutex<std::collections::HashMap<String, Arc<AtomicBool>>>>, job_id: &str) {
    flags
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(job_id);
}

fn worker_loop(
    engine: Engine,
    db: Arc<Database>,
    flags: Arc<Mutex<std::collections::HashMap<String, Arc<AtomicBool>>>>,
    rx: mpsc::Receiver<JobMessage>,
) {
    while let Ok(msg) = rx.recv() {
        // One panicking job must not kill the only worker thread
        // (CORE-6): catch, mark that job failed, keep serving.
        let job_id = msg.job_id().to_string();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            dispatch_job(&engine, &db, &flags, msg);
        }));
        if result.is_err() {
            if let Ok(Some(mut job)) = db.get_job(&job_id)
                && !matches!(job.status.as_str(), "succeeded" | "failed" | "cancelled")
            {
                job.status = "failed".to_string();
                job.finished_at = Some(now_iso());
                job.error = Some("internal error while running the job".to_string());
                append_log(&mut job, "error: internal error while running the job");
                let _ = db.update_job(&job);
            }
            drop_flag(&flags, &job_id);
        }
    }
}

impl JobMessage {
    fn job_id(&self) -> &str {
        match self {
            JobMessage::Convert { job_id, .. }
            | JobMessage::Chunk { job_id, .. }
            | JobMessage::Merge { job_id, .. }
            | JobMessage::MailMerge { job_id, .. }
            | JobMessage::Split { job_id, .. }
            | JobMessage::Build { job_id, .. }
            | JobMessage::ProjectBuild { job_id, .. }
            | JobMessage::Workflow { job_id, .. }
            | JobMessage::Ocr { job_id, .. }
            | JobMessage::PackageRepo { job_id, .. }
            | JobMessage::PublishExport { job_id, .. } => job_id,
        }
    }
}

fn dispatch_job(
    engine: &Engine,
    db: &Arc<Database>,
    flags: &Arc<Mutex<std::collections::HashMap<String, Arc<AtomicBool>>>>,
    msg: JobMessage,
) {
    match msg {
        JobMessage::Convert { job_id, req } => {
            let flag = take_flag(flags, &job_id);
            run_convert(engine, db, &job_id, &req, &flag);
            drop_flag(flags, &job_id);
        }
        JobMessage::Chunk { job_id, req } => {
            let flag = take_flag(flags, &job_id);
            run_chunk(engine, db, &job_id, &req, &flag);
            drop_flag(flags, &job_id);
        }
        JobMessage::Merge { job_id, req } => {
            run_merge(db, &job_id, &req);
            drop_flag(flags, &job_id);
        }
        JobMessage::MailMerge { job_id, req } => {
            let flag = take_flag(flags, &job_id);
            run_mail_merge_job(engine, db, &job_id, &req, &flag);
            drop_flag(flags, &job_id);
        }
        JobMessage::Split { job_id, req } => {
            run_split(db, &job_id, &req);
            drop_flag(flags, &job_id);
        }
        JobMessage::Build { job_id, req } => {
            let flag = take_flag(flags, &job_id);
            run_build(engine, db, &job_id, &req, &flag);
            drop_flag(flags, &job_id);
        }
        JobMessage::ProjectBuild { job_id, req } => {
            let flag = take_flag(flags, &job_id);
            run_project_build(engine, db, &job_id, &req, &flag);
            drop_flag(flags, &job_id);
        }
        JobMessage::Workflow {
            job_id,
            workflow_id,
            ai_consent,
        } => {
            let flag = take_flag(flags, &job_id);
            run_workflow_job(engine, db, &job_id, &workflow_id, &flag, ai_consent);
            drop_flag(flags, &job_id);
        }
        JobMessage::Ocr { job_id, req } => {
            run_ocr(db, &job_id, &req);
            drop_flag(flags, &job_id);
        }
        JobMessage::PackageRepo { job_id, req } => {
            run_package_repo(db, &job_id, &req);
            drop_flag(flags, &job_id);
        }
        JobMessage::PublishExport { job_id, req } => {
            let flag = take_flag(flags, &job_id);
            run_publish_export(engine, db, &job_id, &req, &flag);
            drop_flag(flags, &job_id);
        }
    }
}

fn load_job_or_skip(db: &Database, job_id: &str) -> Option<Job> {
    let job = db.get_job(job_id).ok()??;
    if job.status == "cancelled" {
        // Cancelled while queued; nothing to do.
        return None;
    }
    Some(job)
}

fn finish_job(db: &Database, job: &Job) {
    let _ = db.update_job(job);
}

fn run_convert(
    engine: &Engine,
    db: &Database,
    job_id: &str,
    req: &ConvertRequest,
    cancel: &AtomicBool,
) {
    let Some(mut job) = load_job_or_skip(db, job_id) else {
        return;
    };
    let output_path = match job.output_path.clone() {
        Some(p) => p,
        None => {
            job.status = "failed".to_string();
            job.finished_at = Some(now_iso());
            job.error = Some("job has no output path".to_string());
            finish_job(db, &job);
            return;
        }
    };

    job.status = "running".to_string();
    job.started_at = Some(now_iso());
    append_log(
        &mut job,
        &format!(
            "converting {} ({} → {})",
            req.input_path, req.from_format, req.to_format
        ),
    );
    let _ = db.update_job(&job);

    // Re-check external chart data at run time (item 14): submit
    // checked too, but the document may have changed since, and a
    // retried job re-enters here directly.
    if req.charts
        && !req.chart_external_sources
        && let Err(e) =
            crate::diagrams::check_file_chart_external_sources(Path::new(&req.input_path))
    {
        job.status = "failed".to_string();
        job.finished_at = Some(now_iso());
        job.error = Some(e.clone());
        append_log(&mut job, &format!("error: {e}"));
        finish_job(db, &job);
        return;
    }

    let argv = build_convert_argv(req, &output_path);

    if let Err(e) = security::validate_argv(&argv) {
        job.status = "failed".to_string();
        job.finished_at = Some(now_iso());
        job.error = Some(e.clone());
        append_log(&mut job, &format!("error: {e}"));
        finish_job(db, &job);
        return;
    }

    let outcome = spawn_and_wait(engine, &argv, cancel);
    match outcome {
        Err(e) => {
            job.status = "failed".to_string();
            job.finished_at = Some(now_iso());
            job.error = Some(e.clone());
            append_log(&mut job, &format!("error: {e}"));
            finish_job(db, &job);
        }
        Ok(out) => {
            append_log(&mut job, &out.stdout);
            // Loss report (C): split the --loss-report=json line out
            // of stderr so the log keeps only diagnostics/warnings;
            // the structured report lands in result_json as its own
            // warnings section. It never affects success/failure.
            let (loss_report, stderr_rest) = crate::audit::extract_loss_report(&out.stderr);
            // Structured engine diagnostics (item 14): W_DIAGRAM_*
            // / W_CHART_* warnings ride here so the UI can show why
            // a block stayed a code block, not just log text.
            let diagnostics =
                crate::engine::parse_engine_diagnostics(stderr_rest.trim()).unwrap_or_default();
            let cleaned = crate::engine::ChildOutcome {
                stderr: stderr_rest,
                ..out
            };
            let out = &cleaned;
            append_log(&mut job, &out.stderr_for_log());
            if out.cancelled {
                job.status = "cancelled".to_string();
                job.finished_at = Some(now_iso());
                job.error = Some("cancelled by user".to_string());
                finish_job(db, &job);
                return;
            }
            job.exit_code = out.status.code();
            if !out.status.success() {
                job.status = "failed".to_string();
                job.finished_at = Some(now_iso());
                if loss_report.is_some() || !diagnostics.is_empty() {
                    job.result_json = Some(
                        serde_json::json!({
                            "loss_report": loss_report,
                            "diagnostics": diagnostics,
                        })
                        .to_string(),
                    );
                }
                let detail = out.error_detail();
                job.error = Some(format!(
                    "engine exited with {}: {}",
                    out.status,
                    if detail.is_empty() {
                        "no error output".to_string()
                    } else {
                        detail
                    }
                ));
                finish_job(db, &job);
                return;
            }
            // Upstream #603 guard: LaTeX output from a data: URI
            // image + hard break gets a bare `\\` line; rewrite it
            // to the Pandoc `\strut \\` shape (see latex_guard).
            if crate::latex_guard::guard_latex_output(
                Path::new(&req.input_path),
                Path::new(&output_path),
                &req.to_format,
            ) {
                append_log(
                    &mut job,
                    "applied the upstream #603 LaTeX line-break guard (\\strut)",
                );
            }
            match std::fs::metadata(&output_path) {
                Ok(meta) => {
                    job.status = "succeeded".to_string();
                    job.finished_at = Some(now_iso());
                    job.result_json = Some(
                        serde_json::json!({
                            "output_path": output_path,
                            "output_bytes": meta.len(),
                            "truncated_stdout": out.truncated_stdout,
                            "truncated_stderr": out.truncated_stderr,
                            "loss_report": loss_report,
                            "diagnostics": diagnostics,
                        })
                        .to_string(),
                    );
                    append_log(
                        &mut job,
                        &format!("done: {} ({} bytes)", output_path, meta.len()),
                    );
                    let _ = db.record_recent(&req.input_path, Some(&req.from_format));
                }
                Err(e) => {
                    job.status = "failed".to_string();
                    job.finished_at = Some(now_iso());
                    job.error = Some(format!(
                        "engine exited 0 but output file is missing: {output_path} ({e})"
                    ));
                }
            }
            finish_job(db, &job);
        }
    }
}

/// Conversion argv: the shared builder in [`crate::argv`].
use convert_argv as build_convert_argv;

fn run_chunk(
    engine: &Engine,
    db: &Database,
    job_id: &str,
    req: &ChunkRequest,
    cancel: &AtomicBool,
) {
    let Some(mut job) = load_job_or_skip(db, job_id) else {
        return;
    };
    let output_path = match job.output_path.clone() {
        Some(p) => p,
        None => {
            job.status = "failed".to_string();
            job.finished_at = Some(now_iso());
            job.error = Some("job has no output path".to_string());
            finish_job(db, &job);
            return;
        }
    };

    job.status = "running".to_string();
    job.started_at = Some(now_iso());
    append_log(
        &mut job,
        &format!(
            "chunking {} (max-tokens {}, overlap {})",
            req.input_path, req.max_tokens, req.overlap
        ),
    );
    let _ = db.update_job(&job);

    let argv = chunk_argv(&req.input_path, req.max_tokens, req.overlap, &output_path);

    if let Err(e) = security::validate_argv(&argv) {
        job.status = "failed".to_string();
        job.finished_at = Some(now_iso());
        job.error = Some(e.clone());
        append_log(&mut job, &format!("error: {e}"));
        finish_job(db, &job);
        return;
    }

    let outcome = spawn_and_wait(engine, &argv, cancel);
    match outcome {
        Err(e) => {
            job.status = "failed".to_string();
            job.finished_at = Some(now_iso());
            job.error = Some(e.clone());
            append_log(&mut job, &format!("error: {e}"));
            finish_job(db, &job);
        }
        Ok(out) => {
            append_log(&mut job, &out.stdout);
            append_log(&mut job, &out.stderr_for_log());
            if out.cancelled {
                job.status = "cancelled".to_string();
                job.finished_at = Some(now_iso());
                job.error = Some("cancelled by user".to_string());
                finish_job(db, &job);
                return;
            }
            job.exit_code = out.status.code();
            if !out.status.success() {
                job.status = "failed".to_string();
                job.finished_at = Some(now_iso());
                let detail = out.error_detail();
                job.error = Some(format!(
                    "engine exited with {}: {}",
                    out.status,
                    if detail.is_empty() {
                        "no error output".to_string()
                    } else {
                        detail
                    }
                ));
                finish_job(db, &job);
                return;
            }
            match count_chunks(Path::new(&output_path)) {
                Ok((chunk_count, total_tokens)) => {
                    job.status = "succeeded".to_string();
                    job.finished_at = Some(now_iso());
                    job.result_json = Some(
                        serde_json::json!({
                            "output_path": output_path,
                            "chunk_count": chunk_count,
                            "total_tokens": total_tokens,
                            "truncated_stdout": out.truncated_stdout,
                            "truncated_stderr": out.truncated_stderr,
                        })
                        .to_string(),
                    );
                    append_log(
                        &mut job,
                        &format!("done: {chunk_count} chunks, {total_tokens} tokens"),
                    );
                    let _ = db.record_recent(&req.input_path, None);
                }
                Err(e) => {
                    job.status = "failed".to_string();
                    job.finished_at = Some(now_iso());
                    job.error = Some(format!("chunk output could not be read: {e}"));
                }
            }
            finish_job(db, &job);
        }
    }
}

/// Spawn the engine with argv and wait, honouring the cancel flag and the
/// job timeout. The child is killed on timeout or cancellation.
pub(crate) fn spawn_and_wait(
    engine: &Engine,
    argv: &[String],
    cancel: &AtomicBool,
) -> Result<crate::engine::ChildOutcome, String> {
    // Engine::command is the spawn gate: allowlist validation +
    // hardening flags + explicit working directory, always.
    let mut cmd = engine.command(argv)?;
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("failed to start engine: {e}"))?;
    wait_child(&mut child, JOB_TIMEOUT, Some(cancel))
}

/// [`spawn_and_wait`] with the child cwd pinned (trusted project
/// builds: relative chapters resolve beside the granted file).
pub(crate) fn spawn_and_wait_in_dir(
    engine: &Engine,
    argv: &[String],
    dir: &Path,
    cancel: &AtomicBool,
) -> Result<crate::engine::ChildOutcome, String> {
    let mut cmd = engine.command_in_dir(argv, dir)?;
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("failed to start engine: {e}"))?;
    wait_child(&mut child, JOB_TIMEOUT, Some(cancel))
}

/// Merge worker (pure Rust): read the inputs, join them with the
/// separator, write the output. Cancellation is checked between reads;
/// the merge itself is fast and synchronous.
fn run_merge(db: &Database, job_id: &str, req: &MergeRequest) {
    let Some(mut job) = load_job_or_skip(db, job_id) else {
        return;
    };
    job.status = "running".to_string();
    job.started_at = Some(now_iso());
    append_log(
        &mut job,
        &format!("merging {} documents", req.input_paths.len()),
    );
    let _ = db.update_job(&job);

    let result: Result<(u64, String), String> = (|| {
        let mut docs = Vec::new();
        for p in &req.input_paths {
            let path = PathBuf::from(p);
            security::validate_input_path(&path)?;
            docs.push(
                std::fs::read_to_string(&path)
                    .map_err(|e| format!("cannot read {}: {e}", path.display()))?,
            );
        }
        let merged = merge_documents(&docs, &req.separator);
        let output = PathBuf::from(&req.output_path);
        let _hash = write_document(&output, &merged)?;
        let bytes = std::fs::metadata(&output)
            .map(|m| m.len())
            .unwrap_or(merged.len() as u64);
        Ok((bytes, req.output_path.clone()))
    })();

    match result {
        Ok((bytes, output_path)) => {
            job.status = "succeeded".to_string();
            job.finished_at = Some(now_iso());
            job.result_json = Some(
                serde_json::json!({
                    "output_path": output_path,
                    "output_bytes": bytes,
                    "inputs": req.input_paths.len(),
                })
                .to_string(),
            );
            append_log(&mut job, &format!("done: {output_path} ({bytes} bytes)"));
        }
        Err(e) => {
            job.status = "failed".to_string();
            job.finished_at = Some(now_iso());
            job.error = Some(e.clone());
            append_log(&mut job, &format!("error: {e}"));
        }
    }
    finish_job(db, &job);
}

/// Mail-merge worker (item 9): engine `merge` writing one document
/// per data row. The engine's JSON report lands in `result_json`
/// (the `MailMergeResult` shape) on success AND on partial failure
/// (exit 1: some rows rendered, some failed — the job is `failed`
/// so History never claims a clean run, but the report and the
/// written files are real and shown).
fn run_mail_merge_job(
    engine: &Engine,
    db: &Database,
    job_id: &str,
    req: &MailMergeRequest,
    cancel: &AtomicBool,
) {
    let Some(mut job) = load_job_or_skip(db, job_id) else {
        return;
    };
    job.status = "running".to_string();
    job.started_at = Some(now_iso());
    append_log(
        &mut job,
        &format!(
            "mail merge: {} + {} → {} ({})",
            req.template_path, req.data_path, req.output_dir, req.to_format
        ),
    );
    let _ = db.update_job(&job);

    match crate::mail_merge::run_mail_merge(engine, req, cancel) {
        Err(e) => {
            job.status = "failed".to_string();
            job.finished_at = Some(now_iso());
            job.error = Some(e.clone());
            append_log(&mut job, &format!("error: {e}"));
        }
        Ok(run) => {
            if !run.stderr.trim().is_empty() {
                append_log(&mut job, &run.stderr);
            }
            job.exit_code = run.exit_code;
            if run.cancelled {
                job.status = "cancelled".to_string();
                job.finished_at = Some(now_iso());
                job.error = Some("cancelled by user".to_string());
                if let Some(result) = &run.result {
                    job.result_json = serde_json::to_string(result).ok();
                }
                finish_job(db, &job);
                return;
            }
            match &run.result {
                Some(result) => {
                    job.result_json = serde_json::to_string(result).ok();
                    job.finished_at = Some(now_iso());
                    if result.failed == 0 && run.exit_code == Some(0) {
                        job.status = "succeeded".to_string();
                        append_log(
                            &mut job,
                            &format!(
                                "done: {} document(s) in {}",
                                result.rendered, result.output_dir
                            ),
                        );
                        let _ = db.record_recent(&req.template_path, req.from_format.as_deref());
                    } else {
                        job.status = "failed".to_string();
                        job.error = Some(format!(
                            "mail merge rendered {} of {} row(s); {} failed — see the report",
                            result.rendered, result.total, result.failed
                        ));
                        append_log(
                            &mut job,
                            &format!(
                                "partial: {} rendered, {} failed of {}",
                                result.rendered, result.failed, result.total
                            ),
                        );
                    }
                }
                None => {
                    job.status = "failed".to_string();
                    job.finished_at = Some(now_iso());
                    let detail = run.stderr.trim();
                    job.error = Some(format!(
                        "mail merge failed (exit {}): {}",
                        run.exit_code
                            .map(|c| c.to_string())
                            .unwrap_or_else(|| "unknown".to_string()),
                        if detail.is_empty() {
                            "no error output"
                        } else {
                            detail
                        }
                    ));
                }
            }
        }
    }
    finish_job(db, &job);
}

/// Split worker (pure Rust): split by heading level, one file per part.
/// Part filenames are the slugified heading + `.md`, falling back to
/// `part-N`; duplicates get a `-2`, `-3` suffix.
fn run_split(db: &Database, job_id: &str, req: &SplitRequest) {
    let Some(mut job) = load_job_or_skip(db, job_id) else {
        return;
    };
    job.status = "running".to_string();
    job.started_at = Some(now_iso());
    append_log(
        &mut job,
        &format!(
            "splitting {} at heading level {}",
            req.input_path, req.level
        ),
    );
    let _ = db.update_job(&job);

    let result: Result<Vec<String>, String> = (|| {
        let input = PathBuf::from(&req.input_path);
        security::validate_input_path(&input)?;
        let text = std::fs::read_to_string(&input)
            .map_err(|e| format!("cannot read {}: {e}", input.display()))?;
        let parts = split_by_heading(&text, req.level);
        let dir = PathBuf::from(&req.output_dir);
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("cannot create output directory {}: {e}", dir.display()))?;
        let mut used_names: Vec<String> = Vec::new();
        let mut paths = Vec::new();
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
            paths.push(out_path.display().to_string());
        }
        Ok(paths)
    })();

    match result {
        Ok(paths) => {
            let count = paths.len();
            job.status = "succeeded".to_string();
            job.finished_at = Some(now_iso());
            job.result_json = Some(
                serde_json::json!({
                    "output_dir": req.output_dir,
                    "parts": paths,
                })
                .to_string(),
            );
            append_log(
                &mut job,
                &format!("done: {count} part(s) in {}", req.output_dir),
            );
        }
        Err(e) => {
            job.status = "failed".to_string();
            job.finished_at = Some(now_iso());
            job.error = Some(e.clone());
            append_log(&mut job, &format!("error: {e}"));
        }
    }
    finish_job(db, &job);
}

/// Build worker: `weavon build INPUTS... --output-dir DIR [-t TARGET]`.
/// NEVER a trust form.
fn run_build(
    engine: &Engine,
    db: &Database,
    job_id: &str,
    req: &BuildRequest,
    cancel: &AtomicBool,
) {
    let Some(mut job) = load_job_or_skip(db, job_id) else {
        return;
    };
    job.status = "running".to_string();
    job.started_at = Some(now_iso());
    append_log(
        &mut job,
        &format!(
            "building {} input(s) into {}",
            req.inputs.len(),
            req.output_dir
        ),
    );
    let _ = db.update_job(&job);

    let outcome = ops::run_build_op(engine, req, cancel);
    match outcome {
        Err(e) => {
            job.status = "failed".to_string();
            job.finished_at = Some(now_iso());
            job.error = Some(e.clone());
            append_log(&mut job, &format!("error: {e}"));
            finish_job(db, &job);
        }
        Ok(out) => {
            append_log(&mut job, &out.stdout);
            append_log(&mut job, &out.stderr_for_log());
            if out.cancelled {
                job.status = "cancelled".to_string();
                job.finished_at = Some(now_iso());
                job.error = Some("cancelled by user".to_string());
                finish_job(db, &job);
                return;
            }
            job.exit_code = out.status.code();
            if !out.status.success() {
                job.status = "failed".to_string();
                job.finished_at = Some(now_iso());
                let detail = out.error_detail();
                job.error = Some(format!(
                    "engine exited with {}: {}",
                    out.status,
                    if detail.is_empty() {
                        "no error output".to_string()
                    } else {
                        detail
                    }
                ));
                finish_job(db, &job);
                return;
            }
            job.status = "succeeded".to_string();
            job.finished_at = Some(now_iso());
            job.result_json = Some(
                serde_json::json!({
                    "output_dir": req.output_dir,
                    "truncated_stdout": out.truncated_stdout,
                    "truncated_stderr": out.truncated_stderr,
                })
                .to_string(),
            );
            append_log(&mut job, &format!("done: {}", req.output_dir));
            finish_job(db, &job);
        }
    }
}

/// Project-build worker (item 10). Re-prepares (and therefore
/// re-verifies trust against the config's current bytes) at spawn
/// time, pins the child cwd to the project, and stores the parsed
/// engine JSON summary + output listing in `result_json`.
fn run_project_build(
    engine: &Engine,
    db: &Database,
    job_id: &str,
    req: &ProjectBuildRequest,
    cancel: &AtomicBool,
) {
    let Some(mut job) = load_job_or_skip(db, job_id) else {
        return;
    };
    job.status = "running".to_string();
    job.started_at = Some(now_iso());
    append_log(
        &mut job,
        &format!(
            "project build ({}) in {} -> {}",
            req.mode, req.project_dir, req.output_dir
        ),
    );
    let _ = db.update_job(&job);

    let prepared = match crate::project::prepare_project_build(db, req) {
        Ok(prepared) => prepared,
        Err(e) => {
            job.status = "failed".to_string();
            job.finished_at = Some(now_iso());
            job.error = Some(e.clone());
            append_log(&mut job, &format!("error: {e}"));
            finish_job(db, &job);
            return;
        }
    };
    let outcome = spawn_and_wait_in_dir(engine, &prepared.argv, &prepared.cwd, cancel);
    match outcome {
        Err(e) => {
            job.status = "failed".to_string();
            job.finished_at = Some(now_iso());
            job.error = Some(e.clone());
            append_log(&mut job, &format!("error: {e}"));
            finish_job(db, &job);
        }
        Ok(out) => {
            append_log(&mut job, &out.stdout);
            append_log(&mut job, &out.stderr_for_log());
            if out.cancelled {
                job.status = "cancelled".to_string();
                job.finished_at = Some(now_iso());
                job.error = Some("cancelled by user".to_string());
                finish_job(db, &job);
                return;
            }
            job.exit_code = out.status.code();
            // The JSON summary is stored even on partial failure
            // (keep-going): it is the honest per-target report.
            if let Some(mut summary) = crate::project::parse_build_summary(&out.stdout) {
                summary.output_dir = prepared.req.output_dir.clone();
                let (outputs, truncated) =
                    crate::project::list_outputs(Path::new(&prepared.req.output_dir));
                summary.outputs = outputs;
                summary.outputs_truncated = truncated;
                job.result_json = serde_json::to_string(&summary).ok();
            }
            if !out.status.success() {
                job.status = "failed".to_string();
                job.finished_at = Some(now_iso());
                let detail = out.error_detail();
                job.error = Some(format!(
                    "engine exited with {}: {}",
                    out.status,
                    if detail.is_empty() {
                        "no error output".to_string()
                    } else {
                        detail
                    }
                ));
                finish_job(db, &job);
                return;
            }
            job.status = "succeeded".to_string();
            job.finished_at = Some(now_iso());
            if job.result_json.is_none() {
                job.result_json = Some(
                    serde_json::json!({
                        "output_dir": prepared.req.output_dir,
                        "truncated_stdout": out.truncated_stdout,
                        "truncated_stderr": out.truncated_stderr,
                    })
                    .to_string(),
                );
            }
            append_log(&mut job, &format!("done: {}", prepared.req.output_dir));
            finish_job(db, &job);
        }
    }
}

/// Workflow worker: run the saved steps sequentially. The job's
/// `result_json` is a JSON ARRAY of step results (frontend contract);
/// the job fails when any step fails, and is cancelled when the user
/// cancels mid-run.
fn run_workflow_job(
    engine: &Engine,
    db: &Database,
    job_id: &str,
    workflow_id: &str,
    cancel: &AtomicBool,
    ai_consent: bool,
) {
    let Some(mut job) = load_job_or_skip(db, job_id) else {
        return;
    };
    let def = match db.get_workflow(workflow_id) {
        Ok(Some(def)) => def,
        Ok(None) => {
            job.status = "failed".to_string();
            job.finished_at = Some(now_iso());
            job.error = Some(format!("workflow not found: {workflow_id}"));
            finish_job(db, &job);
            return;
        }
        Err(e) => {
            job.status = "failed".to_string();
            job.finished_at = Some(now_iso());
            job.error = Some(e);
            finish_job(db, &job);
            return;
        }
    };
    job.status = "running".to_string();
    job.started_at = Some(now_iso());
    append_log(
        &mut job,
        &format!(
            "running workflow {} ({} step(s))",
            def.name,
            def.steps.len()
        ),
    );
    let _ = db.update_job(&job);

    // This app's own binary is the fixed scanned-PDF OCR helper.
    let helper_exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("weavon-gui"));
    if ai_consent {
        append_log(
            &mut job,
            "AI network consent granted for this run only (not stored)",
        );
    }
    let (results, first_error) =
        run_workflow_steps(engine, db, &def, cancel, ai_consent, &helper_exe);
    if results
        .iter()
        .any(|r| r.truncated_stdout || r.truncated_stderr)
    {
        append_log(
            &mut job,
            "warning: engine output was truncated at 8 MiB in at least one step; the full output is not shown",
        );
    }
    job.result_json = Some(serde_json::to_string(&results).unwrap_or_else(|_| "[]".to_string()));
    if cancel.load(Ordering::Relaxed) {
        job.status = "cancelled".to_string();
        job.finished_at = Some(now_iso());
        job.error = Some("cancelled by user".to_string());
    } else if let Some(err) = first_error {
        job.status = "failed".to_string();
        job.finished_at = Some(now_iso());
        job.error = Some(err.clone());
        append_log(&mut job, &format!("error: {err}"));
    } else {
        job.status = "succeeded".to_string();
        job.finished_at = Some(now_iso());
        append_log(&mut job, &format!("done: {} step(s)", results.len()));
    }
    finish_job(db, &job);
}

/// OCR worker: run the external engine, store recognized text in
/// `result_json` (capped at 128 KiB; the log notes truncation).
fn run_ocr(db: &Database, job_id: &str, req: &OcrRequest) {
    let Some(mut job) = load_job_or_skip(db, job_id) else {
        return;
    };
    job.status = "running".to_string();
    job.started_at = Some(now_iso());
    append_log(
        &mut job,
        &format!("running OCR on {} (lang {})", req.image_path, req.language),
    );
    let _ = db.update_job(&job);
    match crate::ocr::ocr_image_text(req) {
        Ok(text) => {
            let chars = text.chars().count();
            let capped: String = text.chars().take(128 * 1024).collect();
            let truncated = capped.chars().count() < chars;
            job.status = "succeeded".to_string();
            job.finished_at = Some(now_iso());
            job.result_json = Some(
                serde_json::json!({
                    "text": capped,
                    "chars": chars,
                    "truncated": truncated,
                })
                .to_string(),
            );
            append_log(
                &mut job,
                &format!(
                    "done: {chars} chars recognized{}",
                    if truncated {
                        " (truncated to 128 KiB in result)"
                    } else {
                        ""
                    }
                ),
            );
        }
        Err(e) => {
            job.status = "failed".to_string();
            job.finished_at = Some(now_iso());
            job.error = Some(e.clone());
            append_log(&mut job, &format!("error: {e}"));
        }
    }
    finish_job(db, &job);
}

/// Repo-packaging worker: build the Markdown document, logging each
/// included file (persisted every 25 files so progress is visible).
fn run_package_repo(db: &Database, job_id: &str, req: &PackageRepoRequest) {
    let Some(mut job) = load_job_or_skip(db, job_id) else {
        return;
    };
    job.status = "running".to_string();
    job.started_at = Some(now_iso());
    append_log(&mut job, &format!("packaging repo {} ", req.dir_path));
    let _ = db.update_job(&job);
    let db_ref = db;
    let mut seen = 0usize;
    let result = crate::repo_doc::package_repo_to_markdown(req, &mut |rel: &str| {
        seen += 1;
        append_log(&mut job, &format!("including {rel}"));
        if seen.is_multiple_of(25) {
            let _ = db_ref.update_job(&job);
        }
    });
    match result {
        Ok((markdown, included, skipped)) => {
            let output = PathBuf::from(&req.output_path);
            match write_document(&output, &markdown) {
                Ok(_) => {
                    job.status = "succeeded".to_string();
                    job.finished_at = Some(now_iso());
                    job.result_json = Some(
                        serde_json::json!({
                            "output_path": req.output_path,
                            "files": included,
                            "skipped": skipped,
                        })
                        .to_string(),
                    );
                    append_log(
                        &mut job,
                        &format!(
                            "done: {} file(s), {} skipped",
                            included.len(),
                            skipped.len()
                        ),
                    );
                }
                Err(e) => {
                    job.status = "failed".to_string();
                    job.finished_at = Some(now_iso());
                    job.error = Some(e.clone());
                    append_log(&mut job, &format!("error: {e}"));
                }
            }
        }
        Err(e) => {
            job.status = "failed".to_string();
            job.finished_at = Some(now_iso());
            job.error = Some(e.clone());
            append_log(&mut job, &format!("error: {e}"));
        }
    }
    finish_job(db, &job);
}

/// Publish-export worker: resolve the target to a format and delegate
/// to the conversion worker, so publishing uses the exact same engine
/// invocation as `submit_convert`.
fn run_publish_export(
    engine: &Engine,
    db: &Database,
    job_id: &str,
    req: &PublishExportRequest,
    cancel: &AtomicBool,
) {
    let Some(job) = load_job_or_skip(db, job_id) else {
        return;
    };
    let format = match crate::publish::target_format(&req.target_id) {
        Ok(f) => f.to_string(),
        Err(e) => {
            let mut job = job;
            job.status = "failed".to_string();
            job.finished_at = Some(now_iso());
            job.error = Some(e.clone());
            append_log(&mut job, &format!("error: {e}"));
            finish_job(db, &job);
            return;
        }
    };
    let output_path = job.output_path.clone().unwrap_or_default();
    let convert_req = ConvertRequest {
        input_path: req.input_path.clone(),
        from_format: req.from_format.clone(),
        to_format: format,
        output_path: Some(output_path),
        output_dir: None,
        overwrite: true,
        pdf_engine: None,
        standalone: true,
        toc: false,
        pdf_watermark: None,
        pdf_page_numbers: None,
        fail_if_warnings: false,
        ..Default::default()
    };
    run_convert(engine, db, job_id, &convert_req, cancel);
}

/// Count JSONL chunks in `path` and sum their `token_estimate` fields.
/// Lines that are not valid chunk JSON are skipped (tolerant parsing).
pub fn count_chunks(path: &Path) -> Result<(u64, u64), String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read chunk output {}: {e}", path.display()))?;
    let mut count = 0u64;
    let mut tokens = 0u64;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(line) {
            count += 1;
            if let Some(t) = v.get("token_estimate").and_then(|t| t.as_u64()) {
                tokens += t;
            }
        }
    }
    Ok((count, tokens))
}

/// Synchronous (non-job) engine operations used by the Tauri commands.
/// These run on the calling thread; keep them for quick operations only.
pub mod ops {
    use super::*;
    use crate::engine::QUICK_TIMEOUT;
    use crate::models::{
        DiffResult, FormatPreviewResult, InspectCounts, InspectResult, LintDiagnostic, LintResult,
        OutlineEntry,
    };
    use std::io::Write;

    /// Run `weavon diff A B -t FORMAT --stats --exit-code` with the
    /// default options (word-level on). Phase-D options live in
    /// [`crate::deep_tools::run_diff_request`]; differing documents
    /// are a result (`differs: true`), never an error.
    pub fn run_diff(
        engine: &Engine,
        a: &Path,
        b: &Path,
        format: &str,
    ) -> Result<DiffResult, String> {
        let format = if format.is_empty() {
            "criticmarkup".to_string()
        } else {
            format.to_string()
        };
        crate::deep_tools::run_diff_request(
            engine,
            &crate::models::DiffRequest {
                a_path: a.display().to_string(),
                b_path: b.display().to_string(),
                format,
                word_level: None,
                author: None,
                date: None,
                output_path: None,
            },
        )
    }

    /// Counts from the engine `--stats` line.
    #[derive(Debug, Default, PartialEq, Eq)]
    pub struct DiffStats {
        pub unchanged: u32,
        pub added: u32,
        pub removed: u32,
        pub modified: u32,
        pub words_added: u32,
        pub words_removed: u32,
    }

    /// Parse `Blocks: 6 unchanged, 1 added, 0 removed, 0 modified.
    /// Words: 3 added, 0 removed.` from stderr.
    pub fn parse_diff_stats(stderr: &str) -> Option<DiffStats> {
        for line in stderr.lines() {
            let line = line.trim();
            let Some(rest) = line.strip_prefix("Blocks:") else {
                continue;
            };
            let (blocks, words) = match rest.split_once("Words:") {
                Some((b, w)) => (b, Some(w)),
                None => (rest, None),
            };
            let mut stats = DiffStats::default();
            let mut seen_added = false;
            let mut seen_removed = false;
            for part in blocks.split(',') {
                let mut it = part.trim().trim_end_matches('.').split_whitespace();
                if let (Some(n), Some(word)) = (it.next(), it.next())
                    && let Ok(n) = n.parse::<u32>()
                {
                    match word {
                        "unchanged" => stats.unchanged = n,
                        "added" => {
                            stats.added = n;
                            seen_added = true;
                        }
                        "removed" => {
                            stats.removed = n;
                            seen_removed = true;
                        }
                        "modified" => stats.modified = n,
                        _ => {}
                    }
                }
            }
            if let Some(words) = words {
                for part in words.split(',') {
                    let mut it = part.trim().trim_end_matches('.').split_whitespace();
                    if let (Some(n), Some(word)) = (it.next(), it.next())
                        && let Ok(n) = n.parse::<u32>()
                    {
                        match word {
                            "added" => stats.words_added = n,
                            "removed" => stats.words_removed = n,
                            _ => {}
                        }
                    }
                }
            }
            if seen_added && seen_removed {
                return Some(stats);
            }
        }
        None
    }

    /// Count CriticMarkup insertion / deletion markers in diff output.
    pub fn count_critic_markup(output: &str) -> (u32, u32) {
        (
            output.matches("{++").count() as u32,
            output.matches("{--").count() as u32,
        )
    }

    /// Run `weavon lint PATH --diagnostics=json` with default
    /// options. Note: lint exits 1 when findings reach the fail-on
    /// level (default: warning), so exit code 1 with valid JSON is a
    /// *successful* lint, not an engine failure. Options (disable
    /// rules / fail-on / SARIF) live in [`crate::deep_tools`].
    pub fn lint_document(engine: &Engine, path: &Path) -> Result<LintResult, String> {
        crate::deep_tools::lint_document_with_options(
            engine,
            path,
            &crate::models::LintOptions::default(),
        )
    }

    /// Parse `weavon lint --diagnostics=json` output (full span +
    /// help via the EngineDiagnostic DTO). Unknown shapes yield
    /// `None` (caller falls back to raw text).
    pub fn parse_lint_json(stdout: &str) -> Option<Vec<LintDiagnostic>> {
        crate::deep_tools::parse_lint_diagnostics(stdout)
    }

    /// Run `weavon inspect PATH --json` and parse format + headings.
    /// Falls back to the human-readable output when `--json` parsing fails.
    pub fn inspect_document(engine: &Engine, path: &Path) -> Result<InspectResult, String> {
        let path = security::absolutize_input(path)?;
        let argv: Vec<String> = vec![
            "inspect".to_string(),
            path.display().to_string(),
            "--json".to_string(),
        ];
        let out = engine.run(&argv, QUICK_TIMEOUT)?;
        if !out.status.success() {
            return Err(format!(
                "inspect failed (exit {}): {}",
                out.status,
                out.error_detail()
            ));
        }
        out.ensure_stdout_complete("inspect")?;
        let mut result =
            parse_inspect_json(&out.stdout).unwrap_or_else(|| parse_inspect_human(&out.stdout));
        result.raw = out.stdout;
        result.truncated_stdout = out.truncated_stdout;
        result.truncated_stderr = out.truncated_stderr;
        Ok(result)
    }

    /// Parse `weavon inspect --json`. Real shape (v0.3.0, verified):
    /// `{"format":"markdown","mode":"native","config":null,
    ///   "extensions":[…],"metadata":["author","title"],
    ///   "counts":{"blocks":5,"inlines":75,"headings":1,"tables":0,
    ///             "code_blocks":1,"images":2,"links":6},
    ///   "outline":[{"level":1,"title":"…"}],"sniffed":null}`.
    /// `raw` is filled in by the caller.
    pub fn parse_inspect_json(stdout: &str) -> Option<InspectResult> {
        let value: serde_json::Value = serde_json::from_str(stdout.trim()).ok()?;
        let str_field = |k: &str| value.get(k).and_then(|v| v.as_str()).map(str::to_string);
        let str_list = |k: &str| -> Vec<String> {
            value
                .get(k)
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default()
        };
        let mut outline = Vec::new();
        if let Some(items) = value.get("outline").and_then(|v| v.as_array()) {
            for item in items {
                if let Some(title) = item.get("title").and_then(|v| v.as_str()) {
                    outline.push(OutlineEntry {
                        level: item.get("level").and_then(|v| v.as_u64()).unwrap_or(1) as u32,
                        title: title.to_string(),
                    });
                }
            }
        }
        let counts = value.get("counts").map(|c| {
            let n = |k: &str| c.get(k).and_then(|v| v.as_u64()).unwrap_or(0);
            InspectCounts {
                blocks: n("blocks"),
                inlines: n("inlines"),
                headings: n("headings"),
                tables: n("tables"),
                code_blocks: n("code_blocks"),
                images: n("images"),
                links: n("links"),
            }
        });
        Some(InspectResult {
            raw: String::new(),
            format: str_field("format"),
            headings: outline.iter().map(|o| o.title.clone()).collect(),
            mode: str_field("mode"),
            config: str_field("config"),
            extensions: str_list("extensions"),
            metadata_keys: str_list("metadata"),
            counts,
            outline,
            truncated_stdout: false,
            truncated_stderr: false,
        })
    }

    /// Fallback parser for human-readable `inspect` output:
    /// `format:`/`mode:`/`metadata:`/`counts:` lines and the outline.
    pub fn parse_inspect_human(stdout: &str) -> InspectResult {
        let mut result = InspectResult {
            raw: String::new(),
            format: None,
            headings: Vec::new(),
            mode: None,
            config: None,
            extensions: Vec::new(),
            metadata_keys: Vec::new(),
            counts: None,
            outline: Vec::new(),
            truncated_stdout: false,
            truncated_stderr: false,
        };
        let mut in_outline = false;
        for line in stdout.lines() {
            if let Some(rest) = line.strip_prefix("format:") {
                result.format = Some(rest.trim().to_string());
            } else if let Some(rest) = line.strip_prefix("mode:") {
                result.mode = Some(rest.trim().to_string());
            } else if let Some(rest) = line.strip_prefix("metadata:") {
                result.metadata_keys = rest
                    .split(',')
                    .map(|k| k.trim().to_string())
                    .filter(|k| !k.is_empty())
                    .collect();
            } else if line.trim() == "outline:" {
                in_outline = true;
            } else if in_outline {
                let trimmed = line.trim_start();
                if let Some(rest) = trimmed.strip_prefix('#') {
                    let level = 1 + rest.chars().take_while(|c| *c == '#').count() as u32;
                    let title = rest.trim_start_matches('#').trim();
                    if !title.is_empty() {
                        result.headings.push(title.to_string());
                        result.outline.push(OutlineEntry {
                            level,
                            title: title.to_string(),
                        });
                    }
                } else if !trimmed.is_empty() {
                    break;
                }
            }
        }
        result
    }

    /// Run `weavon fmt PATH` (default options) plus `fmt --check`
    /// for the needs-format pill. Neither run writes. Options live
    /// in [`crate::deep_tools::format_preview_with_options`].
    pub fn format_preview(engine: &Engine, path: &Path) -> Result<FormatPreviewResult, String> {
        crate::deep_tools::format_preview_with_options(
            engine,
            path,
            &crate::models::FormatOptions::default(),
        )
    }

    /// Convert a document to standalone HTML via the engine into a temp
    /// file, read it back, and delete the temp file. Never serves `file://`.
    /// Diagrams/charts (item 14) render to generated SVG inside the
    /// HTML for the sandboxed iframe; external chart data is never
    /// consented in a preview, so such chart blocks refuse here.
    pub fn render_preview_html(
        engine: &Engine,
        input: &Path,
        from_format: &str,
        diagrams: bool,
        charts: bool,
    ) -> Result<crate::models::PreviewResult, String> {
        security::validate_format_token(from_format)?;
        crate::diagrams::validate_options(from_format, diagrams, charts, false)?;
        let input = security::absolutize_input(input)?;
        if charts {
            crate::diagrams::check_file_chart_external_sources(&input)?;
        }
        let dir = std::env::temp_dir().join(format!("weavon-gui-preview-{}", std::process::id()));
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("cannot create preview temp dir: {e}"))?;
        let out_path = dir.join(format!("preview-{}.html", new_job_id()));
        let argv = render_argv(
            &input.display().to_string(),
            from_format,
            &out_path.display().to_string(),
            diagrams,
            charts,
        );
        let result = (|| -> Result<crate::models::PreviewResult, String> {
            let out = engine.run(&argv, QUICK_TIMEOUT)?;
            if !out.status.success() {
                return Err(format!(
                    "preview conversion failed (exit {}): {}",
                    out.status,
                    out.error_detail()
                ));
            }
            let html = std::fs::read_to_string(&out_path)
                .map_err(|e| format!("cannot read preview output {}: {e}", out_path.display()))?;
            let diagnostics =
                crate::engine::parse_engine_diagnostics(out.stderr.trim()).unwrap_or_default();
            Ok(crate::models::PreviewResult { html, diagnostics })
        })();
        let _ = std::fs::remove_file(&out_path);
        let _ = std::fs::remove_dir(&dir);
        result
    }

    /// Write text to a file (used by tests for fixtures).
    #[allow(dead_code)]
    pub fn write_fixture(path: &Path, content: &str) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut f = std::fs::File::create(path)?;
        f.write_all(content.as_bytes())
    }

    // -- Phase 2 ops --------------------------------------------------------

    /// Merge several Markdown documents (pure Rust) and write the result.
    /// Returns `(output_path, output_bytes)`.
    pub fn merge_documents_op(req: &crate::models::MergeRequest) -> Result<(String, u64), String> {
        if req.input_paths.is_empty() {
            return Err("merge needs at least one input document".to_string());
        }
        let mut docs = Vec::new();
        for p in &req.input_paths {
            let path = PathBuf::from(p);
            security::validate_input_path(&path)?;
            docs.push(
                std::fs::read_to_string(&path)
                    .map_err(|e| format!("cannot read {}: {e}", path.display()))?,
            );
        }
        let merged = crate::markdown::merge_documents(&docs, &req.separator);
        let output = PathBuf::from(&req.output_path);
        let first = PathBuf::from(&req.input_paths[0]);
        security::validate_output_path(&first, &output)?;
        crate::documents::write_document(&output, &merged)?;
        let bytes = std::fs::metadata(&output)
            .map(|m| m.len())
            .unwrap_or(merged.len() as u64);
        Ok((req.output_path.clone(), bytes))
    }

    /// Split a document by heading level (pure Rust) into `output_dir`.
    /// Returns the list of written part paths.
    pub fn split_document_op(req: &crate::models::SplitRequest) -> Result<Vec<String>, String> {
        if req.level == 0 || req.level > 6 {
            return Err(format!("split level must be 1–6, got {}", req.level));
        }
        let input = PathBuf::from(&req.input_path);
        security::validate_input_path(&input)?;
        let text = std::fs::read_to_string(&input)
            .map_err(|e| format!("cannot read {}: {e}", input.display()))?;
        let parts = crate::markdown::split_by_heading(&text, req.level);
        let dir = PathBuf::from(&req.output_dir);
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("cannot create output directory {}: {e}", dir.display()))?;
        let mut used_names: Vec<String> = Vec::new();
        let mut paths = Vec::new();
        for (i, (title, content)) in parts.iter().enumerate() {
            let slug = crate::markdown::slugify(title);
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
            crate::documents::write_document(&out_path, content)?;
            paths.push(out_path.display().to_string());
        }
        Ok(paths)
    }

    /// Run `weavon build INPUTS... --output-dir DIR [-t TARGET]` and
    /// return the raw child outcome. NEVER a trust form.
    pub fn run_build_op(
        engine: &Engine,
        req: &crate::models::BuildRequest,
        cancel: &AtomicBool,
    ) -> Result<crate::engine::ChildOutcome, String> {
        if req.inputs.is_empty() {
            return Err("build needs at least one input".to_string());
        }
        let mut inputs: Vec<String> = Vec::new();
        for input in &req.inputs {
            inputs.push(
                security::absolutize_input(Path::new(input))?
                    .display()
                    .to_string(),
            );
        }
        let dir = security::absolutize_dir(Path::new(&req.output_dir), true)?;
        let argv = build_argv(&inputs, &dir.display().to_string(), req.target.as_deref());
        spawn_and_wait(engine, &argv, cancel)
    }

    /// Scaffold a built-in engine template (thin wrapper over
    /// [`crate::templates::scaffold_template`]).
    pub fn scaffold_template_op(
        engine: &Engine,
        name: &str,
        dir: &Path,
    ) -> Result<crate::models::ScaffoldResult, String> {
        crate::templates::scaffold_template(engine, name, dir)
    }

    /// Render Markdown text to standalone HTML (thin wrapper over
    /// [`crate::documents::render_markdown_text`]).
    pub fn render_markdown_text_op(
        engine: &Engine,
        text: &str,
        from_format: &str,
        diagrams: bool,
        charts: bool,
    ) -> Result<crate::models::PreviewResult, String> {
        crate::documents::render_markdown_text(engine, text, from_format, diagrams, charts)
    }

    /// Default job timeout for tests that want a shorter one.
    #[allow(dead_code)]
    pub fn short_timeout() -> Duration {
        Duration::from_secs(5)
    }
}

#[cfg(test)]
mod tests {
    use super::ops::*;
    use super::*;

    const LINT_JSON: &str = r#"[{"code":"W001","severity":"warning","message":"heading level skips from H1 to H3: \"Skipped heading\"","location":{"file":"dirty.md","start_line":3,"start_col":5,"end_line":3,"end_col":20},"secondary":[],"help":"use H2 here","suggestion":null},{"code":"W006","severity":"warning","message":"the image target pic.png is not a file (pic.png)","location":{"file":"dirty.md","start_line":7,"start_col":10,"end_line":7,"end_col":17},"secondary":[],"help":"fix the path","suggestion":null}]"#;

    #[test]
    fn append_log_truncates_multibyte_text_without_panicking() {
        // CORE-6: Arabic log over the cap; the byte cut lands
        // inside a 2-byte character for most lengths.
        for extra in 0..4 {
            let mut job = Job::new(
                "job-test".to_string(),
                "convert",
                "/tmp/in.md".to_string(),
                "markdown".to_string(),
                now_iso(),
            );
            let text = "ع".repeat(MAX_JOB_LOG_CHARS / 2 + 100 + extra);
            append_log(&mut job, &text);
            assert!(job.log.starts_with("…(truncated)"), "extra={extra}");
            assert!(job.log.len() <= MAX_JOB_LOG_CHARS + 32);
        }
    }

    #[test]
    fn lint_json_parses_captured_real_output() {
        let diags = parse_lint_json(LINT_JSON).unwrap();
        assert_eq!(diags.len(), 2);
        assert_eq!(diags[0].rule, "W001");
        assert_eq!(diags[0].line, Some(3));
        assert_eq!(diags[0].severity, "warning");
        assert!(diags[0].message.contains("H1 to H3"));
        assert_eq!(diags[1].rule, "W006");
        assert_eq!(diags[1].line, Some(7));
    }

    #[test]
    fn lint_json_empty_array_is_clean() {
        assert_eq!(parse_lint_json("[]").unwrap().len(), 0);
    }

    #[test]
    fn lint_json_garbage_returns_none() {
        assert!(parse_lint_json("not json").is_none());
    }

    #[test]
    fn diff_stats_parse_captured_real_stderr() {
        let stderr =
            "Blocks: 6 unchanged, 1 added, 0 removed, 0 modified. Words: 3 added, 0 removed.\n";
        assert_eq!(
            parse_diff_stats(stderr),
            Some(DiffStats {
                unchanged: 6,
                added: 1,
                removed: 0,
                modified: 0,
                words_added: 3,
                words_removed: 0,
            })
        );
        assert_eq!(parse_diff_stats("no stats here"), None);
    }

    #[test]
    fn critic_markup_counting() {
        assert_eq!(
            count_critic_markup("a {++added++} b {--gone--} c {++more++}"),
            (2, 1)
        );
    }

    #[test]
    fn inspect_json_parses_captured_real_output() {
        let json = r#"{"format":"markdown","mode":"native","config":null,"extensions":["pipe_tables"],"metadata":["title"],"outline":[{"level":1,"title":"Title One"},{"level":2,"title":"Section A"},{"level":2,"title":"Section B"}],"counts":{"blocks":6,"inlines":20,"headings":3,"tables":1,"code_blocks":0,"images":2,"links":4}}"#;
        let r = parse_inspect_json(json).unwrap();
        assert_eq!(r.format.as_deref(), Some("markdown"));
        assert_eq!(r.mode.as_deref(), Some("native"));
        assert_eq!(r.headings, vec!["Title One", "Section A", "Section B"]);
        assert_eq!(r.outline[1].level, 2);
        assert_eq!(r.extensions, vec!["pipe_tables"]);
        assert_eq!(r.metadata_keys, vec!["title"]);
        let counts = r.counts.unwrap();
        assert_eq!((counts.blocks, counts.images, counts.links), (6, 2, 4));
    }

    #[test]
    fn inspect_human_fallback_parses() {
        let human = "format: markdown\nmode: native\ncounts: blocks 6\noutline:\n  # Title One\n    ## Section A\n    ## Section B\n";
        let r = parse_inspect_human(human);
        assert_eq!(r.format.as_deref(), Some("markdown"));
        assert_eq!(r.mode.as_deref(), Some("native"));
        assert_eq!(r.headings, vec!["Title One", "Section A", "Section B"]);
        assert_eq!(r.outline[2].level, 2);
    }

    #[test]
    fn job_state_transitions_in_memory() {
        // State machine sanity: a job moves queued -> running -> succeeded
        // and the DB round-trips each state.
        let db = Arc::new(Database::open_in_memory().unwrap());
        let mut job = Job::new(
            "job-t1".to_string(),
            "convert",
            "/tmp/in.md".to_string(),
            "markdown".to_string(),
            now_iso(),
        );
        db.insert_job(&job, "{}").unwrap();
        job.status = "running".to_string();
        job.started_at = Some(now_iso());
        db.update_job(&job).unwrap();
        job.status = "succeeded".to_string();
        job.finished_at = Some(now_iso());
        job.result_json = Some("{\"output_path\": \"/tmp/out.html\"}".to_string());
        db.update_job(&job).unwrap();
        let back = db.get_job("job-t1").unwrap().unwrap();
        assert_eq!(back.status, "succeeded");
        assert!(back.started_at.is_some());
        assert!(back.finished_at.is_some());
    }

    #[test]
    fn count_chunks_sums_token_estimates() {
        let dir = std::env::temp_dir().join("weavon-gui-chunk-test");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("c.jsonl");
        std::fs::write(
            &path,
            "{\"index\":0,\"token_estimate\":17}\n{\"index\":1,\"token_estimate\":9}\nnot json\n\n{\"index\":2,\"token_estimate\":11}\n",
        )
        .unwrap();
        assert_eq!(count_chunks(&path).unwrap(), (3, 37));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn convert_argv_watermark_implies_embedded_pdf() {
        let req = ConvertRequest {
            input_path: "in.md".to_string(),
            from_format: "markdown".to_string(),
            to_format: "pdf".to_string(),
            output_path: Some("out.pdf".to_string()),
            output_dir: None,
            overwrite: true,
            pdf_engine: None,
            standalone: false,
            toc: false,
            pdf_watermark: Some("  DRAFT  ".to_string()),
            pdf_page_numbers: None,
            fail_if_warnings: false,
            ..Default::default()
        };
        let argv = build_convert_argv(&req, "out.pdf");
        assert!(
            argv.contains(&"--pdf-engine=embedded".to_string()),
            "{argv:?}"
        );
        assert!(
            argv.contains(&"--pdf-watermark=DRAFT".to_string()),
            "{argv:?}"
        );
        assert!(security::validate_argv(&argv).is_ok());
        // Without a watermark neither flag appears.
        let plain = ConvertRequest {
            pdf_watermark: None,
            ..req
        };
        let argv = build_convert_argv(&plain, "out.pdf");
        assert!(!argv.iter().any(|a| a.starts_with("--pdf-")), "{argv:?}");
    }

    #[test]
    fn convert_argv_page_numbers_imply_embedded_and_combine_with_watermark() {
        let req = ConvertRequest {
            input_path: "in.md".to_string(),
            from_format: "markdown".to_string(),
            to_format: "pdf".to_string(),
            output_path: Some("out.pdf".to_string()),
            output_dir: None,
            overwrite: true,
            pdf_engine: None,
            standalone: false,
            toc: false,
            pdf_watermark: Some("DRAFT".to_string()),
            pdf_page_numbers: Some(crate::models::PageNumbers {
                style: "page".to_string(),
                start: 5,
            }),
            fail_if_warnings: true,
            ..Default::default()
        };
        let argv = build_convert_argv(&req, "out.pdf");
        assert!(
            argv.contains(&"--pdf-engine=embedded".to_string()),
            "{argv:?}"
        );
        assert!(
            argv.contains(&"--pdf-watermark=DRAFT".to_string()),
            "{argv:?}"
        );
        assert!(argv.contains(&"--pdf-bates=Page 5".to_string()), "{argv:?}");
        assert!(argv.contains(&"--fail-if-warnings".to_string()), "{argv:?}");
        assert!(security::validate_argv(&argv).is_ok());
    }

    #[test]
    fn guess_format_known_extensions() {
        assert_eq!(guess_format_from_extension(Path::new("a.md")), "markdown");
        assert_eq!(guess_format_from_extension(Path::new("a.docx")), "docx");
        assert_eq!(guess_format_from_extension(Path::new("a.xyz")), "auto");
    }
}
