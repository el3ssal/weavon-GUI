//! Lightweight update *check* for the app and the pinned engine.
//!
//! Deliberately NOT an updater: this module only asks GitHub for the
//! latest published release of each repository and compares versions.
//! It never downloads, installs, or replaces anything, and there is
//! no silent/background update path. `tauri-plugin-updater` (signed
//! auto-update) is a first-release decision and is not used here.
//!
//! Consent model (separate from `allow_engine_network`, which governs
//! documents fetching remote content through the engine):
//! - A manual check happens only when the user presses the button in
//!   Settings — that press is the explicit consent for that one check,
//!   and the hint text says it contacts GitHub.
//! - Periodic checks are a separate opt-in setting
//!   (`periodic_update_check`, default off), at most once per
//!   [`PERIODIC_INTERVAL_SECS`]. The Tauri layer enforces both the
//!   opt-in and the interval before any network call.
//!
//! Honesty rules:
//! - The app has no published release yet, so its check returns the
//!   `no_release` state — reported as-is, never dressed up as
//!   "up to date".
//! - The engine check compares against the *pinned* version
//!   ([`crate::engine::PINNED_VERSION`]) and is a notification only:
//!   a newer engine is never adopted automatically; upgrading the pin
//!   stays a deliberate, tested change (see `documentation/ENGINE_PIN.md`).
//! - A failed check (offline, rate-limited, malformed response) is a
//!   per-target `error` state, never "no update".
//!
//! The network surface is two fixed HTTPS GETs to `api.github.com`
//! for two hard-coded repositories. No user input reaches the URL,
//! no credentials are sent, and the response body is size-capped.
//! Release URLs are validated to belong to the expected repository
//! before they can be opened.

use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::time::Duration;

/// The app's own repository.
pub const APP_REPO: &str = "el3ssal/weavon-GUI";
/// The pinned engine's repository.
pub const ENGINE_REPO: &str = "weavon/weavon";
/// Minimum seconds between periodic (opt-in) checks: once a day.
pub const PERIODIC_INTERVAL_SECS: i64 = 24 * 60 * 60;
/// Settings-table key holding the last check result (JSON).
pub const LAST_CHECK_KEY: &str = "update_check_last";

/// One target's (app or engine) latest-release comparison.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseCheck {
    /// `"app"` or `"engine"`.
    pub target: String,
    /// `owner/repo` the check queried.
    pub repo: String,
    /// Version this build carries (app version / pinned engine).
    pub current_version: String,
    /// Latest published release version, when one exists.
    pub latest_version: Option<String>,
    /// `"no_release" | "up_to_date" | "update_available" |
    /// "newer_than_latest" | "error"`.
    pub state: String,
    pub update_available: bool,
    /// Validated `https://github.com/<repo>/releases/…` URL.
    pub release_url: Option<String>,
    pub published_at: Option<String>,
    /// Failure detail when `state == "error"`.
    pub error: Option<String>,
}

/// Result of one update check (both targets, one timestamp).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateCheckResult {
    /// ISO-8601 UTC, when the check ran.
    pub checked_at: String,
    pub app: ReleaseCheck,
    pub engine: ReleaseCheck,
}

impl UpdateCheckResult {
    pub fn any_update_available(&self) -> bool {
        self.app.update_available || self.engine.update_available
    }
}

/// A parsed semantic version (core + optional prerelease; build
/// metadata is ignored for ordering, per semver).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub prerelease: Vec<String>,
}

/// Parse `v1.2.3`, `1.2`, `1.2.3-rc.1+build` … Returns `None` for
/// anything that is not recognizably semver — an unparseable tag is
/// reported as an error state, never guessed at.
pub fn parse_semver(raw: &str) -> Option<SemVer> {
    let s = raw.trim().strip_prefix('v').unwrap_or(raw.trim());
    let (core_pre, _build) = match s.split_once('+') {
        Some((a, b)) => (a, Some(b)),
        None => (s, None),
    };
    let (core, prerelease) = match core_pre.split_once('-') {
        Some((a, b)) => (a, b),
        None => (core_pre, ""),
    };
    let mut parts = core.split('.');
    let major: u64 = parts.next()?.parse().ok()?;
    let minor: u64 = parts.next().unwrap_or("0").parse().ok()?;
    let patch: u64 = parts.next().unwrap_or("0").parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    let prerelease: Vec<String> = if prerelease.is_empty() {
        Vec::new()
    } else {
        let ids: Vec<String> = prerelease.split('.').map(str::to_string).collect();
        if ids.iter().any(|id| id.is_empty()) {
            return None;
        }
        ids
    };
    Some(SemVer {
        major,
        minor,
        patch,
        prerelease,
    })
}

/// Semver ordering: core first; a prerelease sorts before its
/// release; prerelease identifiers compare numerically when both
/// numeric, numeric before alphanumeric, shorter list first when it
/// is a prefix of the longer.
pub fn compare_semver(a: &SemVer, b: &SemVer) -> Ordering {
    let core = (a.major, a.minor, a.patch).cmp(&(b.major, b.minor, b.patch));
    if core != Ordering::Equal {
        return core;
    }
    match (a.prerelease.is_empty(), b.prerelease.is_empty()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        (false, false) => {
            for (x, y) in a.prerelease.iter().zip(b.prerelease.iter()) {
                let ord = match (x.parse::<u64>(), y.parse::<u64>()) {
                    (Ok(nx), Ok(ny)) => nx.cmp(&ny),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => x.cmp(y),
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            a.prerelease.len().cmp(&b.prerelease.len())
        }
    }
}

/// The fixed releases page for a target — the only URL the UI can
/// ask the backend to open, so no frontend-supplied URL is trusted.
pub fn releases_page_url(target: &str) -> Option<String> {
    let repo = match target {
        "app" => APP_REPO,
        "engine" => ENGINE_REPO,
        _ => return None,
    };
    Some(format!("https://github.com/{repo}/releases"))
}

/// Whether a periodic check is due: never checked, or the last check
/// is at least [`PERIODIC_INTERVAL_SECS`] old. Timestamps are Unix
/// seconds; a clock that moved backwards counts as due (the opt-in
/// still gates the network call itself).
pub fn periodic_due(last_checked_unix: Option<i64>, now_unix: i64) -> bool {
    match last_checked_unix {
        None => true,
        Some(last) => now_unix - last >= PERIODIC_INTERVAL_SECS || now_unix < last,
    }
}

fn base_check(target: &str, repo: &str, current_version: &str) -> ReleaseCheck {
    ReleaseCheck {
        target: target.to_string(),
        repo: repo.to_string(),
        current_version: current_version.to_string(),
        latest_version: None,
        state: "error".to_string(),
        update_available: false,
        release_url: None,
        published_at: None,
        error: None,
    }
}

/// Build a check from a GitHub "latest release" JSON body. Pure:
/// the network fetch is separate so this is unit-testable offline.
pub fn check_from_release_json(
    target: &str,
    repo: &str,
    current_version: &str,
    body: &str,
) -> ReleaseCheck {
    let mut check = base_check(target, repo, current_version);
    let value: serde_json::Value = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(e) => {
            check.error = Some(format!("GitHub returned invalid JSON: {e}"));
            return check;
        }
    };
    let Some(tag) = value.get("tag_name").and_then(|v| v.as_str()) else {
        check.error = Some("GitHub response has no tag_name".to_string());
        return check;
    };
    let Some(latest) = parse_semver(tag) else {
        check.error = Some(format!("latest release tag {tag:?} is not a version"));
        return check;
    };
    let Some(current) = parse_semver(current_version) else {
        check.error = Some(format!(
            "current version {current_version:?} is not a version"
        ));
        return check;
    };
    // Only ever surface a release URL inside the expected repo.
    let expected_prefix = format!("https://github.com/{repo}/releases/");
    check.release_url = value
        .get("html_url")
        .and_then(|v| v.as_str())
        .filter(|url| url.starts_with(&expected_prefix))
        .map(str::to_string);
    check.published_at = value
        .get("published_at")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    check.latest_version = Some(
        tag.trim()
            .strip_prefix('v')
            .unwrap_or(tag.trim())
            .to_string(),
    );
    check.state = match compare_semver(&latest, &current) {
        Ordering::Greater => {
            check.update_available = true;
            "update_available".to_string()
        }
        Ordering::Equal => "up_to_date".to_string(),
        Ordering::Less => "newer_than_latest".to_string(),
    };
    check
}

/// The honest "this repository has published no release" check
/// (GitHub answers 404 for `/releases/latest` in that case).
pub fn no_release_check(target: &str, repo: &str, current_version: &str) -> ReleaseCheck {
    let mut check = base_check(target, repo, current_version);
    check.state = "no_release".to_string();
    check
}

fn error_check(target: &str, repo: &str, current_version: &str, error: String) -> ReleaseCheck {
    let mut check = base_check(target, repo, current_version);
    check.error = Some(error);
    check
}

/// Fetch one repository's latest release from the GitHub API.
/// Blocking; callers run it off the UI thread. 404 is the
/// no-release state, every other failure is an error state.
fn fetch_latest(target: &str, repo: &str, current_version: &str) -> ReleaseCheck {
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .http_status_as_error(false)
        .max_redirects(3)
        .build();
    let agent = ureq::Agent::new_with_config(config);
    let response = agent
        .get(&url)
        .header("Accept", "application/vnd.github+json")
        .header("User-Agent", "weavon-GUI update check")
        .call();
    let mut response = match response {
        Ok(r) => r,
        Err(ureq::Error::Timeout(_)) => {
            return error_check(
                target,
                repo,
                current_version,
                "GitHub did not answer within 15s".to_string(),
            );
        }
        Err(ureq::Error::HostNotFound) => {
            return error_check(
                target,
                repo,
                current_version,
                "could not resolve api.github.com (offline?)".to_string(),
            );
        }
        Err(e) => {
            return error_check(
                target,
                repo,
                current_version,
                format!("could not reach GitHub: {e}"),
            );
        }
    };
    let status = response.status().as_u16();
    if status == 404 {
        return no_release_check(target, repo, current_version);
    }
    let body = match response
        .body_mut()
        .with_config()
        .limit(1024 * 1024)
        .read_to_string()
    {
        Ok(b) => b,
        Err(e) => {
            return error_check(
                target,
                repo,
                current_version,
                format!("could not read GitHub response: {e}"),
            );
        }
    };
    if !(200..300).contains(&status) {
        let hint = if status == 403 || status == 429 {
            " (GitHub rate limit — try again later)"
        } else {
            ""
        };
        return error_check(
            target,
            repo,
            current_version,
            format!("GitHub answered HTTP {status}{hint}"),
        );
    }
    check_from_release_json(target, repo, current_version, &body)
}

/// Run both checks. Blocking network I/O — the Tauri command runs
/// this on a blocking thread. The engine comparison is against the
/// pinned version and is notification-only.
pub fn check_for_updates(app_version: &str) -> UpdateCheckResult {
    UpdateCheckResult {
        checked_at: crate::now_iso(),
        app: fetch_latest("app", APP_REPO, app_version),
        engine: fetch_latest("engine", ENGINE_REPO, crate::engine::PINNED_VERSION),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> SemVer {
        parse_semver(s).unwrap()
    }

    #[test]
    fn semver_parsing() {
        assert_eq!(v("v0.3.0"), v("0.3.0"));
        assert_eq!(v("1.2"), v("1.2.0"));
        assert_eq!(v("1.2.3+build.5"), v("1.2.3"));
        assert!(parse_semver("release-1").is_none());
        assert!(parse_semver("1.2.3.4").is_none());
        assert!(parse_semver("").is_none());
        assert!(parse_semver("1.2.x").is_none());
    }

    #[test]
    fn semver_ordering() {
        assert_eq!(compare_semver(&v("0.3.1"), &v("0.3.0")), Ordering::Greater);
        assert_eq!(compare_semver(&v("0.3.0"), &v("0.3.0")), Ordering::Equal);
        assert_eq!(compare_semver(&v("1.0.0"), &v("0.9.9")), Ordering::Greater);
        // Prerelease before release; numeric identifiers numerically.
        assert_eq!(
            compare_semver(&v("0.3.0-rc.1"), &v("0.3.0")),
            Ordering::Less
        );
        assert_eq!(
            compare_semver(&v("0.3.0-rc.2"), &v("0.3.0-rc.10")),
            Ordering::Less
        );
        assert_eq!(
            compare_semver(&v("0.3.0-alpha"), &v("0.3.0-alpha.1")),
            Ordering::Less
        );
    }

    const ENGINE_BODY: &str = r#"{
        "tag_name": "v0.3.0",
        "html_url": "https://github.com/weavon/weavon/releases/tag/v0.3.0",
        "published_at": "2026-12-07T00:00:00Z",
        "draft": false,
        "prerelease": false
    }"#;

    #[test]
    fn up_to_date_against_pin() {
        let check = check_from_release_json("engine", ENGINE_REPO, "0.3.0", ENGINE_BODY);
        assert_eq!(check.state, "up_to_date");
        assert!(!check.update_available);
        assert_eq!(check.latest_version.as_deref(), Some("0.3.0"));
        assert_eq!(
            check.release_url.as_deref(),
            Some("https://github.com/weavon/weavon/releases/tag/v0.3.0")
        );
    }

    #[test]
    fn newer_engine_is_notification_only_state() {
        let body = ENGINE_BODY.replace("v0.3.0", "v0.3.1");
        let check = check_from_release_json("engine", ENGINE_REPO, "0.3.0", &body);
        assert_eq!(check.state, "update_available");
        assert!(check.update_available);
        assert_eq!(check.latest_version.as_deref(), Some("0.3.1"));
    }

    #[test]
    fn foreign_release_url_is_dropped() {
        let body = ENGINE_BODY.replace(
            "https://github.com/weavon/weavon/releases/tag/v0.3.0",
            "https://example.com/evil",
        );
        let check = check_from_release_json("engine", ENGINE_REPO, "0.3.0", &body);
        assert_eq!(check.state, "up_to_date");
        assert!(check.release_url.is_none());
    }

    #[test]
    fn malformed_responses_are_errors_not_up_to_date() {
        for body in ["not json", "{}", r#"{"tag_name": "nightly"}"#] {
            let check = check_from_release_json("app", APP_REPO, "0.1.0", body);
            assert_eq!(check.state, "error", "body: {body}");
            assert!(check.error.is_some());
            assert!(!check.update_available);
        }
    }

    #[test]
    fn no_release_is_its_own_honest_state() {
        let check = no_release_check("app", APP_REPO, "0.1.0");
        assert_eq!(check.state, "no_release");
        assert!(check.latest_version.is_none());
        assert!(!check.update_available);
    }

    #[test]
    fn releases_page_url_is_fixed_per_target() {
        assert_eq!(
            releases_page_url("app").as_deref(),
            Some("https://github.com/el3ssal/weavon-GUI/releases")
        );
        assert_eq!(
            releases_page_url("engine").as_deref(),
            Some("https://github.com/weavon/weavon/releases")
        );
        assert!(releases_page_url("https://example.com").is_none());
    }

    #[test]
    fn periodic_due_rules() {
        assert!(periodic_due(None, 1_000));
        assert!(!periodic_due(Some(1_000), 1_000 + 3_600));
        assert!(periodic_due(Some(1_000), 1_000 + PERIODIC_INTERVAL_SECS));
        // Clock moved backwards: due, opt-in still gates the call.
        assert!(periodic_due(Some(2_000), 1_000));
    }
}
