//! Camera-scan sessions (Android camera scanner).
//!
//! Pure session types + the scan pipeline state machine. This module
//! never touches a camera directly:
//!
//! - Real-device camera capture is PENDING-DEVICE-VERIFICATION: the
//!   Android shell will feed captured images in as [`ScanImage`]
//!   metadata via [`ScanSession::add_page`].
//! - OCR is done through the small [`OcrEngine`] trait defined here.
//!   [`TesseractOcrEngine`] wires it to the real OCR adapter in
//!   `crate::ocr` (Phase 3): page file names resolve inside one
//!   session directory, and the adapter's honest diagnostics apply
//!   (no engine installed → a clear error, never faked text).
//!   Tests use [`StubOcrEngine`] where the real adapter is not the
//!   subject under test.
//!
//! Pipeline state machine (strict forward order, one re-run allowed):
//! ```text
//! captured → preprocessed → ocr → reviewed → saved
//!                        ↑_________|
//!                   (re-run OCR from reviewed)
//! ```

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Rotations a scanned page may carry. Anything else is rejected.
pub const ALLOWED_ROTATIONS_DEGREES: [u16; 4] = [0, 90, 180, 270];

/// OCR engine interface for the scan pipeline.
///
/// Implementors wrap the real engine (Worker A's `ocr` module). The
/// trait takes only image metadata here because the bytes themselves
/// live with the Android shell / the OCR adapter; a future revision
/// can pass a path or byte buffer once the adapter's intake shape is
/// settled.
pub trait OcrEngine {
    /// Human-readable engine name, e.g. `tesseract` or `stub`.
    fn engine_name(&self) -> &'static str;
    /// Extract text from one scanned page image.
    fn ocr(&self, image: &ScanImage) -> Result<String, String>;
}

/// Test/placeholder OCR engine that always returns fixed text.
pub struct StubOcrEngine {
    /// Text returned for every image.
    pub text: String,
}

impl StubOcrEngine {
    pub fn new(text: &str) -> Self {
        Self {
            text: text.to_string(),
        }
    }
}

impl OcrEngine for StubOcrEngine {
    fn engine_name(&self) -> &'static str {
        "stub"
    }

    fn ocr(&self, _image: &ScanImage) -> Result<String, String> {
        Ok(self.text.clone())
    }
}

/// OCR engine backed by the real OCR adapter (`crate::ocr`, Phase 3).
///
/// Each page's `file_name` resolves inside one session directory
/// (`base_dir`); the name must be a single plain file name — no
/// separators, no `..`, never absolute — so a crafted scan session
/// cannot make the adapter read outside the session folder.
/// `language` is the Tesseract language tag (`eng`, `ara`, …).
/// When no OCR engine is installed, `ocr` fails with the adapter's
/// honest diagnostics error instead of returning faked text.
pub struct TesseractOcrEngine {
    pub base_dir: PathBuf,
    pub language: String,
}

impl TesseractOcrEngine {
    pub fn new(base_dir: &Path, language: &str) -> Self {
        Self {
            base_dir: base_dir.to_path_buf(),
            language: language.to_string(),
        }
    }

    /// Resolve a page image name to a path inside `base_dir`.
    fn resolve(&self, image: &ScanImage) -> Result<PathBuf, String> {
        use std::path::Component;
        let path = Path::new(&image.file_name);
        let mut comps = path.components();
        match comps.next() {
            Some(Component::Normal(_)) if comps.next().is_none() => {}
            _ => {
                return Err(format!(
                    "unsafe scan image file name {:?}: must be a plain file name inside the session folder",
                    image.file_name
                ));
            }
        }
        Ok(self.base_dir.join(path))
    }
}

impl OcrEngine for TesseractOcrEngine {
    fn engine_name(&self) -> &'static str {
        "tesseract"
    }

    fn ocr(&self, image: &ScanImage) -> Result<String, String> {
        let path = self.resolve(image)?;
        crate::ocr::ocr_image_text(&crate::models::OcrRequest {
            image_path: path.display().to_string(),
            language: self.language.clone(),
        })
    }
}

/// Metadata of one captured image (the bytes stay with the caller).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanImage {
    /// Display name of the captured image, e.g. `scan-001.jpg`.
    pub file_name: String,
    /// MIME type, e.g. `image/jpeg`.
    pub mime_type: String,
    /// Size in bytes.
    pub size_bytes: u64,
    pub width_px: u32,
    pub height_px: u32,
    /// Rotation applied at capture, in degrees (0/90/180/270).
    pub rotation_degrees: u16,
    /// ISO-8601 UTC capture time.
    pub captured_at: String,
}

/// A crop rectangle in image pixels (origin: top-left).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CropRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl CropRect {
    /// Validate the crop against the image: positive area, fully
    /// inside the image bounds.
    pub fn validate_against(&self, image: &ScanImage) -> Result<(), String> {
        if self.width == 0 || self.height == 0 {
            return Err("crop rectangle must have a positive area".to_string());
        }
        if self.x.saturating_add(self.width) > image.width_px
            || self.y.saturating_add(self.height) > image.height_px
        {
            return Err(format!(
                "crop {:?} exceeds image bounds {}x{}",
                self, image.width_px, image.height_px
            ));
        }
        Ok(())
    }
}

/// One page of a scan session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanPage {
    pub id: String,
    pub image: ScanImage,
    /// Optional user crop, validated against the image.
    pub crop: Option<CropRect>,
    /// OCR text, once the page has been through the `ocr` stage.
    pub ocr_text: Option<String>,
    /// Job id of the OCR job that produced `ocr_text`, when the OCR
    /// adapter runs as a background job (Worker A's `ocr` module).
    pub ocr_job_id: Option<String>,
}

/// Pipeline stage of a scan session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScanStatus {
    Captured,
    Preprocessed,
    Ocr,
    Reviewed,
    Saved,
}

impl ScanStatus {
    /// The next stage in the forward pipeline, if any.
    pub fn next(self) -> Option<ScanStatus> {
        match self {
            ScanStatus::Captured => Some(ScanStatus::Preprocessed),
            ScanStatus::Preprocessed => Some(ScanStatus::Ocr),
            ScanStatus::Ocr => Some(ScanStatus::Reviewed),
            ScanStatus::Reviewed => Some(ScanStatus::Saved),
            ScanStatus::Saved => None,
        }
    }

    /// Whether a transition to `next` is allowed: strictly forward,
    /// plus `reviewed → ocr` to re-run OCR after review.
    pub fn can_transition_to(self, next: ScanStatus) -> bool {
        self.next() == Some(next) || (self == ScanStatus::Reviewed && next == ScanStatus::Ocr)
    }
}

/// A camera-scan session: the pages plus the pipeline stage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanSession {
    pub id: String,
    pub created_at: String,
    pub pages: Vec<ScanPage>,
    pub status: ScanStatus,
    /// Job id of the session-level OCR job, when the OCR adapter
    /// runs as a background job (Worker A's `ocr` module).
    pub ocr_job_id: Option<String>,
}

/// Validate a rotation value (must be 0/90/180/270).
pub fn validate_rotation(degrees: u16) -> Result<(), String> {
    if ALLOWED_ROTATIONS_DEGREES.contains(&degrees) {
        Ok(())
    } else {
        Err(format!(
            "rotation must be one of {ALLOWED_ROTATIONS_DEGREES:?} degrees, got {degrees}"
        ))
    }
}

impl ScanSession {
    pub fn new(id: &str, created_at: &str) -> Self {
        ScanSession {
            id: id.to_string(),
            created_at: created_at.to_string(),
            pages: Vec::new(),
            status: ScanStatus::Captured,
            ocr_job_id: None,
        }
    }

    /// Add a page. Only allowed while the session is `captured`
    /// (pages are fixed before preprocessing starts).
    pub fn add_page(&mut self, page: ScanPage) -> Result<(), String> {
        if self.status != ScanStatus::Captured {
            return Err(format!(
                "cannot add pages while session is {:?}",
                self.status
            ));
        }
        validate_rotation(page.image.rotation_degrees)?;
        if let Some(crop) = &page.crop {
            crop.validate_against(&page.image)?;
        }
        if self.pages.iter().any(|p| p.id == page.id) {
            return Err(format!("duplicate page id: {:?}", page.id));
        }
        self.pages.push(page);
        Ok(())
    }

    /// Move to the next pipeline stage.
    pub fn advance(&mut self) -> Result<(), String> {
        let Some(next) = self.status.next() else {
            return Err("scan session is already saved; no further stage".to_string());
        };
        self.transition_to(next)
    }

    /// Move to `next`, enforcing the state machine.
    pub fn transition_to(&mut self, next: ScanStatus) -> Result<(), String> {
        if !self.status.can_transition_to(next) {
            return Err(format!(
                "invalid scan transition: {:?} → {next:?}",
                self.status
            ));
        }
        self.status = next;
        Ok(())
    }

    /// Record the OCR job id that will produce (or produced) this
    /// session's OCR text. The job itself lives in Worker A's `ocr`
    /// module; this is only the linkage.
    pub fn link_ocr_job(&mut self, job_id: &str) {
        self.ocr_job_id = Some(job_id.to_string());
    }

    /// Run OCR over every page with `engine`. Only allowed in the
    /// `ocr` stage. Each page's `ocr_text` is filled; the caller then
    /// advances the session to `reviewed`.
    pub fn run_ocr(&mut self, engine: &dyn OcrEngine) -> Result<(), String> {
        if self.status != ScanStatus::Ocr {
            return Err(format!(
                "OCR requires the session to be in the ocr stage, not {:?}",
                self.status
            ));
        }
        if self.pages.is_empty() {
            return Err("cannot run OCR on a session with no pages".to_string());
        }
        for page in &mut self.pages {
            page.ocr_text = Some(engine.ocr(&page.image).map_err(|e| {
                format!(
                    "OCR failed for page {:?} ({}): {e}",
                    page.id,
                    engine.engine_name()
                )
            })?);
        }
        Ok(())
    }

    /// JSON representation (for persistence / debugging).
    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string(self).map_err(|e| format!("cannot serialize scan session: {e}"))
    }

    pub fn from_json(json: &str) -> Result<Self, String> {
        serde_json::from_str(json).map_err(|e| format!("cannot parse scan session: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(name: &str) -> ScanImage {
        ScanImage {
            file_name: name.to_string(),
            mime_type: "image/jpeg".to_string(),
            size_bytes: 1024,
            width_px: 1200,
            height_px: 1600,
            rotation_degrees: 0,
            captured_at: "2026-12-06T19:00:00Z".to_string(),
        }
    }

    fn page(id: &str) -> ScanPage {
        ScanPage {
            id: id.to_string(),
            image: image(&format!("{id}.jpg")),
            crop: None,
            ocr_text: None,
            ocr_job_id: None,
        }
    }

    fn session_with_pages() -> ScanSession {
        let mut s = ScanSession::new("scan-1", "2026-12-06T19:00:00Z");
        s.add_page(page("p1")).unwrap();
        s.add_page(page("p2")).unwrap();
        s
    }

    #[test]
    fn pipeline_advances_in_order_and_stops_at_saved() {
        let mut s = session_with_pages();
        assert_eq!(s.status, ScanStatus::Captured);
        s.advance().unwrap();
        assert_eq!(s.status, ScanStatus::Preprocessed);
        s.advance().unwrap();
        assert_eq!(s.status, ScanStatus::Ocr);
        s.advance().unwrap();
        assert_eq!(s.status, ScanStatus::Reviewed);
        s.advance().unwrap();
        assert_eq!(s.status, ScanStatus::Saved);
        assert!(s.advance().is_err());
    }

    #[test]
    fn invalid_transitions_rejected() {
        let mut s = session_with_pages();
        assert!(s.transition_to(ScanStatus::Reviewed).is_err());
        assert!(s.transition_to(ScanStatus::Captured).is_err());
        s.advance().unwrap(); // preprocessed
        assert!(s.transition_to(ScanStatus::Captured).is_err());
    }

    #[test]
    fn reviewed_can_rerun_ocr() {
        let mut s = session_with_pages();
        s.transition_to(ScanStatus::Preprocessed).unwrap();
        s.transition_to(ScanStatus::Ocr).unwrap();
        s.transition_to(ScanStatus::Reviewed).unwrap();
        s.transition_to(ScanStatus::Ocr).unwrap();
        assert_eq!(s.status, ScanStatus::Ocr);
    }

    #[test]
    fn pages_only_addable_while_captured() {
        let mut s = session_with_pages();
        s.advance().unwrap();
        assert!(s.add_page(page("p3")).is_err());
    }

    #[test]
    fn rotation_and_crop_validated() {
        let mut s = ScanSession::new("scan-2", "2026-12-06T19:00:00Z");
        let mut bad = page("bad-rot");
        bad.image.rotation_degrees = 45;
        assert!(s.add_page(bad).is_err());
        let mut bad_crop = page("bad-crop");
        bad_crop.crop = Some(CropRect {
            x: 1000,
            y: 0,
            width: 500,
            height: 100,
        });
        assert!(s.add_page(bad_crop).is_err());
        let mut ok_crop = page("ok-crop");
        ok_crop.crop = Some(CropRect {
            x: 100,
            y: 100,
            width: 500,
            height: 500,
        });
        ok_crop.image.rotation_degrees = 90;
        assert!(s.add_page(ok_crop).is_ok());
    }

    #[test]
    fn stub_ocr_fills_pages_in_ocr_stage() {
        let mut s = session_with_pages();
        let engine = StubOcrEngine::new("hello world");
        assert!(s.run_ocr(&engine).is_err(), "OCR before the ocr stage");
        s.transition_to(ScanStatus::Preprocessed).unwrap();
        s.transition_to(ScanStatus::Ocr).unwrap();
        s.run_ocr(&engine).unwrap();
        assert!(
            s.pages
                .iter()
                .all(|p| p.ocr_text.as_deref() == Some("hello world"))
        );
        s.link_ocr_job("job-123");
        assert_eq!(s.ocr_job_id.as_deref(), Some("job-123"));
    }

    #[test]
    fn session_json_round_trip() {
        let mut s = session_with_pages();
        s.transition_to(ScanStatus::Preprocessed).unwrap();
        let json = s.to_json().unwrap();
        let back = ScanSession::from_json(&json).unwrap();
        assert_eq!(back, s);
        assert!(ScanSession::from_json("not json").is_err());
    }

    #[test]
    fn tesseract_engine_rejects_unsafe_file_names() {
        let engine = TesseractOcrEngine::new(Path::new("/tmp/scan-session"), "eng");
        assert_eq!(engine.engine_name(), "tesseract");
        for bad in [
            "../secret.png",
            "sub/page.png",
            "/etc/passwd",
            "",
            ".",
            "..",
        ] {
            let img = image(bad);
            assert!(
                engine.ocr(&img).is_err(),
                "file name {bad:?} must be rejected"
            );
        }
        // A plain name is accepted for resolution (the adapter then
        // reports the missing engine / missing file honestly).
        let missing = image("page-1.png");
        let err = engine.ocr(&missing).unwrap_err();
        assert!(
            err.contains("does not exist") || err.contains("not available"),
            "unexpected error for a plain missing file: {err}"
        );
    }

    #[test]
    fn tesseract_engine_reports_unavailable_honestly() {
        // Tesseract is not installed on this VM: the wiring must surface
        // the adapter's honest diagnostics error, never faked OCR text.
        // The session pages are p1.jpg/p2.jpg, so those files must exist
        // for path validation to pass and the diagnostics error to surface.
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("p1.jpg"), b"not a real image").unwrap();
        std::fs::write(dir.path().join("p2.jpg"), b"not a real image").unwrap();
        let engine = TesseractOcrEngine::new(dir.path(), "eng");
        let mut s = session_with_pages();
        s.transition_to(ScanStatus::Preprocessed).unwrap();
        s.transition_to(ScanStatus::Ocr).unwrap();
        let err = s.run_ocr(&engine).unwrap_err();
        assert!(
            err.contains("not available"),
            "expected the honest unavailable-engine error, got: {err}"
        );
        assert!(s.pages.iter().all(|p| p.ocr_text.is_none()));
    }
}
