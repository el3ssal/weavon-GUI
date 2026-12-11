//! Guided Arabic font setup (engine `setup --fonts arabic`).
//!
//! The embedded PDF engine ships without an Arabic font: Arabic text
//! renders as `?` with a `W_PDF_GLYPH_MISSING` warning until the
//! `arabic` font pack is installed. This module is the guided path:
//! status probe, one consented download, or an offline install from a
//! user-chosen folder — all through the single spawn gate
//! ([`Engine::command_with_policy`]) with fixed argv builders
//! ([`crate::argv::font_list_argv`] / [`crate::argv::font_install_argv`]).
//!
//! Facts verified live against the pinned engine v0.3.0 (2026-12-10):
//! - `setup --fonts list --dir DIR` exits 0 and prints one line per
//!   pack, `arabic    DroidNaskh-Regular.ttf   [installed]` or
//!   `[not installed]`. A corrupt/truncated file in the folder reads
//!   as `[not installed]` (the engine checks the pinned SHA-256).
//! - `setup --fonts arabic --from DIR --dir FONTS` copies
//!   `DIR/DroidNaskh-Regular.ttf` after SHA-256 verification
//!   (91,340 bytes, Apache-2.0). Missing file or hash mismatch exits
//!   4 and installs nothing; success prints
//!   `arabic: installed … (91340 bytes, Apache-2.0, SHA-256 verified)`,
//!   a repeat prints `arabic: already installed (…)`, both exit 0.
//! - Without `--from`, the engine downloads the same file from a
//!   commit-pinned `raw.githubusercontent.com/google/fonts` URL and
//!   verifies the same hash. With `WEAVON_OFFLINE=1` it exits 61
//!   (`network access is not available`) without touching the network.
//! - `setup` accepts `--compat=native` but rejects `--no-config` and
//!   `--offline` (exit 6); offline is enforced via the child env.
//! - Conversions find the pack only when `--data-dir` points at the
//!   folder whose `fonts/` subfolder holds it — the spawn gate
//!   appends the resolved app data dir automatically, and this
//!   module always installs into `<data_dir>/fonts`, so portable
//!   runs keep the font next to the executable.

use crate::argv::{font_install_argv, font_list_argv};
use crate::engine::{Engine, NetworkPolicy, QUICK_TIMEOUT};
use crate::security;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Font pack this app exposes. Other packs stay unexposed (allowlist).
pub const ARABIC_PACK: &str = "arabic";
/// File the pack installs (engine `setup --fonts list`, v0.3.0).
pub const ARABIC_FONT_FILE: &str = "DroidNaskh-Regular.ttf";
/// Pinned download size in bytes (engine install output, v0.3.0).
pub const ARABIC_FONT_BYTES: u64 = 91_340;
/// Pinned SHA-256 the engine verifies before installing (v0.3.0).
pub const ARABIC_FONT_SHA256: &str =
    "5f8a99466db9566c5248677741870b3d15c678d9c6e53bf803bc908063f0848b";
/// Exact URL the engine downloads from (commit-pinned google/fonts
/// repo; shown in the consent dialog and in the engine's own
/// `--from` missing-file message, v0.3.0).
pub const ARABIC_FONT_URL: &str = "https://raw.githubusercontent.com/google/fonts/\
90abd17b4f97671435798b6147b698aa9087612f/apache/droidarabicnaskh/DroidNaskh-Regular.ttf";
/// Font licence as reported by the engine.
pub const ARABIC_FONT_LICENSE: &str = "Apache-2.0";

/// Download timeout: the file is ~91 KB, but a slow or proxied
/// connection gets room; the UI shows an indeterminate spinner and
/// never invents progress.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(180);

/// Arabic font state for the UI. Built by the backend from the
/// resolved data dir — the frontend never constructs paths.
#[derive(Debug, Clone, Serialize)]
pub struct ArabicFontStatus {
    /// True only when the engine's own probe reports `[installed]`
    /// (which includes its SHA-256 check). A failed probe is an
    /// `Err`, never `installed: false`.
    pub installed: bool,
    /// `<data_dir>/fonts` — where the pack lives / will be installed.
    pub fonts_dir: String,
    /// `<data_dir>/fonts/DroidNaskh-Regular.ttf`.
    pub font_path: String,
    pub file_name: String,
    pub download_url: String,
    pub download_bytes: u64,
    pub license: String,
    pub sha256: String,
}

/// Outcome of an install attempt that reached the engine.
#[derive(Debug, Clone, Serialize)]
pub struct ArabicFontInstall {
    pub status: ArabicFontStatus,
    /// Engine's own success line (e.g. `arabic: installed …`).
    pub message: String,
}

/// `<data_dir>/fonts`, created if needed. Creating it up front keeps
/// the probe's `--dir` (and the child working directory) valid on a
/// fresh install, and is where a portable run keeps the font.
pub fn fonts_dir(data_dir: &Path) -> Result<PathBuf, String> {
    let dir = data_dir.join("fonts");
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("cannot create fonts folder {}: {e}", dir.display()))?;
    security::absolutize_dir(&dir, false)
}

fn status_from(installed: bool, fonts_dir: &Path) -> ArabicFontStatus {
    ArabicFontStatus {
        installed,
        fonts_dir: fonts_dir.display().to_string(),
        font_path: fonts_dir.join(ARABIC_FONT_FILE).display().to_string(),
        file_name: ARABIC_FONT_FILE.to_string(),
        download_url: ARABIC_FONT_URL.to_string(),
        download_bytes: ARABIC_FONT_BYTES,
        license: ARABIC_FONT_LICENSE.to_string(),
        sha256: ARABIC_FONT_SHA256.to_string(),
    }
}

/// Parse `setup --fonts list` stdout for the arabic pack.
/// Returns `Err` when the arabic line is missing or unrecognisable —
/// a probe we cannot read must surface as an error state in the UI,
/// never as "not installed".
pub fn parse_arabic_installed(list_stdout: &str) -> Result<bool, String> {
    for line in list_stdout.lines() {
        let mut fields = line.split_whitespace();
        if fields.next() != Some(ARABIC_PACK) {
            continue;
        }
        if line.contains("[installed]") {
            return Ok(true);
        }
        if line.contains("[not installed]") {
            return Ok(false);
        }
        return Err(format!(
            "could not parse Arabic font status from engine output: {line:?}"
        ));
    }
    Err(format!(
        "engine font list did not mention the {ARABIC_PACK} pack: {list_stdout:?}"
    ))
}

/// Probe the Arabic font state. Always offline
/// ([`NetworkPolicy::ForceOffline`]), whatever the Settings toggle.
pub fn arabic_font_status(engine: &Engine, data_dir: &Path) -> Result<ArabicFontStatus, String> {
    let dir = fonts_dir(data_dir)?;
    let argv = font_list_argv(&dir.display().to_string());
    let out = engine.run_with_policy(&argv, QUICK_TIMEOUT, NetworkPolicy::ForceOffline)?;
    if !out.status.success() {
        return Err(format!(
            "Arabic font check failed (exit {}): {}",
            out.status,
            out.error_detail()
        ));
    }
    out.ensure_stdout_complete("Arabic font check")?;
    let installed = parse_arabic_installed(&out.stdout)?;
    Ok(status_from(installed, &dir))
}

fn run_install(
    engine: &Engine,
    data_dir: &Path,
    from_dir: Option<&Path>,
    policy: NetworkPolicy,
    timeout: Duration,
) -> Result<ArabicFontInstall, String> {
    let dir = fonts_dir(data_dir)?;
    let from = match from_dir {
        Some(from) => Some(security::absolutize_dir(from, false)?),
        None => None,
    };
    let argv = font_install_argv(
        &dir.display().to_string(),
        from.as_deref().map(|p| p.display().to_string()).as_deref(),
    );
    let out = engine.run_with_policy(&argv, timeout, policy)?;
    if !out.status.success() {
        return Err(format!(
            "Arabic font install failed (exit {}): {}",
            out.status,
            out.error_detail()
        ));
    }
    let message = out.stdout.trim().to_string();
    // Trust the probe, not the install line: re-check through
    // `setup --fonts list` (offline) before reporting success.
    let status = arabic_font_status(engine, data_dir)?;
    if !status.installed {
        return Err(format!(
            "engine reported success ({message}) but the Arabic font still \
             probes as not installed in {}",
            status.fonts_dir
        ));
    }
    Ok(ArabicFontInstall { status, message })
}

/// Install from a user-chosen folder, fully offline. The folder must
/// contain `DroidNaskh-Regular.ttf` with the pinned SHA-256; the
/// engine verifies it and installs nothing on mismatch (exit 4).
pub fn install_arabic_from_folder(
    engine: &Engine,
    data_dir: &Path,
    from_dir: &Path,
) -> Result<ArabicFontInstall, String> {
    run_install(
        engine,
        data_dir,
        Some(from_dir),
        NetworkPolicy::ForceOffline,
        QUICK_TIMEOUT,
    )
}

/// Install by download. `confirmed` is the explicit per-operation
/// consent from the UI dialog (what downloads, from where, and the
/// equal offline alternative are shown there); without it this
/// refuses before any spawn. Consent covers this one download only —
/// the standing Settings network policy is untouched.
pub fn install_arabic_network(
    engine: &Engine,
    data_dir: &Path,
    confirmed: bool,
) -> Result<ArabicFontInstall, String> {
    if !confirmed {
        return Err(
            "Arabic font download requires explicit confirmation; refusing to use the network"
                .to_string(),
        );
    }
    run_install(
        engine,
        data_dir,
        None,
        NetworkPolicy::ConsentedDownload,
        DOWNLOAD_TIMEOUT,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    // Captured shape, v0.3.0 `setup --fonts list --dir DIR` (stdout).
    const LIST_NOT_INSTALLED: &str = "Font pack folder: /tmp/data/fonts\n  japanese  Kosugi-Regular.ttf                  [not installed] (Apache-2.0) - Kosugi Regular: Japanese kana and JIS kanji\n  arabic    DroidNaskh-Regular.ttf              [not installed] (Apache-2.0) - Droid Naskh Regular: Arabic script\n  math      STIXTwoMath-Regular.otf             [not installed] (OFL-1.1) - STIX Two Math: OpenType MATH font with CFF outlines\nGroups:\n  cjk       japanese, chinese, korean\n  hangul    korean\n  all       every pack\n";
    const LIST_INSTALLED: &str = "Font pack folder: /tmp/data/fonts\n  arabic    DroidNaskh-Regular.ttf              [installed] (Apache-2.0) - Droid Naskh Regular: Arabic script\n";

    #[test]
    fn list_output_parses_installed_and_absent() {
        assert!(!parse_arabic_installed(LIST_NOT_INSTALLED).unwrap());
        assert!(parse_arabic_installed(LIST_INSTALLED).unwrap());
    }

    #[test]
    fn list_output_garbage_is_an_error_not_absent() {
        // A failed/unreadable probe must never read as "not installed".
        assert!(parse_arabic_installed("").is_err());
        assert!(parse_arabic_installed("Font pack folder: /tmp\n").is_err());
        assert!(parse_arabic_installed("  arabic    DroidNaskh-Regular.ttf  [???]\n").is_err());
    }

    #[test]
    fn network_install_refuses_without_confirmation() {
        // Nonexistent engine: a spawn error would prove the gate was
        // skipped; the confirmation error proves it ran first.
        let engine = Engine::from_path(PathBuf::from("/nonexistent/weavon"));
        let dir = tempfile::tempdir().unwrap();
        let err = install_arabic_network(&engine, dir.path(), false).unwrap_err();
        assert!(err.contains("explicit confirmation"), "{err}");
    }

    #[test]
    fn fonts_dir_is_data_dir_fonts_and_created() {
        let dir = tempfile::tempdir().unwrap();
        let fonts = fonts_dir(dir.path()).unwrap();
        assert!(fonts.is_dir());
        assert!(fonts.ends_with("fonts"));
        assert!(fonts.is_absolute());
    }

    #[test]
    fn status_carries_download_facts_for_the_consent_dialog() {
        let status = status_from(false, Path::new("/tmp/data/fonts"));
        assert_eq!(status.file_name, "DroidNaskh-Regular.ttf");
        assert_eq!(status.download_bytes, 91_340);
        assert!(
            status
                .download_url
                .starts_with("https://raw.githubusercontent.com/google/fonts/")
        );
        assert!(status.download_url.ends_with("/DroidNaskh-Regular.ttf"));
        // Built with join, so the separator is the platform's own.
        assert_eq!(
            status.font_path,
            Path::new("/tmp/data/fonts")
                .join("DroidNaskh-Regular.ttf")
                .display()
                .to_string()
        );
    }
}
