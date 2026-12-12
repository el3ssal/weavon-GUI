# Autostart + update check (item 15, 2026-12-10)

Two opt-in Settings features: **start with Windows** and a
**lightweight update check**. Neither is on by default, neither
downloads or installs anything, and there is no silent update path.
Signed auto-update (`tauri-plugin-updater`) remains a first-release
decision and is deliberately not used.

## Start with Windows

- Official `tauri-plugin-autostart` 2.7.0 (Apache-2.0 OR MIT),
  desktop-only, **registered from Rust only** — no JavaScript
  bindings and no capability permissions for the frontend, the same
  pattern as the tray, global hotkey and single-instance plugins.
  Two commands wrap it: `get_autostart_status` / `set_autostart`.
- **Opt-in, default off.** Nothing is registered until the user
  turns it on in Settings → Startup & updates. The state shown is
  read back from the OS registration (`is_enabled()`), which is the
  source of truth; `settings.autostart_enabled` is only a mirror.
  Removing the entry in Windows Task Manager is therefore reported
  honestly instead of the UI claiming it is still on.
- **Portable runs cannot enable it.** The Windows registration
  stores the executable's absolute path; a portable folder is meant
  to move, so enabling from a portable copy is refused with a clear
  reason (core `autostart::check_autostart_change`). Disabling
  always works, so a portable copy can clean up a registration an
  installed copy made.
- **Start hidden is a separate explicit choice**
  (`autostart_minimized`, default off). The registered command line
  always carries `--autostart`; whether that launch starts hidden
  in the tray is decided at launch from the setting, so toggling
  the preference needs no re-registration. Hiding additionally
  requires a live tray icon — if tray creation fails, the window
  shows normally (the user is never trapped with an invisible app,
  same rule as close/minimize-to-tray). Manual launches always
  show the window.
- **Single-instance interaction:** if the app is already running
  when the autostart entry fires, the second launch does not yank
  the window to the foreground.

Decision logic is pure and unit-tested in
`src-tauri/core/src/autostart.rs`; the Tauri layer only wires the
plugin. Actual registry behaviour still needs verification on a
real Windows machine (this was built in a Linux cloud environment;
Windows CI compiles and tests it, but does not sign in).

## Update check (notify only)

- Asks GitHub for the latest published release of
  `el3ssal/weavon-GUI` and `weavon/weavon`
  (`GET https://api.github.com/repos/<repo>/releases/latest`, fixed
  URLs, no credentials, 15 s timeout, 1 MiB body cap) and compares
  semver against this build's version / the **pinned** engine
  version. Implemented in `src-tauri/core/src/updates.rs` with the
  existing `ureq` dependency; parsing/comparison/consent-interval
  logic is unit-tested offline.
- **Consent is explicit and separate** from `allow_engine_network`
  (which governs documents fetching remote content):
  - Manual check: pressing "Check for updates now" in Settings is
    the consent for that one check; the hint says it contacts
    GitHub.
  - Periodic check: separate opt-in (`periodic_update_check`,
    default off), at most once per day, enforced in Rust before
    any network call; a toast appears only when a newer release
    actually exists.
- **Honest states per target:** `no_release` (no published release
  found for that target — reported as such, never as "up to date";
  since v0.1.0 was published on 2026-12-11, the weavon-GUI check
  compares against that release),
  `up_to_date`, `update_available`, `newer_than_latest`, and
  `error` (offline / rate-limited / malformed — never dressed up
  as "no update"). The last result is cached locally and shown in
  Settings without any network call.
- **The engine is never upgraded by a check.** A newer engine
  release is a notification only; bumping the pin stays the
  deliberate, tested process in `documentation/ENGINE_PIN.md`. As of
  2026-12-10 the latest engine release is still **v0.3.0** (checked
  on the upstream releases page), so the pin is unchanged.
- "Open releases page" opens a fixed, core-built GitHub URL for
  the chosen target; no frontend-supplied URL is trusted, and
  release URLs from the API response are validated to belong to
  the expected repository before being surfaced.
