//! Clean extraction, born-digital PDF reading, scanned-PDF OCR and
//! real `llms.txt` generation (medium tier, item 8).
//!
//! Engine behaviour verified live against the pinned v0.3.0 binary
//! (2026-12-10) before implementation:
//!
//! - `extract INPUT [--from=F] --to=markdown|llm-markdown|json
//!   [--clean] [--main-content]` writes to stdout. `--main-content`
//!   keeps only the article of an HTML page (nav/header/aside/footer
//!   dropped); it is a no-op for Markdown/PDF. `--clean` strips
//!   markup wrappers. `llm-markdown` keeps pipe tables where plain
//!   Markdown extraction flattens them. `-t json` returns
//!   `{format, metadata, markdown, headings[], tables[], links[],
//!   code_blocks[], citations[], media[], diagnostics[]}` — the
//!   shape parsed here, so diagnostics (notably
//!   `W_PDF_SCANNED_PAGE_NEEDS_OCR` per image-only PDF page) are
//!   structured, never scraped from stderr.
//! - Born-digital PDFs read through the same path: the engine's PDF
//!   reader returns headings/paragraphs/lists as Markdown. A
//!   scanned page contributes nothing and one diagnostic per page;
//!   a mixed PDF keeps text pages and reports the scanned ones.
//! - `extract --ocr CMD`: CMD runs once per scanned page, receives
//!   the WHOLE PDF on stdin with `WEAVON_OCR_PAGE` (1-based),
//!   `WEAVON_OCR_WIDTH_PT`, `WEAVON_OCR_HEIGHT_PT` and
//!   `WEAVON_OCR_IMAGE_COUNT` in the environment, and its stdout is
//!   inserted at that page's position. Born-digital pages never
//!   invoke CMD. A failing CMD does NOT fail extract (exit 0): the
//!   engine prints a warning and keeps the scanned-page diagnostic
//!   — which is why this module surfaces `scanned_pages` from the
//!   JSON diagnostics instead of trusting the exit code. CMD is
//!   split shell-style with quote grouping; there is no shell.
//! - The fixed CMD is this app's own binary in `--weavon-ocr-page`
//!   helper mode (see [`run_ocr_page_helper`]), built by
//!   `argv::ocr_fixed_command` and shape-locked by
//!   `security::validate_ocr_command`. The UI can only toggle OCR
//!   and pick a language; it can never supply a command.
//! - `build INPUTS --output-dir DIR --emit-llms-txt` writes
//!   `llms.txt` (page index) + `llms-full.txt` (full text) AND the
//!   converted pages into DIR. `--clean-markup` / `--main-content`
//!   apply. There is no single-file `--emit-llms-txt=PATH` form
//!   (exit 6) — the folder build is the real mechanism.
//! - extract accepts `--compat=native` only from the hardening set;
//!   offline rides on `WEAVON_OFFLINE=1`, and URL input would need
//!   `--allow-network` (forbidden), so extraction is local-only.

use crate::argv::{extract_argv, llms_build_argv, ocr_fixed_command};
use crate::engine::{Engine, JOB_TIMEOUT};
use crate::models::{
    EmitLlmsTxtRequest, EmitLlmsTxtResult, EngineDiagnostic, ExtractHeading, ExtractRequest,
    ExtractResult,
};
use crate::ocr;
use crate::pdf_images;
use crate::security;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Diagnostic code the engine emits per image-only PDF page.
pub const SCANNED_PAGE_CODE: &str = "W_PDF_SCANNED_PAGE_NEEDS_OCR";

fn engine_error(what: &str, out: &crate::engine::ChildOutcome) -> String {
    let detail = out.error_detail();
    format!(
        "{what} failed (exit {}): {}",
        out.status,
        if detail.is_empty() {
            "no error output".to_string()
        } else {
            detail
        }
    )
}

/// Validate an extract request at the boundary: values the engine
/// would reject (exit 6) or silently misapply fail here, in the
/// app's own words.
pub fn validate_extract_request(req: &ExtractRequest) -> Result<(), String> {
    if !matches!(
        req.output_format.as_str(),
        "markdown" | "llm-markdown" | "json"
    ) {
        return Err(format!(
            "extract output format must be markdown, llm-markdown or json, got {}",
            req.output_format
        ));
    }
    if let Some(from) = &req.from_format {
        security::validate_format_token(from)?;
    }
    if req.main_content
        && let Some(from) = &req.from_format
        && !matches!(from.as_str(), "html" | "html5")
    {
        return Err("main-content extraction only applies to HTML input; \
             turn it off or choose an HTML file"
            .to_string());
    }
    if req.ocr_scanned_pdf {
        let language = req
            .ocr_language
            .as_deref()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .ok_or("OCR language is required when scanned-PDF OCR is on")?;
        // Charset now; installed-data check happens against the
        // detected Tesseract in `extract_document`.
        ocr::validate_language(language, &[])?;
        if let Some(from) = &req.from_format
            && from != "pdf"
        {
            return Err("scanned-PDF OCR only applies to PDF input".to_string());
        }
    }
    Ok(())
}

/// Parsed engine `extract -t json` document.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedExtract {
    pub format: String,
    pub title: Option<String>,
    pub markdown: String,
    pub headings: Vec<ExtractHeading>,
    pub link_count: u32,
    pub table_count: u32,
    pub code_block_count: u32,
    pub diagnostics: Vec<EngineDiagnostic>,
}

/// Parse the engine `extract -t json` document. Unknown fields are
/// ignored; a shape mismatch is an error, never invented structure.
pub fn parse_extract_json(stdout: &str) -> Result<ParsedExtract, String> {
    let value: serde_json::Value = serde_json::from_str(stdout.trim())
        .map_err(|e| format!("engine extract JSON could not be parsed: {e}"))?;
    let format = value
        .get("format")
        .and_then(|v| v.as_str())
        .ok_or("engine extract JSON has no format")?
        .to_string();
    let markdown = value
        .get("markdown")
        .and_then(|v| v.as_str())
        .ok_or("engine extract JSON has no markdown")?
        .to_string();
    let title = value
        .get("metadata")
        .and_then(|m| m.get("title"))
        .and_then(meta_title_text)
        .filter(|t| !t.trim().is_empty());
    let headings = value
        .get("headings")
        .and_then(|v| v.as_array())
        .map(|items| {
            items
                .iter()
                .filter_map(|h| {
                    Some(ExtractHeading {
                        level: h.get("level")?.as_u64()? as u32,
                        text: h.get("text")?.as_str()?.to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let count = |key: &str| {
        value
            .get(key)
            .and_then(|v| v.as_array())
            .map(|a| a.len() as u32)
            .unwrap_or(0)
    };
    let diagnostics = value
        .get("diagnostics")
        .map(|d| {
            crate::engine::parse_engine_diagnostics(&d.to_string())
                .ok_or_else(|| "engine extract diagnostics have an unknown shape".to_string())
        })
        .transpose()?
        .unwrap_or_default();
    Ok(ParsedExtract {
        format,
        title,
        markdown,
        headings,
        link_count: count("links"),
        table_count: count("tables"),
        code_block_count: count("code_blocks"),
        diagnostics,
    })
}

/// Flatten a Pandoc metadata title (`MetaInlines` / `MetaString` /
/// `MetaBlocks`) to plain text.
fn meta_title_text(title: &serde_json::Value) -> Option<String> {
    match title.get("t").and_then(|v| v.as_str()) {
        Some("MetaString") => title.get("c").and_then(|v| v.as_str()).map(str::to_string),
        Some("MetaInlines") => {
            let inlines = title.get("c")?.as_array()?;
            let mut text = String::new();
            for inline in inlines {
                match inline.get("t").and_then(|v| v.as_str()) {
                    Some("Str") => {
                        if let Some(s) = inline.get("c").and_then(|v| v.as_str()) {
                            text.push_str(s);
                        }
                    }
                    Some("Space") | Some("SoftBreak") | Some("LineBreak") => text.push(' '),
                    _ => {}
                }
            }
            Some(text.trim().to_string())
        }
        _ => None,
    }
}

/// 1-based scanned pages named by the engine diagnostics.
/// Message shape changed in engine v0.3.2 ("Page N has images and
/// no text…" vs the old "ScannedPageNeedsOcr: page N contains
/// images…"), so the page number is matched case-insensitively.
pub fn scanned_pages_from_diagnostics(diagnostics: &[EngineDiagnostic]) -> Vec<u32> {
    let mut pages: Vec<u32> = Vec::new();
    for diag in diagnostics {
        if diag.code != SCANNED_PAGE_CODE {
            continue;
        }
        let lower = diag.message.to_ascii_lowercase();
        if let Some(rest) = lower.split("page ").nth(1) {
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(page) = digits.parse::<u32>()
                && page > 0
                && !pages.contains(&page)
            {
                pages.push(page);
            }
        }
    }
    pages.sort_unstable();
    pages
}

/// Build the fixed `--ocr` command for scanned-PDF pages after
/// Tesseract detection proves the engine + language exist — never
/// pass `--ocr` hoping. Shared by extraction jobs and workflow
/// extract steps; the command is built only from backend-known
/// values (this app's binary, validated language, detected
/// Tesseract), never from UI/workflow input.
pub fn fixed_ocr_command(language: &str, helper_exe: &Path) -> Result<String, String> {
    let diag = ocr::ocr_diagnostics();
    if !diag.available {
        return Err(format!(
            "scanned-PDF OCR needs a local Tesseract install: {}",
            diag.reason
        ));
    }
    ocr::validate_language(language, &diag.languages)?;
    let tesseract = diag
        .path
        .as_deref()
        .ok_or("OCR engine path missing from diagnostics")?;
    for path in [helper_exe.display().to_string(), tesseract.to_string()] {
        if path.contains('"') || path.chars().any(|c| c.is_control()) {
            return Err(format!(
                "path cannot be used in the fixed OCR command: {path}"
            ));
        }
    }
    Ok(ocr_fixed_command(
        &helper_exe.display().to_string(),
        language,
        tesseract,
    ))
}

/// Run one extraction. `helper_exe` is this app's own binary path
/// (the Tauri layer passes `current_exe`); it is only used to build
/// the fixed OCR command when scanned-PDF OCR is on.
pub fn extract_document(
    engine: &Engine,
    req: &ExtractRequest,
    helper_exe: &Path,
) -> Result<ExtractResult, String> {
    validate_extract_request(req)?;
    let input = security::absolutize_input(Path::new(&req.input_path))?;

    // Build the fixed OCR command only after Tesseract detection
    // proves the engine + language exist — never pass --ocr hoping.
    let ocr_command = if req.ocr_scanned_pdf {
        Some(fixed_ocr_command(
            req.ocr_language.as_deref().unwrap_or("").trim(),
            helper_exe,
        )?)
    } else {
        None
    };

    // Markdown mode rides on the JSON shape so headings, title and
    // diagnostics are structured; llm-markdown has no JSON twin, so
    // it runs directly and diagnostics come from stderr warnings.
    let engine_format = if req.output_format == "llm-markdown" {
        "llm-markdown"
    } else {
        "json"
    };
    let argv = extract_argv(
        &input.display().to_string(),
        req.from_format.as_deref(),
        engine_format,
        req.clean,
        req.main_content,
        ocr_command.as_deref(),
    );
    let out = engine.run(&argv, JOB_TIMEOUT)?;
    out.ensure_stdout_complete("extract")?;
    if !out.status.success() {
        return Err(engine_error("extract", &out));
    }

    let (format, title, text, headings, links, tables, code_blocks, diagnostics) = if engine_format
        == "json"
    {
        let parsed = parse_extract_json(&out.stdout)?;
        let (format, title, markdown, headings, links, tables, code_blocks, diagnostics) = (
            parsed.format,
            parsed.title,
            parsed.markdown,
            parsed.headings,
            parsed.link_count,
            parsed.table_count,
            parsed.code_block_count,
            parsed.diagnostics,
        );
        let text = if req.output_format == "json" {
            // Pretty-print the engine's own JSON document.
            serde_json::from_str::<serde_json::Value>(out.stdout.trim())
                .map(|v| serde_json::to_string_pretty(&v).unwrap_or_else(|_| out.stdout.clone()))
                .unwrap_or_else(|_| out.stdout.clone())
        } else {
            markdown
        };
        (
            format,
            title,
            text,
            headings,
            links,
            tables,
            code_blocks,
            diagnostics,
        )
    } else {
        let diagnostics = parse_stderr_warnings(&out.stderr);
        (
            req.from_format.clone().unwrap_or_default(),
            None,
            out.stdout.clone(),
            Vec::new(),
            0,
            0,
            0,
            diagnostics,
        )
    };

    let scanned_pages = scanned_pages_from_diagnostics(&diagnostics);

    let output_path = match &req.output_path {
        Some(path) => {
            let output = security::absolutize_output(&input, Path::new(path))?;
            std::fs::write(&output, &text)
                .map_err(|e| format!("cannot write {}: {e}", output.display()))?;
            Some(output.display().to_string())
        }
        None => None,
    };

    Ok(ExtractResult {
        format,
        title,
        chars: text.chars().count() as u64,
        words: text.split_whitespace().count() as u64,
        text,
        headings,
        link_count: links,
        table_count: tables,
        code_block_count: code_blocks,
        diagnostics,
        scanned_pages,
        ocr_used: ocr_command.is_some(),
        output_path,
        exit_code: out.status.code(),
        truncated_stdout: out.truncated_stdout,
        truncated_stderr: out.truncated_stderr,
    })
}

/// Read a born-digital PDF in the Reader: the same extraction, PDF
/// pinned as the input format, Markdown out. `ocr_language` turns
/// scanned-page OCR on through the fixed helper command.
pub fn read_pdf_document(
    engine: &Engine,
    path: &Path,
    ocr_language: Option<&str>,
    helper_exe: &Path,
) -> Result<ExtractResult, String> {
    let req = ExtractRequest {
        input_path: path.display().to_string(),
        from_format: Some("pdf".to_string()),
        output_format: "markdown".to_string(),
        clean: false,
        main_content: false,
        ocr_scanned_pdf: ocr_language.is_some(),
        ocr_language: ocr_language.map(str::to_string),
        output_path: None,
    };
    extract_document(engine, &req, helper_exe)
}

/// Parse `warning[CODE]: message` lines from extract stderr (the
/// llm-markdown path, which has no JSON diagnostics channel).
/// Verified shape v0.3.0; anything else is ignored, not invented.
pub fn parse_stderr_warnings(stderr: &str) -> Vec<EngineDiagnostic> {
    let mut out = Vec::new();
    for line in stderr.lines() {
        let line = line.trim();
        let Some(rest) = line
            .strip_prefix("warning[")
            .or_else(|| line.strip_prefix("error["))
        else {
            continue;
        };
        let Some((code, message)) = rest.split_once("]: ") else {
            continue;
        };
        out.push(EngineDiagnostic {
            code: code.to_string(),
            severity: if line.starts_with("error[") {
                "error".to_string()
            } else {
                "warning".to_string()
            },
            message: message.to_string(),
            span: None,
            help: None,
            suggestion: None,
        });
    }
    out
}

/// Generate the engine's real `llms.txt` + `llms-full.txt` for the
/// chosen documents into `output_dir` (converted pages land there
/// too — the engine's mechanism, stated in the UI).
pub fn emit_llms_txt(
    engine: &Engine,
    req: &EmitLlmsTxtRequest,
) -> Result<EmitLlmsTxtResult, String> {
    if req.input_paths.is_empty() {
        return Err("choose at least one document for llms.txt".to_string());
    }
    if req.input_paths.len() > 500 {
        return Err("at most 500 documents per llms.txt build".to_string());
    }
    if !matches!(req.page_format.as_str(), "html" | "llm-markdown") {
        return Err(format!(
            "llms.txt page format must be html or llm-markdown, got {}",
            req.page_format
        ));
    }
    let mut inputs: Vec<String> = Vec::with_capacity(req.input_paths.len());
    for path in &req.input_paths {
        inputs.push(
            security::absolutize_input(Path::new(path))?
                .display()
                .to_string(),
        );
    }
    let output_dir = PathBuf::from(&req.output_dir);
    if output_dir.as_os_str().to_string_lossy().contains('\0') {
        return Err("output folder path contains a NUL byte".to_string());
    }
    std::fs::create_dir_all(&output_dir)
        .map_err(|e| format!("cannot create output folder {}: {e}", output_dir.display()))?;
    let output_dir = output_dir
        .canonicalize()
        .map_err(|e| format!("cannot resolve output folder: {e}"))?;
    // Refuse to build into a folder that contains an input: the
    // engine would overwrite the source with its converted page.
    for input in &inputs {
        let input_path = Path::new(input);
        if input_path.parent() == Some(output_dir.as_path()) {
            return Err(format!(
                "output folder must differ from the folder containing {}: \
                 the build writes converted pages beside llms.txt and would \
                 overwrite the source",
                input_path.display()
            ));
        }
    }

    let argv = llms_build_argv(
        &inputs,
        &output_dir.display().to_string(),
        &req.page_format,
        req.clean_markup,
        req.main_content,
    );
    let out = engine.run(&argv, JOB_TIMEOUT)?;
    out.ensure_stdout_complete("llms.txt build")?;
    if !out.status.success() {
        return Err(engine_error("llms.txt build", &out));
    }
    let llms_txt_path = output_dir.join("llms.txt");
    let llms_full_path = output_dir.join("llms-full.txt");
    let llms_txt = std::fs::read_to_string(&llms_txt_path).map_err(|e| {
        format!(
            "engine build finished but {} could not be read: {e}",
            llms_txt_path.display()
        )
    })?;
    let llms_full = std::fs::read_to_string(&llms_full_path).map_err(|e| {
        format!(
            "engine build finished but {} could not be read: {e}",
            llms_full_path.display()
        )
    })?;
    // Page entries are the `- [Title](page)` lines of llms.txt.
    let page_count = llms_txt
        .lines()
        .filter(|l| l.trim_start().starts_with("- ["))
        .count() as u32;
    Ok(EmitLlmsTxtResult {
        output_dir: output_dir.display().to_string(),
        llms_txt_path: llms_txt_path.display().to_string(),
        llms_full_txt_path: llms_full_path.display().to_string(),
        llms_full_chars: llms_full.chars().count() as u64,
        llms_txt,
        page_count,
        exit_code: out.status.code(),
        truncated_stdout: out.truncated_stdout,
        truncated_stderr: out.truncated_stderr,
    })
}

// ---------------------------------------------------------------------------
// Fixed OCR helper (`--weavon-ocr-page` mode of this app's binary)
// ---------------------------------------------------------------------------

/// Arguments the engine passes through the fixed command, parsed
/// strictly: anything else is refused before reading stdin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OcrPageHelperArgs {
    pub language: String,
    pub tesseract: PathBuf,
}

pub fn parse_ocr_page_helper_args(args: &[String]) -> Result<OcrPageHelperArgs, String> {
    // args[0] is the program name; the fixed shape is exactly
    // `--weavon-ocr-page --lang SPEC --tesseract PATH`.
    let rest = &args[1.min(args.len())..];
    if rest.len() != 5
        || rest[0] != "--weavon-ocr-page"
        || rest[1] != "--lang"
        || rest[3] != "--tesseract"
    {
        return Err(
            "usage: --weavon-ocr-page --lang SPEC --tesseract PATH (fixed OCR helper mode)"
                .to_string(),
        );
    }
    ocr::validate_language(&rest[2], &[])?;
    let tesseract = PathBuf::from(&rest[4]);
    if !tesseract.is_file() {
        return Err(format!(
            "tesseract binary does not exist: {}",
            tesseract.display()
        ));
    }
    Ok(OcrPageHelperArgs {
        language: rest[2].clone(),
        tesseract,
    })
}

/// The helper body: read the PDF from stdin, extract the scanned
/// page's embedded image(s), OCR each with the local Tesseract,
/// and return the recognized text for stdout. `page` comes from
/// the engine's `WEAVON_OCR_PAGE` environment variable.
pub fn run_ocr_page_helper(
    args: &OcrPageHelperArgs,
    page: u32,
    pdf: &[u8],
) -> Result<String, String> {
    let images = pdf_images::decode_page_images(pdf, page)?;
    let dir = crate::documents::temp_work_dir("weavon-gui-pdf-ocr")?;
    let result = (|| -> Result<String, String> {
        let mut texts: Vec<String> = Vec::with_capacity(images.len());
        for (index, image) in images.iter().enumerate() {
            let path = dir.join(format!("page-{page}-{index}.{}", image.extension));
            std::fs::write(&path, &image.bytes)
                .map_err(|e| format!("cannot write page image: {e}"))?;
            let text = ocr::run_tesseract(&args.tesseract, &path, &args.language)?;
            let _ = std::fs::remove_file(&path);
            if !text.trim().is_empty() {
                texts.push(text.trim().to_string());
            }
        }
        Ok(texts.join("\n\n"))
    })();
    let _ = std::fs::remove_dir(&dir);
    result
}

/// Entry point for the binary's helper mode. Returns the process
/// exit code: 0 with OCR text on stdout, 1 with the reason on
/// stderr (the engine then keeps its scanned-page diagnostic).
pub fn ocr_page_helper_main(args: &[String]) -> i32 {
    let parsed = match parse_ocr_page_helper_args(args) {
        Ok(parsed) => parsed,
        Err(e) => {
            eprintln!("weavon-gui OCR helper: {e}");
            return 1;
        }
    };
    let page: u32 = match std::env::var("WEAVON_OCR_PAGE")
        .ok()
        .and_then(|v| v.parse().ok())
    {
        Some(page) if page > 0 => page,
        _ => {
            eprintln!("weavon-gui OCR helper: WEAVON_OCR_PAGE is missing or invalid");
            return 1;
        }
    };
    let mut pdf = Vec::new();
    let read = std::io::stdin()
        .take((pdf_images::MAX_PDF_BYTES + 1) as u64)
        .read_to_end(&mut pdf);
    if let Err(e) = read {
        eprintln!("weavon-gui OCR helper: cannot read PDF from stdin: {e}");
        return 1;
    }
    match run_ocr_page_helper(&parsed, page, &pdf) {
        Ok(text) => {
            println!("{text}");
            0
        }
        Err(e) => {
            eprintln!("weavon-gui OCR helper: {e}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req() -> ExtractRequest {
        ExtractRequest {
            input_path: "/tmp/page.html".to_string(),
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
    fn validate_extract_request_rejects_bad_shapes() {
        assert!(validate_extract_request(&req()).is_ok());
        let mut r = req();
        r.output_format = "chunks".to_string();
        assert!(validate_extract_request(&r).is_err());
        let mut r = req();
        r.main_content = true;
        r.from_format = Some("pdf".to_string());
        assert!(validate_extract_request(&r).is_err());
        let mut r = req();
        r.ocr_scanned_pdf = true;
        assert!(validate_extract_request(&r).is_err(), "language required");
        r.ocr_language = Some("ara+eng".to_string());
        r.from_format = Some("html".to_string());
        assert!(validate_extract_request(&r).is_err(), "OCR is PDF-only");
        r.from_format = Some("pdf".to_string());
        assert!(validate_extract_request(&r).is_ok());
        r.ocr_language = Some("ara; rm -rf".to_string());
        assert!(validate_extract_request(&r).is_err());
    }

    #[test]
    fn parse_extract_json_captured_shape() {
        // Captured live from the engine (scanned PDF message shape
        // as of v0.3.2; HTML page from v0.3.0).
        let scanned = r#"{"format":"pdf","metadata":{"title":{"t":"MetaInlines","c":[{"t":"Str","c":"scanned"}]}},"markdown":"","headings":[],"tables":[],"links":[],"code_blocks":[],"citations":[],"media":[],"diagnostics":[{"code":"W_PDF_SCANNED_PAGE_NEEDS_OCR","severity":"warning","message":"Page 2 has images and no text, so it is possibly a scanned image.","location":null,"secondary":[],"help":"The page is possibly a scanned image.","suggestion":null}]}"#;
        let parsed = parse_extract_json(scanned).unwrap();
        let (format, title, markdown, headings, links, diagnostics) = (
            parsed.format,
            parsed.title,
            parsed.markdown,
            parsed.headings,
            parsed.link_count,
            parsed.diagnostics,
        );
        assert_eq!(format, "pdf");
        assert_eq!(title.as_deref(), Some("scanned"));
        assert_eq!(markdown, "");
        assert!(headings.is_empty());
        assert_eq!(links, 0);
        assert_eq!(scanned_pages_from_diagnostics(&diagnostics), vec![2]);

        let html = r##"{"format":"html","metadata":{},"markdown":"# Main\n","headings":[{"level":1,"id":"main","text":"Main"}],"tables":[],"links":[{"text":"x","url":"https://example.com"}],"code_blocks":[],"citations":[],"media":[],"diagnostics":[]}"##;
        let parsed = parse_extract_json(html).unwrap();
        let (title, headings, links, diagnostics) = (
            parsed.title,
            parsed.headings,
            parsed.link_count,
            parsed.diagnostics,
        );
        assert_eq!(title, None);
        assert_eq!(
            headings,
            vec![ExtractHeading {
                level: 1,
                text: "Main".to_string()
            }]
        );
        assert_eq!(links, 1);
        assert!(diagnostics.is_empty());
        assert!(parse_extract_json("not json").is_err());
        assert!(parse_extract_json("{}").is_err());
    }

    #[test]
    fn parse_stderr_warnings_shape() {
        let stderr = "warning[W_PDF_SCANNED_PAGE_NEEDS_OCR]: ScannedPageNeedsOcr: page 3 contains images\n  = help: run OCR\n";
        let diagnostics = parse_stderr_warnings(stderr);
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(scanned_pages_from_diagnostics(&diagnostics), vec![3]);
        assert!(parse_stderr_warnings("plain noise").is_empty());
    }

    #[test]
    fn helper_args_are_strict() {
        // The parser requires the tesseract path to be an existing
        // file; the test binary itself is one on every platform
        // ("/bin/sh" does not exist on Windows).
        let existing = std::env::current_exe().unwrap().display().to_string();
        let good: Vec<String> = [
            "weavon-gui",
            "--weavon-ocr-page",
            "--lang",
            "ara+eng",
            "--tesseract",
            existing.as_str(),
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert!(parse_ocr_page_helper_args(&good).is_ok());
        for bad in [
            vec!["weavon-gui"],
            vec!["weavon-gui", "--weavon-ocr-page"],
            vec![
                "weavon-gui",
                "--weavon-ocr-page",
                "--lang",
                "ara;rm",
                "--tesseract",
                existing.as_str(),
            ],
            vec![
                "weavon-gui",
                "--weavon-ocr-page",
                "--lang",
                "ara",
                "--tesseract",
                "/nope/tesseract",
            ],
            vec![
                "weavon-gui",
                "--weavon-ocr-page",
                "--lang",
                "ara",
                "--tesseract",
                existing.as_str(),
                "extra",
            ],
        ] {
            let args: Vec<String> = bad.iter().map(|s| s.to_string()).collect();
            assert!(parse_ocr_page_helper_args(&args).is_err(), "{args:?}");
        }
    }

    /// End-to-end helper body with a fake tesseract: PDF bytes in,
    /// page image extracted, tesseract invoked on it, text out.
    #[cfg(unix)]
    #[test]
    fn helper_body_with_fake_tesseract() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("weavon-gui-helper-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let fake = dir.join("tesseract");
        std::fs::write(
            &fake,
            "#!/bin/sh\necho \"FAKE OCR $3 $4 file=$(basename $1)\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();

        // One-page flate-gray scanned PDF (4x2).
        let pdf = {
            use std::io::Write;
            let mut encoder =
                flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
            encoder
                .write_all(&[0, 64, 128, 255, 255, 128, 64, 0])
                .unwrap();
            let gray = encoder.finish().unwrap();
            let mut image = format!(
                "<< /Subtype /Image /Width 4 /Height 2 /ColorSpace /DeviceGray \
                 /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>\nstream\n",
                gray.len()
            )
            .into_bytes();
            image.extend_from_slice(&gray);
            image.extend_from_slice(b"\nendstream");
            let objects: Vec<(u32, Vec<u8>)> = vec![
                (1, b"<< /Type /Catalog /Pages 2 0 R >>".to_vec()),
                (2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec()),
                (
                    3,
                    b"<< /Type /Page /Parent 2 0 R /Resources << /XObject << /Im1 4 0 R >> >> >>"
                        .to_vec(),
                ),
                (4, image),
            ];
            let mut out = b"%PDF-1.4\n".to_vec();
            for (num, body) in &objects {
                out.extend_from_slice(format!("{num} 0 obj\n").as_bytes());
                out.extend_from_slice(body);
                out.extend_from_slice(b"\nendobj\n");
            }
            out
        };
        let args = OcrPageHelperArgs {
            language: "ara+eng".to_string(),
            tesseract: fake,
        };
        let text = run_ocr_page_helper(&args, 1, &pdf).unwrap();
        assert!(text.contains("FAKE OCR -l ara+eng"), "{text}");
        assert!(text.contains(".pnm"), "{text}");
        assert!(run_ocr_page_helper(&args, 2, &pdf).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
