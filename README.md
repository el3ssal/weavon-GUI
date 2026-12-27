# weavon-GUI

[![CI](https://github.com/el3ssal/weavon-GUI/actions/workflows/windows.yml/badge.svg)](https://github.com/el3ssal/weavon-GUI/actions) [![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](LICENSE-MIT) [![Latest release](https://img.shields.io/github/v/release/el3ssal/weavon-GUI)](https://github.com/el3ssal/weavon-GUI/releases)

![weavon-GUI home screen](docs/assets/shots/home-en-dark.svg)

A polished Windows document workspace wrapping the **Weavon** document engine.
Local-first: your files stay on your machine. Convert, read, compare, edit, and
prepare documents for AI/RAG workflows — with a beautiful, document-first
interface, in English and Arabic (RTL).

> **Status (2026-12-28): Phases 0–4 implemented, backend-tested, and run
> on real Windows by the owner (2026-12-08).**
> 392 Rust tests and 22 frontend tests pass, i18n parity is 1361 keys
> EN/AR, the frontend builds clean, and Windows CI (fmt + clippy + core
> tests + installers + portable zip) is green on `main`. On 2026-12-08
> the owner installed the CI build on his Windows PC and verified real conversions, OCR and chunk
> jobs succeeding in History, the global hotkey active, Tesseract
> detected (Arabic tessdata not yet installed), and the AI review working
> with a real provider key. **The first public release, v0.1.0, was
> published on 2026-12-11 on GitHub Releases, followed the same day
> by v0.1.1 with security and data-loss fixes from a full audit, and
> v0.2.0 on 2026-12-17 with the bundled engine upgraded to Weavon
> v0.3.1 (Arabic PDFs render without a font pack, new PDF footnote
> and image-budget options), v0.2.1 on 2026-12-27 with the
> bundled engine upgraded to Weavon v0.3.2, and v0.2.2 on
> 2026-12-28 with the bundled engine upgraded to Weavon v0.3.3.**
> It is unsigned, so
> Windows SmartScreen warns on first run — see Install below. The
> repository is public.
> See `ROADMAP.md` for the plan and current state.

**Website:** https://el3ssal.github.io/weavon-GUI/ (GitHub Pages; source in `docs/`)

## Identity

- **Application / window / installer name:** `weavon-GUI`
- **Repository:** `https://github.com/el3ssal/weavon-GUI` (public)
- **Identifier:** `com.el3ssal.weavon-gui`
- **Owner / copyright holder:** Ahmed Ashraf Elassal

## Attribution — read this first

**weavon-GUI is an independent project. It is not the official Weavon
application, it does not own the Weavon engine, and the upstream Weavon
maintainers do not endorse it.**

The document engine is **Weavon**, a clean-room Rust reimplementation compatible with
Pandoc 3.14, licensed **MIT OR Apache-2.0**. weavon-GUI bundles the pinned
Weavon v0.3.3 binary as a sidecar and invokes it as a subprocess; all
upstream copyright notices and license files are preserved (see
`THIRD_PARTY_NOTICES.md`). The application's own license is **MIT OR Apache-2.0**
(see `LICENSE-MIT` and `LICENSE-APACHE`).

## Features (actual state, 2026-12-11)

Implemented and backend-tested against the real engine. The core set was
exercised on the owner's Windows PC on 2026-12-08 (conversions/OCR/chunk
in History, hotkey, real-key AI); features added 2026-12-10 (Extract,
Mail merge, Project build, Live, Workflows, Deep citeproc, Diagrams &
charts, autostart/update check) are backend/CI-tested and still await a
full Windows GUI verification pass.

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
- **Live** — watch a document and re-convert on every change (the
  document plus anything the conversion read), and preview
  HTML/PDF/slides through a loopback-only local server with
  reload-on-change; slides load reveal.js from unpkg only after an
  explicit per-start acknowledgement (see Network use below and
  `documentation/LIVE_WATCH_PREVIEW.md`).
- **Project build** — open a project folder, review its `weavon.yaml`
  (chapters, targets, profiles, dangerous keys) and grant explicit,
  content-bound trust before any book/profile build; multi-target book
  (PDF/EPUB/DOCX/HTML), profile batch, or plain `--no-config` batch
  without trust. Cache/clean/verbose options, JSON build summary.
- **Compare** — semantic diff with additions/deletions/moves, change
  navigation, block/word summary, and Markdown/text report export.
- **Drag and drop** — drop document files anywhere on the window; they are
  routed to the current page (Convert, Extract, Mail merge, Reader,
  Compare, Editor, Library).
- **Chunk (AI/RAG)** — heading-aware chunking with token estimates and JSONL
  export; chunk-size and overlap controls.
- **Inspect / Lint / Format** — document inspection (format, mode,
  structure counts, metadata keys, extensions, leveled outline),
  linting, formatting, a links & assets inventory with local-file and
  in-document anchor checking (external links are listed unchecked —
  Inspect itself makes no network calls), and asset extraction of embedded/
  referenced media into a folder you choose (`--extract-media`).
- **Editor** — Markdown editing with live preview, frontmatter editor,
  outline with heading reorder, autosave and snapshots.
- **Library** — collections, tags, favorites, recent files, templates
  (including the engine's 6 built-in templates).
- **Merge / split** — implemented in the Rust core (the engine has no native
  merge/split subcommand).
- **Workflows** — chainable saved operations (convert → chunk → merge …
  plus diff / lint / format-check / inspect / audit / extract / OCR / AI
  report-and-gate steps; see `documentation/WORKFLOWS.md`).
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
  `documentation/DIAGRAMS_CHARTS.md`.
- **Deep citeproc** — a multi-file `.bib` library with a local
  missing/duplicate/unused check, optional `.csl`, and the citations
  lockfile for DOI/arXiv/PMID/ISBN keys: read-only offline lockfile
  mode, and updates that fetch only missing identifiers after a
  consent dialog naming each identifier and its service. See
  `documentation/CITEPROC.md`.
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
  automatically — see `documentation/AUTOSTART_UPDATES.md`); dark / light / system / AMOLED (pure black)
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
and no local tool).

**Not available in this engine:** built-in OCR (external `--ocr CMD` only —
this app supplies its own fixed helper command driving your local Tesseract;
CCITT/JBIG2/JPEG-2000 page images are reported unsupported, not faked),
full LaTeX/TikZ in the embedded PDF engine, a `reader` subcommand.
The engine's mail-merge (`merge` subcommand, new in v0.3.0) **is** exposed
in this GUI as the Mail merge page above; the Editor's Merge / split
feature is separate — the core's own document joining.

## Install — Windows

Download from
[GitHub Releases](https://github.com/el3ssal/weavon-GUI/releases):

1. **Recommended:** the NSIS installer (`.exe`). The MSI (`.msi`) is an
   alternative installer, and there is a portable zip (below) that needs
   no installation.
2. Verify the download: compare its SHA-256 against `SHA256SUMS.txt`
   attached to the release.
3. Run the installer. **v0.2.2 is unsigned**, so Windows SmartScreen
   warns that the publisher is unknown — click *More info* →
   *Run anyway*. That warning is expected for this release; it does not
   by itself mean the file is malicious, which is why the SHA-256 check
   above matters. weavon-GUI applied to the SignPath Foundation for
   free code signing and was not accepted yet because the project does
   not have enough public visibility; it may reapply later. Until then
   releases are unsigned — verify downloads against `SHA256SUMS.txt`.
   See the Code signing policy below.
4. If WebView2 is missing, the installer downloads it on demand
   (internet required).
5. Launch **weavon-GUI** from the Start menu. The Weavon engine is bundled
   inside the app; nothing else needs installing.

System requirements: Windows 10/11 64-bit, WebView2 (installed on demand),
~100 MB disk. No account and no telemetry. Network use is off by default;
every path below requires an explicit user action or opt-in — see
Network use.

**Portable (no install):** the release also includes a portable zip
(`weavon-GUI-<version>-portable-windows-x64.zip`) you unzip anywhere and
run; verify it against `SHA256SUMS.txt` the same way. A
`weavon-gui.portable` marker file next to the exe keeps the
database/settings, plugins and WebView2 profile in a `data/` folder
beside it instead of AppData; a read-only folder falls back to AppData
with a visible warning. The WebView2 runtime itself is not bundled and
must already exist on the machine. Full details and limits:
[documentation/PORTABLE.md](documentation/PORTABLE.md).

### Upgrade

Download the new release and run its installer over the existing
installation (verify `SHA256SUMS.txt` first, as above); there is no
in-app auto-update — the update check only notifies. Your data
(settings, library, jobs, presets — the SQLite database under
`%APPDATA%\com.el3ssal.weavon-gui\`) is kept across upgrades. Portable
users: unzip the new portable zip and copy the old `data/` folder into
it (or point the new copy at the same folder).

### Uninstall and data removal

Uninstall from Windows Settings → Apps (or `uninstall.exe` in the install
folder). The NSIS uninstaller removes the program files, the Explorer
context-menu entries, the Send To shortcut, the `.md` file association,
and the Start-menu/desktop shortcuts. It does **not** remove your data
by default: the database/settings under
`%APPDATA%\com.el3ssal.weavon-gui\`, the WebView2 profile under
`%LOCALAPPDATA%\com.el3ssal.weavon-gui\`, and any AI API keys in the
Windows Credential Manager survive, so a reinstall picks up where you
left off. To remove everything: tick *Delete app data* in the
uninstaller (or pass `/DELETEAPPDATA`), then delete any leftover
`%APPDATA%\com.el3ssal.weavon-gui\` and
`%LOCALAPPDATA%\com.el3ssal.weavon-gui\` folders and the weavon-GUI
entries in Credential Manager. If you enabled *Start with Windows*,
turn it off in Settings → Startup & updates before uninstalling (or
remove the entry in Task Manager → Startup). Portable copies keep
everything in their `data/` folder — delete the folder to remove it
all (API keys in Credential Manager excepted, as above).

## Network use

Local-first means no network by default. The complete list of paths
that can reach the network, each behind an explicit user action or
opt-in:

| Path | When | Destination |
|---|---|---|
| AI review | Only when you run an edit | The OpenAI-compatible endpoint you configured (your key, from the OS keyring) |
| Update check | Manual button, or opt-in at most once a day (default off); notify-only | GitHub releases API (this repo + upstream Weavon) |
| Citation lookup | Only after a consent dialog naming each identifier | Crossref / arXiv / NCBI / OpenLibrary |
| Arabic font download | Only after explicit consent in Settings (offline folder alternative exists) | Commit-pinned `raw.githubusercontent.com/google/fonts` (SHA-256 verified) |
| Slides preview (Live) | Only after a per-start acknowledgement | reveal.js from unpkg, in your browser |
| Engine network toggle | Settings toggle, default off; drops the engine's `--offline` for convert/build only | Whatever the document's remote resources point at |
| WebView2 download | Installer, only if the runtime is missing | Microsoft |
| Tesseract installer link | Only if you click it on the OCR page | GitHub (UB-Mannheim/tesseract wiki) |

Everything else — conversion, OCR, chunking, search, inspection — runs
locally. There is no telemetry and no account.

## Code signing policy

weavon-GUI is **not code-signed yet**. It applied to the SignPath Foundation for free code signing and was not accepted at this time because the project does not yet have enough public visibility; it may reapply as the project grows. Until a release is signed, verify every download against the `SHA256SUMS.txt` published with it.

If signing is granted later, only release artifacts built automatically by GitHub Actions from tagged commits of this public repository will be submitted for signing; locally built binaries will never be signed, and every signing request will be manually approved before release.

**Team roles**
- Authors (committers): Ahmed Ashraf Elassal — https://github.com/el3ssal
- Reviewers: Ahmed Ashraf Elassal (all external contributions are reviewed by the maintainer before merging)
- Approvers: Ahmed Ashraf Elassal (sole approver for signing requests)

All team members use multi-factor authentication for GitHub access.

**Bundled components:** the installer includes the unmodified, unsigned Weavon engine binary (MIT OR Apache-2.0), pinned and SHA-256-verified in CI. It is an upstream open-source component and is not signed under this project's subscription. The Microsoft Edge WebView2 runtime is not bundled; the installer downloads it from Microsoft on demand if missing.

**Privacy policy:** This program will not transfer any information to other networked systems unless specifically requested by the user or the person installing or operating it. Optional AI features send only the text the user submits, to the endpoint the user configured, using the user's own API key. The optional OCR feature uses a locally installed Tesseract and sends nothing anywhere.

**Verifying downloads:** releases are currently unsigned, so verify the SHA-256 checksum against `SHA256SUMS.txt` published with every release.

## Stack

| Layer | Choice |
|---|---|
| Desktop shell | Tauri **2.13.0** (resolved in `src-tauri/Cargo.lock`; `Cargo.toml` requires `tauri = "2"`, a compatible range, not an exact pin — NOT Tauri 3 alpha) |
| Backend | Rust (stable 1.100.1, edition 2024); shared core crate `weavon_gui_core` + Tauri app crate (129 commands) |
| Frontend | React 19 + TypeScript + Vite (20 pages, i18n en/ar) |
| Persistence | SQLite (`rusqlite` 0.43.0, bundled) — migrations v1–v3, FTS5 |
| Engine | Weavon **v0.3.3** bundled as a sidecar binary (see `documentation/ENGINE_PIN.md`) |

## Engine pin

Weavon **v0.3.3** (MIT OR Apache-2.0), downloaded from the upstream
project's official releases and verified against its published SHA-256
checksums before bundling.
SHA-256 (official `SHA256SUMS.txt`):

- Windows `weavon-v0.3.3-x86_64-pc-windows-msvc.zip`:
  `a163fe0473328bc8daeb3ae5b842a02f57607dd4573114a800489c69932d10b4`
- Linux `weavon-v0.3.3-x86_64-unknown-linux-gnu.tar.gz`:
  `01a6ea8d04415f6fe43eb0be061e0eb9e5640bfcd48a2b72b67d6ec1a7a7764a`

Capabilities are discovered **at runtime** from the bundled binary
(`--version`, `--list-input-formats`, `--list-output-formats`, `doctor`) plus a
verified flag allowlist pinned to v0.3.3. The app never parses `--help` text as
a stable API, and never advertises a feature the installed engine does not
confirm. See `documentation/ENGINE_AUDIT.md`.

## Build — Windows (release path)

Windows `.exe`/`.msi` **cannot** be built on a Linux machine (needs MSVC +
WebView2). Windows builds run in GitHub Actions on `windows-latest`
(`.github/workflows/windows.yml`): PR checks + build, artifacts uploaded,
**no automatic releases**. The workflow downloads the pinned Windows zip,
verifies its SHA-256 (build fails on mismatch), and bundles it as the app
sidecar. See the workflow file for WebView2/installer notes.

## Build / test — Linux (dev)

The Linux VM is a headless dev environment. The shared Rust core and the
frontend build and test here; **the Linux desktop app cannot be built here**
(Tauri needs `libwebkit2gtk`, which cannot install on this image — Linux GUI
builds are deferred; Windows via CI is the release path).

```bash
npm ci                  # frontend dependencies (exact, from package-lock.json)
npm run build           # contract check + frontend tests + tsc + vite build (prebuild decodes icons)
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
resolves the engine in this order: `WEAVON_GUI_ENGINE_PATH` env →
`weavon.exe`/`weavon` next to the app executable (the installed/portable
sidecar name) → sidecar for the host triple (next to the exe, in
`resources/binaries/`, or in a dev checkout's `src-tauri/binaries/`) →
`weavon` on `PATH`.

## Security

- Engine invoked via argv arrays only — never shell strings, never
  `shell=true`, never string-interpolated commands.
- One spawn gate (`Engine::command`): every invocation is validated
  against the v0.3.2 flag allowlist (98 long + 7 short flags; 5 forbidden,
  including `--allow-network`; `--ocr` is the one
  shape-locked exception — extract category only, backend-built
  fixed command naming this app's own helper mode + the detected
  Tesseract, never UI input; project-build trust is carried by
  `--config=<absolute path>` built solely from a recorded trust grant
  bound to the config's exact
  SHA-256), hardened per command
  category (`--compat=native` everywhere it is accepted; `--no-config`,
  `--offline` and `--diagnostics=json` on convert/build; lint gets
  `--no-config` + diagnostics — the matrix was verified live against the
  pinned binary, see `documentation/ENGINE_PIN.md`), and run with an explicit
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
  src/                  React + TS frontend: 20 pages, components,
                        design tokens, i18n (en/ar)
  src-tauri/
    core/               weavon_gui_core: adapter, capabilities, jobs, db,
                        documents, editor, templates, workflows, OCR, AI,
                        search, mobile/* (Android-ready shared core)
    src/                Tauri app crate: lib.rs (129 commands), main.rs
    binaries/           Weavon engine binary (fetched at setup) + README
    capabilities/       Tauri capability sets (least privilege)
    installer/          custom NSIS template (context menu + Send To)
    tauri.conf.json     productName "weavon-GUI"
  docs/                 website (GitHub Pages, EN + AR)
  documentation/        ENGINE_AUDIT.md, DESIGN_REFERENCES.md,
                        ENGINE_PIN.md, PORTABLE.md, …
  fixtures/             test documents (incl. Arabic filenames)
  .github/workflows/    windows.yml (windows-latest CI)
```

## Documentation

- `documentation/ENGINE_AUDIT.md` — verified engine capabilities (v0.3.2)
- `documentation/ENGINE_PIN.md` — pinned engine version and verification
- `documentation/DESIGN_REFERENCES.md` — design direction and tokens
- `documentation/PORTABLE.md` — portable build notes
- `documentation/SECURITY_REVIEW.md` — security audit record
- `CHANGELOG.md`, `ROADMAP.md`, `CONTRIBUTING.md`, `SECURITY.md`, `SUPPORT.md`

## License / attribution

See `THIRD_PARTY_NOTICES.md`. The app's own license is **MIT OR Apache-2.0**
(see `LICENSE-MIT` and `LICENSE-APACHE`); the bundled Weavon engine is
MIT OR Apache-2.0 (dual) as well.
