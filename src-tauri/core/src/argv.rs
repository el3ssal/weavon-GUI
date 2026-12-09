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
//! | chunk / diff / inspect / fmt / init / redact / doctor / setup | yes | no | no | no |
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

use crate::models::ConvertRequest;

/// Subcommands this app runs. Anything else as the first token is the
/// default conversion invocation (first token = input path).
const SUBCOMMANDS: &[&str] = &[
    "convert", "chunk", "diff", "lint", "inspect", "fmt", "build", "init", "redact", "doctor",
    "setup",
];

/// True for argv shapes that run a conversion: explicit `convert`,
/// `build`, or the default invocation (first token = input path).
/// These are exactly the commands verified to accept `--data-dir`
/// (font pack lookup) on top of the full hardening set; every other
/// subcommand rejects it. Single definition so the hardening matrix
/// and the spawn gate can never drift apart.
pub fn is_conversion_argv(argv: &[String]) -> bool {
    let first = argv.first().map(String::as_str).unwrap_or("");
    matches!(first, "convert" | "build")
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
        "convert" | "build" => {
            push(&mut out, "--no-config");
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
        req.from_format.clone(),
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
    {
        argv.push("--pdf-engine=embedded".to_string());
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
/// NEVER `--trust-config`.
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

/// Render one document to standalone HTML (Reader/Editor preview).
pub fn render_argv(input: &str, from_format: &str, output: &str) -> Vec<String> {
    vec![
        input.to_string(),
        "-f".to_string(),
        from_format.to_string(),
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
            security::validate_argv(&render_argv("/tmp/in.md", "markdown", "/tmp/o.html")).is_ok()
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
}
