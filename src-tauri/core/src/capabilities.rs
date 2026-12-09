//! Runtime capability discovery.
//!
//! Format lists and subcommands are NEVER hard-coded: they are read from the
//! bundled binary at runtime (`--version`, `--list-input-formats`,
//! `--list-output-formats`, `--help`, `doctor`). Parsers are tolerant —
//! unknown lines are skipped and the raw output is kept by callers — so a
//! future engine version that adds a format or rewords a line degrades
//! gracefully instead of failing.

use crate::engine::Engine;
use crate::models::Capabilities;
use std::sync::{Arc, Mutex, OnceLock};

/// Parse the output of `weavon --list-input-formats` /
/// `--list-output-formats`: one format name per line, blank lines ignored.
pub fn parse_format_list(output: &str) -> Vec<String> {
    output
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect()
}

/// Parse the `Commands:` section of `weavon --help` into subcommand names.
/// Real shape (v0.3.0; v0.2.0 had no category headers):
/// ```text
/// Commands:
///   Convert:
///     convert      Convert files or stdin ...
///     build        Convert many files ...
///   Check and compare:
///     lint         Check a document ...
/// ```
/// Category header lines (a single token ending in `:`) are skipped.
pub fn parse_subcommands(help: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_commands = false;
    for line in help.lines() {
        let trimmed = line.trim();
        if trimmed == "Commands:" {
            in_commands = true;
            continue;
        }
        if in_commands {
            if trimmed.is_empty() {
                break;
            }
            // A new section starts at column 0 without leading spaces.
            if !line.starts_with(' ') && !line.starts_with('\t') {
                break;
            }
            if let Some(name) = trimmed.split_whitespace().next() {
                // Skip v0.3.0 category headers ("Convert:",
                // "AI and retrieval:", ...): a heading line ends in ':',
                // a subcommand line never does (it carries a description).
                if !trimmed.ends_with(':') {
                    out.push(name.to_string());
                }
            }
        }
    }
    out
}

/// Parse the `pdf engines:` section of `weavon doctor` into the engines
/// that are actually available. Real shape (v0.3.0, Linux VM):
/// ```text
/// pdf engines:
///   embedded: built-in (pure Rust)
///   pdflatex: not found
///   ...
/// ```
/// Only engines whose status does NOT start with `not found` are returned.
pub fn parse_pdf_engines(doctor: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_section = false;
    for line in doctor.lines() {
        let trimmed = line.trim();
        if trimmed == "pdf engines:" {
            in_section = true;
            continue;
        }
        if in_section {
            if trimmed.is_empty() {
                break;
            }
            if !line.starts_with(' ') && !line.starts_with('\t') {
                break;
            }
            if let Some((name, status)) = trimmed.split_once(':') {
                let name = name.trim();
                let status = status.trim();
                if !name.is_empty() && !status.to_lowercase().starts_with("not found") {
                    out.push(name.to_string());
                }
            }
        }
    }
    out
}

/// Discover capabilities by running the engine. Each probe is independent:
/// a failing probe yields an empty list for that field rather than failing
/// the whole discovery, and the error is returned only if `--version` itself
/// fails (without a version there is nothing to pin the discovery to).
pub fn discover(engine: &Engine) -> Result<Capabilities, String> {
    use crate::engine::QUICK_TIMEOUT;
    let (version, _) = engine.version()?;

    // A truncated probe would silently advertise an incomplete format
    // list; treat truncation as a failed probe instead.
    let probe = |flag: &str| -> Vec<String> {
        match engine.run(&[flag.to_string()], QUICK_TIMEOUT) {
            Ok(o) if !o.truncated_stdout => parse_format_list(&o.stdout),
            _ => Vec::new(),
        }
    };
    let input_formats = probe("--list-input-formats");
    let output_formats = probe("--list-output-formats");
    let subcommands = engine
        .run(&["--help".to_string()], QUICK_TIMEOUT)
        .ok()
        .filter(|o| !o.truncated_stdout)
        .map(|o| parse_subcommands(&o.stdout))
        .unwrap_or_default();
    let pdf_engines = engine
        .doctor()
        .map(|d| parse_pdf_engines(&d))
        .unwrap_or_default();

    Ok(Capabilities {
        version,
        input_formats,
        output_formats,
        subcommands,
        pdf_engines,
    })
}

/// Cached capability registry: discovery runs once per process, then the
/// result is reused. The engine binary is pinned, so capabilities cannot
/// change while the app is running.
pub struct CapabilityRegistry {
    engine: Engine,
    cache: OnceLock<Arc<Mutex<Option<Capabilities>>>>,
}

impl CapabilityRegistry {
    pub fn new(engine: Engine) -> Self {
        Self {
            engine,
            cache: OnceLock::new(),
        }
    }

    pub fn get(&self) -> Result<Capabilities, String> {
        let slot = self.cache.get_or_init(|| Arc::new(Mutex::new(None)));
        let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(caps) = guard.as_ref() {
            return Ok(caps.clone());
        }
        let caps = discover(&self.engine)?;
        *guard = Some(caps.clone());
        Ok(caps)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_list_parses_and_skips_blanks() {
        let out = "markdown\n\nhtml\n  pdf  \n";
        assert_eq!(parse_format_list(out), vec!["markdown", "html", "pdf"]);
    }

    #[test]
    fn subcommands_parse_from_real_help() {
        // v0.3.0 shape: category headers between subcommand groups.
        let help = "Weavon converts documents between formats and speaks Pandoc 3.14.\n\nCommands:\n  Convert:\n    convert      Convert files or stdin\n    build        Convert many files\n  AI and retrieval:\n    chunk        Split a document\n    redact       Redact PII\n\nPandoc drop-in mode: invoke as 'pandoc'.\n";
        assert_eq!(
            parse_subcommands(help),
            vec!["convert", "build", "chunk", "redact"]
        );
    }

    #[test]
    fn subcommands_empty_when_section_missing() {
        assert!(parse_subcommands("no commands here\n").is_empty());
    }

    #[test]
    fn pdf_engines_parse_from_real_doctor() {
        let doctor = "weavon 0.3.0\nmode: native\npdf engines:\n  embedded: built-in (pure Rust)\n  pdflatex: not found\n  xelatex: not found\n";
        assert_eq!(parse_pdf_engines(doctor), vec!["embedded"]);
    }

    #[test]
    fn pdf_engines_empty_when_section_missing() {
        assert!(parse_pdf_engines("nothing\n").is_empty());
    }

    #[test]
    fn format_list_from_captured_real_output() {
        // First lines of the real `weavon --list-input-formats` (v0.3.0).
        let out = "asciidoc\nbiblatex\nbibtex\nbits\ncommonmark\n";
        let formats = parse_format_list(out);
        assert_eq!(formats.len(), 5);
        assert!(!formats.contains(&"markdown".to_string())); // not in this sample
        assert!(formats.contains(&"asciidoc".to_string()));
    }
}
