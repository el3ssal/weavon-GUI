//! Path validation and the flag allowlist.
//!
//! Rules enforced here (see `docs/ENGINE_PIN.md` and
//! `docs/IMPLEMENTATION_PLAN.md` §2–§3):
//! - argv arrays only, never shell strings (the engine module guarantees
//!   this; this module guarantees the argv *contents* are safe).
//! - No auto-run of filters, Lua code, configs, or network features.
//! - Input paths must exist and be files; output must not equal input;
//!   output parents must exist or be creatable.
//! - Only flags on the verified allowlist may reach the engine.

use std::path::{Path, PathBuf};

/// The verified flag allowlist (Weavon v0.3.0 only — see `docs/ENGINE_PIN.md`).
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
    // Arabic font setup + PDF glyph guard (verified v0.3.0 live, B):
    // setup --fonts list|arabic [--from DIR] --dir DIR, and
    // convert/build --data-dir=<abs> --fail-if-warnings.
    "fonts",
    "data-dir",
    "fail-if-warnings",
    // Informational.
    "list-input-formats",
    "list-output-formats",
    "version",
    "help",
    // Misc.
    "jobs",
    "base-url",
    "pdf-fallback",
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
pub const FORBIDDEN_FLAGS: &[&str] = &[
    "filter",
    "lua-filter",
    "request-header",
    "no-check-certificate",
    "trust-config",
    "ocr",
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
                "flag --{name} is not on the verified allowlist for Weavon v0.3.0; refusing"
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
            // `--profile` also accepts a separate value token; that form is
            // checked in `validate_argv`, which can see the next token.
            ("profile", Some(v)) if !matches!(v, "pii" | "secrets" | "metadata" | "all") => Err(
                format!("only --profile pii|secrets|metadata|all is allowed, got --profile={v}"),
            ),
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
            _ => Ok(()),
        }
    } else if let Some(short) = flag.strip_prefix('-') {
        // Short flags: allow one char, or a char glued to its value (e.g. `-fmarkdown`).
        let c = short.chars().next().unwrap_or('\0');
        if !ALLOWED_SHORT_FLAGS.contains(&c) {
            return Err(format!(
                "flag -{c} is not on the verified allowlist for Weavon v0.3.0; refusing"
            ));
        }
        Ok(())
    } else {
        // Not a flag at all (a positional argument) — allowed; positional
        // values are validated by the path checks, not here.
        Ok(())
    }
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

/// Validate a whole argv slice: every token starting with `-` must pass
/// [`validate_flag`]. Also rejects a bare `--` separator being smuggled in
/// as a flag value (positional args after `--` are not used by this app).
pub fn validate_argv(argv: &[String]) -> Result<(), String> {
    let mut i = 0;
    while i < argv.len() {
        let arg = &argv[i];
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
            "--trust-config",
            "--ocr",
            "--allow-network",
        ] {
            let err = validate_flag(flag).unwrap_err();
            assert!(err.contains("forbidden"), "{flag}: {err}");
        }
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
        assert_eq!(ALLOWED_LONG_FLAGS.len(), 71);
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
        assert!(validate_flag("--profile=everything").is_err());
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
}
