//! Live watch / preview sessions (medium layer, item 11).
//!
//! `weavon watch INPUT -o OUTPUT` and `weavon preview FILE` are
//! long-lived processes: without `--once`/`--max-rebuilds` watch
//! runs until killed, and preview serves HTTP on 127.0.0.1 until
//! killed. The job system (fixed timeout, captured output, DB row)
//! cannot host them, so this module owns them instead:
//!
//! - Spawn goes through the ONE gate, [`Engine::command`]: argv
//!   category validation + hardening + `WEAVON_OFFLINE=1` apply
//!   exactly as for jobs. Watch accepts the full hardening set
//!   (verified live v0.3.0, incl. `--data-dir`); preview accepts
//!   `--compat=native` only (the rest exit 6, verified live).
//! - One live session per target: starting the same watch
//!   (input+output) or preview (input+format) twice returns the
//!   existing session instead of leaking a second process.
//! - stderr/stdout are drained line by line on threads into a
//!   bounded log tail; watch `Built/Rebuilt … in N ms` lines and
//!   `Watch error …` lines drive the honest UI state, and the
//!   preview URL is read from stderr and strictly validated as
//!   `http://127.0.0.1:<port>/` before it is ever handed out.
//! - Stop kills the child and the waiter thread records the real
//!   exit; [`LiveManager::stop_all`] runs on app exit so no engine
//!   process outlives the app. A session that dies on its own is
//!   reported `exited` with its exit code — never as still running.
//!
//! Security review (item 11, before activation):
//! - Preview has NO token and NO authentication upstream: any
//!   local process can read the served document while it runs.
//!   It binds loopback only and the engine checks Host/Origin
//!   (DNS-rebinding guard, verified live: foreign Host → 403),
//!   but same-machine access is unrestricted. The UI must say so
//!   before starting; sessions are explicit-start, explicit-stop.
//! - `--open` is never passed (the app opens the validated URL
//!   itself), `--port` is pinned to `0` (free port, no squatting
//!   on a predictable one), and `--once`/`--max-rebuilds` are not
//!   allowlisted at all — the app owns the lifecycle.
//! - Slides preview loads reveal.js from unpkg in the browser
//!   (network). It requires an explicit per-start acknowledgement
//!   (`acknowledge_network`) and is refused without it.
//! - Sync/cursor calls are made by THIS backend over a raw
//!   loopback TCP connection to the session's own validated port
//!   only — the frontend never supplies a URL or port, so it
//!   cannot turn the app into an SSRF client.

use crate::engine::Engine;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::PathBuf;
use std::process::Child;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long preview start waits for the URL line on stderr.
const PREVIEW_START_TIMEOUT: Duration = Duration::from_secs(15);
/// Bounded log tail kept per session (lines, each capped).
const MAX_LOG_LINES: usize = 40;
const MAX_LOG_LINE_CHARS: usize = 500;
/// Watch poll interval bounds (engine minimum is 50 ms, verified
/// from `weavon watch --help` v0.3.0; the app caps the top end so a
/// typo cannot make rebuilds feel dead).
pub const MIN_WATCH_INTERVAL_MS: u32 = 50;
pub const MAX_WATCH_INTERVAL_MS: u32 = 60_000;
pub const DEFAULT_WATCH_INTERVAL_MS: u32 = 250;

#[derive(Debug, Clone, Deserialize)]
pub struct WatchRequest {
    pub input_path: String,
    pub output_path: String,
    #[serde(default)]
    pub from_format: Option<String>,
    #[serde(default)]
    pub to_format: Option<String>,
    #[serde(default)]
    pub interval_ms: Option<u32>,
    #[serde(default)]
    pub standalone: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PreviewRequest {
    pub input_path: String,
    #[serde(default)]
    pub from_format: Option<String>,
    /// `html` (default) | `pdf` | `slides`.
    #[serde(default)]
    pub format: Option<String>,
    /// Slides only: the user explicitly accepted that the browser
    /// will load reveal.js from unpkg (network) for this session.
    #[serde(default)]
    pub acknowledge_network: bool,
}

/// One live session as the UI sees it. `state` is honest:
/// `starting` (preview URL not seen yet), `running`, `stopping`,
/// `exited` (with `exit_code`), or `failed` (never really ran).
#[derive(Debug, Clone, Serialize)]
pub struct LiveSession {
    pub id: String,
    /// `watch` | `preview`.
    pub kind: String,
    pub state: String,
    pub input_path: String,
    pub output_path: Option<String>,
    pub format: Option<String>,
    /// Validated `http://127.0.0.1:<port>/` (preview only).
    pub url: Option<String>,
    pub started_at: String,
    /// Watch: completed conversions (initial build + rebuilds).
    pub rebuild_count: u32,
    /// Last `Built/Rebuilt …` line or preview-ready note.
    pub last_event: Option<String>,
    pub last_event_at: Option<String>,
    /// Last engine error line (`Watch error …` / stderr error).
    pub last_error: Option<String>,
    pub exit_code: Option<i32>,
    /// Bounded stderr/stdout tail, oldest first.
    pub log_tail: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PreviewCursor {
    pub line: Option<u32>,
    pub end_line: Option<u32>,
    pub file: Option<String>,
}

struct SessionInner {
    info: Mutex<LiveSession>,
    child: Mutex<Option<Child>>,
    /// Dedupe key: one live process per target.
    key: String,
    /// Preview port once the URL line was validated.
    port: Mutex<Option<u16>>,
}

pub struct LiveManager {
    engine: Engine,
    sessions: Mutex<HashMap<String, Arc<SessionInner>>>,
    next_id: AtomicU64,
}

impl LiveManager {
    pub fn new(engine: Engine) -> Self {
        Self {
            engine,
            sessions: Mutex::new(HashMap::new()),
            next_id: AtomicU64::new(1),
        }
    }

    fn lock_sessions(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<SessionInner>>> {
        self.sessions.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// All sessions, newest first. Exited sessions stay listed
    /// (with their log tail) until the app closes or they are
    /// replaced by a fresh start of the same target.
    pub fn list(&self) -> Vec<LiveSession> {
        let mut out: Vec<LiveSession> = self
            .lock_sessions()
            .values()
            .map(|s| s.info.lock().unwrap_or_else(|e| e.into_inner()).clone())
            .collect();
        out.sort_by(|a, b| b.started_at.cmp(&a.started_at).then(b.id.cmp(&a.id)));
        out
    }

    fn find_live(&self, key: &str) -> Option<Arc<SessionInner>> {
        self.lock_sessions()
            .values()
            .find(|s| {
                s.key == key
                    && matches!(
                        s.info
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .state
                            .as_str(),
                        "starting" | "running"
                    )
            })
            .cloned()
    }

    fn spawn_session(
        &self,
        kind: &str,
        key: String,
        input_path: String,
        output_path: Option<String>,
        format: Option<String>,
        argv: &[String],
    ) -> Result<Arc<SessionInner>, String> {
        // Replace any exited session for the same target so the
        // list never accumulates dead duplicates.
        {
            let mut sessions = self.lock_sessions();
            sessions.retain(|_, s| s.key != key);
        }
        let mut cmd = self.engine.command(argv)?;
        let mut child = cmd.spawn().map_err(|e| {
            format!(
                "failed to start engine {}: {e}",
                self.engine.path().display()
            )
        })?;
        let id = format!(
            "live-{}-{}",
            std::process::id(),
            self.next_id.fetch_add(1, Ordering::Relaxed)
        );
        let session = Arc::new(SessionInner {
            info: Mutex::new(LiveSession {
                id: id.clone(),
                kind: kind.to_string(),
                state: "starting".to_string(),
                input_path,
                output_path,
                format,
                url: None,
                started_at: crate::now_iso(),
                rebuild_count: 0,
                last_event: None,
                last_event_at: None,
                last_error: None,
                exit_code: None,
                log_tail: Vec::new(),
            }),
            child: Mutex::new(None),
            key,
            port: Mutex::new(None),
        });
        if let Some(stderr) = child.stderr.take() {
            spawn_line_reader(Arc::clone(&session), stderr, true);
        }
        if let Some(stdout) = child.stdout.take() {
            spawn_line_reader(Arc::clone(&session), stdout, false);
        }
        *session.child.lock().unwrap_or_else(|e| e.into_inner()) = Some(child);
        self.lock_sessions().insert(id, Arc::clone(&session));
        // Waiter: records the real exit, however it happens
        // (stop kill, engine error, external kill).
        let waiter = Arc::clone(&session);
        std::thread::spawn(move || {
            loop {
                let status = {
                    let mut guard = waiter.child.lock().unwrap_or_else(|e| e.into_inner());
                    match guard.as_mut() {
                        Some(child) => child.try_wait(),
                        None => return,
                    }
                };
                match status {
                    Ok(Some(status)) => {
                        let mut info = waiter.info.lock().unwrap_or_else(|e| e.into_inner());
                        if info.state != "failed" {
                            info.state = "exited".to_string();
                        }
                        info.exit_code = status.code();
                        return;
                    }
                    Ok(None) => std::thread::sleep(Duration::from_millis(100)),
                    Err(_) => {
                        let mut info = waiter.info.lock().unwrap_or_else(|e| e.into_inner());
                        info.state = "exited".to_string();
                        return;
                    }
                }
            }
        });
        Ok(session)
    }

    /// Start (or return the already-running) watch session.
    pub fn start_watch(&self, req: &WatchRequest) -> Result<LiveSession, String> {
        let input = crate::security::absolutize_input(&PathBuf::from(&req.input_path))?;
        let output = crate::security::absolutize_output(&input, &PathBuf::from(&req.output_path))?;
        if let Some(from) = &req.from_format {
            crate::security::validate_format_token(from)?;
        }
        if let Some(to) = &req.to_format {
            crate::security::validate_format_token(to)?;
        }
        let interval = req.interval_ms.unwrap_or(DEFAULT_WATCH_INTERVAL_MS);
        if !(MIN_WATCH_INTERVAL_MS..=MAX_WATCH_INTERVAL_MS).contains(&interval) {
            return Err(format!(
                "watch interval must be {MIN_WATCH_INTERVAL_MS}–{MAX_WATCH_INTERVAL_MS} ms, got {interval}"
            ));
        }
        let key = format!("watch:{}:{}", input.display(), output.display());
        if let Some(existing) = self.find_live(&key) {
            return Ok(existing
                .info
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone());
        }
        let argv = crate::argv::watch_argv(
            &input.display().to_string(),
            &output.display().to_string(),
            req.from_format.as_deref(),
            req.to_format.as_deref(),
            interval,
            req.standalone,
        );
        let session = self.spawn_session(
            "watch",
            key,
            input.display().to_string(),
            Some(output.display().to_string()),
            req.to_format.clone(),
            &argv,
        )?;
        // Watch has no ready line before the first build; the
        // process existing IS the running state, and the first
        // Built line lands in last_event moments later. A spawn
        // that dies instantly flips to exited via the waiter.
        {
            let mut info = session.info.lock().unwrap_or_else(|e| e.into_inner());
            if info.state == "starting" {
                info.state = "running".to_string();
            }
        }
        Ok(session
            .info
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone())
    }

    /// Start (or return the already-running) preview session.
    /// Blocks until the validated loopback URL appears on stderr,
    /// the engine exits, or the start timeout kills it.
    pub fn start_preview(&self, req: &PreviewRequest) -> Result<LiveSession, String> {
        let input = crate::security::absolutize_input(&PathBuf::from(&req.input_path))?;
        if let Some(from) = &req.from_format {
            crate::security::validate_format_token(from)?;
        }
        let format = req.format.as_deref().unwrap_or("html");
        if !matches!(format, "html" | "pdf" | "slides") {
            return Err(format!(
                "preview format must be html, pdf or slides, got {format:?}"
            ));
        }
        if format == "slides" && !req.acknowledge_network {
            return Err(
                "slides preview loads reveal.js from unpkg in the browser (network); \
                 it needs explicit acknowledgement before starting"
                    .to_string(),
            );
        }
        let key = format!("preview:{}:{}", input.display(), format);
        if let Some(existing) = self.find_live(&key) {
            return Ok(existing
                .info
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone());
        }
        let argv = crate::argv::preview_argv(
            &input.display().to_string(),
            req.from_format.as_deref(),
            format,
        );
        let session = self.spawn_session(
            "preview",
            key,
            input.display().to_string(),
            None,
            Some(format.to_string()),
            &argv,
        )?;
        let deadline = Instant::now() + PREVIEW_START_TIMEOUT;
        loop {
            {
                let info = session.info.lock().unwrap_or_else(|e| e.into_inner());
                if info.url.is_some() && info.state == "running" {
                    return Ok(info.clone());
                }
                if info.state == "exited" || info.state == "failed" {
                    let detail = info
                        .last_error
                        .clone()
                        .unwrap_or_else(|| "engine exited before serving".to_string());
                    return Err(format!("preview failed to start: {detail}"));
                }
            }
            if Instant::now() >= deadline {
                self.kill_session(&session);
                let mut info = session.info.lock().unwrap_or_else(|e| e.into_inner());
                info.state = "failed".to_string();
                info.last_error =
                    Some("preview did not announce a loopback URL in time; stopped it".to_string());
                return Err(
                    "preview did not announce a loopback URL in time; stopped it".to_string(),
                );
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn kill_session(&self, session: &Arc<SessionInner>) {
        let mut guard = session.child.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(child) = guard.as_mut() {
            let _ = child.kill();
        }
    }

    /// Stop one session: kill the child and wait (bounded) for
    /// the waiter to record the exit. Returns the honest final
    /// state — `exited`, or `stopping` if the OS is slow.
    pub fn stop(&self, id: &str) -> Result<LiveSession, String> {
        let session = self
            .lock_sessions()
            .get(id)
            .cloned()
            .ok_or_else(|| format!("unknown live session: {id}"))?;
        {
            let mut info = session.info.lock().unwrap_or_else(|e| e.into_inner());
            if info.state == "starting" || info.state == "running" {
                info.state = "stopping".to_string();
            }
        }
        self.kill_session(&session);
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let info = session
                .info
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            if info.state == "exited" || info.state == "failed" || Instant::now() >= deadline {
                return Ok(info);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Kill every live session (app exit). Best-effort and fast:
    /// kills are issued for all children first, then a short
    /// bounded wait lets waiters record exits. No engine process
    /// is left behind on a normal quit.
    pub fn stop_all(&self) {
        let sessions: Vec<Arc<SessionInner>> = self.lock_sessions().values().cloned().collect();
        for session in &sessions {
            self.kill_session(session);
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        while Instant::now() < deadline {
            let all_done = sessions.iter().all(|s| {
                matches!(
                    s.info
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .state
                        .as_str(),
                    "exited" | "failed"
                )
            });
            if all_done {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn preview_port(&self, id: &str) -> Result<u16, String> {
        let session = self
            .lock_sessions()
            .get(id)
            .cloned()
            .ok_or_else(|| format!("unknown live session: {id}"))?;
        let info = session.info.lock().unwrap_or_else(|e| e.into_inner());
        if info.kind != "preview" {
            return Err("scroll sync is only available for preview sessions".to_string());
        }
        if info.state != "running" {
            return Err(format!("preview session is {}, not running", info.state));
        }
        if info.format.as_deref() == Some("pdf") {
            return Err("PDF preview has no scroll sync".to_string());
        }
        drop(info);
        session
            .port
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .ok_or_else(|| "preview URL is not known yet".to_string())
    }

    /// Editor → preview: jump the preview to a 1-based source
    /// line (`POST /sync`, verified live v0.3.0).
    pub fn sync_line(&self, id: &str, line: u32) -> Result<(), String> {
        if line == 0 || line > 1_000_000 {
            return Err(format!("sync line must be 1–1000000, got {line}"));
        }
        let port = self.preview_port(id)?;
        let body = format!("{{\"line\":{line}}}");
        let (status, _) = loopback_http(port, "POST", "/sync", Some(&body))?;
        if status != 200 {
            return Err(format!("preview sync failed (HTTP {status})"));
        }
        Ok(())
    }

    /// Preview → editor: latest visible line range
    /// (`GET /cursor`, verified live v0.3.0).
    pub fn cursor(&self, id: &str) -> Result<PreviewCursor, String> {
        let port = self.preview_port(id)?;
        let (status, body) = loopback_http(port, "GET", "/cursor", None)?;
        if status != 200 {
            return Err(format!("preview cursor failed (HTTP {status})"));
        }
        parse_cursor(&body)
    }

    /// The validated URL of a running preview session, for the
    /// app to open in the default browser. Re-validated here so
    /// nothing but `http://127.0.0.1:<port>/` can ever be opened.
    pub fn preview_url(&self, id: &str) -> Result<String, String> {
        let session = self
            .lock_sessions()
            .get(id)
            .cloned()
            .ok_or_else(|| format!("unknown live session: {id}"))?;
        let info = session.info.lock().unwrap_or_else(|e| e.into_inner());
        if info.kind != "preview" || info.state != "running" {
            return Err("preview session is not running".to_string());
        }
        let url = info
            .url
            .clone()
            .ok_or_else(|| "preview URL is not known yet".to_string())?;
        parse_loopback_preview_url(&url)
            .map(|_| url)
            .ok_or_else(|| "refusing to open a non-loopback preview URL".to_string())
    }
}

/// Drain one child pipe line by line into the session state.
/// Lines are capped; diagnostics JSON arrays (`[]` on every watch
/// pass) are kept out of the log tail so real events stay visible.
fn spawn_line_reader(
    session: Arc<SessionInner>,
    pipe: impl Read + Send + 'static,
    is_stderr: bool,
) {
    std::thread::spawn(move || {
        let reader = BufReader::new(pipe);
        for line in reader.lines() {
            let Ok(line) = line else { break };
            let line = line.trim_end().to_string();
            if line.is_empty() || line == "[]" {
                continue;
            }
            apply_engine_line(&session, &line, is_stderr);
        }
    });
}

fn apply_engine_line(session: &Arc<SessionInner>, line: &str, is_stderr: bool) {
    let capped: String = line.chars().take(MAX_LOG_LINE_CHARS).collect();
    let mut info = session.info.lock().unwrap_or_else(|e| e.into_inner());
    info.log_tail.push(capped.clone());
    if info.log_tail.len() > MAX_LOG_LINES {
        let excess = info.log_tail.len() - MAX_LOG_LINES;
        info.log_tail.drain(..excess);
    }
    if info.kind == "preview"
        && is_stderr
        && info.url.is_none()
        && let Some(url) = extract_preview_url(line)
    {
        if let Some(port) = parse_loopback_preview_url(&url) {
            *session.port.lock().unwrap_or_else(|e| e.into_inner()) = Some(port);
            info.url = Some(url);
            if info.state == "starting" {
                info.state = "running".to_string();
            }
            info.last_event = Some("preview serving".to_string());
            info.last_event_at = Some(crate::now_iso());
            return;
        }
        // A URL that is not strict loopback is a hard stop:
        // never hand it out, kill the session.
        info.state = "failed".to_string();
        info.last_error = Some(format!(
            "preview announced a non-loopback URL; refusing and stopping it: {capped}"
        ));
        drop(info);
        let mut guard = session.child.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(child) = guard.as_mut() {
            let _ = child.kill();
        }
        return;
    }
    if line.starts_with("Built ") || line.starts_with("Rebuilt ") {
        info.rebuild_count += 1;
        info.last_event = Some(capped);
        info.last_event_at = Some(crate::now_iso());
        // A successful pass clears the previous error: the last
        // good output is current again.
        info.last_error = None;
    } else if line.starts_with("Watch error") || line.contains("error:") || line.contains("Error:")
    {
        info.last_error = Some(capped);
        info.last_event_at = Some(crate::now_iso());
    }
}

/// `weavon preview: <file> at http://127.0.0.1:<port>/` (stderr,
/// verified live v0.3.0). Returns the URL only from that exact
/// ready-line shape: the line must start with `weavon preview: `
/// and END with the URL token after the last ` at ` (CORE-8).
/// A URL inside document-derived diagnostic text must never be
/// trusted as the preview address — sync content is POSTed to it —
/// and must not kill the session either. The last ` at ` wins so a
/// file name containing ` at http://…` cannot spoof the address.
fn extract_preview_url(line: &str) -> Option<String> {
    let line = line.trim_end();
    line.strip_prefix("weavon preview: ")?;
    let idx = line.rfind(" at http://")? + " at ".len();
    let url = &line[idx..];
    if url.chars().any(char::is_whitespace) {
        return None;
    }
    Some(url.to_string())
}

/// Strict loopback URL check: exactly `http://127.0.0.1:<port>/`
/// with a non-zero port and nothing else. Returns the port.
pub fn parse_loopback_preview_url(url: &str) -> Option<u16> {
    let rest = url.strip_prefix("http://127.0.0.1:")?;
    let port_str = rest.strip_suffix('/')?;
    if port_str.is_empty() || !port_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let port: u16 = port_str.parse().ok()?;
    (port != 0).then_some(port)
}

/// Minimal HTTP/1.1 over loopback TCP — no HTTP client dependency,
/// no redirects, capped response, short timeouts. The port comes
/// only from a validated preview session, never from the UI.
fn loopback_http(
    port: u16,
    method: &str,
    path: &str,
    body: Option<&str>,
) -> Result<(u16, String), String> {
    let addr = ("127.0.0.1", port)
        .to_socket_addrs()
        .map_err(|e| format!("cannot resolve loopback preview address: {e}"))?
        .next()
        .ok_or("cannot resolve loopback preview address")?;
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2))
        .map_err(|e| format!("cannot reach preview on 127.0.0.1:{port}: {e}"))?;
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .map_err(|e| format!("preview socket error: {e}"))?;
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .map_err(|e| format!("preview socket error: {e}"))?;
    let body = body.unwrap_or("");
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|e| format!("preview request failed: {e}"))?;
    let mut raw = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                raw.extend_from_slice(&chunk[..n]);
                if raw.len() > 64 * 1024 {
                    return Err("preview response too large; refusing".to_string());
                }
            }
            Err(e) => return Err(format!("preview response failed: {e}")),
        }
    }
    let text = String::from_utf8_lossy(&raw).into_owned();
    let (head, resp_body) = text
        .split_once("\r\n\r\n")
        .ok_or("malformed preview response")?;
    let status: u16 = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse().ok())
        .ok_or("malformed preview response status")?;
    // Chunked transfer-encoding: keep only the JSON object span.
    let body_text = match (resp_body.find('{'), resp_body.rfind('}')) {
        (Some(start), Some(end)) if end >= start => resp_body[start..=end].to_string(),
        _ => resp_body.trim().to_string(),
    };
    Ok((status, body_text))
}

fn parse_cursor(body: &str) -> Result<PreviewCursor, String> {
    let value: serde_json::Value =
        serde_json::from_str(body).map_err(|e| format!("malformed preview cursor: {e}"))?;
    let line = value.get("line").and_then(|v| v.as_u64()).map(|n| n as u32);
    let end_line = value
        .get("endLine")
        .and_then(|v| v.as_u64())
        .map(|n| n as u32);
    let file = value
        .get("file")
        .and_then(|v| v.as_str())
        .map(|s| s.chars().take(500).collect());
    Ok(PreviewCursor {
        line,
        end_line,
        file,
    })
}

/// True while any session is starting/running (used by tests and
/// exit handling diagnostics).
pub fn any_running(sessions: &[LiveSession]) -> bool {
    sessions
        .iter()
        .any(|s| matches!(s.state.as_str(), "starting" | "running"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_url_is_strict() {
        assert_eq!(
            parse_loopback_preview_url("http://127.0.0.1:36073/"),
            Some(36073)
        );
        for bad in [
            "http://127.0.0.1:0/",
            "http://127.0.0.1:36073",
            "http://127.0.0.1:36073/path",
            "http://127.0.0.1:36073/?x=1",
            "http://localhost:36073/",
            "http://0.0.0.0:36073/",
            "https://127.0.0.1:36073/",
            "http://127.0.0.1.evil.example:36073/",
            "http://127.0.0.1:99999/",
            "http://127.0.0.1:abc/",
            "http://user@127.0.0.1:36073/",
        ] {
            assert_eq!(parse_loopback_preview_url(bad), None, "{bad}");
        }
    }

    #[test]
    fn preview_url_extracted_from_engine_line() {
        assert_eq!(
            extract_preview_url("weavon preview: doc.md at http://127.0.0.1:34959/"),
            Some("http://127.0.0.1:34959/".to_string())
        );
        // CORE-8: only the documented ready line counts; a URL in
        // document-derived diagnostic text is not the preview URL.
        assert_eq!(
            extract_preview_url("warning: see http://127.0.0.1:9999/ for details"),
            None
        );
        assert_eq!(
            extract_preview_url("weavon preview: doc.md at http://127.0.0.1:34959/ extra"),
            None
        );
        assert_eq!(extract_preview_url("Built out.html in 1 ms"), None);
    }

    #[test]
    fn cursor_json_parses() {
        let cursor = parse_cursor(
            r#"{"line":3,"endLine":5,"source":null,"file":"doc.md","jump":false,"seq":1}"#,
        )
        .unwrap();
        assert_eq!(cursor.line, Some(3));
        assert_eq!(cursor.end_line, Some(5));
        assert_eq!(cursor.file.as_deref(), Some("doc.md"));
        let empty = parse_cursor(r#"{"line":null,"endLine":null,"file":"doc.md"}"#).unwrap();
        assert_eq!(empty.line, None);
    }

    fn real_engine() -> Option<Engine> {
        let dev = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../binaries/weavon-x86_64-unknown-linux-gnu");
        dev.is_file().then(|| Engine::from_path(dev))
    }

    fn wait_for<F: Fn(&LiveSession) -> bool>(
        manager: &LiveManager,
        id: &str,
        what: &str,
        check: F,
    ) -> LiveSession {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            let session = manager
                .list()
                .into_iter()
                .find(|s| s.id == id)
                .expect("session listed");
            if check(&session) {
                return session;
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for {what}: {session:?}"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    #[test]
    fn watch_rebuilds_and_stops_with_real_engine() {
        let Some(engine) = real_engine() else { return };
        let dir = std::env::temp_dir().join(format!("weavon-live-watch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let input = dir.join("doc.md");
        let output = dir.join("out.html");
        std::fs::write(&input, "# Hello\n\none\n").unwrap();
        let manager = LiveManager::new(engine);
        let req = WatchRequest {
            input_path: input.display().to_string(),
            output_path: output.display().to_string(),
            from_format: Some("markdown".to_string()),
            to_format: Some("html".to_string()),
            interval_ms: Some(100),
            standalone: true,
        };
        let session = manager.start_watch(&req).unwrap();
        assert_eq!(session.state, "running");
        // Same target again: same session, no second process.
        let again = manager.start_watch(&req).unwrap();
        assert_eq!(again.id, session.id);
        let built = wait_for(&manager, &session.id, "first build", |s| {
            s.rebuild_count >= 1
        });
        assert!(built.last_event.as_deref().unwrap().starts_with("Built "));
        assert!(std::fs::read_to_string(&output).unwrap().contains("Hello"));
        std::fs::write(&input, "# Changed\n\ntwo\n").unwrap();
        wait_for(&manager, &session.id, "rebuild", |s| s.rebuild_count >= 2);
        assert!(
            std::fs::read_to_string(&output)
                .unwrap()
                .contains("Changed")
        );
        let stopped = manager.stop(&session.id).unwrap();
        assert_eq!(stopped.state, "exited");
        manager.stop_all();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn preview_serves_syncs_and_stops_with_real_engine() {
        let Some(engine) = real_engine() else { return };
        let dir = std::env::temp_dir().join(format!("weavon-live-preview-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let input = dir.join("doc.md");
        std::fs::write(&input, "# Hello\n\none\n\ntwo\n").unwrap();
        let manager = LiveManager::new(engine);
        // Slides without acknowledgement is refused before spawn.
        let refused = manager.start_preview(&PreviewRequest {
            input_path: input.display().to_string(),
            from_format: None,
            format: Some("slides".to_string()),
            acknowledge_network: false,
        });
        assert!(refused.unwrap_err().contains("unpkg"));
        let session = manager
            .start_preview(&PreviewRequest {
                input_path: input.display().to_string(),
                from_format: Some("markdown".to_string()),
                format: Some("html".to_string()),
                acknowledge_network: false,
            })
            .unwrap();
        assert_eq!(session.state, "running");
        let url = manager.preview_url(&session.id).unwrap();
        assert!(parse_loopback_preview_url(&url).is_some());
        manager.sync_line(&session.id, 3).unwrap();
        let cursor = manager.cursor(&session.id).unwrap();
        assert!(cursor.file.as_deref().unwrap().ends_with("doc.md"));
        let stopped = manager.stop(&session.id).unwrap();
        assert_eq!(stopped.state, "exited");
        // After stop, sync refuses instead of hitting a dead port.
        assert!(manager.sync_line(&session.id, 1).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn watch_request_validation() {
        let manager = LiveManager::new(Engine::from_path(PathBuf::from("/nonexistent/weavon")));
        let missing = manager.start_watch(&WatchRequest {
            input_path: "/nonexistent/doc.md".to_string(),
            output_path: "/tmp/out.html".to_string(),
            from_format: None,
            to_format: None,
            interval_ms: Some(10),
            standalone: false,
        });
        assert!(missing.is_err());
        let bad_format = manager.start_preview(&PreviewRequest {
            input_path: "/nonexistent/doc.md".to_string(),
            from_format: None,
            format: Some("docx".to_string()),
            acknowledge_network: false,
        });
        assert!(bad_format.is_err());
    }
}
