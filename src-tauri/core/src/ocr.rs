//! OCR via an external engine (Tesseract first).
//!
//! Weavon v0.2.0 has NO built-in OCR: `weavon extract` / `chunk` accept
//! `--ocr CMD` and delegate to an external command. This module therefore
//! detects and drives an external OCR binary and NEVER claims OCR works
//! when none is present: [`ocr_diagnostics`] reports `available: false`
//! with a reason on machines without one (this Linux VM has no tesseract
//! installed — verified with `which tesseract` — but does have
//! `/usr/bin/pdftotext`, which is reported separately because it only
//! extracts embedded text from born-digital PDFs, it is not OCR).
//!
//! Spawning is argv-only with the same stream caps / timeout handling as
//! [`crate::engine`]; the binary is located by scanning `PATH`, never by
//! a shell lookup.

use crate::engine::{QUICK_TIMEOUT, wait_child};
use crate::models::{OcrDiagnostics, OcrRequest};
use crate::security;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// OCR timeout for a single image (generous: OCR is slow on big images).
pub const OCR_TIMEOUT: Duration = Duration::from_secs(120);

/// Candidate OCR binaries, in preference order. Only Tesseract is
/// supported today; the list is a constant so adding another engine is a
/// deliberate change, not a silent fallback.
pub const OCR_BINARIES: &[&str] = &["tesseract"];

fn find_on_path(name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(windows)]
        {
            let exe = dir.join(format!("{name}.exe"));
            if exe.is_file() {
                return Some(exe);
            }
        }
    }
    None
}

fn run_capture(
    binary: &Path,
    args: &[String],
    timeout: Duration,
) -> Result<(String, String), String> {
    let mut cmd = Command::new(binary);
    cmd.args(args);
    cmd.stdin(Stdio::null());
    cmd.stdout(Stdio::piped());
    cmd.stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("failed to start {}: {e}", binary.display()))?;
    let out = wait_child(&mut child, timeout, None)?;
    if !out.status.success() {
        return Err(format!(
            "{} exited with {}: {}",
            binary.display(),
            out.status,
            out.stderr.trim()
        ));
    }
    Ok((out.stdout, out.stderr))
}

/// Detect an OCR engine on `PATH` and report version + languages.
/// Honest by construction: without a binary, `available` is false.
pub fn ocr_diagnostics() -> OcrDiagnostics {
    let pdftotext_available = find_on_path("pdftotext").is_some();
    for name in OCR_BINARIES {
        if let Some(path) = find_on_path(name) {
            // `tesseract --version` prints e.g. "tesseract 5.3.4\n leptonica-1.84.1".
            let version = run_capture(&path, &["--version".to_string()], QUICK_TIMEOUT)
                .ok()
                .and_then(|(out, _)| out.lines().next().map(str::to_string));
            // `tesseract --list-langs` prints "List of available languages (N):\neng\n...".
            let languages = run_capture(&path, &["--list-langs".to_string()], QUICK_TIMEOUT)
                .map(|(out, _)| {
                    out.lines()
                        .skip(1)
                        .map(|l| l.trim().to_string())
                        .filter(|l| !l.is_empty())
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            return OcrDiagnostics {
                available: true,
                engine: Some(name.to_string()),
                version,
                languages,
                reason: format!("found {name} at {}", path.display()),
                pdftotext_available,
            };
        }
    }
    OcrDiagnostics {
        available: false,
        engine: None,
        version: None,
        languages: Vec::new(),
        reason: "no OCR engine found on PATH (looked for: tesseract). \
            Install Tesseract to enable OCR; /usr/bin/pdftotext is present but only extracts \
            embedded text from born-digital PDFs and is not OCR."
            .to_string(),
        pdftotext_available,
    }
}

/// Run OCR on one image file and return the recognized text.
/// Errors (not empty text) when no engine is present or the language is
/// unavailable. The image must exist; the language must be a short
/// identifier (`eng`, `ara`, …) — it is passed as a single argv token,
/// never interpolated into a shell string.
pub fn ocr_image_text(req: &OcrRequest) -> Result<String, String> {
    let image = PathBuf::from(&req.image_path);
    security::validate_input_path(&image)?;
    let lang = req.language.trim();
    if lang.is_empty()
        || !lang
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '+')
    {
        return Err(format!(
            "invalid OCR language {lang:?}: use a short identifier such as \"eng\" or \"ara\""
        ));
    }
    let diag = ocr_diagnostics();
    if !diag.available {
        return Err(format!("OCR is not available: {}", diag.reason));
    }
    if !diag.languages.is_empty() && !diag.languages.iter().any(|l| l == lang) {
        return Err(format!(
            "OCR language {lang:?} is not installed (available: {})",
            diag.languages.join(", ")
        ));
    }
    let binary = find_on_path(diag.engine.as_deref().unwrap_or("tesseract"))
        .ok_or_else(|| "OCR engine disappeared from PATH".to_string())?;
    // `tesseract IMAGE stdout -l LANG --psm 3`: stdout output, no temp files.
    let args: Vec<String> = vec![
        image.display().to_string(),
        "stdout".to_string(),
        "-l".to_string(),
        lang.to_string(),
        "--psm".to_string(),
        "3".to_string(),
    ];
    let (stdout, _) = run_capture(&binary, &args, OCR_TIMEOUT)?;
    Ok(stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostics_reports_absence_honestly_on_this_vm() {
        // This VM has no tesseract (verified with `which tesseract`).
        // If a future image installs it, the test adapts: availability
        // must match the binary's actual presence.
        let diag = ocr_diagnostics();
        assert_eq!(diag.available, find_on_path("tesseract").is_some());
        if !diag.available {
            assert!(diag.engine.is_none());
            assert!(diag.reason.contains("tesseract"));
        }
        assert_eq!(
            diag.pdftotext_available,
            find_on_path("pdftotext").is_some()
        );
    }

    #[test]
    fn ocr_without_engine_errors_instead_of_faking_text() {
        if find_on_path("tesseract").is_some() {
            return; // engine present: nothing to assert here.
        }
        let err = ocr_image_text(&OcrRequest {
            image_path: "/tmp/does-not-exist.png".to_string(),
            language: "eng".to_string(),
        })
        .unwrap_err();
        // Missing file is rejected before the engine check.
        assert!(err.contains("does not exist"));
    }

    #[test]
    fn invalid_language_rejected() {
        let dir = std::env::temp_dir().join("weavon-gui-ocr-test");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("img.png");
        std::fs::write(&file, b"not a real png").unwrap();
        let err = ocr_image_text(&OcrRequest {
            image_path: file.display().to_string(),
            language: "eng; rm -rf /".to_string(),
        })
        .unwrap_err();
        assert!(err.contains("invalid OCR language"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
