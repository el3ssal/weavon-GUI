//! Windows autostart ("start with Windows") decision logic (pure).
//!
//! The Tauri layer registers the official `tauri-plugin-autostart`
//! plugin from Rust only (no JavaScript bindings, no capability
//! permissions — the same pattern as the tray and the global hotkey)
//! and drives it through two commands. This module owns the decisions
//! that must be unit-testable on any host:
//!
//! - **Opt-in only.** Autostart defaults to off; nothing is registered
//!   until the user turns it on in Settings. The OS registration state
//!   (`is_enabled()`) is the source of truth shown in the UI — the
//!   persisted setting is only a mirror.
//! - **Portable runs cannot enable it.** The registration stores the
//!   executable's absolute path; a portable folder is meant to move,
//!   so enabling from a portable copy would leave a stale registry
//!   entry pointing at a path that may no longer exist. Enabling is
//!   refused with a clear reason; *disabling* is always allowed, so a
//!   portable copy can still clean up a registration an installed
//!   copy made.
//! - **Start hidden is a separate explicit choice.** The registered
//!   command line always carries [`AUTOSTART_ARG`]; whether that
//!   launch starts hidden in the tray is decided at launch time from
//!   the `autostart_minimized` setting, so toggling the preference
//!   never needs a re-registration. Hiding additionally requires a
//!   live tray icon — without one the window shows normally, so the
//!   user is never trapped with an invisible app (same rule as
//!   close/minimize-to-tray, see [`crate::tray`]).
//! - **Single-instance interaction.** If the app is already running
//!   when the autostart entry fires (e.g. the user launched it
//!   manually first), the second launch must not yank the window to
//!   the foreground: an autostart launch never shows the window.

use serde::{Deserialize, Serialize};

/// Argument the autostart registration always passes. It marks the
/// launch as "started by Windows at sign-in" (as opposed to the user
/// launching the app), which is what the start-hidden preference and
/// the single-instance no-foreground rule key off. It is a flag, so
/// `tray::file_args_from_argv` already skips it as a document path.
pub const AUTOSTART_ARG: &str = "--autostart";

/// Live autostart state, as shown in Settings. `enabled` comes from
/// the OS registration (`is_enabled()`), never from the stored
/// setting, so a registration removed outside the app (Task Manager,
/// registry cleanup) is reported honestly.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutostartStatus {
    /// False on platforms without autostart support (Android/iOS).
    pub supported: bool,
    /// True only when the OS actually has the registration.
    pub enabled: bool,
    /// True when this run is portable (or portable-fallback): enabling
    /// is refused, disabling still works.
    pub portable: bool,
    /// Registration/query failure, surfaced — never swallowed.
    pub error: Option<String>,
}

/// Whether this launch came from the Windows autostart entry.
pub fn is_autostart_launch(argv: &[String]) -> bool {
    argv.iter().skip(1).any(|arg| arg == AUTOSTART_ARG)
}

/// Whether the main window should start hidden in the tray.
///
/// Requires ALL of: an autostart launch, the user's explicit
/// start-hidden preference, and a live tray icon to come back from.
/// A manual launch always shows the window, whatever the preference.
pub fn should_start_hidden(argv: &[String], start_minimized: bool, tray_available: bool) -> bool {
    is_autostart_launch(argv) && start_minimized && tray_available
}

/// Whether a second launch forwarded by the single-instance plugin
/// should bring the running window to the foreground. An autostart
/// launch must not: the user did not ask for the window, and the app
/// is already running exactly as intended.
pub fn second_launch_should_show(argv: &[String]) -> bool {
    !is_autostart_launch(argv)
}

/// Gate for changing the registration. Enabling from a portable run
/// is refused (the stored exe path would go stale when the folder
/// moves); disabling is always allowed. `portable` covers both
/// portable and portable-fallback modes — in both, the executable
/// lives in a movable folder.
pub fn check_autostart_change(enable: bool, portable: bool) -> Result<(), String> {
    if enable && portable {
        return Err(
            "start with Windows is not available in portable mode: the registration \
             stores this executable's path, and a portable folder is meant to move, \
             which would leave a stale entry. Use the installed copy to enable it."
                .to_string(),
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(args: &[&str]) -> Vec<String> {
        std::iter::once("weavon-gui.exe".to_string())
            .chain(args.iter().map(|a| a.to_string()))
            .collect()
    }

    #[test]
    fn autostart_arg_detected_only_after_exe() {
        assert!(is_autostart_launch(&argv(&["--autostart"])));
        assert!(is_autostart_launch(&argv(&["doc.md", "--autostart"])));
        assert!(!is_autostart_launch(&argv(&[])));
        assert!(!is_autostart_launch(&argv(&["doc.md"])));
        // argv[0] itself is never the flag.
        assert!(!is_autostart_launch(&["--autostart".to_string()]));
    }

    #[test]
    fn start_hidden_needs_launch_preference_and_tray() {
        let auto = argv(&["--autostart"]);
        let manual = argv(&[]);
        assert!(should_start_hidden(&auto, true, true));
        // Preference off: autostart launch shows normally.
        assert!(!should_start_hidden(&auto, false, true));
        // No tray: never hide (no way back).
        assert!(!should_start_hidden(&auto, true, false));
        // Manual launch always shows, preference or not.
        assert!(!should_start_hidden(&manual, true, true));
    }

    #[test]
    fn second_autostart_launch_does_not_foreground() {
        assert!(!second_launch_should_show(&argv(&["--autostart"])));
        assert!(second_launch_should_show(&argv(&[])));
        assert!(second_launch_should_show(&argv(&["doc.md"])));
    }

    #[test]
    fn portable_cannot_enable_but_can_disable() {
        assert!(check_autostart_change(true, true).is_err());
        assert!(check_autostart_change(false, true).is_ok());
        assert!(check_autostart_change(true, false).is_ok());
        assert!(check_autostart_change(false, false).is_ok());
    }
}
