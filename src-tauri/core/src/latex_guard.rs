//! Guard for upstream Weavon issue #603 (open against v0.3.2,
//! verified live 2026-12-27): a hard line break after a `data:` URI
//! image is written to LaTeX as a bare `\\` line, because the image
//! itself is omitted. XeLaTeX then stops with "There's no line here
//! to end" and no PDF is made. Pandoc writes `\strut \\` instead.
//!
//! The GUI exposes LaTeX as a conversion target, so after a
//! successful LaTeX conversion whose input mentions a `data:` URI,
//! a line that is exactly `\\` is rewritten to `\strut \\` — the
//! Pandoc shape. A bare `\\` at the start of a paragraph is invalid
//! LaTeX in any case, and the rewrite is gated on the `data:` input
//! marker so ordinary documents are never touched. Remove this
//! guard when the pinned engine fixes #603.

use std::path::Path;

/// Rewrite bare `\\` lines to `\strut \\`. Returns `None` when
/// nothing changed, so callers can skip the write.
pub fn fix_bare_line_breaks(latex: &str) -> Option<String> {
    let mut changed = false;
    let mut out = String::with_capacity(latex.len() + 16);
    for line in latex.split_inclusive('\n') {
        let (body, ending) = match line.strip_suffix('\n') {
            Some(body) => (body.strip_suffix('\r').unwrap_or(body), "\n"),
            None => (line, ""),
        };
        if body.trim_end() == r"\\" {
            out.push_str(r"\strut \\");
            out.push_str(ending);
            changed = true;
        } else {
            out.push_str(line);
        }
    }
    changed.then_some(out)
}

/// Apply the #603 guard to a finished LaTeX conversion output.
/// Best-effort: any read/write failure leaves the engine output
/// untouched and is reported to the caller as `false` (not applied),
/// never as a conversion failure — the conversion itself succeeded.
pub fn guard_latex_output(input: &Path, output: &Path, to_format: &str) -> bool {
    if to_format != "latex" && to_format != "tex" {
        return false;
    }
    // Gate on the input actually carrying a data: URI (the #603
    // trigger). Binary inputs simply do not match.
    let Ok(input_text) = std::fs::read_to_string(input) else {
        return false;
    };
    if !input_text.contains("data:") {
        return false;
    }
    let Ok(latex) = std::fs::read_to_string(output) else {
        return false;
    };
    let Some(fixed) = fix_bare_line_breaks(&latex) else {
        return false;
    };
    std::fs::write(output, fixed).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bare_line_break_becomes_strut() {
        // The exact #603 output shape from the v0.3.2 binary.
        assert_eq!(
            fix_bare_line_breaks("\\\\\ntext\n").as_deref(),
            Some("\\strut \\\\\ntext\n")
        );
    }

    #[test]
    fn ordinary_latex_untouched() {
        assert_eq!(fix_bare_line_breaks("hello \\\\\nworld\n"), None);
        assert_eq!(fix_bare_line_breaks("\\strut \\\\\ntext\n"), None);
        assert_eq!(fix_bare_line_breaks("no breaks\n"), None);
    }

    #[test]
    fn guard_gates_on_format_and_data_uri() {
        let dir = std::env::temp_dir().join("weavon-gui-latex-guard-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let input = dir.join("in.md");
        let output = dir.join("out.tex");
        std::fs::write(&input, "![](data:image/png;base64,iVBORw0KGgo=)\\\ntext\n").unwrap();
        std::fs::write(&output, "\\\\\ntext\n").unwrap();
        assert!(guard_latex_output(&input, &output, "latex"));
        assert_eq!(
            std::fs::read_to_string(&output).unwrap(),
            "\\strut \\\\\ntext\n"
        );
        // Non-LaTeX target: untouched even with a data: input.
        std::fs::write(&output, "\\\\\ntext\n").unwrap();
        assert!(!guard_latex_output(&input, &output, "html"));
        assert_eq!(std::fs::read_to_string(&output).unwrap(), "\\\\\ntext\n");
        // No data: URI in the input: untouched.
        std::fs::write(&input, "plain\\\ntext\n").unwrap();
        assert!(!guard_latex_output(&input, &output, "latex"));
        assert_eq!(std::fs::read_to_string(&output).unwrap(), "\\\\\ntext\n");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
