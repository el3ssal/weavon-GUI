# weavon-GUI

A polished Windows document workspace wrapping the **Weavon** document engine.
Local-first: your files stay on your machine. Convert, read, compare, and prepare
documents for AI/RAG workflows — with a beautiful, document-first interface.

> **Status: Phase 0 (foundation).** The app shell, engine adapter, capability
> registry, SQLite job store, and the first end-to-end conversion slice are being
> built. See `docs/IMPLEMENTATION_PLAN.md` for the roadmap. No release has been
> published.

## Identity

- **Application / window / installer name:** `weavon-GUI`
- **Repository:** `https://github.com/el3ssal/weavon-GUI` (public; do not release
  without the owner's approval)
- **Identifier:** `com.el3ssal.weavon-gui`

## Stack

| Layer | Choice |
|---|---|
| Desktop shell | Tauri **2.13.0** (resolved in `src-tauri/Cargo.lock`; `Cargo.toml` requires `tauri = "2"`, a compatible range, not an exact pin — NOT Tauri 3 alpha) |
| Backend | Rust (stable, edition 2024) |
| Frontend | React 19 + TypeScript + Vite |
| Persistence | SQLite (`rusqlite`) — planned; `src-tauri/src/db.rs` does not exist yet |
| Engine | Weavon **v0.2.0** bundled as a sidecar binary (see `docs/ENGINE_PIN.md`) |

## Engine pin

Weavon **v0.2.0** (released 2026-12-04, `github.com/weavon/weavon`, MIT OR
Apache-2.0).
SHA-256 (official `SHA256SUMS.txt`):

- Windows `weavon-v0.2.0-x86_64-pc-windows-msvc.zip`:
  `8c90513a7afa66f3ac919afbbcf997f1da1b83e3e981dfba6e7bdf9eb86fa1ea`
- Linux `weavon-v0.2.0-x86_64-unknown-linux-gnu.tar.gz`:
  `7d85443c36619bb7328804484096a510e4b1aa67053511a62127d46492289590`

Capabilities are discovered **at runtime** from the bundled binary
(`--version`, `--list-input-formats`, `--list-output-formats`, `doctor`) plus a
verified flag allowlist pinned to v0.2.0. The app never parses `--help` text as
a stable API, and never advertises a feature the installed engine does not
confirm. See `docs/ENGINE_AUDIT.md`.

**Not available in this engine:** built-in OCR (external `--ocr CMD` only;
Phase 3), full LaTeX/TikZ in the embedded PDF engine, a `reader` subcommand.
PDF reading and Arabic PDF shaping are **not advertised** until real tests pass.

## Build — Linux (dev)

Prerequisites (Ubuntu 24.04): Rust via rustup (stable, minimal profile) and the
Tauri 2 Linux set (`libwebkit2gtk-4.1-dev build-essential curl wget file
libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev`).
Low-memory builds: `CARGO_BUILD_JOBS=2`, and keep `CARGO_TARGET_DIR` under
your home directory (never `/tmp` on this VM — it is a small tmpfs).

```bash
npm install
npm run tauri dev        # dev window (needs a display; this VM is headless)
npm run tauri build      # Linux bundle
cargo test               # Rust unit/integration tests (src-tauri)
```

The dev engine binary lives in `src-tauri/binaries/` (vendored Linux binary,
see `src-tauri/binaries/README.md`). The adapter resolves the engine in this
order: `WEAVON_GUI_ENGINE_PATH` env → vendored sidecar for the host triple →
`weavon` on `PATH`.

## Build — Windows (release path)

Windows `.exe`/`.msi` **cannot** be built on a Linux machine (needs MSVC +
WebView2). Windows builds run in GitHub Actions on `windows-latest`
(`.github/workflows/windows.yml`): PR checks + build, artifacts uploaded,
**no automatic releases**. The workflow downloads the pinned Windows zip,
verifies its SHA-256, and bundles it as the app sidecar. See the workflow file
and `docs/IMPLEMENTATION_PLAN.md` for WebView2/installer notes.

## Security

- Engine invoked via argv arrays only — never shell strings, never
  `shell=true`, never string-interpolated commands.
- All paths and options are validated in Rust before execution.
- Least-privilege Tauri capabilities (`src-tauri/capabilities/`).
- Preview HTML is isolated (scripts disabled, no `file://` access).
- No auto-run of Lua filters or untrusted scripts. No telemetry.
- Overwrites require confirmation. No secrets in the repo or logs.

## Project layout

```
weavon-GUI/
  src/                  React + TS frontend (currently the stock template;
                        pages, components, tokens, i18n land in Phase 0)
  src-tauri/
    src/                Rust: lib.rs, main.rs (adapter, capability registry,
                        jobs, db, security land in Phase 0)
    binaries/           vendored Weavon engine binary (dev) + README
    capabilities/       Tauri capability sets (least privilege)
    tauri.conf.json     productName "weavon-GUI"
  docs/                 ENGINE_AUDIT.md, DESIGN_REFERENCES.md,
                        IMPLEMENTATION_PLAN.md, ENGINE_PIN.md
  fixtures/             test documents (incl. Arabic filenames)
  .github/workflows/    windows.yml (windows-latest CI)
```

## License / attribution

See `THIRD_PARTY_NOTICES.md`. The app's own license is **MIT OR Apache-2.0**
(see `LICENSE-MIT` and `LICENSE-APACHE`); the bundled Weavon engine is
MIT OR Apache-2.0 (dual) as well.
