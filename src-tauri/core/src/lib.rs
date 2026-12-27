//! Platform-neutral core for weavon-GUI.
//!
//! Everything in this crate is free of Tauri and of any GUI toolkit, so it
//! can be compiled and tested on any host (including this Linux VM, which
//! lacks the GTK/WebKit system libraries the Tauri app crate needs) and
//! later shared with an Android client.
//!
//! Modules:
//! - [`models`] — serde types shared with the TypeScript frontend.
//! - [`engine`] — engine resolution and subprocess execution (argv arrays only).
//! - [`fonts`] — guided Arabic font setup (`setup --fonts arabic`).
//! - [`argv`] — shared engine argv builders + hardening policy.
//! - [`capabilities`] — runtime capability discovery from the real binary.
//! - [`security`] — path validation and the flag allowlist.
//! - [`db`] — SQLite persistence (jobs, logs, presets, library, settings).
//! - [`jobs`] — background job manager (convert / chunk) with cancellation.
//! - [`markdown`] — pure Markdown helpers (frontmatter, outline, merge/split).
//! - [`inspect_extras`] — link/asset inventory, local link checking, asset extraction.
//! - [`documents`] — document file I/O, rendering, snapshots.
//! - [`templates`] — built-in engine templates (`init --template`).
//! - [`watch`] — polling watch-folder scanner.
//! - [`workflows`] — saved multi-step workflows.
//! - [`backup`] — backup export/import (one JSON document).
//! - [`ocr`] — OCR via an external engine (Tesseract; diagnostics-first).
//! - [`extract`] — clean extraction, PDF reading, scanned-PDF OCR, llms.txt.
//! - [`mail_merge`] — mail merge: one template per data row (engine `merge`).
//! - [`project`] — project build + `weavon.yaml` profiles with explicit,
//!   content-bound trust before any `--config`.
//! - [`pdf_images`] — embedded page-image extraction for scanned-PDF OCR.
//! - [`citations`] — `.bib` parsing, `[@key]` insertion, engine citeproc render.
//! - [`regex_tools`] — regex find/replace with preview (confirm to apply).
//! - [`metadata`] — metadata stripping preview (frontmatter + redact audit).
//! - [`sanitize`] — HTML sanitizer with documented limits (never universal).
//! - [`repo_doc`] — repo-to-document packaging (ignores, no secrets/build dirs).
//! - [`search`] — local full-text search (SQLite FTS5, LIKE fallback).
//! - [`ai`] — AI provider settings, OS-credential-store keys, edit review.
//! - [`tts`] — TTS / translation evaluation (diagnostics only).
//! - [`publish`] — publish targets, print preview, `llms.txt` generation.
//! - [`pdf_tools`] — PDF compression/encryption evaluation (diagnostics only).
//! - [`latex_guard`] — upstream #603 LaTeX data-URI line-break guard.
//! - [`hotkey`] — global show/hide shortcut parsing/validation (pure).
//! - [`portable`] — portable-mode detection + data-dir resolution (pure).
//! - [`tray`] — tray/close/minimize decisions, tray labels, launch file args (pure).
//! - [`autostart`] — start-with-Windows decisions: opt-in, portable gate, start-hidden (pure).
//! - [`updates`] — lightweight app/engine update *check* (GitHub latest release, notify only).

pub mod ai;
pub mod argv;
pub mod audit;
pub mod autostart;
pub mod backup;
pub mod capabilities;
pub mod citations;
pub mod db;
pub mod deep_tools;
pub mod diagrams;
pub mod documents;
pub mod engine;
pub mod extract;
pub mod fonts;
pub mod hotkey;
pub mod inspect_extras;
pub mod jobs;
pub mod latex_guard;
pub mod live;
pub mod mail_merge;
pub mod markdown;
pub mod metadata;
pub mod mobile;
pub mod models;
pub mod ocr;
pub mod pdf_images;
pub mod pdf_tools;
pub mod portable;
pub mod project;
pub mod publish;
pub mod regex_tools;
pub mod repo_doc;
pub mod sanitize;
pub mod search;
pub mod security;
pub mod templates;
pub mod tray;
pub mod tts;
pub mod updates;
pub mod watch;
pub mod workflows;

/// Current UTC time as an ISO-8601 string, e.g. `2026-12-06T16:54:00Z`.
/// Implemented without an extra date dependency (Howard Hinnant's civil
/// calendar algorithm).
pub fn now_iso() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let tod = secs % 86_400;
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        tod / 3600,
        (tod % 3600) / 60,
        tod % 60
    )
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}
