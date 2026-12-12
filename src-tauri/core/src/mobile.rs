//! Mobile and ecosystem modules (Phase 4).
//!
//! Pure, platform-neutral Rust for the future Android client. Nothing
//! in this module touches a camera, a socket, an Android API, or any
//! plugin code — the Android shell (Tauri mobile) owns all of that and
//! calls into these types for validation, state, and protocol data.
//!
//! - [`share`] — incoming-share payloads (share sheet → library import).
//! - [`transfer`] — local Wi-Fi transfer: pairing tokens, manifest,
//!   chunk plan, QR payload. No network code (PENDING-DEVICE-VERIFICATION).
//! - [`scan`] — camera-scan sessions + pipeline state machine; OCR via
//!   the local [`scan::OcrEngine`] trait (wire Worker A's `ocr` module
//!   in at [`scan::ScanSession::run_ocr`]).
//! - [`plugins`] — plugin permission model first, prototype host
//!   second. No dynamic code loading (see `documentation/PLUGIN_SECURITY.md`).
//! - [`reader`] — mobile reading sessions + export requests.
//!
//! Note on layout: this file is the module root, so the submodules
//! live in `mobile/*.rs` (Rust forbids having both `mobile.rs` and
//! `mobile/mod.rs`).

pub mod plugins;
pub mod reader;
pub mod scan;
pub mod share;
pub mod transfer;
