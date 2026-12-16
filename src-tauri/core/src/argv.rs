//! Shared engine argv builders and the hardening policy.
//!
//! One builder per operation, used by jobs, workflows and documents alike,
//! so the same operation can never drift into two different argv shapes.
//! Builders produce the *operation* argv only; [`hardened`] appends the
//! pinned hardening flags for the command category, and
//! [`crate::engine::Engine::command`] applies it on every spawn — there is
//! no code path that runs the engine without validation + hardening.
//!
//! Hardening matrix, verified live against the pinned engine v0.3.0
//! (2026-12-10, fetched binary, SHA-256 checked; flags appended at the end
//! of argv, which every accepting command took):
//!
//! | command | --compat=native | --no-config | --offline | --diagnostics=json |
//! |---|---|---|---|---|
//! | convert (default + subcommand) | yes | yes | yes | yes (stderr) |
//! | build | yes | yes | yes | yes (stderr) |
//! | lint | yes | yes | **no** (exit 6) | yes (stdout) |
//! | chunk / diff / inspect / fmt / init / redact / doctor / setup / audit / extract / merge | yes | no | no | no |
//!
//! `extract` row verified live 2026-12-10 (item 8): `extract INPUT
//! --to=llm-markdown --clean --main-content --compat=native` exits
//! 0; `--no-config`, `--offline`, `--diagnostics=json` and
//! `--data-dir` exit 6 (unknown option). Offline is still enforced
//! via `WEAVON_OFFLINE=1`, and URL input additionally needs
//! `--allow-network`, which stays forbidden — extract is local-file
//! only. `--clean`/`--main-content` are bare-only (`=true` exits 6).
//!
//! `merge` row verified live 2026-12-10 (item 9, mail merge):
//! `merge TEMPLATE --data=DATA --output-dir=DIR -t FORMAT
//! --keep-going [--dry-run] --sandbox --json --compat=native`
//! exits 0 (all rows rendered) or 1 (some row failed, JSON report
//! still on stdout); `--no-config`, `--offline`,
//! `--diagnostics=json`, `--data-dir` and `--force` exit 6
//! (unknown option). Offline rides on `WEAVON_OFFLINE=1`, and
//! `--sandbox` is mandatory in the builder: it blocks external
//! processes (incl. external PDF engines), network and filesystem
//! reads beyond the explicit inputs. Value flags accept
//! `--name=value`; booleans are bare only (`--strict=true` exits
//! 6); `-t=FORMAT` is NOT accepted (the format reads as `=FORMAT`).
//!
//! `audit` row verified live 2026-12-10 (C): `audit INPUT --to plain
//! --format json --compat=native` exits 0/1 by `--fail-on`;
//! `--no-config`, `--offline` and `--diagnostics=json` exit 6
//! (unknown option). Offline is still enforced via `WEAVON_OFFLINE=1`.
//!
//! `setup` row verified live 2026-12-10 (B): `setup --fonts list
//! --dir DIR --compat=native` exits 0 (also `--compat=native` before
//! the subcommand); `--no-config` and `--offline` exit 6 (unknown
//! option). Offline for setup is enforced via the `WEAVON_OFFLINE=1`
//! child env instead (see `engine::NetworkPolicy`).
//! | --version / --list-* / --help | accepted, not appended (informational) |
//!
//! `--offline` is appended only where accepted and only while the user has
//! not enabled engine network access in Settings; `--allow-network` stays
//! forbidden either way. Diagnostics JSON is rendered back to readable
//! lines by [`crate::engine::format_engine_stderr`]; a structured
//! diagnostics DTO for the UI is deferred (A2).

use crate::models::{ConvertRequest, MailMergeRequest, ProjectBuildRequest};
use crate::project::TrustedConfig;

/// Subcommands this app runs. Anything else as the first token is the
/// default conversion invocation (first token = input path).
const SUBCOMMANDS: &[&str] = &[
    "convert", "chunk", "diff", "lint", "inspect", "fmt", "build", "init", "redact", "doctor",
    "setup", "audit", "extract", "merge", "watch", "preview",
];

/// True for argv shapes that run a conversion: explicit `convert`,
/// `build`, or the default invocation (first token = input path).
/// These are exactly the commands verified to accept `--data-dir`
/// (font pack lookup) on top of the full hardening set; every other
/// subcommand rejects it. Single definition so the hardening matrix
/// and the spawn gate can never drift apart.
pub fn is_conversion_argv(argv: &[String]) -> bool {
    let first = argv.first().map(String::as_str).unwrap_or("");
    matches!(first, "convert" | "build" | "watch")
        || (!SUBCOMMANDS.contains(&first)
            && !matches!(
                first,
                "--version" | "--help" | "-h" | "--list-input-formats" | "--list-output-formats"
            ))
}

fn flag_present(argv: &[String], name: &str) -> bool {
    argv.iter().any(|a| {
        a == name
            || a.strip_prefix(name)
                .is_some_and(|rest| rest.starts_with('='))
    })
}

/// Append the hardening flags for the argv's command category (see the
/// module matrix). Flags already present are never duplicated. The result
/// must still pass `security::validate_argv` — the caller checks.
pub fn hardened(argv: &[String], allow_network: bool) -> Vec<String> {
    let mut out: Vec<String> = argv.to_vec();
    let first = argv.first().map(String::as_str).unwrap_or("");
    // Informational probes: keep their output exactly as documented.
    if matches!(
        first,
        "--version" | "--help" | "-h" | "--list-input-formats" | "--list-output-formats"
    ) {
        return out;
    }
    let push = |out: &mut Vec<String>, flag: &str| {
        let name = flag.split('=').next().unwrap_or(flag);
        if !flag_present(out, name) {
            out.push(flag.to_string());
        }
    };
    // Every document command accepts --compat=native (verified).
    push(&mut out, "--compat=native");
    match first {
        // Default conversion (first token is the input path), explicit
        // convert, and build accept the full set.
        // watch (item 11) verified live v0.3.0: accepts the full
        // set incl. --data-dir; preview accepts --compat=native
        // ONLY (the rest exit 6) and falls into the compat-only arm.
        "convert" | "build" | "watch" => {
            // Trusted project build (item 10): --no-config would
            // kill book/profile mode (and cannot combine with
            // --config, exit 6 verified), so it is dropped ONLY
            // when the argv already carries a trust form that the
            // build category gate + recorded-grant check approved.
            // Every other build keeps --no-config exactly as before.
            let trusted_build = first == "build" && flag_present(&out, "--config");
            if !trusted_build {
                push(&mut out, "--no-config");
            }
            if !allow_network {
                push(&mut out, "--offline");
            }
            push(&mut out, "--diagnostics=json");
        }
        "lint" => {
            // lint rejects --offline (exit 6, verified); it has no network
            // surface of its own. Diagnostics already ride on stdout.
            push(&mut out, "--no-config");
            push(&mut out, "--diagnostics=json");
        }
        _ if !SUBCOMMANDS.contains(&first) => {
            push(&mut out, "--no-config");
            if !allow_network {
                push(&mut out, "--offline");
            }
            push(&mut out, "--diagnostics=json");
        }
        // chunk / diff / inspect / fmt / init / redact / doctor / setup accept
        // --compat=native only; the rest exit 6 (verified).
        _ => {}
    }
    out
}

/// Build the engine argv for a conversion (no shell; hardening and
/// allowlist validation happen centrally in `Engine::command`).
pub fn convert_argv(req: &ConvertRequest, output_path: &str) -> Vec<String> {
    let mut argv: Vec<String> = vec![
        req.input_path.clone(),
        "-f".to_string(),
        // Diagrams/charts (item 14): the +x_ suffixes are built
        // from the request booleans; req.from_format stays a plain
        // token (validated in security::validate_convert_options).
        crate::diagrams::format_spec(&req.from_format, req.diagrams, req.charts),
        "-t".to_string(),
        req.to_format.clone(),
    ];
    if req.output_dir.is_some() && req.output_path.is_none() {
        // Verified behaviour: --output-dir DIR writes DIR/<stem>.<to>.
        argv.push("--output-dir".to_string());
        argv.push(req.output_dir.clone().unwrap());
    } else {
        argv.push("-o".to_string());
        argv.push(output_path.to_string());
    }
    if req.standalone {
        argv.push("--standalone".to_string());
    }
    if req.toc {
        argv.push("--toc".to_string());
        if let Some(depth) = req.toc_depth {
            argv.push(format!("--toc-depth={depth}"));
        }
    }
    if req.number_sections {
        argv.push("--number-sections".to_string());
    }
    if req.embed_resources {
        argv.push("--embed-resources".to_string());
    }
    if req.math_svg {
        argv.push("--math-svg".to_string());
    }
    if let Some(wrap) = &req.wrap {
        argv.push(format!("--wrap={wrap}"));
    }
    if let Some(eol) = &req.eol {
        argv.push(format!("--eol={eol}"));
    }
    if let Some(dpi) = req.dpi {
        argv.push(format!("--dpi={dpi}"));
    }
    if let Some(reference) = &req.reference_doc {
        argv.push(format!("--reference-doc={reference}"));
    }
    for entry in &req.metadata {
        argv.push(format!("--metadata={}={}", entry.key, entry.value));
    }
    if req.loss_report {
        // JSON on stderr, exit-code neutral (verified v0.3.0); the
        // job worker splits it out of stderr into result_json.
        argv.push("--loss-report=json".to_string());
    }
    // PDF glyph guard: any engine warning (e.g. W_PDF_GLYPH_MISSING
    // when the Arabic font is not installed) fails the conversion
    // (exit 3, no output written — verified v0.3.0) instead of
    // silently producing a PDF with `?` glyphs. PDF only; the submit
    // boundary rejects it for other formats.
    if req.fail_if_warnings && req.to_format == "pdf" {
        argv.push("--fail-if-warnings".to_string());
    }
    // A watermark / page numbers require the embedded PDF engine
    // (engine-enforced), so requesting either implies it even if the
    // picker was left unset. Both together are supported by the engine
    // (verified v0.3.0: diagonal watermark + bottom-right numbers).
    if req.pdf_engine.as_deref() == Some("embedded")
        || req.pdf_watermark.is_some()
        || req.pdf_page_numbers.is_some()
        || req.pdf_preset.is_some()
        || req.pdf_standard.is_some()
    {
        argv.push("--pdf-engine=embedded".to_string());
    }
    if let Some(preset) = &req.pdf_preset {
        argv.push(format!("--pdf-preset={preset}"));
    }
    if let Some(standard) = &req.pdf_standard {
        argv.push(format!("--pdf-standard={standard}"));
    }
    // Engine v0.3.1 PDF variables (verified live): page-bottom
    // footnotes are the new native default, so endnotes are the
    // opt-in; the image budget defaults to 256 MiB stored bytes
    // with no silent downscale, so only an explicit value rides.
    // Both are PDF-only (submit boundary rejects other formats)
    // and value-restricted in the flag allowlist.
    if req.pdf_notes_endnotes && req.to_format == "pdf" {
        argv.push("--variable=pdf-notes=endnotes".to_string());
    }
    if let Some(mib) = req.pdf_max_image_mib
        && req.to_format == "pdf"
    {
        argv.push(format!("--variable=pdf-max-image-mib={mib}"));
    }
    if let Some(watermark) = &req.pdf_watermark {
        argv.push(format!("--pdf-watermark={}", watermark.trim()));
    }
    if let Some(page_numbers) = &req.pdf_page_numbers
        && let Ok(spec) = crate::security::page_number_spec(&page_numbers.style, page_numbers.start)
    {
        argv.push(format!("--pdf-bates={spec}"));
    }
    argv
}

/// `weavon audit INPUT [--from FORMAT] --to FORMAT --format=json
/// --fail-on=LEVEL`. Writes no file; the JSON report is stdout.
/// Hardening appends `--compat=native` only (verified v0.3.0).
pub fn audit_argv(
    input: &str,
    from_format: Option<&str>,
    to_format: &str,
    fail_on: &str,
) -> Vec<String> {
    let mut argv = vec!["audit".to_string(), input.to_string()];
    if let Some(from) = from_format {
        argv.push(format!("--from={from}"));
    }
    argv.push(format!("--to={to_format}"));
    argv.push("--format=json".to_string());
    argv.push(format!("--fail-on={fail_on}"));
    argv
}

/// `weavon chunk INPUT --max-tokens N --overlap N -o OUTPUT`.
/// Workflow chunk steps pass overlap 0 (not part of their contract).
pub fn chunk_argv(input: &str, max_tokens: u32, overlap: u32, output: &str) -> Vec<String> {
    vec![
        "chunk".to_string(),
        input.to_string(),
        "--max-tokens".to_string(),
        max_tokens.to_string(),
        "--overlap".to_string(),
        overlap.to_string(),
        "-o".to_string(),
        output.to_string(),
    ]
}

/// `weavon build INPUTS... --output-dir DIR [-t TARGET]`.
/// Plain batch: never a trust form (hardening adds
/// `--no-config`). Trusted project builds use
/// [`project_build_argv`] instead.
pub fn build_argv(inputs: &[String], output_dir: &str, target: Option<&str>) -> Vec<String> {
    let mut argv: Vec<String> = vec!["build".to_string()];
    argv.extend(inputs.iter().cloned());
    argv.push("--output-dir".to_string());
    argv.push(output_dir.to_string());
    if let Some(target) = target
        && !target.is_empty()
    {
        argv.push("-t".to_string());
        argv.push(target.to_string());
    }
    argv
}

/// `weavon setup --fonts list --dir <data_dir>/fonts` — Arabic font
/// status probe. Fixed argv; the fonts dir is backend-derived from
/// the resolved app data dir (portable-safe), never UI input.
pub fn font_list_argv(fonts_dir: &str) -> Vec<String> {
    vec![
        "setup".to_string(),
        "--fonts".to_string(),
        "list".to_string(),
        "--dir".to_string(),
        fonts_dir.to_string(),
    ]
}

/// `weavon setup --fonts arabic [--from DIR] --dir <data_dir>/fonts`.
/// Without `from_dir` the engine downloads the pinned, SHA-256-verified
/// font file (network — only ever run after explicit per-operation UI
/// consent, see `fonts::install_arabic_network`); with it, the engine
/// copies `DroidNaskh-Regular.ttf` from that folder after the same
/// SHA-256 check, fully offline.
pub fn font_install_argv(fonts_dir: &str, from_dir: Option<&str>) -> Vec<String> {
    let mut argv = vec![
        "setup".to_string(),
        "--fonts".to_string(),
        "arabic".to_string(),
    ];
    if let Some(from) = from_dir {
        argv.push("--from".to_string());
        argv.push(from.to_string());
    }
    argv.push("--dir".to_string());
    argv.push(fonts_dir.to_string());
    argv
}

// Deep-tool argv builders (phase D). Shapes verified live against
// engine v0.3.0 (2026-12-10): value flags accept `--name=value`;
// boolean flags are bare only (`--verify=true` exits 6). Every
// builder's output must pass the category gate in
// `security::validate_argv` after hardening appends
// `--compat=native` (lint also `--no-config` + diagnostics).

/// `weavon redact INPUT --profile=P [--term=T]… [--pattern=G]…
/// [--ignore-case] [--scrub-metadata] --report=json
/// (--dry-run | -o OUTPUT [--verify])`.
/// Preview and write are mutually exclusive shapes: `--verify`
/// cannot combine with `--dry-run` (engine exit 6, verified).
#[allow(clippy::too_many_arguments)] // one parameter per engine flag, by design
pub fn redact_argv(
    input: &str,
    profile: &str,
    terms: &[String],
    patterns: &[String],
    ignore_case: bool,
    scrub_metadata: bool,
    output: Option<&str>,
    verify: bool,
) -> Vec<String> {
    let mut argv = vec![
        "redact".to_string(),
        input.to_string(),
        format!("--profile={profile}"),
    ];
    for term in terms {
        argv.push(format!("--term={term}"));
    }
    for pattern in patterns {
        argv.push(format!("--pattern={pattern}"));
    }
    if ignore_case {
        argv.push("--ignore-case".to_string());
    }
    if scrub_metadata {
        argv.push("--scrub-metadata".to_string());
    }
    argv.push("--report=json".to_string());
    match output {
        Some(path) => {
            argv.push("-o".to_string());
            argv.push(path.to_string());
            if verify {
                argv.push("--verify".to_string());
            }
        }
        None => argv.push("--dry-run".to_string()),
    }
    argv
}

/// `weavon diff A B -t FORMAT --stats --exit-code
/// [--no-word-level] [--author=NAME] [--date=ISO] [-o OUTPUT]`.
/// `--no-word-level` is sent ONLY when word-level is off (the engine
/// default is word-level; there is no `--word-level` flag).
/// `--exit-code` makes exit 1 mean "documents differ" (verified).
pub fn diff_argv(
    a: &str,
    b: &str,
    format: &str,
    word_level: bool,
    author: Option<&str>,
    date: Option<&str>,
    output: Option<&str>,
) -> Vec<String> {
    let mut argv = vec![
        "diff".to_string(),
        a.to_string(),
        b.to_string(),
        "-t".to_string(),
        format.to_string(),
        "--stats".to_string(),
        "--exit-code".to_string(),
    ];
    if !word_level {
        argv.push("--no-word-level".to_string());
    }
    if let Some(author) = author {
        argv.push(format!("--author={author}"));
    }
    if let Some(date) = date {
        argv.push(format!("--date={date}"));
    }
    if let Some(path) = output {
        argv.push("-o".to_string());
        argv.push(path.to_string());
    }
    argv
}

/// `weavon lint INPUT --diagnostics=json|sarif
/// [--disable=W001,W002] [--fail-on=LEVEL]`. Hardening appends
/// `--compat=native --no-config` (never `--offline`: exit 6).
pub fn lint_argv(
    input: &str,
    diagnostics: &str,
    disabled_rules: &[String],
    fail_on: Option<&str>,
) -> Vec<String> {
    let mut argv = vec![
        "lint".to_string(),
        input.to_string(),
        format!("--diagnostics={diagnostics}"),
    ];
    if !disabled_rules.is_empty() {
        argv.push(format!("--disable={}", disabled_rules.join(",")));
    }
    if let Some(level) = fail_on {
        argv.push(format!("--fail-on={level}"));
    }
    argv
}

/// `weavon fmt INPUT [--check] [--wrap=MODE] [--columns=N]`.
/// Never `--write`: the preview/check shapes write nothing.
pub fn fmt_argv(input: &str, check: bool, wrap: Option<&str>, columns: Option<u32>) -> Vec<String> {
    let mut argv = vec!["fmt".to_string(), input.to_string()];
    if check {
        argv.push("--check".to_string());
    }
    if let Some(wrap) = wrap {
        argv.push(format!("--wrap={wrap}"));
    }
    if let Some(columns) = columns {
        argv.push(format!("--columns={columns}"));
    }
    argv
}

/// `weavon inspect INPUT --meta|--ast|--extensions|--json`.
pub fn inspect_argv(input: &str, section: &str) -> Vec<String> {
    vec![
        "inspect".to_string(),
        input.to_string(),
        format!("--{section}"),
    ]
}

/// Quote one absolute path for the engine `--ocr CMD` string. The
/// engine splits CMD shell-style (quotes group spaces; no shell
/// operators — verified live v0.3.0). Backslashes become forward
/// slashes: Windows APIs accept them, and a backslash's meaning in
/// the engine's splitter is unverified, so it never appears.
/// Paths containing a double quote or control characters are
/// refused by the caller before building.
fn quote_ocr_path(path: &str) -> String {
    format!("\"{}\"", path.replace('\\', "/"))
}

/// The fixed `--ocr` command for scanned-PDF pages (item 8): this
/// app's own binary in its hidden `--weavon-ocr-page` helper mode,
/// driving the detected Tesseract. Built ONLY here, from
/// backend-known values (current exe, validated language, detected
/// Tesseract path) — the UI never supplies a command. The shape is
/// locked by `security::validate_ocr_command` at the spawn gate.
pub fn ocr_fixed_command(helper_exe: &str, language: &str, tesseract: &str) -> String {
    format!(
        "{} --weavon-ocr-page --lang {} --tesseract {}",
        quote_ocr_path(helper_exe),
        language,
        quote_ocr_path(tesseract)
    )
}

/// `weavon extract INPUT [--from=FORMAT] --to=FORMAT [--clean]
/// [--main-content] [--ocr FIXED-CMD]`. Output is stdout (the
/// backend writes any output file itself, after validation);
/// hardening appends `--compat=native` only (verified v0.3.0).
pub fn extract_argv(
    input: &str,
    from_format: Option<&str>,
    to_format: &str,
    clean: bool,
    main_content: bool,
    ocr_command: Option<&str>,
) -> Vec<String> {
    let mut argv = vec!["extract".to_string(), input.to_string()];
    if let Some(from) = from_format {
        argv.push(format!("--from={from}"));
    }
    argv.push(format!("--to={to_format}"));
    if clean {
        argv.push("--clean".to_string());
    }
    if main_content {
        argv.push("--main-content".to_string());
    }
    if let Some(cmd) = ocr_command {
        argv.push("--ocr".to_string());
        argv.push(cmd.to_string());
    }
    argv
}

/// `weavon build INPUTS... --output-dir DIR -t FORMAT
/// --emit-llms-txt --no-cache [--clean-markup] [--main-content]`.
/// The engine's real llms.txt generation (verified live v0.3.0):
/// writes `llms.txt` + `llms-full.txt` AND the converted pages into
/// DIR. `--no-cache` keeps `.weavon-cache` out of the user's chosen
/// folder; `--clean-markup` is the explicit batch flag (never the
/// ambiguous legacy `--clean`, which means clean-output in book
/// mode). NEVER a trust form.
pub fn llms_build_argv(
    inputs: &[String],
    output_dir: &str,
    page_format: &str,
    clean_markup: bool,
    main_content: bool,
) -> Vec<String> {
    let mut argv: Vec<String> = vec!["build".to_string()];
    argv.extend(inputs.iter().cloned());
    argv.push("--output-dir".to_string());
    argv.push(output_dir.to_string());
    argv.push("-t".to_string());
    argv.push(page_format.to_string());
    argv.push("--emit-llms-txt".to_string());
    argv.push("--no-cache".to_string());
    if clean_markup {
        argv.push("--clean-markup".to_string());
    }
    if main_content {
        argv.push("--main-content".to_string());
    }
    argv
}

/// Project build argv (item 10), from a request already validated
/// by `project::prepare_project_build`:
///
/// - book: `build --target=pdf,epub [--profile=NAME]
///   --output-dir=ABS <trust> [options]`
/// - profile: `build INPUTS… --profile=NAME [-t FMT] [-s]
///   --output-dir=ABS <trust> [options]`
/// - batch: `build INPUTS… [-t FMT] [-s] --output-dir=ABS
///   [options]` — no config at all; hardening appends
///   `--no-config`.
///
/// `<trust>` is always `--config=<abs>` (upstream removed
/// `--trust-config` in v0.3.1; `--config` trusts one file for one
/// run). It can only be produced from a
/// [`TrustedConfig`] token — i.e. after the recorded-grant check —
/// never from raw request fields. Cache/clean/verbose/jobs/
/// keep-going options are shared by all modes; the category gate
/// refuses the combinations the engine rejects with exit 6.
pub fn project_build_argv(
    req: &ProjectBuildRequest,
    trusted: Option<&TrustedConfig>,
) -> Vec<String> {
    let mut argv: Vec<String> = vec!["build".to_string()];
    if req.mode == "book" {
        argv.push(format!("--target={}", req.targets.join(",")));
    } else {
        argv.extend(req.inputs.iter().cloned());
        if let Some(format) = &req.to_format {
            argv.push("-t".to_string());
            argv.push(format.clone());
        }
        if req.standalone {
            argv.push("-s".to_string());
        }
        if req.main_content {
            argv.push("--main-content".to_string());
        }
        if req.clean_markup {
            argv.push("--clean-markup".to_string());
        }
        if req.emit_llms_txt {
            argv.push("--emit-llms-txt".to_string());
        }
    }
    if let Some(profile) = &req.profile {
        argv.push(format!("--profile={profile}"));
    }
    argv.push(format!("--output-dir={}", req.output_dir));
    if let Some(trusted) = trusted {
        argv.push(format!("--config={}", trusted.config_path.display()));
    }
    if let Some(jobs) = req.jobs {
        argv.push("-j".to_string());
        argv.push(jobs.to_string());
    }
    if req.keep_going {
        argv.push("--keep-going".to_string());
    }
    match req.cache_mode.as_str() {
        "off" => argv.push("--no-cache".to_string()),
        "dir" => {
            if let Some(dir) = &req.cache_dir {
                argv.push(format!("--cache-dir={dir}"));
            }
        }
        _ => {}
    }
    if req.clean_output {
        argv.push("--clean-output".to_string());
    }
    if req.verbose {
        argv.push("--verbose".to_string());
    }
    argv
}

/// `weavon merge TEMPLATE --data=DATA --output-dir=DIR
/// [--data-format=FMT] [--sheet=S] [--range=A1:B2]
/// [--filename=PATTERN] [-f FROM] -t TO [--pdf-engine=embedded
/// [--pdf-preset=P] [--pdf-standard=S]] [--template=ABS]
/// [--css=ABS.css] [--standalone] [--strict] --keep-going
/// [--dry-run] --sandbox --json` (item 9, mail merge).
///
/// The request must already be prepared by
/// `mail_merge::prepare_mail_merge_request` (absolute paths, values
/// validated); hardening appends `--compat=native` only — merge
/// rejects the rest of the hardening set with exit 6 (verified
/// live), so offline rides on `WEAVON_OFFLINE=1`. `--sandbox`,
/// `--keep-going` and `--json` are unconditional: the sandbox
/// blocks external processes/network/filesystem reads, keep-going
/// makes a dry-run preview report every row, and the JSON summary
/// is the report the UI renders. `--css`/`--template` carry local
/// absolute paths only (the category gate refuses URLs). The PDF
/// engine is pinned to `embedded` whenever PDF options are set —
/// the only engine the sandbox allows anyway.
pub fn mail_merge_argv(req: &MailMergeRequest, dry_run: bool) -> Vec<String> {
    let mut argv = vec![
        "merge".to_string(),
        req.template_path.clone(),
        format!("--data={}", req.data_path),
        format!("--output-dir={}", req.output_dir),
    ];
    if let Some(format) = &req.data_format {
        argv.push(format!("--data-format={format}"));
    }
    if let Some(sheet) = &req.sheet {
        argv.push(format!("--sheet={sheet}"));
    }
    if let Some(range) = &req.range {
        argv.push(format!("--range={range}"));
    }
    if let Some(pattern) = &req.filename_pattern {
        argv.push(format!("--filename={pattern}"));
    }
    if let Some(from) = &req.from_format {
        argv.push("-f".to_string());
        argv.push(from.clone());
    }
    argv.push("-t".to_string());
    argv.push(req.to_format.clone());
    if req.to_format == "pdf" {
        argv.push("--pdf-engine=embedded".to_string());
        if let Some(preset) = &req.pdf_preset {
            argv.push(format!("--pdf-preset={preset}"));
        }
        if let Some(standard) = &req.pdf_standard {
            argv.push(format!("--pdf-standard={standard}"));
        }
    }
    if let Some(layout) = &req.layout_template_path {
        argv.push(format!("--template={layout}"));
    }
    if let Some(css) = &req.css_path {
        argv.push(format!("--css={css}"));
    }
    if req.standalone {
        argv.push("--standalone".to_string());
    }
    if req.strict {
        argv.push("--strict".to_string());
    }
    argv.push("--keep-going".to_string());
    if dry_run {
        argv.push("--dry-run".to_string());
    }
    argv.push("--sandbox".to_string());
    argv.push("--json".to_string());
    argv
}

/// `weavon watch INPUT -o OUTPUT [-f FROM] [-t TO]
/// --interval=MS [-s]` (item 11). Long-lived: hardening appends
/// the full set (verified live v0.3.0). NEVER `--once` /
/// `--max-rebuilds` / `--output-dir` / `--trust-config`: the app
/// owns the lifecycle and stops the process explicitly.
pub fn watch_argv(
    input: &str,
    output: &str,
    from_format: Option<&str>,
    to_format: Option<&str>,
    interval_ms: u32,
    standalone: bool,
) -> Vec<String> {
    let mut argv = vec!["watch".to_string(), input.to_string()];
    if let Some(from) = from_format {
        argv.push("-f".to_string());
        argv.push(from.to_string());
    }
    if let Some(to) = to_format {
        argv.push("-t".to_string());
        argv.push(to.to_string());
    }
    argv.push("-o".to_string());
    argv.push(output.to_string());
    argv.push(format!("--interval={interval_ms}"));
    if standalone {
        argv.push("-s".to_string());
    }
    argv
}

/// `weavon preview FILE [-f FROM] --format=html|pdf|slides
/// --port=0` (item 11). The port is pinned to 0 (any free port)
/// and `--open` is NEVER passed: the app reads the validated
/// loopback URL from stderr and opens it itself. Hardening
/// appends `--compat=native` only (verified live v0.3.0).
pub fn preview_argv(input: &str, from_format: Option<&str>, format: &str) -> Vec<String> {
    let mut argv = vec!["preview".to_string(), input.to_string()];
    if let Some(from) = from_format {
        argv.push("-f".to_string());
        argv.push(from.to_string());
    }
    argv.push(format!("--format={format}"));
    argv.push("--port=0".to_string());
    argv
}

/// Render one document to standalone HTML (Reader/Editor preview).
/// Diagrams/charts booleans add the `+x_…` reader extensions
/// (item 14); the HTML goes to the sandboxed preview iframe only.
pub fn render_argv(
    input: &str,
    from_format: &str,
    output: &str,
    diagrams: bool,
    charts: bool,
) -> Vec<String> {
    vec![
        input.to_string(),
        "-f".to_string(),
        crate::diagrams::format_spec(from_format, diagrams, charts),
        "-t".to_string(),
        "html".to_string(),
        "--standalone".to_string(),
        "-o".to_string(),
        output.to_string(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::security;

    fn argv(parts: &[&str]) -> Vec<String> {
        parts.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn convert_and_build_get_full_hardening_offline_by_default() {
        for base in [
            argv(&[
                "/tmp/in.md",
                "-f",
                "markdown",
                "-t",
                "html",
                "-o",
                "/tmp/o.html",
            ]),
            argv(&["build", "/tmp/in.md", "--output-dir", "/tmp/out"]),
        ] {
            let out = hardened(&base, false);
            for flag in [
                "--compat=native",
                "--no-config",
                "--offline",
                "--diagnostics=json",
            ] {
                assert!(out.contains(&flag.to_string()), "{base:?} missing {flag}");
            }
            assert!(security::validate_argv(&out).is_ok(), "{out:?}");
            // Network allowed: --offline drops, the rest stays.
            let out = hardened(&base, true);
            assert!(!out.contains(&"--offline".to_string()));
            assert!(out.contains(&"--compat=native".to_string()));
            assert!(!out.iter().any(|a| a.starts_with("--allow-network")));
        }
    }

    #[test]
    fn compat_only_commands_get_no_rejected_flags() {
        // Verified live: these exit 6 on --no-config/--offline/--diagnostics.
        for base in [
            argv(&["chunk", "/tmp/in.md", "-o", "/tmp/o.jsonl"]),
            argv(&["diff", "/tmp/a.md", "/tmp/b.md", "-t", "criticmarkup"]),
            argv(&["inspect", "/tmp/in.md", "--json"]),
            argv(&["fmt", "/tmp/in.md"]),
            argv(&["init", "--template", "paper", "--dir", "/tmp/x"]),
            argv(&["redact", "/tmp/in.md", "--dry-run"]),
            argv(&["doctor"]),
            argv(&["setup", "--fonts", "list", "--dir", "/tmp/data/fonts"]),
            // audit (C): compat only — the rest exit 6 live.
            audit_argv("/tmp/in.md", Some("markdown"), "plain", "never"),
            // extract (item 8): compat only — the rest exit 6 live.
            extract_argv("/tmp/in.html", None, "llm-markdown", true, true, None),
            // merge (item 9): compat only — the rest exit 6 live.
            mail_merge_argv(
                &MailMergeRequest {
                    template_path: "/tmp/letter.md".to_string(),
                    data_path: "/tmp/people.csv".to_string(),
                    output_dir: "/tmp/out".to_string(),
                    ..Default::default()
                },
                true,
            ),
        ] {
            let out = hardened(&base, false);
            assert!(out.contains(&"--compat=native".to_string()), "{base:?}");
            for flag in ["--no-config", "--offline", "--diagnostics=json"] {
                assert!(!out.contains(&flag.to_string()), "{base:?} got {flag}");
            }
            assert!(security::validate_argv(&out).is_ok(), "{out:?}");
        }
    }

    #[test]
    fn lint_gets_no_config_and_diagnostics_but_never_offline() {
        let out = hardened(&argv(&["lint", "/tmp/in.md", "--diagnostics=json"]), false);
        assert!(out.contains(&"--compat=native".to_string()));
        assert!(out.contains(&"--no-config".to_string()));
        assert!(!out.contains(&"--offline".to_string()));
        // No duplicate diagnostics flag.
        assert_eq!(
            out.iter()
                .filter(|a| a.starts_with("--diagnostics"))
                .count(),
            1
        );
        assert!(security::validate_argv(&out).is_ok());
    }

    #[test]
    fn informational_probes_are_untouched() {
        for base in [
            argv(&["--version"]),
            argv(&["--list-input-formats"]),
            argv(&["--help"]),
        ] {
            assert_eq!(hardened(&base, false), base);
        }
    }

    #[test]
    fn shared_builders_validate() {
        assert!(security::validate_argv(&chunk_argv("/tmp/in.md", 512, 0, "/tmp/o.jsonl")).is_ok());
        assert!(
            security::validate_argv(&build_argv(
                &["/tmp/in.md".to_string()],
                "/tmp/out",
                Some("html")
            ))
            .is_ok()
        );
        assert!(
            security::validate_argv(&render_argv(
                "/tmp/in.md",
                "markdown",
                "/tmp/o.html",
                true,
                true
            ))
            .is_ok()
        );
        // Font setup builders: fixed argv, hardened with compat only.
        for base in [
            font_list_argv("/tmp/data/fonts"),
            font_install_argv("/tmp/data/fonts", None),
            font_install_argv("/tmp/data/fonts", Some("/tmp/from")),
        ] {
            let out = hardened(&base, false);
            assert!(out.contains(&"--compat=native".to_string()), "{base:?}");
            for flag in ["--no-config", "--offline", "--diagnostics=json"] {
                assert!(!out.contains(&flag.to_string()), "{base:?} got {flag}");
            }
            assert!(security::validate_argv(&out).is_ok(), "{out:?}");
        }
    }

    #[test]
    fn deep_tool_builders_snapshot_and_validate() {
        // Redact preview: dry-run, never verify; write: -o + verify.
        let preview = redact_argv(
            "/tmp/in.md",
            "all",
            &["Falcon".to_string()],
            &["EMP-\\d\\d\\d".to_string()],
            true,
            true,
            None,
            false,
        );
        assert_eq!(
            preview,
            vec![
                "redact",
                "/tmp/in.md",
                "--profile=all",
                "--term=Falcon",
                "--pattern=EMP-\\d\\d\\d",
                "--ignore-case",
                "--scrub-metadata",
                "--report=json",
                "--dry-run",
            ]
        );
        let write = redact_argv(
            "/tmp/in.md",
            "pii",
            &[],
            &[],
            false,
            false,
            Some("/tmp/out.md"),
            true,
        );
        assert!(write.contains(&"--verify".to_string()));
        assert!(!write.contains(&"--dry-run".to_string()));
        // Diff: --no-word-level ONLY when word-level is off.
        let word = diff_argv(
            "/tmp/a.md",
            "/tmp/b.md",
            "criticmarkup",
            true,
            None,
            None,
            None,
        );
        assert!(!word.contains(&"--no-word-level".to_string()));
        assert!(word.contains(&"--exit-code".to_string()));
        let block = diff_argv(
            "/tmp/a.md",
            "/tmp/b.md",
            "docx",
            false,
            Some("Fake Author"),
            Some("2026-01-02"),
            Some("/tmp/d.docx"),
        );
        assert!(block.contains(&"--no-word-level".to_string()));
        assert!(block.contains(&"--author=Fake Author".to_string()));
        // Lint / fmt / inspect shapes.
        let lint = lint_argv(
            "/tmp/in.md",
            "sarif",
            &["W001".to_string(), "W002".to_string()],
            Some("never"),
        );
        assert!(lint.contains(&"--disable=W001,W002".to_string()));
        let fmt = fmt_argv("/tmp/in.md", true, Some("auto"), Some(80));
        assert_eq!(
            fmt,
            vec![
                "fmt",
                "/tmp/in.md",
                "--check",
                "--wrap=auto",
                "--columns=80"
            ]
        );
        assert_eq!(
            inspect_argv("/tmp/in.md", "ast"),
            vec!["inspect", "/tmp/in.md", "--ast"]
        );
        // Every builder output passes hardening + category gate.
        for base in [preview, write, word, block, lint, fmt] {
            let out = hardened(&base, false);
            assert!(security::validate_argv(&out).is_ok(), "{out:?}");
        }
        // Lint hardening: compat + no-config, diagnostics not duplicated.
        let out = hardened(&lint_argv("/tmp/in.md", "json", &[], None), false);
        assert!(out.contains(&"--no-config".to_string()));
        assert_eq!(
            out.iter()
                .filter(|a| a.starts_with("--diagnostics"))
                .count(),
            1
        );
        assert!(security::validate_argv(&out).is_ok());
    }

    #[test]
    fn convert_argv_advanced_options_snapshot() {
        use crate::models::MetadataEntry;
        let req = ConvertRequest {
            input_path: "/tmp/in.md".to_string(),
            from_format: "markdown".to_string(),
            to_format: "pdf".to_string(),
            output_path: Some("/tmp/out.pdf".to_string()),
            standalone: true,
            toc: true,
            toc_depth: Some(3),
            number_sections: true,
            wrap: Some("none".to_string()),
            eol: Some("crlf".to_string()),
            dpi: Some(300),
            pdf_preset: Some("report".to_string()),
            pdf_standard: Some("a-2b".to_string()),
            metadata: vec![MetadataEntry {
                key: "title".to_string(),
                value: "My Title".to_string(),
            }],
            ..Default::default()
        };
        let argv = convert_argv(&req, "/tmp/out.pdf");
        assert_eq!(
            argv,
            vec![
                "/tmp/in.md",
                "-f",
                "markdown",
                "-t",
                "pdf",
                "-o",
                "/tmp/out.pdf",
                "--standalone",
                "--toc",
                "--toc-depth=3",
                "--number-sections",
                "--wrap=none",
                "--eol=crlf",
                "--dpi=300",
                "--metadata=title=My Title",
                "--loss-report=json",
                "--pdf-engine=embedded",
                "--pdf-preset=report",
                "--pdf-standard=a-2b",
            ]
        );
        assert!(security::validate_argv(&hardened(&argv, false)).is_ok());
        // HTML options + reference doc shape.
        let req = ConvertRequest {
            to_format: "html".to_string(),
            embed_resources: true,
            math_svg: true,
            loss_report: false,
            ..req.clone()
        };
        let argv = convert_argv(&req, "/tmp/out.html");
        assert!(argv.contains(&"--embed-resources".to_string()));
        assert!(argv.contains(&"--math-svg".to_string()));
        assert!(!argv.iter().any(|a| a.starts_with("--loss-report")));
        assert!(security::validate_argv(&argv).is_ok());
        // Audit argv snapshot + hardening (compat only).
        let argv = audit_argv("/tmp/in.md", None, "plain", "never");
        assert_eq!(
            argv,
            vec![
                "audit",
                "/tmp/in.md",
                "--to=plain",
                "--format=json",
                "--fail-on=never"
            ]
        );
        let out = hardened(&argv, false);
        assert_eq!(out.last().map(String::as_str), Some("--compat=native"));
        assert!(security::validate_argv(&out).is_ok());
        assert!(!is_conversion_argv(&argv), "audit gets no --data-dir");
    }

    #[test]
    fn convert_argv_pdf_variables_v031() {
        // Engine v0.3.1: endnotes opt-in + image budget ride as
        // the two allowlisted --variable keys, PDF only.
        let req = ConvertRequest {
            input_path: "/tmp/in.md".to_string(),
            from_format: "markdown".to_string(),
            to_format: "pdf".to_string(),
            pdf_notes_endnotes: true,
            pdf_max_image_mib: Some(512),
            ..Default::default()
        };
        let argv = convert_argv(&req, "/tmp/out.pdf");
        assert!(argv.contains(&"--variable=pdf-notes=endnotes".to_string()));
        assert!(argv.contains(&"--variable=pdf-max-image-mib=512".to_string()));
        assert!(security::validate_argv(&hardened(&argv, false)).is_ok());
        assert!(security::validate_convert_options(&req).is_ok());
        // Non-PDF: builder drops them, validator refuses them.
        let req = ConvertRequest {
            to_format: "html".to_string(),
            ..req.clone()
        };
        let argv = convert_argv(&req, "/tmp/out.html");
        assert!(!argv.iter().any(|a| a.starts_with("--variable")));
        assert!(security::validate_convert_options(&req).is_err());
        // Out-of-range budget refused at the boundary.
        let req = ConvertRequest {
            to_format: "pdf".to_string(),
            pdf_max_image_mib: Some(4097),
            ..req
        };
        assert!(security::validate_convert_options(&req).is_err());
    }

    #[test]
    fn extract_and_llms_builders_snapshot_and_validate() {
        // Fixed OCR command: quoted absolute paths, forward slashes.
        let cmd = ocr_fixed_command(
            r"C:\Program Files\weavon-GUI\weavon-GUI.exe",
            "ara+eng",
            r"C:\Program Files\Tesseract-OCR\tesseract.exe",
        );
        assert_eq!(
            cmd,
            "\"C:/Program Files/weavon-GUI/weavon-GUI.exe\" --weavon-ocr-page \
             --lang ara+eng --tesseract \"C:/Program Files/Tesseract-OCR/tesseract.exe\""
        );
        assert!(security::validate_ocr_command(&cmd).is_ok());

        let argv = extract_argv(
            "/tmp/scan.pdf",
            Some("pdf"),
            "json",
            false,
            false,
            Some(&cmd),
        );
        assert_eq!(
            argv,
            vec![
                "extract",
                "/tmp/scan.pdf",
                "--from=pdf",
                "--to=json",
                "--ocr",
                cmd.as_str(),
            ]
        );
        let out = hardened(&argv, false);
        assert_eq!(out.last().map(String::as_str), Some("--compat=native"));
        assert!(security::validate_argv(&out).is_ok());
        assert!(!is_conversion_argv(&argv), "extract gets no --data-dir");

        // llms build: full build hardening, explicit clean-markup.
        let argv = llms_build_argv(
            &["/tmp/a.md".to_string(), "/tmp/b.html".to_string()],
            "/tmp/site",
            "html",
            true,
            true,
        );
        assert_eq!(
            argv,
            vec![
                "build",
                "/tmp/a.md",
                "/tmp/b.html",
                "--output-dir",
                "/tmp/site",
                "-t",
                "html",
                "--emit-llms-txt",
                "--no-cache",
                "--clean-markup",
                "--main-content",
            ]
        );
        let out = hardened(&argv, false);
        for flag in [
            "--compat=native",
            "--no-config",
            "--offline",
            "--diagnostics=json",
        ] {
            assert!(out.contains(&flag.to_string()), "missing {flag}");
        }
        assert!(security::validate_argv(&out).is_ok());
    }

    #[test]
    fn live_builders_snapshot_and_hardening() {
        // Watch: full hardening (verified live), data-dir eligible.
        let argv = watch_argv(
            "/tmp/in.md",
            "/tmp/out.html",
            Some("markdown"),
            Some("html"),
            250,
            true,
        );
        assert_eq!(
            argv,
            vec![
                "watch",
                "/tmp/in.md",
                "-f",
                "markdown",
                "-t",
                "html",
                "-o",
                "/tmp/out.html",
                "--interval=250",
                "-s",
            ]
        );
        let out = hardened(&argv, false);
        for flag in [
            "--compat=native",
            "--no-config",
            "--offline",
            "--diagnostics=json",
        ] {
            assert!(out.contains(&flag.to_string()), "watch missing {flag}");
        }
        assert!(security::validate_argv(&out).is_ok(), "{out:?}");
        assert!(is_conversion_argv(&argv), "watch accepts --data-dir");
        assert!(
            !out.iter()
                .any(|a| a == "--once" || a.starts_with("--max-rebuilds"))
        );

        // Preview: compat only, port pinned to 0, never --open.
        let argv = preview_argv("/tmp/in.md", Some("markdown"), "html");
        assert_eq!(
            argv,
            vec![
                "preview",
                "/tmp/in.md",
                "-f",
                "markdown",
                "--format=html",
                "--port=0",
            ]
        );
        let out = hardened(&argv, false);
        assert_eq!(out.last().map(String::as_str), Some("--compat=native"));
        for flag in ["--no-config", "--offline", "--diagnostics=json", "--open"] {
            assert!(!out.contains(&flag.to_string()), "preview got {flag}");
        }
        assert!(security::validate_argv(&out).is_ok(), "{out:?}");
        assert!(!is_conversion_argv(&argv), "preview gets no --data-dir");
    }

    #[test]
    fn mail_merge_builder_snapshot_and_hardening() {
        // Full shape: XLSX sheet/range, filename pattern, PDF preset,
        // local layout + css, standalone, strict, dry-run.
        let req = MailMergeRequest {
            template_path: "/tmp/letter.md".to_string(),
            data_path: "/tmp/people.xlsx".to_string(),
            output_dir: "/tmp/out".to_string(),
            filename_pattern: Some("{{name | slug}}-{{@index}}.pdf".to_string()),
            from_format: Some("markdown".to_string()),
            to_format: "pdf".to_string(),
            data_format: None,
            sheet: Some("Sheet1".to_string()),
            range: Some("A1:D50".to_string()),
            standalone: true,
            strict: true,
            layout_template_path: Some("/tmp/layout.html".to_string()),
            css_path: Some("/tmp/style.css".to_string()),
            pdf_preset: Some("letter".to_string()),
            pdf_standard: Some("a-2b".to_string()),
            preview_fingerprint: None,
        };
        let argv = mail_merge_argv(&req, true);
        assert_eq!(
            argv,
            vec![
                "merge",
                "/tmp/letter.md",
                "--data=/tmp/people.xlsx",
                "--output-dir=/tmp/out",
                "--sheet=Sheet1",
                "--range=A1:D50",
                "--filename={{name | slug}}-{{@index}}.pdf",
                "-f",
                "markdown",
                "-t",
                "pdf",
                "--pdf-engine=embedded",
                "--pdf-preset=letter",
                "--pdf-standard=a-2b",
                "--template=/tmp/layout.html",
                "--css=/tmp/style.css",
                "--standalone",
                "--strict",
                "--keep-going",
                "--dry-run",
                "--sandbox",
                "--json",
            ]
        );
        // Hardening: compat only (merge exits 6 on the rest, verified
        // live); no --data-dir (is_conversion_argv excludes merge).
        let out = hardened(&argv, false);
        assert_eq!(out.last().map(String::as_str), Some("--compat=native"));
        for flag in ["--no-config", "--offline", "--diagnostics=json"] {
            assert!(!out.contains(&flag.to_string()), "merge got {flag}");
        }
        assert!(security::validate_argv(&out).is_ok(), "{out:?}");
        assert!(!is_conversion_argv(&argv), "merge gets no --data-dir");

        // Real run: no --dry-run; non-PDF drops every PDF flag.
        let req = MailMergeRequest {
            to_format: "docx".to_string(),
            pdf_preset: Some("letter".to_string()),
            strict: false,
            ..req
        };
        let argv = mail_merge_argv(&req, false);
        assert!(!argv.contains(&"--dry-run".to_string()));
        assert!(!argv.iter().any(|a| a.starts_with("--pdf-")));
        assert!(!argv.contains(&"--strict".to_string()));
        assert!(argv.contains(&"--sandbox".to_string()));
        assert!(security::validate_argv(&hardened(&argv, false)).is_ok());
    }
}
