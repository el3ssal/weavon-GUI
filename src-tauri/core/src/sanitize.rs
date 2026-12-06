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

/// Dangerous URL schemes for href/src/action attributes.
fn is_dangerous_url(value: &str) -> bool {
    let v = value.trim_start().to_ascii_lowercase();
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

fn find_tag_end(bytes: &[u8], start: usize) -> usize {
    let mut i = start;
    while i < bytes.len() && bytes[i] != b'>' {
        i += 1;
    }
    i.min(bytes.len().saturating_sub(1))
}

/// Skip from just after an opening tag to just past its matching close
/// tag (`</name>`), counting nested opens of the same name. Returns the
/// index to resume at (EOF when unclosed).
fn skip_element_content(lower: &str, name: &str, mut i: usize) -> usize {
    let bytes = lower.as_bytes();
    let open_pat = format!("<{name}");
    let close_pat = format!("</{name}");
    let mut depth = 1;
    while i < bytes.len() {
        if lower[i..].starts_with(&close_pat) {
            depth -= 1;
            if depth == 0 {
                return find_tag_end(bytes, i) + 1;
            }
            i += close_pat.len();
        } else if lower[i..].starts_with(&open_pat) {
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
            && let Some(end) = (i..bytes.len()).find(|&j| bytes[j] == b'>')
        {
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
fn clean_tag(inner: &str) -> (String, Vec<String>) {
    let mut notes = Vec::new();
    let mut parts = inner.split_whitespace();
    let name = match parts.next() {
        Some(n) => n.to_string(),
        None => return (inner.to_string(), notes),
    };
    // Re-split attributes properly (values may contain spaces): walk the
    // remainder char by char.
    let rest = inner[name.len()..].trim_start();
    let mut attrs: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut in_quote: Option<char> = None;
    for c in rest.chars() {
        match (in_quote, c) {
            (None, '"') | (None, '\'') => {
                in_quote = Some(c);
                cur.push(c);
            }
            (Some(q), c) if c == q => {
                in_quote = None;
                cur.push(c);
            }
            (None, ' ') | (None, '\t') | (None, '\n') => {
                if !cur.is_empty() {
                    attrs.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(c),
        }
    }
    if !cur.is_empty() {
        attrs.push(cur);
    }
    let mut kept: Vec<String> = Vec::new();
    for attr in attrs {
        let attr_name = attr
            .split('=')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let attr_value = attr
            .split_once('=')
            .map(|(_, v)| v.trim().trim_matches(|c| c == '"' || c == '\'').to_string())
            .unwrap_or_default();
        if is_event_attribute(&attr_name) {
            notes.push(format!("attribute {attr_name} removed"));
        } else if (attr_name == "href" || attr_name == "src" || attr_name == "action")
            && is_dangerous_url(&attr_value)
        {
            notes.push(format!("dangerous URL in {attr_name} removed"));
        } else {
            kept.push(attr);
        }
    }
    let mut out = name;
    for a in kept {
        out.push(' ');
        out.push_str(&a);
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
    fn clean_html_is_unchanged() {
        let html = "<p>Hello <b>world</b></p>";
        let r = sanitize_html(html);
        assert!(!r.changed);
        assert!(r.removed.is_empty());
        assert_eq!(r.sanitized, html);
    }
}
