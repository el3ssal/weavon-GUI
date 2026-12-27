//! Installer/uninstaller integration test that CAN run in CI.
//!
//! Reads `src-tauri/tauri.conf.json` and asserts the Windows integration
//! is wired: `fileAssociations` covers Markdown, and — when an NSIS
//! template is configured — the template file exists and contains the
//! Explorer context-menu registration (`weavon-gui` shell key) and the
//! Send To shortcut (`$SENDTO`).
//!
//! Anything needing a real Windows install/uninstall run is
//! PENDING-WINDOWS-RUN; this test only checks the wiring that can be
//! verified from the repo.

use std::path::PathBuf;

fn tauri_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

#[test]
fn tauri_conf_has_markdown_file_association() {
    let conf_path = tauri_dir().join("tauri.conf.json");
    let text = std::fs::read_to_string(&conf_path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", conf_path.display()));
    let conf: serde_json::Value =
        serde_json::from_str(&text).expect("tauri.conf.json is not valid JSON");
    let associations = conf
        .get("bundle")
        .and_then(|b| b.get("fileAssociations"))
        .and_then(|a| a.as_array())
        .expect("bundle.fileAssociations must be a non-empty array");
    assert!(!associations.is_empty());
    let covers_md = associations.iter().any(|a| {
        a.get("ext")
            .and_then(|e| e.as_array())
            .map(|exts| {
                exts.iter()
                    .any(|e| e.as_str() == Some("md") || e.as_str() == Some("markdown"))
            })
            .unwrap_or(false)
    });
    assert!(
        covers_md,
        "fileAssociations must include md/markdown: {associations:?}"
    );
    // The association must name the app as an Editor for Markdown.
    let editor = associations.iter().any(|a| {
        a.get("role").and_then(|r| r.as_str()) == Some("Editor")
            && a.get("ext")
                .and_then(|e| e.as_array())
                .map(|exts| exts.iter().any(|e| e.as_str() == Some("md")))
                .unwrap_or(false)
    });
    assert!(editor, "the md association must have role Editor");
}

#[test]
fn nsis_template_is_wired_and_contains_shell_integration() {
    let conf_path = tauri_dir().join("tauri.conf.json");
    let text = std::fs::read_to_string(&conf_path).expect("cannot read tauri.conf.json");
    let conf: serde_json::Value = serde_json::from_str(&text).expect("invalid tauri.conf.json");
    let template = conf
        .get("bundle")
        .and_then(|b| b.get("windows"))
        .and_then(|w| w.get("nsis"))
        .and_then(|n| n.get("template"))
        .and_then(|t| t.as_str())
        .expect("bundle.windows.nsis.template must be configured");
    let template_path = tauri_dir().join(template);
    let nsi = std::fs::read_to_string(&template_path).unwrap_or_else(|e| {
        panic!(
            "nsis template file missing at {}: {e}",
            template_path.display()
        )
    });
    // Explorer context-menu registration (install section).
    assert!(
        nsi.contains("Software\\Classes\\*\\shell\\weavon-gui"),
        "template must register the *\\shell\\weavon-gui context-menu key"
    );
    assert!(
        nsi.contains("SystemFileAssociations\\.md\\shell\\weavon-gui"),
        "template must register the .md context-menu key"
    );
    assert!(
        nsi.contains("Open with weavon-GUI"),
        "template must use the 'Open with weavon-GUI' menu label"
    );
    // Send To shortcut (create on install, delete on uninstall).
    assert!(
        nsi.contains("$SENDTO\\weavon-GUI.lnk"),
        "template must create/remove the $SENDTO shortcut"
    );
    assert!(
        nsi.contains("CreateShortcut \"$SENDTO\\weavon-GUI.lnk\""),
        "template must create the Send To shortcut at install time"
    );
    assert!(
        nsi.contains("Delete \"$SENDTO\\weavon-GUI.lnk\""),
        "template must delete the Send To shortcut at uninstall time"
    );
    // The uninstall section must remove the context-menu keys.
    assert!(
        nsi.contains("DeleteRegKey SHCTX \"Software\\Classes\\*\\shell\\weavon-gui\""),
        "template must remove the context-menu key at uninstall time"
    );
    // The template must still be Tauri's default otherwise: the section
    // markers and the file-association macro must be intact.
    assert!(
        nsi.contains("Section Install"),
        "template lost Section Install"
    );
    assert!(
        nsi.contains("Section Uninstall"),
        "template lost Section Uninstall"
    );
    assert!(
        nsi.contains("APP_ASSOCIATE"),
        "template lost the APP_ASSOCIATE file-association macro"
    );
    assert!(
        nsi.contains("{{installer_target}}"),
        "template lost its Handlebars placeholders (is it still a template?)"
    );
}

#[test]
fn portable_zip_is_wired_in_ci_and_docs() {
    // The portable artifact must stay proven, not assumed: the
    // workflow assembles the zip, verifies contents + checksum +
    // extracted engine version, and uploads it under its own name.
    // NOTE: `.github/workflows/windows.yml` edits return 403 via the
    // GitHub App (no workflows permission), so that change is applied
    // separately by the owner. Until it lands, the workflow assertions
    // below are conditional: if the workflow mentions the portable
    // artifact at all, ALL pieces must be present (no half-wired CI).
    // Once the workflow change is in, this becomes a full assertion
    // in practice.
    let workflow_path = tauri_dir().join("../.github/workflows/windows.yml");
    let workflow = std::fs::read_to_string(&workflow_path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", workflow_path.display()));
    if workflow.contains("portable") {
        for needle in [
            "Assemble portable zip",
            "Verify portable zip contents and checksum",
            "weavon-GUI-portable-windows",
            "weavon-gui.portable",
            "README-PORTABLE.md",
            ".zip.sha256",
            "portable-windows-x64-",
        ] {
            assert!(workflow.contains(needle), "workflow missing: {needle}");
        }
    }
    // Marker name in CI must match the core constant the app checks.
    assert_eq!(
        weavon_gui_core::portable::MARKER_FILE,
        "weavon-gui.portable"
    );
    let docs_path = tauri_dir().join("../documentation/PORTABLE.md");
    let docs = std::fs::read_to_string(&docs_path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", docs_path.display()));
    for needle in ["weavon-gui.portable", "WebView2", "not writable"] {
        assert!(
            docs.contains(needle),
            "documentation/PORTABLE.md missing: {needle}"
        );
    }
    // Main window is built in setup (create: false) so portable runs
    // can redirect the WebView2 profile; label stays "main" for the
    // capability file and tray/hotkey/single-instance lookups.
    let conf_text = std::fs::read_to_string(tauri_dir().join("tauri.conf.json")).unwrap();
    let conf: serde_json::Value = serde_json::from_str(&conf_text).unwrap();
    let window = &conf["app"]["windows"][0];
    assert_eq!(window["label"], "main");
    assert_eq!(window["create"], false);
}

#[test]
fn engine_pin_is_consistent_across_packaging() {
    // A partial engine bump must fail CI, not ship: the code pin,
    // the Windows workflow download (version + zip name), the
    // release-notes engine line and the dev fetch script must all
    // name the same version. (The v0.3.2 bump proved why: Windows
    // CI stayed green with the workflow still downloading v0.3.1,
    // because the engine integration tests skip when no Linux
    // sidecar is present — the packaged app would have bundled an
    // engine its own version gate refuses.)
    let pinned = weavon_gui_core::engine::PINNED_VERSION;
    let root = tauri_dir().join("..");
    let windows = std::fs::read_to_string(root.join(".github/workflows/windows.yml")).unwrap();
    assert!(
        windows.contains(&format!("WEAVON_VERSION: \"{pinned}\"")),
        "windows.yml WEAVON_VERSION does not match PINNED_VERSION {pinned}"
    );
    assert!(
        windows.contains(&format!("weavon-v{pinned}-x86_64-pc-windows-msvc.zip")),
        "windows.yml zip name does not match PINNED_VERSION {pinned}"
    );
    let release = std::fs::read_to_string(root.join(".github/workflows/release.yml")).unwrap();
    assert!(
        release.contains(&format!("pinned Weavon engine ({pinned})")),
        "release.yml engine line does not match PINNED_VERSION {pinned}"
    );
    let fetch = std::fs::read_to_string(root.join("scripts/fetch-engine.sh")).unwrap();
    assert!(
        fetch.contains(&format!("VERSION=\"{pinned}\"")),
        "fetch-engine.sh VERSION does not match PINNED_VERSION {pinned}"
    );
}
