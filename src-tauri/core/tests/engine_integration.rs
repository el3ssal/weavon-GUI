//! Integration tests against the REAL Weavon binary (v0.3.3).
//!
//! The binary is resolved via `WEAVON_GUI_ENGINE_PATH` or the dev path
//! `src-tauri/binaries/weavon-<triple>`. If it is absent, every test SKIPS
//! gracefully (prints a reason, does not fail) — the unit tests in
//! `src/` still run. Outputs go to a temp dir, never into the repo.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use weavon_gui_core::capabilities::discover;
use weavon_gui_core::db::Database;
use weavon_gui_core::engine::Engine;
use weavon_gui_core::jobs::JobManager;
use weavon_gui_core::jobs::ops;
use weavon_gui_core::models::{ChunkRequest, ConvertRequest, Job, PageNumbers};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures");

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
    println!(
        "SKIP: no engine binary found (set WEAVON_GUI_ENGINE_PATH or run \
         scripts/fetch-engine.sh); dev path checked: {}",
        dev.display()
    );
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

fn sample_md(dir: &Path) -> PathBuf {
    let src = Path::new(FIXTURES).join("sample.md");
    let dst = dir.join("sample.md");
    std::fs::copy(src, &dst).unwrap();
    dst
}

#[test]
fn engine_status_and_capabilities() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let status = engine.status();
    assert!(
        status.available,
        "engine should be available: {:?}",
        status.error
    );
    assert_eq!(status.version.as_deref(), Some("0.3.3"));
    assert!(status.features.contains(&"server".to_string()));
    assert!(status.features.contains(&"lua".to_string()));

    let caps = discover(&engine).expect("capability discovery");
    assert_eq!(caps.version, "0.3.3");
    // Pinned v0.3.3 counts, measured from the real binary (2026-12-27).
    assert_eq!(
        caps.input_formats.len(),
        67,
        "input formats: {:?}",
        caps.input_formats
    );
    assert_eq!(
        caps.output_formats.len(),
        86,
        "output formats: {:?}",
        caps.output_formats
    );
    assert!(caps.input_formats.contains(&"markdown".to_string()));
    assert!(caps.input_formats.contains(&"pdf".to_string()));
    assert!(caps.output_formats.contains(&"html".to_string()));
    assert!(caps.output_formats.contains(&"docx".to_string()));
    assert!(caps.output_formats.contains(&"pdf".to_string()));
    for sub in ["chunk", "diff", "lint", "fmt", "inspect", "doctor"] {
        assert!(
            caps.subcommands.contains(&sub.to_string()),
            "missing subcommand {sub}"
        );
    }
    assert!(caps.pdf_engines.contains(&"embedded".to_string()));
}

#[test]
fn convert_markdown_to_html() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let input = sample_md(tmp.path());
    let db = Arc::new(Database::open_in_memory().unwrap());
    let manager = JobManager::new(engine, Arc::clone(&db));

    let out = tmp.path().join("out.html");
    let job = manager
        .submit_convert(ConvertRequest {
            input_path: input.display().to_string(),
            from_format: "markdown".to_string(),
            to_format: "html".to_string(),
            output_path: Some(out.display().to_string()),
            output_dir: None,
            overwrite: false,
            pdf_engine: None,
            standalone: false,
            toc: false,
            pdf_watermark: None,
            pdf_page_numbers: None,
            fail_if_warnings: false,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(job.status, "queued");
    let done = wait_for_terminal(&db, &job.id, 60);
    assert_eq!(
        done.status, "succeeded",
        "log: {}\nerror: {:?}",
        done.log, done.error
    );
    let html = std::fs::read_to_string(&out).unwrap();
    assert!(html.contains("Weavon Test"), "html missing heading: {html}");
    assert!(html.contains("اختبار عربي"), "html missing Arabic text");
    let result: serde_json::Value =
        serde_json::from_str(done.result_json.as_deref().unwrap()).unwrap();
    assert_eq!(result["output_path"].as_str(), Some(out.to_str().unwrap()));
    assert!(result["output_bytes"].as_u64().unwrap() > 0);
    // Conversion is recorded in recent_files.
    assert_eq!(db.list_recent(10).unwrap().len(), 1);
}

#[test]
fn convert_markdown_to_pdf_embedded() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let input = sample_md(tmp.path());
    let db = Arc::new(Database::open_in_memory().unwrap());
    let manager = JobManager::new(engine, Arc::clone(&db));

    let out = tmp.path().join("out.pdf");
    let job = manager
        .submit_convert(ConvertRequest {
            input_path: input.display().to_string(),
            from_format: "markdown".to_string(),
            to_format: "pdf".to_string(),
            output_path: Some(out.display().to_string()),
            output_dir: None,
            overwrite: false,
            pdf_engine: Some("embedded".to_string()),
            standalone: false,
            toc: false,
            pdf_watermark: None,
            pdf_page_numbers: None,
            fail_if_warnings: false,
            ..Default::default()
        })
        .unwrap();
    let done = wait_for_terminal(&db, &job.id, 120);
    assert_eq!(
        done.status, "succeeded",
        "log: {}\nerror: {:?}",
        done.log, done.error
    );
    let bytes = std::fs::read(&out).unwrap();
    assert!(bytes.starts_with(b"%PDF-"), "output is not a PDF");
    assert!(
        bytes.len() > 1000,
        "PDF suspiciously small: {}",
        bytes.len()
    );
}

#[test]
fn convert_markdown_to_pdf_with_watermark() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let input = sample_md(tmp.path());
    let db = Arc::new(Database::open_in_memory().unwrap());
    let manager = JobManager::new(engine, Arc::clone(&db));

    let out = tmp.path().join("watermarked.pdf");
    let job = manager
        .submit_convert(ConvertRequest {
            input_path: input.display().to_string(),
            from_format: "markdown".to_string(),
            to_format: "pdf".to_string(),
            output_path: Some(out.display().to_string()),
            output_dir: None,
            overwrite: false,
            // No pdf_engine picked: a watermark must imply embedded.
            pdf_engine: None,
            standalone: false,
            toc: false,
            pdf_watermark: Some("DRAFT".to_string()),
            pdf_page_numbers: None,
            fail_if_warnings: false,
            ..Default::default()
        })
        .unwrap();
    let done = wait_for_terminal(&db, &job.id, 120);
    assert_eq!(
        done.status, "succeeded",
        "log: {}\nerror: {:?}",
        done.log, done.error
    );
    let bytes = std::fs::read(&out).unwrap();
    assert!(bytes.starts_with(b"%PDF-"), "output is not a PDF");
    // The engine stamps the watermark as a background artifact with its
    // own ExtGState (WvnWmGs, /ca 0.16 in v0.3.0); its presence in the
    // file proves the stamp was applied, not just requested.
    let text = String::from_utf8_lossy(&bytes);
    assert!(text.contains("WvnWmGs"), "watermark ExtGState missing");
}

#[test]
fn convert_watermark_rejected_for_non_pdf_and_empty_text() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let input = sample_md(tmp.path());
    let db = Arc::new(Database::open_in_memory().unwrap());
    let manager = JobManager::new(engine, Arc::clone(&db));

    for (to_format, watermark) in [("html", "DRAFT"), ("pdf", "   ")] {
        let job = manager
            .submit_convert(ConvertRequest {
                input_path: input.display().to_string(),
                from_format: "markdown".to_string(),
                to_format: to_format.to_string(),
                output_path: Some(tmp.path().join("x.out").display().to_string()),
                output_dir: None,
                overwrite: true,
                pdf_engine: None,
                standalone: false,
                toc: false,
                pdf_watermark: Some(watermark.to_string()),
                pdf_page_numbers: None,
                fail_if_warnings: false,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(job.status, "failed", "{to_format}/{watermark:?}");
        assert!(job.error.is_some());
    }
}

#[test]
fn convert_page_numbers_with_watermark_multi_page_pdf() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    // Enough paragraphs for several pages so numbering increments.
    let mut md = String::from("# Title\n\n");
    for i in 1..=120 {
        md.push_str(&format!(
            "Paragraph {i}. Lorem ipsum dolor sit amet consectetur adipiscing elit sed do eiusmod tempor incididunt ut labore et dolore magna aliqua enim ad minim.\n\n"
        ));
    }
    let input = tmp.path().join("multi.md");
    std::fs::write(&input, md).unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let manager = JobManager::new(engine, Arc::clone(&db));
    let out = tmp.path().join("numbered.pdf");
    let job = manager
        .submit_convert(ConvertRequest {
            input_path: input.display().to_string(),
            from_format: "markdown".to_string(),
            to_format: "pdf".to_string(),
            output_path: Some(out.display().to_string()),
            output_dir: None,
            overwrite: false,
            pdf_engine: None,
            standalone: false,
            toc: false,
            // Watermark + page numbers together must both apply.
            pdf_watermark: Some("DRAFT".to_string()),
            pdf_page_numbers: Some(PageNumbers {
                style: "page".to_string(),
                start: 5,
            }),
            fail_if_warnings: false,
            ..Default::default()
        })
        .unwrap();
    let done = wait_for_terminal(&db, &job.id, 120);
    assert_eq!(
        done.status, "succeeded",
        "log: {}\nerror: {:?}",
        done.log, done.error
    );
    let bytes = std::fs::read(&out).unwrap();
    assert!(bytes.starts_with(b"%PDF-"));
    assert!(
        String::from_utf8_lossy(&bytes).contains("WvnWmGs"),
        "watermark missing alongside page numbers"
    );
    // Per-page numbers via pdftotext when available (absent on some CI
    // images; the argv/unit tests still cover the flag plumbing there).
    if let Ok(text) = std::process::Command::new("pdftotext")
        .arg(&out)
        .arg("-")
        .output()
    {
        let text = String::from_utf8_lossy(&text.stdout);
        let pages: Vec<&str> = text
            .split('\u{c}')
            .filter(|p| !p.trim().is_empty())
            .collect();
        assert!(
            pages.len() >= 3,
            "expected multi-page PDF, got {}",
            pages.len()
        );
        for (i, page) in pages.iter().enumerate() {
            let expected = format!("Page {}", 5 + i);
            assert!(
                page.trim_end().ends_with(&expected),
                "page {} should end with {expected:?}: {:?}",
                i + 1,
                &page[page.len().saturating_sub(80)..]
            );
        }
    }
}

#[test]
fn convert_page_numbers_rejected_for_non_pdf_and_bad_start() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let input = sample_md(tmp.path());
    let db = Arc::new(Database::open_in_memory().unwrap());
    let manager = JobManager::new(engine, Arc::clone(&db));
    for (to_format, style, start) in [
        ("epub", "plain", 1),
        ("docx", "plain", 1),
        ("pdf", "plain", 0),
        ("pdf", "footer", 1),
    ] {
        let job = manager
            .submit_convert(ConvertRequest {
                input_path: input.display().to_string(),
                from_format: "markdown".to_string(),
                to_format: to_format.to_string(),
                output_path: Some(tmp.path().join("x.out").display().to_string()),
                output_dir: None,
                overwrite: true,
                pdf_engine: None,
                standalone: false,
                toc: false,
                pdf_watermark: None,
                pdf_page_numbers: Some(PageNumbers {
                    style: style.to_string(),
                    start,
                }),
                fail_if_warnings: false,
                ..Default::default()
            })
            .unwrap();
        assert_eq!(job.status, "failed", "{to_format}/{style}/{start}");
        assert!(job.error.is_some());
    }
}

#[test]
fn convert_arabic_filename_with_spaces() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let src = Path::new(FIXTURES).join("تقرير اختبار Weavon.md");
    let input = tmp.path().join("تقرير اختبار Weavon.md");
    std::fs::copy(src, &input).unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let manager = JobManager::new(engine, Arc::clone(&db));

    let job = manager
        .submit_convert(ConvertRequest {
            input_path: input.display().to_string(),
            from_format: "markdown".to_string(),
            to_format: "html".to_string(),
            output_path: None,
            output_dir: None,
            overwrite: false,
            pdf_engine: None,
            standalone: true,
            toc: false,
            pdf_watermark: None,
            pdf_page_numbers: None,
            fail_if_warnings: false,
            ..Default::default()
        })
        .unwrap();
    let done = wait_for_terminal(&db, &job.id, 60);
    assert_eq!(
        done.status, "succeeded",
        "log: {}\nerror: {:?}",
        done.log, done.error
    );
    // Default output: alongside the input, same stem, .html extension.
    let expected = tmp.path().join("تقرير اختبار Weavon.html");
    assert!(
        expected.is_file(),
        "expected output missing: {}",
        expected.display()
    );
}

#[test]
fn convert_overwrite_refused_without_flag() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let input = sample_md(tmp.path());
    let out = tmp.path().join("out.html");
    std::fs::write(&out, "existing").unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let manager = JobManager::new(engine, Arc::clone(&db));

    let job = manager
        .submit_convert(ConvertRequest {
            input_path: input.display().to_string(),
            from_format: "markdown".to_string(),
            to_format: "html".to_string(),
            output_path: Some(out.display().to_string()),
            output_dir: None,
            overwrite: false,
            pdf_engine: None,
            standalone: false,
            toc: false,
            pdf_watermark: None,
            pdf_page_numbers: None,
            fail_if_warnings: false,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(job.status, "failed");
    assert!(job.error.as_deref().unwrap().contains("already exists"));
    assert_eq!(std::fs::read_to_string(&out).unwrap(), "existing");
}

#[test]
fn chunk_jsonl_parse() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let input = sample_md(tmp.path());
    let db = Arc::new(Database::open_in_memory().unwrap());
    let manager = JobManager::new(engine, Arc::clone(&db));

    let out = tmp.path().join("chunks.jsonl");
    let job = manager
        .submit_chunk(ChunkRequest {
            input_path: input.display().to_string(),
            max_tokens: 512,
            overlap: 64,
            output_path: Some(out.display().to_string()),
        })
        .unwrap();
    let done = wait_for_terminal(&db, &job.id, 60);
    assert_eq!(
        done.status, "succeeded",
        "log: {}\nerror: {:?}",
        done.log, done.error
    );
    let result: serde_json::Value =
        serde_json::from_str(done.result_json.as_deref().unwrap()).unwrap();
    let chunk_count = result["chunk_count"].as_u64().unwrap();
    let total_tokens = result["total_tokens"].as_u64().unwrap();
    assert!(chunk_count >= 1, "expected at least one chunk");
    assert!(total_tokens > 0);
    // Cross-check against the file itself: one JSON object per line.
    let text = std::fs::read_to_string(&out).unwrap();
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(lines.len() as u64, chunk_count);
    let first: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
    assert!(first.get("heading_path").is_some());
    assert!(first.get("token_estimate").is_some());
    assert!(first.get("char_count").is_some());
}

#[test]
fn lint_clean_file_has_no_diagnostics() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let input = sample_md(tmp.path());
    let result = ops::lint_document(&engine, &input).unwrap();
    assert!(result.diagnostics.is_empty(), "raw: {}", result.raw);
}

#[test]
fn lint_dirty_file_reports_diagnostics() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let dirty = tmp.path().join("dirty.md");
    std::fs::write(
        &dirty,
        "# Bad\n\n### Skipped heading\n\n[click here](https://example.com)\n",
    )
    .unwrap();
    let result = ops::lint_document(&engine, &dirty).unwrap();
    assert!(!result.diagnostics.is_empty());
    assert!(result.diagnostics.iter().any(|d| d.rule == "W001"));
    assert!(result.diagnostics.iter().all(|d| d.line.is_some()));
}

#[test]
fn inspect_reports_format_and_headings() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let input = sample_md(tmp.path());
    let result = ops::inspect_document(&engine, &input).unwrap();
    assert_eq!(result.format.as_deref(), Some("markdown"));
    assert!(result.headings.iter().any(|h| h.contains("Weavon Test")));
    assert!(result.headings.iter().any(|h| h.contains("Section Two")));
    assert!(result.raw.contains("\"format\""));
}

#[test]
fn diff_counts_one_added_line() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let a = tmp.path().join("a.md");
    let b = tmp.path().join("b.md");
    std::fs::write(&a, "# Title\n\nFirst paragraph.\n").unwrap();
    std::fs::write(&b, "# Title\n\nFirst paragraph.\n\nExtra line added.\n").unwrap();
    let result = ops::run_diff(&engine, &a, &b, "criticmarkup").unwrap();
    assert_eq!(result.format, "criticmarkup");
    assert_eq!(result.added, 1, "output: {}", result.output);
    assert_eq!(result.removed, 0);
    assert!(result.output.contains("{++Extra line added.++}"));
}

#[test]
fn format_preview_detects_change() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let messy = tmp.path().join("messy.md");
    std::fs::write(&messy, "#  Title\n\n\ntext\n").unwrap();
    let preview = ops::format_preview(&engine, &messy).unwrap();
    assert!(preview.changed);
    assert!(!preview.truncated_stdout);
    let formatted = preview.formatted;
    assert!(formatted.starts_with("# Title\n"));
    // The formatted output is canonical: formatting it again changes nothing.
    let formatted_path = tmp.path().join("formatted.md");
    std::fs::write(&formatted_path, &formatted).unwrap();
    let again = ops::format_preview(&engine, &formatted_path).unwrap();
    assert!(!again.changed, "fmt output should be idempotent");
}

#[test]
fn render_preview_html_round_trip() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let input = sample_md(tmp.path());
    let preview = ops::render_preview_html(&engine, &input, "markdown", false, false).unwrap();
    assert!(preview.html.contains("Weavon Test"));
    assert!(preview.html.contains("اختبار عربي"));
}

/// Item 14 acceptance (live engine): Arabic mermaid + inline chart
/// render to SVG in the preview, unsupported blocks warn through
/// structured diagnostics, and an external chart source is refused
/// without the separate consent and embedded with it.
#[test]
fn diagrams_and_charts_render_warn_and_gate_external_data() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let doc = "# مخطط\n\n```mermaid\nflowchart LR\n  A[البداية] --> B[النهاية]\n```\n\n\
               ```chart\ntype: bar\ntitle: المبيعات\ndata:\n  - label: الربع الأول\n    value: 10\n```\n\n\
               ```mermaid\nbogusType\n  A --> B\n```\n\n\
               ```chart\ntype: pie\ndata: [1]\n```\n";
    let preview = ops::render_markdown_text_op(&engine, doc, "markdown", true, true).unwrap();
    assert_eq!(preview.html.matches("<svg").count(), 2, "{}", preview.html);
    assert!(preview.html.contains("البداية"));
    assert!(preview.html.contains("الربع الأول"));
    let codes: Vec<&str> = preview
        .diagnostics
        .iter()
        .map(|d| d.code.as_str())
        .collect();
    assert!(codes.contains(&"W_DIAGRAM_UNSUPPORTED"), "{codes:?}");
    assert!(codes.contains(&"W_CHART_UNSUPPORTED"), "{codes:?}");
    // Off by default: the same document stays code blocks.
    let plain = ops::render_markdown_text_op(&engine, doc, "markdown", false, false).unwrap();
    assert!(!plain.html.contains("<svg"));

    // External chart data: refused without consent, embedded with.
    std::fs::write(tmp.path().join("data.csv"), "label,value\nAlpha,5\n").unwrap();
    let ext = tmp.path().join("ext.md");
    std::fs::write(&ext, "```chart\ntype: bar\nsource: data.csv\n```\n").unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let manager = JobManager::new(engine, Arc::clone(&db));
    let convert = |consent: bool, out_name: &str| {
        let out = tmp.path().join(out_name);
        let job = manager
            .submit_convert(ConvertRequest {
                input_path: ext.display().to_string(),
                from_format: "markdown".to_string(),
                to_format: "html".to_string(),
                output_path: Some(out.display().to_string()),
                overwrite: true,
                charts: true,
                chart_external_sources: consent,
                ..Default::default()
            })
            .unwrap();
        (wait_for_terminal(&db, &job.id, 60), out)
    };
    let (refused, refused_out) = convert(false, "refused.html");
    assert_eq!(refused.status, "failed");
    assert!(
        refused
            .error
            .as_deref()
            .unwrap_or("")
            .contains("external chart data"),
        "{:?}",
        refused.error
    );
    assert!(!refused_out.exists());
    let (done, out) = convert(true, "embedded.html");
    assert_eq!(done.status, "succeeded", "log: {}", done.log);
    let html = std::fs::read_to_string(&out).unwrap();
    assert!(html.contains("<svg") && html.contains("Alpha"), "{html}");
}

#[test]
fn cancel_unknown_and_finished_jobs() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let db = Arc::new(Database::open_in_memory().unwrap());
    let manager = JobManager::new(engine, Arc::clone(&db));
    assert!(!manager.cancel_job("no-such-job").unwrap());

    let tmp = tempfile::tempdir().unwrap();
    let input = sample_md(tmp.path());
    let job = manager
        .submit_convert(ConvertRequest {
            input_path: input.display().to_string(),
            from_format: "markdown".to_string(),
            to_format: "html".to_string(),
            output_path: None,
            output_dir: None,
            overwrite: false,
            pdf_engine: None,
            standalone: false,
            toc: false,
            pdf_watermark: None,
            pdf_page_numbers: None,
            fail_if_warnings: false,
            ..Default::default()
        })
        .unwrap();
    let done = wait_for_terminal(&db, &job.id, 60);
    assert_eq!(done.status, "succeeded");
    assert!(!manager.cancel_job(&job.id).unwrap());
}

#[test]
fn retry_job_resubmits() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let input = sample_md(tmp.path());
    let db = Arc::new(Database::open_in_memory().unwrap());
    let manager = JobManager::new(engine, Arc::clone(&db));

    let job = manager
        .submit_convert(ConvertRequest {
            input_path: input.display().to_string(),
            from_format: "markdown".to_string(),
            to_format: "html".to_string(),
            output_path: None,
            output_dir: None,
            overwrite: true,
            pdf_engine: None,
            standalone: false,
            toc: false,
            pdf_watermark: None,
            pdf_page_numbers: None,
            fail_if_warnings: false,
            ..Default::default()
        })
        .unwrap();
    let done = wait_for_terminal(&db, &job.id, 60);
    assert_eq!(done.status, "succeeded");
    let retried = manager.retry_job(&job.id).unwrap();
    assert_ne!(retried.id, job.id);
    let done2 = wait_for_terminal(&db, &retried.id, 60);
    assert_eq!(done2.status, "succeeded");
}

#[test]
fn doctor_raw_output() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let raw = engine.doctor().unwrap();
    assert!(raw.contains("weavon 0.3.3"));
    assert!(raw.contains("pdf engines:"));
    assert!(raw.contains("embedded: built-in"));
}

#[test]
fn inspect_extras_links_and_asset_extraction() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("assets")).unwrap();
    // 1x1 PNG.
    let png: Vec<u8> = vec![
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00,
        0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49,
        0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    std::fs::write(dir.path().join("assets/pic.png"), &png).unwrap();
    std::fs::write(dir.path().join("exists.md"), "hello").unwrap();
    let doc = dir.path().join("doc.md");
    std::fs::write(
        &doc,
        "---\ntitle: Test\nauthor: Ahmed\n---\n\n# عنوان رئيسي\n\n[ext](https://example.com) [ok](exists.md) [gone](missing.md) \
         [anchor](#عنوان-رئيسي) [bad](#nope)\n\n![صورة](assets/pic.png)\n\n![gone](assets/gone.jpg)\n",
    )
    .unwrap();

    // Rich inspect fields come from the engine, not invented.
    let insp = ops::inspect_document(&engine, &doc).unwrap();
    assert_eq!(insp.format.as_deref(), Some("markdown"));
    assert_eq!(insp.mode.as_deref(), Some("native"));
    assert!(insp.metadata_keys.contains(&"title".to_string()));
    assert!(!insp.extensions.is_empty());
    let counts = insp.counts.expect("counts present");
    assert_eq!(counts.images, 2);
    assert_eq!(counts.links, 5);
    assert_eq!(insp.outline[0].level, 1);

    // Local/anchor checking; external stays unchecked (no network).
    let links = weavon_gui_core::inspect_extras::document_links(&engine, &doc).unwrap();
    assert_eq!(links.links.len(), 7);
    assert_eq!(
        links.broken, 3,
        "missing.md + #nope + gone.jpg: {:?}",
        links.links
    );
    assert_eq!(links.unchecked, 1);
    assert!(
        links
            .links
            .iter()
            .any(|l| l.target == "https://example.com" && l.status == "unchecked")
    );
    assert!(
        links.links.iter().any(|l| l.kind == "image"
            && l.status == "ok"
            && l.size_bytes == Some(png.len() as u64))
    );

    // Asset extraction copies the real image; the missing one warns.
    let out_dir = dir.path().join("extracted");
    std::fs::create_dir_all(&out_dir).unwrap();
    let res = weavon_gui_core::inspect_extras::extract_assets(&engine, &doc, &out_dir).unwrap();
    assert_eq!(res.assets.len(), 1, "{:?}", res.assets);
    assert!(res.assets[0].path.ends_with("pic.png"));
    assert_eq!(res.assets[0].size_bytes, png.len() as u64);
    assert!(
        res.warnings.contains("gone.jpg"),
        "warnings: {}",
        res.warnings
    );

    // Nonexistent output folder is an honest error, not a silent create.
    assert!(
        weavon_gui_core::inspect_extras::extract_assets(&engine, &doc, &dir.path().join("nope"))
            .is_err()
    );
}

#[test]
fn convert_pdf_resolves_relative_image_from_document_folder() {
    // A1: the engine resolves relative resources from its CWD, so
    // Engine::command runs in the input document's folder. A relative
    // image next to the document must be found (no W_PDF_IMAGE_FALLBACK
    // warning in the job log) even though the app/test CWD is elsewhere.
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    // 1x1 transparent PNG.
    let png: [u8; 67] = [
        0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44,
        0x52, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F,
        0x15, 0xC4, 0x89, 0x00, 0x00, 0x00, 0x0A, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0x00,
        0x01, 0x00, 0x00, 0x05, 0x00, 0x01, 0x0D, 0x0A, 0x2D, 0xB4, 0x00, 0x00, 0x00, 0x00, 0x49,
        0x45, 0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
    ];
    std::fs::write(tmp.path().join("pic.png"), png).unwrap();
    let input = tmp.path().join("with-image.md");
    std::fs::write(&input, "# Doc\n\n![pic](pic.png)\n").unwrap();
    let output = tmp.path().join("with-image.pdf");

    let db = Arc::new(Database::open_in_memory().unwrap());
    let manager = JobManager::new(engine, Arc::clone(&db));
    let job = manager
        .submit_convert(ConvertRequest {
            input_path: input.display().to_string(),
            from_format: "markdown".to_string(),
            to_format: "pdf".to_string(),
            output_path: Some(output.display().to_string()),
            output_dir: None,
            overwrite: true,
            pdf_engine: Some("embedded".to_string()),
            standalone: false,
            toc: false,
            pdf_watermark: None,
            pdf_page_numbers: None,
            fail_if_warnings: false,
            ..Default::default()
        })
        .unwrap();
    let done = wait_for_terminal(&db, &job.id, 30);
    assert_eq!(done.status, "succeeded", "log: {}", done.log);
    assert!(
        !done.log.contains("W_PDF_IMAGE_FALLBACK"),
        "relative image was not resolved from the document folder: {}",
        done.log
    );
    assert!(output.is_file());
}

// ---------------------------------------------------------------------------
// Arabic font setup (B): guided `setup --fonts arabic`, verified live
// against v0.3.0 on 2026-12-10. All state lives in temp data dirs; the
// real user data folder is never touched.
// ---------------------------------------------------------------------------

use weavon_gui_core::fonts;

fn arabic_md(dir: &Path) -> PathBuf {
    let input = dir.join("arabic.md");
    std::fs::write(
        &input,
        "# عنوان\n\nمرحبا بالعالم، هذا اختبار للخط العربي.\n",
    )
    .unwrap();
    input
}

fn pdf_convert_request(input: &Path, output: &Path, fail_if_warnings: bool) -> ConvertRequest {
    ConvertRequest {
        input_path: input.display().to_string(),
        from_format: "markdown".to_string(),
        to_format: "pdf".to_string(),
        output_path: Some(output.display().to_string()),
        output_dir: None,
        overwrite: true,
        pdf_engine: None,
        standalone: false,
        toc: false,
        pdf_watermark: None,
        pdf_page_numbers: None,
        fail_if_warnings,
        ..Default::default()
    }
}

#[test]
fn arabic_font_absent_probe_and_bad_folder_install_fails_safely() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let data_dir = tmp.path().join("data");

    // Fresh data dir: probe reports absent (not an error).
    let status = fonts::arabic_font_status(&engine, &data_dir).unwrap();
    assert!(!status.installed, "{status:?}");
    assert!(status.fonts_dir.ends_with("fonts"), "{status:?}");
    assert_eq!(status.file_name, "DroidNaskh-Regular.ttf");

    // Empty folder: engine exits 4, nothing installs, still absent.
    let empty = tmp.path().join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    let err = fonts::install_arabic_from_folder(&engine, &data_dir, &empty).unwrap_err();
    assert!(err.contains("does not exist"), "{err}");
    assert!(
        !fonts::arabic_font_status(&engine, &data_dir)
            .unwrap()
            .installed
    );

    // Wrong file (SHA-256 mismatch): refused, nothing installs.
    let bad = tmp.path().join("bad");
    std::fs::create_dir_all(&bad).unwrap();
    std::fs::write(bad.join("DroidNaskh-Regular.ttf"), b"not a font").unwrap();
    let err = fonts::install_arabic_from_folder(&engine, &data_dir, &bad).unwrap_err();
    assert!(err.contains("SHA-256 mismatch"), "{err}");
    assert!(
        !fonts::arabic_font_status(&engine, &data_dir)
            .unwrap()
            .installed
    );
    assert!(!Path::new(&status.font_path).exists());
}

#[test]
fn arabic_pdf_without_font_pack_uses_builtin_fallback() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let data_dir = tmp.path().join("data");
    std::fs::create_dir_all(data_dir.join("fonts")).unwrap();
    engine.set_data_dir(data_dir);
    let input = arabic_md(tmp.path());
    let db = Arc::new(Database::open_in_memory().unwrap());
    let manager = JobManager::new(engine, Arc::clone(&db));

    // Engine v0.3.2 embeds a built-in Arabic fallback font (since v0.3.1)
    // (NotoSansArabic, per-glyph fallback): without the optional
    // font pack the conversion succeeds with NO glyph warning,
    // and the Arabic text round-trips through extract.
    let out = tmp.path().join("nofont.pdf");
    let job = manager
        .submit_convert(pdf_convert_request(&input, &out, false))
        .unwrap();
    let done = wait_for_terminal(&db, &job.id, 60);
    assert_eq!(done.status, "succeeded", "log: {}", done.log);
    assert!(
        !done.log.contains("W_PDF_GLYPH_MISSING"),
        "log: {}",
        done.log
    );
    assert!(out.is_file());

    // With the guard on, there is still no warning to fail on.
    let out2 = tmp.path().join("guarded.pdf");
    let job = manager
        .submit_convert(pdf_convert_request(&input, &out2, true))
        .unwrap();
    let done = wait_for_terminal(&db, &job.id, 60);
    assert_eq!(done.status, "succeeded", "log: {}", done.log);
    assert!(out2.is_file());
}

#[test]
fn arabic_font_install_from_folder_then_pdf_is_clean() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    // Needs the real pinned font file; CI has none and must not
    // download one in tests, so this runs only when pointed at a
    // local copy (verified locally 2026-12-10).
    let Ok(font_file) = std::env::var("WEAVON_GUI_TEST_ARABIC_FONT") else {
        println!("SKIP: WEAVON_GUI_TEST_ARABIC_FONT not set (real DroidNaskh-Regular.ttf)");
        return;
    };
    let font_file = PathBuf::from(font_file);
    if !font_file.is_file() {
        println!(
            "SKIP: WEAVON_GUI_TEST_ARABIC_FONT missing: {}",
            font_file.display()
        );
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let data_dir = tmp.path().join("data");
    let from = tmp.path().join("from");
    std::fs::create_dir_all(&from).unwrap();
    std::fs::copy(&font_file, from.join("DroidNaskh-Regular.ttf")).unwrap();

    let install = fonts::install_arabic_from_folder(&engine, &data_dir, &from).unwrap();
    assert!(install.status.installed, "{install:?}");
    assert!(
        install.message.contains("SHA-256 verified"),
        "{}",
        install.message
    );
    // Repeat install is a clean no-op ("already installed").
    let again = fonts::install_arabic_from_folder(&engine, &data_dir, &from).unwrap();
    assert!(again.status.installed);
    assert!(
        again.message.contains("already installed"),
        "{}",
        again.message
    );

    // The installed font is found via --data-dir: guarded Arabic PDF
    // conversion now succeeds with no glyph warning.
    engine.set_data_dir(data_dir);
    let input = arabic_md(tmp.path());
    let db = Arc::new(Database::open_in_memory().unwrap());
    let manager = JobManager::new(engine, Arc::clone(&db));
    let out = tmp.path().join("withfont.pdf");
    let job = manager
        .submit_convert(pdf_convert_request(&input, &out, true))
        .unwrap();
    let done = wait_for_terminal(&db, &job.id, 60);
    assert_eq!(done.status, "succeeded", "log: {}", done.log);
    assert!(
        !done.log.contains("W_PDF_GLYPH_MISSING"),
        "log: {}",
        done.log
    );
    assert!(out.is_file());
}

// -- Phase C: advanced convert options + audit/loss-report ----------

fn lossy_md(dir: &Path) -> PathBuf {
    let path = dir.join("lossy.md");
    std::fs::write(
        &path,
        "# Title\n\nSome **bold** and a footnote.[^1]\n\n[^1]: Note text.\n\n\
         $E=mc^2$\n\n[link](https://example.com) ![img](pic.png)\n",
    )
    .unwrap();
    path
}

#[test]
fn audit_reports_real_loss_and_lossless() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let input = lossy_md(tmp.path());
    let result = weavon_gui_core::audit::audit_document(
        &engine,
        &weavon_gui_core::models::AuditRequest {
            input_path: input.display().to_string(),
            from_format: Some("markdown".to_string()),
            to_format: "plain".to_string(),
            fail_on: None,
        },
    )
    .unwrap();
    // Default fail-on=never: dropped events still exit 0.
    assert_eq!(result.exit_code, Some(0));
    let report = result.report.expect("structured report");
    assert!(report.summary.dropped >= 2, "{report:?}");
    assert!(report.summary.fidelity_score < 100);
    assert_eq!(report.target_format, "plain");

    let plain = tmp.path().join("plain.md");
    std::fs::write(&plain, "# Hello\n\nJust a paragraph.\n").unwrap();
    let result = weavon_gui_core::audit::audit_document(
        &engine,
        &weavon_gui_core::models::AuditRequest {
            input_path: plain.display().to_string(),
            from_format: None,
            to_format: "html".to_string(),
            fail_on: Some("dropped".to_string()),
        },
    )
    .unwrap();
    let report = result.report.expect("lossless report");
    assert_eq!(report.summary.events, 0);
    assert_eq!(report.summary.status, "lossless");
}

#[test]
fn convert_pdf_preset_standard_and_loss_report() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let input = lossy_md(tmp.path());
    let db = Arc::new(Database::open_in_memory().unwrap());
    let manager = JobManager::new(engine, Arc::clone(&db));
    let out = tmp.path().join("preset.pdf");
    let job = manager
        .submit_convert(ConvertRequest {
            input_path: input.display().to_string(),
            from_format: "markdown".to_string(),
            to_format: "pdf".to_string(),
            output_path: Some(out.display().to_string()),
            overwrite: true,
            pdf_preset: Some("report".to_string()),
            pdf_standard: Some("a-2b".to_string()),
            metadata: vec![weavon_gui_core::models::MetadataEntry {
                key: "title".to_string(),
                value: "Lossy".to_string(),
            }],
            ..Default::default()
        })
        .unwrap();
    let done = wait_for_terminal(&db, &job.id, 60);
    assert_eq!(
        done.status, "succeeded",
        "log: {} error: {:?}",
        done.log, done.error
    );
    assert!(out.is_file());
    // Loss report is structured in result_json, not raw in the log.
    let result: serde_json::Value =
        serde_json::from_str(done.result_json.as_deref().unwrap()).unwrap();
    let report = &result["loss_report"];
    assert_eq!(report["target_format"], "pdf", "{result}");
    assert!(report["summary"]["events"].is_number());
    assert!(
        !done.log.contains("fidelity_score"),
        "raw loss JSON leaked into log: {}",
        done.log
    );
}

#[test]
fn convert_loss_report_never_blocks_and_invalid_options_fail_early() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let input = lossy_md(tmp.path());
    let db = Arc::new(Database::open_in_memory().unwrap());
    let manager = JobManager::new(engine, Arc::clone(&db));
    // Lossy plain conversion succeeds despite dropped events.
    let out = tmp.path().join("lossy.txt");
    let job = manager
        .submit_convert(ConvertRequest {
            input_path: input.display().to_string(),
            from_format: "markdown".to_string(),
            to_format: "plain".to_string(),
            output_path: Some(out.display().to_string()),
            overwrite: true,
            ..Default::default()
        })
        .unwrap();
    let done = wait_for_terminal(&db, &job.id, 60);
    assert_eq!(done.status, "succeeded", "log: {}", done.log);
    let result: serde_json::Value =
        serde_json::from_str(done.result_json.as_deref().unwrap()).unwrap();
    assert!(
        result["loss_report"]["summary"]["dropped"]
            .as_u64()
            .unwrap_or(0)
            >= 2,
        "{result}"
    );
    // Invalid option combination fails at submit, before the engine.
    let job = manager
        .submit_convert(ConvertRequest {
            input_path: input.display().to_string(),
            from_format: "markdown".to_string(),
            to_format: "html".to_string(),
            pdf_preset: Some("article".to_string()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(job.status, "failed");
    assert!(
        job.error.as_deref().unwrap_or("").contains("PDF"),
        "{:?}",
        job.error
    );
}

// ---------------------------------------------------------------------------
// Phase D: deep redact / diff / lint / fmt / inspect (real engine)
// ---------------------------------------------------------------------------

#[test]
fn redact_preview_counts_and_write_with_verify() {
    use weavon_gui_core::deep_tools::redact_document;
    use weavon_gui_core::models::RedactRequest;
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let input = tmp.path().join("doc.md");
    std::fs::write(
        &input,
        "---\ntitle: Fake Title\nauthor: Fake Person\n---\n# Heading\n\n\
         Contact fake.user@example.com. Project Falcon, ID EMP-12345.\n",
    )
    .unwrap();
    let base = RedactRequest {
        input_path: input.display().to_string(),
        profile: "all".to_string(),
        terms: vec!["Falcon".to_string()],
        patterns: vec!["EMP-\\d\\d\\d\\d\\d".to_string()],
        ignore_case: false,
        scrub_metadata: false,
        verify: false,
        output_path: None,
    };
    // Preview: counts only, writes nothing, no matched values anywhere.
    let preview = redact_document(&engine, &base).unwrap();
    let report = preview.report.expect("report parsed");
    assert_eq!(report.counts.get("email"), Some(&1));
    assert_eq!(report.counts.get("term"), Some(&1));
    assert_eq!(report.counts.get("pattern"), Some(&1));
    assert!(report.metadata_keys.contains(&"title".to_string()));
    assert!(!preview.raw.contains("fake.user@example.com"));
    assert!(preview.output_path.is_none());
    // Write + verify: file published, verification passed, values gone.
    let output = tmp.path().join("redacted.md");
    let written = redact_document(
        &engine,
        &RedactRequest {
            verify: true,
            output_path: Some(output.display().to_string()),
            ..base.clone()
        },
    )
    .unwrap();
    assert_eq!(written.exit_code, Some(0));
    let verification = written
        .report
        .expect("report")
        .verification
        .expect("verification present");
    assert!(verification.passed, "leaks: {:?}", verification.leaks);
    let text = std::fs::read_to_string(&output).unwrap();
    assert!(!text.contains("fake.user@example.com"));
    assert!(!text.contains("Falcon"));
    assert!(!text.contains("EMP-12345"));
    // Output == input is refused before spawning (engine would obey).
    let err = redact_document(
        &engine,
        &RedactRequest {
            output_path: Some(input.display().to_string()),
            ..base
        },
    )
    .unwrap_err();
    assert!(err.contains("same file"), "{err}");
}

#[test]
fn diff_docx_export_and_differs_flag() {
    use weavon_gui_core::deep_tools::run_diff_request;
    use weavon_gui_core::models::DiffRequest;
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let a = tmp.path().join("a.md");
    let b = tmp.path().join("b.md");
    std::fs::write(&a, "# Title\n\nThe quick brown fox jumps.\n").unwrap();
    std::fs::write(&b, "# Title\n\nThe quick red fox leaps high.\n").unwrap();
    let base = DiffRequest {
        a_path: a.display().to_string(),
        b_path: b.display().to_string(),
        format: "criticmarkup".to_string(),
        word_level: None,
        author: None,
        date: None,
        output_path: None,
    };
    // Differing is a result, not an error; identical differs=false.
    let result = run_diff_request(&engine, &base).unwrap();
    assert!(result.differs);
    assert_eq!(result.exit_code, Some(1));
    assert!(result.output.contains("{~~brown~>red~~}"));
    let same = run_diff_request(
        &engine,
        &DiffRequest {
            b_path: a.display().to_string(),
            ..base.clone()
        },
    )
    .unwrap();
    assert!(!same.differs);
    assert_eq!(same.exit_code, Some(0));
    // Word-level off: whole-block markers, no substitution spans.
    let block = run_diff_request(
        &engine,
        &DiffRequest {
            word_level: Some(false),
            ..base.clone()
        },
    )
    .unwrap();
    assert!(block.output.contains("{--The quick brown fox jumps.--}"));
    // docx tracked-changes export through the engine to a file.
    let docx = tmp.path().join("diff.docx");
    let exported = run_diff_request(
        &engine,
        &DiffRequest {
            format: "docx".to_string(),
            author: Some("Fake Author".to_string()),
            date: Some("2026-01-02".to_string()),
            output_path: Some(docx.display().to_string()),
            ..base.clone()
        },
    )
    .unwrap();
    assert!(exported.differs);
    assert_eq!(
        exported.output_path.as_deref(),
        Some(docx.display().to_string().as_str())
    );
    let bytes = std::fs::read(&docx).unwrap();
    assert!(bytes.starts_with(b"PK"), "docx is a zip package");
    // Exporting over an input is refused.
    let err = run_diff_request(
        &engine,
        &DiffRequest {
            format: "markdown".to_string(),
            output_path: Some(b.display().to_string()),
            ..base
        },
    )
    .unwrap_err();
    assert!(err.contains("same file"), "{err}");
}

#[test]
fn lint_options_and_sarif_export() {
    use weavon_gui_core::deep_tools::{lint_document_with_options, lint_sarif_export};
    use weavon_gui_core::models::LintOptions;
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let dirty = tmp.path().join("dirty.md");
    std::fs::write(
        &dirty,
        "# Top\n\n### Skipped\n\n![](image.png)\n\n[click here](https://example.com)\n",
    )
    .unwrap();
    let result = lint_document_with_options(&engine, &dirty, &LintOptions::default()).unwrap();
    assert_eq!(result.exit_code, Some(1), "findings = exit 1, not an error");
    let w001 = result
        .diagnostics
        .iter()
        .find(|d| d.rule == "W001")
        .expect("W001 present");
    assert_eq!(w001.span.as_ref().and_then(|s| s.start_line), Some(3));
    assert!(w001.help.is_some());
    // Disabling W001 removes exactly that rule; fail-on never exits 0.
    let filtered = lint_document_with_options(
        &engine,
        &dirty,
        &LintOptions {
            disabled_rules: vec!["W001".to_string()],
            fail_on: Some("never".to_string()),
        },
    )
    .unwrap();
    assert_eq!(filtered.exit_code, Some(0));
    assert!(filtered.diagnostics.iter().all(|d| d.rule != "W001"));
    assert!(!filtered.diagnostics.is_empty());
    // SARIF export writes a real SARIF 2.1.0 file.
    let sarif_path = tmp.path().join("lint.sarif");
    let exported =
        lint_sarif_export(&engine, &dirty, &LintOptions::default(), &sarif_path).unwrap();
    assert_eq!(exported.exit_code, Some(1));
    let sarif: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&sarif_path).unwrap()).unwrap();
    assert_eq!(sarif["version"], "2.1.0");
    assert!(!sarif["runs"][0]["results"].as_array().unwrap().is_empty());
}

#[test]
fn fmt_check_and_inspect_ast_sections() {
    use weavon_gui_core::deep_tools::{format_preview_with_options, inspect_section};
    use weavon_gui_core::models::FormatOptions;
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let messy = tmp.path().join("messy.md");
    std::fs::write(
        &messy,
        "#  Title\n\nSome text here that is quite long and should wrap around \
         when columns are small enough yes indeed.\n",
    )
    .unwrap();
    let preview = format_preview_with_options(&engine, &messy, &FormatOptions::default()).unwrap();
    assert!(preview.changed);
    assert!(preview.needs_format, "check_raw: {}", preview.check_raw);
    // wrap=auto with narrow columns rewraps; check agrees it differs.
    let wrapped = format_preview_with_options(
        &engine,
        &messy,
        &FormatOptions {
            wrap: Some("auto".to_string()),
            columns: Some(40),
        },
    )
    .unwrap();
    assert!(wrapped.formatted.lines().all(|l| l.len() <= 44));
    // A canonical file needs no formatting.
    let clean = tmp.path().join("clean.md");
    std::fs::write(&clean, &preview.formatted).unwrap();
    let again = format_preview_with_options(&engine, &clean, &FormatOptions::default()).unwrap();
    assert!(!again.changed);
    assert!(!again.needs_format);
    // Inspect sections: meta keys only, extensions, AST block tree.
    let doc = tmp.path().join("doc.md");
    std::fs::write(
        &doc,
        "---\ntitle: T\nauthor: A\n---\n# Head\n\nPara.\n\n- one\n- two\n",
    )
    .unwrap();
    let meta = inspect_section(&engine, &doc, "meta").unwrap();
    assert_eq!(meta.items, vec!["author", "title"]);
    let extensions = inspect_section(&engine, &doc, "extensions").unwrap();
    assert!(extensions.items.iter().any(|e| e == "pipe_tables"));
    let ast = inspect_section(&engine, &doc, "ast").unwrap();
    let labels: Vec<&str> = ast.ast.iter().map(|l| l.label.as_str()).collect();
    assert!(labels.contains(&"Header"), "{labels:?}");
    assert!(labels.contains(&"BulletList"), "{labels:?}");
    assert!(ast.ast.iter().any(|l| l.label == "Plain" && l.depth == 1));
}

// ---------------------------------------------------------------------------
// Item 8: extract / PDF reader / scanned-PDF OCR / llms.txt
// ---------------------------------------------------------------------------

fn extract_req(path: &Path) -> weavon_gui_core::models::ExtractRequest {
    weavon_gui_core::models::ExtractRequest {
        input_path: path.display().to_string(),
        from_format: None,
        output_format: "markdown".to_string(),
        clean: false,
        main_content: false,
        ocr_scanned_pdf: false,
        ocr_language: None,
        output_path: None,
    }
}

#[test]
fn extract_html_main_content_clean_and_llm_markdown() {
    use weavon_gui_core::extract::extract_document;
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let page = tmp.path().join("page.html");
    std::fs::write(
        &page,
        "<!DOCTYPE html><html><head><title>Test Article</title></head><body>\
         <nav><a href=\"/\">Home nav</a></nav><header>Site banner</header>\
         <article><h1>Main Heading</h1><p>First paragraph of the article.</p>\
         <table><tr><th>A</th><th>B</th></tr><tr><td>1</td><td>2</td></tr></table></article>\
         <aside>Sidebar ad</aside><footer>Footer note</footer></body></html>",
    )
    .unwrap();
    let helper = Path::new("/nonexistent/weavon-gui");

    // Full extraction keeps nav/footer; title + headings structured.
    let full = extract_document(&engine, &extract_req(&page), helper).unwrap();
    assert_eq!(full.format, "html");
    assert_eq!(full.title.as_deref(), Some("Test Article"));
    assert!(full.text.contains("Home nav"), "{}", full.text);
    assert!(full.text.contains("Main Heading"));
    assert_eq!(full.headings.len(), 1);
    assert!(full.scanned_pages.is_empty());
    assert!(!full.ocr_used);

    // Main-content keeps only the article (verified live v0.3.0).
    let mut req = extract_req(&page);
    req.main_content = true;
    req.clean = true;
    let main = extract_document(&engine, &req, helper).unwrap();
    assert!(main.text.contains("Main Heading"), "{}", main.text);
    assert!(!main.text.contains("Home nav"), "{}", main.text);
    assert!(!main.text.contains("Sidebar ad"), "{}", main.text);
    assert!(!main.text.contains("Footer note"), "{}", main.text);

    // llm-markdown keeps the pipe table.
    let mut req = extract_req(&page);
    req.output_format = "llm-markdown".to_string();
    req.main_content = true;
    let llm = extract_document(&engine, &req, helper).unwrap();
    assert!(llm.text.contains("| A"), "{}", llm.text);
    assert!(llm.text.contains("| 1"), "{}", llm.text);

    // JSON output is the engine's own document, pretty-printed.
    let mut req = extract_req(&page);
    req.output_format = "json".to_string();
    let json = extract_document(&engine, &req, helper).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&json.text).unwrap();
    assert_eq!(parsed["format"], "html");

    // Saving writes the extracted text, never over the input.
    let out_path = tmp.path().join("extracted.md");
    let mut req = extract_req(&page);
    req.main_content = true;
    req.output_path = Some(out_path.display().to_string());
    let saved = extract_document(&engine, &req, helper).unwrap();
    assert_eq!(
        saved.output_path.as_deref(),
        Some(out_path.display().to_string().as_str())
    );
    assert!(
        std::fs::read_to_string(&out_path)
            .unwrap()
            .contains("Main Heading")
    );
    let mut req = extract_req(&page);
    req.output_path = Some(page.display().to_string());
    assert!(
        extract_document(&engine, &req, helper).is_err(),
        "output == input refused"
    );
}

/// Minimal scanned PDF: one page, one FlateDecode gray image, no text.
fn scanned_pdf_bytes() -> Vec<u8> {
    // 4x2 gray rows, zlib stored blocks (no compression library
    // needed in the test): build the zlib stream by hand.
    let raw: [u8; 8] = [0, 64, 128, 255, 255, 128, 64, 0];
    let mut zlib = vec![
        0x78,
        0x01,
        0x01,
        raw.len() as u8,
        0x00,
        !(raw.len() as u8),
        0xFF,
    ];
    zlib.extend_from_slice(&raw);
    // Adler-32 of raw.
    let (mut a, mut b) = (1u32, 0u32);
    for byte in raw {
        a = (a + byte as u32) % 65521;
        b = (b + a) % 65521;
    }
    zlib.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut image = format!(
        "<< /Subtype /Image /Width 4 /Height 2 /ColorSpace /DeviceGray \
         /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>\nstream\n",
        zlib.len()
    )
    .into_bytes();
    image.extend_from_slice(&zlib);
    image.extend_from_slice(b"\nendstream");
    let objects: Vec<(u32, Vec<u8>)> = vec![
        (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
        (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
        (
            3,
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 5 0 R \
              /Resources << /XObject << /Im1 4 0 R >> >> >>"
                .to_vec(),
        ),
        (4, image),
        (
            5,
            b"<< /Length 30 >>\nstream\nq 612 0 0 792 0 0 cm /Im1 Do Q\nendstream".to_vec(),
        ),
    ];
    let mut out = b"%PDF-1.4\n".to_vec();
    for (num, body) in &objects {
        out.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    out
}

#[test]
fn read_born_digital_pdf_and_scanned_pdf_diagnostic() {
    use weavon_gui_core::extract::{extract_document, read_pdf_document};
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let helper = Path::new("/nonexistent/weavon-gui");

    // Born-digital: engine writes the PDF, engine reads it back.
    let md = tmp.path().join("born.md");
    std::fs::write(
        &md,
        "# Born Digital Title\n\nThis paragraph lives in a real PDF text layer.\n\n\
         - Alpha item\n- Beta item\n\n## Second Section\n\nClosing text.\n",
    )
    .unwrap();
    let pdf = tmp.path().join("born.pdf");
    let argv: Vec<String> = [
        md.display().to_string(),
        "-o".to_string(),
        pdf.display().to_string(),
    ]
    .to_vec();
    let out = engine.run(&argv, Duration::from_secs(60)).unwrap();
    assert!(out.status.success(), "pdf write: {}", out.stderr);

    let read = read_pdf_document(&engine, &pdf, None, helper).unwrap();
    assert_eq!(read.format, "pdf");
    assert!(read.text.contains("Born Digital Title"), "{}", read.text);
    assert!(read.text.contains("real PDF text layer"), "{}", read.text);
    assert!(read.text.contains("Second Section"), "{}", read.text);
    assert_eq!(read.headings.len(), 2);
    assert!(read.scanned_pages.is_empty());
    assert!(!read.ocr_used);

    // Scanned: no text, structured diagnostic, scanned page named.
    let scanned = tmp.path().join("scanned.pdf");
    std::fs::write(&scanned, scanned_pdf_bytes()).unwrap();
    let read = read_pdf_document(&engine, &scanned, None, helper).unwrap();
    assert_eq!(read.text.trim(), "");
    assert_eq!(read.scanned_pages, vec![1]);
    assert!(
        read.diagnostics
            .iter()
            .any(|d| d.code == "W_PDF_SCANNED_PAGE_NEEDS_OCR")
    );

    // OCR requested but no Tesseract on this machine: honest error
    // (skipped where a real Tesseract happens to be installed).
    if !weavon_gui_core::ocr::ocr_diagnostics().available {
        let mut req = extract_req(&scanned);
        req.from_format = Some("pdf".to_string());
        req.ocr_scanned_pdf = true;
        req.ocr_language = Some("eng".to_string());
        let err = extract_document(&engine, &req, helper).unwrap_err();
        assert!(err.contains("Tesseract"), "{err}");
    }
}

/// The engine `--ocr` protocol with the exact fixed command shape
/// this app builds: a fake helper executable stands in for this
/// app's binary (its body is unit-tested with a fake Tesseract).
#[cfg(unix)]
#[test]
fn extract_ocr_fixed_command_protocol() {
    use std::os::unix::fs::PermissionsExt;
    use weavon_gui_core::argv::{extract_argv, ocr_fixed_command};
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let scanned = tmp.path().join("scanned.pdf");
    std::fs::write(&scanned, scanned_pdf_bytes()).unwrap();

    // Fake helper: verifies env + stdin, emits OCR text.
    let helper = tmp.path().join("weavon-gui");
    std::fs::write(
        &helper,
        "#!/bin/sh\n\
         cat > /dev/null\n\
         echo \"OCR TEXT PAGE $WEAVON_OCR_PAGE LANG $3\"\n",
    )
    .unwrap();
    std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o755)).unwrap();
    let tesseract = tmp.path().join("tesseract");
    std::fs::write(&tesseract, "#!/bin/sh\nexit 0\n").unwrap();
    std::fs::set_permissions(&tesseract, std::fs::Permissions::from_mode(0o755)).unwrap();

    let cmd = ocr_fixed_command(
        &helper.display().to_string(),
        "ara+eng",
        &tesseract.display().to_string(),
    );
    let argv = extract_argv(
        &scanned.display().to_string(),
        Some("pdf"),
        "json",
        false,
        false,
        Some(&cmd),
    );
    let out = engine.run(&argv, Duration::from_secs(60)).unwrap();
    assert!(out.status.success(), "extract --ocr: {}", out.stderr);
    let parsed = weavon_gui_core::extract::parse_extract_json(&out.stdout).unwrap();
    let (markdown, diagnostics) = (parsed.markdown, parsed.diagnostics);
    assert!(markdown.contains("OCR TEXT PAGE 1"), "{markdown}");
    assert!(markdown.contains("LANG ara+eng"), "{markdown}");
    assert!(
        diagnostics.is_empty(),
        "OCR filled the page: {diagnostics:?}"
    );
}

#[test]
fn emit_llms_txt_real_build() {
    use weavon_gui_core::extract::emit_llms_txt;
    use weavon_gui_core::models::EmitLlmsTxtRequest;
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let docs = tmp.path().join("docs");
    std::fs::create_dir_all(&docs).unwrap();
    let a = docs.join("a.md");
    std::fs::write(&a, "# Alpha Doc\n\nAlpha body text.\n").unwrap();
    let b = docs.join("b.html");
    std::fs::write(
        &b,
        "<html><head><title>Beta Page</title></head><body><nav>nav</nav>\
         <article><h1>Beta Heading</h1><p>Beta body.</p></article></body></html>",
    )
    .unwrap();
    let site = tmp.path().join("site");
    let result = emit_llms_txt(
        &engine,
        &EmitLlmsTxtRequest {
            input_paths: vec![a.display().to_string(), b.display().to_string()],
            output_dir: site.display().to_string(),
            page_format: "html".to_string(),
            clean_markup: true,
            main_content: true,
        },
    )
    .unwrap();
    assert_eq!(result.page_count, 2);
    assert!(result.llms_txt.contains("Alpha Doc"), "{}", result.llms_txt);
    assert!(result.llms_txt.contains("Beta"), "{}", result.llms_txt);
    assert!(Path::new(&result.llms_txt_path).is_file());
    assert!(Path::new(&result.llms_full_txt_path).is_file());
    let full = std::fs::read_to_string(&result.llms_full_txt_path).unwrap();
    assert!(full.contains("Alpha body text"), "{full}");
    assert!(full.contains("Beta body"), "{full}");
    assert!(!full.contains("nav"), "main-content applied: {full}");
    assert!(result.llms_full_chars > 0);
    // Converted pages land beside llms.txt (engine mechanism).
    assert!(site.join("a.html").is_file());

    // Building into the inputs' own folder is refused.
    let err = emit_llms_txt(
        &engine,
        &EmitLlmsTxtRequest {
            input_paths: vec![a.display().to_string()],
            output_dir: docs.display().to_string(),
            page_format: "html".to_string(),
            clean_markup: false,
            main_content: false,
        },
    )
    .unwrap_err();
    assert!(err.contains("overwrite"), "{err}");
}

// ---------------------------------------------------------------------------
// Item 9: mail merge (engine `merge`)
// ---------------------------------------------------------------------------

#[test]
fn mail_merge_preview_then_job_csv() {
    use weavon_gui_core::mail_merge::preview_mail_merge;
    use weavon_gui_core::models::MailMergeRequest;
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let template = tmp.path().join("letter.md");
    std::fs::write(
        &template,
        "# Hello {{name}}\n\nDear {{name}}, your total is {{total}}.\n",
    )
    .unwrap();
    let data = tmp.path().join("people.csv");
    std::fs::write(&data, "name,total\nAlice,10\nBob Smith,20\n").unwrap();
    let out_dir = tmp.path().join("letters");
    let req = MailMergeRequest {
        template_path: template.display().to_string(),
        data_path: data.display().to_string(),
        output_dir: out_dir.display().to_string(),
        filename_pattern: Some("{{name | slug}}-{{@index}}.md".to_string()),
        to_format: "markdown".to_string(),
        ..Default::default()
    };

    // Dry-run preview: plan only, nothing written, folder not created.
    let preview = preview_mail_merge(&engine, &req).unwrap();
    assert!(preview.dry_run);
    assert_eq!((preview.rendered, preview.failed, preview.total), (2, 0, 2));
    assert_eq!(preview.files[0].relative, "alice-0.md");
    assert_eq!(preview.files[1].relative, "bob-smith-1.md");
    assert!(
        !out_dir.exists(),
        "preview must not create the output folder"
    );

    // Real run as a background job, bound to the previewed inputs.
    let req = MailMergeRequest {
        preview_fingerprint: Some(preview.input_fingerprint.clone()),
        ..req
    };
    let db = Arc::new(Database::open_in_memory().unwrap());
    let manager = JobManager::new(engine, Arc::clone(&db));
    let job = manager.submit_mail_merge(req).unwrap();
    assert_eq!(job.kind, "mail_merge");
    let done = wait_for_terminal(&db, &job.id, 60);
    assert_eq!(
        done.status, "succeeded",
        "log: {}\nerror: {:?}",
        done.log, done.error
    );
    let alice = std::fs::read_to_string(out_dir.join("alice-0.md")).unwrap();
    assert!(alice.contains("Dear Alice, your total is 10"), "{alice}");
    let bob = std::fs::read_to_string(out_dir.join("bob-smith-1.md")).unwrap();
    assert!(bob.contains("Bob Smith"), "{bob}");
    let result: serde_json::Value =
        serde_json::from_str(done.result_json.as_deref().unwrap()).unwrap();
    assert_eq!(result["rendered"].as_u64(), Some(2));
    assert_eq!(result["failed"].as_u64(), Some(0));
    assert_eq!(result["dry_run"].as_bool(), Some(false));
}

#[test]
fn mail_merge_strict_partial_failure_and_json_data() {
    use weavon_gui_core::mail_merge::preview_mail_merge;
    use weavon_gui_core::models::MailMergeRequest;
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let template = tmp.path().join("letter.md");
    std::fs::write(&template, "Hi {{name}} {{nickname}}\n").unwrap();
    let data = tmp.path().join("people.json");
    std::fs::write(
        &data,
        r#"[{"name":"Alice","nickname":"Al"},{"name":"Bob"}]"#,
    )
    .unwrap();
    let out_dir = tmp.path().join("out");
    let req = MailMergeRequest {
        template_path: template.display().to_string(),
        data_path: data.display().to_string(),
        output_dir: out_dir.display().to_string(),
        to_format: "markdown".to_string(),
        strict: true,
        ..Default::default()
    };
    // Strict preview: Bob's row fails (undefined nickname), Alice's
    // renders; keep-going reports both. Still nothing written.
    let preview = preview_mail_merge(&engine, &req).unwrap();
    assert_eq!((preview.rendered, preview.failed, preview.total), (1, 1, 2));
    assert_eq!(preview.errors.len(), 1);
    assert_eq!(preview.errors[0].index, 1);
    assert!(
        preview.errors[0].error.contains("nickname"),
        "{}",
        preview.errors[0].error
    );
    assert!(!out_dir.exists());

    // The job writes the good row and reports the partial failure.
    let req = MailMergeRequest {
        preview_fingerprint: Some(preview.input_fingerprint.clone()),
        ..req
    };
    let db = Arc::new(Database::open_in_memory().unwrap());
    let manager = JobManager::new(engine, Arc::clone(&db));
    let job = manager.submit_mail_merge(req).unwrap();
    let done = wait_for_terminal(&db, &job.id, 60);
    assert_eq!(done.status, "failed", "log: {}", done.log);
    assert!(out_dir.join("row-0.md").is_file());
    let result: serde_json::Value =
        serde_json::from_str(done.result_json.as_deref().unwrap()).unwrap();
    assert_eq!(result["rendered"].as_u64(), Some(1));
    assert_eq!(result["failed"].as_u64(), Some(1));

    // Retry resubmits the stored mail-merge request.
    let retry = manager.retry_job(&done.id).unwrap();
    assert_eq!(retry.kind, "mail_merge");
    let _ = wait_for_terminal(&db, &retry.id, 60);
}

#[test]
fn project_build_trust_gate_book_and_profile() {
    use weavon_gui_core::models::ProjectBuildRequest;
    use weavon_gui_core::project::{inspect_project, set_trust};
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let tmp = tempfile::tempdir().unwrap();
    let proj = tmp.path().join("book");
    std::fs::create_dir_all(proj.join("chapters")).unwrap();
    std::fs::write(proj.join("chapters/01.md"), "# Chapter One\n\nHello.\n").unwrap();
    std::fs::write(proj.join("chapters/02.md"), "# Chapter Two\n\nWorld.\n").unwrap();
    let cfg = proj.join("weavon.yaml");
    std::fs::write(
        &cfg,
        "title: Integration Book\nchapters:\n  - chapters/01.md\n  - chapters/02.md\ntargets:\n  pdf: {}\n  epub: {}\n  docx: {}\n  html: {}\nprofiles:\n  draft:\n    to: html\n    standalone: true\n",
    )
    .unwrap();
    let db = Arc::new(Database::open_in_memory().unwrap());
    let manager = JobManager::new(engine, Arc::clone(&db));

    let info = inspect_project(&db, &proj.display().to_string()).unwrap();
    assert_eq!(info.trust_state, "untrusted");
    assert_eq!(info.targets, vec!["pdf", "epub", "docx", "html"]);
    assert_eq!(info.profiles[0].name, "draft");

    let book_req = ProjectBuildRequest {
        project_dir: proj.display().to_string(),
        config_path: Some(cfg.display().to_string()),
        mode: "book".into(),
        targets: vec!["pdf".into(), "epub".into(), "docx".into(), "html".into()],
        output_dir: proj.join("dist").display().to_string(),
        cache_mode: "off".into(),
        ..Default::default()
    };
    // Untrusted: the job fails before any engine spawn.
    let job = manager.submit_project_build(book_req.clone()).unwrap();
    assert_eq!(job.status, "failed");
    assert!(job.error.as_deref().unwrap().contains("not trusted"));
    assert!(!proj.join("dist/book.pdf").exists());

    // Grant trust for the exact bytes, then the book builds.
    set_trust(&db, &cfg.display().to_string(), true).unwrap();
    let job = manager.submit_project_build(book_req).unwrap();
    let done = wait_for_terminal(&db, &job.id, 60);
    assert_eq!(
        done.status, "succeeded",
        "log: {}\nerror: {:?}",
        done.log, done.error
    );
    for name in ["book.pdf", "book.epub", "book.docx", "index.html"] {
        assert!(proj.join("dist").join(name).is_file(), "missing {name}");
    }
    let result: serde_json::Value =
        serde_json::from_str(done.result_json.as_deref().unwrap()).unwrap();
    assert_eq!(result["mode"].as_str(), Some("book"));
    assert_eq!(result["succeeded"].as_u64(), Some(4));
    assert_eq!(result["cache_enabled"].as_bool(), Some(false));

    // Profile batch under the same grant.
    let profile_req = ProjectBuildRequest {
        project_dir: proj.display().to_string(),
        config_path: Some(cfg.display().to_string()),
        mode: "profile".into(),
        profile: Some("draft".into()),
        inputs: vec![proj.join("chapters/01.md").display().to_string()],
        output_dir: proj.join("draft-out").display().to_string(),
        cache_mode: "off".into(),
        ..Default::default()
    };
    let job = manager.submit_project_build(profile_req).unwrap();
    let done = wait_for_terminal(&db, &job.id, 60);
    assert_eq!(
        done.status, "succeeded",
        "log: {}\nerror: {:?}",
        done.log, done.error
    );
    assert!(proj.join("draft-out/01.html").is_file());

    // Editing the config revokes the grant until re-confirmed.
    std::fs::write(
        &cfg,
        format!(
            "{}\n",
            std::fs::read_to_string(&cfg)
                .unwrap()
                .replace("Integration Book", "Changed")
        ),
    )
    .unwrap();
    let info = inspect_project(&db, &proj.display().to_string()).unwrap();
    assert_eq!(info.trust_state, "changed");
}

#[test]
fn v032_citation_containment_symlink_and_latex_guard() {
    let Some(engine) = engine_or_skip() else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let proj = dir.path().join("proj");
    let elsewhere = dir.path().join("elsewhere");
    std::fs::create_dir_all(&proj).unwrap();
    std::fs::create_dir_all(&elsewhere).unwrap();
    let doc = proj.join("doc.md");
    std::fs::write(&doc, "# Title\n\nCited [@doe2020].\n").unwrap();
    let bib = elsewhere.join("refs.bib");
    std::fs::write(
        &bib,
        "@book{doe2020, author={Doe, Jane}, title={A Test Book}, year={2020}, publisher={Pub}}\n",
    )
    .unwrap();

    // Bibliography outside the project folder renders through the
    // GUI citations path (option-named file + --resource-path for
    // its folder, per the v0.3.2 containment rule).
    let out = proj.join("out.html");
    let result =
        weavon_gui_core::citations::render_with_citations(&engine, &doc, &bib, None, "html", &out)
            .unwrap();
    assert!(result.supported_by_engine, "note: {}", result.engine_note);
    assert!(
        std::fs::read_to_string(&out)
            .unwrap()
            .contains("A Test Book")
    );

    // Symlink output is refused by the GUI before any spawn, even
    // though plain engine convert would follow it in v0.3.2.
    #[cfg(unix)]
    {
        let target = proj.join("target.html");
        std::fs::write(&target, "original\n").unwrap();
        let link = proj.join("link.html");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let err = weavon_gui_core::citations::render_with_citations(
            &engine, &doc, &bib, None, "html", &link,
        )
        .unwrap_err();
        assert!(err.contains("symbolic link"), "{err}");
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "original\n");
    }

    // Upstream #603: data: URI image + hard break to LaTeX. The raw
    // engine output has a bare `\\` line; the GUI guard rewrites it.
    let latex_doc = proj.join("latex.md");
    std::fs::write(
        &latex_doc,
        "![](data:image/png;base64,iVBORw0KGgo=)\\\ntext\n",
    )
    .unwrap();
    let tex = proj.join("out.tex");
    let argv = vec![
        latex_doc.display().to_string(),
        "-t".to_string(),
        "latex".to_string(),
        "-o".to_string(),
        tex.display().to_string(),
    ];
    let outcome = engine.run(&argv, Duration::from_secs(60)).unwrap();
    assert!(outcome.status.success(), "stderr: {}", outcome.stderr);
    let raw = std::fs::read_to_string(&tex).unwrap();
    assert!(
        raw.lines().any(|l| l.trim_end() == r"\\"),
        "expected the #603 bare line-break in raw output: {raw:?}"
    );
    assert!(weavon_gui_core::latex_guard::guard_latex_output(
        &latex_doc, &tex, "latex"
    ));
    let fixed = std::fs::read_to_string(&tex).unwrap();
    assert!(fixed.contains("\\strut \\\\"), "fixed: {fixed:?}");
    assert!(!fixed.lines().any(|l| l.trim_end() == r"\\"));
}
