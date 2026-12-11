//! Diagrams & charts (item 14): engine `x_diagrams` / `x_charts`.
//!
//! Verified live against the pinned engine v0.3.0 (2026-12-10):
//!
//! - Both extensions are native-only and opt-in per conversion via
//!   the reader spec (`-f markdown+x_diagrams+x_charts`). Without
//!   them the fenced blocks stay code blocks, silently.
//! - Diagrams: `mermaid` (flowchart/sequence/er/class/state/gantt),
//!   `dot`/`graphviz` and `d2` fences render to generated SVG; an
//!   unsupported Mermaid type keeps the block and warns
//!   `W_DIAGRAM_UNSUPPORTED` (diagnostics JSON on stderr, exit 0).
//! - Charts: `chart` / `weavon-chart` fences with a YAML or JSON
//!   spec (`bar|line|scatter|area`), inline `data:`/`series:` or an
//!   external `source:`/`file:` (CSV/TSV/XLSX/JSON) resolved inside
//!   the input document's folder (absolute paths and escapes are
//!   refused by the engine). A bad spec keeps the block and warns
//!   `W_CHART_UNSUPPORTED`.
//! - Output SVG is always engine-generated: labels are XML-escaped
//!   (a `<script>` label renders as text), in HTML, PDF and DOCX
//!   (rasterised PNG there) alike. Arabic labels render in SVG and
//!   PDF. The preview iframe is sandboxed, and generated SVG is
//!   never injected into the app DOM.
//!
//! Security decision — external chart data is a separate opt-in:
//! enabling `x_charts` on an untrusted document would otherwise
//! silently embed CSV/XLSX data from the document's folder into the
//! output. `--sandbox` would block that (verified: the source is
//! refused with `W_CHART_UNSUPPORTED`), but it also blocks local
//! resources generally (verified: `--embed-resources` then fails to
//! embed a local image, `W_COULD_NOT_FETCH_RESOURCE`), so sandboxing
//! every chart conversion would break legitimate documents. Instead
//! the backend pre-scans the document (fail-closed, see
//! [`chart_external_source_line`]) and refuses the conversion when a
//! chart block may read an external file and the user has not
//! explicitly consented to external chart data for this conversion.
//! Inline-data charts and diagrams need no such consent: they read
//! nothing outside the document itself.

/// Reader formats where `+x_diagrams`/`+x_charts` actually render
/// (verified live v0.3.0). `markdown_strict` and
/// `markdown_phpextra` accept the suffix but render nothing, and
/// the `md` alias likewise; offering the toggles there would be a
/// silent no-op, so they are refused with a clear message instead.
pub const MARKDOWN_FAMILY: &[&str] = &[
    "markdown",
    "commonmark",
    "commonmark_x",
    "gfm",
    "markdown_mmd",
    "markdown_github",
];

/// True when diagrams/charts can render for this reader format.
pub fn supports_diagrams_charts(from_format: &str) -> bool {
    MARKDOWN_FAMILY.contains(&from_format)
}

/// Build the engine reader spec from a validated base format token
/// and the two opt-in booleans. The `+x_…` suffixes are built here,
/// in the backend, from booleans — a user-supplied format token can
/// never carry `+` (see `security::validate_format_token`), so no
/// other extension can be smuggled in through the format field.
pub fn format_spec(base: &str, diagrams: bool, charts: bool) -> String {
    let mut spec = base.to_string();
    if diagrams {
        spec.push_str("+x_diagrams");
    }
    if charts {
        spec.push_str("+x_charts");
    }
    spec
}

/// Validate the diagrams/charts option combination for a reader
/// format. `external` is the separate consent for chart blocks that
/// read data files beside the document.
pub fn validate_options(
    from_format: &str,
    diagrams: bool,
    charts: bool,
    external: bool,
) -> Result<(), String> {
    if external && !charts {
        return Err("external chart data needs charts turned on first".to_string());
    }
    if (diagrams || charts) && !supports_diagrams_charts(from_format) {
        return Err(format!(
            "diagrams and charts need a Markdown-family input format \
             ({}), not {from_format}",
            MARKDOWN_FAMILY.join(", ")
        ));
    }
    Ok(())
}

/// Fail-closed scan: the 1-based line of the first chart fence whose
/// spec may read an external data file, or `None` when every chart
/// block is inline-only (or there are no chart blocks).
///
/// The engine accepts `source:` and its alias `file:` (verified
/// live), quoted or bare keys, YAML explicit keys (`? source`), and
/// JSON specs — including escape-obfuscated keys such as
/// `"sour\u0063e"` (JSON) and `"sour\x63e"` (YAML), both verified
/// live to resolve. The scan therefore flags a chart block when it
/// contains a `source`/`file` key in any of those shapes, or any
/// `\u`/`\x`/`\U` escape sequence at all (a label containing one is
/// refused too — rename it or consent to external data; failing
/// closed beats embedding a stranger's spreadsheet). Anchors and
/// merge keys cannot invent a `source` key that is not written
/// literally somewhere in the same spec, so they are covered by the
/// same check. Fences inside a longer outer fence (documentation
/// examples) are not chart blocks and are skipped.
pub fn chart_external_source_line(text: &str) -> Option<usize> {
    let mut fence: Option<(u8, usize, bool, usize)> = None; // char, len, is_chart, start line
    for (idx, line) in text.lines().enumerate() {
        let line_no = idx + 1;
        match &fence {
            None => {
                if let Some((ch, len, info)) = fence_open(line) {
                    fence = Some((ch, len, is_chart_info(&info), line_no));
                }
            }
            Some((ch, len, is_chart, start)) => {
                if fence_close(line, *ch, *len) {
                    fence = None;
                } else if *is_chart && chart_body_may_read_file(strip_container_prefix(line)) {
                    return Some(*start);
                }
            }
        }
    }
    // An unclosed chart fence still renders (the engine treats the
    // rest of the document as the block); its body was scanned line
    // by line above, so nothing more to do here.
    None
}

/// Refuse when `text` has a chart block that may read an external
/// file and external chart data was not consented to. `context`
/// names the surface for the message (conversion vs preview).
pub fn check_chart_external_sources(text: &str, consented: bool) -> Result<(), String> {
    if consented {
        return Ok(());
    }
    match chart_external_source_line(text) {
        Some(line) => Err(format!(
            "the chart block at line {line} reads data from a file beside \
             the document (source:/file:). That is off by default so an \
             untrusted document cannot silently embed local data — turn \
             on \"allow external chart data\" for this conversion if you \
             trust this document, or inline the data in the chart block"
        )),
        None => Ok(()),
    }
}

/// File form of [`check_chart_external_sources`] for conversions:
/// reads the (Markdown-family, so text) input and scans it. Fails
/// closed — an unreadable, non-UTF-8 or oversized input is refused
/// rather than converted unscanned. Only call when charts are on
/// and external data was not consented.
pub fn check_file_chart_external_sources(path: &std::path::Path) -> Result<(), String> {
    const MAX_SCAN_BYTES: u64 = 32 * 1024 * 1024;
    let meta = std::fs::metadata(path).map_err(|e| {
        format!(
            "cannot read {} to check chart data sources: {e}",
            path.display()
        )
    })?;
    if meta.len() > MAX_SCAN_BYTES {
        return Err(format!(
            "{} is too large to check for external chart data sources; \
             inline the chart data or allow external chart data explicitly",
            path.display()
        ));
    }
    let text = std::fs::read_to_string(path).map_err(|e| {
        format!(
            "cannot read {} as text to check chart data sources: {e}",
            path.display()
        )
    })?;
    check_chart_external_sources(&text, false)
}

/// Strip blockquote markers (`>`, nested `>>`) and list markers
/// (`-`, `*`, `+`, `1.`, `1)`) plus indentation from a line, so a
/// chart fence nested in a blockquote or list is seen exactly as
/// the engine sees it (CORE-2: the engine renders those fences and
/// reads the external file). Indentation is stripped without the
/// CommonMark 3-space limit: an indented code block that merely
/// documents a chart fence will also be flagged — failing closed
/// (consent prompt) beats silently embedding a local file.
fn strip_container_prefix(line: &str) -> &str {
    let mut rest = line;
    loop {
        rest = rest.trim_start_matches([' ', '\t']);
        if let Some(after) = rest.strip_prefix('>') {
            rest = after;
            continue;
        }
        let bytes = rest.as_bytes();
        // Bullet marker followed by whitespace.
        if bytes.len() > 1
            && matches!(bytes[0], b'-' | b'*' | b'+')
            && matches!(bytes[1], b' ' | b'\t')
        {
            rest = &rest[1..];
            continue;
        }
        // Ordered marker: digits then '.' or ')' then whitespace.
        let digits = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
        if digits > 0
            && digits + 1 < bytes.len()
            && matches!(bytes[digits], b'.' | b')')
            && matches!(bytes[digits + 1], b' ' | b'\t')
        {
            rest = &rest[digits + 1..];
            continue;
        }
        return rest;
    }
}

/// Parse a fence opener: optional blockquote/list container prefix
/// (see [`strip_container_prefix`]), then 3+ backticks or tildes,
/// then the info string. Returns (fence byte, run length, info).
/// A backtick fence's info may not contain backticks (CommonMark),
/// which keeps inline-code lines from opening fences.
fn fence_open(line: &str) -> Option<(u8, usize, String)> {
    let line = strip_container_prefix(line);
    let bytes = line.as_bytes();
    let mut i = 0;
    if i >= bytes.len() || (bytes[i] != b'`' && bytes[i] != b'~') {
        return None;
    }
    let ch = bytes[i];
    let start = i;
    while i < bytes.len() && bytes[i] == ch {
        i += 1;
    }
    let len = i - start;
    if len < 3 {
        return None;
    }
    let info = line[i..].trim().to_string();
    if ch == b'`' && info.contains('`') {
        return None;
    }
    Some((ch, len, info))
}

/// A closing fence: optional container prefix, a run of the same
/// fence character at least as long as the opener, then only spaces.
fn fence_close(line: &str, ch: u8, open_len: usize) -> bool {
    let line = strip_container_prefix(line);
    let bytes = line.as_bytes();
    let mut i = 0;
    let start = i;
    while i < bytes.len() && bytes[i] == ch {
        i += 1;
    }
    i - start >= open_len && line[i..].trim().is_empty()
}

/// True when a fence info string names a chart block: `chart`,
/// `weavon-chart`, `{.chart}`, `{.weavon-chart .wide}`, … (all
/// verified live). Other classes/words do not count.
fn is_chart_info(info: &str) -> bool {
    // Case-insensitive (CORE-2): if the engine treats `CHART` as a
    // chart, the consent scan must too; if it does not, flagging
    // it only costs a consent prompt.
    info.split(|c: char| c.is_whitespace() || c == '{' || c == '}')
        .filter(|tok| !tok.is_empty())
        .any(|tok| {
            matches!(
                tok.to_ascii_lowercase().as_str(),
                "chart" | "weavon-chart" | ".chart" | ".weavon-chart"
            )
        })
}

/// One chart-spec line that may pull in an external file: a
/// `source`/`file` key (bare, quoted, or YAML explicit-key form) or
/// any string escape that could obfuscate such a key.
fn chart_body_may_read_file(line: &str) -> bool {
    if line.contains("\\u") || line.contains("\\x") || line.contains("\\U") {
        return true;
    }
    let lower = line.to_ascii_lowercase();
    for key in ["source", "file"] {
        let mut from = 0;
        while let Some(pos) = lower[from..].find(key) {
            let start = from + pos;
            let end = start + key.len();
            // Word boundaries: `data_source`, `profile` and
            // `sources` are not the key (the engine ignores them,
            // verified live for data_source).
            let before_ok = start == 0
                || !matches!(lower.as_bytes()[start - 1], b'a'..=b'z' | b'0'..=b'9' | b'_');
            let after_ok = end >= lower.len()
                || !matches!(lower.as_bytes()[end], b'a'..=b'z' | b'0'..=b'9' | b'_');
            if before_ok && after_ok {
                let rest = lower[end..].trim_start_matches(['"', '\'', ' ', '\t']);
                if rest.starts_with(':') {
                    return true;
                }
                // YAML explicit key: `? source` with the `:` on the
                // next line (verified live).
                let before = lower[..start].trim_end_matches(['"', '\'', ' ', '\t']);
                if before.ends_with('?') && rest.is_empty() {
                    return true;
                }
            }
            from = end;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_spec_appends_only_the_two_extensions() {
        assert_eq!(format_spec("markdown", false, false), "markdown");
        assert_eq!(format_spec("gfm", true, false), "gfm+x_diagrams");
        assert_eq!(format_spec("gfm", false, true), "gfm+x_charts");
        assert_eq!(
            format_spec("markdown", true, true),
            "markdown+x_diagrams+x_charts"
        );
    }

    #[test]
    fn family_is_the_verified_rendering_set() {
        for f in MARKDOWN_FAMILY {
            assert!(supports_diagrams_charts(f), "{f}");
        }
        // Verified live no-ops / non-Markdown: refused, not ignored.
        for f in ["markdown_strict", "markdown_phpextra", "md", "docx", "html"] {
            assert!(!supports_diagrams_charts(f), "{f}");
        }
        assert!(validate_options("docx", true, false, false).is_err());
        assert!(validate_options("markdown", false, false, true).is_err());
        assert!(validate_options("markdown", true, true, true).is_ok());
        assert!(validate_options("docx", false, false, false).is_ok());
    }

    #[test]
    fn inline_charts_and_diagrams_pass_the_scan() {
        let doc = "# T\n\n```mermaid\nflowchart LR\n A-->B\n```\n\n\
                   ```chart\ntype: bar\ndata:\n  - label: Source code\n    value: 3\n```\n";
        assert_eq!(chart_external_source_line(doc), None);
        // `data_source:`/`profile:` are ignored by the engine.
        let doc = "```chart\ntype: bar\ndata_source: x.csv\nprofile: y\n```\n";
        assert_eq!(chart_external_source_line(doc), None);
    }

    #[test]
    fn external_source_forms_are_caught() {
        for spec in [
            "type: bar\nsource: data.csv",
            "type: bar\nfile: data.csv",
            "type: bar\n\"source\": data.csv",
            "type: bar\n'source' : data.csv",
            "type: bar\n? source\n: data.csv",
            "{\"type\":\"bar\",\"source\":\"data.csv\"}",
            "{\"type\":\"bar\",\"sour\\u0063e\":\"data.csv\"}",
            "type: bar\n\"sour\\x63e\": data.csv",
            "type: bar\nsource: &s data.csv",
        ] {
            let doc = format!("# T\n\n```chart\n{spec}\n```\n");
            assert_eq!(chart_external_source_line(&doc), Some(3), "{spec}");
        }
        // Fence spellings the engine accepts.
        for open in [
            "```weavon-chart",
            "```{.chart}",
            "```{.chart .wide}",
            "~~~chart",
        ] {
            let close = if open.starts_with('~') { "~~~" } else { "```" };
            let doc = format!("{open}\nsource: data.csv\n{close}\n");
            assert_eq!(chart_external_source_line(&doc), Some(1), "{open}");
        }
    }

    #[test]
    fn chart_examples_inside_outer_fences_are_skipped() {
        let doc = "````markdown\n```chart\nsource: data.csv\n```\n````\n";
        assert_eq!(chart_external_source_line(doc), None);
        // A source key in a non-chart block is not a chart source.
        let doc = "```yaml\nsource: data.csv\n```\n";
        assert_eq!(chart_external_source_line(doc), None);
        // Unclosed chart fence: body still scanned.
        let doc = "```chart\nsource: data.csv\n";
        assert_eq!(chart_external_source_line(doc), Some(1));
    }

    #[test]
    fn blockquote_and_list_chart_fences_are_caught() {
        // CORE-2: the engine renders chart fences nested in
        // blockquotes and lists; the consent scan must see them.
        assert_eq!(
            chart_external_source_line("> ```chart\n> source: data.csv\n> ```\n"),
            Some(1)
        );
        assert_eq!(
            chart_external_source_line("- item\n\n    ```chart\n    source: data.csv\n    ```\n"),
            Some(3)
        );
        assert_eq!(
            chart_external_source_line("> quote\n>\n> ```CHART\n> file: data.csv\n> ```\n"),
            Some(3)
        );
        assert_eq!(
            chart_external_source_line(
                "> ```yaml\n> source: x\n> ```\n\n```chart\nsource: data.csv\n```\n"
            ),
            Some(5)
        );
    }

    #[test]
    fn consent_bypasses_the_check_and_refusal_names_the_line() {
        let doc = "```chart\nsource: data.csv\n```\n";
        assert!(check_chart_external_sources(doc, true).is_ok());
        let err = check_chart_external_sources(doc, false).unwrap_err();
        assert!(err.contains("line 1"), "{err}");
    }
}
