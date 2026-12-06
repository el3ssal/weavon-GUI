//! PDF compression / encryption evaluation — EVALUATION ONLY.
//!
//! Findings (2026-12-06, verified against the real binary and this VM):
//! - Weavon v0.2.0 has NO PDF compression or encryption flags:
//!   `weavon --help` and `weavon build --help` list only
//!   `--pdf-engine=embedded`, `--pdf-preset`, `--pdf-standard`,
//!   `--pdf-fallback`. There is no `--pdf-compress`, `--pdf-encrypt`,
//!   `--pdf-password` or similar. The embedded PDF writer produces
//!   uncompressed, unencrypted PDF 1.7 (verified by a real md→PDF run
//!   in the Phase 0 audit).
//! - No local tool exists on this VM either: `qpdf`, `gs`
//!   (Ghostscript), `mutool`, `pdftk` — none found on PATH.
//! - Therefore NO compression/encryption code is implemented: there is
//!   nothing verified to drive, and shelling out to an unverified tool
//!   would be inventing a capability. [`pdf_diagnostics`] reports the
//!   honest state, and the full write-up lives in `docs/PDF_EVAL.md`.
//!
//! What a future implementation needs (recorded, not attempted here):
//! 1. Pick ONE tool (qpdf is the usual choice: lossless compression,
//!    AES-256 encryption, well-maintained) and pin a version with a
//!    checksum, bundled or detected like the Weavon engine.
//! 2. Verify its exact CLI on the target OS (Windows qpdf builds
//!    exist) with real PDFs, including password handling: the password
//!    must be passed via a file/stdin or argv only as a last resort and
//!    NEVER logged.
//! 3. Re-check Weavon releases: if the embedded writer gains
//!    compression/encryption flags, prefer the engine path and record
//!    the version it appeared in.

use crate::engine::Engine;
use crate::models::PdfDiagnostics;

/// Local tools that could compress/encrypt PDFs (checked on PATH).
pub const PDF_TOOLS: &[&str] = &["qpdf", "gs", "mutool", "pdftk"];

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

/// Evaluate PDF compression/encryption support: the engine's PDF
/// capability (embedded writer exists, but with no compress/encrypt
/// flags) plus any local tools found on PATH.
pub fn pdf_diagnostics(engine: &Engine) -> PdfDiagnostics {
    let tools: Vec<String> = PDF_TOOLS
        .iter()
        .filter(|name| find_on_path(name).is_some())
        .map(|s| s.to_string())
        .collect();
    // The embedded PDF engine exists when the binary answers --version.
    let engine_pdf = engine.version().is_ok();
    let compress_available = !tools.is_empty();
    let encrypt_available = !tools.is_empty();
    let reason = if tools.is_empty() {
        "no PDF compression/encryption available: Weavon v0.2.0 has no \
         compress/encrypt flags (verified from --help and build --help), and no \
         local tool (qpdf, gs, mutool, pdftk) is installed on this machine. \
         See docs/PDF_EVAL.md."
            .to_string()
    } else {
        "local PDF tool(s) found, but no compression/encryption command is \
         wired yet: the tools were only detected, not verified end-to-end. \
         See docs/PDF_EVAL.md."
            .to_string()
    };
    PdfDiagnostics {
        compress_available,
        encrypt_available,
        engine_pdf,
        tools,
        reason,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostics_reports_absence_honestly_on_this_vm() {
        let engine = Engine::from_path(std::path::PathBuf::from("/nonexistent/weavon"));
        let diag = pdf_diagnostics(&engine);
        assert!(!diag.engine_pdf);
        assert_eq!(
            diag.compress_available,
            PDF_TOOLS.iter().any(|n| find_on_path(n).is_some())
        );
        if !diag.compress_available {
            assert!(
                diag.reason
                    .contains("no PDF compression/encryption available")
            );
        }
    }
}
