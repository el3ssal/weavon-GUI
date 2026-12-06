//! Incoming-share handling (Android share sheet / share-in).
//!
//! Pure types + validation only: this module never touches the Android
//! intent system, the filesystem, or the network. The Android shell
//! (Tauri mobile, `MainActivity`) turns a received `ACTION_SEND` /
//! `ACTION_SEND_MULTIPLE` intent into a [`SharePayload`], calls
//! [`validate_share`], and then turns the result into library import
//! requests with [`to_library_import`].
//!
//! Validation rules:
//! - At least one file or a text payload must be present.
//! - At most [`MAX_SHARE_FILES`] files, each at most
//!   [`MAX_SHARE_FILE_BYTES`] bytes and non-empty.
//! - Every file's MIME type must map to a known document format
//!   ([`mime_to_format`]) and that format must be in the engine's
//!   discovered input formats (pass `Capabilities.input_formats`).
//!   An empty capability list is an error, not a wildcard: the caller
//!   must run capability discovery first, so a share is never accepted
//!   on a guess.
//! - File names are sanitized ([`sanitize_file_name`]): no path
//!   separators, no `..`, no NUL bytes, no absolute paths. A share
//!   carries a *display name*, never a path.

use std::path::{Path, PathBuf};

/// Maximum bytes accepted for a single shared file (100 MiB).
pub const MAX_SHARE_FILE_BYTES: u64 = 100 * 1024 * 1024;

/// Maximum number of files accepted in one share.
pub const MAX_SHARE_FILES: usize = 10;

/// Maximum characters accepted in a shared text payload.
pub const MAX_SHARE_TEXT_CHARS: usize = 100_000;

/// One file offered by a share intent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedFile {
    /// Display name supplied by the sending app (not a path).
    pub file_name: String,
    /// MIME type supplied by the sending app, e.g. `text/markdown`.
    pub mime_type: String,
    /// Size in bytes as reported by the sending app / content resolver.
    pub size_bytes: u64,
    /// Package / label of the sending app, when known.
    pub source_app: Option<String>,
    /// ISO-8601 UTC time the share was received.
    pub received_at: String,
}

/// The raw payload of one share intent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharePayload {
    pub files: Vec<SharedFile>,
    /// Shared text (`ACTION_SEND` with `EXTRA_TEXT`), if any.
    pub text: Option<String>,
    /// ISO-8601 UTC time the share was received.
    pub received_at: String,
}

/// One file that passed validation, with its resolved engine format.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedSharedFile {
    pub file_name: String,
    /// Engine input format, e.g. `markdown`.
    pub format: String,
    pub mime_type: String,
    pub size_bytes: u64,
    pub source_app: Option<String>,
}

/// A validated share, ready to be imported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedShare {
    pub files: Vec<ValidatedSharedFile>,
    pub text: Option<String>,
    pub received_at: String,
}

/// A request to import one shared file into the document library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryImportRequest {
    /// Sanitized file name (safe to join under the library dir).
    pub file_name: String,
    /// Engine input format of the file.
    pub format: String,
    /// Where the file will be copied inside the library.
    pub target_path: PathBuf,
    pub size_bytes: u64,
    pub received_at: String,
    pub source_app: Option<String>,
}

/// Map a MIME type to the Weavon input format it corresponds to.
/// Returns `None` for types this app does not accept from a share
/// (executables, archives, images, audio/video, …).
pub fn mime_to_format(mime: &str) -> Option<&'static str> {
    // MIME types are case-insensitive; parameters (`; charset=…`) are ignored.
    let base = mime.split(';').next()?.trim().to_ascii_lowercase();
    Some(match base.as_str() {
        "text/markdown" | "text/x-markdown" => "markdown",
        "text/html" => "html",
        "text/plain" => "plain",
        "application/pdf" => "pdf",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document" => "docx",
        "application/msword" => "doc",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation" => "pptx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" => "xlsx",
        "application/epub+zip" => "epub",
        "application/vnd.oasis.opendocument.text" => "odt",
        "application/vnd.oasis.opendocument.presentation" => "odp",
        "application/vnd.oasis.opendocument.spreadsheet" => "ods",
        "application/rtf" | "text/rtf" => "rtf",
        "text/csv" | "application/csv" => "csv",
        "application/json" => "json",
        "text/latex" | "application/x-latex" => "latex",
        "application/x-texinfo" | "text/texinfo" => "texinfo",
        "text/x-rst" | "text/restructuredtext" => "rst",
        "text/org" => "org",
        _ => return None,
    })
}

/// Sanitize a shared display name into a safe file name:
/// rejects NUL bytes, empty names, `.` / `..`, absolute paths and any
/// path separator; replaces control characters with `_`.
pub fn sanitize_file_name(name: &str) -> Result<String, String> {
    if name.is_empty() {
        return Err("shared file name is empty".to_string());
    }
    if name.contains('\0') {
        return Err(format!("shared file name contains a NUL byte: {name:?}"));
    }
    if name == "." || name == ".." {
        return Err(format!("shared file name is not a file name: {name:?}"));
    }
    if name.contains('/') || name.contains('\\') {
        return Err(format!(
            "shared file name must not contain a path separator: {name:?}"
        ));
    }
    if name.len() >= 2 && name.as_bytes()[1] == b':' && name.as_bytes()[0].is_ascii_alphabetic() {
        return Err(format!(
            "shared file name must not be an absolute path: {name:?}"
        ));
    }
    let cleaned: String = name
        .chars()
        .map(|c| if c.is_control() { '_' } else { c })
        .collect();
    if cleaned.trim().is_empty() {
        return Err("shared file name is blank after sanitizing".to_string());
    }
    Ok(cleaned)
}

/// Validate a share payload against the engine's discovered input
/// formats. `allowed_input_formats` must be the `input_formats` list
/// from capability discovery; an empty list is an error (see module docs).
pub fn validate_share(
    payload: &SharePayload,
    allowed_input_formats: &[String],
) -> Result<ValidatedShare, String> {
    if payload.files.is_empty() && payload.text.as_deref().unwrap_or("").is_empty() {
        return Err("share is empty: no files and no text".to_string());
    }
    if let Some(text) = &payload.text
        && text.chars().count() > MAX_SHARE_TEXT_CHARS
    {
        return Err(format!(
            "shared text is too long ({} chars, max {MAX_SHARE_TEXT_CHARS})",
            text.chars().count()
        ));
    }
    if allowed_input_formats.is_empty() {
        return Err(
            "engine input formats unknown; run capability discovery before validating a share"
                .to_string(),
        );
    }
    if payload.files.len() > MAX_SHARE_FILES {
        return Err(format!(
            "share has {} files, max {MAX_SHARE_FILES}",
            payload.files.len()
        ));
    }
    let mut files = Vec::with_capacity(payload.files.len());
    for file in &payload.files {
        if file.size_bytes == 0 {
            return Err(format!("shared file {:?} is empty", file.file_name));
        }
        if file.size_bytes > MAX_SHARE_FILE_BYTES {
            return Err(format!(
                "shared file {:?} is {} bytes, max {MAX_SHARE_FILE_BYTES}",
                file.file_name, file.size_bytes
            ));
        }
        let file_name = sanitize_file_name(&file.file_name)?;
        let Some(format) = mime_to_format(&file.mime_type) else {
            return Err(format!(
                "shared file {:?} has unsupported MIME type {:?}",
                file.file_name, file.mime_type
            ));
        };
        if !allowed_input_formats.iter().any(|f| f == format) {
            return Err(format!(
                "format {format:?} (MIME {:?}) is not in the engine's input formats",
                file.mime_type
            ));
        }
        files.push(ValidatedSharedFile {
            file_name,
            format: format.to_string(),
            mime_type: file.mime_type.clone(),
            size_bytes: file.size_bytes,
            source_app: file.source_app.clone(),
        });
    }
    Ok(ValidatedShare {
        files,
        text: payload.text.clone(),
        received_at: payload.received_at.clone(),
    })
}

/// Convert a validated share into library import requests under
/// `library_dir`. Duplicate sanitized names within one share are
/// disambiguated (`note.md`, `note-2.md`, …) so no file overwrites
/// another. The caller copies the shared content into each
/// `target_path`; this function only computes safe destinations.
pub fn to_library_import(share: &ValidatedShare, library_dir: &Path) -> Vec<LibraryImportRequest> {
    let mut seen: Vec<String> = Vec::new();
    share
        .files
        .iter()
        .map(|file| {
            let mut name = file.file_name.clone();
            if seen.contains(&name) {
                let mut n = 2;
                loop {
                    let candidate = disambiguate(&file.file_name, n);
                    if !seen.contains(&candidate) {
                        name = candidate;
                        break;
                    }
                    n += 1;
                }
            }
            seen.push(name.clone());
            LibraryImportRequest {
                file_name: name.clone(),
                format: file.format.clone(),
                target_path: library_dir.join(&name),
                size_bytes: file.size_bytes,
                received_at: share.received_at.clone(),
                source_app: file.source_app.clone(),
            }
        })
        .collect()
}

fn disambiguate(name: &str, n: u32) -> String {
    match name.rfind('.') {
        Some(idx) if idx > 0 => format!("{}-{n}{}", &name[..idx], &name[idx..]),
        _ => format!("{name}-{n}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn formats(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn file(name: &str, mime: &str, size: u64) -> SharedFile {
        SharedFile {
            file_name: name.to_string(),
            mime_type: mime.to_string(),
            size_bytes: size,
            source_app: Some("com.example.notes".to_string()),
            received_at: "2026-12-06T19:00:00Z".to_string(),
        }
    }

    fn payload(files: Vec<SharedFile>) -> SharePayload {
        SharePayload {
            files,
            text: None,
            received_at: "2026-12-06T19:00:00Z".to_string(),
        }
    }

    #[test]
    fn mime_map_covers_common_document_types() {
        assert_eq!(mime_to_format("text/markdown"), Some("markdown"));
        assert_eq!(mime_to_format("text/html; charset=utf-8"), Some("html"));
        assert_eq!(mime_to_format("application/pdf"), Some("pdf"));
        assert_eq!(
            mime_to_format(
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
            ),
            Some("docx")
        );
        assert_eq!(mime_to_format("TEXT/PLAIN"), Some("plain"));
        assert_eq!(mime_to_format("image/png"), None);
        assert_eq!(mime_to_format("application/x-executable"), None);
        assert_eq!(mime_to_format("application/zip"), None);
    }

    #[test]
    fn valid_share_passes_with_engine_format() {
        let p = payload(vec![file("note.md", "text/markdown", 1024)]);
        let v = validate_share(&p, &formats(&["markdown", "html", "pdf"])).unwrap();
        assert_eq!(v.files.len(), 1);
        assert_eq!(v.files[0].format, "markdown");
        assert_eq!(v.files[0].file_name, "note.md");
    }

    #[test]
    fn text_only_share_passes() {
        let mut p = payload(vec![]);
        p.text = Some("hello".to_string());
        let v = validate_share(&p, &formats(&["markdown"])).unwrap();
        assert_eq!(v.text.as_deref(), Some("hello"));
    }

    #[test]
    fn empty_share_rejected() {
        assert!(validate_share(&payload(vec![]), &formats(&["markdown"])).is_err());
    }

    #[test]
    fn empty_capability_list_is_an_error_not_a_wildcard() {
        let p = payload(vec![file("note.md", "text/markdown", 10)]);
        let err = validate_share(&p, &[]).unwrap_err();
        assert!(err.contains("capability discovery"), "{err}");
    }

    #[test]
    fn format_not_in_engine_list_rejected() {
        let p = payload(vec![file(
            "deck.pptx",
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            10,
        )]);
        let err = validate_share(&p, &formats(&["markdown", "html"])).unwrap_err();
        assert!(err.contains("not in the engine's input formats"), "{err}");
    }

    #[test]
    fn unsupported_mime_rejected() {
        let p = payload(vec![file("photo.png", "image/png", 10)]);
        let err = validate_share(&p, &formats(&["markdown"])).unwrap_err();
        assert!(err.contains("unsupported MIME type"), "{err}");
    }

    #[test]
    fn oversized_and_empty_files_rejected() {
        let big = payload(vec![file(
            "big.md",
            "text/markdown",
            MAX_SHARE_FILE_BYTES + 1,
        )]);
        assert!(validate_share(&big, &formats(&["markdown"])).is_err());
        let empty = payload(vec![file("empty.md", "text/markdown", 0)]);
        assert!(validate_share(&empty, &formats(&["markdown"])).is_err());
    }

    #[test]
    fn too_many_files_rejected() {
        let files: Vec<SharedFile> = (0..MAX_SHARE_FILES + 1)
            .map(|i| file(&format!("f{i}.md"), "text/markdown", 10))
            .collect();
        assert!(validate_share(&payload(files), &formats(&["markdown"])).is_err());
    }

    #[test]
    fn traversal_and_absolute_names_rejected() {
        for bad in [
            "../evil.md",
            "..",
            "/etc/passwd",
            "a/b.md",
            "a\\b.md",
            "C:\\evil.md",
            "",
        ] {
            assert!(
                sanitize_file_name(bad).is_err(),
                "{bad:?} should be rejected"
            );
        }
        assert_eq!(sanitize_file_name("my note.md").unwrap(), "my note.md");
    }

    #[test]
    fn import_requests_deduplicate_names() {
        let p = payload(vec![
            file("note.md", "text/markdown", 10),
            file("note.md", "text/markdown", 20),
            file("note.md", "text/markdown", 30),
        ]);
        let v = validate_share(&p, &formats(&["markdown"])).unwrap();
        let reqs = to_library_import(&v, Path::new("/lib"));
        assert_eq!(reqs[0].target_path, PathBuf::from("/lib/note.md"));
        assert_eq!(reqs[1].target_path, PathBuf::from("/lib/note-2.md"));
        assert_eq!(reqs[2].target_path, PathBuf::from("/lib/note-3.md"));
        assert_eq!(reqs[1].format, "markdown");
    }
}
