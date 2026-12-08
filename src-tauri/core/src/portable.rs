//! Portable-mode detection and data-directory resolution (pure logic +
//! one filesystem probe; no Tauri dependency).
//!
//! How portable mode is selected, in priority order:
//! 1. `WEAVON_GUI_DATA_DIR=<path>` — explicit data directory (testing /
//!    advanced use). Counts as portable mode.
//! 2. `WEAVON_GUI_PORTABLE=1|true|yes|on` — force portable mode:
//!    data goes to `<exe-dir>/data/`.
//! 3. `WEAVON_GUI_PORTABLE=0|false|no|off` — force installed mode,
//!    even if the marker file is present.
//! 4. A marker file named [`MARKER_FILE`] next to the executable —
//!    this is what the portable zip ships, so unzipping and running
//!    is all a user has to do. Deleting the marker switches the same
//!    copy back to installed-mode paths.
//! 5. Otherwise installed mode: the platform app-data directory the
//!    shell resolved (AppData on Windows), unchanged from before.
//!
//! Read-only fallback: if portable mode is selected but the data
//! directory cannot be created/written (read-only USB stick, a
//! protected folder such as `Program Files`, …) the app does NOT
//! silently lose data or crash — it falls back to the installed
//! app-data directory and surfaces a warning in
//! [`PortableStatus::warning`] (shown in Settings and logged at
//! startup). The mode is then [`PortableMode::PortableFallback`], so
//! the UI never claims data is next to the exe when it is not.

use serde::Serialize;
use std::path::{Path, PathBuf};

/// Marker file shipped in the portable zip, next to the executable.
pub const MARKER_FILE: &str = "weavon-gui.portable";
/// Data subfolder created next to the executable in portable mode.
pub const DATA_DIR_NAME: &str = "data";
/// WebView2 profile subfolder inside the portable data directory.
pub const WEBVIEW_DIR_NAME: &str = "webview2";
/// Env var forcing portable (`1`) or installed (`0`) mode.
pub const ENV_PORTABLE: &str = "WEAVON_GUI_PORTABLE";
/// Env var naming an explicit data directory (testing / advanced).
pub const ENV_DATA_DIR: &str = "WEAVON_GUI_DATA_DIR";

/// Which storage layout this run is actually using.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum PortableMode {
    /// Platform app-data directory (the pre-portable behaviour).
    Installed,
    /// Data directory next to the executable (or the env override).
    Portable,
    /// Portable was requested but its folder is not writable, so the
    /// installed app-data directory is in use; see `warning`.
    PortableFallback,
}

/// Resolved storage layout for this run, shown in Settings → About.
#[derive(Debug, Clone, Serialize)]
pub struct PortableStatus {
    pub mode: PortableMode,
    /// Directory holding `weavon-gui.db`, `plugins/` and
    /// `plugin-policy.json` for this run.
    pub data_dir: String,
    /// Directory containing the executable, when known.
    pub exe_dir: Option<String>,
    /// Whether the portable marker file sits next to the executable.
    pub marker_present: bool,
    /// Human-readable reason portable data is not where the user
    /// asked for it; `None` when everything is as requested.
    pub warning: Option<String>,
}

impl PortableStatus {
    pub fn is_portable(&self) -> bool {
        self.mode == PortableMode::Portable
    }

    /// WebView2 profile directory for portable runs. `None` in
    /// installed/fallback mode, where Tauri's default (the platform
    /// local app-data directory) stays in charge.
    pub fn webview_data_dir(&self) -> Option<PathBuf> {
        if self.is_portable() {
            Some(PathBuf::from(&self.data_dir).join(WEBVIEW_DIR_NAME))
        } else {
            None
        }
    }
}

/// Parse a boolean-ish env value. `None` = unset/unrecognised, so an
/// unrecognised value never silently flips the storage layout.
pub fn parse_env_bool(value: Option<&str>) -> Option<bool> {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("1" | "true" | "yes" | "on") => Some(true),
        Some("0" | "false" | "no" | "off") => Some(false),
        _ => None,
    }
}

/// Create `dir` if needed and prove it is writable by writing and
/// removing a probe file. A directory that merely exists (or whose
/// metadata says "not read-only") is not proof on Windows/USB media.
pub fn probe_writable_dir(dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    if !dir.is_dir() {
        return Err(format!("{} exists but is not a directory", dir.display()));
    }
    let probe = dir.join(".weavon-gui-write-probe");
    std::fs::write(&probe, b"weavon-GUI portable write probe\n")
        .map_err(|e| format!("cannot write in {}: {e}", dir.display()))?;
    let _ = std::fs::remove_file(&probe);
    Ok(())
}

/// Resolve the storage layout. `installed_data_dir` is the platform
/// app-data directory resolved by the shell; `probe` decides whether
/// a portable candidate directory is writable (injected so the
/// fallback decision is unit-testable without chmod tricks that
/// behave differently per OS and per user).
pub fn resolve(
    exe_dir: Option<&Path>,
    installed_data_dir: &Path,
    env_portable: Option<&str>,
    env_data_dir: Option<&str>,
    probe: &dyn Fn(&Path) -> Result<(), String>,
) -> PortableStatus {
    let marker_present = exe_dir
        .map(|dir| dir.join(MARKER_FILE).is_file())
        .unwrap_or(false);
    let base = |mode, data_dir: &Path, warning| PortableStatus {
        mode,
        data_dir: data_dir.to_string_lossy().into_owned(),
        exe_dir: exe_dir.map(|d| d.to_string_lossy().into_owned()),
        marker_present,
        warning,
    };

    // 1. Explicit data-directory override.
    if let Some(raw) = env_data_dir.map(str::trim).filter(|v| !v.is_empty()) {
        let candidate = PathBuf::from(raw);
        return match probe(&candidate) {
            Ok(()) => base(PortableMode::Portable, &candidate, None),
            Err(e) => base(
                PortableMode::PortableFallback,
                installed_data_dir,
                Some(format!(
                    "{ENV_DATA_DIR} points at {}, which is not writable ({e}). \
                     Falling back to the installed data folder {} so no data is lost.",
                    candidate.display(),
                    installed_data_dir.display()
                )),
            ),
        };
    }

    // 2–4. Forced on, forced off, or marker file.
    let requested = match parse_env_bool(env_portable) {
        Some(value) => value,
        None => marker_present,
    };
    if !requested {
        return base(PortableMode::Installed, installed_data_dir, None);
    }

    let Some(exe_dir) = exe_dir else {
        return base(
            PortableMode::PortableFallback,
            installed_data_dir,
            Some(format!(
                "Portable mode was requested but the executable folder could not be \
                 determined. Falling back to the installed data folder {} so no data is lost.",
                installed_data_dir.display()
            )),
        );
    };
    let candidate = exe_dir.join(DATA_DIR_NAME);
    match probe(&candidate) {
        Ok(()) => base(PortableMode::Portable, &candidate, None),
        Err(e) => base(
            PortableMode::PortableFallback,
            installed_data_dir,
            Some(format!(
                "Portable mode is on but {} is not writable ({e}). \
                 Falling back to the installed data folder {} so no data is lost. \
                 Move weavon-GUI to a writable folder (or delete {MARKER_FILE} \
                 next to the executable) to change this.",
                candidate.display(),
                installed_data_dir.display()
            )),
        ),
    }
}

/// Resolve from the real process environment and executable path.
pub fn resolve_current(installed_data_dir: &Path) -> PortableStatus {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    resolve(
        exe_dir.as_deref(),
        installed_data_dir,
        std::env::var(ENV_PORTABLE).ok().as_deref(),
        std::env::var(ENV_DATA_DIR).ok().as_deref(),
        &probe_writable_dir,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok_probe(_: &Path) -> Result<(), String> {
        Ok(())
    }

    fn err_probe(_: &Path) -> Result<(), String> {
        Err("permission denied (simulated read-only folder)".to_string())
    }

    #[test]
    fn no_marker_no_env_is_installed_and_unchanged() {
        let exe = tempfile::tempdir().unwrap();
        let installed = Path::new("/appdata/com.el3ssal.weavon-gui");
        let status = resolve(Some(exe.path()), installed, None, None, &ok_probe);
        assert_eq!(status.mode, PortableMode::Installed);
        assert_eq!(status.data_dir, installed.to_string_lossy());
        assert!(!status.marker_present);
        assert!(status.warning.is_none());
        assert!(status.webview_data_dir().is_none());
    }

    #[test]
    fn marker_next_to_exe_selects_data_folder_beside_it() {
        let exe = tempfile::tempdir().unwrap();
        std::fs::write(exe.path().join(MARKER_FILE), "portable\n").unwrap();
        let installed = Path::new("/appdata/com.el3ssal.weavon-gui");
        let status = resolve(Some(exe.path()), installed, None, None, &probe_writable_dir);
        assert_eq!(status.mode, PortableMode::Portable);
        assert!(status.marker_present);
        assert_eq!(
            PathBuf::from(&status.data_dir),
            exe.path().join(DATA_DIR_NAME)
        );
        // The probe really created the data folder, and the WebView2
        // profile lives inside it.
        assert!(exe.path().join(DATA_DIR_NAME).is_dir());
        assert_eq!(
            status.webview_data_dir(),
            Some(exe.path().join(DATA_DIR_NAME).join(WEBVIEW_DIR_NAME))
        );
        assert!(status.warning.is_none());
    }

    #[test]
    fn env_force_on_without_marker_and_force_off_with_marker() {
        let exe = tempfile::tempdir().unwrap();
        let installed = Path::new("/appdata/com.el3ssal.weavon-gui");
        let on = resolve(Some(exe.path()), installed, Some("1"), None, &ok_probe);
        assert_eq!(on.mode, PortableMode::Portable);
        assert_eq!(PathBuf::from(&on.data_dir), exe.path().join(DATA_DIR_NAME));

        std::fs::write(exe.path().join(MARKER_FILE), "portable\n").unwrap();
        let off = resolve(Some(exe.path()), installed, Some("0"), None, &ok_probe);
        assert_eq!(off.mode, PortableMode::Installed);
        assert!(off.marker_present);
        assert_eq!(off.data_dir, installed.to_string_lossy());
    }

    #[test]
    fn unrecognised_env_value_does_not_flip_layout() {
        let exe = tempfile::tempdir().unwrap();
        let installed = Path::new("/appdata/com.el3ssal.weavon-gui");
        let status = resolve(Some(exe.path()), installed, Some("banana"), None, &ok_probe);
        assert_eq!(status.mode, PortableMode::Installed);
        assert_eq!(parse_env_bool(Some(" TRUE ")), Some(true));
        assert_eq!(parse_env_bool(Some("off")), Some(false));
        assert_eq!(parse_env_bool(Some("")), None);
        assert_eq!(parse_env_bool(None), None);
    }

    #[test]
    fn explicit_data_dir_env_wins_over_marker_and_force_off() {
        let exe = tempfile::tempdir().unwrap();
        std::fs::write(exe.path().join(MARKER_FILE), "portable\n").unwrap();
        let custom = tempfile::tempdir().unwrap();
        let custom_path = custom.path().join("my-data");
        let installed = Path::new("/appdata/com.el3ssal.weavon-gui");
        let status = resolve(
            Some(exe.path()),
            installed,
            Some("0"),
            Some(custom_path.to_str().unwrap()),
            &probe_writable_dir,
        );
        assert_eq!(status.mode, PortableMode::Portable);
        assert_eq!(PathBuf::from(&status.data_dir), custom_path);
        assert!(custom_path.is_dir());
    }

    #[test]
    fn read_only_portable_folder_falls_back_with_warning() {
        let exe = tempfile::tempdir().unwrap();
        std::fs::write(exe.path().join(MARKER_FILE), "portable\n").unwrap();
        let installed = Path::new("/appdata/com.el3ssal.weavon-gui");
        let status = resolve(Some(exe.path()), installed, None, None, &err_probe);
        assert_eq!(status.mode, PortableMode::PortableFallback);
        assert_eq!(status.data_dir, installed.to_string_lossy());
        let warning = status
            .warning
            .clone()
            .expect("fallback must surface a warning");
        assert!(warning.contains("not writable"), "{warning}");
        assert!(warning.contains(MARKER_FILE), "{warning}");
        // Fallback never redirects the WebView2 profile into the
        // unwritable folder.
        assert!(status.webview_data_dir().is_none());
    }

    #[test]
    fn unwritable_env_data_dir_falls_back_with_warning() {
        let exe = tempfile::tempdir().unwrap();
        let installed = Path::new("/appdata/com.el3ssal.weavon-gui");
        let status = resolve(
            Some(exe.path()),
            installed,
            None,
            Some("/read-only/usb/data"),
            &err_probe,
        );
        assert_eq!(status.mode, PortableMode::PortableFallback);
        assert_eq!(status.data_dir, installed.to_string_lossy());
        assert!(status.warning.unwrap().contains(ENV_DATA_DIR));
    }

    #[test]
    fn portable_without_exe_dir_falls_back_with_warning() {
        let installed = Path::new("/appdata/com.el3ssal.weavon-gui");
        let status = resolve(None, installed, Some("1"), None, &ok_probe);
        assert_eq!(status.mode, PortableMode::PortableFallback);
        assert_eq!(status.data_dir, installed.to_string_lossy());
        assert!(status.warning.is_some());
        assert!(status.exe_dir.is_none());
    }

    #[test]
    fn real_probe_rejects_a_file_where_the_data_dir_should_be() {
        // Deterministic "not writable" on every OS/user: `data`
        // already exists as a regular file.
        let exe = tempfile::tempdir().unwrap();
        std::fs::write(exe.path().join(MARKER_FILE), "portable\n").unwrap();
        std::fs::write(exe.path().join(DATA_DIR_NAME), "not a folder").unwrap();
        let installed = Path::new("/appdata/com.el3ssal.weavon-gui");
        let status = resolve(Some(exe.path()), installed, None, None, &probe_writable_dir);
        assert_eq!(status.mode, PortableMode::PortableFallback);
        assert!(status.warning.is_some());
    }

    #[test]
    fn status_serializes_mode_as_kebab_case_for_the_frontend() {
        let installed = Path::new("/appdata/com.el3ssal.weavon-gui");
        let status = resolve(None, installed, None, None, &ok_probe);
        let json = serde_json::to_value(&status).unwrap();
        assert_eq!(json["mode"], "installed");
        assert_eq!(json["marker_present"], false);
        assert!(json["warning"].is_null());
    }
}
