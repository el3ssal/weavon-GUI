# weavon-GUI

A polished Windows document workspace wrapping the **Weavon** document engine.
Local-first: your files stay on your machine. Convert, read, compare, edit, and
prepare documents for AI/RAG workflows — with a beautiful, document-first
interface, in English and Arabic (RTL).

> **Status (2026-12-10): Phases 0–4 implemented, backend-tested, and run
> on real Windows by the owner (2026-12-08).**
> 373 Rust tests and 13 frontend tests pass, i18n parity is 1338 keys
> EN/AR, the frontend builds clean, and Windows CI (fmt + clippy + core
> tests + installers + portable zip) is green on `main`. On 2026-12-08
> the owner installed the CI build on his Windows PC and verified real conversions, OCR and chunk
> jobs succeeding in History, the global hotkey active, Tesseract
> detected (Arabic tessdata not yet installed), and the AI review working
> with a real provider key. **The first public release, v0.1.0, was
> published on 2026-12-11 on GitHub Releases.** It is unsigned, so
> Windows SmartScreen warns on first run — see Install below. The
> repository is public.
> See `docs/IMPLEMENTATION_PLAN.md` and `IMPLEMENTATION_TRACKER.md` for the
> roadmap and the evidence log.

**Website:** https://el3ssal.github.io/weavon-GUI/ (GitHub Pages; source in `site/`)

## Identity

- **Application / window / installer name:** `weavon-GUI`
- **Repository:** `https://github.com/el3ssal/weavon-GUI` (public)
- **Identifier:** `com.el3ssal.weavon-gui`
- **Owner / copyright holder:** Ahmed Ashraf Elassal

## Attribution — read this first

**weavon-GUI is an independent project. It is not the official Weavon
application, it does not own the Weavon engine, and the upstream Weavon
maintainers do not endorse it.**

The document engine is **Weavon** (https://github.com/weavon/weavon,
https://weavon.org/), a clean-room Rust reimplementation compatible with
Pandoc 3.14, licensed **MIT OR Apache-2.0**. weavon-GUI bundles the pinned
Weavon v0.3.0 binary as a sidecar and invokes it as a subprocess; all
upstream copyright notices and license files are preserved (see
`THIRD_PARTY_NOTICES.md`). The application's own license is **MIT OR Apache-2.0**
(see `LICENSE-MIT` and `LICENSE-APACHE`).

## Features (actual state, 2026-12-10)

Implemented and backend-tested against the real engine, and exercised on
the owner's Windows PC on 2026-12-08 (conversions/OCR/chunk in History,
hotkey, real-key AI).

- **Convert Studio** — single-file and batch conversion, presets, overwrite
  confirmation, per-file job status, cancellation, job history. Optional
  text watermark for PDF output (engine `--pdf-watermark`: centered
  diagonal, light gray, fixed style — only the text is configurable;
  Arabic text needs the Arabic font — guided setup in Settings →
  "Arabic font for PDF", warned about in Convert). Optional
  fail-on-warning guard for PDF (`--fail-if-warnings`): any engine
  warning, e.g. missing Arabic glyphs, fails the conversion instead
  of writing a broken PDF.
  Optional PDF page numbers (engine `--pdf-bates`: fixed bottom-right
  stamp; styles `1` / `Page 1` / `صفحة 1` / `001` plus start-at — no
  position or total-pages option exists in the engine; PDF only,
  disabled with a note for other formats).
- **Reader** — render supported formats, outline navigation, reading controls,
  `Ctrl+F` find with highlighting and match navigation. PDFs open through the
  engine's born-digital reader (text layer as Markdown with outline); scanned
  pages are reported by number and can be recognised in place with the local
  Tesseract.
- **Extract** — clean text out of documents, saved HTML pages and PDFs
  (engine `extract`): Markdown, LLM Markdown (pipe tables kept) or JSON with
  outline/diagnostics, `--clean` markup stripping, `--main-content` article
  extraction for HTML, scanned-PDF OCR through the guided local Tesseract,
  copy/save, and the engine's real `build --emit-llms-txt` (`llms.txt` +
  `llms-full.txt` + converted pages into a chosen folder). Local files only —
  extraction never fetches the network.
- **Mail merge** — one template (`{{field}}` placeholders) rendered once
  per data row (CSV/TSV/JSON/YAML/XLSX, with XLSX sheet/range) into many
  documents: filename pattern, output format, strict placeholders,
  local-only layout/CSS. A dry-run preview lists the planned files and
  row errors and writes nothing; generation unlocks only for the
  previewed setup and runs as a background job with a
  rendered/failed report. Sandboxed and offline. (Not the Editor's
  document merge, which joins files into one.)
- **Project build** — open a project folder, review its `weavon.yaml`
  (chapters, targets, profiles, dangerous keys) and grant explicit,
  content-bound trust before any book/profile build; multi-target book
  (PDF/EPUB/DOCX/HTML), profile batch, or plain `--no-config` batch
  without trust. Cache/clean/verbose options, JSON build summary.
- **Compare** — semantic diff with additions/deletions/moves, change
  navigation, block/word summary, and Markdown/text report export.
- **Drag and drop** — drop document files anywhere on the window; they are
  routed to the current page (Convert, Reader, Compare, Editor, Library).
- **Chunk (AI/RAG)** — heading-aware chunking with token estimates and JSONL
  export; chunk-size and overlap controls.
- **Inspect / Lint / Format** — document inspection (format, mode,
  structure counts, metadata keys, extensions, leveled outline),
  linting, formatting, a links & assets inventory with local-file and
  in-document anchor checking (external links are listed unchecked —
  the app makes no network calls), and asset extraction of embedded/
  referenced media into a folder you choose (`--extract-media`).
- **Editor** — Markdown editing with live preview, frontmatter editor,
  outline with heading reorder, autosave and snapshots.
- **Library** — collections, tags, favorites, recent files, templates
  (including the engine's 6 built-in templates).
- **Merge / split** — implemented in the Rust core (the engine has no native
  merge/split subcommand).
- **Workflows** — chainable saved operations (convert → chunk → merge …
  plus diff / lint / format-check / inspect / audit / extract / OCR / AI
  report-and-gate steps; see `docs/WORKFLOWS.md`).
- **Watch folders, backup/restore** — folder monitoring and versioned
  JSON backup bundles.
- **Search** — local full-text search (SQLite FTS5) over the library.
- **OCR** — guided setup + adapter for a locally installed Tesseract
  engine. The Weavon engine has **no built-in OCR** and this app does not
  bundle an OCR binary or send documents to any service: install Tesseract
  once (the OCR page shows the `winget` command and installer link, with
  Arabic + English language data) and it is detected automatically — on
  `PATH` or in the default Windows install folder — with language
  selection from the installed tessdata. Without Tesseract the feature
  reports itself unavailable and shows the setup steps instead of dead
  controls. Verified on the owner's Windows PC on 2026-12-08 (Tesseract
  detected; Arabic tessdata still to install there).
- **Diagrams & charts** — opt-in rendering of Mermaid / Graphviz /
  D2 diagram fences and inline-data chart fences (bar/line/scatter/
  area) to generated SVG in Convert and the Editor preview
  (Markdown-family input, Arabic labels included); unsupported
  blocks warn through structured diagnostics. Charts reading
  external data files beside the document need a separate explicit
  consent, enforced by a fail-closed pre-scan. See
  `docs/DIAGRAMS_CHARTS.md`.
- **Deep citeproc** — a multi-file `.bib` library with a local
  missing/duplicate/unused check, optional `.csl`, and the citations
  lockfile for DOI/arXiv/PMID/ISBN keys: read-only offline lockfile
  mode, and updates that fetch only missing identifiers after a
  consent dialog naming each identifier and its service. See
  `docs/CITEPROC.md`.
- **Regex tools, metadata stripping, sanitization, repo-to-document
  packaging, publishing / print preview** — implemented with documented limits.
- **AI review** — real OpenAI-compatible providers (OpenAI, OpenRouter,
  Groq, Together, or a local Ollama/LM Studio endpoint) with your own API
  key in the OS keyring (never in plaintext), edit preview with explicit
  accept/reject. Text is sent only to the endpoint you configured, only
  when you run an edit; HTTPS is required except for localhost. A
  deterministic local stub remains as a fully offline option. Verified
  against a local mock server and with a real provider key on the
  owner's Windows PC (2026-12-08).
- **Windows integration** — NSIS installer with Explorer context menu,
  Send To shortcut, and `.md` file association; command palette (`Ctrl+K`);
  global show/hide hotkey (default `Ctrl+Alt+W`, configurable in Settings;
  registration conflicts are reported, not hidden); system-tray icon
  (left-click to show/focus, right-click menu in Arabic/English) with
  opt-in close-to-tray and minimize-to-tray (both off by default —
  closing quits normally; tray Quit always exits); single instance
  (a second launch focuses the running window and forwards file
  arguments, e.g. from Explorer "Open with"); opt-in start with
  Windows (default off, state read back from Windows, unavailable in
  portable mode) with an optional start-hidden-in-tray, and a
  notify-only update check for the app and the pinned engine
  (manual, or opt-in once a day; nothing downloads or installs
  automatically — see `docs/AUTOSTART_UPDATES.md`); dark / light / system
  themes; English + Arabic with full RTL. The global hotkey was verified
  active on the owner's Windows PC on 2026-12-08; tray and
  single-instance behaviour still await a dedicated check there. The OS icon is the solid logo mark large inside a
  slate-blue document with a light diagonal band on transparency
  (readable on dark and light taskbars/desktops);
  Windows may keep showing the previous icon from its icon cache until
  it refreshes (e.g. re-pin or sign out/in) — not yet verified on a
  real Windows machine.

**Evaluated and deliberately deferred** (not implemented, not advertised as
working): semantic search (no verified local embedding path), text-to-speech /
translation (no engine available), PDF compression/encryption (no engine flag
and no local tool). See `docs/TTS_TRANSLATION_EVAL.md` and `docs/PDF_EVAL.md`.

**Not available in this engine:** built-in OCR (external `--ocr CMD` only —
this app supplies its own fixed helper command driving your local Tesseract;
CCITT/JBIG2/JPEG-2000 page images are reported unsupported, not faked),
full LaTeX/TikZ in the embedded PDF engine, a `reader` subcommand.
The engine's mail-merge (`merge` subcommand, new in v0.3.0) exists upstream
but is **not exposed in this GUI yet**; the Merge feature above is the
core's own document joining.

## Install — Windows

Download from
[GitHub Releases](https://github.com/el3ssal/weavon-GUI/releases):

1. **Recommended:** the NSIS installer (`.exe`). The MSI (`.msi`) is an
   alternative installer, and there is a portable zip (below) that needs
   no installation.
2. Verify the download: compare its SHA-256 against `SHA256SUMS.txt`
   attached to the release.
3. Run the installer. **v0.1.0 is unsigned**, so Windows SmartScreen
   warns that the publisher is unknown — click *More info* →
   *Run anyway*. That warning is expected for this release; it does not
   by itself mean the file is malicious, which is why the SHA-256 check
   above matters. weavon-GUI uses the SignPath Foundation for code
   signing of future releases — see the Code signing policy below
   (the application is in progress, acceptance is theirs to decide,
   and v0.1.0 itself is unsigned).
4. If WebView2 is missing, the installer downloads it on demand
   (internet required).
5. Launch **weavon-GUI** from the Start menu. The Weavon engine is bundled
   inside the app; nothing else needs installing.

System requirements: Windows 10/11 64-bit, WebView2 (installed on demand),
~100 MB disk. No account, no telemetry, no network use except the optional
WebView2 download and user-configured AI providers.

**Portable (no install):** the release also includes a portable zip
(`weavon-GUI-<version>-portable-windows-x64.zip`) you unzip anywhere and
run; verify it against `SHA256SUMS.txt` the same way. A
`weavon-gui.portable` marker file next to the exe keeps the
database/settings, plugins and WebView2 profile in a `data/` folder
beside it instead of AppData; a read-only folder falls back to AppData
with a visible warning. The WebView2 runtime itself is not bundled and
must already exist on the machine. Full details and limits:
[docs/PORTABLE.md](docs/PORTABLE.md).

## Code signing policy

Free code signing provided by [SignPath.io](https://about.signpath.io/), certificate by [SignPath Foundation](https://signpath.org/).

Only release artifacts built automatically by GitHub Actions from tagged commits of this public repository are submitted for signing. Locally built binaries are never signed. Every signing request is manually approved before release.

**Team roles**
- Authors (committers): Ahmed Ashraf Elassal — https://github.com/el3ssal
- Reviewers: Ahmed Ashraf Elassal (all external contributions are reviewed by the maintainer before merging)
- Approvers: Ahmed Ashraf Elassal (sole approver for signing requests)

All team members use multi-factor authentication for both GitHub and SignPath access.

**Bundled components:** the installer includes the unmodified, unsigned [Weavon](https://github.com/weavon/weavon) engine binary (MIT OR Apache-2.0), pinned and SHA-256-verified in CI. It is an upstream open-source component and is not signed under this project's subscription. The Microsoft Edge WebView2 runtime is not bundled; the installer downloads it from Microsoft on demand if missing.

**Privacy policy:** This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it. Optional AI features send only the text the user submits, to the endpoint the user configured, using the user's own API key. The optional OCR feature uses a locally installed Tesseract and sends nothing anywhere.

**Verifying downloads:** signed releases show publisher "SignPath Foundation". SHA-256 checksums are published with every release in `SHA256SUMS.txt`.

## Stack

| Layer | Choice |
|---|---|
| Desktop shell | Tauri **2.13.0** (resolved in `src-tauri/Cargo.lock`; `Cargo.toml` requires `tauri = "2"`, a compatible range, not an exact pin — NOT Tauri 3 alpha) |
| Backend | Rust (stable 1.100.1, edition 2024); shared core crate `weavon_gui_core` + Tauri app crate (112 commands) |
| Frontend | React 19 + TypeScript + Vite (19 pages, i18n en/ar) |
| Persistence | SQLite (`rusqlite` 0.32.1, bundled) — migrations v1–v3, FTS5 |
| Engine | Weavon **v0.3.0** bundled as a sidecar binary (see `docs/ENGINE_PIN.md`) |

## Engine pin

Weavon **v0.3.0** (`github.com/weavon/weavon`, MIT OR
Apache-2.0).
SHA-256 (official `SHA256SUMS.txt`):

- Windows `weavon-v0.3.0-x86_64-pc-windows-msvc.zip`:
  `489b347f1c4f491e0e9ed57233ed7da7e370b9ecca9f497ec75b83f7fedd6361`
- Linux `weavon-v0.3.0-x86_64-unknown-linux-gnu.tar.gz`:
  `ffe74a7d08e9ecf68b7690189ff8c11e1626b6caf279608a3a511109e9991712`

Capabilities are discovered **at runtime** from the bundled binary
(`--version`, `--list-input-formats`, `--list-output-formats`, `doctor`) plus a
verified flag allowlist pinned to v0.3.0. The app never parses `--help` text as
a stable API, and never advertises a feature the installed engine does not
confirm. See `docs/ENGINE_AUDIT.md`.

## Build — Windows (release path)

Windows `.exe`/`.msi` **cannot** be built on a Linux machine (needs MSVC +
WebView2). Windows builds run in GitHub Actions on `windows-latest`
(`.github/workflows/windows.yml`): PR checks + build, artifacts uploaded,
**no automatic releases**. The workflow downloads the pinned Windows zip,
verifies its SHA-256 (build fails on mismatch), and bundles it as the app
sidecar. Runs #2/#3/#4 all succeeded (11–12 min each). See the workflow file
and `docs/IMPLEMENTATION_PLAN.md` for WebView2/installer notes.

## Build / test — Linux (dev)

The Linux VM is a headless dev environment. The shared Rust core and the
frontend build and test here; **the Linux desktop app cannot be built here**
(Tauri needs `libwebkit2gtk`, which cannot install on this image — Linux GUI
builds are deferred; Windows via CI is the release path).

```bash
npm ci                  # frontend dependencies (exact, from package-lock.json)
npm run build           # tsc + vite build (also decodes icons via prebuild)
npm run tauri dev       # dev window (needs a display; this VM is headless)
CARGO_BUILD_JOBS=1 cargo test -p weavon_gui_core --locked \
  --manifest-path src-tauri/Cargo.toml -- --test-threads=1
cargo clippy -p weavon_gui_core --locked --all-targets \
  --manifest-path src-tauri/Cargo.toml
cargo fmt --all --check --manifest-path src-tauri/Cargo.toml
```

The dev engine binary lives in `src-tauri/binaries/` (fetched at setup, not
vendored in git — see `src-tauri/binaries/README.md` and
`scripts/fetch-engine.sh`, which verifies both SHA-256 hashes). The adapter
resolves the engine in this order: `WEAVON_GUI_ENGINE_PATH` env → sidecar for
the host triple → `weavon` on `PATH`.

## Security

- Engine invoked via argv arrays only — never shell strings, never
  `shell=true`, never string-interpolated commands.
- One spawn gate (`Engine::command`): every invocation is validated
  against the v0.3.0 flag allowlist (94 long + 7 short flags; 5 forbidden,
  including `--allow-network`; `--ocr` and `--trust-config` are the two
  shape-locked exceptions — `--ocr` extract category only, backend-built
  fixed command naming this app's own helper mode + the detected
  Tesseract, never UI input; `--trust-config` build category only, built
  solely from a recorded trust grant bound to the config's exact
  SHA-256), hardened per command
  category (`--compat=native` everywhere it is accepted; `--no-config`,
  `--offline` and `--diagnostics=json` on convert/build; lint gets
  `--no-config` + diagnostics — the matrix was verified live against the
  pinned binary, see `docs/ENGINE_PIN.md`), and run with an explicit
  working directory (the input document's folder, so relative resources
  resolve). Paths reaching the engine are absolute.
- Engine network access is off by default (`--offline`); the Settings
  toggle "Allow the engine to use the network" only drops `--offline`
  for convert/build. `--allow-network` is never passed.
- All paths and options are validated in Rust before execution.
- Least-privilege Tauri capabilities (`src-tauri/capabilities/`).
- Preview HTML is isolated (scripts disabled, no `file://` access).
- No auto-run of Lua filters or untrusted scripts. No telemetry.
- Overwrites require confirmation. API keys live in the OS keyring, never in
  plaintext settings or the database. No secrets in the repo or logs.
- Report vulnerabilities privately — see `SECURITY.md`.

## Project layout

```
weavon-GUI/
  src/                  React + TS frontend: 19 pages, components,
                        design tokens, i18n (en/ar)
  src-tauri/
    core/               weavon_gui_core: adapter, capabilities, jobs, db,
                        documents, editor, templates, workflows, OCR, AI,
                        search, mobile/* (Android-ready shared core)
    src/                Tauri app crate: lib.rs (112 commands), main.rs
    binaries/           Weavon engine binary (fetched at setup) + README
    capabilities/       Tauri capability sets (least privilege)
    installer/          custom NSIS template (context menu + Send To)
    tauri.conf.json     productName "weavon-GUI"
  docs/                 ENGINE_AUDIT.md, DESIGN_REFERENCES.md,
                        IMPLEMENTATION_PLAN.md, ENGINE_PIN.md, …
  fixtures/             test documents (incl. Arabic filenames)
  .github/workflows/    windows.yml (windows-latest CI)
```

## Documentation

- `docs/IMPLEMENTATION_PLAN.md` — architecture and phased plan
- `docs/ENGINE_AUDIT.md` — verified engine capabilities (v0.3.0)
- `docs/DESIGN_REFERENCES.md` — design direction and tokens
- `docs/ANDROID_READINESS.md`, `docs/ANDROID_ARCHITECTURE.md` — Android plans
- `docs/LICENSE_RECOMMENDATION.md` — license decision record (MIT OR Apache-2.0)
- `docs/BRANCH_PROTECTION.md`, `docs/OWNER_ONLY_SETTINGS.md` — settings the
  owner must enable in GitHub
- `IMPLEMENTATION_TRACKER.md` — evidence log (in the owner's workspace;
  mirrored here as development continues)
- `CHANGELOG.md`, `ROADMAP.md`, `CONTRIBUTING.md`, `SECURITY.md`, `SUPPORT.md`

## License / attribution

See `THIRD_PARTY_NOTICES.md`. The app's own license is **MIT OR Apache-2.0**
(see `LICENSE-MIT` and `LICENSE-APACHE`); the bundled Weavon engine is
MIT OR Apache-2.0 (dual) as well.
