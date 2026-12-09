# Weavon Desktop — Implementation Plan

> **Historical record.** This document describes the state at its date
> (see header); numbers and status in it are as of then and are not kept
> current. For the present state see `README.md`, `ROADMAP.md`, and
> `docs/ENGINE_PIN.md`.


**Date:** 2026-12-05 (updated 2026-12-06) | **Status:** Active — Phase 0 approved 2026-12-06; scaffold + fixes + lockfiles committed (see `IMPLEMENTATION_TRACKER.md`, the status record). This plan is the roadmap.
**Basis:** `WEAVON_DESKTOP_MASTER_PLAN.md`, `FEATURES_CATALOG.md`, `docs/ENGINE_AUDIT.md`,
`docs/DESIGN_REFERENCES.md` (all read/audited 2026-12-05).

## 1. Starting point (audit summary)

- **Repo:** `el3ssal/weavon-GUI` (private) — created by Ahmed 2026-12-06. Local history preserved (scaffold `3d83b69`, fixes `e1b0a40`, lockfiles `a31f800`).
- **Engine is real and verified:** Weavon v0.2.0 (2026-12-04), Rust, Apache-2.0,
  Windows x86_64 zip (6.50 MB, SHA-256 published). Real binary runs confirmed:
  md→HTML/PDF/DOCX, chunk JSONL, inspect, lint, diff. See `docs/ENGINE_AUDIT.md`.
- **This VM cannot build or test Windows artifacts:** Ubuntu 24.04, Node 24, Rust 1.100.1 installed 2026-12-06, Tauri Linux system deps still missing (libwebkit2gtk blocked by the libzstd1 conflict — Linux build deferred, see `docs/SECURITY_REVIEW.md`), headless (no GUI to run). Windows `.exe`/`.msi` needs a Windows host or GitHub Actions `windows-latest` CI. Linux build is achievable here after toolchain install; it validates logic, not the Windows deliverable.
- **Reference images received 2026-12-06** (Writer dark split, Markra light 3-column + AI panel, dark diff comparison concept, Foliate dark reader) — documented in `docs/DESIGN_REFERENCES.md` v2; they govern the visual direction. Two named reference URLs from the original brief are dead/misspelled (difitdoc, linuxphoenapps) and were dropped.

## 2. Architecture (proposed, no change to the Master Plan's direction)

```
┌─────────────────────────────────────────────────────────────┐
│ React + TypeScript (Tauri 2 WebView)                        │
│  pages: Home · Convert · Reader · Compare · RAG · Inspect…  │
│  design tokens (CSS vars) · primitives · i18n (en/ar, RTL)  │
├─────────────────────────────────────────────────────────────┤
│ Tauri commands (typed, validated) — the ONLY bridge         │
├─────────────────────────────────────────────────────────────┤
│ Rust application services (platform-neutral core)           │
│  WeavonAdapter ──► capability registry (runtime-derived)    │
│  JobManager · Settings · Library/History (SQLite) · Paths   │
├─────────────────────────────────────────────────────────────┤
│ Execution: bundled weavon v0.2.0 binary (subprocess, argv[])│
│  later option: weavon library crates (only if proven better)│
└─────────────────────────────────────────────────────────────┘
```

- **Stack (confirmed): Tauri 2.13.0** (resolved in `src-tauri/Cargo.lock`; `tauri = "2"` in `Cargo.toml` is a compatible range, not an exact pin; NOT Tauri 3 alpha) + Rust stable +
  React + TypeScript (Vite) + SQLite (`rusqlite` + migrations — planned, not yet a dependency) + JSON/TOML settings.
- **WeavonAdapter** (conceptual interface, per Master Plan §4): `capabilities()`,
  `version()`, `convert()`, `preview()`, `inspect()`, `diff()`, `chunk()`, `lint()`,
  `format()`, `build()`, `watch()`, `extract()`, `doctor()`. Each method maps to a
  **verified** binary operation only; unknown flags are never exposed.
- **Capability registry:** built at startup from `weavon --version`, `--help`,
  `--list-input-formats`, `--list-output-formats`, `doctor`. UI controls are enabled /
  disabled-with-reason from this registry. Format lists are never hard-coded.
- **Jobs:** `queued → running → succeeded | failed | cancelled | waiting_for_input`,
  with per-file status for batches, logs, retry-as-new-attempt, restart-safe history.
- **Security:** argv arrays, never shell strings; Rust validates every path/option;
  least-privilege Tauri capabilities; preview HTML isolated (scripts off, no `file://`);
  no auto-run of Lua filters; confirm overwrites; temp dirs cleaned; no telemetry.
- **Android-ready boundary:** core logic in platform-neutral Rust services; no
  Windows-only code in the core; Android is Phase 4, not a Phase 0 concern.

## 3. Data model (initial, per Master Plan §9)

`jobs`, `job_logs`, `presets`, `recent_files`, `library_items`,
`tags` / `library_item_tags` / `collections`, `settings`, `document_snapshots`.
Migrations from day one; store metadata only, never whole documents in SQLite.

## 4. Phased roadmap (unchanged scope, practical order)

### Phase 0 — Audit + foundation (this plan)
Audit (done, see ENGINE_AUDIT.md) → install Rust + Tauri Linux deps on this VM →
scaffold Tauri 2.13.0 + React/TS → design tokens + themes + i18n foundation →
engine manager + capability registry + typed command layer → SQLite migrations,
settings, job manager → **first vertical slice: single-file conversion end-to-end**
(pick file → verified format → convert via adapter → progress/logs → open output),
tested on Linux here, Windows artifact via CI.
**Exit criteria:** app builds (Linux here, Windows in CI), engine detected with
version/capabilities, one real conversion works, no dead buttons on the four
first screens.

### Phase 1 — Core daily workflow
Conversion Studio (batch, presets, overwrite confirm), safe preview, Reader
(confirmed formats only), Compare/Diff, RAG chunking, Inspect/Lint, History,
Command Palette (`Ctrl+K`).

### Phase 2 — Productivity + Windows
Markdown workspace, Library/collections, Templates, merge/split, asset extraction,
watch folders, Explorer context menu / Send To, backup/restore, workflow builder.

### Phase 3 — Advanced
OCR via external engine (explicitly optional), citations, regex tools, metadata
stripping preview, repo-to-document, local search, AI review (preview/accept/reject).

### Phase 4 — Ecosystem
Android client (shared Rust core), share sheet, camera scanning, local transfer,
plugin system only after a permission model exists.

## 5. First implementation slice — exact files to touch/create

Repo `el3ssal/weavon-GUI` (private, exists):
```
weavon-GUI/
  src-tauri/            # Rust: adapter, jobs, sqlite, commands, capabilities
    src/adapter.rs  capabilities.rs  jobs.rs  db.rs  security.rs
    Cargo.toml  tauri.conf.json  capabilities.json (generated at runtime)
  src/                  # React+TS: pages, components, tokens, i18n
    pages/Home.tsx  Convert.tsx  Reader.tsx  Compare.tsx
    components/primitives/*  styles/tokens.css  i18n/en.ts  i18n/ar.ts
  docs/ENGINE_AUDIT.md  docs/DESIGN_REFERENCES.md  docs/IMPLEMENTATION_PLAN.md
  IMPLEMENTATION_TRACKER.md
  fixtures/             # sample.md (Arabic+code), malformed.md, large.md
  .github/workflows/windows.yml   # windows-latest: build .exe + .msi
```

## 6. Risks

1. Upstream churn (v0.2.0 is 1 day old) — mitigated by pinning + runtime capability registry.
2. Windows behaviour untested here — mitigated by CI lane from day one; Ahmed tests on his Windows machine.
3. Arabic PDF shaping unverified — must be tested before promising it (fixture in Phase 0).
4. Preview-server sandboxing — `weavon preview` is a local HTTP server; review before embedding.
5. No GUI testing possible on this headless VM — screenshots/UX validation happen on Windows (Ahmed) or CI artifacts.
6. Reference images missing — visual direction may shift once Ahmed re-sends them.

## 7. Decisions — all answered 2026-12-06

1. **Stack:** approved — Tauri 2 + Rust + React/TS + SQLite (planned) + bundled weavon v0.2.0.
2. **Repo:** created by Ahmed — `el3ssal/weavon-GUI`, private.
3. **Toolchain here:** Rust 1.100.1 installed; Tauri Linux system deps blocked (libzstd1 conflict) — Linux build deferred.
4. **Windows builds:** approved — GitHub Actions `windows-latest` for `.exe`/`.msi`, artifacts only, no releases.
5. **Reference images:** received 2026-12-06, documented in `docs/DESIGN_REFERENCES.md` v2.
6. **Scope:** OCR stays Phase 3 / external-only; no built-in OCR promised in Phase 0–1.
7. **Autonomous execution:** granted 2026-12-06 (standing authorization, see `IMPLEMENTATION_TRACKER.md`) — Muse acts as technical lead and continues through the roadmap without per-step approval, within the recorded boundaries.
