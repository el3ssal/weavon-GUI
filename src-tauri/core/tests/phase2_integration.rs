//! Phase 2 integration tests against the REAL Weavon binary (v0.3.0).
//!
//! Covers: `init --template` for all six templates, `build` batch jobs
//! (with and without `-t`), merge/split job round-trips,
//! `render_markdown_text`, watch-scan debounce against the real DB,
//! workflow runs end-to-end, and backup export/import round-trips.
//! Like `engine_integration.rs`, every test SKIPS gracefully when the
//! engine binary is absent.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use weavon_gui_core::backup::{export_backup, import_backup};
use weavon_gui_core::db::Database;
use weavon_gui_core::engine::Engine;
use weavon_gui_core::jobs::JobManager;
use weavon_gui_core::jobs::ops;
use weavon_gui_core::models::{
    BuildRequest, Job, MergeRequest, SplitRequest, WatchFolder, WorkflowDef, WorkflowStep,
};
use weavon_gui_core::now_iso;
use weavon_gui_core::templates::scaffold_template;
use weavon_gui_core::watch::scan_watch_folder;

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

fn write(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, content).unwrap();
}

#[test]
fn init_template_all_six() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    // Verified 2026-12-06 by running the real binary (file lists below).
    let expected: &[(&str, &[&str])] = &[
        ("paper", &["paper.md", "refs.bib", "weavon.yaml"]),
        ("resume", &["resume.md", "weavon.yaml"]),
        (
            "book",
            &["ch01.md", "ch02.md", "data/metrics.csv", "weavon.yaml"],
        ),
        ("slides", &["slides.md", "weavon.yaml"]),
        ("invoice", &["invoice.md", "items.csv", "weavon.yaml"]),
        ("report", &["report.md", "weavon.yaml"]),
    ];
    for (name, files) in expected {
        let dir = tmp.path().join(format!("tpl-{name}"));
        let result = scaffold_template(&engine, name, &dir).unwrap();
        assert_eq!(result.dir, dir.display().to_string());
        assert_eq!(result.files, *files, "template {name} file list");
        for f in *files {
            assert!(dir.join(f).is_file(), "template {name}: missing {f}");
        }
    }
    assert!(scaffold_template(&engine, "nope", &tmp.path().join("bad")).is_err());
}

#[test]
fn build_batch_without_and_with_target() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let a = tmp.path().join("a.md");
    let b = tmp.path().join("b.md");
    write(&a, "# A\n\nHello A.\n");
    write(&b, "# B\n\nHello B.\n");
    let db = Arc::new(Database::open_in_memory().unwrap());
    let manager = JobManager::new(engine, Arc::clone(&db));

    // No target: default output is html per input.
    let out_dir = tmp.path().join("out-default");
    let job = manager
        .submit_build(BuildRequest {
            inputs: vec![a.display().to_string(), b.display().to_string()],
            output_dir: out_dir.display().to_string(),
            target: None,
        })
        .unwrap();
    let done = wait_for_terminal(&db, &job.id, 60);
    assert_eq!(
        done.status, "succeeded",
        "log: {}\nerror: {:?}",
        done.log, done.error
    );
    assert!(out_dir.join("a.html").is_file());
    assert!(out_dir.join("b.html").is_file());
    let result: serde_json::Value =
        serde_json::from_str(done.result_json.as_deref().unwrap()).unwrap();
    assert_eq!(
        result["output_dir"].as_str(),
        Some(out_dir.to_str().unwrap())
    );

    // Explicit -t docx: one docx per input.
    let out_dir2 = tmp.path().join("out-docx");
    let job = manager
        .submit_build(BuildRequest {
            inputs: vec![a.display().to_string()],
            output_dir: out_dir2.display().to_string(),
            target: Some("docx".to_string()),
        })
        .unwrap();
    let done = wait_for_terminal(&db, &job.id, 60);
    assert_eq!(
        done.status, "succeeded",
        "log: {}\nerror: {:?}",
        done.log, done.error
    );
    assert!(out_dir2.join("a.docx").is_file());
}

#[test]
fn merge_and_split_jobs_round_trip() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let a = tmp.path().join("a.md");
    let b = tmp.path().join("b.md");
    write(&a, "# Alpha\n\nalpha body\n");
    write(&b, "# Beta\n\nbeta body\n");
    let db = Arc::new(Database::open_in_memory().unwrap());
    let manager = JobManager::new(engine, Arc::clone(&db));

    let merged = tmp.path().join("merged.md");
    let job = manager
        .submit_merge(MergeRequest {
            input_paths: vec![a.display().to_string(), b.display().to_string()],
            output_path: merged.display().to_string(),
            separator: String::new(), // empty -> default "\n\n---\n\n"
        })
        .unwrap();
    let done = wait_for_terminal(&db, &job.id, 30);
    assert_eq!(
        done.status, "succeeded",
        "log: {}\nerror: {:?}",
        done.log, done.error
    );
    let text = std::fs::read_to_string(&merged).unwrap();
    assert!(text.contains("# Alpha"));
    assert!(text.contains("# Beta"));
    assert!(
        text.contains("\n\n---\n\n"),
        "default separator missing: {text:?}"
    );
    let result: serde_json::Value =
        serde_json::from_str(done.result_json.as_deref().unwrap()).unwrap();
    assert_eq!(result["inputs"].as_u64(), Some(2));
    assert!(result["output_bytes"].as_u64().unwrap() > 0);

    // Split the merged doc back into parts at level 1.
    let parts_dir = tmp.path().join("parts");
    let job = manager
        .submit_split(SplitRequest {
            input_path: merged.display().to_string(),
            level: 1,
            output_dir: parts_dir.display().to_string(),
        })
        .unwrap();
    let done = wait_for_terminal(&db, &job.id, 30);
    assert_eq!(
        done.status, "succeeded",
        "log: {}\nerror: {:?}",
        done.log, done.error
    );
    let result: serde_json::Value =
        serde_json::from_str(done.result_json.as_deref().unwrap()).unwrap();
    let parts = result["parts"].as_array().unwrap();
    assert_eq!(parts.len(), 2);
    assert!(parts_dir.join("alpha.md").is_file());
    assert!(parts_dir.join("beta.md").is_file());
    assert!(
        std::fs::read_to_string(parts_dir.join("alpha.md"))
            .unwrap()
            .starts_with("# Alpha")
    );

    // Retry works for the merge job.
    let retried = manager.retry_job(&job.id).unwrap();
    assert_ne!(retried.id, job.id);
    let done2 = wait_for_terminal(&db, &retried.id, 30);
    assert_eq!(done2.status, "succeeded");
}

#[test]
fn render_markdown_text_uses_real_engine() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let preview = ops::render_markdown_text_op(
        &engine,
        "# Hello\n\nSome **bold** text.\n",
        "markdown",
        false,
        false,
    )
    .unwrap();
    assert!(preview.html.contains("Hello"));
    assert!(preview.html.contains("<h1"));
    assert!(preview.html.contains("<strong>bold</strong>"));
}

#[test]
fn watch_scan_debounce_with_library_dedupe() {
    let Some(_engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let watched = tmp.path().join("watched");
    std::fs::create_dir_all(&watched).unwrap();
    let a = watched.join("a.md");
    write(&a, "v1\n");
    let db = Database::open_in_memory().unwrap();
    db.insert_watch_folder(&WatchFolder {
        id: "wf-1".to_string(),
        path: watched.display().to_string(),
        added_at: now_iso(),
        last_scan_at: None,
    })
    .unwrap();

    // First scan: debounce, no event, nothing in the library.
    let events = scan_watch_folder(&db, "wf-1").unwrap();
    assert!(events.is_empty());
    assert!(db.list_library().unwrap().is_empty());
    // Second scan: stable -> "added", imported into the library.
    let events = scan_watch_folder(&db, "wf-1").unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, "added");
    assert_eq!(db.list_library().unwrap().len(), 1);
    // Third scan: nothing new.
    assert!(scan_watch_folder(&db, "wf-1").unwrap().is_empty());
    // Modify (different size so the change is visible within one second).
    write(&a, "v2 — much longer content\n");
    assert!(scan_watch_folder(&db, "wf-1").unwrap().is_empty());
    let events = scan_watch_folder(&db, "wf-1").unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, "changed");
    // Still one library row (dedupe by path).
    assert_eq!(db.list_library().unwrap().len(), 1);
    // Delete -> "removed".
    std::fs::remove_file(&a).unwrap();
    let events = scan_watch_folder(&db, "wf-1").unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, "removed");
    // A "watch" job row was recorded for every scan.
    let jobs = db.list_jobs(20).unwrap();
    assert!(
        jobs.iter()
            .all(|j| j.kind == "watch" && j.status == "succeeded")
    );
    assert!(jobs.len() >= 6);
}

#[test]
fn workflow_run_end_to_end() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let a = tmp.path().join("a.md");
    let b = tmp.path().join("b.md");
    write(&a, "# Alpha\n\nalpha body with enough text to chunk.\n");
    write(&b, "# Beta\n\nbeta body with enough text to chunk.\n");
    let db = Arc::new(Database::open_in_memory().unwrap());
    let merged = tmp.path().join("merged.md");
    let merged_html = tmp.path().join("merged.html");
    let chunks = tmp.path().join("chunks.jsonl");
    let build_dir = tmp.path().join("built");
    db.upsert_workflow(&WorkflowDef {
        id: "wf-e2e".to_string(),
        name: "e2e".to_string(),
        steps: vec![
            WorkflowStep {
                kind: "merge".to_string(),
                params_json: serde_json::json!({
                    "input_paths": [a.display().to_string(), b.display().to_string()],
                    "separator": "\n",
                    "output_path": merged.display().to_string(),
                })
                .to_string(),
            },
            WorkflowStep {
                kind: "convert".to_string(),
                params_json: serde_json::json!({
                    "input_path": merged.display().to_string(),
                    "from_format": "markdown",
                    "to_format": "html",
                    "output_path": merged_html.display().to_string(),
                })
                .to_string(),
            },
            WorkflowStep {
                kind: "chunk".to_string(),
                params_json: serde_json::json!({
                    "input_path": merged.display().to_string(),
                    "max_tokens": 512,
                    "output_path": chunks.display().to_string(),
                })
                .to_string(),
            },
            WorkflowStep {
                kind: "build".to_string(),
                params_json: serde_json::json!({
                    "inputs": [a.display().to_string(), b.display().to_string()],
                    "output_dir": build_dir.display().to_string(),
                    "target": "html",
                })
                .to_string(),
            },
        ],
        created_at: now_iso(),
    })
    .unwrap();
    let manager = JobManager::new(engine, Arc::clone(&db));
    let job = manager.submit_workflow("wf-e2e", false).unwrap();
    let done = wait_for_terminal(&db, &job.id, 120);
    assert_eq!(
        done.status, "succeeded",
        "log: {}\nerror: {:?}",
        done.log, done.error
    );
    // result_json MUST be a JSON array of step results (frontend contract).
    let results: serde_json::Value =
        serde_json::from_str(done.result_json.as_deref().unwrap()).unwrap();
    assert!(
        results.is_array(),
        "result_json must be an array: {results}"
    );
    let results = results.as_array().unwrap();
    assert_eq!(results.len(), 4);
    for r in results {
        assert_eq!(r["status"], "succeeded", "step failed: {r}");
        assert!(r["error"].is_null(), "step error: {r}");
    }
    assert_eq!(results[0]["kind"], "merge");
    assert_eq!(results[1]["kind"], "convert");
    assert_eq!(results[2]["kind"], "chunk");
    assert_eq!(results[3]["kind"], "build");
    assert!(merged_html.is_file());
    assert!(chunks.is_file());
    assert!(build_dir.join("a.html").is_file());
    assert!(build_dir.join("b.html").is_file());
}

#[test]
fn workflow_first_failure_skips_rest() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let a = tmp.path().join("a.md");
    write(&a, "# A\n");
    let db = Arc::new(Database::open_in_memory().unwrap());
    db.upsert_workflow(&WorkflowDef {
        id: "wf-fail".to_string(),
        name: "failing".to_string(),
        steps: vec![
            WorkflowStep {
                kind: "convert".to_string(),
                params_json: serde_json::json!({
                    "input_path": tmp.path().join("missing.md").display().to_string(),
                    "from_format": "markdown",
                    "to_format": "html",
                })
                .to_string(),
            },
            WorkflowStep {
                kind: "merge".to_string(),
                params_json: serde_json::json!({
                    "input_paths": [a.display().to_string()],
                    "separator": "\n",
                    "output_path": tmp.path().join("out.md").display().to_string(),
                })
                .to_string(),
            },
        ],
        created_at: now_iso(),
    })
    .unwrap();
    let manager = JobManager::new(engine, Arc::clone(&db));
    let job = manager.submit_workflow("wf-fail", false).unwrap();
    let done = wait_for_terminal(&db, &job.id, 60);
    assert_eq!(done.status, "failed");
    assert!(done.error.as_deref().unwrap().contains("missing.md"));
    let results: serde_json::Value =
        serde_json::from_str(done.result_json.as_deref().unwrap()).unwrap();
    let results = results.as_array().unwrap();
    assert_eq!(results.len(), 2);
    assert_eq!(results[0]["status"], "failed");
    assert_eq!(results[1]["status"], "skipped");
    assert!(!tmp.path().join("out.md").exists());
}

#[test]
fn backup_round_trip_over_real_files() {
    let Some(_engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let db = Database::open_in_memory().unwrap();
    db.insert_preset(&weavon_gui_core::models::Preset {
        id: "p1".to_string(),
        name: "MD→HTML".to_string(),
        from_format: "markdown".to_string(),
        to_format: "html".to_string(),
        options_json: "{}".to_string(),
    })
    .unwrap();
    db.upsert_template(&weavon_gui_core::models::UserTemplate {
        id: "t1".to_string(),
        name: "Note".to_string(),
        content: "# Note\n".to_string(),
        created_at: now_iso(),
    })
    .unwrap();
    let path = tmp.path().join("backup.json");
    let summary = export_backup(&db, &path).unwrap();
    assert_eq!(summary.presets, 1);
    assert_eq!(summary.templates, 1);
    let db2 = Database::open_in_memory().unwrap();
    let imported = import_backup(&db2, &path).unwrap();
    assert_eq!(imported.presets, 1);
    assert_eq!(imported.templates, 1);
    assert_eq!(db2.list_presets().unwrap().len(), 1);
    assert_eq!(db2.list_templates().unwrap().len(), 1);
}
