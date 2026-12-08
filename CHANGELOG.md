# Changelog

All notable changes to weavon-GUI are documented here. The format is based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

> **No release has been published yet.** The repository is public and the
> application is distributed only as GitHub Actions artifacts from `main`.
> Version numbers below are the internal `0.1.0` development version until
> the owner approves a first public release.

## [Unreleased]

### Added — Compare navigation, summary and export (2026-12-08)

- Step through changes in the merged diff (Previous/Next buttons or
  `Alt+ArrowUp` / `Alt+ArrowDown`) with the active change highlighted and
  scrolled into view.
- Summary now shows total changes, blocks added/removed/modified/
  unchanged, words added/removed (parsed from the engine `--stats` line),
  and substitution count.
- Export a Markdown or plain-text comparison report (summary, numbered
  change list, full CriticMarkup) via the save dialog; exporting over an
  input document is refused.


### Added — Reader find (2026-12-08)

- `Ctrl+F` (and `F3` / `Shift+F3`) in the Reader opens a find bar with
  match count, previous/next navigation (Enter / Shift+Enter), and a
  match-case toggle. Matches are highlighted in both the rendered Preview
  and the Source tab; the active match is scrolled into view.


### Added — drag and drop (2026-12-08)

- Drop document files anywhere on the window (native Tauri drag-and-drop
  with real paths, dashed overlay while dragging). Routing follows the
  current page: Convert and Library take all files, Compare fills
  Original/Revised with the first two, Editor opens a dropped Markdown
  file, Reader opens a single file, and several files dropped from Home
  go to Convert.


### Added — Phase 0: foundation (2026-12-05/06)

- Tauri 2.13.0 + React 19 + TypeScript + Vite scaffold (`weavon-GUI` identity).
- Weavon v0.2.0 engine audit (real binary tests) and SHA-256 pinning
  (`docs/ENGINE_AUDIT.md`, `docs/ENGINE_PIN.md`).
- `WeavonAdapter`, runtime capability registry, SQLite job store, JobManager,
  security module (path/flag validation), 26 Tauri commands.
- Windows GitHub Actions build (NSIS `.exe` + `.msi`, pinned actions,
  SHA-256-verified engine download, least-privilege permissions).
- Design system (dark/light/system themes, i18n en/ar, RTL) and 8 pages:
  Home, Convert, Reader, Compare, Chunk, Inspect, History, Settings.

### Added — Phase 1: core daily workflow (2026-12-06)

- Conversion Studio (batch, presets, overwrite confirmation), safe preview,
  Reader, Compare/Diff, RAG chunking (real Weavon JSONL schema), Inspect/Lint/
  Format, History, Command Palette (`Ctrl+K`).

### Added — Phase 2: productivity + Windows (2026-12-06)

- Markdown editor (live preview, frontmatter, outline + heading reorder,
  autosave, snapshots), document library (collections, tags, favorites),
  templates (engine's 6 built-in templates verified), merge/split (pure-Rust
  core — the engine has no native merge/split), watch folders, workflow
  builder, backup/restore, custom NSIS template (Explorer context menu,
  Send To, `.md` file association).

### Added — Phase 3: intelligent and publishing tools (2026-12-06)

- OCR adapter + diagnostics (external engine only — Weavon has no built-in
  OCR), citations (engine `--citeproc` verified), regex find/replace preview,
  metadata stripping preview, sanitization with documented limits,
  repo-to-document packaging, local full-text search (SQLite FTS5), AI
  provider settings with OS-keyring secret storage and edit
  preview/accept/reject (local stub provider for tests; no network),
  publishing options + print preview, `llms.txt` generator.

### Added — Phase 4: mobile and ecosystem (2026-12-06)

- Shared-core readiness review (`docs/ANDROID_READINESS.md`), Android
  architecture spike (`docs/ANDROID_ARCHITECTURE.md`), minimal Android shell
  scaffolding, share/scan/transfer/reader at core/protocol level, plugin
  permission model + `PluginHost` prototype (no dynamic code loading;
  `docs/PLUGIN_SECURITY.md`).

### Fixed

- CI run #1 failed because the engine was downloaded after `cargo test`
  (Tauri's build script validates the sidecar at compile time); the download
  step was moved before the tests.
- Node.js 20 deprecation warning: actions bumped to Node 24 versions
  (checkout v5, setup-node v6, upload-artifact v6); warnings are gone.
- Chunk page parsed the wrong JSONL schema (`text`/`tokens`); fixed to the
  real Weavon schema (`markdown`/`token_estimate`/`heading_path`/`index`).

### CI

- Runs #2/#3/#4 green (11–12 min each), automatic on push to `main`,
  artifact `weavon-GUI-windows` 15.8 MB. Run #5 pending (first compile check
  of the 92 commands + NSIS template).

### Deferred (evaluated, not implemented)

- Semantic search (no verified local embedding path).
- Text-to-speech / translation (no engine available).
- PDF compression/encryption (no engine flag and no local tool).
