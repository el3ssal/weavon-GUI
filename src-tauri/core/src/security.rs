//! Path validation and the flag allowlist.
//!
//! Rules enforced here (see `documentation/ENGINE_PIN.md`):
//! - argv arrays only, never shell strings (the engine module guarantees
//!   this; this module guarantees the argv *contents* are safe).
//! - No auto-run of filters, Lua code, configs, or network features.
//! - Input paths must exist and be files; output must not equal input;
//!   output parents must exist or be creatable.
//! - Only flags on the verified allowlist may reach the engine.

use std::path::{Path, PathBuf};

/// The verified flag allowlist (Weavon v0.3.2 only — see `documentation/ENGINE_PIN.md`).
/// Long flag names without the leading `--`; short flags as single chars.
/// A flag is allowed only if it appears here. Anything not on this list must
/// be added deliberately with a test, never by parsing `--help` output.
pub const ALLOWED_LONG_FLAGS: &[&str] = &[
    // Conversion (default invocation).
    "from",
    "to",
    "output",
    "standalone",
    "toc",
    "table-of-contents",
    "toc-depth",
    "metadata",
    "template",
    "pdf-engine",
    "pdf-preset",
    "pdf-standard",
    "pdf-watermark",
    "pdf-bates",
    "self-contained",
    "embed-resources",
    "resource-path",
    "extract-media",
    "number-sections",
    "wrap",
    "eol",
    "dpi",
    "citeproc",
    "bibliography",
    "csl",
    "reference-doc",
    "sandbox",
    "offline",
    "output-dir",
    // Native options.
    "compat",
    "diagnostics",
    "clean",
    "main-content",
    "profile",
    "config",
    "print-config",
    "no-config",
    "keep-going",
    "emit-llms-txt",
    "math-svg",
    // Subcommand options (chunk / diff / lint / fmt / inspect / init).
    "max-tokens",
    "overlap",
    "dir", // init --dir (verified from `weavon init --help`, v0.2.0; re-verified v0.3.0)
    "check",
    "write",
    "columns",
    "disable",
    "no-check-files",
    "fail-on",
    "from-old",
    "from-new",
    "author",
    "date",
    "no-word-level",
    "stats",
    "extensions",
    "meta",
    "ast",
    "json",
    // Redact (metadata preview/strip; verified v0.3.0 live, A1).
    "dry-run",
    "scrub-metadata",
    // Deep redact/diff (verified v0.3.0 live, D): redact
    // --report=json / --verify / --term=WORD / --pattern=GLOB /
    // --ignore-case, diff --exit-code. All value-restricted below
    // and category-restricted in validate_argv.
    "report",
    "verify",
    "term",
    "pattern",
    "ignore-case",
    "exit-code",
    // Arabic font setup + PDF glyph guard (verified v0.3.0 live, B):
    // setup --fonts list|arabic [--from DIR] --dir DIR, and
    // convert/build --data-dir=<abs> --fail-if-warnings.
    "fonts",
    "data-dir",
    "fail-if-warnings",
    // Loss/audit reporting (verified v0.3.0 live, C): convert
    // --loss-report=json (stderr, exit-code neutral) and the audit
    // subcommand's --format json. Both value-restricted below.
    "loss-report",
    "format",
    // Informational.
    "list-input-formats",
    "list-output-formats",
    "version",
    "help",
    // Misc.
    "jobs",
    "base-url",
    "pdf-fallback",
    // Extract / PDF reader / llms.txt (verified v0.3.0 live, item 8):
    // build --clean-markup / --no-cache (bare only) and extract
    // --ocr. `--ocr` is the ONE deliberate exception to the old
    // forbidden list: it is accepted only inside the extract argv
    // category and only with the backend-built fixed command shape
    // (this app's own helper mode + detected Tesseract — see
    // `validate_ocr_command`). `validate_flag` alone always rejects
    // it, so no other command can carry it.
    "clean-markup",
    "no-cache",
    "ocr",
    // Mail merge (verified v0.3.0 live, item 9): merge TEMPLATE
    // --data=FILE --output-dir=DIR [--data-format=FMT] [--sheet=S]
    // [--range=A1:B2] [--filename=PATTERN] [--css=LOCAL.css]
    // [--strict] --keep-going [--dry-run] --sandbox --json.
    // `--css` is local-file only (absolute .css path, checked
    // below); a URL form is refused even though the engine would
    // accept one. `--jobs` was already allowlisted but the merge
    // category gate refuses it: the app never builds it.
    "data",
    "data-format",
    // Project build / weavon.yaml profiles (verified v0.3.0 live,
    // item 10; re-verified v0.3.1): build --target=pdf,epub
    // --cache-dir=ABS --clean-output --verbose. Upstream REMOVED
    // `--trust-config` in v0.3.1 (exit 6, hint to `weavon trust`
    // or `--config PATH`); project trust is now carried solely by
    // `--config=<abs>` built from a recorded, content-bound trust
    // grant (`project::TrustedConfig`), and `--target`/`--profile`
    // require it in the same argv (category gate), so a discovered
    // untrusted config can never drive a build.
    "target",
    "cache-dir",
    "clean-output",
    "verbose",
    "sheet",
    "range",
    "filename",
    "css",
    "strict",
    // Live watch / preview (verified v0.3.0 live, item 11):
    // watch --interval=MS and preview --port=0. `--open`,
    // `--once` and `--max-rebuilds` are deliberately NOT here:
    // the app owns the lifecycle and opens the validated URL
    // itself, so those flags can never reach the engine.
    "interval",
    "port",
    // Deep citeproc (verified v0.3.0 live, item 13):
    // --resolve-citations=lockfile|update with
    // --citations-lockfile=<absolute .json>. `off` is the engine
    // default and is never built, so it is refused below; `update`
    // is the only network path and additionally requires the
    // consented-citation-update spawn policy (engine.rs) — the
    // allowlist alone can never turn the network on.
    "resolve-citations",
    "citations-lockfile",
    // PDF template variables (verified v0.3.1 live): ONLY
    // --variable=pdf-notes=endnotes (footnotes as endnotes instead
    // of the new page-bottom default) and
    // --variable=pdf-max-image-mib=N (1..4096, embedded-PDF image
    // budget; engine default 256 MiB). Every other variable is
    // refused in validate_flag — template variables can carry
    // paths and markup, so this is a two-key allowlist, not a
    // general -V passthrough.
    "variable",
];

/// Allowed single-dash short flags.
pub const ALLOWED_SHORT_FLAGS: &[char] = &[
    'f', // --from
    't', // --to
    'o', // --output
    's', // --standalone (diff)
    'w', // --write (fmt)
    'j', // --jobs
    'h', // --help
];

/// Flags that must NEVER be passed, even though upstream accepts them.
/// Listed explicitly so the rejection message names the reason.
/// (`--ocr` left this list in item 8 as a documented, shape-locked
/// exception for the extract category only — see
/// [`validate_ocr_command`]. Every other category still rejects
/// it.)
pub const FORBIDDEN_FLAGS: &[&str] = &[
    "filter",
    "lua-filter",
    "request-header",
    "no-check-certificate",
    "allow-network",
];

/// Validate a single flag token (e.g. `--pdf-engine=embedded`, `-f`).
/// Value-bearing flags are checked where the value matters:
/// `--pdf-engine` accepts only `embedded`, `--compat` only `native`.
pub fn validate_flag(flag: &str) -> Result<(), String> {
    if let Some(long) = flag.strip_prefix("--") {
        let (name, value) = match long.split_once('=') {
            Some((n, v)) => (n, Some(v)),
            None => (long, None),
        };
        if FORBIDDEN_FLAGS.contains(&name) {
            return Err(format!(
                "flag --{name} is forbidden: it would run untrusted code, load an \
                 untrusted config, or enable network access; refusing"
            ));
        }
        if !ALLOWED_LONG_FLAGS.contains(&name) {
            return Err(format!(
                "flag --{name} is not on the verified allowlist for Weavon v0.3.2; refusing"
            ));
        }
        match (name, value) {
            // Value-bearing hardening flags require the `=value` form with
            // exactly one allowed value: a bare `--compat` / `--pdf-engine`
            // / `--diagnostics` would let the engine pick the value.
            ("pdf-engine", v) if v != Some("embedded") => Err(format!(
                "only --pdf-engine=embedded is allowed, got --pdf-engine{}",
                v.map(|v| format!("={v}")).unwrap_or_default()
            )),
            ("compat", v) if v != Some("native") => Err(format!(
                "only --compat=native is allowed, got --compat{}",
                v.map(|v| format!("={v}")).unwrap_or_default()
            )),
            ("diagnostics", v) if !matches!(v, Some("json") | Some("sarif")) => Err(format!(
                "only --diagnostics=json or --diagnostics=sarif is allowed, got --diagnostics{}",
                v.map(|v| format!("={v}")).unwrap_or_default()
            )),
            // `--profile` is shared: redact profiles
            // (pii|secrets|metadata|all) and weavon.yaml profile
            // names (item 10). The generic gate accepts only a
            // bounded safe token; each category narrows it (redact
            // to its four, build to a declared profile under trust).
            ("profile", v) => match v {
                Some(name) => crate::project::validate_profile_name(name),
                None => Err("--profile requires =NAME".to_string()),
            },
            // Book targets: comma list of format tokens (or `all`).
            ("target", v) => match v {
                Some(list) if !list.is_empty() => {
                    for target in list.split(',') {
                        if target != "all" {
                            validate_format_token(target)?;
                        }
                    }
                    Ok(())
                }
                _ => Err("only --target=pdf,epub,… (or all) is allowed".to_string()),
            },
            ("cache-dir", v) => match v {
                Some(path) if is_absolute_path_value(path) => Ok(()),
                _ => Err("only --cache-dir=<absolute path> is allowed".to_string()),
            },
            // `--config` IS full trust upstream (v0.3.1 removed
            // --trust-config; --config trusts one file for one
            // run), so it is an absolute YAML path only here and
            // build-category + recorded-trust gated in argv shape.
            ("config", v) => match v {
                Some(path)
                    if is_absolute_path_value(path)
                        && Path::new(path).extension().is_some_and(|e| {
                            e.eq_ignore_ascii_case("yaml") || e.eq_ignore_ascii_case("yml")
                        }) =>
                {
                    Ok(())
                }
                _ => Err("only --config=<absolute .yaml path> is allowed".to_string()),
            },
            ("clean-output" | "verbose", Some(v)) => {
                Err(format!("only bare --{name} is allowed, got --{name}={v}"))
            }
            // PDF template variables: two keys only (see the
            // allowlist note). pdf-notes=endnotes reverts the
            // v0.3.1 page-bottom footnote default;
            // pdf-max-image-mib=N sets the embedded-PDF image
            // budget (engine accepts up to 4096).
            ("variable", v) => match v {
                Some("pdf-notes=endnotes") => Ok(()),
                Some(spec) => match spec
                    .strip_prefix("pdf-max-image-mib=")
                    .and_then(|n| n.parse::<u32>().ok())
                {
                    Some(n) if (1..=4096).contains(&n) => Ok(()),
                    _ => Err(
                        "only --variable=pdf-notes=endnotes or --variable=pdf-max-image-mib=1..4096 is allowed"
                            .to_string(),
                    ),
                },
                None => Err(
                    "only --variable=pdf-notes=endnotes or --variable=pdf-max-image-mib=1..4096 is allowed"
                        .to_string(),
                ),
            },
            // Font pack: only the Arabic pack and its list probe are
            // exposed; other packs/groups (all/cjk/…) would download
            // files the user never asked for.
            ("fonts", Some(v)) if !matches!(v, "list" | "arabic") => Err(format!(
                "only --fonts list or --fonts arabic is allowed, got --fonts={v}"
            )),
            // --data-dir is built by the backend from the resolved app
            // data dir, always in =<absolute path> form; a relative or
            // bare form would make font lookup depend on the child CWD.
            ("data-dir", v) => match v {
                Some(path) if is_absolute_path_value(path) => Ok(()),
                _ => Err("only --data-dir=<absolute path> is allowed".to_string()),
            },
            // Bare or =true only: =false would silently disable the
            // guard the user explicitly turned on.
            ("fail-if-warnings", v) if !matches!(v, None | Some("true")) => Err(format!(
                "only --fail-if-warnings or --fail-if-warnings=true is allowed, got --fail-if-warnings{}",
                v.map(|v| format!("={v}")).unwrap_or_default()
            )),
            ("pdf-watermark", v) => match v {
                Some(text) => validate_watermark_text(text).map(|_| ()),
                None => Err("--pdf-watermark requires =TEXT".to_string()),
            },
            ("pdf-bates", v) => match v {
                Some(spec) => validate_bates_spec(spec),
                None => Err("--pdf-bates requires =SPEC".to_string()),
            },
            // Advanced convert options (C): every value-bearing flag
            // is restricted to the engine-verified value set in
            // =value form; bare forms would let the engine pick.
            ("pdf-preset", v) => enum_flag(
                "pdf-preset",
                v,
                &["article", "report", "book", "letter", "resume", "slides"],
            ),
            ("pdf-standard", v) => enum_flag("pdf-standard", v, &["a-2b", "a-2u", "ua-1"]),
            ("toc-depth", v) => match v.and_then(|s| s.parse::<u32>().ok()) {
                Some(n) if (1..=6).contains(&n) => Ok(()),
                _ => Err("only --toc-depth=1..6 is allowed".to_string()),
            },
            ("wrap", v) => enum_flag("wrap", v, &["auto", "none", "preserve"]),
            ("eol", v) => enum_flag("eol", v, &["lf", "crlf", "native"]),
            ("dpi", v) => match v.and_then(|s| s.parse::<u32>().ok()) {
                Some(n) if (1..=10_000).contains(&n) => Ok(()),
                _ => Err("only --dpi=<integer 1..10000> is allowed".to_string()),
            },
            // Only the JSON loss report is exposed: it is the shape
            // the parser consumes, and human/sarif would land
            // unparsed in the job log.
            ("loss-report", v) if v != Some("json") => Err(format!(
                "only --loss-report=json is allowed, got --loss-report{}",
                v.map(|v| format!("={v}")).unwrap_or_default()
            )),
            // audit --format=json / preview --format=html|pdf|slides
            // (item 11). The union is allowed here; each category
            // gate narrows it (audit: json only, preview: the three
            // preview shapes only).
            ("format", v) => enum_flag("format", v, &["json", "html", "pdf", "slides"]),
            // watch --interval=MS: engine minimum 50 (verified
            // v0.3.0); app cap 60000. =value form only.
            ("interval", v) => match v.and_then(|s| s.parse::<u32>().ok()) {
                Some(n) if (50..=60_000).contains(&n) => Ok(()),
                _ => Err("only --interval=<integer 50..60000> is allowed".to_string()),
            },
            // preview --port: pinned to 0 (any free port). A fixed
            // port would be predictable/squattable and is never
            // built by this app.
            ("port", v) if v != Some("0") => Err(format!(
                "only --port=0 is allowed, got --port{}",
                v.map(|v| format!("={v}")).unwrap_or_default()
            )),
            // Deep tools (D): only the JSON redact report is exposed
            // (counts only, verified live — no matched values).
            ("report", v) if v != Some("json") => Err(format!(
                "only --report=json is allowed, got --report{}",
                v.map(|v| format!("={v}")).unwrap_or_default()
            )),
            // Boolean deep-tool flags: bare only — the engine rejects
            // `=true` for these (exit 6, verified live v0.3.0), and a
            // `=false` form must never silently disable a guard.
            (
                "verify" | "exit-code" | "ignore-case" | "dry-run" | "scrub-metadata"
                | "no-word-level" | "stats" | "check" | "meta" | "ast" | "extensions" | "json"
                | "no-check-files",
                Some(v),
            ) => Err(format!("only bare --{name} is allowed, got --{name}={v}")),
            // Redact terms/patterns: `=value` form only, bounded, no
            // control characters. The value is user-chosen text to
            // REMOVE from a document; it is never logged by this app.
            ("term" | "pattern", v) => match v {
                Some(text) => validate_redact_needle(name, text),
                None => Err(format!("--{name} requires ={name} text")),
            },
            // lint --disable: comma list of W001..W010 only (the
            // engine exits 6 on unknown rules, verified live).
            ("disable", v) => match v {
                Some(list) => validate_disable_list(list),
                None => Err("--disable requires =W001,W002 form".to_string()),
            },
            // fmt --columns: bounded width (engine accepts 0..huge;
            // the app exposes a sane document range).
            ("columns", v) => match v.and_then(|s| s.parse::<u32>().ok()) {
                Some(n) if (20..=500).contains(&n) => Ok(()),
                _ => Err("only --columns=<integer 20..500> is allowed".to_string()),
            },
            // diff --author/--date: `=value` form, bounded, no
            // control characters; date shape checked in deep_tools.
            ("author" | "date", v) => match v {
                Some(text)
                    if !text.trim().is_empty()
                        && text.chars().count() <= 120
                        && !text.chars().any(|c| c.is_control()) =>
                {
                    Ok(())
                }
                _ => Err(format!(
                    "--{name} requires a non-empty ={name} value of at most 120 characters"
                )),
            },
            // audit --fail-on (dropped|degraded|any|never) shares the
            // flag name with lint (error|warning|never); the union is
            // allowed here and the audit category check in
            // validate_argv narrows it for audit argv.
            ("fail-on", v) => enum_flag(
                "fail-on",
                v,
                &["dropped", "degraded", "any", "never", "error", "warning"],
            ),
            ("metadata", v) => match v {
                Some(pair) => validate_metadata_pair(pair),
                None => Err("--metadata requires =KEY=VALUE".to_string()),
            },
            ("reference-doc", v) => match v {
                Some(path)
                    if is_absolute_path_value(path) && reference_doc_extension(path).is_some() =>
                {
                    Ok(())
                }
                _ => Err(
                    "only --reference-doc=<absolute .docx|.pptx|.odt path> is allowed".to_string(),
                ),
            },
            // Boolean convert options: bare or =true only; =false
            // would silently disable what the user turned on.
            ("embed-resources" | "self-contained" | "number-sections" | "math-svg", v)
                if !matches!(v, None | Some("true")) =>
            {
                Err(format!(
                    "only --{name} or --{name}=true is allowed, got --{name}={}",
                    v.unwrap_or_default()
                ))
            }
            // Extract/build booleans: bare only — the engine rejects
            // `=true` for these (exit 6, verified live v0.3.0), and a
            // `=false` form must never silently disable the option.
            ("clean" | "main-content" | "clean-markup" | "no-cache" | "emit-llms-txt", Some(v)) => {
                Err(format!("only bare --{name} is allowed, got --{name}={v}"))
            }
            // Mail merge (item 9): every value flag in =value form
            // with a checked value; booleans bare only (the engine
            // rejects `=true` for all of these, verified live).
            ("data", v) => match v {
                Some(path) if is_absolute_path_value(path) => Ok(()),
                _ => Err("only --data=<absolute path> is allowed".to_string()),
            },
            ("data-format", v) => enum_flag(
                "data-format",
                v,
                &["csv", "tsv", "json", "yaml", "yml", "xlsx"],
            ),
            ("sheet", v) => match v {
                Some(sheet) => validate_sheet_name(sheet),
                None => Err("--sheet requires =NAME or =INDEX".to_string()),
            },
            ("range", v) => match v {
                Some(range) => validate_xlsx_range(range),
                None => Err("--range requires =A1:D50 form".to_string()),
            },
            ("filename", v) => match v {
                Some(pattern) => validate_filename_pattern(pattern),
                None => Err("--filename requires =PATTERN".to_string()),
            },
            // Local stylesheet only: an absolute .css path. A URL
            // (https://…) is not absolute-path shaped and is refused
            // here, before any spawn — the engine would fetch it.
            ("css", v) => match v {
                Some(path)
                    if is_absolute_path_value(path)
                        && Path::new(path)
                            .extension()
                            .is_some_and(|e| e.eq_ignore_ascii_case("css")) =>
                {
                    Ok(())
                }
                _ => Err(
                    "only --css=<absolute local .css path> is allowed; URLs are refused"
                        .to_string(),
                ),
            },
            ("strict" | "sandbox" | "keep-going", Some(v)) => {
                Err(format!("only bare --{name} is allowed, got --{name}={v}"))
            }
            // Deep citeproc (item 13): =value form only. `off` is
            // refused — it is the engine default, and building it
            // would only hide which mode a render actually used.
            ("resolve-citations", v) => enum_flag("resolve-citations", v, &["lockfile", "update"]),
            // Absolute .json only: the engine default lockfile path
            // is cwd-relative, which must never decide where citation
            // data is read from or written to.
            ("citations-lockfile", v) => match v {
                Some(path)
                    if is_absolute_path_value(path)
                        && Path::new(path)
                            .extension()
                            .is_some_and(|e| e.eq_ignore_ascii_case("json")) =>
                {
                    Ok(())
                }
                _ => Err("only --citations-lockfile=<absolute .json path> is allowed".to_string()),
            },
            // citeproc is a bare boolean; =false would silently
            // disable the rendering the user asked for.
            ("citeproc", Some(v)) => Err(format!(
                "only bare --citeproc is allowed, got --citeproc={v}"
            )),
            // `--ocr` never passes the generic gate: the only legal
            // shape is the backend-built fixed command inside the
            // extract category, checked by `validate_ocr_command`.
            ("ocr", _) => Err(
                "flag --ocr is only allowed as the backend-built fixed OCR command \
                 inside extract; refusing"
                    .to_string(),
            ),
            ("jobs", v) => match v.and_then(|s| s.parse::<u32>().ok()) {
                Some(n) if (1..=32).contains(&n) => Ok(()),
                _ => Err("only --jobs=1..32 is allowed".to_string()),
            },
            _ => Ok(()),
        }
    } else if let Some(short) = flag.strip_prefix('-') {
        // Short flags: one char, or a value flag glued to its value
        // (e.g. `-fmarkdown`). Bare short flags (-s/-w/-h) must be
        // exact: `-s<value>` would otherwise smuggle an unchecked
        // token past the gate (CORE-9).
        let c = short.chars().next().unwrap_or('\0');
        if !ALLOWED_SHORT_FLAGS.contains(&c) {
            return Err(format!(
                "flag -{c} is not on the verified allowlist for Weavon v0.3.2; refusing"
            ));
        }
        if short.len() > 1 && !matches!(c, 'f' | 't' | 'o' | 'j') {
            return Err(format!("only bare -{c} is allowed, got {flag}; refusing"));
        }
        Ok(())
    } else {
        // Not a flag at all (a positional argument) — allowed; positional
        // values are validated by the path checks, not here.
        Ok(())
    }
}

/// `--name=value` where value must be one of `allowed` (exact match).
fn enum_flag(name: &str, value: Option<&str>, allowed: &[&str]) -> Result<(), String> {
    match value {
        Some(v) if allowed.contains(&v) => Ok(()),
        other => Err(format!(
            "only --{name}={} is allowed, got --{name}{}",
            allowed.join("|"),
            other.map(|v| format!("={v}")).unwrap_or_default()
        )),
    }
}

/// One redact `--term=` / `--pattern=` needle: non-empty, bounded,
/// no control characters (a newline can never match inside a block
/// and would only hide a mistake).
pub fn validate_redact_needle(kind: &str, text: &str) -> Result<(), String> {
    if text.is_empty() || text.chars().count() > 200 || text.chars().any(|c| c.is_control()) {
        return Err(format!(
            "redact {kind} must be 1–200 characters with no control characters"
        ));
    }
    Ok(())
}

/// lint `--disable` list: comma-separated rule codes `W001`..`W010`,
/// no duplicates, at most all ten. The engine rejects unknown rules
/// with exit 6 (verified live v0.3.0); rejecting here keeps the
/// error in the app's own words.
pub fn validate_disable_list(list: &str) -> Result<(), String> {
    let mut seen: Vec<&str> = Vec::new();
    for code in list.split(',') {
        let valid = code.len() == 4
            && code.starts_with('W')
            && code[1..]
                .parse::<u32>()
                .is_ok_and(|n| (1..=10).contains(&n) && code[1..] == format!("{n:03}"));
        if !valid {
            return Err(format!(
                "invalid lint rule {code:?} in --disable: known rules are W001..W010"
            ));
        }
        if seen.contains(&code) {
            return Err(format!("duplicate lint rule {code} in --disable"));
        }
        seen.push(code);
    }
    if seen.is_empty() {
        return Err("--disable needs at least one rule code".to_string());
    }
    Ok(())
}

/// XLSX sheet selector: a worksheet name (bounded, no control
/// characters, no `=`/leading `-` that could reparse as a flag) or a
/// 1-based index. The engine rejects an unknown sheet itself; this
/// keeps malformed values out of argv entirely.
pub fn validate_sheet_name(sheet: &str) -> Result<(), String> {
    let trimmed = sheet.trim();
    if trimmed.is_empty()
        || trimmed.chars().count() > 100
        || trimmed.chars().any(|c| c.is_control())
        || trimmed.starts_with('-')
        || trimmed.contains('=')
    {
        return Err(format!(
            "invalid sheet {sheet:?}: use a worksheet name or a 1-based index"
        ));
    }
    if trimmed.bytes().all(|b| b.is_ascii_digit())
        && trimmed.parse::<u64>().map(|n| n == 0).unwrap_or(true)
    {
        return Err("sheet index is 1-based; 0 is not a sheet".to_string());
    }
    Ok(())
}

/// XLSX cell range in A1 notation: `B2` or `A1:D50` (letters then
/// digits, optional `:` second cell). The engine validates the same
/// shape (exit 6 on `foo`, verified v0.3.0); rejecting here keeps
/// the error in the app's own words.
pub fn validate_xlsx_range(range: &str) -> Result<(), String> {
    let cell_ok = |cell: &str| -> bool {
        let letters = cell.bytes().take_while(|b| b.is_ascii_alphabetic()).count();
        let digits = &cell[letters..];
        (1..=3).contains(&letters)
            && !digits.is_empty()
            && digits.len() <= 7
            && digits.bytes().all(|b| b.is_ascii_digit())
            && digits.parse::<u64>().map(|n| n >= 1).unwrap_or(false)
    };
    let ok = match range.split_once(':') {
        Some((a, b)) => cell_ok(a) && cell_ok(b) && !b.contains(':'),
        None => cell_ok(range),
    };
    if ok {
        Ok(())
    } else {
        Err(format!(
            "invalid Excel range {range:?}: use A1 notation such as A1:D50 or B2"
        ))
    }
}

/// Mail-merge `--filename` pattern: a relative path template such as
/// `{{name | slug}}-{{@index}}.pdf` or `letters/{{name}}.docx`.
/// Absolute patterns, `..` segments, drive/UNC prefixes, control
/// characters and Windows-reserved characters are refused here; the
/// engine re-checks the *rendered* name per row (duplicate names,
/// `..` from data values, overwriting an input — all verified live
/// v0.3.0), so data-driven escapes fail as row errors, never writes.
pub fn validate_filename_pattern(pattern: &str) -> Result<(), String> {
    let refuse = |why: &str| -> String { format!("invalid filename pattern {pattern:?}: {why}") };
    if pattern.is_empty() || pattern.chars().count() > 240 {
        return Err(refuse("use 1–240 characters"));
    }
    if pattern.chars().any(|c| c.is_control()) {
        return Err(refuse("control characters are not allowed"));
    }
    if pattern.starts_with('/') || pattern.starts_with('\\') || is_absolute_path_value(pattern) {
        return Err(refuse(
            "the pattern must be relative to the output folder, not an absolute path",
        ));
    }
    // Reserved characters are checked OUTSIDE Mustache spans only:
    // `{{name | slug}}` legitimately carries a `|` filter pipe, and
    // the rendered name (checked again by the engine) never does.
    let mut outside = String::with_capacity(pattern.len());
    let mut rest = pattern;
    loop {
        match rest.find("{{") {
            Some(open) => {
                outside.push_str(&rest[..open]);
                let after = &rest[open + 2..];
                match after.find("}}") {
                    Some(close) => rest = &after[close + 2..],
                    None => return Err(refuse("unbalanced '{{' without a closing '}}'")),
                }
            }
            None => {
                if rest.contains("}}") {
                    return Err(refuse("unbalanced '}}' without an opening '{{'"));
                }
                outside.push_str(rest);
                break;
            }
        }
    }
    for segment in pattern.split(['/', '\\']) {
        if segment.is_empty() {
            return Err(refuse(
                "empty path segment (leading, trailing or doubled separator)",
            ));
        }
        if segment == ".." || segment == "." {
            return Err(refuse("'.' and '..' segments are not allowed"));
        }
    }
    for segment in outside.split(['/', '\\']) {
        if segment
            .chars()
            .any(|c| matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
        {
            return Err(refuse(
                "characters < > : \" | ? * cannot appear in file names (outside {{…}} placeholders)",
            ));
        }
        if segment.ends_with('.') || segment.ends_with(' ') {
            return Err(refuse(
                "a name segment must not end with a dot or a space (Windows)",
            ));
        }
    }
    Ok(())
}

/// Format token shape (`markdown`, `html5`, `docx`…): lowercase
/// alphanumerics, `-`, `_`, `+` (extensions like `markdown+smart`
/// are NOT exposed, so `+` is rejected here on purpose).
pub fn validate_format_token(format: &str) -> Result<(), String> {
    if format.is_empty()
        || format.len() > 40
        || !format
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
    {
        return Err(format!("invalid format name: {format:?}"));
    }
    Ok(())
}

/// Input format *spec* as built by the backend (item 14): a valid
/// base token plus only the `+x_diagrams` / `+x_charts` suffixes
/// the diagrams/charts booleans add, each at most once, and only on
/// a Markdown-family base. This is the argv-level gate; the user
/// token gate above stays `+`-free, so extensions can only ever
/// come from those booleans, never from a format field.
pub fn validate_input_format_spec(spec: &str) -> Result<(), String> {
    let mut parts = spec.split('+');
    let base = parts.next().unwrap_or("");
    validate_format_token(base)?;
    let mut seen: Vec<&str> = Vec::new();
    for ext in parts {
        if !matches!(ext, "x_diagrams" | "x_charts") || seen.contains(&ext) {
            return Err(format!("invalid input format spec: {spec:?}"));
        }
        seen.push(ext);
    }
    if !seen.is_empty() && !crate::diagrams::supports_diagrams_charts(base) {
        return Err(format!(
            "diagrams/charts extensions need a Markdown-family input format, not {base}"
        ));
    }
    Ok(())
}

/// Metadata key shape: identifier-like (`title`, `author`, `pdf-css`
/// style keys with `-`/`_` after the first letter).
pub fn validate_metadata_key(key: &str) -> Result<(), String> {
    let mut chars = key.chars();
    let first_ok = chars.next().is_some_and(|c| c.is_ascii_alphabetic());
    if !first_ok
        || key.len() > 64
        || !key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(format!(
            "invalid metadata key {key:?}: use letters, digits, '-' and '_', starting with a letter"
        ));
    }
    Ok(())
}

/// One `--metadata=key=value` pair. The engine silently accepts
/// malformed pairs (verified v0.3.0: `=bad`, `bad key=v` are
/// ignored), so the app rejects them instead of pretending they
/// applied. Values: no control characters, bounded length.
pub fn validate_metadata_pair(pair: &str) -> Result<(), String> {
    let Some((key, value)) = pair.split_once('=') else {
        return Err(format!("metadata must be key=value, got {pair:?}"));
    };
    validate_metadata_key(key)?;
    if value.chars().count() > 500 || value.chars().any(|c| c.is_control()) {
        return Err(format!(
            "metadata value for {key:?} must be at most 500 characters with no control characters"
        ));
    }
    Ok(())
}

/// Extension of a reference-doc path when it is one of the formats
/// the engine actually styles from a reference doc (verified
/// v0.3.0: docx/pptx/odt apply it; other targets ignore it).
pub fn reference_doc_extension(path: &str) -> Option<String> {
    let ext = Path::new(path)
        .extension()?
        .to_string_lossy()
        .to_lowercase();
    matches!(ext.as_str(), "docx" | "pptx" | "odt").then_some(ext)
}

/// Validate the advanced convert options on a request at the submit
/// boundary, so an option the engine would silently ignore (preset
/// for HTML, embed-resources for Markdown, reference-doc for the
/// wrong format…) fails early with a clear message instead.
/// Value sets verified live against engine v0.3.0 (2026-12-10).
pub fn validate_convert_options(req: &crate::models::ConvertRequest) -> Result<(), String> {
    // Format fields are plain tokens; `+extensions` are built by
    // the backend from booleans only (item 14), never accepted here.
    validate_format_token(&req.from_format)?;
    validate_format_token(&req.to_format)?;
    crate::diagrams::validate_options(
        &req.from_format,
        req.diagrams,
        req.charts,
        req.chart_external_sources,
    )?;
    let pdf_only = |name: &str| -> Result<(), String> {
        if req.to_format != "pdf" {
            return Err(format!(
                "{name} is only available for PDF output, not {}",
                req.to_format
            ));
        }
        Ok(())
    };
    if let Some(preset) = &req.pdf_preset {
        pdf_only("pdf preset")?;
        enum_flag(
            "pdf-preset",
            Some(preset),
            &["article", "report", "book", "letter", "resume", "slides"],
        )?;
    }
    if let Some(standard) = &req.pdf_standard {
        pdf_only("pdf standard")?;
        enum_flag("pdf-standard", Some(standard), &["a-2b", "a-2u", "ua-1"])?;
    }
    if req.pdf_notes_endnotes {
        pdf_only("endnotes")?;
    }
    if let Some(mib) = req.pdf_max_image_mib {
        pdf_only("PDF image budget")?;
        if !(1..=4096).contains(&mib) {
            return Err(format!("PDF image budget must be 1–4096 MiB, got {mib}"));
        }
    }
    if let Some(depth) = req.toc_depth {
        if !(1..=6).contains(&depth) {
            return Err(format!("toc depth must be 1–6, got {depth}"));
        }
        if !req.toc {
            return Err("toc depth needs the table of contents turned on".to_string());
        }
    }
    let html_only = |name: &str| -> Result<(), String> {
        if !matches!(req.to_format.as_str(), "html" | "html5") {
            return Err(format!(
                "{name} is only available for HTML output, not {}",
                req.to_format
            ));
        }
        Ok(())
    };
    if req.embed_resources {
        html_only("embed resources")?;
    }
    if req.math_svg {
        html_only("math SVG")?;
    }
    if let Some(wrap) = &req.wrap {
        enum_flag("wrap", Some(wrap), &["auto", "none", "preserve"])?;
    }
    if let Some(eol) = &req.eol {
        enum_flag("eol", Some(eol), &["lf", "crlf", "native"])?;
    }
    if let Some(dpi) = req.dpi
        && !(1..=10_000).contains(&dpi)
    {
        return Err(format!("dpi must be between 1 and 10000, got {dpi}"));
    }
    if let Some(reference) = &req.reference_doc {
        let ext = reference_doc_extension(reference)
            .ok_or_else(|| "reference document must be a .docx, .pptx or .odt file".to_string())?;
        if ext != req.to_format {
            return Err(format!(
                "reference document is .{ext} but the output format is {}; \
                 pick a .{} reference document",
                req.to_format, req.to_format
            ));
        }
        validate_input_path(Path::new(reference))?;
    }
    if req.metadata.len() > 32 {
        return Err("at most 32 metadata entries are allowed".to_string());
    }
    let mut seen: Vec<&str> = Vec::new();
    for entry in &req.metadata {
        validate_metadata_pair(&format!("{}={}", entry.key, entry.value))?;
        // Duplicate keys make the engine drop the value entirely
        // (verified v0.3.0: two --metadata=title=… lose the title),
        // so reject instead of silently losing it.
        if seen.contains(&entry.key.as_str()) {
            return Err(format!("duplicate metadata key: {}", entry.key));
        }
        seen.push(&entry.key);
    }
    Ok(())
}

/// Maximum watermark length, in characters. The engine shrinks the font
/// for long text but does not wrap it, so very long text runs off the
/// page (verified against v0.3.0 with a 200-character watermark); 60
/// characters keeps a diagonal stamp readable on a normal page.
pub const MAX_WATERMARK_CHARS: usize = 60;

/// Validate watermark text for `--pdf-watermark=TEXT`. Returns the trimmed
/// text to pass to the engine. Rejects empty/whitespace-only text (the
/// engine errors on it too), over-long text, and control characters
/// (newlines/tabs have no meaning in a one-line diagonal stamp).
pub fn validate_watermark_text(text: &str) -> Result<String, String> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err("watermark text must not be empty".to_string());
    }
    if trimmed.chars().count() > MAX_WATERMARK_CHARS {
        return Err(format!(
            "watermark text must be at most {MAX_WATERMARK_CHARS} characters"
        ));
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return Err("watermark text must not contain control characters".to_string());
    }
    Ok(trimmed.to_string())
}

/// Build the engine `--pdf-bates=SPEC` value for a page-number style and
/// start. Verified v0.3.0 semantics: SPEC is an optional prefix plus a
/// trailing integer; the integer is the first page's number, increments
/// per page, and its digit count is the zero-pad width (001, 002, ...;
/// 9 is followed by 10). There is no total-pages placeholder — a spec
/// like "1 / 8" increments the trailing 8 — and Arabic-Indic digits are
/// rejected by the engine, so neither is offered.
pub fn page_number_spec(style: &str, start: u32) -> Result<String, String> {
    if !(1..=999_999).contains(&start) {
        return Err("page numbers must start between 1 and 999999".to_string());
    }
    match style {
        "plain" => Ok(start.to_string()),
        "page" => Ok(format!("Page {start}")),
        "arabic" => Ok(format!("\u{635}\u{641}\u{62d}\u{629} {start}")),
        "padded" => Ok(format!("{start:03}")),
        other => Err(format!("unknown page-number style: {other}")),
    }
}

/// Validate a `--pdf-bates=SPEC` value. Only the shapes
/// [`page_number_spec`] can produce are allowed through the allowlist:
/// digits, optionally zero-padded, with an optional "Page " / Arabic
/// prefix. Arbitrary Bates prefixes are not exposed by this app.
pub fn validate_bates_spec(spec: &str) -> Result<(), String> {
    let digits = spec
        .strip_prefix("Page ")
        .or_else(|| spec.strip_prefix("\u{635}\u{641}\u{62d}\u{629} "))
        .unwrap_or(spec);
    if digits.is_empty()
        || digits.len() > 6
        || !digits.bytes().all(|b| b.is_ascii_digit())
        || digits.parse::<u32>().map(|n| n == 0).unwrap_or(true)
    {
        return Err(format!(
            "invalid --pdf-bates spec {spec:?}: expected page numbers such as 1, Page 1, or 001"
        ));
    }
    Ok(())
}

/// Absolute-path check for flag values that arrive as strings
/// (`--data-dir=…`): Unix `/…`, Windows `C:\…` / `C:/…`, or UNC `\\…`.
/// NUL bytes are always rejected.
pub fn is_absolute_path_value(value: &str) -> bool {
    if value.is_empty() || value.contains('\0') {
        return false;
    }
    if value.starts_with('/') || value.starts_with("\\\\") {
        return true;
    }
    let bytes = value.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
}

/// Category gate for the deep-tool subcommands (D). `argv[0]` is the
/// subcommand; positional paths are skipped (path checks live in the
/// ops), every flag must be in the command's set with a valid value.
/// Value rules reuse [`validate_flag`] on the `--name=value` form so
/// there is one definition per flag.
fn validate_deep_category(command: &str, argv: &[String]) -> Result<(), String> {
    // (flag name, takes a value)
    let allowed: &[(&str, bool)] = match command {
        "redact" => &[
            ("profile", true),
            ("scrub-metadata", false),
            ("term", true),
            ("pattern", true),
            ("ignore-case", false),
            ("report", true),
            ("dry-run", false),
            ("verify", false),
            ("output", true),
            ("compat", true),
        ],
        "diff" => &[
            ("to", true),
            ("author", true),
            ("date", true),
            ("no-word-level", false),
            ("stats", false),
            ("exit-code", false),
            ("output", true),
            ("compat", true),
        ],
        "lint" => &[
            ("diagnostics", true),
            ("disable", true),
            ("fail-on", true),
            ("no-config", false),
            ("compat", true),
        ],
        "fmt" => &[
            ("check", false),
            ("columns", true),
            ("wrap", true),
            ("compat", true),
        ],
        // inspect
        _ => &[
            ("extensions", false),
            ("meta", false),
            ("ast", false),
            ("json", false),
            ("compat", true),
        ],
    };
    let mut i = 1;
    while i < argv.len() {
        let arg = &argv[i];
        // Short flags this app builds: -o PATH (redact/diff), -t FMT (diff).
        if arg == "-o" || arg == "-t" {
            let name = if arg == "-o" { "output" } else { "to" };
            if !allowed.iter().any(|(n, _)| *n == name) {
                return Err(format!("flag {arg} is not allowed for {command}; refusing"));
            }
            let value = argv
                .get(i + 1)
                .ok_or_else(|| format!("{command} {arg} requires a value"))?;
            if name == "to" {
                validate_diff_format(value)?;
            }
            i += 2;
            continue;
        }
        if !arg.starts_with('-') || arg == "-" {
            i += 1; // positional path
            continue;
        }
        let Some(long) = arg.strip_prefix("--") else {
            return Err(format!("flag {arg} is not allowed for {command}; refusing"));
        };
        let (name, inline) = match long.split_once('=') {
            Some((n, v)) => (n, Some(v.to_string())),
            None => (long, None),
        };
        if FORBIDDEN_FLAGS.contains(&name) {
            // Keep the named-reason rejection (A1 regression test):
            // a forbidden flag is forbidden in every category.
            return validate_flag(arg);
        }
        let Some((_, takes_value)) = allowed.iter().find(|(n, _)| *n == name) else {
            return Err(format!(
                "flag --{name} is not allowed for {command}; refusing"
            ));
        };
        if *takes_value {
            // Inline =value, or the separate-token form the older
            // metadata argv uses (--profile metadata). The value
            // token is consumed so a value starting with '-' (a
            // redact term like "-secret") is not read as a flag.
            let (value, advance) = match &inline {
                Some(v) => (v.clone(), 1),
                // Only the legacy `--profile metadata` separate form
                // is accepted; every other value flag must use
                // `--name=value`, so a missing value can never
                // swallow the next flag as its value.
                None if name == "profile" => (
                    argv.get(i + 1)
                        .cloned()
                        .ok_or_else(|| format!("{command} --{name} requires a value"))?,
                    2,
                ),
                None => {
                    return Err(format!(
                        "{command} --{name} requires the --{name}=value form; refusing"
                    ));
                }
            };
            match name {
                // Redact profiles only; weavon.yaml profile names
                // belong to the build category (item 10).
                "profile" if command == "redact" => enum_flag(
                    "profile",
                    Some(&value),
                    &["pii", "secrets", "metadata", "all"],
                )?,
                "output" => {} // path validated by the op, not here
                "to" => validate_diff_format(&value)?,
                "fail-on" => enum_flag("fail-on", Some(&value), &["error", "warning", "never"])?,
                _ => validate_flag(&format!("--{name}={value}"))?,
            }
            i += advance;
        } else {
            if inline.is_some() {
                return Err(format!(
                    "only bare --{name} is allowed for {command}; refusing"
                ));
            }
            validate_flag(arg)?;
            i += 1;
        }
    }
    Ok(())
}

/// Split an engine `--ocr CMD` string the way the engine does
/// (verified live v0.3.0): whitespace separates tokens, double or
/// single quotes group a token containing spaces, and there is NO
/// shell — `|`, `;` and `$(…)` are literal argument text, never
/// operators. Returns `None` on an unterminated quote.
pub fn split_ocr_command(cmd: &str) -> Option<Vec<String>> {
    let mut tokens: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    for ch in cmd.chars() {
        match quote {
            Some(q) => {
                if ch == q {
                    quote = None;
                } else {
                    current.push(ch);
                }
            }
            None if ch == '"' || ch == '\'' => {
                quote = Some(ch);
                started = true;
            }
            None if ch.is_whitespace() => {
                if started || !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            None => current.push(ch),
        }
    }
    if quote.is_some() {
        return None;
    }
    if started || !current.is_empty() {
        tokens.push(current);
    }
    Some(tokens)
}

/// The ONE legal `--ocr` value: the fixed command this backend
/// builds for scanned-PDF OCR (item 8),
/// `"<absolute helper exe>" --weavon-ocr-page --lang <spec>
/// --tesseract "<absolute tesseract path>"`. The helper is this
/// app's own binary in its hidden OCR-page mode (the Tauri layer
/// passes `current_exe`; the request DTO has no command field, so
/// the UI can never supply one), the language is a short Tesseract
/// spec, and the Tesseract path is the detected install. Anything
/// else — extra tokens, a relative path, a different program name
/// for Tesseract, shell metacharacters — is refused.
pub fn validate_ocr_command(cmd: &str) -> Result<(), String> {
    let refuse = |why: &str| -> String {
        format!(
            "refusing --ocr command ({why}): only the backend-built fixed OCR command is allowed"
        )
    };
    if cmd.chars().any(|c| c.is_control()) {
        return Err(refuse("control characters"));
    }
    let tokens = split_ocr_command(cmd).ok_or_else(|| refuse("unterminated quote"))?;
    if tokens.len() != 6 {
        return Err(refuse("unexpected token count"));
    }
    let (exe, mode, lang_flag, lang, tess_flag, tess) = (
        &tokens[0], &tokens[1], &tokens[2], &tokens[3], &tokens[4], &tokens[5],
    );
    if !is_absolute_path_value(exe) || exe.contains('"') {
        return Err(refuse("helper path is not absolute"));
    }
    if mode != "--weavon-ocr-page" || lang_flag != "--lang" || tess_flag != "--tesseract" {
        return Err(refuse("unexpected fixed arguments"));
    }
    // Language spec: `ara`, `eng`, `ara+eng` — same charset the OCR
    // module validates against installed tessdata before building.
    if lang.is_empty()
        || lang.len() > 64
        || !lang
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'+')
        || lang.starts_with('+')
        || lang.ends_with('+')
        || lang.contains("++")
    {
        return Err(refuse("invalid OCR language spec"));
    }
    if !is_absolute_path_value(tess) || tess.contains('"') {
        return Err(refuse("tesseract path is not absolute"));
    }
    let tess_name = tess
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if tess_name != "tesseract" && tess_name != "tesseract.exe" {
        return Err(refuse("OCR program is not tesseract"));
    }
    Ok(())
}

/// Category gate for `extract` (item 8). Only the shapes this app
/// builds: one positional input, `--from=FORMAT`, `--to=` one of
/// markdown|llm-markdown|json, bare `--clean` / `--main-content`,
/// the fixed-shape `--ocr CMD`, and hardening's `--compat=native`.
/// Verified live v0.3.0: extract rejects `--no-config`, `--offline`
/// and `--diagnostics` with exit 6 (offline rides on
/// `WEAVON_OFFLINE=1`), and URL input needs `--allow-network`,
/// which stays forbidden — so extract can never fetch the network.
fn validate_extract_category(argv: &[String]) -> Result<(), String> {
    let mut inputs = 0usize;
    let mut i = 1;
    while i < argv.len() {
        let arg = &argv[i];
        if !arg.starts_with('-') || arg == "-" {
            inputs += 1;
            i += 1;
            continue;
        }
        if arg == "--ocr" {
            let cmd = argv
                .get(i + 1)
                .ok_or_else(|| "extract --ocr requires a command".to_string())?;
            validate_ocr_command(cmd)?;
            i += 2;
            continue;
        }
        let Some(long) = arg.strip_prefix("--") else {
            return Err(format!("flag {arg} is not allowed for extract; refusing"));
        };
        let (name, inline) = match long.split_once('=') {
            Some((n, v)) => (n, Some(v)),
            None => (long, None),
        };
        match name {
            "from" => {
                let v = inline.ok_or("extract --from requires the --from=FORMAT form")?;
                validate_format_token(v)?;
            }
            "to" => {
                let v = inline.ok_or("extract --to requires the --to=FORMAT form")?;
                if !matches!(v, "markdown" | "llm-markdown" | "json") {
                    return Err(format!(
                        "extract output format must be markdown, llm-markdown or json, got {v}"
                    ));
                }
            }
            "clean" | "main-content" => {
                if inline.is_some() {
                    return Err(format!(
                        "only bare --{name} is allowed for extract; refusing"
                    ));
                }
            }
            "compat" => {
                if inline != Some("native") {
                    return Err("only --compat=native is allowed".to_string());
                }
            }
            other => {
                return Err(format!(
                    "flag --{other} is not allowed for extract; refusing"
                ));
            }
        }
        i += 1;
    }
    if inputs != 1 {
        return Err(format!(
            "extract requires exactly one input file, got {inputs}"
        ));
    }
    Ok(())
}

/// Category gate for mail merge (item 9). Only the one argv shape
/// this app builds (`argv::mail_merge_argv` + hardening):
///
/// `merge TEMPLATE --data=ABS --output-dir=ABS [--data-format=FMT]
/// [--sheet=S] [--range=A1:B2] [--filename=PATTERN] [-f FROM]
/// -t TO [--pdf-engine=embedded] [--pdf-preset=P]
/// [--pdf-standard=S] [--template=ABS] [--css=ABS.css]
/// [--standalone] [--strict] --keep-going [--dry-run] --sandbox
/// --json --compat=native`
///
/// `--sandbox`, `--keep-going` and `--json` are mandatory (the
/// sandbox blocks external processes/network/filesystem reads and
/// external PDF engines — verified live; keep-going makes the
/// dry-run preview list every row error; JSON is the report the UI
/// renders). Merge rejects `--no-config`/`--offline`/
/// `--diagnostics`/`--data-dir` with exit 6 (verified live), so
/// hardening appends `--compat=native` only and offline rides on
/// `WEAVON_OFFLINE=1`. Everything else — `--jobs`, `-s`, a `--css`
/// URL, duplicate flags — is refused even when generally
/// allowlisted for other commands.
fn validate_mail_merge_category(argv: &[String]) -> Result<(), String> {
    let mut inputs = 0usize;
    let mut seen: Vec<String> = Vec::new();
    let mut data_path: Option<String> = None;
    let mut data_format: Option<String> = None;
    let mut to_format: Option<String> = None;
    let mut pdf_flags: Vec<String> = Vec::new();
    let mut i = 1;
    while i < argv.len() {
        let arg = &argv[i];
        if !arg.starts_with('-') || arg == "-" {
            inputs += 1;
            i += 1;
            continue;
        }
        // Short flags: only `-f FROM` / `-t TO` separate-token forms
        // (the `-t=TO` glued form is an engine parse error — it reads
        // the format as `=TO`, verified live — so it is refused).
        if arg == "-f" || arg == "-t" {
            let name = if arg == "-f" { "from" } else { "to" };
            if seen.iter().any(|s| s == name) {
                return Err(format!("duplicate flag {arg} for merge; refusing"));
            }
            seen.push(name.to_string());
            let value = argv
                .get(i + 1)
                .ok_or_else(|| format!("merge {arg} requires a format"))?;
            validate_format_token(value)?;
            if name == "to" {
                to_format = Some(value.clone());
            }
            i += 2;
            continue;
        }
        let Some(long) = arg.strip_prefix("--") else {
            return Err(format!("flag {arg} is not allowed for merge; refusing"));
        };
        let (name, inline) = match long.split_once('=') {
            Some((n, v)) => (n, Some(v.to_string())),
            None => (long, None),
        };
        if FORBIDDEN_FLAGS.contains(&name) {
            return validate_flag(arg);
        }
        if seen.iter().any(|s| s == name) {
            return Err(format!("duplicate flag --{name} for merge; refusing"));
        }
        match name {
            // Value flags, =value form only, values checked by the
            // one definition in validate_flag (plus the merge-only
            // narrowing below).
            "data" | "data-format" | "sheet" | "range" | "filename" | "css" | "pdf-engine"
            | "pdf-preset" | "pdf-standard" | "compat" => {
                let value = inline.ok_or_else(|| {
                    format!("merge --{name} requires the --{name}=value form; refusing")
                })?;
                validate_flag(&format!("--{name}={value}"))?;
                match name {
                    "data" => data_path = Some(value),
                    "data-format" => data_format = Some(value),
                    "pdf-engine" | "pdf-preset" | "pdf-standard" => {
                        pdf_flags.push(name.to_string())
                    }
                    _ => {}
                }
            }
            "output-dir" => {
                let value = inline.ok_or(
                    "merge --output-dir requires the --output-dir=<absolute path> form; refusing",
                )?;
                if !is_absolute_path_value(&value) {
                    return Err("merge --output-dir must be an absolute path; refusing".to_string());
                }
            }
            "template" => {
                // Layout template: a local file, absolute path only.
                // (The init subcommand's `--template paper` name form
                // is a different category and never reaches here.)
                let value = inline.ok_or(
                    "merge --template requires the --template=<absolute path> form; refusing",
                )?;
                if !is_absolute_path_value(&value) {
                    return Err(
                        "merge --template must be an absolute local path; refusing".to_string()
                    );
                }
            }
            // Bare booleans only.
            "standalone" | "strict" | "keep-going" | "dry-run" | "sandbox" | "json" => {
                if inline.is_some() {
                    return Err(format!("only bare --{name} is allowed for merge; refusing"));
                }
            }
            other => {
                return Err(format!("flag --{other} is not allowed for merge; refusing"));
            }
        }
        seen.push(name.to_string());
        i += 1;
    }
    if inputs != 1 {
        return Err(format!(
            "merge requires exactly one template file, got {inputs}"
        ));
    }
    for required in ["data", "output-dir", "to", "sandbox", "keep-going", "json"] {
        if !seen.iter().any(|s| s == required) {
            return Err(format!("merge requires --{required}; refusing"));
        }
    }
    // Sheet/range are XLSX-only (the engine exits 6 otherwise,
    // verified live): the effective data format is the override when
    // present, else the data file extension.
    if seen.iter().any(|s| s == "sheet" || s == "range") {
        let effective = data_format.clone().or_else(|| {
            data_path.as_deref().and_then(|p| {
                Path::new(p)
                    .extension()
                    .map(|e| e.to_string_lossy().to_lowercase())
            })
        });
        if effective.as_deref() != Some("xlsx") {
            return Err("merge --sheet/--range apply to XLSX data only; refusing".to_string());
        }
    }
    // PDF options only with PDF output (the engine would ignore or
    // misapply them elsewhere; the UI disables them the same way).
    if !pdf_flags.is_empty() && to_format.as_deref() != Some("pdf") {
        return Err(format!(
            "merge {} applies to PDF output only; refusing",
            pdf_flags
                .iter()
                .map(|f| format!("--{f}"))
                .collect::<Vec<_>>()
                .join("/")
        ));
    }
    Ok(())
}

/// diff output formats (verified live v0.3.0): exactly the six the
/// engine documents for `diff -t`.
pub fn validate_diff_format(format: &str) -> Result<(), String> {
    if matches!(
        format,
        "criticmarkup" | "html" | "markdown" | "docx" | "json" | "pdf"
    ) {
        Ok(())
    } else {
        Err(format!(
            "diff format must be criticmarkup, html, markdown, docx, json or pdf, got {format}"
        ))
    }
}

/// Category gate for `build` (item 10). Only the argv shapes this
/// app builds (`argv::build_argv`, `argv::llms_build_argv`,
/// `argv::project_build_argv` + hardening):
///
/// `build [INPUTS…] --output-dir=ABS [-t FMT] [-f FMT] [-s]
/// [--target=pdf,epub] [--profile=NAME]
/// --config=ABS.yaml [-j N] [--keep-going]
/// [--emit-llms-txt] [--clean-markup] [--clean-output]
/// [--main-content] [--no-cache | --cache-dir=ABS] [--verbose]
/// [--no-config] [--offline] [--diagnostics=json]
/// [--data-dir=ABS] --compat=native`
///
/// Trust rules enforced by SHAPE here (the recorded-grant check
/// itself lives in `project::verify_trusted`, the only constructor
/// of the token the argv builder requires):
/// - `--target` (book) and `--profile` require `--config=` in
///   the same argv: a discovered untrusted config can never drive
///   a build, and hardening's `--no-config` (which would silently
///   kill profiles/book mode) cannot combine with `--config` or
///   with `--profile`. (Upstream removed `--trust-config` in
///   v0.3.1; `--config` alone is full trust for one run.)
///
/// Engine-verified combinations refused here instead of exit 6:
/// book `--target` with inputs / `-t` / `-s` / `--main-content` /
/// `--emit-llms-txt` / `--clean-markup` / `--data-dir` (book mode
/// rejects `--data-dir` as unknown — the Arabic font pack cannot
/// be injected into book PDFs), and `--cache-dir` + `--no-cache`.
/// The legacy ambiguous `--clean` is refused; builders emit the
/// explicit `--clean-output` / `--clean-markup`.
fn validate_build_category(argv: &[String]) -> Result<(), String> {
    let mut inputs = 0usize;
    let mut seen: Vec<String> = Vec::new();
    let mut i = 1;
    while i < argv.len() {
        let arg = &argv[i];
        if !arg.starts_with('-') || arg == "-" {
            if !is_absolute_path_value(arg) {
                return Err(format!(
                    "build input {arg:?} must be an absolute path; refusing"
                ));
            }
            inputs += 1;
            i += 1;
            continue;
        }
        // Short flags this app builds: -t/-f FORMAT, -j N, -s.
        if matches!(arg.as_str(), "-t" | "-f" | "-j") {
            let name = match arg.as_str() {
                "-t" => "to",
                "-f" => "from",
                _ => "jobs",
            };
            if seen.iter().any(|s| s == name) {
                return Err(format!("duplicate flag {arg} for build; refusing"));
            }
            let value = argv
                .get(i + 1)
                .ok_or_else(|| format!("build {arg} requires a value"))?;
            if name == "jobs" {
                validate_jobs_value(value)?;
            } else {
                validate_format_token(value)?;
            }
            seen.push(name.to_string());
            i += 2;
            continue;
        }
        if arg == "-s" {
            if seen.iter().any(|s| s == "standalone") {
                return Err("duplicate flag -s for build; refusing".to_string());
            }
            seen.push("standalone".to_string());
            i += 1;
            continue;
        }
        let Some(long) = arg.strip_prefix("--") else {
            return Err(format!("flag {arg} is not allowed for build; refusing"));
        };
        let (name, inline) = match long.split_once('=') {
            Some((n, v)) => (n, Some(v.to_string())),
            None => (long, None),
        };
        if FORBIDDEN_FLAGS.contains(&name) {
            return validate_flag(arg);
        }
        // --target may repeat (engine accepts repeats/commas); every
        // other flag is single-occurrence in the shapes we build.
        if name != "target" && seen.iter().any(|s| s == name) {
            return Err(format!("duplicate flag --{name} for build; refusing"));
        }
        match name {
            // Value flags, =value form only, values checked by the
            // one definition in validate_flag.
            "target" | "profile" | "config" | "cache-dir" | "data-dir" | "compat"
            | "diagnostics" => {
                let value = inline.ok_or_else(|| {
                    format!("build --{name} requires the --{name}=value form; refusing")
                })?;
                validate_flag(&format!("--{name}={value}"))?;
            }
            "output-dir" => {
                let value = match &inline {
                    Some(v) => v.clone(),
                    None => argv
                        .get(i + 1)
                        .cloned()
                        .ok_or("build --output-dir requires a value")?,
                };
                if !is_absolute_path_value(&value) {
                    return Err("build --output-dir must be an absolute path; refusing".into());
                }
                if inline.is_none() {
                    i += 1;
                }
            }
            "from" | "to" => {
                let value = inline
                    .ok_or_else(|| format!("build --{name} requires the --{name}=value form"))?;
                validate_format_token(&value)?;
            }
            "jobs" => {
                let value = inline.ok_or("build --jobs requires the --jobs=N form")?;
                validate_jobs_value(&value)?;
            }
            "standalone" | "keep-going" | "emit-llms-txt" | "clean-markup" | "clean-output"
            | "main-content" | "no-cache" | "verbose" | "no-config" | "offline" => {
                if inline.is_some() {
                    return Err(format!("only bare --{name} is allowed for build; refusing"));
                }
            }
            other => {
                return Err(format!("flag --{other} is not allowed for build; refusing"));
            }
        }
        seen.push(name.to_string());
        i += 1;
    }
    let has = |name: &str| seen.iter().any(|s| s == name);
    if !has("output-dir") {
        return Err("build requires --output-dir; refusing".to_string());
    }
    let trusted_shape = has("config");
    if has("no-config") && (trusted_shape || has("profile") || has("target")) {
        return Err("--no-config cannot combine with --config/--profile/--target; refusing".into());
    }
    if (has("target") || has("profile")) && !trusted_shape {
        return Err(
            "build --target/--profile requires a trusted config (--config after an explicit trust grant); refusing"
                .into(),
        );
    }
    if has("target") {
        if inputs > 0 {
            return Err(
                "book build (--target) takes chapters from weavon.yaml, not explicit inputs; refusing"
                    .into(),
            );
        }
        for incompatible in [
            "to",
            "standalone",
            "main-content",
            "emit-llms-txt",
            "clean-markup",
            "data-dir",
        ] {
            if has(incompatible) {
                return Err(format!(
                    "book build (--target) cannot combine with --{incompatible} (engine exit 6); refusing"
                ));
            }
        }
    } else if inputs == 0 {
        return Err("batch/profile build requires at least one input; refusing".into());
    }
    if has("cache-dir") && has("no-cache") {
        return Err("--cache-dir and --no-cache cannot combine; refusing".into());
    }
    Ok(())
}

fn validate_jobs_value(value: &str) -> Result<(), String> {
    match value.parse::<u32>() {
        Ok(n) if (1..=32).contains(&n) => Ok(()),
        _ => Err(format!("only --jobs=1..32 is allowed, got {value:?}")),
    }
}

/// Category gate for live watch (item 11). Only the shape
/// `argv::watch_argv` builds, plus hardening: exactly one input
/// positional, `-o` output (never `-`, never `--output-dir`),
/// `-f`/`-t` format tokens, `--interval=MS`, `-s`, and the full
/// hardening set watch accepts (verified live v0.3.0).
/// `--once`/`--max-rebuilds`/`--trust-config`/`--profile`/
/// `--config`/`--open`/`--port`/`--format` are refused here even
/// where generally allowlisted.
fn validate_watch_category(argv: &[String]) -> Result<(), String> {
    let mut positionals = 0;
    let mut seen_output = false;
    let mut i = 1;
    while i < argv.len() {
        let arg = &argv[i];
        let (name, inline) = match arg.strip_prefix("--") {
            Some(long) => match long.split_once('=') {
                Some((n, v)) => (n.to_string(), Some(v.to_string())),
                None => (long.to_string(), None),
            },
            None if matches!(arg.as_str(), "-o" | "-f" | "-t" | "-s") => {
                (arg[1..].to_string(), None)
            }
            None if arg.starts_with('-') && arg.len() > 1 => {
                return Err(format!("flag {arg} is not allowed for watch; refusing"));
            }
            None => {
                positionals += 1;
                i += 1;
                continue;
            }
        };
        // Arity is explicit (CORE-1): bare flags consume NOTHING.
        // Treating the next token as their value let a forbidden
        // flag hide behind --no-config/--offline/--standalone.
        let (value, advance) = match &inline {
            Some(v) => (Some(v.clone()), 1),
            None if matches!(name.as_str(), "s" | "standalone" | "no-config" | "offline") => {
                (None, 1)
            }
            None => (argv.get(i + 1).cloned(), 2),
        };
        match name.as_str() {
            "o" | "output" => {
                let v = value.ok_or("watch requires -o OUTPUT")?;
                if v == "-" || !is_absolute_path_value(&v) {
                    return Err("watch output must be an absolute file path, never -".to_string());
                }
                seen_output = true;
            }
            "f" | "from" | "t" | "to" => {
                let v = value.ok_or("watch -f/-t requires a format")?;
                validate_format_token(&v)?;
            }
            "interval" => {
                validate_flag(&format!(
                    "--interval={}",
                    value.as_deref().unwrap_or_default()
                ))?;
            }
            "s" | "standalone" => {
                if inline.is_some() {
                    return Err("only bare -s/--standalone is allowed for watch".to_string());
                }
            }
            "compat" => {
                if value.as_deref() != Some("native") {
                    return Err("only --compat=native is allowed".to_string());
                }
            }
            "no-config" | "offline" => {
                if inline.is_some() {
                    return Err(format!("only bare --{name} is allowed"));
                }
            }
            "diagnostics" => {
                if value.as_deref() != Some("json") {
                    return Err("only --diagnostics=json is allowed for watch".to_string());
                }
            }
            "data-dir" => {
                validate_flag(&format!(
                    "--data-dir={}",
                    value.as_deref().unwrap_or_default()
                ))?;
            }
            other => {
                return Err(format!("flag --{other} is not allowed for watch; refusing"));
            }
        }
        i += advance;
    }
    if positionals != 1 {
        return Err("watch requires exactly one input file".to_string());
    }
    if !seen_output {
        return Err("watch requires -o OUTPUT".to_string());
    }
    Ok(())
}

/// Category gate for live preview (item 11). Only the shape
/// `argv::preview_argv` builds, plus `--compat=native` (the one
/// hardening flag preview accepts; the rest exit 6, verified
/// live): exactly one input positional, `-f` format token,
/// `--format=html|pdf|slides`, `--port=0`. `--open` is refused:
/// the app opens the validated loopback URL itself.
fn validate_preview_category(argv: &[String]) -> Result<(), String> {
    let mut positionals = 0;
    let mut seen_format = false;
    let mut seen_port = false;
    let mut i = 1;
    while i < argv.len() {
        let arg = &argv[i];
        let (name, inline) = match arg.strip_prefix("--") {
            Some(long) => match long.split_once('=') {
                Some((n, v)) => (n.to_string(), Some(v.to_string())),
                None => (long.to_string(), None),
            },
            None if arg == "-f" => ("f".to_string(), None),
            None if arg.starts_with('-') && arg.len() > 1 => {
                return Err(format!("flag {arg} is not allowed for preview; refusing"));
            }
            None => {
                positionals += 1;
                i += 1;
                continue;
            }
        };
        let (value, advance) = match &inline {
            Some(v) => (Some(v.clone()), 1),
            None => (argv.get(i + 1).cloned(), 2),
        };
        match name.as_str() {
            "f" | "from" => {
                let v = value.ok_or("preview -f requires a format")?;
                validate_format_token(&v)?;
            }
            "format" => {
                enum_flag("format", value.as_deref(), &["html", "pdf", "slides"])?;
                seen_format = true;
            }
            "port" => {
                if value.as_deref() != Some("0") {
                    return Err("only --port=0 is allowed for preview".to_string());
                }
                seen_port = true;
            }
            "compat" => {
                if value.as_deref() != Some("native") {
                    return Err("only --compat=native is allowed".to_string());
                }
            }
            other => {
                return Err(format!(
                    "flag --{other} is not allowed for preview; refusing"
                ));
            }
        }
        i += advance;
    }
    if positionals != 1 {
        return Err("preview requires exactly one input file".to_string());
    }
    if !seen_format || !seen_port {
        return Err("preview requires --format=html|pdf|slides and --port=0".to_string());
    }
    Ok(())
}

/// Cross-flag rules for deep citeproc (item 13), checked on the
/// default-conversion path (the only argv shape that may carry these
/// flags — category gates reject them everywhere else, and this
/// helper rejects them for the remaining subcommands):
/// - `--resolve-citations` and `--citations-lockfile` only together,
///   and only with `--citeproc` (the app always pairs them; resolving
///   without rendering would fetch/write for nothing).
/// - No duplicates except `--bibliography`, which the engine merges
///   across repeats (verified live v0.3.0: two .bib files both
///   resolve) — capped at 16 files.
/// - Bibliography/CSL values are absolute local paths with the
///   expected extension, in separate or `=` form. A URL bibliography
///   is refused here even though the engine could fetch one.
fn validate_citation_flags(argv: &[String]) -> Result<(), String> {
    let first = argv.first().map(String::as_str).unwrap_or("");
    let mut citeproc = 0usize;
    let mut resolve = 0usize;
    let mut lockfile = 0usize;
    let mut bibliography = 0usize;
    let mut csl = 0usize;
    let mut i = 0;
    while i < argv.len() {
        let arg = &argv[i];
        let Some(long) = arg.strip_prefix("--") else {
            i += 1;
            continue;
        };
        let (name, inline) = match long.split_once('=') {
            Some((n, v)) => (n, Some(v.to_string())),
            None => (long, None),
        };
        match name {
            "citeproc" | "resolve-citations" | "citations-lockfile" | "bibliography" | "csl" => {
                if first != "convert"
                    && matches!(
                        first,
                        "chunk"
                            | "diff"
                            | "lint"
                            | "fmt"
                            | "inspect"
                            | "init"
                            | "redact"
                            | "doctor"
                            | "setup"
                            | "audit"
                            | "extract"
                            | "merge"
                            | "build"
                            | "watch"
                            | "preview"
                    )
                {
                    return Err(format!(
                        "flag --{name} is only allowed for conversion; refusing"
                    ));
                }
                match name {
                    "citeproc" => citeproc += 1,
                    "resolve-citations" => resolve += 1,
                    "citations-lockfile" => lockfile += 1,
                    "csl" => csl += 1,
                    _ => bibliography += 1,
                }
                if matches!(name, "bibliography" | "csl") {
                    let value = match &inline {
                        Some(v) => v.clone(),
                        None => argv
                            .get(i + 1)
                            .cloned()
                            .ok_or_else(|| format!("--{name} requires a path value"))?,
                    };
                    let extensions: &[&str] = if name == "csl" {
                        &["csl"]
                    } else {
                        &["bib", "bibtex", "json", "yaml", "yml"]
                    };
                    let ok = is_absolute_path_value(&value)
                        && Path::new(&value)
                            .extension()
                            .is_some_and(|e| extensions.iter().any(|x| e.eq_ignore_ascii_case(x)));
                    if !ok {
                        return Err(format!(
                            "only --{name}=<absolute local .{} path> is allowed; URLs are refused",
                            extensions.join("/.")
                        ));
                    }
                    if inline.is_none() {
                        i += 1;
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }
    if citeproc > 1 || resolve > 1 || lockfile > 1 || csl > 1 {
        return Err(
            "duplicate --citeproc/--resolve-citations/--citations-lockfile/--csl; refusing"
                .to_string(),
        );
    }
    if bibliography > 16 {
        return Err("at most 16 --bibliography files are allowed; refusing".to_string());
    }
    if resolve > 0 && lockfile == 0 {
        return Err(
            "--resolve-citations requires --citations-lockfile=<absolute .json path>; refusing"
                .to_string(),
        );
    }
    if lockfile > 0 && resolve == 0 {
        return Err(
            "--citations-lockfile requires --resolve-citations=lockfile|update; refusing"
                .to_string(),
        );
    }
    if resolve > 0 && citeproc == 0 {
        return Err("--resolve-citations requires --citeproc; refusing".to_string());
    }
    Ok(())
}

/// Validate a whole argv slice: every token starting with `-` must pass
/// [`validate_flag`]. Also rejects a bare `--` separator being smuggled in
/// as a flag value (positional args after `--` are not used by this app).
pub fn validate_argv(argv: &[String]) -> Result<(), String> {
    // Audit category (C): `weavon audit INPUT --to FORMAT
    // [--from FORMAT] --format=json --fail-on=LEVEL --compat=native`
    // is the only shape this app runs. Verified live v0.3.0: audit
    // accepts --compat only from the hardening set (--no-config /
    // --offline / --diagnostics exit 6), so those — and every other
    // generally-allowlisted flag — are rejected here even though
    // they pass validate_flag for other commands.
    if argv.first().map(String::as_str) == Some("audit") {
        let mut seen_to = false;
        let mut i = 1;
        while i < argv.len() {
            let arg = &argv[i];
            let (name, inline) = match arg.strip_prefix("--") {
                Some(long) => match long.split_once('=') {
                    Some((n, v)) => (n, Some(v.to_string())),
                    None => (long, None),
                },
                None if arg == "-t" || arg == "-f" => (&arg[1..], None),
                None if arg.starts_with('-') && arg.len() > 1 => {
                    return Err(format!("flag {arg} is not allowed for audit; refusing"));
                }
                None => {
                    i += 1;
                    continue;
                }
            };
            // Value: inline =value, else the next token.
            let (value, advance) = match &inline {
                Some(v) => (Some(v.clone()), 1),
                None => (argv.get(i + 1).cloned(), 2),
            };
            match name {
                "to" | "t" => {
                    let v = value.ok_or("audit requires --to FORMAT")?;
                    validate_format_token(&v)?;
                    seen_to = true;
                }
                "from" | "f" => {
                    let v = value.ok_or("audit --from requires a format")?;
                    validate_format_token(&v)?;
                }
                "format" => {
                    if value.as_deref() != Some("json") {
                        return Err("only --format=json is allowed for audit".to_string());
                    }
                }
                "fail-on" => {
                    enum_flag(
                        "fail-on",
                        value.as_deref(),
                        &["dropped", "degraded", "any", "never"],
                    )?;
                }
                "compat" => {
                    if value.as_deref() != Some("native") {
                        return Err("only --compat=native is allowed".to_string());
                    }
                }
                other => {
                    return Err(format!("flag --{other} is not allowed for audit; refusing"));
                }
            }
            i += advance;
        }
        if !seen_to {
            return Err("audit requires --to FORMAT".to_string());
        }
        return Ok(());
    }
    // Deep-tool categories (D), same pattern as audit: each of
    // redact/diff/lint/fmt/inspect accepts ONLY the flag shapes this
    // app actually builds (verified live v0.3.0), even when a flag
    // is generally allowlisted for conversion. In particular
    // `fmt --write`/`-w` is refused here: the preview never writes.
    if let Some(command) = argv.first().map(String::as_str)
        && matches!(command, "redact" | "diff" | "lint" | "fmt" | "inspect")
    {
        return validate_deep_category(command, argv);
    }
    // Extract category (item 8): the only place `--ocr` may appear,
    // and only with the backend-built fixed command shape.
    if argv.first().map(String::as_str) == Some("extract") {
        return validate_extract_category(argv);
    }
    // Mail-merge category (item 9): mandatory --sandbox/--keep-going/
    // --json, local-only --css/--template, compat-only hardening.
    // Without this, `merge` as first token would fall through to the
    // default-conversion path and collect --no-config/--offline/
    // --diagnostics flags the engine rejects with exit 6.
    if argv.first().map(String::as_str) == Some("merge") {
        return validate_mail_merge_category(argv);
    }
    // Build category (item 10): strict shapes + trust-by-shape —
    // --target/--profile only with --config in the
    // same argv, never with hardening's --no-config.
    if argv.first().map(String::as_str) == Some("build") {
        return validate_build_category(argv);
    }
    // Live categories (item 11): strict shapes for the two
    // long-lived commands. Without these, `watch`/`preview` as
    // first token would fall through to the default-conversion
    // path and collect hardening flags preview rejects (exit 6)
    // or lifecycle flags (--once/--open) the app must never pass.
    if argv.first().map(String::as_str) == Some("watch") {
        return validate_watch_category(argv);
    }
    if argv.first().map(String::as_str) == Some("preview") {
        return validate_preview_category(argv);
    }
    validate_citation_flags(argv)?;
    let mut i = 0;
    while i < argv.len() {
        let arg = &argv[i];
        // CORE-9: the default (conversion/chunk/init/setup) path
        // must not carry trust-bearing or category-only flags.
        // `--config` is full trust (build category + recorded grant
        // only); template reads an arbitrary path and no
        // default-path builder emits it (mail-merge template has
        // its own category; init's `--template NAME` separate form
        // is handled below). resource-path/extract-media ARE built
        // by asset extraction, but only as absolute local paths.
        if let Some(long) = arg.strip_prefix("--") {
            let name = long.split('=').next().unwrap_or(long);
            let first = argv.first().map(String::as_str).unwrap_or("");
            if matches!(
                name,
                "config"
                    | "print-config"
                    | "write"
                    | "target"
                    | "base-url"
                    | "from-old"
                    | "from-new"
            ) || (name == "template" && !(first == "init" && !long.contains('=')))
                || name == "profile"
            {
                return Err(format!(
                    "flag --{name} is not allowed outside its category; refusing"
                ));
            }
        }
        if let Some(long) = arg.strip_prefix("--") {
            let (name, inline) = match long.split_once('=') {
                Some((n, v)) => (n, Some(v)),
                None => (long, None),
            };
            if matches!(name, "resource-path" | "extract-media")
                && !inline.is_some_and(is_absolute_path_value)
            {
                return Err(format!(
                    "only --{name}=<absolute local path> is allowed; refusing"
                ));
            }
        }
        if arg == "-w" {
            return Err("flag -w is not allowed outside fmt; refusing".to_string());
        }
        // URL positionals are network inputs, never local files.
        let lower_arg = arg.to_ascii_lowercase();
        if lower_arg.starts_with("http://") || lower_arg.starts_with("https://") {
            return Err(format!(
                "URL input {arg:?} is not allowed; inputs must be local files"
            ));
        }
        // Separate-value flags the default-path builders emit:
        // consume and validate the value token so gate parsing
        // cannot diverge from engine parsing (CORE-9).
        if matches!(arg.as_str(), "--output-dir" | "--dir") {
            match argv.get(i + 1).map(String::as_str) {
                Some(path) if is_absolute_path_value(path) => {
                    i += 2;
                    continue;
                }
                other => {
                    return Err(format!(
                        "{arg} requires an absolute path, got {arg}{}",
                        other.map(|v| format!(" {v}")).unwrap_or_default()
                    ));
                }
            }
        }
        if matches!(arg.as_str(), "--max-tokens" | "--overlap") {
            match argv.get(i + 1).and_then(|v| v.parse::<u32>().ok()) {
                Some(_) => {
                    i += 2;
                    continue;
                }
                None => return Err(format!("{arg} requires a non-negative integer value")),
            }
        }
        if arg == "--template" && argv.first().map(String::as_str) == Some("init") {
            // init template NAME: a bounded token, never a path/URL.
            match argv.get(i + 1).map(String::as_str) {
                Some(name)
                    if !name.is_empty()
                        && name
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') =>
                {
                    i += 2;
                    continue;
                }
                other => {
                    return Err(format!(
                        "init --template requires a template name, got --template{}",
                        other.map(|v| format!(" {v}")).unwrap_or_default()
                    ));
                }
            }
        }
        if arg == "-o" || arg == "-j" {
            let value = argv
                .get(i + 1)
                .ok_or_else(|| format!("{arg} requires a value"))?;
            if arg == "-j" {
                validate_jobs_value(value)?;
            } else if value.starts_with('-') {
                return Err(format!("-o requires an output path, got {value:?}"));
            }
            i += 2;
            continue;
        }
        if arg == "--fonts" {
            // Separate-value form (the shape argv builders produce):
            // only the list probe and the Arabic pack.
            match argv.get(i + 1).map(String::as_str) {
                Some("list" | "arabic") => {
                    i += 2;
                    continue;
                }
                other => {
                    return Err(format!(
                        "only --fonts list or --fonts arabic is allowed, got --fonts{}",
                        other.map(|v| format!(" {v}")).unwrap_or_default()
                    ));
                }
            }
        }
        if argv.first().map(String::as_str) == Some("setup")
            && matches!(arg.as_str(), "--from" | "--dir")
        {
            // setup paths are backend-built absolute paths; a relative
            // value would resolve against the child working directory.
            match argv.get(i + 1).map(String::as_str) {
                Some(path) if is_absolute_path_value(path) => {
                    i += 2;
                    continue;
                }
                other => {
                    return Err(format!(
                        "setup {arg} requires an absolute path, got {arg}{}",
                        other.map(|v| format!(" {v}")).unwrap_or_default()
                    ));
                }
            }
        }
        if arg == "--profile" {
            // Separate-value form: the next token is the value and must be
            // one of the verified profiles (never another flag).
            match argv.get(i + 1).map(String::as_str) {
                Some(v @ ("pii" | "secrets" | "metadata" | "all")) => {
                    let _ = v;
                    i += 2;
                    continue;
                }
                other => {
                    return Err(format!(
                        "only --profile pii|secrets|metadata|all is allowed, got --profile{}",
                        other.map(|v| format!(" {v}")).unwrap_or_default()
                    ));
                }
            }
        }
        // Format values (item 14): `-f` takes the backend-built
        // spec (base token + only +x_diagrams/+x_charts), `-t` a
        // plain token. Glued forms (`-fmarkdown`) are checked the
        // same way; no other `+extension` can reach the engine.
        if arg == "-f" || arg == "-t" {
            let value = argv
                .get(i + 1)
                .ok_or_else(|| format!("{arg} requires a format"))?;
            if arg == "-f" {
                validate_input_format_spec(value)?;
            } else {
                validate_format_token(value)?;
            }
            i += 2;
            continue;
        }
        if !arg.starts_with("--")
            && let Some(value) = arg.strip_prefix("-f").filter(|v| !v.is_empty())
        {
            validate_input_format_spec(value)?;
            i += 1;
            continue;
        }
        if !arg.starts_with("--")
            && let Some(value) = arg.strip_prefix("-t").filter(|v| !v.is_empty())
        {
            validate_format_token(value)?;
            i += 1;
            continue;
        }
        if arg.starts_with('-') {
            validate_flag(arg)?;
        }
        i += 1;
    }
    Ok(())
}

/// Reject NUL bytes in a path (they cannot be passed to the OS safely and
/// indicate a malformed or hostile input).
fn reject_nul(path: &Path) -> Result<(), String> {
    if path.as_os_str().to_string_lossy().contains('\0') {
        return Err(format!("path contains a NUL byte: {}", path.display()));
    }
    Ok(())
}

/// Validate an input path: no NUL bytes, must exist and be a file.
pub fn validate_input_path(path: &Path) -> Result<(), String> {
    reject_nul(path)?;
    if !path.exists() {
        return Err(format!("input file does not exist: {}", path.display()));
    }
    if !path.is_file() {
        return Err(format!("input path is not a file: {}", path.display()));
    }
    Ok(())
}

/// Validate an output path against its input:
///   - no NUL bytes;
///   - must not be the same file as the input (compared after canonicalization
///     where possible, and lexically as a fallback);
///   - its parent directory must exist, or be creatable (created here).
///
/// Returns the resolved output path.
pub fn validate_output_path(input: &Path, output: &Path) -> Result<PathBuf, String> {
    reject_nul(output)?;
    // Engine v0.3.2 refuses symlink / non-regular outputs for
    // extract/chunk/diff/redact (exit 6), but plain convert still
    // follows a symlink and blocks on a FIFO (verified live
    // 2026-12-27). Refuse both here, for every output path, so the
    // error is early, uniform, and ours — a write must never land
    // through a link the user did not name as the target.
    if let Ok(meta) = std::fs::symlink_metadata(output) {
        if meta.file_type().is_symlink() {
            return Err(format!(
                "output path {} is a symbolic link; refusing to write through it — choose the real file instead",
                output.display()
            ));
        }
        if !meta.is_file() {
            return Err(format!(
                "output path {} exists and is not a regular file; refusing",
                output.display()
            ));
        }
    }
    if let (Ok(a), Ok(b)) = (input.canonicalize(), output.canonicalize()) {
        if a == b {
            return Err("output path must not be the same file as the input".to_string());
        }
    } else if input == output {
        return Err("output path must not be the same file as the input".to_string());
    }
    if let Some(parent) = output.parent()
        && !parent.as_os_str().is_empty()
        && !parent.exists()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("cannot create output directory {}: {e}", parent.display()))?;
    }
    Ok(output.to_path_buf())
}

/// Resolve the effective output path for a conversion:
/// explicit `output_path` wins; else `output_dir` (or the input's own
/// directory) + input file stem + `.` + extension for `to_format`.
pub fn default_output_path(input: &Path, to_format: &str, output_dir: Option<&Path>) -> PathBuf {
    let dir = output_dir
        .map(Path::to_path_buf)
        .or_else(|| input.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    let stem = input
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "output".to_string());
    dir.join(format!("{stem}.{to_format}"))
}

/// Resolve an existing input file to an absolute, canonical path.
/// Engine argv must never carry relative paths: the child runs with an
/// explicit working directory (the input's folder, so relative resources
/// in the document resolve), and a relative input would silently change
/// meaning. Canonicalization also resolves symlinks/`..` once, here.
pub fn absolutize_input(path: &Path) -> Result<PathBuf, String> {
    validate_input_path(path)?;
    path.canonicalize()
        .map(strip_verbatim_prefix)
        .map_err(|e| format!("cannot resolve input path {}: {e}", path.display()))
}

/// Windows `canonicalize` returns verbatim `\\?\C:\…` paths. They work,
/// but they leak into the UI, job history and path comparisons, so strip
/// the prefix for ordinary drive paths (UNC verbatim paths are kept).
fn strip_verbatim_prefix(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\")
        && !rest.starts_with(r"UNC\")
    {
        return PathBuf::from(rest.to_string());
    }
    path
}

/// Resolve an output path to absolute form: the parent directory is
/// created if needed and canonicalized, then the file name is appended.
/// The output file itself need not exist yet. Rejects output == input.
pub fn absolutize_output(input: &Path, output: &Path) -> Result<PathBuf, String> {
    let output = validate_output_path(input, output)?;
    let name = output
        .file_name()
        .ok_or_else(|| format!("output path has no file name: {}", output.display()))?;
    let parent = match output.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let parent = parent
        .canonicalize()
        .map(strip_verbatim_prefix)
        .map_err(|e| format!("cannot resolve output directory {}: {e}", parent.display()))?;
    let resolved = parent.join(name);
    if let Ok(canonical_input) = input.canonicalize()
        && canonical_input == resolved
    {
        return Err("output path must not be the same file as the input".to_string());
    }
    Ok(resolved)
}

/// Resolve a directory to absolute form, creating it first when `create`
/// is set (output/scaffold folders), or requiring it to exist otherwise.
pub fn absolutize_dir(path: &Path, create: bool) -> Result<PathBuf, String> {
    reject_nul(path)?;
    if create {
        std::fs::create_dir_all(path)
            .map_err(|e| format!("cannot create directory {}: {e}", path.display()))?;
    }
    if !path.is_dir() {
        return Err(format!("directory does not exist: {}", path.display()));
    }
    path.canonicalize()
        .map(strip_verbatim_prefix)
        .map_err(|e| format!("cannot resolve directory {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn allowlist_accepts_conversion_flags() {
        for flag in [
            "--from",
            "--to",
            "--output",
            "--standalone",
            "--toc",
            "--pdf-engine=embedded",
            "--output-dir",
            "-f",
            "-t",
            "-o",
        ] {
            assert!(validate_flag(flag).is_ok(), "{flag} should be allowed");
        }
    }

    #[test]
    fn allowlist_rejects_forbidden_flags() {
        for flag in [
            "--filter",
            "--lua-filter",
            "--request-header",
            "--no-check-certificate",
            "--allow-network",
        ] {
            let err = validate_flag(flag).unwrap_err();
            assert!(err.contains("forbidden"), "{flag}: {err}");
        }
        // `--ocr` (item 8) is no longer blanket-forbidden, but the
        // generic gate still always rejects it: only the extract
        // category with the fixed command shape may carry it.
        let err = validate_flag("--ocr").unwrap_err();
        assert!(err.contains("fixed OCR command"), "{err}");
        assert!(validate_flag("--ocr=whatever").is_err());
        // `--trust-config` was removed upstream in v0.3.1: it is
        // off the allowlist entirely now, so the generic gate
        // rejects it like any unknown flag.
        let err = validate_flag("--trust-config").unwrap_err();
        assert!(err.contains("not on the verified allowlist"), "{err}");
        // PDF template variables: two keys only.
        assert!(validate_flag("--variable=pdf-notes=endnotes").is_ok());
        assert!(validate_flag("--variable=pdf-max-image-mib=512").is_ok());
        assert!(validate_flag("--variable=pdf-max-image-mib=0").is_err());
        assert!(validate_flag("--variable=pdf-max-image-mib=4097").is_err());
        assert!(validate_flag("--variable=title=Hi").is_err());
        assert!(validate_flag("--variable").is_err());
    }

    #[test]
    fn extract_category_accepts_only_built_shapes() {
        let ok: Vec<String> = [
            "extract",
            "/tmp/page.html",
            "--to=llm-markdown",
            "--clean",
            "--main-content",
            "--compat=native",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert!(validate_argv(&ok).is_ok());
        // The fixed OCR command shape (quoted paths with spaces).
        let mut with_ocr = ok.clone();
        with_ocr.push("--ocr".to_string());
        with_ocr.push(
            "\"/opt/weavon GUI/weavon-gui\" --weavon-ocr-page --lang ara+eng \
             --tesseract \"/usr/bin/tesseract\""
                .to_string(),
        );
        assert!(validate_argv(&with_ocr).is_ok(), "{with_ocr:?}");
        // Windows-shaped paths (forward slashes, as the builder emits).
        let mut win = ok.clone();
        win.push("--ocr".to_string());
        win.push(
            "\"C:/Program Files/weavon-GUI/weavon-GUI.exe\" --weavon-ocr-page \
             --lang ara+eng --tesseract \"C:/Program Files/Tesseract-OCR/tesseract.exe\""
                .to_string(),
        );
        assert!(validate_argv(&win).is_ok(), "{win:?}");

        for bad in [
            // Network / hardening flags extract rejects (exit 6 live).
            vec!["extract", "/tmp/a.md", "--allow-network"],
            vec!["extract", "/tmp/a.md", "--offline"],
            vec!["extract", "/tmp/a.md", "--no-config"],
            vec!["extract", "/tmp/a.md", "--diagnostics=json"],
            // Output shapes this app never builds.
            vec!["extract", "/tmp/a.md", "-o", "/tmp/out.md"],
            vec!["extract", "/tmp/a.md", "--to=chunks"],
            vec!["extract", "/tmp/a.md", "--clean=true"],
            vec!["extract", "/tmp/a.md", "--timeout=5"],
            // Two inputs / no input.
            vec!["extract", "/tmp/a.md", "/tmp/b.md"],
            vec!["extract", "--clean"],
            // User-supplied OCR commands in any disguise.
            vec!["extract", "/tmp/a.pdf", "--ocr", "tesseract - -"],
            vec!["extract", "/tmp/a.pdf", "--ocr", "/bin/sh -c evil"],
            vec![
                "extract",
                "/tmp/a.pdf",
                "--ocr",
                "\"/opt/app\" --weavon-ocr-page --lang ara+eng --tesseract \"/bin/evil\"",
            ],
            vec![
                "extract",
                "/tmp/a.pdf",
                "--ocr",
                "\"relative/app\" --weavon-ocr-page --lang ara --tesseract \"/usr/bin/tesseract\"",
            ],
            vec![
                "extract",
                "/tmp/a.pdf",
                "--ocr",
                "\"/opt/app\" --weavon-ocr-page --lang \"ara;rm\" --tesseract \"/usr/bin/tesseract\"",
            ],
            vec![
                "extract",
                "/tmp/a.pdf",
                "--ocr",
                "\"/opt/app\" --weavon-ocr-page --lang ara --tesseract \"/usr/bin/tesseract\" extra",
            ],
        ] {
            let argv: Vec<String> = bad.iter().map(|s| s.to_string()).collect();
            assert!(validate_argv(&argv).is_err(), "{argv:?} should be refused");
        }
        // `--ocr` in any other command stays refused.
        let convert: Vec<String> = ["/tmp/a.pdf", "-t", "markdown", "--ocr", "x"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert!(validate_argv(&convert).is_err());
    }

    #[test]
    fn mail_merge_category_accepts_only_built_shapes() {
        let argv = |parts: &[&str]| parts.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // The built shape (hardening included) passes, XLSX + PDF.
        let ok = argv(&[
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
            "--template=/tmp/layout.html",
            "--css=/tmp/style.css",
            "--standalone",
            "--strict",
            "--keep-going",
            "--dry-run",
            "--sandbox",
            "--json",
            "--compat=native",
        ]);
        assert!(validate_argv(&ok).is_ok(), "{ok:?}");
        // Minimal CSV shape passes too.
        assert!(
            validate_argv(&argv(&[
                "merge",
                "/tmp/letter.md",
                "--data=/tmp/people.csv",
                "--output-dir=/tmp/out",
                "-t",
                "docx",
                "--keep-going",
                "--sandbox",
                "--json",
                "--compat=native",
            ]))
            .is_ok()
        );

        let base = [
            "merge",
            "/tmp/letter.md",
            "--data=/tmp/people.csv",
            "--output-dir=/tmp/out",
            "-t",
            "pdf",
            "--keep-going",
            "--sandbox",
            "--json",
            "--compat=native",
        ];
        let with = |extra: &[&str]| {
            let mut v = argv(&base);
            v.extend(extra.iter().map(|s| s.to_string()));
            v
        };
        for bad in [
            // Hardening flags merge rejects (exit 6 live) and other
            // conversion-only flags.
            with(&["--no-config"]),
            with(&["--offline"]),
            with(&["--diagnostics=json"]),
            with(&["--data-dir=/tmp/data"]),
            with(&["--allow-network"]),
            with(&["--trust-config"]),
            with(&["--lua-filter=/tmp/x.lua"]),
            // Shapes the app never builds.
            with(&["--jobs=4"]),
            with(&["-j", "4"]),
            with(&["-s"]),
            with(&["--strict=true"]),
            with(&["--sandbox=false"]),
            with(&["--css=https://example.com/style.css"]),
            with(&["--css=style.css"]),
            with(&["--css=/tmp/style.txt"]),
            with(&["--template=layout.html"]),
            with(&["--data=/tmp/other.csv"]), // duplicate
            with(&["--filename=../{{name}}.pdf"]),
            with(&["--filename=/tmp/{{name}}.pdf"]),
            with(&["--filename={{name}}.pdf", "--filename={{name}}.pdf"]),
            // Sheet/range on CSV data; PDF flags on non-PDF output.
            with(&["--sheet=Sheet1"]),
            with(&["--range=A1:B2"]),
            argv(&[
                "merge",
                "/tmp/letter.md",
                "--data=/tmp/people.csv",
                "--output-dir=/tmp/out",
                "-t",
                "docx",
                "--pdf-preset=letter",
                "--keep-going",
                "--sandbox",
                "--json",
            ]),
            argv(&[
                "merge",
                "/tmp/letter.md",
                "--data=/tmp/people.csv",
                "--output-dir=/tmp/out",
                "-t",
                "pdf",
                "--pdf-engine=typst",
                "--keep-going",
                "--sandbox",
                "--json",
            ]),
            // Missing mandatory pieces.
            argv(&[
                "merge",
                "/tmp/letter.md",
                "--output-dir=/tmp/out",
                "-t",
                "pdf",
                "--keep-going",
                "--sandbox",
                "--json",
            ]),
            argv(&[
                "merge",
                "/tmp/letter.md",
                "--data=/tmp/people.csv",
                "--output-dir=/tmp/out",
                "-t",
                "pdf",
                "--keep-going",
                "--json",
            ]),
            argv(&[
                "merge",
                "/tmp/letter.md",
                "--data=/tmp/people.csv",
                "--output-dir=/tmp/out",
                "-t",
                "pdf",
                "--sandbox",
                "--json",
            ]),
            argv(&[
                "merge",
                "/tmp/letter.md",
                "--data=/tmp/people.csv",
                "--output-dir=/tmp/out",
                "-t",
                "pdf",
                "--keep-going",
                "--sandbox",
            ]),
            // Separate-token value forms and glued short forms.
            argv(&[
                "merge",
                "/tmp/letter.md",
                "--data",
                "/tmp/people.csv",
                "--output-dir=/tmp/out",
                "-t",
                "pdf",
                "--keep-going",
                "--sandbox",
                "--json",
            ]),
            argv(&[
                "merge",
                "/tmp/letter.md",
                "--data=/tmp/people.csv",
                "--output-dir=/tmp/out",
                "-t=pdf",
                "--keep-going",
                "--sandbox",
                "--json",
            ]),
            // Two templates / relative paths.
            argv(&[
                "merge",
                "/tmp/a.md",
                "/tmp/b.md",
                "--data=/tmp/people.csv",
                "--output-dir=/tmp/out",
                "-t",
                "pdf",
                "--keep-going",
                "--sandbox",
                "--json",
            ]),
            argv(&[
                "merge",
                "/tmp/letter.md",
                "--data=people.csv",
                "--output-dir=/tmp/out",
                "-t",
                "pdf",
                "--keep-going",
                "--sandbox",
                "--json",
            ]),
        ] {
            assert!(validate_argv(&bad).is_err(), "{bad:?} should be refused");
        }
        // Pattern validator: filter pipes inside {{…}} are fine,
        // reserved characters outside are not.
        assert!(validate_filename_pattern("{{name | slug}}.pdf").is_ok());
        assert!(validate_filename_pattern("letters/{{name}}.pdf").is_ok());
        assert!(validate_filename_pattern("{{name}}|x.pdf").is_err());
        assert!(validate_filename_pattern("{{name}.pdf").is_err());
        assert!(validate_xlsx_range("A1:D50").is_ok());
        assert!(validate_xlsx_range("B2").is_ok());
        assert!(validate_xlsx_range("foo").is_err());
        assert!(validate_xlsx_range("A0:B2").is_err());
        assert!(validate_sheet_name("Sheet1").is_ok());
        assert!(validate_sheet_name("2").is_ok());
        assert!(validate_sheet_name("0").is_err());
    }

    #[test]
    fn ocr_command_splitter_matches_engine_quoting() {
        assert_eq!(
            split_ocr_command("\"/a b/c\" --lang ara+eng").unwrap(),
            vec!["/a b/c", "--lang", "ara+eng"]
        );
        assert_eq!(
            split_ocr_command("'/a b/c' x").unwrap(),
            vec!["/a b/c", "x"]
        );
        // No shell: operators are literal tokens (verified live).
        assert_eq!(
            split_ocr_command("./x.sh | cat").unwrap(),
            vec!["./x.sh", "|", "cat"]
        );
        assert!(split_ocr_command("\"unterminated").is_none());
    }

    #[test]
    fn allowlist_rejects_unknown_flags() {
        for flag in [
            "--evil",
            "--pdf-engine=typst",
            "--compat=pandoc-3.13",
            "--compat=pandoc-3.14",
            "-z",
        ] {
            assert!(validate_flag(flag).is_err(), "{flag} should be rejected");
        }
    }

    #[test]
    fn allowlist_rejects_pdf_engine_other_values() {
        assert!(validate_flag("--pdf-engine=xelatex").is_err());
        assert!(validate_flag("--pdf-engine=embedded").is_ok());
    }

    #[test]
    fn watermark_flag_and_text_validation() {
        assert!(validate_flag("--pdf-watermark=DRAFT").is_ok());
        // Arabic text is a valid value; glyph availability is the engine
        // font's concern and is warned about in the UI / job log.
        assert!(validate_flag("--pdf-watermark=مسودة").is_ok());
        assert!(validate_flag("--pdf-watermark=").is_err());
        assert!(validate_flag("--pdf-watermark").is_err());
        assert_eq!(validate_watermark_text("  DRAFT  ").unwrap(), "DRAFT");
        assert!(validate_watermark_text("   ").is_err());
        assert!(validate_watermark_text(&"x".repeat(MAX_WATERMARK_CHARS + 1)).is_err());
        assert!(validate_watermark_text("a\nb").is_err());
    }

    #[test]
    fn bates_flag_and_spec_validation() {
        for ok in ["--pdf-bates=1", "--pdf-bates=Page 5", "--pdf-bates=001"] {
            assert!(validate_flag(ok).is_ok(), "{ok}");
        }
        assert!(validate_flag("--pdf-bates=\u{635}\u{641}\u{62d}\u{629} 1").is_ok());
        for bad in [
            "--pdf-bates=",
            "--pdf-bates",
            "--pdf-bates=0",
            "--pdf-bates=CASE-000001",
            "--pdf-bates=1 / 8",
            "--pdf-bates=\u{661}",
            "--pdf-bates=-1",
        ] {
            assert!(validate_flag(bad).is_err(), "{bad} should be rejected");
        }
        assert_eq!(page_number_spec("plain", 5).unwrap(), "5");
        assert_eq!(page_number_spec("page", 5).unwrap(), "Page 5");
        assert_eq!(page_number_spec("padded", 5).unwrap(), "005");
        assert_eq!(page_number_spec("padded", 1234).unwrap(), "1234");
        assert!(page_number_spec("plain", 0).is_err());
        assert!(page_number_spec("plain", 1_000_000).is_err());
        assert!(page_number_spec("footer", 1).is_err());
    }

    #[test]
    fn redact_flags_are_allowlisted() {
        // Regression (A1): metadata.rs runs these two flags; they must be
        // on the allowlist so the central validate_argv gate accepts the
        // exact argv metadata builds.
        assert!(validate_flag("--dry-run").is_ok());
        assert!(validate_flag("--scrub-metadata").is_ok());
        let argv: Vec<String> = [
            "redact",
            "/tmp/in.md",
            "--profile",
            "metadata",
            "--scrub-metadata",
            "-o",
            "/tmp/out.md",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert!(validate_argv(&argv).is_ok());
        // 73 + phase D: report, verify, term, pattern, ignore-case,
        // exit-code (each value-restricted + category-restricted)
        // + item 8: clean-markup, no-cache, ocr (shape-locked)
        // + item 9: data, data-format, sheet, range, filename, css,
        // strict (mail merge; value- + category-restricted)
        // + item 10: target, cache-dir, clean-output, verbose
        // (trust-config removed upstream in v0.3.1)
        // + v0.3.1: variable (two PDF keys only)
        // + item 11: interval, port (live watch/preview;
        // --open/--once/--max-rebuilds stay off the list)
        // + item 13: resolve-citations, citations-lockfile
        // (value-restricted; update additionally policy-gated).
        assert_eq!(ALLOWED_LONG_FLAGS.len(), 98);
        assert_eq!(FORBIDDEN_FLAGS.len(), 5);
    }

    #[test]
    fn live_categories_accept_built_shapes_and_reject_lifecycle_flags() {
        let argv = |parts: &[&str]| parts.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // Built + hardened shapes pass.
        assert!(
            validate_argv(&argv(&[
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
                "--compat=native",
                "--no-config",
                "--offline",
                "--diagnostics=json",
                "--data-dir=/tmp/data",
            ]))
            .is_ok()
        );
        for format in ["html", "pdf", "slides"] {
            assert!(
                validate_argv(&argv(&[
                    "preview",
                    "/tmp/in.md",
                    "-f",
                    "markdown",
                    &format!("--format={format}"),
                    "--port=0",
                    "--compat=native",
                ]))
                .is_ok()
            );
        }
        // Lifecycle / trust / network flags never pass, in either
        // category, even where generally allowlisted.
        for bad in [
            argv(&["watch", "/tmp/in.md", "-o", "/tmp/o.html", "--once"]),
            argv(&[
                "watch",
                "/tmp/in.md",
                "-o",
                "/tmp/o.html",
                "--max-rebuilds=3",
            ]),
            argv(&["watch", "/tmp/in.md", "--output-dir", "/tmp/out"]),
            argv(&["watch", "/tmp/in.md", "-o", "-"]),
            argv(&["watch", "/tmp/in.md", "-o", "relative.html"]),
            argv(&["watch", "/tmp/in.md", "-o", "/tmp/o.html", "--trust-config"]),
            argv(&["watch", "/tmp/in.md", "-o", "/tmp/o.html", "--profile=book"]),
            argv(&["watch", "/tmp/in.md", "-o", "/tmp/o.html", "--interval=10"]),
            argv(&[
                "watch",
                "/tmp/in.md",
                "-o",
                "/tmp/o.html",
                "--interval=999999",
            ]),
            argv(&["watch", "/tmp/in.md", "/tmp/other.md", "-o", "/tmp/o.html"]),
            argv(&["watch", "/tmp/in.md"]),
            argv(&[
                "preview",
                "/tmp/in.md",
                "--format=html",
                "--port=0",
                "--open",
            ]),
            argv(&["preview", "/tmp/in.md", "--format=html", "--port=8080"]),
            argv(&["preview", "/tmp/in.md", "--format=json", "--port=0"]),
            argv(&[
                "preview",
                "/tmp/in.md",
                "--format=html",
                "--port=0",
                "--no-config",
            ]),
            argv(&[
                "preview",
                "/tmp/in.md",
                "--format=html",
                "--port=0",
                "--offline",
            ]),
            argv(&[
                "preview",
                "/tmp/in.md",
                "--format=html",
                "--port=0",
                "--css=/tmp/x.css",
            ]),
            argv(&["preview", "/tmp/in.md", "--port=0"]),
            argv(&["preview", "--format=html", "--port=0"]),
        ] {
            assert!(validate_argv(&bad).is_err(), "{bad:?} must be refused");
        }
        // CORE-1: a bare flag consumes nothing, so a forbidden flag
        // after it must still be seen by the gate.
        for bare in ["--no-config", "--offline", "--standalone", "-s"] {
            let bad = argv(&[
                "watch",
                "/tmp/in.md",
                "-o",
                "/tmp/o.html",
                bare,
                "--trust-config",
            ]);
            assert!(
                validate_argv(&bad).is_err(),
                "{bare} must not hide --trust-config"
            );
        }
        // CORE-9: --config is full trust and belongs to build only;
        // URL positionals are not local inputs.
        assert!(
            validate_argv(&argv(&[
                "/tmp/in.md",
                "-o",
                "/tmp/o.html",
                "--config=/tmp/evil.yaml"
            ]))
            .is_err()
        );
        assert!(
            validate_argv(&argv(&["https://example.com/evil.md", "-o", "/tmp/o.html"])).is_err()
        );
        assert!(
            validate_argv(&argv(&[
                "/tmp/in.md",
                "-o",
                "/tmp/o.html",
                "--template=https://example.com/t.html"
            ]))
            .is_err()
        );
        assert!(
            validate_argv(&argv(&[
                "/tmp/in.md",
                "-o",
                "/tmp/o.html",
                "--resource-path=https://example.com"
            ]))
            .is_err()
        );
        assert!(
            validate_argv(&argv(&[
                "/tmp/in.md",
                "-o",
                "/tmp/o.html",
                "--extract-media=relative"
            ]))
            .is_err()
        );
        // Generic gate: interval/port value rules; open/once stay
        // off the allowlist entirely.
        assert!(validate_flag("--interval=250").is_ok());
        assert!(validate_flag("--interval=49").is_err());
        assert!(validate_flag("--port=0").is_ok());
        assert!(validate_flag("--port=8080").is_err());
        assert!(validate_flag("--open").is_err());
        assert!(validate_flag("--once").is_err());
        assert!(validate_flag("--max-rebuilds=3").is_err());
    }

    #[test]
    fn deep_tool_categories_reject_out_of_shape_flags() {
        let argv = |parts: &[&str]| parts.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // Shapes the app builds pass (hardening flags included).
        for ok in [
            argv(&[
                "redact",
                "/tmp/in.md",
                "--profile=all",
                "--term=Falcon",
                "--pattern=EMP-\\d\\d\\d",
                "--ignore-case",
                "--scrub-metadata",
                "--report=json",
                "--dry-run",
                "--compat=native",
            ]),
            argv(&[
                "redact",
                "/tmp/in.md",
                "--profile=pii",
                "--report=json",
                "-o",
                "/tmp/out.md",
                "--verify",
                "--compat=native",
            ]),
            argv(&[
                "diff",
                "/tmp/a.md",
                "/tmp/b.md",
                "-t",
                "docx",
                "--stats",
                "--exit-code",
                "--no-word-level",
                "--author=Fake Author",
                "--date=2026-01-02",
                "-o",
                "/tmp/d.docx",
                "--compat=native",
            ]),
            argv(&[
                "lint",
                "/tmp/in.md",
                "--diagnostics=sarif",
                "--disable=W001,W010",
                "--fail-on=never",
                "--compat=native",
                "--no-config",
            ]),
            argv(&[
                "fmt",
                "/tmp/in.md",
                "--check",
                "--wrap=auto",
                "--columns=80",
                "--compat=native",
            ]),
            argv(&["inspect", "/tmp/in.md", "--ast", "--compat=native"]),
        ] {
            assert!(validate_argv(&ok).is_ok(), "{ok:?}");
        }
        // Out-of-shape / dangerous / value-abusing argv is refused.
        for bad in [
            // fmt must never write from the preview.
            argv(&["fmt", "/tmp/in.md", "--write"]),
            argv(&["fmt", "/tmp/in.md", "-w"]),
            argv(&["fmt", "/tmp/in.md", "--columns=0"]),
            argv(&["fmt", "/tmp/in.md", "--wrap=bogus"]),
            // Redact: only the JSON counts report; bare booleans.
            argv(&["redact", "/tmp/in.md", "--report=text", "--dry-run"]),
            argv(&["redact", "/tmp/in.md", "--verify=true", "-o", "/tmp/o.md"]),
            argv(&["redact", "/tmp/in.md", "--term", "--dry-run"]),
            argv(&["redact", "/tmp/in.md", "--profile=everything", "--dry-run"]),
            argv(&["redact", "/tmp/in.md", "--offline", "--dry-run"]),
            // Diff: six formats only, bare exit-code.
            argv(&["diff", "/tmp/a.md", "/tmp/b.md", "-t", "latex"]),
            argv(&["diff", "/tmp/a.md", "/tmp/b.md", "--exit-code=true"]),
            argv(&["diff", "/tmp/a.md", "/tmp/b.md", "--standalone"]),
            // Lint: rule codes and levels are narrowed to lint's own.
            argv(&["lint", "/tmp/in.md", "--disable=W999"]),
            argv(&["lint", "/tmp/in.md", "--disable=W001,W001"]),
            argv(&["lint", "/tmp/in.md", "--fail-on=dropped"]),
            argv(&["lint", "/tmp/in.md", "--offline"]),
            argv(&["lint", "/tmp/in.md", "--diagnostics=human"]),
            // Inspect: section flags only.
            argv(&["inspect", "/tmp/in.md", "--meta=true"]),
            argv(&["inspect", "/tmp/in.md", "--output=/tmp/o.txt"]),
            // Forbidden stays forbidden in every category.
            argv(&["lint", "/tmp/in.md", "--allow-network"]),
            argv(&["diff", "/tmp/a.md", "/tmp/b.md", "--lua-filter=x.lua"]),
        ] {
            assert!(validate_argv(&bad).is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn value_bearing_hardening_flags_require_equals_form() {
        // Regression (A1): bare forms used to pass and let the engine
        // pick a value (e.g. `--compat` alone, `--pdf-engine` alone).
        for bad in [
            "--compat",
            "--compat=nativex",
            "--pdf-engine",
            "--pdf-engine=typst",
            "--diagnostics",
            "--diagnostics=xml",
            "--diagnostics=",
        ] {
            assert!(validate_flag(bad).is_err(), "{bad} should be rejected");
        }
        for ok in [
            "--compat=native",
            "--pdf-engine=embedded",
            "--diagnostics=json",
            "--diagnostics=sarif",
        ] {
            assert!(validate_flag(ok).is_ok(), "{ok} should be allowed");
        }
    }

    #[test]
    fn profile_values_are_restricted() {
        for ok in ["pii", "secrets", "metadata", "all"] {
            assert!(validate_flag(&format!("--profile={ok}")).is_ok(), "{ok}");
            let argv: Vec<String> = vec![
                "redact".to_string(),
                "/tmp/in.md".to_string(),
                "--profile".to_string(),
                ok.to_string(),
            ];
            assert!(validate_argv(&argv).is_ok(), "separate {ok}");
        }
        // Generic gate: any safe token (weavon.yaml profile names,
        // item 10); the redact category still narrows to its four.
        assert!(validate_flag("--profile=everything").is_ok());
        assert!(validate_flag("--profile=-evil").is_err());
        assert!(validate_flag("--profile").is_err());
        let redact_bad: Vec<String> = ["redact", "/tmp/in.md", "--profile=everything"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert!(validate_argv(&redact_bad).is_err());
        for bad in [
            vec!["redact", "/tmp/in.md", "--profile", "everything"],
            vec!["redact", "/tmp/in.md", "--profile"],
            vec!["redact", "/tmp/in.md", "--profile", "--dry-run"],
        ] {
            let argv: Vec<String> = bad.iter().map(|s| s.to_string()).collect();
            assert!(validate_argv(&argv).is_err(), "{argv:?} should be rejected");
        }
    }

    #[test]
    fn build_category_trust_by_shape() {
        let argv = |parts: &[&str]| parts.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // Plain batch (existing shapes) passes, hardening included.
        assert!(
            validate_argv(&argv(&[
                "build",
                "/tmp/a.md",
                "--output-dir",
                "/tmp/out",
                "-t",
                "html",
                "--compat=native",
                "--no-config",
                "--offline",
                "--diagnostics=json",
                "--data-dir=/tmp/data",
            ]))
            .is_ok()
        );
        // Trusted book + profile shapes pass.
        assert!(
            validate_argv(&argv(&[
                "build",
                "--target=pdf,epub,docx,html",
                "--output-dir=/tmp/dist",
                "--config=/tmp/proj/weavon.yaml",
                "--no-cache",
                "--clean-output",
                "--verbose",
                "--compat=native",
                "--offline",
                "--diagnostics=json",
            ]))
            .is_ok()
        );
        assert!(
            validate_argv(&argv(&[
                "build",
                "/tmp/a.md",
                "--profile=draft",
                "-t",
                "html",
                "--output-dir=/tmp/dist",
                "--config=/tmp/proj/weavon.yaml",
                "--compat=native",
                "--offline",
                "--diagnostics=json",
            ]))
            .is_ok()
        );
        // Book/profile WITHOUT a trust form: a discovered untrusted
        // config must never drive a build.
        for bad in [
            argv(&["build", "--target=pdf", "--output-dir=/tmp/dist"]),
            argv(&[
                "build",
                "/tmp/a.md",
                "--profile=draft",
                "--output-dir=/tmp/dist",
            ]),
            // Hardening's --no-config cannot combine with trust.
            argv(&[
                "build",
                "--target=pdf",
                "--output-dir=/tmp/dist",
                "--trust-config",
            ]),
            argv(&[
                "build",
                "--target=pdf",
                "--output-dir=/tmp/dist",
                "--config=/tmp/proj/weavon.yaml",
                "--no-config",
            ]),
            // --trust-config was removed upstream in v0.3.1.
            argv(&[
                "build",
                "--target=pdf",
                "--output-dir=/tmp/dist",
                "--trust-config",
                "--config=/tmp/proj/weavon.yaml",
            ]),
            // Engine exit-6 combinations.
            argv(&[
                "build",
                "/tmp/a.md",
                "--target=pdf",
                "--output-dir=/tmp/dist",
                "--config=/tmp/proj/weavon.yaml",
            ]),
            argv(&[
                "build",
                "--target=pdf",
                "-t",
                "docx",
                "--output-dir=/tmp/dist",
                "--config=/tmp/proj/weavon.yaml",
            ]),
            argv(&[
                "build",
                "--target=pdf",
                "--output-dir=/tmp/dist",
                "--config=/tmp/proj/weavon.yaml",
                "--data-dir=/tmp/data",
            ]),
            argv(&[
                "build",
                "/tmp/a.md",
                "--output-dir=/tmp/dist",
                "--cache-dir=/tmp/cache",
                "--no-cache",
            ]),
            // Relative inputs/output, legacy --clean, unknown flags.
            argv(&["build", "a.md", "--output-dir=/tmp/dist"]),
            argv(&["build", "/tmp/a.md", "--output-dir=dist"]),
            argv(&["build", "/tmp/a.md", "--output-dir=/tmp/dist", "--clean"]),
            argv(&["build", "/tmp/a.md", "--output-dir=/tmp/dist", "--sandbox"]),
            argv(&[
                "build",
                "/tmp/a.md",
                "--output-dir=/tmp/dist",
                "--filter=x.lua",
            ]),
            argv(&[
                "build",
                "--target=bogus fmt",
                "--output-dir=/tmp/dist",
                "--config=/tmp/proj/weavon.yaml",
            ]),
            argv(&["build", "/tmp/a.md", "--output-dir=/tmp/dist", "-j", "0"]),
            argv(&["build", "/tmp/a.md"]),
        ] {
            assert!(validate_argv(&bad).is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn argv_validation_rejects_bad_flag_anywhere() {
        let argv: Vec<String> = ["input.md", "-f", "markdown", "--lua-filter", "x.lua"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert!(validate_argv(&argv).is_err());
    }

    #[test]
    fn input_path_must_exist_and_be_file() {
        let dir = std::env::temp_dir().join("weavon-gui-sec-test");
        let _ = fs::create_dir_all(&dir);
        assert!(validate_input_path(&dir).is_err()); // a directory, not a file
        assert!(validate_input_path(&dir.join("nope.md")).is_err()); // missing
        let file = dir.join("ok.md");
        fs::write(&file, "# hi\n").unwrap();
        assert!(validate_input_path(&file).is_ok());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn output_must_not_equal_input() {
        let dir = std::env::temp_dir().join("weavon-gui-sec-test2");
        let _ = fs::create_dir_all(&dir);
        let file = dir.join("in.md");
        fs::write(&file, "# hi\n").unwrap();
        assert!(validate_output_path(&file, &file).is_err());
        // Same file via a different spelling (./in.md).
        let same = dir.join(".").join("in.md");
        assert!(validate_output_path(&file, &same).is_err());
        assert!(validate_output_path(&file, &dir.join("out.html")).is_ok());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn output_symlink_and_directory_refused() {
        // Engine v0.3.2: extract/chunk/diff/redact refuse these
        // (exit 6) but convert follows a symlink / blocks on a
        // FIFO, so the GUI refuses uniformly before any spawn.
        let dir = std::env::temp_dir().join("weavon-gui-sec-test-symlink");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("in.md");
        fs::write(&file, "# hi\n").unwrap();
        let target = dir.join("target.html");
        fs::write(&target, "old\n").unwrap();
        // A regular existing output may be overwritten.
        assert!(validate_output_path(&file, &target).is_ok());
        // A directory as output is refused.
        assert!(validate_output_path(&file, &dir).is_err());
        #[cfg(unix)]
        {
            let link = dir.join("link.html");
            std::os::unix::fs::symlink(&target, &link).unwrap();
            let err = validate_output_path(&file, &link).unwrap_err();
            assert!(err.contains("symbolic link"), "{err}");
            assert!(absolutize_output(&file, &link).is_err());
            // Dangling symlink too (target does not exist).
            let dangling = dir.join("dangling.html");
            std::os::unix::fs::symlink(dir.join("nope.html"), &dangling).unwrap();
            assert!(validate_output_path(&file, &dangling).is_err());
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn nul_byte_paths_rejected() {
        let bad = PathBuf::from("a\0b.md");
        assert!(validate_input_path(&bad).is_err());
    }

    #[test]
    fn verbatim_prefix_stripped_for_drive_paths_only() {
        assert_eq!(
            strip_verbatim_prefix(PathBuf::from(r"\\?\C:\docs\in.md")),
            PathBuf::from(r"C:\docs\in.md")
        );
        assert_eq!(
            strip_verbatim_prefix(PathBuf::from(r"\\?\UNC\server\share\in.md")),
            PathBuf::from(r"\\?\UNC\server\share\in.md")
        );
        assert_eq!(
            strip_verbatim_prefix(PathBuf::from("/tmp/in.md")),
            PathBuf::from("/tmp/in.md")
        );
    }

    #[test]
    fn absolutize_resolves_relative_paths() {
        let dir = std::env::temp_dir().join("weavon-gui-abs-test");
        let _ = fs::create_dir_all(&dir);
        let file = dir.join("in.md");
        fs::write(&file, "# hi\n").unwrap();
        let abs = absolutize_input(&file).unwrap();
        assert!(abs.is_absolute());
        let out = absolutize_output(&file, &dir.join("sub").join("out.html")).unwrap();
        assert!(out.is_absolute());
        assert!(out.ends_with("sub/out.html") || out.ends_with(r"sub\out.html"));
        assert!(absolutize_output(&file, &file).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn default_output_path_uses_stem_and_format() {
        let out = default_output_path(Path::new("/docs/note.md"), "html", None);
        assert_eq!(out, PathBuf::from("/docs/note.html"));
        let out = default_output_path(
            Path::new("/docs/note.md"),
            "pdf",
            Some(Path::new("/tmp/out")),
        );
        assert_eq!(out, PathBuf::from("/tmp/out/note.pdf"));
    }

    #[test]
    fn font_setup_flags_are_restricted() {
        // B: fonts/data-dir/fail-if-warnings with pinned values only.
        for ok in [
            "--fonts=list",
            "--fonts=arabic",
            "--data-dir=/tmp/app-data",
            r"--data-dir=C:\Users\a\AppData\Roaming\weavon-gui",
            "--fail-if-warnings",
            "--fail-if-warnings=true",
        ] {
            assert!(validate_flag(ok).is_ok(), "{ok}");
        }
        for bad in [
            "--fonts=all",
            "--fonts=cjk",
            "--fonts=japanese",
            "--fonts=",
            "--data-dir",
            "--data-dir=relative/path",
            "--data-dir=",
            "--fail-if-warnings=false",
            "--fail-if-warnings=yes",
        ] {
            assert!(validate_flag(bad).is_err(), "{bad} should be rejected");
        }
        let argv = |parts: &[&str]| parts.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(
            validate_argv(&argv(&[
                "setup",
                "--fonts",
                "list",
                "--dir",
                "/tmp/data/fonts"
            ]))
            .is_ok()
        );
        assert!(
            validate_argv(&argv(&[
                "setup",
                "--fonts",
                "arabic",
                "--from",
                "/tmp/from",
                "--dir",
                "/tmp/data/fonts"
            ]))
            .is_ok()
        );
        for bad in [
            argv(&["setup", "--fonts", "all", "--dir", "/tmp/data/fonts"]),
            argv(&["setup", "--fonts"]),
            argv(&[
                "setup", "--fonts", "arabic", "--from", "relative", "--dir", "/tmp/f",
            ]),
            argv(&["setup", "--fonts", "arabic", "--dir", "relative/fonts"]),
            argv(&["setup", "--fonts", "arabic", "--as-pandoc"]),
        ] {
            // --as-pandoc is not allowlisted at all: drop-in mode is
            // never reachable through this gate.
            assert!(validate_argv(&bad).is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn advanced_convert_option_flags_are_restricted() {
        // C: values verified live v0.3.0; anything else is refused
        // at the gate, not left for the engine to ignore/error on.
        for ok in [
            "--pdf-preset=article",
            "--pdf-preset=slides",
            "--pdf-standard=a-2b",
            "--pdf-standard=ua-1",
            "--toc-depth=1",
            "--toc-depth=6",
            "--wrap=none",
            "--eol=crlf",
            "--dpi=300",
            "--loss-report=json",
            "--format=json",
            "--fail-on=never",
            "--fail-on=dropped",
            "--metadata=title=My Title",
            "--reference-doc=/tmp/ref.docx",
            r"--reference-doc=C:\docs\ref.pptx",
            "--embed-resources",
            "--number-sections=true",
            "--math-svg",
        ] {
            assert!(validate_flag(ok).is_ok(), "{ok}");
        }
        for bad in [
            "--pdf-preset=bogus",
            "--pdf-preset",
            "--pdf-standard=none",
            "--pdf-standard=pdfa-2b",
            "--toc-depth=0",
            "--toc-depth=7",
            "--toc-depth=abc",
            "--wrap=20",
            "--eol=bogus",
            "--dpi=0",
            "--dpi=-5",
            "--dpi=72.5",
            "--loss-report",
            "--loss-report=human",
            "--loss-report-file=/tmp/x.json",
            "--format=human",
            "--format=sarif",
            "--fail-on=bogus",
            "--metadata=title",
            "--metadata==bad",
            "--metadata=bad key=v",
            "--reference-doc=ref.docx",
            "--reference-doc=/tmp/ref.md",
            "--reference-doc",
            "--embed-resources=false",
            "--self-contained=false",
            "--number-sections=false",
            "--math-svg=yes",
        ] {
            assert!(validate_flag(bad).is_err(), "{bad} should be rejected");
        }
    }

    #[test]
    fn audit_argv_category_is_restricted() {
        let argv = |parts: &[&str]| parts.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        for ok in [
            argv(&[
                "audit",
                "/tmp/in.md",
                "--to=plain",
                "--format=json",
                "--fail-on=never",
                "--compat=native",
            ]),
            argv(&["audit", "/tmp/in.docx", "--from=docx", "--to", "markdown"]),
            argv(&["audit", "/tmp/in.md", "-t", "pdf", "--fail-on=dropped"]),
        ] {
            assert!(validate_argv(&ok).is_ok(), "{ok:?}");
        }
        for bad in [
            // Hardening flags audit rejects (exit 6 live) must never
            // be appended or smuggled in.
            argv(&["audit", "/tmp/in.md", "--to=plain", "--offline"]),
            argv(&["audit", "/tmp/in.md", "--to=plain", "--no-config"]),
            argv(&["audit", "/tmp/in.md", "--to=plain", "--diagnostics=json"]),
            argv(&["audit", "/tmp/in.md", "--to=plain", "--output=/tmp/x"]),
            argv(&["audit", "/tmp/in.md", "--to=plain", "--sandbox"]),
            argv(&["audit", "/tmp/in.md", "--to=plain", "--track-changes=all"]),
            // Missing/invalid --to and --fail-on values.
            argv(&["audit", "/tmp/in.md"]),
            argv(&["audit", "/tmp/in.md", "--to"]),
            argv(&["audit", "/tmp/in.md", "--to=../evil"]),
            argv(&["audit", "/tmp/in.md", "--to=plain", "--fail-on=warning"]),
            argv(&["audit", "/tmp/in.md", "--to=plain", "--format=human"]),
            argv(&["audit", "/tmp/in.md", "--to=plain", "--compat=pandoc-3.14"]),
            argv(&["audit", "/tmp/in.md", "--to=plain", "--lua-filter=x.lua"]),
        ] {
            assert!(validate_argv(&bad).is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn convert_options_validation() {
        use crate::models::{ConvertRequest, MetadataEntry};
        let base = ConvertRequest {
            input_path: "/tmp/in.md".to_string(),
            from_format: "markdown".to_string(),
            to_format: "html".to_string(),
            ..Default::default()
        };
        assert!(validate_convert_options(&base).is_ok());
        // PDF-only options rejected for HTML (engine would ignore).
        let req = ConvertRequest {
            pdf_preset: Some("article".to_string()),
            ..base.clone()
        };
        assert!(validate_convert_options(&req).is_err());
        let req = ConvertRequest {
            to_format: "pdf".to_string(),
            pdf_preset: Some("report".to_string()),
            pdf_standard: Some("a-2b".to_string()),
            ..base.clone()
        };
        assert!(validate_convert_options(&req).is_ok());
        // HTML-only options rejected for PDF.
        let req = ConvertRequest {
            to_format: "pdf".to_string(),
            embed_resources: true,
            ..base.clone()
        };
        assert!(validate_convert_options(&req).is_err());
        // toc-depth without toc, and out of range.
        let req = ConvertRequest {
            toc_depth: Some(3),
            ..base.clone()
        };
        assert!(validate_convert_options(&req).is_err());
        let req = ConvertRequest {
            toc: true,
            toc_depth: Some(9),
            ..base.clone()
        };
        assert!(validate_convert_options(&req).is_err());
        // Metadata: duplicate keys and bad keys rejected.
        let req = ConvertRequest {
            metadata: vec![
                MetadataEntry {
                    key: "title".to_string(),
                    value: "A".to_string(),
                },
                MetadataEntry {
                    key: "title".to_string(),
                    value: "B".to_string(),
                },
            ],
            ..base.clone()
        };
        assert!(validate_convert_options(&req).is_err());
        let req = ConvertRequest {
            metadata: vec![MetadataEntry {
                key: "bad key".to_string(),
                value: "v".to_string(),
            }],
            ..base.clone()
        };
        assert!(validate_convert_options(&req).is_err());
        // Reference doc must match the target format.
        let req = ConvertRequest {
            to_format: "docx".to_string(),
            reference_doc: Some("/tmp/ref.pptx".to_string()),
            ..base
        };
        assert!(validate_convert_options(&req).is_err());
    }
    #[test]
    fn diagram_chart_specs_are_backend_built_only() {
        // Legal: plain token, and the two backend-built suffixes.
        for ok in [
            "markdown",
            "markdown+x_diagrams",
            "gfm+x_charts",
            "commonmark+x_diagrams+x_charts",
        ] {
            assert!(validate_input_format_spec(ok).is_ok(), "{ok}");
        }
        // No other extension, no duplicates, no non-Markdown base,
        // and the user token gate still rejects every `+`.
        for bad in [
            "markdown+smart",
            "markdown+x_include",
            "markdown+x_diagrams+x_diagrams",
            "docx+x_diagrams",
            "markdown_strict+x_charts",
            "markdown+",
            "+x_diagrams",
        ] {
            assert!(validate_input_format_spec(bad).is_err(), "{bad}");
            assert!(validate_format_token(bad).is_err(), "{bad}");
        }
        // Argv gate: -f spec checked, -t stays a plain token.
        let argv = |parts: &[&str]| parts.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(
            validate_argv(&argv(&[
                "/tmp/in.md",
                "-f",
                "markdown+x_diagrams+x_charts",
                "-t",
                "html",
                "-o",
                "/tmp/o.html",
            ]))
            .is_ok()
        );
        assert!(
            validate_argv(&argv(&[
                "/tmp/in.md",
                "-f",
                "markdown+x_include",
                "-t",
                "html",
            ]))
            .is_err()
        );
        assert!(
            validate_argv(&argv(&["/tmp/in.md", "-f", "markdown", "-t", "html+smart"])).is_err()
        );
        // Long flags starting with -t/-f letters are not glued
        // short flags (--toc must not parse as -t with value -oc).
        assert!(
            validate_argv(&argv(&[
                "/tmp/in.md",
                "-f",
                "markdown+x_diagrams",
                "-t",
                "html",
                "--toc",
                "--fail-if-warnings",
            ]))
            .is_ok()
        );
    }
    #[test]
    fn citation_lockfile_flags_are_value_and_shape_restricted() {
        let argv = |parts: &[&str]| parts.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // Legal shapes: repeated bibliography merges (verified live),
        // lockfile read-only and update, absolute paths only.
        for ok in [
            argv(&[
                "/tmp/in.md",
                "--citeproc",
                "--bibliography",
                "/tmp/a.bib",
                "--bibliography=/tmp/b.bib",
                "--csl",
                "/tmp/s.csl",
                "--resolve-citations=lockfile",
                "--citations-lockfile=/tmp/weavon-citations.lock.json",
                "-t",
                "html",
                "-o",
                "/tmp/out.html",
            ]),
            argv(&[
                "/tmp/in.md",
                "--citeproc",
                "--resolve-citations=update",
                "--citations-lockfile=/tmp/lock.json",
                "-t",
                "html",
                "-o",
                "/tmp/out.html",
            ]),
        ] {
            assert!(validate_argv(&ok).is_ok(), "{ok:?}");
        }
        for bad in [
            // off is the engine default; never built, refused.
            argv(&[
                "/tmp/in.md",
                "--citeproc",
                "--resolve-citations=off",
                "--citations-lockfile=/tmp/lock.json",
            ]),
            // Bare / separate-value resolve form.
            argv(&[
                "/tmp/in.md",
                "--citeproc",
                "--resolve-citations",
                "update",
                "--citations-lockfile=/tmp/lock.json",
            ]),
            // Resolve without lockfile (cwd-relative default) refused.
            argv(&["/tmp/in.md", "--citeproc", "--resolve-citations=update"]),
            // Lockfile without resolve refused.
            argv(&[
                "/tmp/in.md",
                "--citeproc",
                "--citations-lockfile=/tmp/lock.json",
            ]),
            // Resolve without citeproc refused (app always pairs them).
            argv(&[
                "/tmp/in.md",
                "--resolve-citations=lockfile",
                "--citations-lockfile=/tmp/lock.json",
            ]),
            // Relative lockfile / wrong extension refused.
            argv(&[
                "/tmp/in.md",
                "--citeproc",
                "--resolve-citations=lockfile",
                "--citations-lockfile=lock.json",
            ]),
            argv(&[
                "/tmp/in.md",
                "--citeproc",
                "--resolve-citations=lockfile",
                "--citations-lockfile=/tmp/lock.yaml",
            ]),
            // URL bibliography refused (engine could fetch it).
            argv(&[
                "/tmp/in.md",
                "--citeproc",
                "--bibliography",
                "https://example.com/refs.bib",
            ]),
            // Relative bibliography / CSL refused.
            argv(&["/tmp/in.md", "--citeproc", "--bibliography", "refs.bib"]),
            argv(&["/tmp/in.md", "--citeproc", "--csl=/tmp/style.txt"]),
            // Duplicates refused.
            argv(&["/tmp/in.md", "--citeproc", "--citeproc"]),
            argv(&[
                "/tmp/in.md",
                "--citeproc",
                "--resolve-citations=lockfile",
                "--resolve-citations=update",
                "--citations-lockfile=/tmp/lock.json",
            ]),
            // Not on subcommands.
            argv(&[
                "setup",
                "--citeproc",
                "--resolve-citations=update",
                "--citations-lockfile=/tmp/lock.json",
            ]),
            argv(&["chunk", "/tmp/in.md", "--citeproc"]),
        ] {
            assert!(validate_argv(&bad).is_err(), "{bad:?} should be refused");
        }
    }
}
