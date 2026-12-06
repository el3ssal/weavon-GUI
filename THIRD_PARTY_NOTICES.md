# THIRD_PARTY_NOTICES.md

Third-party software bundled with, or used to build, weavon-GUI.
This file must be updated whenever a bundled binary or a new major
dependency is added. Keep licenses and attribution here, not in code comments.

## Bundled engine

### Weavon — document conversion engine
- **Version pinned:** 0.2.0 (released 2026-12-04)
- **Source:** https://github.com/weavon/weavon — https://weavon.org/
- **License:** MIT OR Apache-2.0 (dual). The release tarball/zip ships
  `LICENSE-MIT`, `LICENSE-APACHE`, and `THIRD_PARTY_LICENSES.html`.
- **SHA-256 (official SHA256SUMS.txt):**
  - Windows `weavon-v0.2.0-x86_64-pc-windows-msvc.zip`:
    `8c90513a7afa66f3ac919afbbcf997f1da1b83e3e981dfba6e7bdf9eb86fa1ea`
  - Linux `weavon-v0.2.0-x86_64-unknown-linux-gnu.tar.gz`:
    `7d85443c36619bb7328804484096a510e4b1aa67053511a62127d46492289590`
- **Linux binary (fetched at setup, not vendored in git):**
  `scripts/fetch-engine.sh` downloads the tarball above and verifies both
  hashes. Extracted binary SHA-256 (reference value, verified 2026-12-06):
  `291b14363358502e33f893b94fc53e083ef3f440703949670c0befba249f3b8f`
- **Use:** bundled as a sidecar binary; invoked as a subprocess with argv
  arrays. Weavon is a clean-room Rust reimplementation compatible with
  Pandoc 3.13. Note: the upstream clean-room/GPL discussion raised on
  Hacker News at launch is a reputational note only; bundling follows the
  stated MIT/Apache license.
- **Weavon third-party licenses:** see the `third_party/licences/` directory
  in the release archive and `THIRD_PARTY_LICENSES.html` (a copy is bundled
  with the release archive).

## Build / runtime dependencies (actual, as of 2026-12-06)

Versions below are the ranges from `package.json` / `src-tauri/Cargo.toml`.
Exact resolved versions are listed under "Resolved versions" below, read from
`package-lock.json` / `src-tauri/Cargo.lock` (generated 2026-12-06 and committed).

- **Tauri 2.x** — MIT OR Apache-2.0 — https://tauri.app/
- **tauri-plugin-opener 2.x** — MIT OR Apache-2.0 — https://tauri.app/
- **tauri-plugin-dialog 2.x** — MIT OR Apache-2.0 — https://tauri.app/
- **@tauri-apps/api 2.x** — MIT OR Apache-2.0 — https://tauri.app/
- **@tauri-apps/cli 2.x** — MIT OR Apache-2.0 — https://tauri.app/
- **@tauri-apps/plugin-opener 2.x** — MIT OR Apache-2.0 — https://tauri.app/
- **@tauri-apps/plugin-dialog 2.x** — MIT OR Apache-2.0 — https://tauri.app/
- **React / React DOM 19** — MIT — https://react.dev/
- **Vite 8** — MIT — https://vite.dev/
- **@vitejs/plugin-react 6** — MIT — https://vite.dev/
- **TypeScript ~6.0.3** — Apache-2.0 — https://www.typescriptlang.org/
- **@types/react, @types/react-dom 19** — MIT
- **serde / serde_json 1.x** — MIT OR Apache-2.0
- **rusqlite 0.32.x + libsqlite3-sys 0.30.x (bundled SQLite)** — MIT / public
  domain (SQLite). The SQLite job store (Phase 0). `bundled` compiles SQLite
  from source — no system sqlite library is needed on any platform.
- **tempfile 3.x (dev-only, tests)** — MIT OR Apache-2.0
- **regex 1.13.x** — MIT OR Apache-2.0 — regex find/replace tools (Phase 3)
- **keyring 3.6.x** — MIT OR Apache-2.0 — OS credential store for AI provider
  API keys (Phase 3); Windows Credential Manager on Windows, Secret Service
  on Linux, Keychain on macOS. Keys are never written to disk by the app.

## Planned (not yet dependencies)

(none currently — rusqlite/SQLite landed in Phase 0; regex and keyring landed
in Phase 3; see above.)

## Resolved versions (2026-12-06, read from `package-lock.json` / `src-tauri/Cargo.lock`)

- Rust: `tauri` 2.13.0, `tauri-build` 2.8.0, `tauri-plugin-opener` 2.7.3,
  `tauri-plugin-dialog` 2.9.0, `rusqlite` 0.32.1, `libsqlite3-sys` 0.30.1,
  `tempfile` 3.27.0 (dev-only), `regex` 1.13.2, `keyring` 3.6.3,
  `serde` 1.0.229, `serde_json` 1.0.156.
- Frontend: `react` / `react-dom` 19.3.1, `vite` 8.4.1, `typescript` 6.0.3,
  `@tauri-apps/cli` 2.13.0, `@tauri-apps/api` 2.13.0, `@vitejs/plugin-react` 6.3.1,
  `@tauri-apps/plugin-dialog` 2.9.0.

> License report: this file is the license record. A generated report
> (`cargo license` / `cargo-deny`) is not yet wired into CI; adding it is a
> follow-up, not a blocker — the versions above were read from the lockfiles
> on 2026-12-06 and the crate licenses from the registry sources.
