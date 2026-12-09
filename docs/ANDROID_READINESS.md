# Android readiness review — shared core

> **Historical record.** This document describes the state at its date
> (see header); numbers and status in it are as of then and are not kept
> current. For the present state see `README.md`, `ROADMAP.md`, and
> `docs/ENGINE_PIN.md`.


**Date:** 2026-12-06 | **Scope:** `src-tauri/core` at Phase 2 HEAD `40837f5`
plus Phase 3 (Worker A) and Phase 4 (Worker B) work in progress.
**Verdict:** the core is already largely platform-neutral by design
(Tauri-free, std + serde + rusqlite only). No module needs a rewrite.
Two modules need real work before an Android client can use them
(`engine`, `jobs` — both because they assume a runnable subprocess),
one needs a small API addition (`db` — content-URI paths), and the
rest are reusable as-is or with the notes below.

Line numbers are as of this review; Worker A is editing `db.rs`,
`models.rs`, `security.rs` and `jobs.rs` concurrently, so numbers in
those files may shift.

## How to read this

- **Portable** — reuse unchanged on Android.
- **Portable with notes** — reuse, but the Android shell must call it
  differently or supply a different input (noted per module).
- **Needs work** — a real change is required before Android use.

## Per-module review

### `models.rs` — Portable

Pure serde structs (`Job`, `ConvertRequest`, `Capabilities`, library /
workflow / watch types). No paths, no I/O, no platform assumptions.
One caveat for the Android shell: several fields are filesystem paths
as `String`s (`input_path`, `output_path`, `LibraryItem.path`). On
Android those will often be `content://` URIs, not paths — the shell
must copy shared content into app-private storage first and store the
*local* path (see `db.rs` below). The types themselves need no change.

### `engine.rs` — Needs work (the big one)

This is the only module that assumes a desktop OS in a load-bearing way.

- **Portable parts:** `parse_version_output` (L160), `ChildOutcome`,
  the timeout/capture-cap logic in `wait_child` (L320) — all pure or
  std-only and reusable wherever a subprocess exists.
- **Desktop assumptions:**
  - `host_triple()` (L43) has no Android arm: `("android", "aarch64")`
    returns `None`. Deliberately NOT extended here: there is no
    vendored `weavon-aarch64-linux-android` binary, and on Android the
    engine cannot run as a sidecar subprocess at all (no exec of
    bundled binaries from an APK; the app would need the `weavon`
    library crates, or a server/FFI boundary — see
    `ANDROID_ARCHITECTURE.md` §3). Returning a triple would make
    `resolve_engine()` look for a file that can never exist.
  - `resolve_engine()` (L76) resolves via `WEAVON_GUI_ENGINE_PATH`
    (L78), `std::env::current_exe()` sidecar/resource layouts
    (L91–L98), `CARGO_MANIFEST_DIR` dev checkout (L104), and `weavon`
    on `PATH` (L136–144). None of these exist on Android: env vars
    are not settable by the app, there is no exe-adjacent `binaries/`
    dir, and there is no usable `PATH`. Android needs a different
    resolution strategy (engine-as-library or remote engine), not a
    tweak of this search order.
  - `Engine::command` / `run` / `wait_child` spawn a child process
    with piped stdout/stderr on reader threads. Process spawning from
    a Tauri mobile app is effectively unavailable on Android.
- **What must change:** the Android shell needs an `Engine`-shaped
  adapter that does NOT spawn a process — either a binding to the
  `weavon-*` library crates (needs upstream API stability work) or a
  clearly-marked "engine unavailable on this device" mode where
  conversion jobs are queued for the desktop. `capabilities::discover`
  must then report "no engine" instead of erroring at startup.

### `capabilities.rs` — Portable with notes

The parsers (`parse_format_list`, `parse_subcommands`,
`parse_pdf_engines`) are pure string functions — fully reusable.
`discover()` and `CapabilityRegistry` (L128) only need an `Engine`,
so they are portable *once* the engine question above is settled:
on Android without an engine they must be fed a static capability
snapshot (or report empty lists) instead of probing a binary that
isn't there. The registry's `OnceLock` + `Mutex` caching is fine on
Android.

### `security.rs` — Portable

`validate_flag` / `validate_argv` (flag allowlist), `validate_input_path`,
`validate_output_path`, `default_output_path` are pure path logic.
Two Android notes:
- `validate_output_path` creates missing parent directories — fine
  on Android app-private storage, but the shell must never pass it a
  `content://` URI (it is a path API; see `db.rs`).
- The flag allowlist forbids `--ocr`, `--allow-network`, `--filter`,
  `--lua-filter`, `--trust-config` (L~100–107). Those forbids stay
  correct on Android; the future mobile OCR path must go through
  Worker A's `ocr` module, not through `--ocr CMD`.

### `db.rs` — Portable with notes (one small API gap)

- **Portable:** `Database::open(path)` (L162) takes an explicit path;
  SQLite via rusqlite `bundled` compiles from source with no system
  SQLite — this is exactly what Android needs (the NDK builds the
  bundled C code). Migrations are plain SQL; `Mutex`-guarded
  connection is thread-safe. FTS5 availability is probed at runtime
  (`fts_available()`, L265) rather than assumed.
- **Gap — content URIs:** every path column stores a filesystem path
  string. Android shares and the Storage Access Framework hand out
  `content://` URIs that are not paths. The core must NOT learn URI
  handling (it is platform API); instead the Android shell copies
  inbound content into app-private files first and stores those
  paths. No core change needed, but the shell contract must be
  written down before the first Android build (see
  `ANDROID_ARCHITECTURE.md` §4).
- **Gap — DB location:** the core never picks its own DB path (good);
  the app crate does (`src-tauri/src/lib.rs` ~L899,
  `app_data_dir()`). Tauri mobile provides `app_data_dir()` on
  Android too, so the same call works — verify on device.
- **Watch for:** `document_snapshots.snapshot_json` stores full
  document content. On a phone that is the same trade-off as desktop,
  but snapshots of large documents cost more on constrained storage;
  the 50-snapshot cap (`documents.rs`) should be revisited for mobile.

### `jobs.rs` — Needs work (consequence of `engine.rs`)

- **Portable parts:** `new_job_id` / `new_id`, `guess_format_from_extension`,
  the `Job` lifecycle states, log tailing (`MAX_JOB_LOG_CHARS`) —
  all pure.
- **Desktop assumptions:** `JobManager::new` spawns a worker thread
  that runs engine subprocesses (`spawn_and_wait` via
  `engine::wait_child`) and kills them on cancel. The queue, the
  persistence of every transition, and the cancel-flag map are all
  reusable; the *execution* step is not, for the same reason as
  `engine.rs`. On Android the manager needs a different executor
  (library call, or "queue for desktop" mode). Cancellation by
  killing a child process has no Android equivalent — cancel must
  become cooperative (flag checked between chunks/steps).
- **Do not port as-is:** the `preview` temp-dir path
  (`render_markdown_text` via `documents.rs`) is now behind
  `temp_work_dir()` (see below) and is fine.

### `markdown.rs` — Portable

Pure string functions: frontmatter parse/render, outline extraction,
heading move, merge/split, `slugify`, FNV-1a `content_hash` (L432).
No I/O, no paths. Reuse unchanged. Note: `content_hash` is a
non-cryptographic hash for change detection — it is NOT a substitute
for the SHA-256 used by the mobile transfer manifest
(`mobile/transfer.rs`).

### `documents.rs` — Portable (one refactor done in Phase 4)

- `read_document` / `write_document` / snapshots are validated
  `std::fs` operations — fine on Android app-private storage.
- **Refactor done 2026-12-06 (Phase 4):** the only desktop-only
  assumption in this module was "a system temp dir always exists"
  (`std::env::temp_dir()` in `render_markdown_text`). It is now
  behind `temp_work_dir()` (L~18–38): tries the system temp dir
  first (desktop behaviour unchanged, same paths), falls back to a
  directory under the current working directory when no system temp
  dir is creatable (Android, where `TMPDIR` is unset and `/tmp`
  does not exist). Covered by `temp_work_dir_creates_usable_dir`.
  `render_markdown_text` itself still needs the engine binary, so on
  Android it is unusable until the engine question is settled — the
  function is portable, its dependency is not.

### `templates.rs` — Portable with notes

`list_engine_templates()` is a static list — reusable. `scaffold_template`
runs `weavon init --template …` (engine subprocess), so it is
unusable on Android until the engine question is settled. No change
needed in this module; the shell must disable template scaffolding
on Android until then.

### `watch.rs` — Portable with notes

The polling scanner (`scan_folder`, two-scan debounce, state JSON)
is std-only filesystem code — it works on Android directories the
app can read. Two notes:
- It only sees real directories, not SAF trees or `content://` URIs.
  On Android, watch folders only make sense for app-private or
  user-granted directories; polling a whole shared-storage tree is
  neither possible nor desirable. The shell should expose watch
  folders only for directories it owns.
- Polling wakes the device; on mobile the scan interval must be much
  longer than on desktop (or manual-only). That is a shell policy
  decision, not a core change.

### `workflows.rs` — Portable with notes

`run_workflow_steps` is sequential step execution over the same
convert/chunk/merge/split/build operations as `jobs.rs` — portable
logic, same engine dependency. The step-params contract (documented
in the module header) is format-stable and can be shared with the
Android shell unchanged.

### `backup.rs` — Portable

`export_backup` / `import_backup` (L46/L125) read/write one JSON
document through `Database` — no platform assumptions. The only
Android note is size: a backup bundle containing snapshots can be
large for a phone; the shell should warn before exporting over a
metered connection (it is a local file write; the transport is the
shell's choice).

## Desktop-only items that must NOT be ported

| Item | Location | Why it stays desktop-only |
|---|---|---|
| NSIS installer template | `src-tauri/tauri.conf.json` L42–44, `src-tauri/installer/weavon-gui.nsi` | Windows installer; Android uses Gradle/APK signing |
| Explorer context menu / Send To | NSIS template (shell integration) | Windows shell; Android equivalent is the share sheet (`mobile/share.rs`) |
| `fileAssociations` (`.md`) | `tauri.conf.json` | Windows/macOS file associations; Android uses intent filters in `AndroidManifest.xml` (generated by `tauri android init`) |
| `WEAVON_GUI_ENGINE_PATH` override | `engine.rs` L78 | Dev-only env var; meaningless on Android |
| Engine sidecar layout (`binaries/…`) | `engine.rs` L91–104, `tauri.conf.json` `bundle.externalBin` | No exec of bundled binaries from an APK |

## Summary table

| Module | Verdict | Main work before Android use |
|---|---|---|
| `models` | Portable | Shell must store local paths, not `content://` URIs |
| `engine` | Needs work | No subprocess on Android; needs library/remote engine or engine-less mode |
| `capabilities` | Portable with notes | Feed a static snapshot when there is no engine to probe |
| `security` | Portable | — |
| `db` | Portable with notes | Shell copies inbound content to app-private files first; verify `app_data_dir()` on device |
| `jobs` | Needs work | Executor + cooperative cancel (consequence of `engine`) |
| `markdown` | Portable | — |
| `documents` | Portable | `temp_work_dir()` refactor done; render still needs the engine |
| `templates` | Portable with notes | Scaffolding disabled until the engine question is settled |
| `watch` | Portable with notes | Only app-owned dirs; long/manual scan interval on mobile |
| `workflows` | Portable with notes | Same engine dependency as `jobs` |
| `backup` | Portable | — |
| `mobile/*` (new, Phase 4) | Portable by construction | Pure types/validation; transport + camera + execution are explicitly pending device verification |

## What this review did NOT do

- No Android SDK was installed and `tauri android init` was NOT run
  (it needs the SDK and would change the tree).
- Nothing here was verified on a real device or emulator — see
  `ANDROID_ARCHITECTURE.md` §5 for the full pending-verification list.
