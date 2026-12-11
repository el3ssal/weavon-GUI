# Android architecture (spike)

> **Historical record.** This document describes the state at its date
> (see header); numbers and status in it are as of then and are not kept
> current. For the present state see `README.md`, `ROADMAP.md`, and
> `docs/ENGINE_PIN.md`.


**Date:** 2026-12-06 | **Status:** spike — design + steps, nothing
built yet. No Android SDK was installed, `tauri android init` was
NOT run, and no `gen/android` directory exists.

## 1. Target architecture

```
┌──────────────────────────────────────────────────────────────────┐
│ Android app (Tauri 2 mobile shell)                               │
│  React + TypeScript frontend — same src/ as desktop,             │
│  mobile layout / touch targets added later (frontend work,       │
│  out of scope for this spike)                                    │
├──────────────────────────────────────────────────────────────────┤
│ Tauri commands (typed, validated) — the ONLY bridge              │
│  mobile commands call into weavon_gui_core::mobile::*            │
├──────────────────────────────────────────────────────────────────┤
│ Shared Rust core (weavon_gui_core — this repo)                   │
│  mobile::share      share-in → library import                    │
│  mobile::transfer   pairing token / manifest / chunks / QR       │
│  mobile::scan       scan sessions + pipeline state machine       │
│  mobile::plugins    permission model + prototype host            │
│  mobile::reader     reading sessions + export requests           │
│  + the portable desktop modules (models, markdown, db,           │
│    security, capabilities, backup, watch, workflows)            │
├──────────────────────────────────────────────────────────────────┤
│ Platform services (Kotlin side, MainActivity / plugins)          │
│  share intent receiver · camera (CameraX) · SAF / MediaStore    │
│  local HTTP server (transfer transport) · WebView (Tauri)        │
├──────────────────────────────────────────────────────────────────┤
│ Engine — OPEN QUESTION (see §3)                                  │
│  The desktop engine is a subprocess; Android cannot run it.      │
│  Until settled, the Android app is engine-less for conversion.   │
└──────────────────────────────────────────────────────────────────┘
```

The point of the shared core is that the Android app is the *same
Rust* as the desktop app, not a port. The Kotlin side stays thin:
it translates Android APIs (intents, camera, SAF, sockets) into the
core's pure types and back.

## 2. What the Android app contains (per FEATURES_CATALOG.md §L)

| Catalog feature | Core support (this phase) | Shell work still needed |
|---|---|---|
| Android share sheet | `mobile::share` — payload types, MIME→format map, validation, library-import requests | `MainActivity` intent filter + receiver; copy `content://` bytes into app-private storage, then import |
| Camera scanner | `mobile::scan` — session types, pipeline state machine, `OcrEngine` trait + stub | CameraX capture; feed `ScanImage` metadata in; wire Worker A's `ocr` module into `ScanSession::run_ocr` (see §6) |
| Read | `mobile::reader` — reading sessions (JSON), export requests vs engine output formats | Reader UI; on-device rendering is PENDING-DEVICE-VERIFICATION |
| Convert | `mobile::reader::validate_export` + `capabilities` parsers | Blocked on the engine question (§3) |
| Send / export (local Wi-Fi QR transfer) | `mobile::transfer` — pairing token, manifest + SHA-256 verification, chunk plan + resume, QR payload encode/decode | The actual transport: local HTTP server + mDNS/QR display (PENDING-DEVICE-VERIFICATION) |
| Plugin system | `mobile::plugins` — permission model, manifest validation, policy store, prototype host | No dynamic code loading in this round (explicit boundary, see `docs/PLUGIN_SECURITY.md`) |
| Home widget | None in core (correct: widgets are Android UI) | Later; needs a Kotlin widget provider, out of scope |

## 3. The engine question (the one open decision)

The desktop runs the Weavon v0.2.0 binary as a subprocess
(`core/src/engine.rs`). On Android that is not available:

- An APK cannot exec a bundled native binary as a sidecar.
- The `weavon-*` library crates exist on crates.io (v0.2.0, see
  `docs/ENGINE_AUDIT.md` §2) but are 1 day old at audit time and
  their API is unverified by us.
- `weavon server` / MCP / LSP need a running process too.

Options, in order of preference:

1. **Library binding** — depend on the `weavon-*` crates directly
   from the core (behind a feature flag), so conversion runs
   in-process on Android and desktop alike. Requires an API audit
   of the crates first; do not start this until the desktop has a
   reason to move off the subprocess adapter.
2. **Engine-less Android v1** — the Android app does share-in, read,
   scan, organize and send/export; conversion is disabled with a
   clear message ("conversion needs the desktop app") or queued for
   the desktop via the Wi-Fi transfer. This is the honest fallback
   and needs no upstream work.
3. **Remote engine** — the phone talks to the desktop over the
   local Wi-Fi transfer channel. Most moving parts; only if (1) and
   (2) are both rejected.

**Decision needed from Ahmed / coordinator before any Android
build work:** (1), (2), or (3). This spike does not choose.

## 4. Shell contracts the core assumes

These are the Android shell's obligations; the core does not (and
must not) implement them:

1. **Content URIs are resolved by the shell.** Every core path API
   takes filesystem paths. The shell copies `content://` content
   into app-private storage and passes local paths to the core.
2. **The DB lives under `app_data_dir()`.** Same call as desktop
   (`src-tauri/src/lib.rs` ~L899); verify it resolves on device.
3. **Capability lists come from discovery.** Share/export validation
   takes `Capabilities.input_formats` / `output_formats` as input;
   an empty list is an error, never a wildcard. On an engine-less
   Android build the shell must supply a static snapshot or disable
   those flows — it must not pass an empty list and hope.
4. **Temp dirs go through `core::documents::temp_work_dir`.** Do not
   call `std::env::temp_dir()` directly from new code.
5. **No secrets in the app.** Pairing tokens are short-lived and
   single-use; the transfer transport must still run over TLS (or
   an equivalent authenticated channel) before it is used with
   untrusted networks.

## 5. `tauri android init` — exact steps (NOT run)

Prerequisites (verified against current Tauri 2 community docs,
December 2026 — re-check versions at run time, they move):

- Rust stable via rustup + the four Android targets:
  `rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android`
- JDK 17 (the Android Gradle Plugin needs 17; newer JDKs can break it).
- Android SDK: platform-tools, one platform (API 34 or newer;
  current Tauri templates target API 36), matching build-tools,
  NDK r27 (LTS) side-by-side. Set `JAVA_HOME`, `ANDROID_HOME`,
  `NDK_HOME` (pointing at the *versioned* NDK folder) permanently.
- A physical device or emulator with USB debugging.

Steps, from the repo root, once the toolchain in
`docs/ANDROID_SETUP.md` is installed:

```sh
cd weavon-GUI
npm run tauri -- android init
```

This generates `src-tauri/gen/android/` (a Gradle project) from
`tauri.conf.json`. Commit `gen/android` (build outputs inside it
are gitignored by the template). Do NOT re-run init afterwards —
it would reset local edits (notably `MainActivity.kt`).

Then:

```sh
npm run tauri -- android dev      # run on a connected device / emulator
npm run tauri -- android build --apk --target aarch64   # debug APK, one ABI
```

**Do not add Android-specific keys to `tauri.conf.json` by hand**
unless verified inert for the Windows build. The `android` section
of the config is written by `tauri android init` itself; hand-editing
it before init risks breaking the Windows CI build for no benefit.

## 6. Wiring point for Worker A's OCR module

`mobile::scan` defines a local `OcrEngine` trait and a
`StubOcrEngine` for tests. It deliberately does NOT depend on
Worker A's `core/src/ocr.rs` (built in parallel). The coordinator
should connect them at exactly one place:

- Implement `mobile::scan::OcrEngine` for Worker A's OCR adapter
  (or a thin wrapper around it) and pass it to
  `ScanSession::run_ocr(&mut self, engine: &dyn OcrEngine)`.
- The session's `ocr_job_id` field (`ScanSession::link_ocr_job`)
  is the linkage for the case where OCR runs as a background job.
- Nothing in `mobile/scan.rs` needs to change for this wiring.

## 7. Verified vs pending

| Item | Status |
|---|---|
| Core modules compile and pass tests on Linux (`cargo test -p weavon_gui_core`) | Verified (see report: 36 mobile unit + 4 integration tests) |
| SHA-256 implementation vs known vectors | Verified (empty / `abc` / 56-byte vectors) |
| QR payload encode/decode round-trip | Verified (unit tests) |
| Plugin allow/deny incl. explicit-deny-wins | Verified (unit + integration tests) |
| Scan state machine transitions | Verified (unit tests) |
| Tauri Android prerequisites / versions | Checked against Dec 2026 community docs (see §5); re-check at run time |
| `tauri android init` output for this repo | Pending — needs the SDK, not run |
| Engine on Android (library vs engine-less vs remote) | Pending — decision needed (§3) |
| Camera capture on a real device | Pending — PENDING-DEVICE-VERIFICATION |
| Wi-Fi transfer transport (sockets/HTTP/TLS) | Pending — PENDING-DEVICE-VERIFICATION |
| On-device rendering | Pending — PENDING-DEVICE-VERIFICATION |
| `app_data_dir()` on Android | Pending — verify on device |
| Windows build unaffected by Phase 4 | Verified in the sense that Phase 4 adds no Windows-affecting files: no `tauri.conf.json` change, no workflow change, no frontend change. Full Windows CI proof awaits the next CI run after merge. |
