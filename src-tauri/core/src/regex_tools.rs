//! Regex find/replace with preview — never writes without an explicit
//! confirm (separate `regex_preview` and `regex_apply` commands).
//!
//! Uses the `regex` crate (standard, audited; added to `core/Cargo.toml`
//! with a lockfile entry). Invalid patterns are reported with the
//! crate's own error message plus a hint, so the user can fix the
//! pattern instead of guessing what went wrong.

use crate::models::{RegexApplyResult, RegexMatch, RegexPreviewResult};
use crate::security;
use regex::Regex;
use std::path::Path;

/// Compile a pattern, mapping the crate error into an actionable message.
pub fn compile_pattern(pattern: &str) -> Result<Regex, String> {
    if pattern.is_empty() {
        return Err("regex pattern must not be empty".to_string());
    }
    Regex::new(pattern).map_err(|e| {
        format!(
            "invalid regex pattern {pattern:?}: {e}. \
             Check for unbalanced brackets, parentheses, or a trailing backslash."
        )
    })
}

/// Find all matches in `text`, with 1-based line/column and the full
/// line for context. Column is the 1-based character column (not bytes),
/// so it stays correct for Arabic/Unicode text.
pub fn find_matches(text: &str, pattern: &str) -> Result<Vec<RegexMatch>, String> {
    let re = compile_pattern(pattern)?;
    let mut out = Vec::new();
    // Precompute byte offset of each line start.
    let mut line_starts: Vec<usize> = vec![0];
    for (i, b) in text.bytes().enumerate() {
        if b == b'\n' {
            line_starts.push(i + 1);
        }
    }
    for m in re.find_iter(text) {
        let start = m.start();
        let line_idx = match line_starts.binary_search(&start) {
            Ok(i) => i,
            Err(i) => i - 1,
        };
        let line_start = line_starts[line_idx];
        let line_end = text[line_start..]
            .find('\n')
            .map(|i| line_start + i)
            .unwrap_or(text.len());
        let line_text = text[line_start..line_end].to_string();
        let column = text[line_start..start].chars().count() + 1;
        out.push(RegexMatch {
            line: (line_idx + 1) as u32,
            column: column as u32,
            matched: m.as_str().to_string(),
            line_text,
        });
    }
    Ok(out)
}

/// Build a unified-style before/after preview for a replacement.
/// Only lines that change are shown, each as `- <before>` / `+ <after>`.
/// `$name` / `$1` group references in `replacement` follow `regex` crate
/// rules (documented in the returned preview header when groups exist).
pub fn preview_replacement(
    text: &str,
    pattern: &str,
    replacement: &str,
) -> Result<RegexPreviewResult, String> {
    let re = compile_pattern(pattern)?;
    let matches = find_matches(text, pattern)?;
    let mut preview_lines: Vec<String> = Vec::new();
    for line in text.lines() {
        let replaced = re.replace_all(line, replacement);
        if replaced != line {
            preview_lines.push(format!("- {line}"));
            preview_lines.push(format!("+ {replaced}"));
        }
    }
    let replacement_count = matches.len();
    let preview = if preview_lines.is_empty() {
        "No lines change.".to_string()
    } else {
        preview_lines.join("\n")
    };
    Ok(RegexPreviewResult {
        matches,
        preview,
        replacement_count,
    })
}

/// Apply a replacement to the file at `path` (writes in place).
/// Callers must have shown the user a preview first.
pub fn apply_replacement(
    path: &Path,
    pattern: &str,
    replacement: &str,
) -> Result<RegexApplyResult, String> {
    security::validate_input_path(path)?;
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
    let re = compile_pattern(pattern)?;
    let count = re.find_iter(&text).count();
    let replaced = re.replace_all(&text, replacement).into_owned();
    std::fs::write(path, &replaced).map_err(|e| format!("cannot write {}: {e}", path.display()))?;
    Ok(RegexApplyResult {
        replacements: count,
        output_path: path.display().to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_matches_with_line_and_column() {
        let text = "hello world\nfoo hello bar\nhello\n";
        let matches = find_matches(text, "hello").unwrap();
        assert_eq!(matches.len(), 3);
        assert_eq!(matches[0].line, 1);
        assert_eq!(matches[0].column, 1);
        assert_eq!(matches[1].line, 2);
        assert_eq!(matches[1].column, 5);
        assert_eq!(matches[2].line, 3);
    }

    #[test]
    fn column_counts_chars_not_bytes_for_arabic() {
        let text = "مرحبا hello\n";
        let matches = find_matches(text, "hello").unwrap();
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0].column, 7); // 5 Arabic letters + 1 space + 1
    }

    #[test]
    fn preview_shows_before_after_and_counts() {
        let text = "foo 123\nbar 456\n";
        let preview = preview_replacement(text, r"\d+", "NUM").unwrap();
        assert_eq!(preview.replacement_count, 2);
        assert!(preview.preview.contains("- foo 123"));
        assert!(preview.preview.contains("+ foo NUM"));
    }

    #[test]
    fn invalid_pattern_is_actionable() {
        let err = find_matches("x", "(unclosed").unwrap_err();
        assert!(err.contains("invalid regex pattern"));
        assert!(
            err.contains("unbalanced") || err.contains("unclosed") || err.contains("parenthes")
        );
    }

    #[test]
    fn group_references_work_in_replacement() {
        let text = "John Smith\n";
        let preview = preview_replacement(text, r"(\w+) (\w+)", "$2, $1").unwrap();
        assert!(preview.preview.contains("+ Smith, John"));
    }

    #[test]
    fn apply_writes_file() {
        let dir = std::env::temp_dir().join("weavon-gui-regex-test");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("doc.md");
        std::fs::write(&file, "a 1 b 2\n").unwrap();
        let result = apply_replacement(&file, r"\d", "N").unwrap();
        assert_eq!(result.replacements, 2);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "a N b N\n");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
