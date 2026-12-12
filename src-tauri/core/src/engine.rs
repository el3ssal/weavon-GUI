//! Engine resolution and subprocess execution.
//!
//! The bundled Weavon binary is always invoked through `std::process::Command`
//! with an argv array — never through a shell, so no shell metacharacter
//! handling is ever needed. [`Engine::command`] is the single spawn gate:
//! it validates argv against the allowlist in [`crate::security`], appends
//! the hardening flags for the command category ([`crate::argv::hardened`],
//! matrix verified live against v0.3.0), and sets an explicit working
//! directory. No caller can bypass it — `run` and the job worker both go
//! through it.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Pinned engine version (see `documentation/ENGINE_PIN.md`). The adapter refuses to
/// advertise an engine whose `--version` does not start with this.
pub const PINNED_VERSION: &str = "0.3.0";

/// Maximum bytes captured per output stream. Anything beyond is dropped and
/// the result is marked truncated, so a runaway engine cannot exhaust memory.
pub const MAX_CAPTURE_BYTES: usize = 8 * 1024 * 1024;

/// Default timeout for quick engine queries (version, lists, doctor, help).
pub const QUICK_TIMEOUT: Duration = Duration::from_secs(60);

/// Default timeout for a conversion / chunk job.
pub const JOB_TIMEOUT: Duration = Duration::from_secs(300);

/// Outcome of waiting on a child process.
#[derive(Debug)]
pub struct ChildOutcome {
    pub status: ExitStatus,
    pub stdout: String,
    pub stderr: String,
    pub truncated_stdout: bool,
    pub truncated_stderr: bool,
    /// True when the wait ended because `cancel` was set (child was killed).
    pub cancelled: bool,
}

impl ChildOutcome {
    /// Explicit failure when stdout was truncated: a parser consuming a
    /// cut-off stream would otherwise fail with a misleading message (or
    /// worse, succeed on partial data).
    pub fn ensure_stdout_complete(&self, what: &str) -> Result<(), String> {
        if self.truncated_stdout {
            return Err(format!(
                "{what}: engine output exceeded the {} MiB capture limit and was truncated; refusing to parse partial output",
                MAX_CAPTURE_BYTES / (1024 * 1024)
            ));
        }
        Ok(())
    }

    /// Human-readable stderr for logs: diagnostics JSON (convert/build,
    /// `--diagnostics=json`) is rendered as `severity[CODE]: message`
    /// lines, an empty diagnostics array becomes empty, anything else is
    /// passed through trimmed. Truncation is always called out.
    pub fn stderr_for_log(&self) -> String {
        let mut text = format_engine_stderr(&self.stderr);
        if self.truncated_stderr {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&format!(
                "warning: engine error output was truncated at {} MiB; the full output is not shown",
                MAX_CAPTURE_BYTES / (1024 * 1024)
            ));
        }
        if self.truncated_stdout {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&format!(
                "warning: engine output was truncated at {} MiB; the full output is not shown",
                MAX_CAPTURE_BYTES / (1024 * 1024)
            ));
        }
        text
    }

    /// Short error detail (last lines of the rendered stderr), with the
    /// truncation warning included when stderr was cut off.
    pub fn error_detail(&self) -> String {
        last_lines(&self.stderr_for_log(), 5)
    }
}

/// Last `n` lines of `text`, trimmed. Shared error-detail helper.
pub fn last_lines(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(n);
    lines[start..].join("\n").trim().to_string()
}

/// Parse the engine's `--diagnostics=json` array into structured
/// DTOs (the deferred A1 diagnostics DTO, phase D). One schema for
/// lint stdout and convert/build stderr, verified live v0.3.0:
/// `[{"code":"W001","severity":"warning","message":"…",
/// "location":{"file":"a.md","start_line":3,"start_col":1,
/// "end_line":3,"end_col":18}|null,"secondary":[],"help":"…"|null,
/// "suggestion":null}]`. Returns `None` for anything that is not
/// exactly that shape (every entry needs string `code`+`message`),
/// so callers keep the raw text as fallback instead of inventing
/// structure. An empty array is `Some(vec![])` (clean).
pub fn parse_engine_diagnostics(text: &str) -> Option<Vec<crate::models::EngineDiagnostic>> {
    use crate::models::{DiagnosticSpan, EngineDiagnostic};
    let value: serde_json::Value = serde_json::from_str(text.trim()).ok()?;
    let items = value.as_array()?;
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let code = item.get("code").and_then(|v| v.as_str())?.to_string();
        let message = item.get("message").and_then(|v| v.as_str())?.to_string();
        let severity = item
            .get("severity")
            .and_then(|v| v.as_str())
            .unwrap_or("error")
            .to_string();
        let span = item.get("location").and_then(|l| {
            if l.is_null() {
                return None;
            }
            let n = |k: &str| l.get(k).and_then(|v| v.as_u64()).map(|v| v as u32);
            Some(DiagnosticSpan {
                file: l.get("file").and_then(|v| v.as_str()).map(str::to_string),
                start_line: n("start_line"),
                start_col: n("start_col"),
                end_line: n("end_line"),
                end_col: n("end_col"),
            })
        });
        let opt_str = |k: &str| item.get(k).and_then(|v| v.as_str()).map(str::to_string);
        out.push(EngineDiagnostic {
            code,
            severity,
            message,
            span,
            help: opt_str("help"),
            suggestion: opt_str("suggestion"),
        });
    }
    Some(out)
}

/// Render engine stderr for humans. With `--diagnostics=json` the engine
/// writes a JSON array to stderr (verified v0.3.0: `[]` on clean success,
/// `[{"code":"W_PDF_IMAGE_FALLBACK","severity":"warning","message":"…",
/// "location":null,…}]` on warnings/errors). Render each entry as
/// `severity[CODE]: message (file:line:col)`; non-diagnostics stderr is
/// returned trimmed, unchanged (the raw fallback).
pub fn format_engine_stderr(stderr: &str) -> String {
    let trimmed = stderr.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let Some(diagnostics) = parse_engine_diagnostics(trimmed) else {
        return trimmed.to_string();
    };
    diagnostics
        .iter()
        .map(|d| {
            let location = d.span.as_ref().and_then(|s| {
                let file = s.file.as_deref()?;
                let line = s.start_line?;
                Some(format!(" ({file}:{line}:{})", s.start_col.unwrap_or(0)))
            });
            format!(
                "{}[{}]: {}{}",
                d.severity,
                d.code,
                d.message,
                location.unwrap_or_default()
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Target triple of the current host, e.g. `x86_64-unknown-linux-gnu`.
/// Returns `None` for host combinations we have no vendored binary for.
pub fn host_triple() -> Option<String> {
    use std::env::consts::{ARCH, OS};
    let triple = match (OS, ARCH) {
        ("linux", "x86_64") => "x86_64-unknown-linux-gnu",
        ("linux", "aarch64") => "aarch64-unknown-linux-gnu",
        ("windows", "x86_64") => "x86_64-pc-windows-msvc",
        ("windows", "aarch64") => "aarch64-pc-windows-msvc",
        ("macos", "x86_64") => "x86_64-apple-darwin",
        ("macos", "aarch64") => "aarch64-apple-darwin",
        _ => return None,
    };
    Some(triple.to_string())
}

/// Sidecar name after Tauri strips the target-triple suffix:
/// `weavon.exe` on Windows, `weavon` elsewhere. This is the layout
/// both the NSIS/MSI install and the portable zip actually ship.
fn plain_sidecar_file_name() -> &'static str {
    if cfg!(windows) {
        "weavon.exe"
    } else {
        "weavon"
    }
}

fn sidecar_file_name(triple: &str) -> String {
    if cfg!(windows) {
        format!("weavon-{triple}.exe")
    } else {
        format!("weavon-{triple}")
    }
}

/// Resolve the engine binary, in this order:
/// 1. `WEAVON_GUI_ENGINE_PATH` env var (explicit override, dev only).
/// 2. Next to the current executable: `weavon[.exe]` (the name Tauri
///    gives the sidecar once installed / in the portable zip — the
///    target-triple suffix is stripped), `binaries/weavon-<triple>[.exe]`,
///    and `weavon-<triple>[.exe]` without the `binaries/` prefix.
/// 3. Resource dir `binaries/weavon-<triple>[.exe]` (Tauri resource layout).
/// 4. `<manifest-dir>/binaries/weavon-<triple>` (dev checkout; the core
///    crate's manifest dir is `src-tauri/core`, so this is `src-tauri/binaries`).
/// 5. `weavon` on `PATH` (last resort; version-checked by the caller).
///
/// The returned path is verified to exist and be a file. The version check
/// itself happens in [`Engine::version`] / [`Engine::status`].
pub fn resolve_engine() -> Result<PathBuf, String> {
    // 1. Explicit override.
    if let Ok(p) = std::env::var("WEAVON_GUI_ENGINE_PATH") {
        let p = PathBuf::from(p.trim());
        if !p.as_os_str().is_empty() {
            return check_candidate(p, "WEAVON_GUI_ENGINE_PATH");
        }
    }

    let triple = host_triple();
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Some(triple) = triple.as_deref() {
        let file = sidecar_file_name(triple);
        // 2. Next to the current executable.
        if let Ok(exe) = std::env::current_exe()
            && let Some(dir) = exe.parent()
        {
            candidates.push(dir.join(plain_sidecar_file_name()));
            candidates.push(dir.join("binaries").join(&file));
            candidates.push(dir.join(&file));
        }
        // 3. Resource dir: <exe-dir>/resources/binaries/... (Tauri layout).
        if let Ok(exe) = std::env::current_exe()
            && let Some(dir) = exe.parent()
        {
            candidates.push(dir.join("resources").join("binaries").join(&file));
        }
        // 4. Dev checkout: src-tauri/binaries/ relative to this crate.
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        candidates.push(manifest_dir.join("..").join("binaries").join(&file));
    }

    for candidate in candidates {
        if candidate.is_file() {
            return Ok(candidate);
        }
    }

    // 5. `weavon` on PATH.
    if let Some(found) = which_weavon() {
        return Ok(found);
    }

    Err(
        "Weavon engine not found: set WEAVON_GUI_ENGINE_PATH, place the \
         bundled binary next to the app, or install weavon 0.3.0 on PATH"
            .to_string(),
    )
}

fn check_candidate(path: PathBuf, source: &str) -> Result<PathBuf, String> {
    if path.is_file() {
        Ok(path)
    } else {
        Err(format!(
            "engine path from {source} does not exist or is not a file: {}",
            path.display()
        ))
    }
}

fn which_weavon() -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(if cfg!(windows) {
            "weavon.exe"
        } else {
            "weavon"
        });
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Parse `weavon --version` output. Real output (v0.3.0):
/// ```text
/// weavon 0.3.0 (compatible with Pandoc 3.14)
/// Features: +server +lua
/// ...
/// ```
/// (v0.2.0 printed the version and the Pandoc-compat note on two lines;
/// the parser accepts both shapes.)
/// Returns `(version, features)`.
pub fn parse_version_output(output: &str) -> Result<(String, Vec<String>), String> {
    let mut version: Option<String> = None;
    let mut features: Vec<String> = Vec::new();
    for line in output.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("weavon ") {
            let v = rest.split_whitespace().next().unwrap_or("").to_string();
            if !v.is_empty() {
                version = Some(v);
            }
        } else if let Some(rest) = line.strip_prefix("Features:") {
            features = rest
                .split_whitespace()
                .map(|f| f.trim_start_matches('+').to_string())
                .filter(|f| !f.is_empty())
                .collect();
        }
    }
    match version {
        Some(v) => Ok((v, features)),
        None => Err(format!(
            "could not parse version from engine output: {output:?}"
        )),
    }
}

/// Per-spawn network policy. The Settings toggle
/// (`allow_engine_network`, default off) is the standing policy;
/// font operations override it per operation so a one-time download
/// consent never flips the standing policy, and offline font probes
/// stay offline even when the toggle is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkPolicy {
    /// Standing Settings policy (`--offline` + `WEAVON_OFFLINE=1`
    /// while the toggle is off).
    Inherit,
    /// Force offline for this spawn regardless of the toggle
    /// (font list probe, `--from` folder install).
    ForceOffline,
    /// Explicit per-operation user consent for the Arabic font
    /// download. Only valid for `setup`; rejected for any other
    /// command so it can never become a general network bypass.
    ConsentedDownload,
    /// Explicit per-operation user consent for a citation lockfile
    /// update (item 13). Only valid for a conversion argv carrying
    /// `--resolve-citations=update`; rejected for anything else so
    /// it can never become a general network bypass. The consent
    /// dialog lists every identifier and the service it goes to;
    /// the standing Settings policy is untouched.
    ConsentedCitationUpdate,
}

/// A resolved Weavon engine binary. Clones share the network policy
/// and the app data directory, so flipping the Settings toggle (or
/// resolving portable mode) reaches the live job worker and every
/// synchronous op holding a clone.
#[derive(Debug, Clone)]
pub struct Engine {
    path: PathBuf,
    allow_network: Arc<AtomicBool>,
    data_dir: Arc<Mutex<Option<PathBuf>>>,
}

impl Engine {
    /// Resolve the binary (see [`resolve_engine`]).
    pub fn resolve() -> Result<Self, String> {
        Ok(Self::from_path(resolve_engine()?))
    }

    /// Build an Engine around an already-known path (used by tests).
    /// Engine network access starts OFF (`--offline` where accepted).
    pub fn from_path(path: PathBuf) -> Self {
        Self {
            path,
            allow_network: Arc::new(AtomicBool::new(false)),
            data_dir: Arc::new(Mutex::new(None)),
        }
    }

    /// Point the engine at the resolved app data directory
    /// (installed app-data, or portable `<exe>/data`). Conversions
    /// and builds then receive `--data-dir=<dir>` so the engine
    /// finds font packs under `<dir>/fonts` — the same folder
    /// `setup --fonts … --dir <dir>/fonts` installs into. Without
    /// this the engine would look in its own default data folder
    /// and an installed Arabic font would silently not apply
    /// (verified v0.3.0). Relative paths are made absolute against
    /// the current directory once, here.
    pub fn set_data_dir(&self, dir: PathBuf) {
        let absolute = if dir.is_absolute() {
            dir
        } else {
            std::env::current_dir()
                .map(|cwd| cwd.join(&dir))
                .unwrap_or(dir)
        };
        *self.data_dir.lock().unwrap_or_else(|e| e.into_inner()) = Some(absolute);
    }

    pub fn data_dir(&self) -> Option<PathBuf> {
        self.data_dir
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// Allow/deny engine network access. Allowing only drops the
    /// `--offline` hardening flag where the command accepts it;
    /// `--allow-network` remains forbidden in the allowlist.
    pub fn set_allow_network(&self, allow: bool) {
        self.allow_network.store(allow, Ordering::Relaxed);
    }

    pub fn allow_network(&self) -> bool {
        self.allow_network.load(Ordering::Relaxed)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Build a `Command` for the engine — THE spawn gate. Validates argv
    /// against the allowlist, appends the category hardening flags
    /// (re-validated), and sets an explicit working directory: the first
    /// input file's folder, so relative resources referenced by the
    /// document (images, includes) resolve against the document — the
    /// engine resolves them from the process CWD (verified v0.3.0) — or
    /// the `--dir`/`--output-dir` target, or the system temp dir for
    /// informational probes. The inherited app CWD is never used.
    /// Callers pass absolute paths (see `security::absolutize_*`), so the
    /// working directory only affects resources inside documents.
    pub fn command(&self, args: &[String]) -> Result<Command, String> {
        self.command_with_policy(args, NetworkPolicy::Inherit)
    }

    /// [`Engine::command`] with the child working directory pinned
    /// to `dir` instead of the argv-derived default. Trusted
    /// project builds (item 10) pin it to the project folder so
    /// `--trust-config` discovery finds exactly the `weavon.yaml`
    /// the user granted trust for — never a parent folder's.
    pub fn command_in_dir(&self, args: &[String], dir: &Path) -> Result<Command, String> {
        self.command_with_policy_in_dir(args, NetworkPolicy::Inherit, Some(dir))
    }

    /// [`Engine::command`] with an explicit per-spawn network policy
    /// (see [`NetworkPolicy`]). The child environment is otherwise
    /// inherited unchanged — no secrets are added; the only variable
    /// touched is `WEAVON_OFFLINE`: set to `1` whenever the spawn is
    /// offline (the engine's documented kill switch, and the only
    /// offline mechanism `setup` accepts — it rejects `--offline`
    /// with exit 6, verified v0.3.0), and removed for a consented
    /// font download so an inherited value cannot silently veto the
    /// user's explicit consent. Proxy variables (`HTTPS_PROXY` /
    /// `ALL_PROXY`) stay inherited: the engine documents using them
    /// for the font download.
    pub fn command_with_policy(
        &self,
        args: &[String],
        policy: NetworkPolicy,
    ) -> Result<Command, String> {
        self.command_with_policy_in_dir(args, policy, None)
    }

    fn command_with_policy_in_dir(
        &self,
        args: &[String],
        policy: NetworkPolicy,
        pinned_dir: Option<&Path>,
    ) -> Result<Command, String> {
        crate::security::validate_argv(args)?;
        let first = args.first().map(String::as_str).unwrap_or("");
        if policy == NetworkPolicy::ConsentedDownload && first != "setup" {
            return Err(
                "consented-download network policy is only valid for engine setup".to_string(),
            );
        }
        if policy == NetworkPolicy::ConsentedCitationUpdate
            && !args.iter().any(|a| a == "--resolve-citations=update")
        {
            return Err(
                "consented citation-update network policy is only valid with                  --resolve-citations=update"
                    .to_string(),
            );
        }
        let allow_network = match policy {
            NetworkPolicy::Inherit => self.allow_network(),
            NetworkPolicy::ForceOffline => false,
            NetworkPolicy::ConsentedDownload | NetworkPolicy::ConsentedCitationUpdate => true,
        };
        let mut argv = crate::argv::hardened(args, allow_network);
        // Font packs live under <data_dir>/fonts; convert/build (and
        // the default conversion) accept --data-dir (verified
        // v0.3.0, including non-PDF output). Other commands reject
        // it, so it is appended only where accepted. Book builds
        // (`build --target=…`, item 10) reject it too (exit 6,
        // unknown option, verified live), so the Arabic font pack
        // cannot be injected into book PDFs.
        let book_build = first == "build"
            && argv
                .iter()
                .any(|a| a == "--target" || a.starts_with("--target="));
        if crate::argv::is_conversion_argv(args)
            && !book_build
            && !argv.iter().any(|a| a.starts_with("--data-dir"))
            && let Some(dir) = self.data_dir()
        {
            argv.push(format!("--data-dir={}", dir.display()));
        }
        crate::security::validate_argv(&argv)?;
        let mut cmd = Command::new(&self.path);
        cmd.args(&argv);
        match pinned_dir {
            Some(dir) => {
                cmd.current_dir(dir);
            }
            None => {
                cmd.current_dir(working_dir_for(&argv));
            }
        }
        if allow_network {
            if matches!(
                policy,
                NetworkPolicy::ConsentedDownload | NetworkPolicy::ConsentedCitationUpdate
            ) {
                cmd.env_remove("WEAVON_OFFLINE");
            }
        } else {
            cmd.env("WEAVON_OFFLINE", "1");
        }
        cmd.stdin(Stdio::null());
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());
        Ok(cmd)
    }

    /// Run the engine once and capture output, with a timeout.
    /// Returns an error on validation failure, spawn failure, or timeout
    /// (child is killed).
    pub fn run(&self, args: &[String], timeout: Duration) -> Result<ChildOutcome, String> {
        self.run_with_policy(args, timeout, NetworkPolicy::Inherit)
    }

    /// [`Engine::run`] with an explicit per-spawn network policy.
    pub fn run_with_policy(
        &self,
        args: &[String],
        timeout: Duration,
        policy: NetworkPolicy,
    ) -> Result<ChildOutcome, String> {
        let mut cmd = self.command_with_policy(args, policy)?;
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("failed to start engine {}: {e}", self.path.display()))?;
        wait_child(&mut child, timeout, None)
    }

    /// Run `weavon --version` and return `(version, features)`.
    pub fn version(&self) -> Result<(String, Vec<String>), String> {
        let out = self.run(&["--version".to_string()], QUICK_TIMEOUT)?;
        if !out.status.success() {
            return Err(format!(
                "engine --version failed (exit {}): {}",
                out.status, out.stderr
            ));
        }
        parse_version_output(&out.stdout)
    }

    /// Full status probe: resolves, runs `--version`, checks the pinned version.
    pub fn status(&self) -> crate::models::EngineStatus {
        use crate::models::EngineStatus;
        match self.version() {
            Ok((version, features)) => {
                if version != PINNED_VERSION {
                    let mismatched = version.clone();
                    EngineStatus {
                        available: false,
                        version: Some(version),
                        path: Some(self.path.display().to_string()),
                        features,
                        error: Some(format!(
                            "engine version {mismatched} does not match pinned version {PINNED_VERSION}; refusing to use it"
                        )),
                    }
                } else {
                    EngineStatus {
                        available: true,
                        version: Some(version),
                        path: Some(self.path.display().to_string()),
                        features,
                        error: None,
                    }
                }
            }
            Err(e) => EngineStatus {
                available: false,
                version: None,
                path: Some(self.path.display().to_string()),
                features: Vec::new(),
                error: Some(e),
            },
        }
    }

    /// Run `weavon doctor` and return the raw output.
    pub fn doctor(&self) -> Result<String, String> {
        let out = self.run(&["doctor".to_string()], QUICK_TIMEOUT)?;
        if out.status.success() {
            Ok(out.stdout)
        } else {
            Err(format!(
                "engine doctor failed (exit {}): {}",
                out.status, out.stderr
            ))
        }
    }
}

/// Explicit working directory for an engine invocation (see
/// [`Engine::command`]).
fn working_dir_for(argv: &[String]) -> PathBuf {
    // First existing file token = the input document in every argv shape
    // this app builds (convert/chunk/diff/lint/inspect/fmt/redact/...).
    for arg in argv {
        let path = Path::new(arg);
        if path.is_file()
            && let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
            && let Ok(dir) = parent.canonicalize()
        {
            return dir;
        }
    }
    // init --dir DIR / build --output-dir DIR (separate or = form).
    let mut i = 0;
    while i < argv.len() {
        let arg = &argv[i];
        let value = if arg == "--dir" || arg == "--output-dir" {
            argv.get(i + 1).map(String::as_str)
        } else {
            arg.strip_prefix("--dir=")
                .or_else(|| arg.strip_prefix("--output-dir="))
        };
        if let Some(dir) = value
            && let Ok(dir) = Path::new(dir).canonicalize()
            && dir.is_dir()
        {
            return dir;
        }
        i += 1;
    }
    std::env::temp_dir()
}

/// Drain one child pipe into `buf`, respecting the capture cap.
/// Runs on its own thread so a chatty child cannot block `try_wait`.
fn drain_pipe(pipe: &mut impl Read, buf: &Arc<Mutex<Vec<u8>>>, trunc: &Arc<AtomicBool>) {
    let mut chunk = [0u8; 8192];
    loop {
        match pipe.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                let mut guard = buf.lock().unwrap_or_else(|e| e.into_inner());
                let room = MAX_CAPTURE_BYTES.saturating_sub(guard.len());
                if room == 0 {
                    trunc.store(true, Ordering::Relaxed);
                    continue;
                }
                let take = n.min(room);
                guard.extend_from_slice(&chunk[..take]);
                if take < n {
                    trunc.store(true, Ordering::Relaxed);
                }
            }
            Err(_) => break,
        }
    }
}

/// Wait for a child, draining stdout/stderr on reader threads (so a child
/// that writes more than a pipe buffer cannot deadlock), with a timeout and
/// an optional cancellation flag. On timeout or cancellation the child is
/// killed and waited on. Never uses a shell.
pub fn wait_child(
    child: &mut Child,
    timeout: Duration,
    cancel: Option<&AtomicBool>,
) -> Result<ChildOutcome, String> {
    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();

    let stdout_buf: Arc<Mutex<Vec<u8>>> = Arc::new(Mutex::new(Vec::new()));
    let stderr_buf: Arc<Mutex<Vec<u8>>> = Arc::new(Mutex::new(Vec::new()));
    let stdout_trunc = Arc::new(AtomicBool::new(false));
    let stderr_trunc = Arc::new(AtomicBool::new(false));

    let mut readers = Vec::new();
    if let Some(mut pipe) = stdout_pipe {
        let buf = Arc::clone(&stdout_buf);
        let trunc = Arc::clone(&stdout_trunc);
        readers.push(std::thread::spawn(move || {
            drain_pipe(&mut pipe, &buf, &trunc);
        }));
    }
    if let Some(mut pipe) = stderr_pipe {
        let buf = Arc::clone(&stderr_buf);
        let trunc = Arc::clone(&stderr_trunc);
        readers.push(std::thread::spawn(move || {
            drain_pipe(&mut pipe, &buf, &trunc);
        }));
    }

    let deadline = Instant::now() + timeout;
    let mut cancelled = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if let Some(flag) = cancel
                    && flag.load(Ordering::Relaxed)
                {
                    cancelled = true;
                    let _ = child.kill();
                    break child
                        .wait()
                        .map_err(|e| format!("failed waiting on child: {e}"))?;
                }
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    for r in readers {
                        let _ = r.join();
                    }
                    return Err(format!(
                        "engine timed out after {}s (killed)",
                        timeout.as_secs()
                    ));
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(e) => {
                return Err(format!("failed waiting on engine process: {e}"));
            }
        }
    };

    for r in readers {
        let _ = r.join();
    }

    let stdout =
        String::from_utf8_lossy(&stdout_buf.lock().unwrap_or_else(|e| e.into_inner())).into_owned();
    let stderr =
        String::from_utf8_lossy(&stderr_buf.lock().unwrap_or_else(|e| e.into_inner())).into_owned();

    Ok(ChildOutcome {
        status,
        stdout,
        stderr,
        truncated_stdout: stdout_trunc.load(Ordering::Relaxed),
        truncated_stderr: stderr_trunc.load(Ordering::Relaxed),
        cancelled,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_output_parses() {
        let sample = "weavon 0.3.0 (compatible with Pandoc 3.14)\nFeatures: +server +lua\n";
        let (version, features) = parse_version_output(sample).unwrap();
        assert_eq!(version, "0.3.0");
        assert_eq!(features, vec!["server", "lua"]);
    }

    #[test]
    fn version_output_without_features_parses() {
        let (version, features) = parse_version_output("weavon 0.3.0\n").unwrap();
        assert_eq!(version, "0.3.0");
        assert!(features.is_empty());
    }

    #[test]
    fn version_output_garbage_errors() {
        assert!(parse_version_output("hello\n").is_err());
    }

    #[test]
    fn host_triple_linux_x86_64() {
        // This test runs on the Linux VM; on other hosts it still documents
        // the mapping via the function's own contract.
        if cfg!(target_os = "linux") && cfg!(target_arch = "x86_64") {
            assert_eq!(host_triple().as_deref(), Some("x86_64-unknown-linux-gnu"));
        }
    }

    #[test]
    fn plain_sidecar_name_matches_installed_and_portable_layout() {
        // Tauri strips the target triple: installed + portable-zip
        // sidecar is `weavon.exe` (Windows) / `weavon` (elsewhere),
        // sitting directly next to the app executable.
        if cfg!(windows) {
            assert_eq!(plain_sidecar_file_name(), "weavon.exe");
        } else {
            assert_eq!(plain_sidecar_file_name(), "weavon");
        }
    }

    #[test]
    fn sidecar_name_has_exe_on_windows() {
        let name = sidecar_file_name("x86_64-pc-windows-msvc");
        if cfg!(windows) {
            assert!(name.ends_with(".exe"));
        } else {
            assert!(!name.ends_with(".exe"));
        }
    }

    #[test]
    fn run_validates_argv_before_spawn() {
        // Regression (A1): the metadata redact bypass — validation lives
        // in Engine::run/command, so even a caller that forgets
        // validate_argv cannot reach the binary with a forbidden flag.
        // The binary does not exist; a spawn error would prove the gate
        // was skipped, a forbidden-flag error proves it ran first.
        let engine = Engine::from_path(PathBuf::from("/nonexistent/weavon"));
        let err = engine
            .run(
                &["redact".to_string(), "--allow-network".to_string()],
                QUICK_TIMEOUT,
            )
            .unwrap_err();
        assert!(err.contains("forbidden"), "{err}");
        // And the exact metadata argv passes the gate (fails only at spawn).
        let err = engine
            .run(
                &[
                    "redact".to_string(),
                    "/tmp/in.md".to_string(),
                    "--profile".to_string(),
                    "metadata".to_string(),
                    "--scrub-metadata".to_string(),
                    "-o".to_string(),
                    "/tmp/out.md".to_string(),
                ],
                QUICK_TIMEOUT,
            )
            .unwrap_err();
        assert!(err.contains("failed to start engine"), "{err}");
    }

    #[test]
    fn diagnostics_json_stderr_renders_readably() {
        // Captured shape, v0.3.0 convert --diagnostics=json (stderr).
        assert_eq!(format_engine_stderr("[]\n"), "");
        let warning = r#"[{"code":"W_PDF_IMAGE_FALLBACK","severity":"warning","message":"The embedded PDF engine cannot show the image missing.png","location":null,"secondary":[],"help":"Check that the image path exists","suggestion":null}]"#;
        assert_eq!(
            format_engine_stderr(warning),
            "warning[W_PDF_IMAGE_FALLBACK]: The embedded PDF engine cannot show the image missing.png"
        );
        let located = r#"[{"code":"W006","severity":"warning","message":"image missing","location":{"file":"in.md","start_line":8,"start_col":40},"secondary":[],"help":null,"suggestion":null}]"#;
        assert_eq!(
            format_engine_stderr(located),
            "warning[W006]: image missing (in.md:8:40)"
        );
        assert_eq!(format_engine_stderr("plain error\n"), "plain error");
        assert_eq!(format_engine_stderr(""), "");
    }

    #[test]
    fn truncation_is_surfaced_not_silent() {
        let outcome = ChildOutcome {
            status: std::process::Command::new("true").status().unwrap(),
            stdout: String::new(),
            stderr: "boom".to_string(),
            truncated_stdout: true,
            truncated_stderr: true,
            cancelled: false,
        };
        let err = outcome.ensure_stdout_complete("inspect").unwrap_err();
        assert!(err.contains("truncated"), "{err}");
        assert!(outcome.stderr_for_log().contains("truncated"));
        assert!(outcome.error_detail().contains("boom"));
        assert!(outcome.error_detail().contains("truncated"));
    }

    #[test]
    fn working_dir_is_input_folder() {
        let dir = std::env::temp_dir().join("weavon-gui-cwd-test");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("doc.md");
        std::fs::write(&file, "# hi\n").unwrap();
        let argv = vec![
            "chunk".to_string(),
            file.display().to_string(),
            "-o".to_string(),
            dir.join("out.jsonl").display().to_string(),
        ];
        assert_eq!(working_dir_for(&argv), dir.canonicalize().unwrap());
        // Informational probe: explicit temp dir, never inherited CWD.
        assert_eq!(
            working_dir_for(&["--version".to_string()]),
            std::env::temp_dir()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn network_policy_is_shared_across_clones() {
        let engine = Engine::from_path(PathBuf::from("weavon"));
        let clone = engine.clone();
        assert!(!engine.allow_network());
        engine.set_allow_network(true);
        assert!(clone.allow_network());
    }

    #[test]
    fn data_dir_appended_to_conversions_only() {
        let engine = Engine::from_path(PathBuf::from("weavon"));
        engine.set_data_dir(PathBuf::from("/tmp/app-data"));
        let args_of = |cmd: &Command| {
            cmd.get_args()
                .map(|a| a.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        };
        // set_data_dir absolutizes: on Windows "/tmp/app-data" gains
        // a drive letter and backslashes, so expect the stored form.
        let expected = format!("--data-dir={}", engine.data_dir().unwrap().display());
        for base in [
            vec!["in.md", "-t", "pdf", "-o", "out.pdf"],
            vec!["convert", "in.md", "-t", "pdf", "-o", "out.pdf"],
            vec!["build", "/tmp/in.md", "--output-dir", "/tmp/out"],
        ] {
            let argv: Vec<String> = base.iter().map(|s| s.to_string()).collect();
            let cmd = engine.command(&argv).unwrap();
            assert!(args_of(&cmd).contains(&expected), "{base:?}");
        }
        for base in [
            vec!["chunk", "in.md", "-o", "out.jsonl"],
            vec!["setup", "--fonts", "list", "--dir", "/tmp/app-data/fonts"],
            vec!["doctor"],
            vec!["--version"],
        ] {
            let argv: Vec<String> = base.iter().map(|s| s.to_string()).collect();
            let cmd = engine.command(&argv).unwrap();
            assert!(
                !args_of(&cmd).iter().any(|a| a.starts_with("--data-dir")),
                "{base:?}"
            );
        }
        // Clones share the data dir (worker + synchronous ops).
        assert_eq!(engine.clone().data_dir(), engine.data_dir());
    }

    #[test]
    fn network_policy_env_and_consent_scope() {
        let engine = Engine::from_path(PathBuf::from("weavon"));
        let env_of = |cmd: &Command| {
            cmd.get_envs()
                .map(|(k, v)| {
                    (
                        k.to_string_lossy().into_owned(),
                        v.map(|v| v.to_string_lossy().into_owned()),
                    )
                })
                .collect::<Vec<_>>()
        };
        let setup: Vec<String> = ["setup", "--fonts", "arabic", "--dir", "/tmp/data/fonts"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        // Default: offline env set, even for setup (no --offline flag).
        let cmd = engine
            .command_with_policy(&setup, NetworkPolicy::ForceOffline)
            .unwrap();
        assert!(env_of(&cmd).contains(&("WEAVON_OFFLINE".to_string(), Some("1".to_string()))));
        // Consented download: WEAVON_OFFLINE explicitly removed.
        let cmd = engine
            .command_with_policy(&setup, NetworkPolicy::ConsentedDownload)
            .unwrap();
        assert!(env_of(&cmd).contains(&("WEAVON_OFFLINE".to_string(), None)));
        // Consent never applies to conversions.
        let convert: Vec<String> = ["in.md", "-t", "html", "-o", "out.html"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert!(
            engine
                .command_with_policy(&convert, NetworkPolicy::ConsentedDownload)
                .is_err()
        );
        // ForceOffline beats the standing toggle.
        engine.set_allow_network(true);
        let cmd = engine
            .command_with_policy(&setup, NetworkPolicy::ForceOffline)
            .unwrap();
        assert!(env_of(&cmd).contains(&("WEAVON_OFFLINE".to_string(), Some("1".to_string()))));
    }
    #[test]
    fn citation_update_policy_only_valid_with_update_flag() {
        // The consented network policy can never become a general
        // bypass: without --resolve-citations=update it is refused
        // before spawn, exactly like the font-download policy.
        let engine = Engine::from_path(PathBuf::from("/nonexistent/weavon"));
        let err = engine
            .run_with_policy(
                &[
                    "/tmp/in.md".to_string(),
                    "-t".to_string(),
                    "html".to_string(),
                ],
                QUICK_TIMEOUT,
                NetworkPolicy::ConsentedCitationUpdate,
            )
            .unwrap_err();
        assert!(err.contains("only valid with"), "{err}");
        // With the flag, the gate passes and only the spawn fails.
        let err = engine
            .run_with_policy(
                &[
                    "/tmp/in.md".to_string(),
                    "--citeproc".to_string(),
                    "--resolve-citations=update".to_string(),
                    "--citations-lockfile=/tmp/lock.json".to_string(),
                    "-t".to_string(),
                    "html".to_string(),
                    "-o".to_string(),
                    "/tmp/out.html".to_string(),
                ],
                QUICK_TIMEOUT,
                NetworkPolicy::ConsentedCitationUpdate,
            )
            .unwrap_err();
        assert!(err.contains("failed to start engine"), "{err}");
    }
}
