//! Phase 3 integration tests against the REAL Weavon binary (v0.3.0).
//!
//! Covers: engine citeproc rendering (verified `--citeproc
//! --bibliography`), metadata preview/strip via `redact`, OCR
//! diagnostics honesty (asserts the diagnostics path, never OCR output,
//! when tesseract is absent), repo-packaging and publish-export job
//! round-trips through `JobManager`, FTS5 migration v3, search reindex,
//! AI diagnostics + stub edit flow, `llms.txt` generation, print
//! preview, and TTS/PDF evaluation diagnostics. Every engine-dependent
//! test SKIPS gracefully when the binary is absent, like
//! `phase2_integration.rs`.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};
use weavon_gui_core::ai::{AiEditStore, KeyringSecretStore, ai_diagnostics, list_providers};
use weavon_gui_core::citations::{
    citation_keys, read_lockfile, render_citations_deep, render_with_citations,
};
use weavon_gui_core::db::Database;
use weavon_gui_core::engine::Engine;
use weavon_gui_core::jobs::JobManager;
use weavon_gui_core::metadata::{metadata_preview, metadata_strip};
use weavon_gui_core::models::{
    Job, LibraryItem, OcrRequest, PackageRepoRequest, PublishExportRequest, RenderCitationsRequest,
};
use weavon_gui_core::now_iso;
use weavon_gui_core::ocr::ocr_diagnostics;
use weavon_gui_core::pdf_tools::pdf_diagnostics;
use weavon_gui_core::publish::{generate_llms_txt, print_preview_html};
use weavon_gui_core::search::{reindex, search_fulltext};
use weavon_gui_core::tts::tts_diagnostics;

fn engine_or_skip() -> Option<Engine> {
    if let Ok(p) = std::env::var("WEAVON_GUI_ENGINE_PATH") {
        let path = PathBuf::from(&p);
        if path.is_file() {
            return Some(Engine::from_path(path));
        }
        println!("SKIP: WEAVON_GUI_ENGINE_PATH points at a missing file: {p}");
        return None;
    }
    let dev = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../binaries/weavon-x86_64-unknown-linux-gnu");
    if dev.is_file() {
        return Some(Engine::from_path(dev));
    }
    println!("SKIP: no engine binary found");
    None
}

fn tmpdir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn wait_for_terminal(db: &Database, id: &str, secs: u64) -> Job {
    let deadline = Instant::now() + Duration::from_secs(secs);
    loop {
        let job = db.get_job(id).expect("db read").expect("job exists");
        match job.status.as_str() {
            "succeeded" | "failed" | "cancelled" => return job,
            _ => {
                if Instant::now() > deadline {
                    panic!(
                        "job {id} did not finish within {secs}s (status {})",
                        job.status
                    );
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
    }
}

fn manager_with_db(db: Arc<Database>, engine: Engine) -> JobManager {
    JobManager::new(engine, db)
}

// ---------------------------------------------------------------------------
// Citations (real engine)
// ---------------------------------------------------------------------------

#[test]
fn engine_citeproc_renders_bibliography() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let dir = tmpdir("weavon-gui-p3-cite");
    std::fs::write(dir.join("doc.md"), "# Test\n\nSee [@doe2024].\n").unwrap();
    std::fs::write(
        dir.join("refs.bib"),
        "@book{doe2024,\n  author = {Doe, Jane},\n  title = {A Test Book},\n  year = {2024},\n  publisher = {Test Press}\n}\n",
    )
    .unwrap();
    let keys = citation_keys(&dir.join("refs.bib")).unwrap();
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0].key, "doe2024");
    let out = dir.join("out.html");
    let result = render_with_citations(
        &engine,
        &dir.join("doc.md"),
        &dir.join("refs.bib"),
        None,
        "html",
        &out,
    )
    .unwrap();
    assert!(result.supported_by_engine, "engine must support --citeproc");
    let html = std::fs::read_to_string(&out).unwrap();
    // The engine wraps long lines: "(Doe\n2024)" — normalize whitespace.
    let flat = html.replace('\n', " ");
    assert!(
        flat.contains("Doe 2024"),
        "rendered citation missing: {html}"
    );
    assert!(html.contains("A Test Book"), "bibliography entry missing");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn deep_citeproc_merges_bib_library_and_reads_lockfile_offline() {
    // Item 13, real engine: repeated --bibliography merges, and
    // lockfile mode resolves a DOI key read-only (no network — the
    // render is forced offline; a missing key errors instead).
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let dir = tmpdir("weavon-gui-p3-cite-deep");
    std::fs::write(
        dir.join("doc.md"),
        "See [@doe2024], [@smith2020] and [@doi:10.1000/xyz123].\n\n::: {#refs}\n:::\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("a.bib"),
        "@book{doe2024, author={Doe, Jane}, title={A Test Book}, year={2024}}\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("b.bib"),
        "@article{smith2020, author={Smith, John}, title={Another Paper}, year={2020}}\n",
    )
    .unwrap();
    let lock = dir.join("weavon-citations.lock.json");
    std::fs::write(
        &lock,
        r#"{"entries":{"doi:10.1000/xyz123":{"id":"doi:10.1000/xyz123","type":"article-journal","title":"Locked Paper","author":[{"family":"Locke","given":"Ann"}],"issued":{"date-parts":[[2023]]}}},"version":1}"#,
    )
    .unwrap();
    let entries = read_lockfile(&lock).unwrap();
    assert_eq!(entries.entries.len(), 1);
    assert_eq!(entries.entries[0].author.as_deref(), Some("Locke, Ann"));

    let out = dir.join("out.html");
    let req = RenderCitationsRequest {
        input_path: dir.join("doc.md").display().to_string(),
        bib_paths: vec![
            dir.join("a.bib").display().to_string(),
            dir.join("b.bib").display().to_string(),
        ],
        csl_path: None,
        lockfile_path: Some(lock.display().to_string()),
        resolve_mode: "lockfile".to_string(),
        network_confirmed: false,
        to_format: "html".to_string(),
        output_path: out.display().to_string(),
    };
    let result = render_citations_deep(&engine, &req).unwrap();
    assert!(result.supported_by_engine);
    let html = std::fs::read_to_string(&out).unwrap().replace('\n', " ");
    for needle in ["Doe 2024", "Smith 2020", "Locke", "Locked Paper"] {
        assert!(html.contains(needle), "{needle} missing: {html}");
    }

    // Missing lockfile key: engine E_CITATION_UNLOCKED, surfaced,
    // and the lockfile is untouched (read-only mode).
    std::fs::write(dir.join("doc2.md"), "See [@doi:10.9999/missing].\n").unwrap();
    let before = std::fs::read_to_string(&lock).unwrap();
    let mut req2 = req.clone();
    req2.input_path = dir.join("doc2.md").display().to_string();
    req2.output_path = dir.join("out2.html").display().to_string();
    let err = render_citations_deep(&engine, &req2).unwrap_err();
    assert!(err.contains("E_CITATION_UNLOCKED"), "{err}");
    assert_eq!(std::fs::read_to_string(&lock).unwrap(), before);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn render_citations_falls_back_for_markdown_when_engine_missing() {
    let engine = Engine::from_path(PathBuf::from("/nonexistent/weavon"));
    let dir = tmpdir("weavon-gui-p3-cite-fallback");
    std::fs::write(dir.join("doc.md"), "See [@doe2024].\n").unwrap();
    std::fs::write(
        dir.join("refs.bib"),
        "@book{doe2024,\n  author = {Doe, Jane},\n  title = {A Test Book},\n  year = {2024}\n}\n",
    )
    .unwrap();
    let out = dir.join("out.md");
    let result = render_with_citations(
        &engine,
        &dir.join("doc.md"),
        &dir.join("refs.bib"),
        None,
        "markdown",
        &out,
    )
    .unwrap();
    assert!(!result.supported_by_engine);
    let text = std::fs::read_to_string(&out).unwrap();
    assert!(text.contains("(Doe 2024)"));
    assert!(text.contains("## References"));
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// Metadata (real engine redact)
// ---------------------------------------------------------------------------

#[test]
fn metadata_preview_and_strip_with_real_engine() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let dir = tmpdir("weavon-gui-p3-meta");
    let file = dir.join("doc.md");
    std::fs::write(
        &file,
        "---\ntitle: Secret Doc\nauthor: Ahmed\n---\n\n# Hi\n\nBody text.\n",
    )
    .unwrap();
    let preview = metadata_preview(&engine, &file).unwrap();
    assert!(preview.would_remove_frontmatter);
    assert!(preview.items.iter().any(|i| i.key == "title"));
    assert!(preview.items.iter().any(|i| i.key == "author"));
    let out = dir.join("stripped.md");
    let stripped = metadata_strip(&engine, &file, &out).unwrap();
    assert!(
        stripped
            .removed
            .iter()
            .any(|r| r.contains("frontmatter:title"))
    );
    let text = std::fs::read_to_string(&out).unwrap();
    assert!(!text.contains("Secret Doc"));
    assert!(text.contains("# Hi"));
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// OCR diagnostics (honest absence) + OCR job failure path
// ---------------------------------------------------------------------------

#[test]
fn ocr_diagnostics_matches_reality() {
    let diag = ocr_diagnostics();
    let tesseract_present = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| d.join("tesseract").is_file()))
        .unwrap_or(false);
    assert_eq!(diag.available, tesseract_present);
    if !diag.available {
        assert!(diag.reason.contains("tesseract"));
    }
}

#[test]
fn ocr_job_fails_honestly_without_engine() {
    if ocr_diagnostics().available {
        println!("SKIP: tesseract is present, absence path not testable");
        return;
    }
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let db = Arc::new(Database::open_in_memory().unwrap());
    let manager = manager_with_db(Arc::clone(&db), engine);
    let dir = tmpdir("weavon-gui-p3-ocr");
    let img = dir.join("page.png");
    std::fs::write(&img, b"fake png bytes").unwrap();
    let job = manager
        .submit_ocr(OcrRequest {
            image_path: img.display().to_string(),
            language: "eng".to_string(),
        })
        .unwrap();
    let done = wait_for_terminal(&db, &job.id, 30);
    assert_eq!(done.status, "failed");
    let err = done.error.unwrap_or_default();
    assert!(
        err.contains("OCR is not available") || err.contains("tesseract"),
        "unexpected OCR error: {err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// Repo packaging + publish export jobs (real engine for publish)
// ---------------------------------------------------------------------------

#[test]
fn package_repo_job_round_trip() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let db = Arc::new(Database::open_in_memory().unwrap());
    let manager = manager_with_db(Arc::clone(&db), engine);
    let dir = tmpdir("weavon-gui-p3-repo");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/lib.rs"), "pub fn x() {}\n").unwrap();
    std::fs::write(dir.join("README.md"), "# Repo\n").unwrap();
    std::fs::write(dir.join(".env"), "SECRET=1\n").unwrap();
    let job = manager
        .submit_package_repo(PackageRepoRequest {
            dir_path: dir.display().to_string(),
            output_path: dir.join("packaged.md").display().to_string(),
            max_file_bytes: None,
        })
        .unwrap();
    let done = wait_for_terminal(&db, &job.id, 30);
    assert_eq!(done.status, "succeeded", "error: {:?}", done.error);
    let text = std::fs::read_to_string(dir.join("packaged.md")).unwrap();
    assert!(text.contains("## `src/lib.rs`"));
    assert!(text.contains("pub fn x()"));
    assert!(!text.contains("SECRET=1"), "secret must never be packaged");
    assert!(
        done.log.contains("including src/lib.rs"),
        "log: {}",
        done.log
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn publish_export_job_uses_convert_path() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let db = Arc::new(Database::open_in_memory().unwrap());
    let manager = manager_with_db(Arc::clone(&db), engine);
    let dir = tmpdir("weavon-gui-p3-publish");
    let input = dir.join("doc.md");
    std::fs::write(&input, "# Hello\n\nWorld.\n").unwrap();
    let job = manager
        .submit_publish_export(PublishExportRequest {
            input_path: input.display().to_string(),
            from_format: "markdown".to_string(),
            target_id: "html".to_string(),
            output_path: Some(dir.join("doc.html").display().to_string()),
        })
        .unwrap();
    let done = wait_for_terminal(&db, &job.id, 60);
    assert_eq!(done.status, "succeeded", "error: {:?}", done.error);
    let html = std::fs::read_to_string(dir.join("doc.html")).unwrap();
    assert!(html.contains("Hello"));
    // Unknown target fails as a failed job, not a panic.
    let bad = manager
        .submit_publish_export(PublishExportRequest {
            input_path: input.display().to_string(),
            from_format: "markdown".to_string(),
            target_id: "slides".to_string(),
            output_path: None,
        })
        .unwrap();
    assert_eq!(bad.status, "failed");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn print_preview_wraps_rendered_html() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let dir = tmpdir("weavon-gui-p3-print");
    let file = dir.join("doc.md");
    std::fs::write(&file, "# Title\n\nText.\n").unwrap();
    let preview = print_preview_html(&engine, &file, "markdown").unwrap();
    assert!(preview.html.contains("@media print"));
    assert!(preview.html.contains("Title"));
    assert!(preview.html.contains("pagination is approximate"));
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// Search / FTS5 migration v3, llms.txt
// ---------------------------------------------------------------------------

#[test]
fn migration_v3_creates_fts_table() {
    let db = Database::open_in_memory().unwrap();
    assert!(db.fts_available(), "bundled SQLite must have FTS5");
    assert!(db.fts_table_exists());
}

#[test]
fn search_reindex_and_llms_txt_through_db() {
    let db = Database::open_in_memory().unwrap();
    let dir = tmpdir("weavon-gui-p3-search");
    let file = dir.join("notes.md");
    std::fs::write(&file, "# Field Notes\n\nThe quick brown fox.\n").unwrap();
    db.add_library_item(&LibraryItem {
        id: "lib-1".to_string(),
        path: file.display().to_string(),
        added_at: now_iso(),
        collection_id: None,
        favorite: false,
        tags: Vec::new(),
    })
    .unwrap();
    let stats = reindex(&db).unwrap();
    assert!(stats.fts_available);
    assert_eq!(stats.indexed_items, 1);
    let hits = search_fulltext(&db, "quick brown", 10).unwrap();
    assert_eq!(hits.len(), 1);
    let llms = generate_llms_txt(&db, &dir.join("llms.txt")).unwrap();
    assert_eq!(llms.entries, 1);
    let text = std::fs::read_to_string(dir.join("llms.txt")).unwrap();
    assert!(text.contains("Field Notes"));
    let _ = std::fs::remove_dir_all(&dir);
}

// ---------------------------------------------------------------------------
// AI diagnostics / stub flow, TTS / PDF evaluations
// ---------------------------------------------------------------------------

#[test]
fn ai_diagnostics_and_stub_provider_listed() {
    let db = Database::open_in_memory().unwrap();
    let providers = list_providers(&db).unwrap();
    assert_eq!(providers[0].id, "local-stub");
    let diag = ai_diagnostics(&db).unwrap();
    // On this VM the keyring backend is expected to be unavailable
    // (no Secret Service); either way the report must be explicit.
    if !diag.keyring_available {
        assert!(!diag.reason.is_empty());
    }
    // The probe must not panic when no store exists.
    let _ = KeyringSecretStore::probe();
    let _ = AiEditStore::new();
}

#[test]
fn tts_and_pdf_diagnostics_report_absence() {
    let diag = tts_diagnostics();
    assert!(!diag.available, "no TTS engine is installed on this VM");
    assert!(!diag.translation_available);
    let engine = Engine::from_path(PathBuf::from("/nonexistent/weavon"));
    let pdf = pdf_diagnostics(&engine);
    assert!(!pdf.compress_available, "no qpdf/gs on this VM");
    assert!(!pdf.encrypt_available);
    assert!(
        pdf.reason
            .contains("no PDF compression/encryption available")
    );
}

#[test]
fn regex_and_sanitize_round_trip_on_disk() {
    let dir = tmpdir("weavon-gui-p3-regex");
    let file = dir.join("doc.md");
    std::fs::write(&file, "order 123 and 456\n").unwrap();
    let preview = weavon_gui_core::regex_tools::preview_replacement(
        &std::fs::read_to_string(&file).unwrap(),
        r"\d+",
        "NUM",
    )
    .unwrap();
    assert_eq!(preview.replacement_count, 2);
    let applied = weavon_gui_core::regex_tools::apply_replacement(&file, r"\d+", "NUM").unwrap();
    assert_eq!(applied.replacements, 2);
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "order NUM and NUM\n"
    );

    let html = dir.join("page.html");
    std::fs::write(&html, "<p>ok</p><script>bad()</script>").unwrap();
    let clean = weavon_gui_core::sanitize::sanitize_html(&std::fs::read_to_string(&html).unwrap());
    assert!(clean.changed);
    assert!(!clean.sanitized.contains("bad()"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn metadata_preview_without_engine_still_lists_frontmatter() {
    let engine = Engine::from_path(PathBuf::from("/nonexistent/weavon"));
    let dir = tmpdir("weavon-gui-p3-meta-noengine");
    let file = dir.join("doc.md");
    std::fs::write(&file, "---\ntitle: T\n---\n\n# Hi\n").unwrap();
    let preview = metadata_preview(&engine, &file).unwrap();
    assert!(preview.would_remove_frontmatter);
    assert_eq!(preview.items.len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}
