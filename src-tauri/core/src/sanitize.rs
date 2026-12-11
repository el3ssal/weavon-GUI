//! HTML sanitizer — what it CAN and CANNOT do (read before relying on it).
//!
//! CAN sanitize (this module's documented scope):
//! - Remove `<script>`, `<iframe>`, `<object>`, `<embed>`, `<form>`,
//!   `<link>`, `<meta>`, `<base>`, `<style>` elements and their content
//!   (style content is removed because it can carry `expression()` /
//!   `url(javascript:)` in legacy engines; presentation should come
//!   from the app's own CSS, not document HTML).
//! - Strip event-handler attributes (`onclick`, `onload`, …) and
//!   `javascript:` / `vbscript:` / `data:text/html` URLs from `href` /
//!   `src` / `action` attributes.
//! - Remove HTML comments (`<!-- … -->`).
//!
//! CANNOT do (do NOT treat sanitized output as universally safe):
//! - Guarantee safety of arbitrary input. This is a small, allowlist-based
//!   string sanitizer, not a full HTML parser: malformed or adversarial
//!   markup (unclosed tags, entity-encoded payloads, exotic vectors) can
//!   slip past it. Sanitized HTML must still be rendered in the app's
//!   isolated preview (scripts off, no `file://` access) — never in a
//!   privileged context, and never treated as proof that the source
//!   document was benign.
//! - Clean non-HTML formats (Markdown code spans, raw LaTeX, Office XML)
//!   — only HTML text is processed.
//! - Preserve every legitimate document: aggressive removal can drop
//!   content a user wanted (e.g. an embedded form). That is why the
//!   workflow is preview-first: `sanitize_preview` shows exactly what
//!   would be removed before anything is written.

use crate::models::SanitizeResult;

/// Tags whose whole element (open tag … close tag, content included) is
/// removed.
const REMOVED_TAGS: &[&str] = &[
    "script", "iframe", "object", "embed", "form", "link", "meta", "base", "style", "noscript",
    "template",
];

/// Attribute prefixes that are always stripped (event handlers).
fn is_event_attribute(name: &str) -> bool {
    name.len() > 2 && name.to_ascii_lowercase().starts_with("on")
}

/// Attributes whose value is a URL a browser will dereference or
/// navigate to. `xlink:href` (SVG), `formaction`, `poster`,
/// `background` and `cite` are checked alongside href/src/action
/// (CORE-3).
const URL_ATTRIBUTES: &[&str] = &[
    "href",
    "src",
    "action",
    "formaction",
    "xlink:href",
    "poster",
    "background",
    "cite",
    "data",
    "ping",
];

/// Decode the HTML entities that can hide a URL scheme: numeric
/// (`&#106;`, `&#x6a;`, with or without `;`) and the named ones
/// browsers honour in attributes (`&Tab;`, `&NewLine;`, `&colon;`).
fn decode_entities(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let tail = &rest[at + 1..];
        let semi = tail.find(';').filter(|i| *i <= 10);
        let body = match semi {
            Some(i) => &tail[..i],
            None => tail
                .split(|c: char| !c.is_ascii_alphanumeric() && c != '#')
                .next()
                .unwrap_or(""),
        };
        let decoded: Option<char> = if let Some(num) = body.strip_prefix('#') {
            let n = num
                .strip_prefix(['x', 'X'])
                .map(|h| u32::from_str_radix(h, 16))
                .unwrap_or_else(|| num.parse::<u32>());
            n.ok().and_then(char::from_u32)
        } else {
            match body.to_ascii_lowercase().as_str() {
                "tab" => Some('\t'),
                "newline" => Some('\n'),
                "colon" => Some(':'),
                _ => None,
            }
        };
        match decoded {
            Some(c) => {
                out.push(c);
                let consumed = 1 + body.len() + usize::from(semi.is_some());
                rest = &rest[at + consumed..];
            }
            None => {
                out.push('&');
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Dangerous URL schemes for URL attributes. Browsers strip ASCII
/// whitespace/control characters anywhere in the scheme and decode
/// entities before navigating, so the check does the same
/// (CORE-3: `java\tscript:` and `&#106;avascript:` both execute).
fn is_dangerous_url(value: &str) -> bool {
    let decoded = decode_entities(value);
    let v: String = decoded
        .chars()
        .filter(|c| !c.is_ascii_whitespace() && !c.is_control())
        .collect::<String>()
        .to_ascii_lowercase();
    v.starts_with("javascript:") || v.starts_with("vbscript:") || v.starts_with("data:text/html")
}

/// Remove HTML comments (`<!-- … -->`, unterminated comment runs to EOF).
fn strip_comments(html: &str) -> (String, usize) {
    let mut out = String::with_capacity(html.len());
    let mut count = 0;
    let mut rest = html;
    while let Some(start) = rest.find("<!--") {
        out.push_str(&rest[..start]);
        match rest[start + 4..].find("-->") {
            Some(end) => {
                count += 1;
                rest = &rest[start + 4 + end + 3..];
            }
            None => {
                count += 1;
                rest = "";
            }
        }
    }
    out.push_str(rest);
    (out, count)
}

/// Remove whole elements named in [`REMOVED_TAGS`]. Handles self-closing
/// tags and nested same-name tags by depth counting. Case-insensitive.
/// Returns the cleaned HTML and the removed tag names (in order).
fn strip_elements(html: &str, removed: &mut Vec<String>) -> String {
    let mut out = String::with_capacity(html.len());
    let bytes = html.as_bytes();
    let lower = html.to_ascii_lowercase();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'<'
            && let Some((name, _)) = tag_name_at(&lower, i)
            && REMOVED_TAGS.contains(&name.as_str())
        {
            removed.push(format!("<{name}> element"));
            // Skip to the end of the opening tag.
            let open_end = find_tag_end(bytes, i);
            let self_closing = open_end > i + 1 && bytes[open_end - 1] == b'/';
            if self_closing {
                i = open_end + 1;
                continue;
            }
            // Skip content up to the matching close tag (depth-aware).
            i = skip_element_content(&lower, name.as_str(), open_end + 1);
            continue;
        }
        // Copy one whole UTF-8 character (never a single byte).
        let ch_len = html[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
        out.push_str(&html[i..i + ch_len]);
        i += ch_len;
    }
    out
}

/// Tag name at position `i` (`<name …`), lowercased; `None` when `i` is
/// not the start of an opening tag (close tags and `<!…` excluded).
/// Returns `(name, end_of_name_index)`.
fn tag_name_at(lower: &str, i: usize) -> Option<(String, usize)> {
    let bytes = lower.as_bytes();
    if i + 1 >= bytes.len() || bytes[i + 1] == b'/' || bytes[i + 1] == b'!' || bytes[i + 1] == b'?'
    {
        return None;
    }
    let mut j = i + 1;
    while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'-') {
        j += 1;
    }
    if j == i + 1 {
        return None;
    }
    Some((lower[i + 1..j].to_string(), j))
}

/// Index of the `>` ending the tag at `start`, ignoring `>` inside
/// quoted attribute values (CORE-3: `<div title=">x" onclick=…>`
/// must not end the tag at the quoted `>`).
fn find_tag_end(bytes: &[u8], start: usize) -> usize {
    let mut quote: Option<u8> = None;
    let mut i = start;
    while i < bytes.len() {
        match (quote, bytes[i]) {
            (None, b'"' | b'\'') => quote = Some(bytes[i]),
            (Some(q), b) if b == q => quote = None,
            (None, b'>') => return i,
            _ => {}
        }
        i += 1;
    }
    bytes.len().saturating_sub(1)
}

/// Skip from just after an opening tag to just past its matching close
/// tag (`</name>`), counting nested opens of the same name. Returns the
/// index to resume at (EOF when unclosed).
fn skip_element_content(lower: &str, name: &str, mut i: usize) -> usize {
    let bytes = lower.as_bytes();
    let open_pat = format!("<{name}");
    let close_pat = format!("</{name}");
    // A match only counts with a name boundary after it, so
    // `</scriptx>` cannot end the skip early (CORE-3).
    let boundary = |at: usize| match bytes.get(at) {
        None => true,
        Some(b) => !b.is_ascii_alphanumeric() && *b != b'-',
    };
    let mut depth = 1;
    while i < bytes.len() {
        if lower[i..].starts_with(&close_pat) && boundary(i + close_pat.len()) {
            depth -= 1;
            if depth == 0 {
                return find_tag_end(bytes, i) + 1;
            }
            i += close_pat.len();
        } else if lower[i..].starts_with(&open_pat) && boundary(i + open_pat.len()) {
            depth += 1;
            i += open_pat.len();
        } else {
            i += 1;
        }
    }
    bytes.len()
}

/// Strip dangerous attributes from the remaining tags: event handlers
/// (`on*`) and dangerous URL schemes in href/src/action. Tags are
/// re-emitted with only their safe attributes.
fn strip_attributes(html: &str, removed: &mut Vec<String>) -> String {
    let mut out = String::with_capacity(html.len());
    let mut i = 0;
    let bytes = html.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'<'
            && i + 1 < bytes.len()
            && bytes[i + 1] != b'/'
            && bytes[i + 1] != b'!'
            && bytes[i + 1] != b'?'
            && (i..bytes.len()).any(|j| bytes[j] == b'>')
        {
            let end = find_tag_end(bytes, i);
            let tag_inner = &html[i + 1..end];
            let (cleaned, notes) = clean_tag(tag_inner);
            removed.extend(notes);
            out.push('<');
            out.push_str(&cleaned);
            out.push('>');
            i = end + 1;
            continue;
        }
        // Copy one whole UTF-8 character (never a single byte).
        let ch_len = html[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
        out.push_str(&html[i..i + ch_len]);
        i += ch_len;
    }
    out
}

/// Clean one tag's inner text (`name attr="v" …`). Keeps the tag name and
/// attributes that are not event handlers or dangerous URLs.
///
/// The tokenizer follows HTML rules browsers use (CORE-3): `/` is an
/// attribute separator (`<a/href=…>`, `<img/src=x/onerror=…>`),
/// whitespace may surround `=` (`href = "…"`), and values may be
/// double-quoted, single-quoted or unquoted.
fn clean_tag(inner: &str) -> (String, Vec<String>) {
    let mut notes = Vec::new();
    let bytes = inner.as_bytes();
    let mut i = 0;
    // Tag name: up to whitespace, `/` or end.
    while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'/' {
        i += 1;
    }
    if i == 0 {
        return (inner.to_string(), notes);
    }
    let name = inner[..i].to_string();
    let mut kept: Vec<String> = Vec::new();
    let mut self_closing = false;
    while i < bytes.len() {
        // Separators between attributes: whitespace and stray `/`.
        let mut saw_slash = false;
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b'/') {
            saw_slash |= bytes[i] == b'/';
            i += 1;
        }
        if i >= bytes.len() {
            self_closing = saw_slash;
            break;
        }
        let attr_start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'='
            && bytes[i] != b'/'
        {
            i += 1;
        }
        let attr_name = inner[attr_start..i].to_ascii_lowercase();
        // Optional `= value` with whitespace around the `=`.
        let mut j = i;
        while j < bytes.len() && bytes[j].is_ascii_whitespace() {
            j += 1;
        }
        let mut attr_value = String::new();
        if j < bytes.len() && bytes[j] == b'=' {
            j += 1;
            while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                j += 1;
            }
            if j < bytes.len() && (bytes[j] == b'"' || bytes[j] == b'\'') {
                let quote = bytes[j];
                j += 1;
                let value_start = j;
                while j < bytes.len() && bytes[j] != quote {
                    j += 1;
                }
                attr_value = inner[value_start..j].to_string();
                if j < bytes.len() {
                    j += 1; // closing quote
                }
            } else {
                let value_start = j;
                while j < bytes.len() && !bytes[j].is_ascii_whitespace() {
                    // `<img/src=x/onerror=alert(1)>` (CORE-3): a `/`
                    // directly before another `name=` starts a new
                    // attribute for this sanitizer, even though an
                    // unquoted value may contain `/` in paths like
                    // `href=/docs/page` (no `=` after the segment).
                    if bytes[j] == b'/' && j > value_start {
                        let mut k = j + 1;
                        while k < bytes.len()
                            && (bytes[k].is_ascii_alphanumeric() || bytes[k] == b'-')
                        {
                            k += 1;
                        }
                        if k > j + 1 && k < bytes.len() && bytes[k] == b'=' {
                            break;
                        }
                    }
                    j += 1;
                }
                attr_value = inner[value_start..j].to_string();
            }
            i = j;
        }
        if attr_name.is_empty() {
            continue;
        }
        let attr_text = inner[attr_start..i].trim().to_string();
        if is_event_attribute(&attr_name) {
            notes.push(format!("attribute {attr_name} removed"));
        } else if URL_ATTRIBUTES.contains(&attr_name.as_str()) && is_dangerous_url(&attr_value) {
            notes.push(format!("dangerous URL in {attr_name} removed"));
        } else if attr_name == "style"
            && (is_dangerous_url(&attr_value)
                || decode_entities(&attr_value)
                    .to_ascii_lowercase()
                    .contains("expression("))
        {
            notes.push("dangerous style attribute removed".to_string());
        } else {
            kept.push(attr_text);
        }
    }
    let mut out = name;
    for a in kept {
        out.push(' ');
        out.push_str(&a);
    }
    if self_closing {
        out.push('/');
    }
    (out, notes)
}

/// Sanitize HTML text. Pure function — no I/O, so preview and apply
/// share exactly the same transformation.
pub fn sanitize_html(html: &str) -> SanitizeResult {
    let mut removed: Vec<String> = Vec::new();
    let (no_comments, comment_count) = strip_comments(html);
    if comment_count > 0 {
        removed.push(format!("{comment_count} HTML comment(s)"));
    }
    let no_elements = strip_elements(&no_comments, &mut removed);
    let sanitized = strip_attributes(&no_elements, &mut removed);
    let changed = sanitized != html;
    SanitizeResult {
        sanitized,
        removed,
        changed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_script_and_its_content() {
        let html = "<p>hi</p><script>alert(1)</script><p>bye</p>";
        let r = sanitize_html(html);
        assert!(!r.sanitized.contains("script"));
        assert!(!r.sanitized.contains("alert"));
        assert!(r.sanitized.contains("<p>hi</p>"));
        assert!(r.changed);
    }

    #[test]
    fn strips_event_handlers_and_javascript_urls() {
        let html = r#"<a href="javascript:evil()" onclick="steal()">click</a>"#;
        let r = sanitize_html(html);
        assert!(!r.sanitized.contains("javascript:"));
        assert!(!r.sanitized.contains("onclick"));
        assert!(r.sanitized.contains("click"));
    }

    #[test]
    fn removes_comments_and_iframes_keeps_safe_links() {
        let html = "<!-- note --><p>x</p><iframe src=\"https://example.com\"></iframe><a href=\"https://ok.example\">ok</a>";
        let r = sanitize_html(html);
        assert!(!r.sanitized.contains("<!--"));
        assert!(!r.sanitized.contains("iframe"));
        assert!(r.sanitized.contains("https://ok.example"));
        assert!(r.removed.iter().any(|m| m.contains("comment")));
    }

    #[test]
    fn audit_bypass_payloads_are_stripped() {
        // CORE-3 payloads confirmed by the audit.
        for html in [
            "<a/href=javascript:alert(1)>x</a>",
            "<img/src=x/onerror=alert(1)>",
            "<a href = \"javascript:alert(1)\">x</a>",
            "<div title=\">x\" onclick=\"alert(1)\">y</div>",
            "<a href=\"java\tscript:alert(1)\">x</a>",
            "<a href=\"&#106;avascript:alert(1)\">x</a>",
            "<svg><a xlink:href=\"javascript:alert(1)\">x</a></svg>",
            "<button formaction=\"javascript:alert(1)\">x</button>",
        ] {
            let r = sanitize_html(html);
            assert!(r.changed, "{html} must change");
            let lower = r.sanitized.to_ascii_lowercase();
            assert!(!lower.contains("javascript:"), "{html} -> {}", r.sanitized);
            assert!(!lower.contains("onerror"), "{html} -> {}", r.sanitized);
            assert!(!lower.contains("onclick"), "{html} -> {}", r.sanitized);
        }
        let r = sanitize_html("<script></scriptx>alert(1)</script><p>ok</p>");
        assert!(!r.sanitized.contains("alert"), "{}", r.sanitized);
        assert!(r.sanitized.contains("<p>ok</p>"));
    }

    #[test]
    fn clean_html_is_unchanged() {
        let html = "<p>Hello <b>world</b></p>";
        let r = sanitize_html(html);
        assert!(!r.changed);
        assert!(r.removed.is_empty());
        assert_eq!(r.sanitized, html);
    }
}
