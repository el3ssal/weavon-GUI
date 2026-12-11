//! Pure Markdown helpers: frontmatter, outline, section moves, merge and
//! split. No I/O, no engine — every function here is unit-testable in
//! isolation. Merge/split are implemented in the core (pure Rust); they are
//! NOT engine features (Weavon 0.2.0 has no native merge/split command).

use crate::models::{FrontmatterField, Heading};

/// Split `text` into `(fields, body, had_frontmatter)`.
///
/// A frontmatter block is a leading `---` line, flat `key: value` lines,
/// and a closing `---` line. Single/double quotes around a value are
/// stripped; blank lines and `#` comment lines are ignored. Anything that
/// does not look like that returns `had_frontmatter = false` with the text
/// untouched as `body`.
pub fn parse_frontmatter(text: &str) -> (Vec<(String, String)>, String, bool) {
    let mut lines = text.lines();
    let first = match lines.next() {
        Some(l) => l,
        None => return (Vec::new(), String::new(), false),
    };
    if first.trim() != "---" {
        return (Vec::new(), text.to_string(), false);
    }
    let mut fields: Vec<(String, String)> = Vec::new();
    let mut body_start: Option<usize> = None;
    // Byte offset just past the opening `---` line (including its newline).
    let mut offset = first.len();
    if text.as_bytes().get(offset) == Some(&b'\n') {
        offset += 1;
    } else if text.as_bytes().get(offset) == Some(&b'\r') {
        offset += 1;
        if text.as_bytes().get(offset) == Some(&b'\n') {
            offset += 1;
        }
    }
    for line in lines {
        let line_len = line.len();
        // Account for the line ending when advancing the offset.
        let mut next = offset + line_len;
        if text.as_bytes().get(next) == Some(&b'\r') {
            next += 1;
        }
        if text.as_bytes().get(next) == Some(&b'\n') {
            next += 1;
        }
        if line.trim() == "---" {
            body_start = Some(next);
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            offset = next;
            continue;
        }
        if let Some((key, value)) = trimmed.split_once(':') {
            let key = key.trim().to_string();
            if !key.is_empty() {
                fields.push((key, unquote(value.trim())));
            }
        }
        offset = next;
    }
    match body_start {
        Some(start) => (fields, text[start..].to_string(), true),
        None => (Vec::new(), text.to_string(), false),
    }
}

/// Strip one pair of matching single or double quotes from a value.
/// For double-quoted values, `\"` and `\\` escapes are undone so that
/// `render_frontmatter` output parses back to the original value.
fn unquote(value: &str) -> String {
    let v = value.trim();
    if v.len() >= 2 {
        let bytes = v.as_bytes();
        let first = bytes[0];
        let last = bytes[v.len() - 1];
        if first == b'"' && last == b'"' {
            let inner = &v[1..v.len() - 1];
            let mut out = String::with_capacity(inner.len());
            let mut chars = inner.chars();
            while let Some(c) = chars.next() {
                if c == '\\' {
                    match chars.next() {
                        Some('"') => out.push('"'),
                        Some('\\') => out.push('\\'),
                        Some(other) => {
                            out.push('\\');
                            out.push(other);
                        }
                        None => out.push('\\'),
                    }
                } else {
                    out.push(c);
                }
            }
            return out;
        }
        if first == b'\'' && last == b'\'' {
            return v[1..v.len() - 1].replace("''", "'");
        }
    }
    v.to_string()
}

/// Rebuild a frontmatter block from `fields`: `---\nkey: value\n---\n`.
///
/// Values containing `: `, `#`, or a leading/trailing space are double
/// quoted (with `"` and `\` escaped). The closing `---` is followed by a
/// single newline; the caller prepends this to the body.
pub fn render_frontmatter(fields: &[(String, String)]) -> String {
    let mut out = String::from("---\n");
    for (key, value) in fields {
        out.push_str(key);
        out.push_str(": ");
        out.push_str(&quote_value(value));
        out.push('\n');
    }
    out.push_str("---\n");
    out
}

fn quote_value(value: &str) -> String {
    let needs_quotes = value.contains(": ")
        || value.contains('#')
        || value.contains('"')
        || value.starts_with('\'')
        || value.starts_with(' ')
        || value.ends_with(' ')
        || value.is_empty();
    if !needs_quotes {
        return value.to_string();
    }
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        if c == '"' || c == '\\' {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

/// Parse `text` into `(FrontmatterField, raw)` where `raw` is the inner
/// text between the delimiters ("" when there is no frontmatter).
pub fn parse_frontmatter_fields(text: &str) -> (Vec<FrontmatterField>, String) {
    let (fields, _body, had) = parse_frontmatter(text);
    if !had {
        return (Vec::new(), String::new());
    }
    // Re-derive `raw`: the lines between the two `---` delimiters.
    let mut lines = text.lines();
    let _ = lines.next(); // opening delimiter
    let mut raw_lines: Vec<&str> = Vec::new();
    for line in lines {
        if line.trim() == "---" {
            break;
        }
        raw_lines.push(line);
    }
    let raw = if raw_lines.is_empty() {
        String::new()
    } else {
        let mut s = raw_lines.join("\n");
        s.push('\n');
        s
    };
    (
        fields
            .into_iter()
            .map(|(key, value)| FrontmatterField { key, value })
            .collect(),
        raw,
    )
}

/// Extract ATX headings (`#` … `######`) with 1-based line numbers.
/// A heading needs 1–6 `#` followed by a space (or end of line); a line
/// of 7+ `#` is not a heading.
pub fn extract_outline(text: &str) -> Vec<Heading> {
    let mut out = Vec::new();
    // Fence-aware (CORE-23): headings inside fenced code blocks are
    // code, not outline entries — split/move rely on this.
    let mut fence: Option<(u8, usize)> = None;
    for (idx, line) in text.lines().enumerate() {
        let indent = line.len() - line.trim_start_matches(' ').len();
        let trimmed = line.trim_start();
        if indent <= 3 {
            let bytes = trimmed.as_bytes();
            if !bytes.is_empty() && (bytes[0] == b'`' || bytes[0] == b'~') {
                let ch = bytes[0];
                let run = bytes.iter().take_while(|b| **b == ch).count();
                if run >= 3 {
                    match fence {
                        None => {
                            // Backtick fence info may not contain backticks.
                            if ch != b'`' || !trimmed[run..].contains('`') {
                                fence = Some((ch, run));
                            }
                            continue;
                        }
                        Some((open_ch, open_len))
                            if ch == open_ch
                                && run >= open_len
                                && trimmed[run..].trim().is_empty() =>
                        {
                            fence = None;
                            continue;
                        }
                        _ => {}
                    }
                }
            }
        }
        if fence.is_some() || indent > 3 {
            continue;
        }
        let hashes = trimmed.chars().take_while(|c| *c == '#').count();
        if hashes == 0 || hashes > 6 {
            continue;
        }
        let rest = &trimmed[hashes..];
        // `#######` is not a heading; `#Title` (no space) is not either.
        if rest.is_empty() {
            out.push(Heading {
                level: hashes as u32,
                title: String::new(),
                line: (idx + 1) as u32,
            });
        } else if rest.starts_with(' ') || rest.starts_with('\t') {
            // Only a closing sequence preceded by a space is
            // stripped: `## C#` keeps its `#` (CORE-23).
            let mut title = rest.trim();
            let closing = title.len() - title.trim_end_matches('#').len();
            if closing > 0 && title[..title.len() - closing].ends_with([' ', '\t']) {
                title = title[..title.len() - closing].trim_end();
            }
            let title = title.to_string();
            out.push(Heading {
                level: hashes as u32,
                title,
                line: (idx + 1) as u32,
            });
        }
    }
    out
}

/// Split `text` into lines keeping the trailing `\n` on each line
/// (except possibly the last), so a join reproduces the original text.
fn split_lines_keep_ends(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut start = 0;
    for (i, b) in text.bytes().enumerate() {
        if b == b'\n' {
            lines.push(&text[start..=i]);
            start = i + 1;
        }
    }
    if start < text.len() {
        lines.push(&text[start..]);
    }
    lines
}

/// Move the section starting at the ATX heading on 1-based `line`
/// (the heading plus its content, up to the next heading of the same or
/// a higher level) before (`up = true`) or after (`up = false`) the
/// adjacent section of the same level.
///
/// Errors when there is no ATX heading on `line`, or when there is no
/// adjacent section of the same level in the requested direction.
pub fn move_heading_block(text: &str, line: u32, up: bool) -> Result<String, String> {
    let lines = split_lines_keep_ends(text);
    let idx = (line as usize).checked_sub(1).ok_or_else(|| {
        format!(
            "line {line} is out of range (document has {} lines)",
            lines.len()
        )
    })?;
    if idx >= lines.len() {
        return Err(format!(
            "line {line} is out of range (document has {} lines)",
            lines.len()
        ));
    }
    let headings = extract_outline(text);
    let target = headings
        .iter()
        .find(|h| h.line == line)
        .ok_or_else(|| format!("no ATX heading on line {line}"))?;
    let level = target.level;

    // Section boundaries: for each heading of this level, its section runs
    // until the next heading of level <= `level` (exclusive).
    let same_level: Vec<&Heading> = headings.iter().filter(|h| h.level == level).collect();
    let pos = same_level
        .iter()
        .position(|h| h.line == line)
        .ok_or_else(|| format!("no ATX heading on line {line}"))?;
    let neighbour = if up {
        if pos == 0 {
            return Err(format!(
                "heading on line {line} is already the first level-{level} section"
            ));
        }
        same_level[pos - 1]
    } else {
        match same_level.get(pos + 1) {
            Some(h) => h,
            None => {
                return Err(format!(
                    "heading on line {line} is already the last level-{level} section"
                ));
            }
        }
    };

    // The two sections must be adjacent: a higher-level heading (smaller
    // level number) between them means they belong to different parents
    // and cannot be swapped without losing the content in between.
    let (lo, hi) = if up {
        (neighbour.line, target.line)
    } else {
        (target.line, neighbour.line)
    };
    if headings
        .iter()
        .any(|h| h.line > lo && h.line < hi && h.level < level)
    {
        return Err(format!(
            "heading on line {line} has no adjacent level-{level} section \
             (a higher-level heading separates them)"
        ));
    }

    // Byte ranges are computed in lines. The section starting at heading H
    // ends at the line before the next heading of level <= H.level —
    // excluding trailing blank lines: the blank lines between sections
    // are separators that stay in place when sections are swapped, so a
    // move never drags a separator along or strands one.
    let section_end = |start_line: u32| -> usize {
        let mut end = lines.len();
        for h in &headings {
            if h.line > start_line && h.level <= level {
                end = (h.line - 1) as usize;
                break;
            }
        }
        while end > (start_line - 1) as usize && lines[end - 1].trim().is_empty() {
            end -= 1;
        }
        end
    };

    let target_start = (target.line - 1) as usize;
    let target_end = section_end(target.line);
    let neighbour_start = (neighbour.line - 1) as usize;
    let neighbour_end = section_end(neighbour.line);

    let mut out = String::new();
    if up {
        // [before neighbour][target][separator][neighbour][after target]
        for l in &lines[..neighbour_start] {
            out.push_str(l);
        }
        for l in &lines[target_start..target_end] {
            out.push_str(l);
        }
        for l in &lines[neighbour_end..target_start] {
            out.push_str(l);
        }
        for l in &lines[neighbour_start..neighbour_end] {
            out.push_str(l);
        }
        for l in &lines[target_end..] {
            out.push_str(l);
        }
    } else {
        // [before target][neighbour][separator][target][after neighbour]
        for l in &lines[..target_start] {
            out.push_str(l);
        }
        for l in &lines[neighbour_start..neighbour_end] {
            out.push_str(l);
        }
        for l in &lines[target_end..neighbour_start] {
            out.push_str(l);
        }
        for l in &lines[target_start..target_end] {
            out.push_str(l);
        }
        for l in &lines[neighbour_end..] {
            out.push_str(l);
        }
    }
    Ok(out)
}

/// Join documents with `separator`. An empty separator means the default
/// `"\n\n---\n\n"`.
pub fn merge_documents(docs: &[String], separator: &str) -> String {
    let sep = if separator.is_empty() {
        "\n\n---\n\n"
    } else {
        separator
    };
    docs.join(sep)
}

/// Split `text` into one part per heading of exactly `level`.
///
/// Content before the first such heading is dropped (it belongs to no
/// section at this level — e.g. a document title or preamble). Each part
/// starts with its heading line and runs until the next heading of the
/// same level (exclusive). A document with no heading of `level` yields
/// no parts.
pub fn split_by_heading(text: &str, level: u32) -> Vec<(String, String)> {
    let lines = split_lines_keep_ends(text);
    let headings = extract_outline(text);
    let targets: Vec<&Heading> = headings.iter().filter(|h| h.level == level).collect();
    let mut parts = Vec::new();
    for (i, h) in targets.iter().enumerate() {
        let start = (h.line - 1) as usize;
        let end = match targets.get(i + 1) {
            Some(next) => (next.line - 1) as usize,
            None => lines.len(),
        };
        let mut content = String::new();
        for l in &lines[start..end] {
            content.push_str(l);
        }
        parts.push((h.title.clone(), content));
    }
    parts
}

/// Lowercase slug: spaces → `-`, keep alphanumerics (incl. Arabic) and `[-_]`, collapse
/// repeated `-`, trim leading/trailing `-`. Returns "" for a title with
/// no usable characters; the caller falls back to `part-N`.
pub fn slugify(title: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for c in title.to_lowercase().chars() {
        if c == ' ' {
            if !out.is_empty() && !last_dash {
                out.push('-');
                last_dash = true;
            }
        } else if c.is_alphanumeric() || c == '-' || c == '_' {
            // Keep `_` (documented) and non-ASCII letters (Arabic
            // titles slug to themselves, not "" — CORE-23).
            if c == '_' {
                out.push('_');
                last_dash = false;
            } else if c == '-' {
                if !out.is_empty() && !last_dash {
                    out.push('-');
                    last_dash = true;
                }
            } else {
                out.push(c);
                last_dash = false;
            }
        }
        // All other characters are dropped.
    }
    while out.ends_with('-') {
        out.pop();
    }
    out
}

/// FNV-1a 64-bit hash of `text`, as 16 lowercase hex digits.
/// No new dependency — used for document/snapshot identity.
pub fn content_hash(text: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in text.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frontmatter_parses_and_round_trips() {
        let text = "---\ntitle: My Doc\nauthor: \"Ahmed Elassal\"\ntags: notes\n---\n# Hello\n";
        let (fields, body, had) = parse_frontmatter(text);
        assert!(had);
        assert_eq!(
            fields,
            vec![
                ("title".to_string(), "My Doc".to_string()),
                ("author".to_string(), "Ahmed Elassal".to_string()),
                ("tags".to_string(), "notes".to_string()),
            ]
        );
        assert_eq!(body, "# Hello\n");
        let rendered = render_frontmatter(&fields);
        assert_eq!(
            rendered,
            "---\ntitle: My Doc\nauthor: Ahmed Elassal\ntags: notes\n---\n"
        );
        let (fields2, body2, had2) = parse_frontmatter(&format!("{rendered}{body}"));
        assert!(had2);
        assert_eq!(fields2, fields);
        assert_eq!(body2, body);
    }

    #[test]
    fn frontmatter_absent_and_unclosed() {
        let plain = "# No frontmatter\n";
        let (fields, body, had) = parse_frontmatter(plain);
        assert!(!had);
        assert!(fields.is_empty());
        assert_eq!(body, plain);

        let unclosed = "---\ntitle: x\n# body, no closing delimiter\n";
        let (_, body, had) = parse_frontmatter(unclosed);
        assert!(!had);
        assert_eq!(body, unclosed);
    }

    #[test]
    fn frontmatter_ignores_comments_and_blank_lines() {
        let text = "---\n# a comment\n\ntitle: T\nempty: \n---\nbody\n";
        let (fields, body, had) = parse_frontmatter(text);
        assert!(had);
        assert_eq!(
            fields,
            vec![
                ("title".to_string(), "T".to_string()),
                ("empty".to_string(), String::new()),
            ]
        );
        assert_eq!(body, "body\n");
    }

    #[test]
    fn frontmatter_quotes_values_needing_it() {
        let fields = vec![
            ("title".to_string(), "A: B".to_string()),
            ("note".to_string(), "has # hash".to_string()),
            ("pad".to_string(), " spaced ".to_string()),
            ("quote".to_string(), "say \"hi\" \\ done".to_string()),
            ("plain".to_string(), "ok".to_string()),
        ];
        let rendered = render_frontmatter(&fields);
        assert!(rendered.contains("title: \"A: B\""));
        assert!(rendered.contains("note: \"has # hash\""));
        assert!(rendered.contains("pad: \" spaced \""));
        assert!(rendered.contains("quote: \"say \\\"hi\\\" \\\\ done\""));
        assert!(rendered.contains("plain: ok"));
        // Round-trip through the parser.
        let (back, _, _) = parse_frontmatter(&format!("{rendered}body"));
        assert_eq!(back, fields);
    }

    #[test]
    fn frontmatter_fields_raw() {
        let text = "---\ntitle: T\n# c\n---\nbody\n";
        let (fields, raw) = parse_frontmatter_fields(text);
        assert_eq!(fields.len(), 1);
        assert_eq!(fields[0].key, "title");
        assert_eq!(raw, "title: T\n# c\n");
        let (fields, raw) = parse_frontmatter_fields("# no fm\n");
        assert!(fields.is_empty());
        assert_eq!(raw, "");
    }

    #[test]
    fn outline_extracts_atx_headings() {
        let text = "# Title\n\ntext\n## Section A\n### Deep\n####### not a heading\n#NoSpace\n## Trailing ##\n";
        let outline = extract_outline(text);
        assert_eq!(
            outline
                .iter()
                .map(|h| (h.level, h.title.as_str(), h.line))
                .collect::<Vec<_>>(),
            vec![
                (1, "Title", 1),
                (2, "Section A", 4),
                (3, "Deep", 5),
                (2, "Trailing", 8),
            ]
        );
    }

    #[test]
    fn move_heading_block_up_and_down() {
        let text = "# Doc\n\n## A\n\na1\n\n## B\n\nb1\n\n## C\n\nc1\n";
        // Move B up: A and B swap.
        let moved = move_heading_block(text, 7, true).unwrap();
        assert_eq!(moved, "# Doc\n\n## B\n\nb1\n\n## A\n\na1\n\n## C\n\nc1\n");
        // Move A down: A and B swap (same result as above).
        let moved = move_heading_block(text, 3, false).unwrap();
        assert_eq!(moved, "# Doc\n\n## B\n\nb1\n\n## A\n\na1\n\n## C\n\nc1\n");
        // Move C up over B (B keeps its content).
        let moved = move_heading_block(text, 11, true).unwrap();
        assert_eq!(moved, "# Doc\n\n## A\n\na1\n\n## C\n\nc1\n\n## B\n\nb1\n");
    }

    #[test]
    fn move_heading_block_errors() {
        let text = "# Doc\n\n## A\n\na1\n\n## B\n\nb1\n";
        assert!(move_heading_block(text, 2, true).is_err()); // blank line, no heading
        assert!(move_heading_block(text, 99, true).is_err()); // out of range
        assert!(move_heading_block(text, 3, true).is_err()); // first section, no up
        assert!(move_heading_block(text, 7, false).is_err()); // last section, no down
        // H1 move: only one H1, so no adjacent same-level section.
        assert!(move_heading_block(text, 1, false).is_err());
    }

    #[test]
    fn move_heading_block_respects_nested_sections() {
        // Moving ## A down must carry its ### child with it.
        let text = "# Doc\n\n## A\n\n### A1\n\na\n\n## B\n\nb\n";
        let moved = move_heading_block(text, 3, false).unwrap();
        assert_eq!(moved, "# Doc\n\n## B\n\nb\n\n## A\n\n### A1\n\na\n");
    }

    #[test]
    fn merge_documents_default_and_custom_separator() {
        let docs = vec!["a".to_string(), "b".to_string(), "c".to_string()];
        assert_eq!(merge_documents(&docs, ""), "a\n\n---\n\nb\n\n---\n\nc");
        assert_eq!(merge_documents(&docs, "\n"), "a\nb\nc");
        assert_eq!(merge_documents(&[], ""), "");
        assert_eq!(merge_documents(&["only".to_string()], ""), "only");
    }

    #[test]
    fn split_by_heading_drops_preamble() {
        let text = "# Title\n\nintro\n\n## One\n\n1\n\n## Two\n\n2\n";
        let parts = split_by_heading(text, 2);
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].0, "One");
        assert_eq!(parts[0].1, "## One\n\n1\n\n");
        assert_eq!(parts[1].0, "Two");
        assert_eq!(parts[1].1, "## Two\n\n2\n");
        // No H1 parts other than the title itself: level 1 gives one part.
        let parts = split_by_heading(text, 1);
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].0, "Title");
        // No H3 headings at all.
        assert!(split_by_heading(text, 3).is_empty());
    }

    #[test]
    fn outline_ignores_fenced_code_and_keeps_c_sharp() {
        // CORE-23 confirmed shape.
        let outline =
            extract_outline("# Real\n\n```\n# NotAHeading\n```\n\n## C#\n\n## Closed ##\n");
        let titles: Vec<(u32, &str, u32)> = outline
            .iter()
            .map(|h| (h.level, h.title.as_str(), h.line))
            .collect();
        assert_eq!(titles, vec![(1, "Real", 1), (2, "C#", 7), (2, "Closed", 9)]);
    }

    #[test]
    fn slugify_rules() {
        assert_eq!(slugify("Hello World"), "hello-world");
        assert_eq!(slugify("  Multiple   Spaces  "), "multiple-spaces");
        assert_eq!(slugify("C++ & Rust!"), "c-rust");
        assert_eq!(slugify("under_score"), "under_score");
        assert_eq!(slugify("!!!"), "");
        assert_eq!(slugify("Already-slugged"), "already-slugged");
        assert_eq!(slugify("مرحبا بالعالم"), "مرحبا-بالعالم");
    }

    #[test]
    fn content_hash_is_stable_hex() {
        let h1 = content_hash("hello");
        let h2 = content_hash("hello");
        let h3 = content_hash("Hello");
        assert_eq!(h1, h2);
        assert_ne!(h1, h3);
        assert_eq!(h1.len(), 16);
        assert!(h1.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(content_hash(""), "cbf29ce484222325");
    }
}
