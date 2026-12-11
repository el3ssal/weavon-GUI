//! System-tray / window-lifecycle decision logic (pure, platform-neutral).
//!
//! The Tauri layer owns the actual tray icon, menu, and window events;
//! this module only decides what a close/minimize request *means* given
//! the user's settings, what the tray menu says in each language, and
//! which command-line arguments of a second launch are file paths to
//! forward to the running instance. Keeping the decisions here makes
//! them unit-testable on any host (including this Linux VM, where the
//! Tauri app crate cannot build).
//!
//! Safety rule that drives every decision below: the user must never be
//! trapped. Close-to-tray and minimize-to-tray are opt-in (both default
//! off, so closing quits normally), and even when opted in, hiding only
//! happens when a tray icon actually exists to come back from — if tray
//! creation failed, close quits and minimize behaves normally. The tray
//! menu's Quit and the global hotkey always provide exit/return.

use std::path::{Path, PathBuf};

/// What a window close request should do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseDecision {
    /// Let the close proceed: the app quits (the default).
    Quit,
    /// Prevent the close and hide the window to the tray instead.
    HideToTray,
}

/// Decide a close request. Hiding requires BOTH the user's opt-in and a
/// live tray icon; without a tray there would be no visible way back
/// (the hotkey might be disabled or unregistered), so we quit instead
/// of trapping the user with an invisible running app.
pub fn decide_close(close_to_tray: bool, tray_available: bool) -> CloseDecision {
    if close_to_tray && tray_available {
        CloseDecision::HideToTray
    } else {
        CloseDecision::Quit
    }
}

/// What a window minimize should do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MinimizeDecision {
    /// Ordinary minimize to the taskbar (the default).
    Normal,
    /// Hide the window to the tray instead of minimizing.
    HideToTray,
}

/// Decide a minimize. Same opt-in + live-tray requirement as close.
/// `is_minimized` is the window's state when the event fires; Tauri
/// surfaces minimize as a resize, so the caller checks the real state
/// and passes it here — a restore/unminimize must never re-hide.
pub fn decide_minimize(
    minimize_to_tray: bool,
    tray_available: bool,
    is_minimized: bool,
) -> MinimizeDecision {
    if minimize_to_tray && tray_available && is_minimized {
        MinimizeDecision::HideToTray
    } else {
        MinimizeDecision::Normal
    }
}

/// Tray menu labels for one language. The tray menu is built in Rust
/// (no JavaScript tray permissions), so its strings live here rather
/// than in the frontend i18n files; the menu is rebuilt whenever the
/// language setting changes. Arabic and English only, matching the UI;
/// anything else falls back to English.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrayLabels {
    pub show_hide: &'static str,
    pub open_convert: &'static str,
    pub quit: &'static str,
    pub tooltip: &'static str,
}

pub fn tray_labels(language: &str) -> TrayLabels {
    match language {
        "ar" => TrayLabels {
            show_hide: "إظهار / إخفاء النافذة",
            open_convert: "فتح التحويل",
            quit: "إنهاء",
            tooltip: "weavon-GUI — مساحة عمل المستندات",
        },
        _ => TrayLabels {
            show_hide: "Show / Hide window",
            open_convert: "Open Convert",
            quit: "Quit",
            tooltip: "weavon-GUI — document workspace",
        },
    }
}

/// Maximum number of file paths forwarded from one second launch.
/// Explorer "Open with" passes one file per process in practice; the
/// cap only guards against a pathological command line flooding the UI.
pub const MAX_FORWARDED_FILES: usize = 32;

/// Extract candidate file paths from a launch's argv (second instance
/// forwarded by the single-instance plugin, or the first launch).
///
/// - `argv[0]` (the executable) is skipped.
/// - Flags (`-…` / `--…`) are skipped: the app defines no CLI flags, so
///   a flag is never a document the user asked to open.
/// - Relative paths are resolved against the launch's working
///   directory (`cwd`), which the single-instance plugin forwards
///   alongside argv — a relative path means nothing in the running
///   instance's own working directory.
/// - Existence is NOT checked here (pure function); the caller filters
///   to paths that are real files before handing them to the UI, so a
///   stale or mistyped argument opens nothing instead of erroring.
pub fn file_args_from_argv(argv: &[String], cwd: &str) -> Vec<String> {
    let cwd = Path::new(cwd);
    argv.iter()
        .skip(1)
        .filter(|arg| !arg.is_empty() && !arg.starts_with('-'))
        .take(MAX_FORWARDED_FILES)
        .map(|arg| {
            let path = PathBuf::from(arg);
            if path.is_absolute() {
                arg.clone()
            } else {
                cwd.join(path).to_string_lossy().into_owned()
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_quits_by_default() {
        // Default settings: close = quit, tray or no tray.
        assert_eq!(decide_close(false, true), CloseDecision::Quit);
        assert_eq!(decide_close(false, false), CloseDecision::Quit);
    }

    #[test]
    fn close_hides_only_when_opted_in_and_tray_exists() {
        assert_eq!(decide_close(true, true), CloseDecision::HideToTray);
        // Opted in but tray creation failed: never trap the user.
        assert_eq!(decide_close(true, false), CloseDecision::Quit);
    }

    #[test]
    fn minimize_is_normal_by_default() {
        assert_eq!(decide_minimize(false, true, true), MinimizeDecision::Normal);
        assert_eq!(
            decide_minimize(false, false, true),
            MinimizeDecision::Normal
        );
    }

    #[test]
    fn minimize_hides_only_when_opted_in_tray_exists_and_actually_minimized() {
        assert_eq!(
            decide_minimize(true, true, true),
            MinimizeDecision::HideToTray
        );
        assert_eq!(decide_minimize(true, false, true), MinimizeDecision::Normal);
        // Restore/unminimize (and ordinary resizes) never re-hide.
        assert_eq!(decide_minimize(true, true, false), MinimizeDecision::Normal);
    }

    #[test]
    fn tray_labels_cover_arabic_and_english_with_english_fallback() {
        let en = tray_labels("en");
        let ar = tray_labels("ar");
        for labels in [en, ar] {
            assert!(!labels.show_hide.is_empty());
            assert!(!labels.open_convert.is_empty());
            assert!(!labels.quit.is_empty());
            assert!(labels.tooltip.contains("weavon-GUI"));
        }
        assert_ne!(en.show_hide, ar.show_hide);
        assert_ne!(en.quit, ar.quit);
        assert_eq!(tray_labels("fr"), en);
        assert_eq!(tray_labels(""), en);
    }

    fn argv(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn file_args_skip_executable_and_flags() {
        // A path that is absolute on the host running the test (a
        // Unix-style "/docs/a.md" is merely rooted, not absolute, on
        // Windows, and would correctly be resolved against cwd there).
        let abs = std::env::temp_dir().join("a.md");
        let abs = abs.to_string_lossy().into_owned();
        let args = argv(&["weavon-gui.exe", "--some-flag", &abs, "-x"]);
        assert_eq!(file_args_from_argv(&args, "/home/user"), vec![abs]);
    }

    #[test]
    fn file_args_resolve_relative_against_forwarded_cwd() {
        let cwd = std::env::temp_dir().join("docs");
        let cwd_str = cwd.to_string_lossy().into_owned();
        let args = argv(&["weavon-gui.exe", "notes.md", "sub/b.docx"]);
        // Expected values built with Path::join so the separator is
        // the host's (backslash on Windows, slash elsewhere).
        let expected: Vec<String> = ["notes.md", "sub/b.docx"]
            .iter()
            .map(|rel| cwd.join(rel).to_string_lossy().into_owned())
            .collect();
        assert_eq!(file_args_from_argv(&args, &cwd_str), expected);
    }

    #[test]
    fn file_args_empty_and_capped() {
        assert!(file_args_from_argv(&argv(&["weavon-gui.exe"]), "/tmp").is_empty());
        assert!(file_args_from_argv(&[], "/tmp").is_empty());
        let mut many = vec!["weavon-gui.exe".to_string()];
        for i in 0..(MAX_FORWARDED_FILES + 10) {
            many.push(
                std::env::temp_dir()
                    .join(format!("{i}.md"))
                    .to_string_lossy()
                    .into_owned(),
            );
        }
        assert_eq!(
            file_args_from_argv(&many, "/tmp").len(),
            MAX_FORWARDED_FILES
        );
    }
}
