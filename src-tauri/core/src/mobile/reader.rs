//! Mobile reading sessions and export requests (core level).
//!
//! A reading session is the persisted "where was I" state of a
//! document on the phone: document + position + progress, stored as
//! JSON (in the SQLite `settings` table or a dedicated table — the
//! storage decision belongs to the Android shell; this module only
//! defines the shape and its validation).
//!
//! Export requests are validated against the engine's discovered
//! output formats (`Capabilities.output_formats`), reusing the same
//! capability-list rule as the share module: an empty list is an
//! error, never a wildcard.
//!
//! On-device *rendering* (turning a document into pixels on the
//! phone screen) is PENDING-DEVICE-VERIFICATION: the desktop render
//! path (`documents::render_markdown_text`) needs the engine binary,
//! which does not run on Android. The reader UI will render from the
//! converted HTML/markdown text until a mobile rendering path is
//! verified on a real device.

use crate::security::default_output_path;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Position inside a document. `scroll_fraction` is 0.0 (top) to 1.0
/// (bottom); `page` and `heading_id` are set when the reader knows
/// them (paginated / structured formats), otherwise `None`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadingPosition {
    pub page: Option<u32>,
    pub scroll_fraction: f32,
    pub heading_id: Option<String>,
}

impl ReadingPosition {
    pub fn new(scroll_fraction: f32) -> Result<Self, String> {
        if !(0.0..=1.0).contains(&scroll_fraction) || scroll_fraction.is_nan() {
            return Err(format!(
                "scroll fraction must be between 0.0 and 1.0, got {scroll_fraction}"
            ));
        }
        Ok(ReadingPosition {
            page: None,
            scroll_fraction,
            heading_id: None,
        })
    }
}

/// Persisted reading state for one document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReadingSession {
    /// Stable document id (library item id when the document is in
    /// the library).
    pub document_id: String,
    /// Path or content-URI string of the document as stored on device.
    pub document_path: String,
    pub position: ReadingPosition,
    /// ISO-8601 UTC time of the last update.
    pub updated_at: String,
}

impl ReadingSession {
    pub fn new(document_id: &str, document_path: &str, updated_at: &str) -> Self {
        ReadingSession {
            document_id: document_id.to_string(),
            document_path: document_path.to_string(),
            position: ReadingPosition {
                page: None,
                scroll_fraction: 0.0,
                heading_id: None,
            },
            updated_at: updated_at.to_string(),
        }
    }

    /// Reading progress as a percentage (0–100), from the scroll fraction.
    pub fn progress_percent(&self) -> f32 {
        self.position.scroll_fraction * 100.0
    }

    /// Move the reading position, updating the timestamp.
    pub fn update_position(&mut self, position: ReadingPosition, updated_at: &str) {
        self.position = position;
        self.updated_at = updated_at.to_string();
    }

    pub fn to_json(&self) -> Result<String, String> {
        serde_json::to_string(self).map_err(|e| format!("cannot serialize reading session: {e}"))
    }

    pub fn from_json(json: &str) -> Result<Self, String> {
        serde_json::from_str(json).map_err(|e| format!("cannot parse reading session: {e}"))
    }
}

/// A request to export a document to another format on the phone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportRequest {
    pub document_path: String,
    pub to_format: String,
    /// Explicit output path; when `None`, the output goes next to the
    /// input with the input's stem and the target extension.
    pub output_path: Option<String>,
}

/// A validated export request with a resolved output path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedExport {
    pub document_path: PathBuf,
    pub to_format: String,
    pub output_path: PathBuf,
}

/// Validate an export request against the engine's discovered output
/// formats. `allowed_output_formats` must be `Capabilities.output_formats`;
/// an empty list is an error (see module docs).
pub fn validate_export(
    request: &ExportRequest,
    allowed_output_formats: &[String],
) -> Result<ValidatedExport, String> {
    if allowed_output_formats.is_empty() {
        return Err(
            "engine output formats unknown; run capability discovery before validating an export"
                .to_string(),
        );
    }
    if request.document_path.is_empty() || request.document_path.contains('\0') {
        return Err(format!(
            "invalid document path: {:?}",
            request.document_path
        ));
    }
    if !allowed_output_formats
        .iter()
        .any(|f| f == &request.to_format)
    {
        return Err(format!(
            "format {:?} is not in the engine's output formats",
            request.to_format
        ));
    }
    let document_path = PathBuf::from(&request.document_path);
    let output_path = match &request.output_path {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => default_output_path(&document_path, &request.to_format, None),
    };
    if output_path == document_path {
        return Err("output path must not be the same file as the input".to_string());
    }
    Ok(ValidatedExport {
        document_path,
        to_format: request.to_format.clone(),
        output_path,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn formats(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn session_progress_and_position_update() {
        let mut s = ReadingSession::new("lib-1", "/docs/note.md", "2026-12-06T19:00:00Z");
        assert_eq!(s.progress_percent(), 0.0);
        let pos = ReadingPosition {
            page: Some(3),
            scroll_fraction: 0.5,
            heading_id: Some("intro".to_string()),
        };
        s.update_position(pos, "2026-12-06T19:30:00Z");
        assert_eq!(s.progress_percent(), 50.0);
        assert_eq!(s.updated_at, "2026-12-06T19:30:00Z");
        let json = s.to_json().unwrap();
        assert_eq!(ReadingSession::from_json(&json).unwrap(), s);
    }

    #[test]
    fn scroll_fraction_bounds_enforced() {
        assert!(ReadingPosition::new(0.0).is_ok());
        assert!(ReadingPosition::new(1.0).is_ok());
        assert!(ReadingPosition::new(-0.1).is_err());
        assert!(ReadingPosition::new(1.1).is_err());
        assert!(ReadingPosition::new(f32::NAN).is_err());
    }

    #[test]
    fn export_validates_against_engine_output_formats() {
        let req = ExportRequest {
            document_path: "/docs/note.md".to_string(),
            to_format: "pdf".to_string(),
            output_path: None,
        };
        let v = validate_export(&req, &formats(&["html", "pdf", "docx"])).unwrap();
        assert_eq!(v.output_path, PathBuf::from("/docs/note.pdf"));
        assert_eq!(v.to_format, "pdf");
    }

    #[test]
    fn export_rejects_unknown_format_and_empty_capabilities() {
        let req = ExportRequest {
            document_path: "/docs/note.md".to_string(),
            to_format: "epub".to_string(),
            output_path: None,
        };
        let err = validate_export(&req, &formats(&["html", "pdf"])).unwrap_err();
        assert!(err.contains("not in the engine's output formats"), "{err}");
        assert!(validate_export(&req, &[]).is_err());
        let same = ExportRequest {
            document_path: "/docs/out.pdf".to_string(),
            to_format: "pdf".to_string(),
            output_path: Some("/docs/out.pdf".to_string()),
        };
        assert!(validate_export(&same, &formats(&["pdf"])).is_err());
    }
}
