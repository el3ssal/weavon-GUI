//! Inspect extras: link/asset inventory, local link checking, and asset
//! extraction.
//!
//! Links and images come from the engine's own JSON AST (`weavon INPUT
//! -t json`, Pandoc AST), so every input format the engine reads works —
//! nothing is scraped from raw text. Checking is local only:
//! - local file targets are resolved relative to the document folder and
//!   checked for existence (percent-decoding, `#fragment`/`?query` split);
//! - `#anchor` targets are checked against element identifiers present
//!   in the AST (heading/div/span attributes);
//! - external (`http(s)://`), `mailto:` and other-scheme targets are
//!   listed as `unchecked`. No network call is ever made: the engine's
//!   `--allow-network` flag is on the forbidden list (see `security`)
//!   and this crate has no HTTP client, so claiming an external check
//!   would be dishonest.
//!
//! Asset extraction uses the engine's verified `--extract-media=DIR`
//! conversion option into a folder the user chose; the converted
//! Markdown goes to a temp file and is deleted. Files that are new or
//! changed in the chosen folder are reported with sizes, and engine
//! stderr warnings (e.g. a referenced image that does not exist) are
//! surfaced instead of hidden.

use crate::engine::{Engine, QUICK_TIMEOUT};
use crate::models::{DocumentLink, DocumentLinksResult, ExtractAssetsResult, ExtractedAsset};
use crate::security;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// List and locally check every link/image in a document.
pub fn document_links(engine: &Engine, path: &Path) -> Result<DocumentLinksResult, String> {
    let path = security::absolutize_input(path)?;
    let path = path.as_path();
    let argv: Vec<String> = vec![
        path.display().to_string(),
        "-t".to_string(),
        "json".to_string(),
    ];
    let out = engine.run(&argv, QUICK_TIMEOUT)?;
    if !out.status.success() {
        return Err(format!(
            "reading document structure failed (exit {}): {}",
            out.status,
            out.error_detail()
        ));
    }
    out.ensure_stdout_complete("document links")?;
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let links = parse_ast_links(&out.stdout, dir)
        .ok_or_else(|| "engine returned unparsable document structure".to_string())?;
    let broken = links
        .iter()
        .filter(|l| l.status == "missing" || l.status == "anchor-missing")
        .count() as u32;
    let unchecked = links.iter().filter(|l| l.status == "unchecked").count() as u32;
    Ok(DocumentLinksResult {
        links,
        broken,
        unchecked,
        truncated_stdout: out.truncated_stdout,
        truncated_stderr: out.truncated_stderr,
    })
}

/// Extract embedded/referenced media into `output_dir` (must exist; the
/// user picks it in the UI). Never writes anywhere else except a temp
/// Markdown file that is removed afterwards.
pub fn extract_assets(
    engine: &Engine,
    path: &Path,
    output_dir: &Path,
) -> Result<ExtractAssetsResult, String> {
    let path = security::absolutize_input(path)?;
    let path = path.as_path();
    let output_dir = security::absolutize_dir(output_dir, false)
        .map_err(|_| format!("output folder does not exist: {}", output_dir.display()))?;
    let output_dir = output_dir.as_path();
    let before = snapshot_dir(output_dir);
    let tmp = std::env::temp_dir().join(format!(
        "weavon-gui-extract-{}-{}.md",
        std::process::id(),
        crate::jobs::new_job_id()
    ));
    // The engine resolves relative media from the process CWD (verified
    // v0.3.0); Engine::command now runs in the document's folder, and
    // --resource-path points there too, so referenced images copy either
    // way.
    let doc_dir = path.parent().unwrap_or_else(|| Path::new("."));
    let argv: Vec<String> = vec![
        path.display().to_string(),
        "-t".to_string(),
        "markdown".to_string(),
        format!("--resource-path={}", doc_dir.display()),
        format!("--extract-media={}", output_dir.display()),
        "-o".to_string(),
        tmp.display().to_string(),
    ];
    let result = engine.run(&argv, QUICK_TIMEOUT);
    let _ = std::fs::remove_file(&tmp);
    let out = result?;
    if !out.status.success() {
        return Err(format!(
            "asset extraction failed (exit {}): {}",
            out.status,
            out.error_detail()
        ));
    }
    let after = snapshot_dir(output_dir);
    let mut assets: Vec<ExtractedAsset> = after
        .iter()
        .filter(|(p, sig)| before.get(*p) != Some(*sig))
        .map(|(p, (size, _))| ExtractedAsset {
            path: p.display().to_string(),
            size_bytes: *size,
        })
        .collect();
    assets.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(ExtractAssetsResult {
        output_dir: output_dir.display().to_string(),
        assets,
        warnings: out.stderr_for_log(),
        truncated_stdout: out.truncated_stdout,
        truncated_stderr: out.truncated_stderr,
    })
}

/// Map of file path -> (size, modified-secs) for every file under `dir`
/// (bounded walk; extraction targets are user folders, not whole disks).
fn snapshot_dir(dir: &Path) -> HashMap<PathBuf, (u64, u64)> {
    let mut map = HashMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        if map.len() > 10_000 {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else if let Ok(meta) = entry.metadata() {
                let mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                map.insert(p, (meta.len(), mtime));
            }
        }
    }
    map
}

/// Parse a Pandoc JSON AST and collect Link/Image nodes, checked
/// against `doc_dir` and the identifiers present in the document.
pub fn parse_ast_links(ast_json: &str, doc_dir: &Path) -> Option<Vec<DocumentLink>> {
    let value: serde_json::Value = serde_json::from_str(ast_json.trim()).ok()?;
    let mut ids = HashSet::new();
    collect_ids(&value, &mut ids);
    let mut links = Vec::new();
    collect_links(&value, doc_dir, &ids, &mut links);
    Some(links)
}

/// Identifiers live in attribute triples `["id", [classes], [[k, v]]]`.
fn collect_ids(value: &serde_json::Value, ids: &mut HashSet<String>) {
    match value {
        serde_json::Value::Array(items) => {
            if items.len() == 3
                && let (Some(id), Some(classes), Some(kvs)) =
                    (items[0].as_str(), items[1].as_array(), items[2].as_array())
            {
                let looks_like_attr = classes.iter().all(|c| c.is_string())
                    && kvs.iter().all(|kv| {
                        kv.as_array()
                            .map(|p| p.len() == 2 && p.iter().all(|x| x.is_string()))
                            .unwrap_or(false)
                    });
                if looks_like_attr && !id.is_empty() {
                    ids.insert(id.to_string());
                }
            }
            for item in items {
                collect_ids(item, ids);
            }
        }
        serde_json::Value::Object(map) => {
            for v in map.values() {
                collect_ids(v, ids);
            }
        }
        _ => {}
    }
}

fn collect_links(
    value: &serde_json::Value,
    doc_dir: &Path,
    ids: &HashSet<String>,
    out: &mut Vec<DocumentLink>,
) {
    match value {
        serde_json::Value::Object(map) => {
            let kind = match map.get("t").and_then(|v| v.as_str()) {
                Some("Link") => Some("link"),
                Some("Image") => Some("image"),
                _ => None,
            };
            if let Some(kind) = kind {
                // c = [attr, [inlines], [target, title]]
                if let Some(c) = map.get("c").and_then(|v| v.as_array())
                    && c.len() == 3
                {
                    let text = inline_text(&c[1]);
                    let target = c[2]
                        .as_array()
                        .and_then(|t| t.first())
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let title = c[2]
                        .as_array()
                        .and_then(|t| t.get(1))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    out.push(classify(kind, text, target, title, doc_dir, ids));
                }
            }
            for v in map.values() {
                collect_links(v, doc_dir, ids, out);
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                collect_links(item, doc_dir, ids, out);
            }
        }
        _ => {}
    }
}

/// Plain text of an inline list (Str/Code/Math text, spaces for breaks).
fn inline_text(value: &serde_json::Value) -> String {
    let mut s = String::new();
    fn walk(v: &serde_json::Value, s: &mut String) {
        match v {
            serde_json::Value::Object(map) => match map.get("t").and_then(|x| x.as_str()) {
                Some("Str") | Some("Code") => {
                    if let Some(t) = map.get("c").and_then(|x| x.as_str()) {
                        s.push_str(t);
                    } else if let Some(t) = map
                        .get("c")
                        .and_then(|x| x.as_array())
                        .and_then(|a| a.get(1))
                        .and_then(|x| x.as_str())
                    {
                        s.push_str(t);
                    }
                }
                Some("Space") | Some("SoftBreak") | Some("LineBreak") => s.push(' '),
                _ => {
                    if let Some(c) = map.get("c") {
                        walk(c, s);
                    }
                }
            },
            serde_json::Value::Array(items) => {
                for item in items {
                    walk(item, s);
                }
            }
            _ => {}
        }
    }
    walk(value, &mut s);
    s.trim().to_string()
}

fn classify(
    kind: &str,
    text: String,
    target: String,
    title: String,
    doc_dir: &Path,
    ids: &HashSet<String>,
) -> DocumentLink {
    let (category, status, resolved_path, size_bytes) = classify_target(&target, doc_dir, ids);
    DocumentLink {
        kind: kind.to_string(),
        text,
        target,
        title,
        category: category.to_string(),
        status: status.to_string(),
        resolved_path,
        size_bytes,
    }
}

fn classify_target(
    target: &str,
    doc_dir: &Path,
    ids: &HashSet<String>,
) -> (&'static str, &'static str, Option<String>, Option<u64>) {
    let target = target.trim();
    if target.is_empty() {
        return ("other", "missing", None, None);
    }
    if let Some(anchor) = target.strip_prefix('#') {
        let anchor = percent_decode(anchor);
        let status = if ids.contains(&anchor) {
            "anchor-ok"
        } else {
            "anchor-missing"
        };
        return ("anchor", status, None, None);
    }
    let lower = target.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || target.starts_with("//") {
        return ("external", "unchecked", None, None);
    }
    if lower.starts_with("mailto:") || lower.starts_with("tel:") {
        return ("email", "unchecked", None, None);
    }
    if lower.starts_with("data:") {
        return ("embedded", "ok", None, None);
    }
    // Windows drive path (C:\... or C:/...) is local, not a scheme.
    let is_drive = target.len() > 2
        && target.as_bytes()[0].is_ascii_alphabetic()
        && target.as_bytes()[1] == b':'
        && matches!(target.as_bytes()[2], b'\\' | b'/');
    if !is_drive && let Some(scheme_end) = target.find(':') {
        let scheme = &target[..scheme_end];
        let scheme_like = !scheme.is_empty()
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
        if scheme_like && !lower.starts_with("file:") {
            return ("other", "unchecked", None, None);
        }
    }
    // Local file: strip file://, fragment and query, percent-decode.
    let mut path_part = target;
    if lower.starts_with("file://") {
        path_part = &target["file://".len()..];
        if let Some(rest) = path_part.strip_prefix("localhost") {
            path_part = rest;
        }
    }
    let path_part = path_part
        .split('#')
        .next()
        .unwrap_or("")
        .split('?')
        .next()
        .unwrap_or("");
    let decoded = percent_decode(path_part);
    if decoded.is_empty() {
        return ("local", "missing", None, None);
    }
    let candidate = PathBuf::from(&decoded);
    let resolved = if candidate.is_absolute() {
        candidate
    } else {
        doc_dir.join(candidate)
    };
    match std::fs::metadata(&resolved) {
        Ok(meta) => (
            "local",
            "ok",
            Some(resolved.display().to_string()),
            if meta.is_file() {
                Some(meta.len())
            } else {
                None
            },
        ),
        Err(_) => (
            "local",
            "missing",
            Some(resolved.display().to_string()),
            None,
        ),
    }
}

/// Minimal percent-decoding (UTF-8 aware, invalid sequences kept as-is).
pub fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
            if let Ok(b) = u8::from_str_radix(hex, 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const AST: &str = r##"{"pandoc-api-version":[1,23,1,2],"meta":{},"blocks":[
      {"t":"Header","c":[1,["عنوان-رئيسي",[],[]],[{"t":"Str","c":"عنوان"}]]},
      {"t":"Para","c":[
        {"t":"Link","c":[["",[],[]],[{"t":"Str","c":"ext"}],["https://example.com/x",""]]},
        {"t":"Link","c":[["",[],[]],[{"t":"Str","c":"ok"}],["exists.md",""]]},
        {"t":"Link","c":[["",[],[]],[{"t":"Str","c":"gone"}],["missing.md",""]]},
        {"t":"Link","c":[["",[],[]],[{"t":"Str","c":"a"}],["#عنوان-رئيسي",""]]},
        {"t":"Link","c":[["",[],[]],[{"t":"Str","c":"b"}],["#nope",""]]},
        {"t":"Link","c":[["",[],[]],[{"t":"Str","c":"m"}],["mailto:a@b.com",""]]},
        {"t":"Image","c":[["",[],[]],[{"t":"Str","c":"صورة"}],["assets/pic%20one.png",""]]},
        {"t":"Image","c":[["",[],[]],[{"t":"Str","c":"dot"}],["data:image/png;base64,AAAA",""]]}
      ]}]}"##;

    #[test]
    fn ast_links_classified_and_checked_locally() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("exists.md"), "hi").unwrap();
        std::fs::create_dir_all(dir.path().join("assets")).unwrap();
        std::fs::write(dir.path().join("assets/pic one.png"), "12345").unwrap();
        let links = parse_ast_links(AST, dir.path()).unwrap();
        assert_eq!(links.len(), 8);
        let by_text = |t: &str| links.iter().find(|l| l.text == t).unwrap();
        assert_eq!(by_text("ext").category, "external");
        assert_eq!(by_text("ext").status, "unchecked");
        assert_eq!(by_text("ok").status, "ok");
        assert_eq!(by_text("gone").status, "missing");
        assert_eq!(by_text("a").status, "anchor-ok");
        assert_eq!(by_text("b").status, "anchor-missing");
        assert_eq!(by_text("m").category, "email");
        assert_eq!(by_text("صورة").kind, "image");
        assert_eq!(by_text("صورة").status, "ok");
        assert_eq!(by_text("صورة").size_bytes, Some(5));
        assert_eq!(by_text("dot").category, "embedded");
        assert_eq!(by_text("dot").status, "ok");
    }

    #[test]
    fn percent_decoding_handles_arabic_and_spaces() {
        assert_eq!(percent_decode("a%20b"), "a b");
        assert_eq!(percent_decode("%D8%B9"), "ع");
        assert_eq!(percent_decode("100%"), "100%");
    }

    #[test]
    fn garbage_ast_returns_none() {
        assert!(parse_ast_links("not json", Path::new(".")).is_none());
    }
}
