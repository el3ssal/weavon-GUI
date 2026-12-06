//! TTS / translation evaluation — EVALUATION ONLY.
//!
//! Findings on this VM (2026-12-06, verified with `which`):
//! - No TTS engine is installed: `espeak`, `espeak-ng`, `festival`,
//!   `spd-say`, `say`, `pico2wave`, `flite` — none found on PATH.
//! - No offline translation pack or engine is installed either
//!   (no `trans`, `argos-translate`, `apertium`, `deepl` CLI).
//! - No TTS or translation code is implemented beyond this diagnostics
//!   function, because there is nothing verified working to drive:
//!   adding an untested engine call would be inventing a capability.
//!   The honest outcome is `available: false` with the reason, and the
//!   full write-up in `docs/TTS_TRANSLATION_EVAL.md`.
//!
//! What a future implementation needs (recorded, not attempted here):
//! 1. Pick ONE engine (e.g. eSpeak-NG for offline TTS) and verify it on
//!    the target OS (Windows: eSpeak-NG ships a Windows installer;
//!    SAPI is built into Windows but needs a native bridge).
//! 2. Drive it argv-only with a timeout, like `ocr.rs` does, writing
//!    audio to a temp file the user chose to export.
//! 3. For translation, pick an offline pack (Argos Translate models are
//!    downloadable per language pair) and pin + checksum the model
//!    files before any use; never send document text to an online
//!    translator without explicit user consent per document.

use crate::models::TtsDiagnostics;

/// Candidate local TTS binaries (checked on PATH, in order).
pub const TTS_BINARIES: &[&str] = &[
    "espeak-ng",
    "espeak",
    "festival",
    "spd-say",
    "say",
    "pico2wave",
    "flite",
];

/// Candidate offline translation tools (checked on PATH).
pub const TRANSLATION_BINARIES: &[&str] = &["argos-translate", "trans", "apertium"];

fn find_on_path(name: &str) -> Option<std::path::PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}

/// Evaluate what TTS / translation support exists on this machine.
/// Returns availability honestly; no synthesis or translation is
/// attempted, because no engine was found to drive.
pub fn tts_diagnostics() -> TtsDiagnostics {
    let engines: Vec<String> = TTS_BINARIES
        .iter()
        .filter(|name| find_on_path(name).is_some())
        .map(|s| s.to_string())
        .collect();
    let translation: Vec<String> = TRANSLATION_BINARIES
        .iter()
        .filter(|name| find_on_path(name).is_some())
        .map(|s| s.to_string())
        .collect();
    let available = !engines.is_empty();
    TtsDiagnostics {
        available,
        engines,
        reason: if available {
            "local TTS engine(s) found on PATH".to_string()
        } else {
            "no TTS engine found on PATH (checked: espeak-ng, espeak, festival, \
             spd-say, say, pico2wave, flite). TTS is evaluated, not available: \
             no synthesis is implemented because no engine was verified working. \
             See docs/TTS_TRANSLATION_EVAL.md."
                .to_string()
        },
        translation_available: !translation.is_empty(),
        translation_note: if translation.is_empty() {
            "no offline translation tool found on PATH (checked: argos-translate, \
             trans, apertium). No document text is sent to any online translator."
                .to_string()
        } else {
            format!(
                "offline translation tool(s) found: {} (not yet wired to a command)",
                translation.join(", ")
            )
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostics_reports_absence_honestly_on_this_vm() {
        let diag = tts_diagnostics();
        assert_eq!(
            diag.available,
            TTS_BINARIES.iter().any(|n| find_on_path(n).is_some())
        );
        if !diag.available {
            assert!(diag.reason.contains("no TTS engine found"));
            assert!(!diag.translation_available);
        }
    }
}
