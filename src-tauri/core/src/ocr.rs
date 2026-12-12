//! OCR via an external, locally installed engine (Tesseract).
//!
//! The pinned Weavon engine (v0.3.0) has NO built-in OCR: its
//! `extract` command accepts `--ocr CMD` and delegates to an external
//! command (verified against the sidecar `--help-all` output and
//! `documentation/ENGINE_AUDIT.md`). This module therefore detects and drives a
//! local Tesseract install and NEVER claims OCR works when none is
//! present: [`ocr_diagnostics`] reports `available: false` with a
//! reason on machines without one. Documents are never sent to any
//! external service; OCR runs entirely on-device.
//!
//! Detection looks on `PATH` first, then in the common Windows install
//! locations of the UB Mannheim Tesseract builds
//! (`%ProgramFiles%\Tesseract-OCR`, `%ProgramFiles(x86)%\Tesseract-OCR`,
//! `%LOCALAPPDATA%\Programs\Tesseract-OCR`), because that installer
//! historically does not add itself to `PATH`. We deliberately do not
//! bundle a Tesseract binary: it would add tens of MB plus its own
//! third-party notice/licence obligations, so the app guides the user
//! to install it instead (see the OCR page setup card).
//!
//! Spawning is argv-only with the same stream caps / timeout handling
//! as [`crate::engine`]; the binary is located by scanning directories,
//! never by a shell lookup.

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

/// Common Windows install directories for the UB Mannheim Tesseract
/// builds, derived from the given environment values. Pure (takes the
/// values instead of reading the environment) so it is unit-testable on
/// every platform.
pub fn windows_candidate_dirs(
    program_files: Option<&Path>,
    program_files_x86: Option<&Path>,
    local_app_data: Option<&Path>,
) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(pf) = program_files {
        dirs.push(pf.join("Tesseract-OCR"));
    }
    if let Some(pf86) = program_files_x86 {
        dirs.push(pf86.join("Tesseract-OCR"));
    }
    if let Some(lad) = local_app_data {
        dirs.push(lad.join("Programs").join("Tesseract-OCR"));
    }
    dirs
}

/// Directories searched for OCR binaries: `PATH` entries first, then
/// (on Windows) the common Tesseract install locations.
fn search_dirs() -> Vec<PathBuf> {
    #[allow(unused_mut)] // mutated only on Windows (install-location candidates)
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    #[cfg(windows)]
    {
        let pf = std::env::var_os("ProgramFiles").map(PathBuf::from);
        let pf86 = std::env::var_os("ProgramFiles(x86)").map(PathBuf::from);
        let lad = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        dirs.extend(windows_candidate_dirs(
            pf.as_deref(),
            pf86.as_deref(),
            lad.as_deref(),
        ));
    }
    dirs
}

/// Find `name` (or `name.exe`) in `dirs`, in order.
fn find_in_dirs(name: &str, dirs: &[PathBuf]) -> Option<PathBuf> {
    for dir in dirs {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate);
        }
        let exe = dir.join(format!("{name}.exe"));
        if exe.is_file() {
            return Some(exe);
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

/// Parse `tesseract --version` output: first non-empty line, e.g.
/// "tesseract 5.3.4". Some builds print it to stderr, so check both.
pub fn parse_version(stdout: &str, stderr: &str) -> Option<String> {
    stdout
        .lines()
        .chain(stderr.lines())
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(str::to_string)
}

/// Parse `tesseract --list-langs` output. Format:
/// `List of available languages in "..." (3):` followed by one language
/// code per line. Some builds print the list to stderr instead of
/// stdout, so both streams are considered; the header line and any
/// line that is not a plausible language code are skipped.
pub fn parse_list_langs(stdout: &str, stderr: &str) -> Vec<String> {
    let mut langs: Vec<String> = Vec::new();
    for line in stdout.lines().chain(stderr.lines()) {
        let code = line.trim();
        if code.is_empty()
            || code.starts_with("List of available languages")
            || !code
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            continue;
        }
        if !langs.iter().any(|l| l == code) {
            langs.push(code.to_string());
        }
    }
    langs
}

/// Validate a requested language spec (`eng`, `ara`, `ara+eng`, …)
/// against the installed languages. Each `+`-separated part must be a
/// short identifier and, when the installed list is known, installed.
pub fn validate_language(lang: &str, installed: &[String]) -> Result<(), String> {
    let lang = lang.trim();
    let parts: Vec<&str> = lang.split('+').collect();
    if lang.is_empty()
        || parts.iter().any(|p| {
            p.is_empty()
                || !p
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        })
    {
        return Err(format!(
            "invalid OCR language {lang:?}: use a short identifier such as \"eng\", \"ara\" or \"ara+eng\""
        ));
    }
    if !installed.is_empty() {
        for part in &parts {
            if !installed.iter().any(|l| l == part) {
                return Err(format!(
                    "OCR language {part:?} is not installed (available: {})",
                    installed.join(", ")
                ));
            }
        }
    }
    Ok(())
}

/// Detect an OCR engine in `dirs` and report version + languages.
/// Honest by construction: without a binary, `available` is false.
fn ocr_diagnostics_in(dirs: &[PathBuf]) -> OcrDiagnostics {
    let pdftotext_available = find_in_dirs("pdftotext", dirs).is_some();
    for name in OCR_BINARIES {
        if let Some(path) = find_in_dirs(name, dirs) {
            let version = run_capture(&path, &["--version".to_string()], QUICK_TIMEOUT)
                .ok()
                .and_then(|(out, err)| parse_version(&out, &err));
            let languages = run_capture(&path, &["--list-langs".to_string()], QUICK_TIMEOUT)
                .map(|(out, err)| parse_list_langs(&out, &err))
                .unwrap_or_default();
            return OcrDiagnostics {
                available: true,
                engine: Some(name.to_string()),
                version,
                languages,
                reason: format!("found {name} at {}", path.display()),
                path: Some(path.display().to_string()),
                pdftotext_available,
            };
        }
    }
    let pdftotext_note = if pdftotext_available {
        " pdftotext is present but only extracts embedded text from \
         born-digital PDFs; it is not OCR."
    } else {
        ""
    };
    OcrDiagnostics {
        available: false,
        engine: None,
        version: None,
        languages: Vec::new(),
        reason: format!(
            "no OCR engine found on PATH or in the common Tesseract install \
             locations (looked for: tesseract). Install Tesseract to enable \
             OCR.{pdftotext_note}"
        ),
        path: None,
        pdftotext_available,
    }
}

/// Detect an OCR engine on this machine (PATH + common Windows
/// Tesseract install locations).
pub fn ocr_diagnostics() -> OcrDiagnostics {
    ocr_diagnostics_in(&search_dirs())
}

/// Run OCR on one image file and return the recognized text.
/// Errors (not empty text) when no engine is present or the language is
/// unavailable. The image must exist; the language must be a short
/// identifier (`eng`, `ara`, `ara+eng`, …) — it is passed as a single
/// argv token, never interpolated into a shell string.
pub fn ocr_image_text(req: &OcrRequest) -> Result<String, String> {
    ocr_image_text_in(req, &search_dirs())
}

fn ocr_image_text_in(req: &OcrRequest, dirs: &[PathBuf]) -> Result<String, String> {
    let image = PathBuf::from(&req.image_path);
    security::validate_input_path(&image)?;
    let diag = ocr_diagnostics_in(dirs);
    if !diag.available {
        return Err(format!("OCR is not available: {}", diag.reason));
    }
    validate_language(&req.language, &diag.languages)?;
    let binary = diag
        .path
        .as_deref()
        .map(PathBuf::from)
        .ok_or_else(|| "OCR engine path missing from diagnostics".to_string())?;
    run_tesseract(&binary, &image, req.language.trim())
}

/// Run the detected Tesseract on one image file:
/// `tesseract IMAGE stdout -l LANG --psm 3` (stdout output, argv
/// only). Shared by image OCR and the scanned-PDF helper; the
/// caller validates the language against installed tessdata.
pub fn run_tesseract(binary: &Path, image: &Path, language: &str) -> Result<String, String> {
    let args: Vec<String> = vec![
        image.display().to_string(),
        "stdout".to_string(),
        "-l".to_string(),
        language.to_string(),
        "--psm".to_string(),
        "3".to_string(),
    ];
    let (stdout, _) = run_capture(binary, &args, OCR_TIMEOUT)?;
    Ok(stdout)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostics_reports_absence_honestly() {
        // Availability must match the binary's actual presence in the
        // searched directories (this VM has no tesseract).
        let dirs = search_dirs();
        let diag = ocr_diagnostics();
        assert_eq!(diag.available, find_in_dirs("tesseract", &dirs).is_some());
        if !diag.available {
            assert!(diag.engine.is_none());
            assert!(diag.path.is_none());
            assert!(diag.reason.contains("tesseract"));
        }
        assert_eq!(
            diag.pdftotext_available,
            find_in_dirs("pdftotext", &dirs).is_some()
        );
    }

    #[test]
    fn ocr_without_engine_errors_instead_of_faking_text() {
        let dir = std::env::temp_dir().join("weavon-gui-ocr-noengine");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("img.png");
        std::fs::write(&file, b"not a real png").unwrap();
        // Empty search dirs: no engine can be found.
        let err = ocr_image_text_in(
            &OcrRequest {
                image_path: file.display().to_string(),
                language: "eng".to_string(),
            },
            &[],
        )
        .unwrap_err();
        assert!(err.contains("OCR is not available"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn windows_candidate_dirs_cover_common_installs() {
        let dirs = windows_candidate_dirs(
            Some(Path::new(r"C:\Program Files")),
            Some(Path::new(r"C:\Program Files (x86)")),
            Some(Path::new(r"C:\Users\a\AppData\Local")),
        );
        assert_eq!(dirs.len(), 3);
        assert!(dirs[0].ends_with("Tesseract-OCR"));
        assert!(dirs[1].ends_with("Tesseract-OCR"));
        assert!(dirs[2].ends_with(Path::new("Programs").join("Tesseract-OCR")));
        assert!(windows_candidate_dirs(None, None, None).is_empty());
    }

    #[test]
    fn parse_list_langs_handles_header_and_stderr() {
        let out = "List of available languages in \"C:/tessdata\" (3):\nara\neng\nosd\n";
        assert_eq!(parse_list_langs(out, ""), vec!["ara", "eng", "osd"]);
        // Some builds print to stderr; duplicates are collapsed.
        assert_eq!(
            parse_list_langs("", "List of available languages (2):\neng\neng\n"),
            vec!["eng"]
        );
        assert!(parse_list_langs("", "").is_empty());
    }

    #[test]
    fn parse_version_takes_first_line() {
        assert_eq!(
            parse_version("tesseract 5.3.4\n leptonica-1.84.1\n", ""),
            Some("tesseract 5.3.4".to_string())
        );
        assert_eq!(
            parse_version("", "tesseract 5.5.0\n"),
            Some("tesseract 5.5.0".to_string())
        );
        assert_eq!(parse_version("", ""), None);
    }

    #[test]
    fn validate_language_accepts_compound_and_rejects_missing() {
        let installed = vec!["ara".to_string(), "eng".to_string(), "osd".to_string()];
        assert!(validate_language("eng", &installed).is_ok());
        assert!(validate_language("ara+eng", &installed).is_ok());
        assert!(validate_language("fra", &installed).is_err());
        assert!(validate_language("ara+fra", &installed).is_err());
        assert!(validate_language("eng; rm -rf /", &installed).is_err());
        assert!(validate_language("", &installed).is_err());
        assert!(validate_language("ara+", &installed).is_err());
        // Unknown installed list: charset check still applies.
        assert!(validate_language("ara+eng", &[]).is_ok());
    }

    /// End-to-end against a fake `tesseract` executable: detection,
    /// version/language parsing, compound-language OCR invocation and
    /// missing-language rejection. (No real Tesseract on this VM, so
    /// real-engine OCR remains pending a Windows run.)
    #[cfg(unix)]
    #[test]
    fn fake_tesseract_end_to_end() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("weavon-gui-ocr-fake-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let fake = dir.join("tesseract");
        std::fs::write(
            &fake,
            "#!/bin/sh\n\
             if [ \"$1\" = \"--version\" ]; then echo \"tesseract 5.3.4\"; echo \" leptonica-1.84.1\"; exit 0; fi\n\
             if [ \"$1\" = \"--list-langs\" ]; then printf 'List of available languages (3):\\nara\\neng\\nosd\\n'; exit 0; fi\n\
             echo \"OCR-ARGS: $*\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let img = dir.join("img.png");
        std::fs::write(&img, b"fake png").unwrap();
        let dirs = vec![dir.clone()];

        let diag = ocr_diagnostics_in(&dirs);
        assert!(diag.available);
        assert_eq!(diag.version.as_deref(), Some("tesseract 5.3.4"));
        assert_eq!(diag.languages, vec!["ara", "eng", "osd"]);
        assert_eq!(
            diag.path.as_deref(),
            Some(fake.display().to_string().as_str())
        );

        let text = ocr_image_text_in(
            &OcrRequest {
                image_path: img.display().to_string(),
                language: "ara+eng".to_string(),
            },
            &dirs,
        )
        .unwrap();
        assert!(text.contains("-l ara+eng"), "{text}");
        assert!(text.contains("--psm 3"), "{text}");

        let err = ocr_image_text_in(
            &OcrRequest {
                image_path: img.display().to_string(),
                language: "fra".to_string(),
            },
            &dirs,
        )
        .unwrap_err();
        assert!(err.contains("not installed"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
