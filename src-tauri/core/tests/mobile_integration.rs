//! Phase 4 mobile integration tests.
//!
//! Covers the three cross-module paths end to end, with real temp
//! files on disk (via `tempfile`) and no network, no device, and no
//! engine binary:
//! 1. share → library import (validate a share, compute import
//!    targets, copy the shared bytes in, verify the result);
//! 2. transfer manifest hash verification (build a manifest from real
//!    bytes, verify it, then show tampering is caught);
//! 3. plugin permission allow/deny through the prototype host.
//!
//! A scan-session smoke test is included for the fourth module.

use std::fs;
use weavon_gui_core::mobile::plugins::{Permission, PluginHost, PolicyStore};
use weavon_gui_core::mobile::scan::{ScanSession, StubOcrEngine};
use weavon_gui_core::mobile::share::{SharePayload, SharedFile, to_library_import, validate_share};
use weavon_gui_core::mobile::transfer::{
    TransferManifest, encode_qr_payload, generate_pairing_token,
};

fn engine_input_formats() -> Vec<String> {
    ["markdown", "html", "pdf", "docx", "plain"]
        .iter()
        .map(|s| s.to_string())
        .collect()
}

#[test]
fn share_to_library_import_with_real_files() {
    let tmp = tempfile::tempdir().unwrap();
    let inbox = tmp.path().join("inbox");
    let library = tmp.path().join("library");
    fs::create_dir_all(&inbox).unwrap();
    fs::create_dir_all(&library).unwrap();

    // Simulate what the Android shell received: a shared Markdown file.
    let source = inbox.join("My Note.md");
    let content = "# Shared note\n\nHello from the phone.\n";
    fs::write(&source, content).unwrap();

    let payload = SharePayload {
        files: vec![SharedFile {
            file_name: "My Note.md".to_string(),
            mime_type: "text/markdown".to_string(),
            size_bytes: content.len() as u64,
            source_app: Some("com.example.notes".to_string()),
            received_at: "2026-12-06T19:00:00Z".to_string(),
        }],
        text: None,
        received_at: "2026-12-06T19:00:00Z".to_string(),
    };
    let validated = validate_share(&payload, &engine_input_formats()).unwrap();
    let requests = to_library_import(&validated, &library);
    assert_eq!(requests.len(), 1);
    let request = &requests[0];
    assert_eq!(request.format, "markdown");
    assert!(request.target_path.starts_with(&library));

    // The shell copies the shared bytes into the computed target.
    fs::copy(&source, &request.target_path).unwrap();
    let imported = fs::read_to_string(&request.target_path).unwrap();
    assert_eq!(imported, content);
    // And the imported file is a valid input for the core's path checks.
    weavon_gui_core::security::validate_input_path(&request.target_path).unwrap();
}

#[test]
fn transfer_manifest_verifies_real_bytes_and_catches_tampering() {
    let tmp = tempfile::tempdir().unwrap();
    let a = tmp.path().join("a.md");
    let b = tmp.path().join("b.md");
    fs::write(&a, "# A\n").unwrap();
    fs::write(&b, "# B — longer content\n").unwrap();
    let bytes_a = fs::read(&a).unwrap();
    let bytes_b = fs::read(&b).unwrap();

    let manifest = TransferManifest::from_files(
        "m-int",
        &[("a.md", &bytes_a[..]), ("b.md", &bytes_b[..])],
        1_700_000_000,
    );
    assert_eq!(
        manifest.total_bytes(),
        (bytes_a.len() + bytes_b.len()) as u64
    );

    // The receiver's copy verifies.
    manifest
        .verify_against(&[("a.md", &bytes_a[..]), ("b.md", &bytes_b[..])])
        .unwrap();

    // One tampered byte is caught.
    let mut tampered = bytes_b.clone();
    tampered[0] = b'X';
    assert!(
        manifest
            .verify_against(&[("a.md", &bytes_a[..]), ("b.md", &tampered[..])])
            .is_err()
    );

    // The QR payload for this transfer round-trips.
    let token = generate_pairing_token(1_700_000_000);
    let qr = encode_qr_payload("192.168.1.5", 48231, &token.token, &manifest).unwrap();
    let decoded = weavon_gui_core::mobile::transfer::decode_qr_payload(&qr).unwrap();
    assert_eq!(decoded.manifest_id, "m-int");
    assert_eq!(decoded.file_count, 2);
}

#[test]
fn plugin_host_allows_granted_and_denies_ungranted() {
    let manifest_json = r#"{
        "id": "com.example.wordcount",
        "name": "Word Count",
        "version": "1.0.0",
        "permissions": ["read-documents", "network"],
        "entry_point": "index.js"
    }"#;
    let mut policy = PolicyStore::new();
    policy.grant("com.example.wordcount", Permission::ReadDocuments);
    // `network` is requested in the manifest but deliberately NOT granted.
    let mut host = PluginHost::new(policy);
    host.load_manifest(manifest_json).unwrap();

    assert!(
        host.call(
            "com.example.wordcount",
            Permission::ReadDocuments,
            "read-file"
        )
        .is_ok(),
        "granted permission must be allowed"
    );
    let err = host
        .call("com.example.wordcount", Permission::Network, "fetch")
        .unwrap_err();
    assert!(err.contains("not granted"), "{err}");

    // Granting it later flips the decision — policy is the live control.
    host.policy_mut()
        .grant("com.example.wordcount", Permission::Network);
    assert!(
        host.call("com.example.wordcount", Permission::Network, "fetch")
            .is_ok()
    );
    // And an explicit deny wins over the grant.
    host.policy_mut()
        .deny("com.example.wordcount", Permission::Network);
    assert!(
        host.call("com.example.wordcount", Permission::Network, "fetch")
            .is_err()
    );
}

#[test]
fn scan_session_full_pipeline_with_stub_ocr() {
    use weavon_gui_core::mobile::scan::{CropRect, ScanImage, ScanPage, ScanStatus};

    let mut session = ScanSession::new("scan-int", "2026-12-06T19:00:00Z");
    session
        .add_page(ScanPage {
            id: "p1".to_string(),
            image: ScanImage {
                file_name: "p1.jpg".to_string(),
                mime_type: "image/jpeg".to_string(),
                size_bytes: 2048,
                width_px: 1200,
                height_px: 1600,
                rotation_degrees: 90,
                captured_at: "2026-12-06T19:00:00Z".to_string(),
            },
            crop: Some(CropRect {
                x: 0,
                y: 0,
                width: 1200,
                height: 1600,
            }),
            ocr_text: None,
            ocr_job_id: None,
        })
        .unwrap();
    session.advance().unwrap();
    assert_eq!(session.status, ScanStatus::Preprocessed);
    session.advance().unwrap();
    assert_eq!(session.status, ScanStatus::Ocr);
    session.link_ocr_job("job-ocr-1");
    session
        .run_ocr(&StubOcrEngine::new("scanned text"))
        .unwrap();
    assert_eq!(session.pages[0].ocr_text.as_deref(), Some("scanned text"));
    session.advance().unwrap();
    session.advance().unwrap();
    assert_eq!(session.status, ScanStatus::Saved);

    // The saved session survives a JSON round-trip (persistence shape).
    let json = session.to_json().unwrap();
    assert_eq!(ScanSession::from_json(&json).unwrap(), session);
}
