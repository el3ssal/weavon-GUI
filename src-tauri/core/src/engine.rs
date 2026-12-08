//! Engine resolution and subprocess execution.
//!
//! The bundled Weavon binary is always invoked through `std::process::Command`
//! with an argv array — never through a shell, so no shell metacharacter
//! handling is ever needed. All flags passed here must first pass the
//! allowlist in [`crate::security`].

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Pinned engine version (see `docs/ENGINE_PIN.md`). The adapter refuses to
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

/// A resolved Weavon engine binary.
#[derive(Debug, Clone)]
pub struct Engine {
    path: PathBuf,
}

impl Engine {
    /// Resolve the binary (see [`resolve_engine`]).
    pub fn resolve() -> Result<Self, String> {
        Ok(Self {
            path: resolve_engine()?,
        })
    }

    /// Build an Engine around an already-known path (used by tests).
    pub fn from_path(path: PathBuf) -> Self {
        Self { path }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Build a `Command` for the engine with the given argv (no shell).
    pub fn command(&self, args: &[String]) -> Command {
        let mut cmd = Command::new(&self.path);
        cmd.args(args);
        cmd.stdin(Stdio::null());
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());
        cmd
    }

    /// Run the engine once and capture output, with a timeout.
    /// Returns an error on spawn failure or timeout (child is killed).
    pub fn run(&self, args: &[String], timeout: Duration) -> Result<ChildOutcome, String> {
        let mut cmd = self.command(args);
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
}
