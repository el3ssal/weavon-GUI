//! Repo-to-document packaging: bundle a code folder into one Markdown
//! document.
//!
//! Safety rules (binding):
//! - NEVER includes `.git/`, `node_modules/`, `target/`, `dist/`,
//!   `build/`, `.venv/`, `__pycache__/` or other build/dependency dirs.
//! - NEVER includes secrets: `.env` files, `*.pem`, `*.key`, files whose
//!   name contains `secret` / `credential` / `password` / `token` /
//!   `apikey` / `api_key`, credential dotfiles (`.npmrc`, `.netrc`,
//!   `.pypirc`, `.git-credentials`), anything under a `secrets/`,
//!   `.aws/`, `.ssh/` or `.gnupg/` directory, or the bundled
//!   engine binary. (Heuristic name matching — it cannot prove a file
//!   holds no secret; the generated document must still be treated as
//!   potentially sensitive and never shared blindly.)
//! - Respects `.gitignore`-style ignores in the repo root and in
//!   nested directories (rules apply below their own folder): blank lines
//!   and `#` comments are skipped; `dir/` ignores a directory;
//!   `*.ext` ignores by extension; `name` ignores a file/dir of that
//!   name anywhere; `/name` anchors to the root. Negations (`!…`) are
//!   NOT supported and are documented as such — a negated pattern is
//!   ignored with a note in the skipped list.
//! - Binary files (NUL byte in the first 8 KiB) and files over the size
//!   cap are skipped and listed, never embedded.
//! - Symlinks are not followed (a symlink is skipped and listed).
//!
//! The worker reports per-file progress through the job log (one line
//! per included file) and stores the file/skipped lists in
//! `result_json`.

use crate::models::PackageRepoRequest;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Directories never packaged, whatever `.gitignore` says.
pub const ALWAYS_SKIP_DIRS: &[&str] = &[
    ".git",
    ".svn",
    ".hg",
    "node_modules",
    "target",
    "dist",
    "build",
    "out",
    ".venv",
    "venv",
    "__pycache__",
    ".idea",
    ".vscode",
    "coverage",
    ".next",
    ".nuxt",
    // Secret-bearing directories (CORE-4): their contents are
    // credentials whatever the individual file names look like.
    "secrets",
    ".aws",
    ".ssh",
    ".gnupg",
];

/// Credential dotfiles that carry tokens in plain text (CORE-4).
pub const SECRET_FILENAMES: &[&str] = &[".npmrc", ".netrc", ".pypirc", ".git-credentials"];

/// File-name patterns that mark a file as a secret / credential carrier.
pub const SECRET_NAME_FRAGMENTS: &[&str] = &[
    "secret",
    "credential",
    "password",
    "token",
    "apikey",
    "api_key",
    "passwd",
    ".pem",
    ".key",
    ".p12",
    ".pfx",
    "id_rsa",
    "id_ed25519",
    ".env",
];

/// Default per-file size cap (256 KiB). Larger files are skipped.
pub const DEFAULT_MAX_FILE_BYTES: u64 = 256 * 1024;

/// Maximum total packaged output (8 MiB) — a guard against runaway repos.
pub const MAX_TOTAL_BYTES: u64 = 8 * 1024 * 1024;

/// One parsed `.gitignore`-style rule.
#[derive(Debug, Clone)]
pub struct IgnoreRule {
    /// Pattern text (without trailing `/`, without leading `!`).
    pub pattern: String,
    /// `true` when the pattern ends with `/` (directory-only).
    pub dir_only: bool,
    /// `true` when the pattern contains no `/` except a trailing one
    /// (matches a basename at any depth).
    pub basename_only: bool,
    /// `true` when the pattern was anchored with a leading `/`.
    pub anchored: bool,
    /// `true` when the pattern was a negation (`!…`) — unsupported.
    pub negated: bool,
}

/// Parse `.gitignore`-style text into rules.
pub fn parse_gitignore(text: &str) -> Vec<IgnoreRule> {
    let mut rules = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (negated, line) = match line.strip_prefix('!') {
            Some(rest) => (true, rest),
            None => (false, line),
        };
        let (anchored, line) = match line.strip_prefix('/') {
            Some(rest) => (true, rest),
            None => (false, line),
        };
        let (dir_only, pattern) = match line.strip_suffix('/') {
            Some(rest) => (true, rest.to_string()),
            None => (false, line.to_string()),
        };
        if pattern.is_empty() {
            continue;
        }
        let basename_only = !pattern.contains('/');
        rules.push(IgnoreRule {
            pattern,
            dir_only,
            basename_only,
            anchored,
            negated,
        });
    }
    rules
}

/// Glob match for one path segment: `*` (any run), `?` (one char),
/// `[a-z]` ranges. No `/` crossing (segments are matched separately).
pub fn glob_segment_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    glob_match_inner(&p, 0, &t, 0)
}

fn glob_match_inner(p: &[char], mut pi: usize, t: &[char], mut ti: usize) -> bool {
    while pi < p.len() {
        match p[pi] {
            '*' => {
                // Collapse runs of `*`, then try every split.
                while pi < p.len() && p[pi] == '*' {
                    pi += 1;
                }
                if pi == p.len() {
                    return true;
                }
                for skip in ti..=t.len() {
                    if glob_match_inner(p, pi, t, skip) {
                        return true;
                    }
                }
                return false;
            }
            '?' => {
                if ti >= t.len() {
                    return false;
                }
                pi += 1;
                ti += 1;
            }
            '[' => {
                if ti >= t.len() {
                    return false;
                }
                let mut j = pi + 1;
                let negated = j < p.len() && (p[j] == '!' || p[j] == '^');
                if negated {
                    j += 1;
                }
                let mut matched = false;
                let mut first = true;
                while j < p.len() && (p[j] != ']' || first) {
                    first = false;
                    if j + 2 < p.len() && p[j + 1] == '-' && p[j + 2] != ']' {
                        if p[j] <= t[ti] && t[ti] <= p[j + 2] {
                            matched = true;
                        }
                        j += 3;
                    } else {
                        if p[j] == t[ti] {
                            matched = true;
                        }
                        j += 1;
                    }
                }
                if j >= p.len() || matched == negated {
                    return false;
                }
                pi = j + 1;
                ti += 1;
            }
            c => {
                if ti >= t.len() || t[ti] != c {
                    return false;
                }
                pi += 1;
                ti += 1;
            }
        }
    }
    ti == t.len()
}

/// Match pattern segments against path segments, where a `**`
/// segment matches zero or more whole segments (gitignore rule).
fn segments_match(pat: &[&str], segs: &[&str]) -> bool {
    if pat.is_empty() {
        return segs.is_empty();
    }
    if pat[0] == "**" {
        return (0..=segs.len()).any(|skip| segments_match(&pat[1..], &segs[skip..]));
    }
    !segs.is_empty() && glob_segment_match(pat[0], segs[0]) && segments_match(&pat[1..], &segs[1..])
}

/// Does `rel` (slash-separated, relative to the repo root) match any rule?
/// Negated rules never match (unsupported — documented in the module docs).
/// A rule also matches when it matches a leading directory prefix of
/// `rel` (ignoring a directory ignores everything under it).
pub fn is_ignored(rel: &str, is_dir: bool, rules: &[IgnoreRule]) -> bool {
    let segments: Vec<&str> = rel.split('/').collect();
    for rule in rules {
        if rule.negated {
            continue;
        }
        if rule.dir_only && !is_dir {
            continue;
        }
        // Anchored patterns (`/name`) match from the root only, even
        // when they are a single segment — a leading `/` beats the
        // basename rule. A prefix match also covers files under an
        // ignored directory (e.g. `/docs` ignores `docs/x.md`).
        if rule.anchored {
            let pat_segs: Vec<&str> = rule.pattern.split('/').collect();
            // Prefix match: the pattern may name a directory above
            // the path (e.g. `/docs` ignores `docs/x.md`).
            if (1..=segments.len()).any(|n| segments_match(&pat_segs, &segments[..n])) {
                return true;
            }
            continue;
        }
        if rule.basename_only {
            // Match against any single segment (file or dir name).
            if segments
                .iter()
                .any(|s| glob_segment_match(&rule.pattern, s))
            {
                return true;
            }
        } else {
            // Unanchored multi-segment pattern: match any suffix of
            // the path, or a directory prefix of a suffix.
            let pat_segs: Vec<&str> = rule.pattern.split('/').collect();
            for start in 0..segments.len() {
                if (1..=(segments.len() - start))
                    .any(|n| segments_match(&pat_segs, &segments[start..start + n]))
                {
                    return true;
                }
            }
        }
    }
    false
}

/// [`is_ignored`] with per-rule directory prefixes (nested
/// `.gitignore` files): a rule only applies to paths under its
/// prefix, matched relative to that prefix.
fn is_ignored_prefixed(rel: &str, is_dir: bool, rules: &[(String, IgnoreRule)]) -> bool {
    rules.iter().any(|(prefix, rule)| {
        let sub = if prefix.is_empty() {
            Some(rel)
        } else {
            rel.strip_prefix(prefix.as_str())
                .and_then(|rest| rest.strip_prefix('/'))
        };
        sub.is_some_and(|sub| is_ignored(sub, is_dir, std::slice::from_ref(rule)))
    })
}

fn looks_like_secret(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    SECRET_FILENAMES.contains(&lower.as_str())
        || SECRET_NAME_FRAGMENTS.iter().any(|f| lower.contains(f))
}

fn is_binary_sample(bytes: &[u8]) -> bool {
    bytes.iter().take(8192).any(|b| *b == 0)
}

/// Walk `root` and collect the files to package, in sorted order.
/// Returns `(included, skipped_with_reason)`.
pub fn collect_repo_files(root: &Path) -> (Vec<PathBuf>, Vec<(PathBuf, String)>) {
    let mut included = Vec::new();
    let mut skipped: Vec<(PathBuf, String)> = Vec::new();
    let mut rules: Vec<IgnoreRule> = Vec::new();
    let mut negations: Vec<String> = Vec::new();
    if let Ok(text) = std::fs::read_to_string(root.join(".gitignore")) {
        for raw in text.lines() {
            let line = raw.trim();
            if line.starts_with('!') {
                negations.push(line.to_string());
            }
        }
        rules = parse_gitignore(&text);
    }
    for n in &negations {
        skipped.push((
            root.join(".gitignore"),
            format!("negated gitignore pattern {n:?} is not supported and was ignored"),
        ));
    }
    // Each stack entry carries the ignore rules in force for that
    // directory: (prefix, rule) pairs, where a nested `.gitignore`
    // adds rules prefixed by its own relative directory (CORE-4).
    let root_rules: Vec<(String, IgnoreRule)> =
        rules.into_iter().map(|r| (String::new(), r)).collect();
    let mut stack: Vec<(PathBuf, Vec<(String, IgnoreRule)>)> =
        vec![(root.to_path_buf(), root_rules)];
    let mut seen_dirs: HashSet<PathBuf> = HashSet::new();
    while let Some((dir, dir_rules)) = stack.pop() {
        let entries = match std::fs::read_dir(&dir) {
            Ok(e) => e,
            Err(err) => {
                skipped.push((dir.clone(), format!("cannot list directory: {err}")));
                continue;
            }
        };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let path = entry.path();
            let rel = path
                .strip_prefix(root)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_default();
            let ft = match entry.file_type() {
                Ok(f) => f,
                Err(_) => continue,
            };
            if ft.is_symlink() {
                skipped.push((path, "symlink (not followed)".to_string()));
                continue;
            }
            if ft.is_dir() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if ALWAYS_SKIP_DIRS.contains(&name.as_str()) {
                    skipped.push((path, format!("always-skipped directory {name}")));
                    continue;
                }
                if is_ignored_prefixed(&rel, true, &dir_rules) {
                    skipped.push((path, "ignored by .gitignore".to_string()));
                    continue;
                }
                if seen_dirs.insert(path.clone()) {
                    let mut child_rules = dir_rules.clone();
                    if let Ok(text) = std::fs::read_to_string(path.join(".gitignore")) {
                        child_rules
                            .extend(parse_gitignore(&text).into_iter().map(|r| (rel.clone(), r)));
                    }
                    stack.push((path, child_rules));
                }
                continue;
            }
            if !ft.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if name == ".gitignore" || name == ".gitattributes" {
                continue;
            }
            if looks_like_secret(&name) {
                skipped.push((path, "possible secret/credential file".to_string()));
                continue;
            }
            if is_ignored_prefixed(&rel, false, &dir_rules) {
                skipped.push((path, "ignored by .gitignore".to_string()));
                continue;
            }
            included.push(path);
        }
    }
    included.sort();
    (included, skipped)
}

/// Render the packaged Markdown document. Files over the cap or binary
/// files are moved to `skipped` and listed, not embedded.
/// `on_file` is called with each included file's relative path (job
/// progress logging).
pub fn package_repo_to_markdown(
    req: &PackageRepoRequest,
    on_file: &mut dyn FnMut(&str),
) -> Result<(String, Vec<String>, Vec<String>), String> {
    let root = PathBuf::from(&req.dir_path);
    if !root.is_dir() {
        return Err(format!("repo directory does not exist: {}", root.display()));
    }
    let max_file_bytes = req.max_file_bytes.unwrap_or(DEFAULT_MAX_FILE_BYTES);
    let (files, mut skipped) = collect_repo_files(&root);
    let mut out = String::new();
    out.push_str(&format!("# Repository: {}\n\n", root.display()));
    out.push_str("Generated by weavon-GUI repo-to-document. Secrets, build\n");
    out.push_str("directories and ignored files are never included (see Skipped).\n\n");
    let mut included_names: Vec<String> = Vec::new();
    let mut skipped_names: Vec<String> = skipped
        .iter()
        .map(|(p, why)| {
            format!(
                "- {} — {why}",
                p.strip_prefix(&root).unwrap_or(p).to_string_lossy()
            )
        })
        .collect();
    let mut total: u64 = 0;
    for path in &files {
        let rel = path
            .strip_prefix(&root)
            .unwrap_or(path)
            .to_string_lossy()
            .to_string();
        on_file(&rel);
        let meta = match std::fs::metadata(path) {
            Ok(m) => m,
            Err(e) => {
                skipped_names.push(format!("- {rel} — cannot stat: {e}"));
                continue;
            }
        };
        if meta.len() > max_file_bytes {
            skipped_names.push(format!(
                "- {rel} — over size cap ({} bytes > {max_file_bytes})",
                meta.len()
            ));
            continue;
        }
        if total + meta.len() > MAX_TOTAL_BYTES {
            skipped_names.push(format!("- {rel} — total output cap reached"));
            continue;
        }
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                skipped_names.push(format!("- {rel} — cannot read: {e}"));
                continue;
            }
        };
        if is_binary_sample(&bytes) {
            skipped_names.push(format!("- {rel} — binary file"));
            continue;
        }
        let content = String::from_utf8_lossy(&bytes);
        total += meta.len();
        included_names.push(rel.clone());
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().into_owned())
            .unwrap_or_default();
        out.push_str(&format!("## `{rel}`\n\n```{ext}\n{content}\n```\n\n"));
    }
    if !skipped_names.is_empty() {
        out.push_str("## Skipped\n\n");
        for s in &skipped_names {
            out.push_str(s);
            out.push('\n');
        }
    }
    let _ = &mut skipped;
    Ok((out, included_names, skipped_names))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn gitignore_parsing_and_matching() {
        let rules = parse_gitignore("*.log\nbuild/\n/docs\nsrc/*.tmp\n!keep.log\n");
        assert!(is_ignored("a.log", false, &rules));
        assert!(is_ignored("sub/a.log", false, &rules));
        assert!(is_ignored("build", true, &rules));
        assert!(!is_ignored("build", false, &rules)); // dir-only rule
        assert!(is_ignored("docs", true, &rules));
        assert!(!is_ignored("sub/docs", true, &rules)); // anchored
        assert!(is_ignored("src/x.tmp", false, &rules));
        assert!(!is_ignored("other/x.tmp", false, &rules));
        // Negation is unsupported: keep.log stays ignored by *.log.
        assert!(is_ignored("keep.log", false, &rules));
    }

    #[test]
    fn glob_segments_match_ranges_and_stars() {
        assert!(glob_segment_match("*.rs", "main.rs"));
        assert!(!glob_segment_match("*.rs", "main.txt"));
        assert!(glob_segment_match("file[0-9].txt", "file3.txt"));
        assert!(!glob_segment_match("file[0-9].txt", "filex.txt"));
        assert!(glob_segment_match("a?c", "abc"));
    }

    #[test]
    fn collect_skips_secrets_build_dirs_and_git() {
        let dir = std::env::temp_dir().join("weavon-gui-repo-test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("src")).unwrap();
        fs::create_dir_all(dir.join(".git")).unwrap();
        fs::create_dir_all(dir.join("node_modules")).unwrap();
        fs::create_dir_all(dir.join("target")).unwrap();
        fs::write(dir.join("src/main.rs"), "fn main() {}\n").unwrap();
        fs::write(dir.join(".git/config"), "x").unwrap();
        fs::write(dir.join("node_modules/x.js"), "x").unwrap();
        fs::write(dir.join("target/a"), "x").unwrap();
        fs::write(dir.join(".env"), "KEY=1\n").unwrap();
        fs::write(dir.join("id_rsa"), "x").unwrap();
        fs::write(dir.join(".gitignore"), "ignored.txt\n").unwrap();
        fs::write(dir.join("ignored.txt"), "x").unwrap();
        fs::write(dir.join("README.md"), "# Hi\n").unwrap();
        let (included, skipped) = collect_repo_files(&dir);
        let names: Vec<String> = included
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert!(names.contains(&"main.rs".to_string()));
        assert!(names.contains(&"README.md".to_string()));
        assert!(!names.contains(&".env".to_string()));
        assert!(!names.contains(&"config".to_string()));
        assert!(!names.contains(&"x.js".to_string()));
        assert!(skipped.iter().any(|(_, w)| w.contains("secret")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn collect_skips_secret_dirs_dotfiles_and_nested_gitignore() {
        // CORE-4 confirmed tree: only src/main.rs may be included.
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for sub in ["secrets", ".aws", ".ssh", "config", "src", "docs"] {
            fs::create_dir_all(root.join(sub)).unwrap();
        }
        fs::write(root.join("secrets/prod.txt"), "x").unwrap();
        fs::write(root.join(".npmrc"), "//registry/:_authToken=x").unwrap();
        fs::write(root.join(".netrc"), "machine x password y").unwrap();
        fs::write(root.join(".aws/credentials"), "x").unwrap();
        fs::write(root.join(".ssh/config"), "x").unwrap();
        fs::write(root.join("config/api_token.txt"), "x").unwrap();
        fs::write(root.join("config/APIKEY.txt"), "x").unwrap();
        fs::write(root.join("src/main.rs"), "fn main() {}").unwrap();
        fs::write(root.join(".env"), "KEY=1").unwrap();
        // Nested .gitignore applies below its own folder only.
        fs::write(root.join("docs/.gitignore"), "draft.md\n**/deep.txt\n").unwrap();
        fs::write(root.join("docs/draft.md"), "x").unwrap();
        fs::write(root.join("docs/keep.md"), "x").unwrap();
        fs::create_dir_all(root.join("docs/a/b")).unwrap();
        fs::write(root.join("docs/a/b/deep.txt"), "x").unwrap();
        fs::write(root.join("draft.md"), "root draft stays").unwrap();
        let (included, _skipped) = collect_repo_files(root);
        let rels: Vec<String> = included
            .iter()
            .map(|p| {
                p.strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect();
        assert_eq!(rels, vec!["docs/keep.md", "draft.md", "src/main.rs"]);
        // `**` in a root pattern.
        let rules = parse_gitignore("a/**/b.txt\n");
        assert!(is_ignored("a/b.txt", false, &rules));
        assert!(is_ignored("a/x/y/b.txt", false, &rules));
        assert!(!is_ignored("a/x/y/c.txt", false, &rules));
    }

    #[test]
    fn packaging_produces_markdown_and_lists_skipped() {
        let dir = std::env::temp_dir().join("weavon-gui-repo-test2");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a.rs"), "fn a() {}\n").unwrap();
        fs::write(dir.join("big.bin"), vec![0u8; 100]).unwrap();
        let req = PackageRepoRequest {
            dir_path: dir.display().to_string(),
            output_path: String::new(),
            max_file_bytes: None,
        };
        let mut seen = Vec::new();
        let (md, included, skipped) =
            package_repo_to_markdown(&req, &mut |rel: &str| seen.push(rel.to_string())).unwrap();
        assert!(md.contains("## `a.rs`"));
        assert!(included.contains(&"a.rs".to_string()));
        assert!(skipped.iter().any(|s| s.contains("big.bin")));
        assert_eq!(seen, vec!["a.rs".to_string(), "big.bin".to_string()]);
        let _ = fs::remove_dir_all(&dir);
    }
}
