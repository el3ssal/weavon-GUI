# Changelog

All notable changes to weavon-GUI are documented here. The format is based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

> **v0.2.2 (2026-12-28)** is the current release, following v0.2.1
> (2026-12-27), v0.2.0 (2026-12-17), v0.1.1 and the first public
> release v0.1.0
> (2026-12-11). It is unsigned; the NSIS installer
> (`.exe`), MSI installer (`.msi`), portable zip and `SHA256SUMS.txt`
> are published on GitHub Releases.

## [Unreleased]

## [0.2.2] - 2026-12-28

Patch release: bundled Weavon engine v0.3.2 → v0.3.3. Still
unsigned — Windows SmartScreen warns on first run; verify the
SHA-256 against `SHA256SUMS.txt`. weavon-GUI applied to the
SignPath Foundation for free code signing and was not accepted at
this time because the project does not yet have enough public
visibility; it may reapply as the project grows.

### Changed — Engine upgrade to Weavon v0.3.3
- Engine pin upgraded from v0.3.2 to **v0.3.3** (Pandoc 3.15
  compatibility, API [1,24], 67 input / 86 output formats,
  static VCRUNTIME on Windows, improved Arabic PDF shaping;
  SHA-256 verified against the official `SHA256SUMS.txt`).

## [0.2.1] - 2026-12-27

Patch release: bundled Weavon engine v0.3.1 → v0.3.2, an NSIS
installer template fix, and dependency updates. Still unsigned —
Windows SmartScreen warns on first run; verify the SHA-256
against `SHA256SUMS.txt`. weavon-GUI applied to the SignPath
Foundation for free code signing and was not accepted at this
time because the project does not yet have enough public
visibility; it may reapply as the project grows.

### Changed — Engine upgrade to Weavon v0.3.2
- Engine pin upgraded from v0.3.1 to **v0.3.2**
  (SHA-256 verified against the official release `SHA256SUMS.txt`
  before bundling; license notices re-staged from the verified
  archive).
- Citation renders name each picked bibliography/CSL folder via
  `--resource-path`, matching the engine's new containment rule
  for bibliography/CSL files outside the project.
- Output paths that are symbolic links (or not regular files) are
  refused before any engine run, uniformly — plain conversion in
  the engine still followed them.
- LaTeX conversions guard upstream issue #603: a hard line break
  after a `data:` URI image no longer produces a bare `\\` line
  that stops XeLaTeX.

### Fixed
- NSIS installer: custom template synced with tauri-bundler
  2.11.1 (shipped with @tauri-apps/cli 2.13.1), so the installer
  builds correctly with the updated CLI.

### Changed — Dependencies
- Tauri 2.13.1 / tauri-build 2.8.1 / @tauri-apps/cli 2.13.1,
  rusqlite 0.44, TypeScript 7.1.2, Vite 8.4.5,
  @vitejs/plugin-react 6.4.0, @types/react 19.3.4.

## [0.2.0] - 2026-12-17

Engine upgrade release: bundled Weavon engine v0.3.0 → v0.3.1,
Arabic PDFs render without a font pack, and new PDF options
(footnotes as endnotes, image budget in MiB). Still unsigned —
Windows SmartScreen warns on first run; verify the SHA-256
against `SHA256SUMS.txt`. weavon-GUI applied to the SignPath
Foundation for free code signing and was not accepted at this
time because the project does not yet have enough public
visibility; it may reapply as the project grows.

### Changed — Engine upgrade to Weavon v0.3.1 (2026-12-16)
- Engine pin upgraded from v0.3.0 to **v0.3.1** (page footnotes,
  per-glyph font fallback, raw HTML layout in embedded PDF, full
  Pandoc 3.14 parity), SHA-256 verified against the official
  release `SHA256SUMS.txt` before bundling.
- Arabic PDFs now render with the engine's built-in Arabic
  fallback font; the optional Arabic font pack is a typeface
  choice, no longer required to avoid `?` glyphs.
- New Convert options (PDF only): footnotes as endnotes instead
  of the new page-bottom default, and the embedded-PDF image
  budget in MiB (engine default 256 MiB).
- Upstream removed `--trust-config` in v0.3.1; trusted project
  builds now carry trust via `--config=<absolute path>` from the
  same recorded, content-bound grant.

### Added
- Automated release workflow (`.github/workflows/release.yml`):
  pushing a `vX.Y.Z` tag runs the read-only Windows build and then
  publishes the installer, MSI, portable zip and `SHA256SUMS.txt`;
  `contents: write` exists only on the release job, the tag must
  match the app version, and missing assets fail explicitly.
  Manual fallback documented in `documentation/RELEASE.md`.

## [0.1.1] - 2026-12-11

Security and data-loss fix release from a full line-by-line repository
audit (151 findings; confirmed issues fixed in PRs #60, #62, #63, #71).
Still unsigned — Windows SmartScreen warns on first run; verify the
SHA-256 against `SHA256SUMS.txt`. A SignPath Foundation code-signing
application has been submitted; acceptance is pending and not
guaranteed, so this release is not signed.

### Fixed — audit high-severity holes

- Editor data loss: truncated/lossy documents open read-only, saves
  are hash-guarded, unsaved edits prompt before being discarded.
- Consent bypasses closed: chart external-data consent can no longer
  be bypassed via nested fences; project-trust review can no longer
  be bypassed and grants are bound to the inspected SHA-256;
  stale-preview writes in Inspect / Mail Merge / AI / Workflows are
  blocked by fingerprints and re-consent.
- Sanitize no longer leaves executable payloads; repository
  packaging no longer includes secret files; watch-mode argv gate,
  live-preview URL trust, PDF indirect Length handling, and an
  Arabic job-log panic are fixed.
- Convert output collisions, workflow step destruction, capped
  streaming reads, and a dead opener capability (narrow URL scope)
  are fixed.

### Fixed — CI gates and dependencies

- Windows CI now runs the core test suite and clippy across the
  workspace, npm audit, cargo-deny license/advisory checks,
  version-consistency check, installer checksums, timeout and
  concurrency cancellation.
- Dependency updates clearing published advisories: serde /
  serde_core / serde_derive 1.0.230 (off a yanked release),
  serde_json 1.0.157, rusqlite 0.41 (bundled SQLite 3.54.1).

### Fixed — documentation & supply-chain audit (2026-12-11)

- Post-release documentation drift closed: SECURITY.md supported
  versions (0.1.x) and honest private-reporting status, ROADMAP /
  CONTRIBUTING / SUPPORT / portable README release status, README
  counts (384 Rust + 22 frontend tests, 129 commands, 20 pages,
  1362 i18n keys, 98-flag allowlist), Live page + AMOLED theme in the
  feature list, mail-merge exposure corrected, an enumerated
  Network use inventory, and upgrade/uninstall/data-removal
  instructions. THIRD_PARTY_NOTICES inventory completed (506 crates.io
  packages; runtime font / reveal.js / Tesseract documented) with a
  reproducible in-repo generator (`scripts/generate-notices.py`).
- Supply chain: Dependabot version updates (cargo, npm,
  GitHub Actions), cargo-deny advisories/bans/sources policy,
  signing-material `.gitignore` patterns, CSP `base-uri`/`form-action`/
  `object-src` hardening, and structured issue forms with a private
  security contact link.

## [0.1.0] - 2026-12-11

### Fixed — Tauri argument contract + frontend tests + localised errors (2026-12-10)

- **21 commands were unreachable from the UI**: `src/api.ts` passed
  snake_case argument keys (`from_dir`, `output_path`, …) while Tauri
  expects camelCase for Rust parameters, so required arguments failed
  the invoke outright (Editor live preview, citations, AI key
  management, print preview, llms.txt, plugin permissions, …) and
  `Option` arguments silently arrived as `None` (the AI provider API
  key, library collection assignment, PDF OCR language). All 27 keys
  are camelCase now, and `scripts/check-contract.mjs` fails the build
  on any future drift between `generate_handler!`, the
  `#[tauri::command]` signatures, and the `invoke(...)` call sites.
- **Frontend tests exist**: `npm test` runs Node's built-in test
  runner over `tests/` (diff parsing/report, find, error
  localisation, en/ar dictionary parity) with no new dependencies.
  The contract check and the tests run as part of `npm run build`,
  so Windows CI enforces them without workflow changes. See
  `docs/TESTING.md`.
- **Structured, localised errors**: command failures are classified
  at the Tauri boundary as `app_error:<code>:<detail>` (joining the
  existing `ai_error:` scheme) and rendered as a localised
  Arabic/English sentence with the original detail kept verbatim.
  Known engine diagnostic codes (diagram/chart unsupported, PDF
  glyph/OCR warnings, citation errors, …) get a localised
  explanation next to the engine's own message.

### Added — Autostart + update check (2026-12-10)

- **Start with Windows (opt-in, default off)** in Settings →
  Startup & updates, via the official `tauri-plugin-autostart`
  registered from Rust only (no JS bindings, no capability
  permissions — same pattern as tray/hotkey/single-instance). The
  state shown is read back from the OS registration, so removing it
  in Task Manager is reported honestly. Portable runs cannot enable
  it (the registration stores the exe path and a portable folder is
  meant to move; disabling always works). **Start hidden in the
  tray** is a separate explicit opt-in that only applies to
  Windows-started launches and only when a tray icon exists;
  manual launches always show the window, and an autostart launch
  that finds the app already running does not foreground it.
- **Lightweight update check (notify only)** for the app and the
  pinned engine: asks GitHub for each repo's latest release and
  compares versions. Manual check is consented by the button press;
  periodic checks are a separate opt-in (default off, at most once
  a day, enforced in Rust) — both separate from the engine-network
  setting. Nothing is downloaded or installed, there is no silent
  update, and the engine pin never changes by itself. Before the first
  release the app said so honestly instead of claiming "up to date";
  since v0.1.0 (2026-12-11) it compares against that release. Latest engine release is still v0.3.0 (verified
  2026-12-10), pin unchanged. See `docs/AUTOSTART_UPDATES.md`.

### Added — Diagrams & charts (2026-12-10)

- Convert and the Editor preview can draw **diagram fences**
  (Mermaid / Graphviz DOT / D2) and **chart fences** (bar, line,
  scatter, area; inline data) to generated SVG via the engine's
  native `x_diagrams`/`x_charts` extensions — opt-in per
  conversion, Markdown-family input only, Arabic labels verified
  in SVG/PDF. Unsupported blocks stay code blocks and their
  `W_DIAGRAM_UNSUPPORTED`/`W_CHART_UNSUPPORTED` warnings surface
  as structured diagnostics (file-row pill + job log; list above
  the Editor preview), never just raw stderr.
- **External chart data is a separate explicit consent**: a chart
  reading `source:`/`file:` CSV/TSV/XLSX/JSON beside the document
  is refused by a fail-closed backend pre-scan unless the user
  turns on "Allow charts to read data files beside the document"
  for that conversion, so an untrusted document cannot silently
  embed local data. (`--sandbox` was measured to also break local
  resource embedding, so it is not used for this.) Previews never
  consent. The `+x_…` reader suffixes are backend-built from
  booleans; format tokens still reject `+`, allowlist unchanged
  (98). See `docs/DIAGRAMS_CHARTS.md`.

### Added — Deep citeproc: bib library + citations lockfile (2026-12-10)

- Convert → Render with citations now takes a **bibliography
  library** (up to 16 `.bib` files; the engine merges repeated
  `--bibliography`, verified live) with a local **Check citations**
  cross-check: cited-but-missing, duplicated (within/across files),
  unused, and external-identifier keys with their lock state.
- **Citations lockfile** for `@doi:`/`@arxiv:`/`@pmid:`/`@isbn:`
  keys: read-only offline `lockfile` mode with the locked entries
  listed, and an `update` mode that fetches only the missing
  identifiers — after a consent modal naming every identifier and
  the exact service it goes to (Crossref / arXiv / NCBI /
  OpenLibrary), stating that the services learn which papers are
  cited while the document itself is never sent. Consent covers one
  update and never flips the engine-network setting; when nothing
  is missing, no network is enabled at all.
- Allowlist 96 → 98, both flags value-restricted (absolute `.json`
  lockfile only, never the cwd-relative default, never `off`);
  the network is reachable only through a spawn policy valid solely
  with `--resolve-citations=update`. See `docs/CITEPROC.md`.

### Added — Deeper workflows (2026-12-10)

- The **Workflows** builder gains eight step kinds beside convert /
  chunk / merge / split / build: **diff, lint, format check
  (`fmt --check` only, never `--write`), inspect, audit, extract,
  OCR (image) and AI edit** (en/ar). Report steps are report-only
  by default and can be set per step to fail the workflow (gate);
  a gate failure still carries its full report in the step results,
  which now render a structured summary plus an expandable report
  body per step.
- **Chunk overlap is adjustable** per step (new steps default to
  64, must be < max tokens). Workflows saved before this change
  have no overlap field and keep the old forced 0 — including when
  edited and re-saved; every new gate defaults off, so saved
  workflows behave exactly as before.
- **AI steps need per-run consent**: a real provider sends document
  text to the user's configured endpoint, so each run asks first
  and the approval is never stored in the workflow or the job (a
  History retry refuses until re-approved from the Workflows
  page). The offline local stub needs no consent and is labelled;
  proposals write only to a chosen output file, never over the
  input. Extract steps can OCR scanned PDF pages through the same
  fixed backend helper command as the Extract page.
- Mail merge and project-build/profile steps are deliberately not
  workflow steps yet (bulk writes + per-run config-trust review);
  see `docs/WORKFLOWS.md`.

### Added — Live watch & preview (2026-12-10)

- New **Live** page (20th page, en/ar): **Watch** re-converts one
  file to one output on every dependency change (build count,
  last pass, last error, log tail; a failed pass keeps the last
  good output), and **Preview** serves the document on
  127.0.0.1 with reload-on-change, opened in the browser from a
  strictly validated loopback URL. The Editor gains a live
  preview toggle with cursor scroll sync (`POST /sync`) and a
  preview-line readout (`GET /cursor`).
- Sessions are long-lived backend-owned processes (not jobs):
  one per target, explicit stop, killed on app exit, honest
  exited/failed state with exit code. Preview has no token —
  any local process can read it while it runs; the UI says so
  before start. Slides loads reveal.js from unpkg and needs an
  explicit acknowledgement. `--open`/`--once`/`--max-rebuilds`
  never reach the engine; new strict `watch`/`preview` argv
  categories (allowlist 94 → 96). See
  `docs/LIVE_WATCH_PREVIEW.md`.

### Added — AMOLED pure-black theme option (2026-12-10)

- New optional **AMOLED (pure black)** theme beside System / Dark /
  Light in Settings → Appearance: background `#000`, text/elements
  `#fff`, and every other value a neutral grey derived between them
  — no additional colour anywhere (accent, status, diff and find
  highlights included; state is carried by shade plus the existing
  labels/icons). The stored accent colour is not applied while
  AMOLED is active and returns unchanged in other themes. Existing
  themes, the System default and stored settings are untouched;
  the choice persists through the same settings value.

### Added — Project build + weavon.yaml profiles (2026-12-10)

- New **Project build** page (19th page, en/ar): open a project
  folder (or pick a YAML file) and review its `weavon.yaml` —
  chapters, declared targets, profiles with the keys each sets,
  unknown keys, the raw file — parsed by this app, never by
  running the engine on an untrusted config (`--print-config` is
  incomplete upstream). Three modes: multi-target **book**
  (PDF/EPUB/DOCX/HTML…), **profile** batch over chosen files, and
  plain **batch** with `--no-config` that ignores the config
  completely. Cache (default `.weavon-cache` beside the project /
  off / custom folder), clean-output, verbose, jobs, keep-going;
  the engine's JSON summary + written files land in the result
  and History.
- **Explicit, content-bound trust**: dangerous keys (filters,
  templates, css, output paths, pdf-engine, includes…) are listed
  before any grant; trust is recorded per exact file SHA-256, so
  editing `weavon.yaml` revokes it until re-granted. Picking a
  YAML file does not trust it by itself (upstream `--config` is
  full trust). Without trust, book/profile builds are unreachable:
  the new build argv category refuses `--target`/`--profile`
  without `--trust-config`/`--config=` in the same argv, and those
  forms are built only from a recorded-grant token re-verified at
  submit and spawn time. `--trust-config` leaves the forbidden
  list as a build-category-only, grant-gated flag (like `--ocr`
  in item 8); hardening drops `--no-config` only for trusted
  shapes. Allowlist grows to 94 long flags, forbidden shrinks to
  5. Details: `docs/PROJECT_BUILD.md`.
- Verified live against the pinned v0.3.0 binary: book outputs
  (`book.pdf/epub/docx`, `index.html`), untrusted-config refusal
  (exit 6), `--config` auto-trust, JSON summary shape, and that
  book mode rejects `--data-dir` (exit 6) — so the Arabic font
  pack cannot reach book PDFs, which the page states. Windows
  GUI behaviour still awaits the owner's Windows run; CI compiles
  and tests on Windows.

### Added — Mail merge (2026-12-10)

- New **Mail merge** page (18th page, en/ar): one template
  (`{{field}}` placeholders, `{{#if}}`/`{{#each}}`, `slug` filter)
  rendered once per data row — CSV/TSV/JSON/YAML/XLSX, with XLSX
  worksheet + A1 range — into many documents. Filename pattern,
  output format, strict placeholders (default on), standalone,
  local-only layout template / `.css` stylesheet, PDF
  preset/standard. Distinct in name and code from the Editor's
  document merge, which joins files into one.
- **Preview first, always**: a dry run lists the planned files and
  row errors and writes nothing (the output folder is not even
  created); generation unlocks only for exactly the previewed
  setup — the engine overwrites same-named outputs without
  asking — and runs as a cancellable background job whose report
  (rendered/failed/total, written files, row errors) lands in
  History; a partial failure is a failed job with the report kept.
- New `merge` argv category: `--sandbox`/`--keep-going`/`--json`
  mandatory, `--css`/`--template` absolute local paths only (a
  `--css` URL is refused), sheet/range XLSX-only, PDF flags
  PDF-only, duplicates/`--jobs` refused. Merge rejects
  `--no-config`/`--offline`/`--diagnostics`/`--data-dir` (exit 6,
  verified live), so hardening is `--compat=native` only with
  offline on `WEAVON_OFFLINE=1` — and the app-data Arabic font
  pack does not reach mail-merge PDFs, which the page states.
  Allowlist grows to 89 long flags. Details: `docs/MAIL_MERGE.md`.
- Verified live against the pinned v0.3.0 binary (dry-run JSON,
  exit 0/1, strict vs `{{#if}}`, duplicate/traversal/
  input-overwrite row errors, bare-only booleans) and by unit +
  integration tests. Windows GUI behaviour still awaits the
  owner's Windows run; CI compiles and tests on Windows.

### Added — Extract + PDF reader + scanned-PDF OCR + real llms.txt (2026-12-10)

- New **Extract** page (17th page, en/ar): engine `extract` to
  Markdown / LLM Markdown / JSON with structured outline, title,
  counts and diagnostics; `--clean` markup stripping and
  `--main-content` article extraction for HTML (disabled with a
  reason for other inputs); copy and save-to-file (never over the
  input). Local files only — URL input would need
  `--allow-network`, which stays forbidden.
- **Reader opens PDFs** through the engine's born-digital reader:
  text layer as Markdown with outline and rendered preview.
  Image-only pages are reported by number
  (`W_PDF_SCANNED_PAGE_NEEDS_OCR`) instead of silently missing.
- **Scanned-PDF OCR** in Extract and the Reader, through the
  guided local Tesseract: the engine's `extract --ocr CMD` gets a
  backend-built fixed command — this app's own binary in a hidden
  `--weavon-ocr-page` helper mode that extracts the page's embedded
  image (DCTDecode/JPEG pass-through; FlateDecode inflated and
  un-predicted to PNM, incl. object-stream page dictionaries) and
  OCRs it locally. The UI can only toggle OCR and pick a language;
  it can never supply a command. CCITT/JBIG2/JPEG-2000 page images
  and encrypted PDFs are reported unsupported, never faked; a
  failed OCR keeps the engine diagnostic and the page is shown as
  still needing OCR. No document leaves the device.
- **Real `llms.txt`**: the engine's `build --emit-llms-txt` over
  chosen documents into a chosen folder (`llms.txt` +
  `llms-full.txt` read back and shown; converted pages land beside
  them, stated in the UI; building into the sources' own folder is
  refused). The Publish page's library listing remains separate.
- Allowlist grows to 82 long flags (`--clean-markup`, `--no-cache`,
  and `--ocr` as the one documented exception: extract category
  only, exact fixed-command shape validated at the spawn gate;
  every other command still rejects it; forbidden list drops to 6).
  The new `extract` argv category accepts only the shapes the app
  builds (extract rejects `--no-config`/`--offline`/`--diagnostics`
  with exit 6 — verified live; offline rides on `WEAVON_OFFLINE=1`).
- Verified live against the pinned v0.3.0 binary (extract modes,
  main-content, llm-markdown tables, born-digital + scanned +
  mixed PDFs, the `--ocr` stdin/env protocol, quote-splitting with
  no shell, OCR-failure diagnostics, llms.txt build) and by unit +
  integration tests. Windows GUI behaviour (helper stdout through
  the GUI-subsystem binary) still awaits the owner's Windows run;
  CI compiles and tests on Windows.

### Added — Advanced convert options + compatibility audit / loss report (2026-12-10)

- Convert gains the engine's advanced options, grouped and
  format-aware: PDF layout preset (`--pdf-preset`) and standard
  (`--pdf-standard`) beside the watermark/page-number/fail-on-warning
  controls, contents depth (`--toc-depth`, with TOC) and section
  numbering, and a collapsed "Advanced" disclosure with an active
  count — embed resources and math-as-SVG (HTML), text wrapping,
  line endings, image DPI, a reference document for DOCX/PPTX/ODT
  (extension must match the target), and a key=value metadata
  editor. Options the engine would silently ignore for the chosen
  format are disabled with a reason, and invalid combinations block
  conversion with a visible message (the backend re-validates every
  value). Presets save and restore all of the new options.
- "Check compatibility" per file runs the engine `audit` before
  converting and shows what would be dropped, degraded or flattened
  (grouped by severity, with counts, fidelity score and source
  locations; raw engine output as fallback). It is manual only,
  marks itself out of date when the format changes, and never blocks
  conversion. A quiet readiness bar above the Convert button shows
  the target, non-default option count, Arabic-font state (PDF) and
  audit coverage.
- Every conversion now asks the engine for `--loss-report=json`
  (toggleable in Advanced): the structured report is split out of
  stderr into the job's own warnings section instead of polluting
  the log, and never affects success or failure. Workflow convert
  steps carry the same options from their params and report loss
  per step.
- Allowlist grows to 73 long flags (`--loss-report=json`,
  `--format=json`, both value-restricted); the new `audit` argv
  category accepts only `--to`/`--from`/`--format`/`--fail-on`/
  `--compat=native` (audit rejects the other hardening flags with
  exit 6 — verified live), and existing option flags are now
  value-restricted (`--pdf-preset`, `--pdf-standard`, `--toc-depth`,
  `--wrap`, `--eol`, `--dpi`, `--metadata`, `--reference-doc`,
  boolean `=true`-only forms), all with rejection tests.
- Verified live against the pinned v0.3.0 binary (option values and
  format applicability, audit JSON with and without loss, exit
  codes, loss-report/diagnostics stderr ordering, embed-resources
  vs deprecated `--self-contained`) and by unit + integration tests
  on captured real engine output.

### Added — Guided Arabic font setup (2026-12-10)

- Settings → "Arabic font for PDF": live status probe
  (`setup --fonts list --dir <data_dir>/fonts`; checking / not
  installed / installed / check-failed are distinct states — a failed
  probe never reads as "not installed"), one explicitly consented
  download (91 KB `DroidNaskh-Regular.ttf`, Apache-2.0, commit-pinned
  google/fonts URL, engine SHA-256 verification; consent covers that
  download only and never flips the engine-network setting), or an
  equal fully-offline install from a user-chosen folder
  (`--from DIR`, same hash check; wrong/missing file installs
  nothing).
- The spawn gate appends `--data-dir=<resolved data dir>` to every
  convert/build, so the font under `<data_dir>/fonts` is found by
  conversions — including portable runs, where it stays next to the
  executable. Offline spawns now also set `WEAVON_OFFLINE=1` in the
  child environment (the only offline mechanism `setup` accepts).
- Convert warns when PDF output is chosen and the Arabic font is not
  installed (link to Settings), and offers a PDF fail-on-warning
  guard (`--fail-if-warnings`): any engine warning fails the
  conversion with no output written, instead of a glyph-less PDF.
- Allowlist grows to 71 long flags (`--fonts list|arabic`,
  `--data-dir=<absolute>`, `--fail-if-warnings` bare/`=true`, all
  value-restricted with rejection tests); modal dialogs now trap
  focus and restore it on close.
- Verified live against the pinned v0.3.0 binary and by integration
  tests (absent probe, empty/wrong-hash folder installs nothing,
  Arabic PDF warns without the font and fails under the guard,
  folder install then clean guarded PDF).

### Changed — Engine upgrade to Weavon v0.3.0 + runtime hardening A1 (2026-12-10)

- Engine pin upgraded from v0.2.0 to **v0.3.0** (Pandoc 3.14 baseline;
  Windows/Linux archive SHA-256 and the extracted-binary hash are in
  `docs/ENGINE_PIN.md`, which now also carries the upgrade checklist:
  every functional pin location plus live re-verification of flags,
  parsers and diagnostics before the next bump).
- Single spawn gate: every engine invocation validates against the flag
  allowlist (68 long + 7 short; `--dry-run`/`--scrub-metadata` added —
  the metadata redact path previously bypassed validation), restricts
  value-bearing flags (`--compat=native`, `--pdf-engine=embedded`,
  `--diagnostics=json|sarif`, `--profile pii|secrets|metadata|all`), and
  appends hardening flags per command category from a matrix verified
  live against the pinned binary (convert/build get `--no-config
  --offline --diagnostics=json`; lint never gets `--offline`;
  chunk/diff/inspect/fmt/init/redact/doctor get `--compat=native` only).
- Engine network access is off by default; the new Settings toggle
  "Allow the engine to use the network" drops `--offline` for
  convert/build only and applies live. `--allow-network` stays forbidden.
- Absolute paths at submit/ops boundaries; the engine runs in the input
  document's folder so relative resources resolve.
- 8 MiB output-truncation is surfaced (parser paths fail explicitly;
  job logs/errors and ops results report it) instead of being dropped.
- Convert/chunk/build/render argv builders are shared across jobs,
  workflows and documents; diagnostics JSON renders as readable
  `severity[CODE]: message` lines.
- Documentation refresh: README/ROADMAP status (owner's real Windows run
  2026-12-08, 97 commands, MIT OR Apache-2.0, public repo),
  THIRD_PARTY_NOTICES to engine 0.3.0, historical docs labelled as such.

### Fixed — Website v9 (2026-12-09)

- Screenshot system redesigned (different approach): full-window
  screenshots at native aspect (1920x1108, served 1600x924), frames
  adapt to the image aspect ratio so the image fills the frame
  exactly — no letterbox/pillarbox voids, no padding mat, no
  dimming filter. Most populated readable shots chosen (Convert
  succeeded, Reader find, palette, History, OCR ready, Publish,
  Home dark, Arabic RTL, Arabic settings); personal paths/filenames
  replaced seamlessly with generic equivalents matched to background;
  AI workspace row replaced with Publish (no stub/empty AI shot).
  Arabic progress bar mirrors RTL, external arrow mirrors, palette
  placeholder clipping fixed, light theme adapts gallery/palette/
  lightbox, hero rear labels brighter and front card tighter.
  Assets `?v=9`. Responsive breakpoints code-audited only, not
  visually verified.

### Fixed — Website v8 (2026-12-09)

- Floating dock removed entirely: four rounds of hide-on-overlap logic
  (v5–v7) still occluded CTAs/content, so instead of another timing
  tweak the dock is gone — the fixed header nav, scroll progress and
  header scrollspy remain and can never cover the page. Hero rear
  sheets are label-only in every state including initial, with the
  format label vertical on the exposed edge (no clipped fragments).
  Sticky workspace frame padded, image true-aspect contained, sticky
  top clears the header. Screenshots switched approach: clean close-up
  crops that exclude personal filename/path regions entirely (no
  redaction fills), formats gallery shot replaced with the Arabic
  settings shot; verified on contact sheets. Assets `?v=8`.
  Responsive breakpoints code-audited only, not visually verified.

### Fixed — Website v7 (2026-12-09)

- Anchor landings exact: `scroll-padding-top` (62px) and section
  `scroll-margin-top` (62px) were stacking to ~145px; margin removed so
  the section background starts exactly under the header. Dock hides
  instantly on overlap (checked every scroll frame, fast transition,
  pre-checked on anchor clicks) instead of after a 650ms settle.
  Screenshots padded inside the 1600×940 frame (title/status bars off
  the edge, aspect exact, contain) and every used image cleaned:
  personal paths replaced with seamless generic placeholders, no
  redaction bars/fragments/spill, verified full-size. Hero rear sheets
  show only their format label. Sticky workspace swaps at reading
  position under the header, not center. Arabic "Windows 10 / 11"
  wrapped `dir="ltr"`; header active-section highlight; lightbox close
  clear of the title bar; palette scrollbar thinner. Assets `?v=7`.
  Responsive breakpoints code-audited only, not visually verified.

### Fixed — Website v6 (2026-12-09)

- Final polish: dock auto-hides when it would occlude interactive
  content (CTA/FAQ/gallery/workspace) after scrolling settles, returns
  on scroll or pointer near bottom edge; screenshots rebuilt from the
  originals at full height (1600×940, status bar in, taskbar out) with
  personal paths replaced by generic placeholders filled to the card
  background — no ghost text, spill, or fragments, verified full-size;
  Arabic Numbers bar labels forced to sans (mono fallback disjoined
  them), sticky/lightbox counters wrapped `dir="ltr"`; hero fan sheets
  are flex columns with the stamp pinned by `margin-top:auto`, taller
  sheets and gentler offsets so nothing clips or collides; anchor
  offset is exactly the 62px header height; sticky workspace swaps at
  the article center. Assets versioned `?v=6`. Responsive breakpoints
  code-audited only, not visually verified.

### Fixed — Website v5 (2026-12-09)

- Live review blockers: personal paths solid-redacted in every site
  screenshot (verified on a contact sheet); Arabic letter-spacing forced
  to 0 on all elements/pseudo-elements plus cache-proof inline rule and
  sans labels; Releases is the solid primary download button, CI
  artifacts a text link; palette/lightbox overlays above header/dock,
  visible lightbox close, spaced RTL caption; hero fan spacing; dock
  single label + section clearance; sticky caption swaps only with its
  image (race-guarded), screenshots object-fit contain; anchor
  scroll-margin, trimmed dead bands, palette "Enter" hint and theme row
  near top, stronger progress bar. Assets versioned `?v=5`.
- Responsive breakpoints kept and code-audited (360/768/1024/desktop,
  EN + RTL); not visually verifiable in the reviewer's fixed-1920
  browser, so no visual responsive claim is made.

### Fixed — Website v4 (2026-12-09)

- Real-browser review found v3 fixes not reaching reviewers: unversioned
  `style.css`/`app.js` were served from browser cache. All site assets are
  now versioned (`?v=4`). Header is fully opaque with a visible scroll
  progress bar; theme toggle uses SVG icons and inverts the whole page
  (persisted); command palette rebuilt around one selection index
  (mouse/keyboard synced, arrows/Enter work, styled theme row, empty
  state); lightbox fits the viewport with caption and working
  prev/next; hero fan sheets are dark, filled, and no longer overlap the
  tabs (stray caret removed); Arabic letter-spacing forced to 0 with
  looser headline leading; dock hover labels + footer clearance;
  monochrome + slate only; gallery enlarged to two columns with
  start-aligned captions; personal `C:\Users\ahmed` paths pixelated in
  screenshots; contrast raised; tool index separators added.
- Responsive: verified breakpoints for ~360px phones, ~768px tablets,
  ~1024px small laptops and desktop, EN + Arabic RTL — hamburger nav,
  stacking hero/workspace/gallery, touch dock, >=44px tap targets,
  phone-width palette and lightbox, no horizontal overflow.
- Tested: `node --check site/app.js`; a Node DOM-stub harness simulating
  theme toggle/persistence, palette open/arrows/hover/filter/Enter/empty
  state, and lightbox caption/next/prev/keyboard (18 assertions);
  CSS grep-audit for header opacity, Arabic letter-spacing and
  breakpoints. No headless browser in this environment — visual
  re-review in a real browser remains the acceptance gate.

### Changed — Website polish v3 (2026-12-09)

- Visual-review fixes: solid blurred header with scroll progress and a
  working persisted theme toggle; hero fan rebuilt as dark typeset sheets
  with real content (no skeleton bars, no tab overlap, disclaimer moved
  out of the hero); slate-only accent on monochrome; screenshot curation
  to populated dark states with tighter crops (no empty states); palette
  single-highlight sync, empty state, theme command; dock hover labels
  with stable widths and content clearance; Arabic letter-spacing removed
  and leading loosened; contrast raised; lightbox caption + prev/next.

### Changed — Website redesign v2 (2026-12-09)

- Full redesign of `site/` to a monochrome premium system (owner rejected
  v1): alternating black/white sections, hero document fan with segmented
  format tabs, honest stat grid (16 tools / 240 tests / 784 strings),
  sticky-visual workspace, bottom dock with scrollspy, Ctrl+K palette,
  FAQ accordion, giant footer wordmark. Both English and Arabic RTL.
  Removed broken unreferenced `.jpg` text files from `site/assets/shots/`
  (screenshots remain SVG-wrapped JPEGs).

### Added — Project website (2026-12-08)

- Static bilingual (English + Arabic RTL) website in `site/`, published
  via GitHub Pages from the `gh-pages` branch at
  https://el3ssal.github.io/weavon-GUI/ — real Windows screenshots,
  honest feature/privacy/FAQ content, Weavon credit, no trackers.


### Added — Real AI providers (OpenAI-compatible) (2026-12-08)

- The AI edit-review flow now talks to real providers over the
  OpenAI-compatible chat-completions API (`POST {endpoint}/chat/completions`):
  OpenAI (default endpoint `https://api.openai.com/v1`), OpenRouter, Groq,
  Together, or a local server (Ollama `http://localhost:11434/v1`, LM Studio)
  via a custom endpoint. The provider form shows endpoint/model examples.
- Privacy: each user's own API key, stored only in the OS credential store,
  sent only to the endpoint the user configured, only when the user
  explicitly runs an edit. Document text leaves the machine only in that
  call. HTTPS is required except for loopback endpoints; URLs with embedded
  credentials are rejected; redirects are not followed; keys and document
  text are never logged. Nothing is written before the user accepts the diff.
- Clear localised (Arabic/English) errors: rejected key, unknown
  endpoint/model, rate limit, server error, network, timeout (120 s),
  unreadable or empty response, missing key, disabled provider.
- The built-in local stub remains as a fully offline option. Verified with
  a local mock HTTP server in unit tests (success, auth, rate limit,
  malformed, timeout, http-remote rejection, localhost allowed); no real
  provider call with a real key has been made yet — that test is the
  owner's, with his own key.

### Added — Portable Windows build (2026-12-08)

- Portable zip produced by CI alongside the installers as the
  `weavon-GUI-portable-windows` artifact (no release published;
  verified live in Windows build run #40, 2026-12-08):
  `weavon-GUI-<version>-portable-windows-x64-<commit>.zip` + matching
  `.zip.sha256`. Contents: `weavon-GUI.exe`, the Weavon sidecar as
  `weavon.exe`, the `weavon-gui.portable` marker file,
  `README-PORTABLE.md`, our + Weavon's licenses, and a `data/` folder.
  CI re-opens the zip, asserts every required file, verifies the
  checksum matches, and runs the extracted `weavon.exe --version`
  before uploading — the artifact is proven, not assumed.
- Portable mode: with the marker next to the exe, the database
  (settings, jobs/logs, presets, library, templates, workflows,
  watch folders, search index), `plugins/` + `plugin-policy.json`,
  and the WebView2 profile (`data/webview2/`) live in `data/` beside
  the executable instead of AppData/LocalAppData. Installed mode is
  unchanged. Deleting the marker switches the same copy back to
  AppData. Overrides: `WEAVON_GUI_PORTABLE=1|0`,
  `WEAVON_GUI_DATA_DIR=<path>`. Settings → Portable mode shows the
  active layout and data folder (Arabic + English).
- Read-only portable folder: falls back to the installed AppData
  folder for that run with a surfaced warning (startup log +
  Settings) instead of crashing or silently losing data.
- Honest limits (docs/PORTABLE.md): the WebView2 *runtime* is not
  bundled and must exist on the machine (only its profile is
  redirected); AI keys stay in the OS credential store; temp files
  use `%TEMP%`; single instance is shared with the installed copy,
  so portable + installed cannot run side by side; hotkey/tray work
  as before. Main window is now built in `setup()` from the same
  config (`create: false`) so portable runs can redirect the
  WebView2 profile; installed runs keep Tauri's default.
- Engine resolution now also checks plain `weavon.exe`/`weavon`
  next to the app exe — the name Tauri actually gives the sidecar
  once installed and in the portable zip (previously only the
  target-triple names were tried).
- Verified: 12 new unit tests (marker present/absent, env
  force on/off, explicit data dir, read-only fallback decision +
  warning, plain sidecar name, CI/docs wiring) — 233 core tests,
  frontend build, i18n 766/766, command contract 97/97, fmt/clippy
  clean. Pending Ahmed's Windows test: unzip on a clean-ish
  machine/USB, first run, data folder creation, WebView2 profile
  location, SmartScreen.

### Changed — Slate-blue OS icon (2026-12-08)

- OS icon (installer, taskbar, desktop, Windows Store set, `.ico` with
  16/24/32/48/64/128/256, `.icns`, all PNG sizes) and favicon
  recoloured at Ahmed's request after his Windows test: slate-blue
  document (`#475569`) with a light diagonal band (`#CBD5E1`) on a
  transparent background, replacing the white-tile design, so it reads
  on both dark and light backgrounds. Source `src/assets/logo-os.svg`
  updated; verified on one contact sheet at 128/64/32/16 px on dark
  and light backgrounds. The in-app theme-aware sidebar logo (black in
  light, white outline in dark) and the white-outline tray icon are
  unchanged. Windows may keep showing the previous icon from its icon
  cache until it refreshes.

### Changed — White-tile OS icon, sidebar tagline removed (2026-12-08)

- OS icon (installer, taskbar, desktop, Windows Store set, `.ico` with
  16/24/32/48/64/128/256, `.icns`, all PNG sizes) regenerated from the
  new source `src/assets/logo-os.svg`: the solid-black document mark
  with grey diagonal band, large (~90% of tile height), inside a
  sharp-cornered white square tile (design approved by Ahmed) so it
  stays readable on dark backgrounds. Verified on one contact sheet at
  128/64/48/32/24/16 px on black and white backgrounds. The favicon now
  uses the same white-tile design (dark browser themes). The in-app
  theme-aware logo and the white-outline tray icon are unchanged.
  Windows may show the previous icon from its icon cache until it
  refreshes; taskbar/desktop rendering and cache behaviour are pending
  a real Windows run.
- Removed the "Document workspace powered by Weavon" tagline under the
  app name in the sidebar, along with its now-unused `appTagline` i18n
  key (Arabic + English; parity kept). Weavon attribution remains in
  About, licenses, and docs.

### Added — System tray, close/minimize-to-tray, single instance (2026-12-08)

- System-tray icon (Tauri's built-in `tray-icon` feature, driven from
  Rust only — no JavaScript tray bindings or capability permissions).
  The icon is the tray variant of the app logo — solid black document,
  grey diagonal band, white outline — so it stays visible on both
  light and dark Windows taskbars. Left-click shows/focuses the
  window; right-click menu: Show/Hide window, Open Convert, Quit.
  Menu labels follow the app language (Arabic/English) and are rebuilt
  immediately when the language setting changes.
- Close-to-tray and minimize-to-tray are **opt-in** Settings toggles,
  both off by default: closing quits normally unless the user turns
  close-to-tray on. Hiding additionally requires a live tray icon —
  if tray creation ever fails, close/minimize keep their normal
  behaviour instead of trapping the user with an invisible app. The
  tray menu's Quit always exits for real, and the tray icon and the
  global hotkey (Ctrl+Alt+W) always bring the window back.
- Single instance via the official `tauri-plugin-single-instance`
  2.5.5 (Apache-2.0 OR MIT; desktop-only, Rust-side only, no frontend
  permissions; no new transitive crates): launching the app again
  focuses the running window instead of opening a duplicate, and file
  arguments (Explorer "Open with" / the `.md` association) are
  forwarded to it and opened like dropped files. First-launch file
  arguments are honoured the same way. Only paths that are real files
  are opened; flags and stale paths are ignored.
- Verified: unit tests for the close/minimize decisions (defaults,
  opt-in, tray-missing fallback), tray labels, launch-argument
  extraction, and settings persistence (including pre-tray settings),
  frontend build, i18n parity, cargo-deny license check. The actual
  tray icon, menu, and second-launch behaviour on Windows still need
  a real run — not yet verified.

### Added — Windows global hotkey: show/hide window (2026-12-08)

- Global hotkey toggles the main window from anywhere in Windows:
  press to show/focus (unminimizing if needed), press again while the
  window is focused to hide it. Default `Ctrl+Alt+W` (not reserved by
  Windows, not a common editor/browser combination), configurable and
  enable/disable-able in Settings, persisted in the existing settings
  store, re-registered immediately on change (no restart).
- Validation in the core crate: one main key, Ctrl or Alt required,
  Windows/Command key rejected, Windows-reserved combinations
  (Ctrl+Alt+Delete, Alt+Tab, Alt+F4, Alt+Space, …) rejected with a
  clear message. If another app already owns the combination, the OS
  registration failure is shown in Settings (and toasted at startup),
  the previous working shortcut stays registered, and the rejected
  change is not saved.
- Implemented with the official `tauri-plugin-global-shortcut` 2.4.1
  (Apache-2.0 OR MIT; desktop-only target, so Android is unaffected),
  registered from Rust only: no JavaScript bindings and no
  global-shortcut capability permissions are granted to the frontend.
  (A tray icon followed in the same release cycle — see above.)
- Verified: unit tests for parsing/validation/normalization and
  settings persistence (including loading pre-hotkey settings),
  frontend build, i18n parity, cargo-deny license check. The actual
  keypress on Windows still needs a real run — not yet verified.

### Added — Inspect extras: structure, links & assets, extraction (2026-12-08)

- Inspect page now shows everything the pinned engine's `inspect --json`
  actually emits and the UI previously dropped: mode, project config,
  element counts (blocks/inlines/headings/tables/code blocks/images/
  links), metadata keys, extensions, and the leveled outline (H1/H2/…).
- New **Links & assets** card: every link and image from the engine's
  JSON AST (all input formats), with local file targets checked for
  existence relative to the document folder and `#anchor` targets
  checked against identifiers in the document. External, `mailto:` and
  other-scheme targets are listed as **unchecked** — the app makes no
  network calls (the engine's `--allow-network` is forbidden by the
  security allowlist and there is no HTTP client), so no external
  reachability is claimed. `data:` images are reported as embedded.
- **Extract assets**: copies embedded/referenced media into a folder
  the user chooses via the engine's `--extract-media` (with
  `--resource-path` pointed at the document folder, without which the
  engine resolves relative media from the process CWD and silently
  copies nothing — verified against v0.3.0). Extracted files are
  listed with sizes; engine warnings (e.g. a referenced image that is
  missing) are shown, not hidden. The document is not modified.
- Verified: unit tests (AST classification incl. Arabic anchor and
  percent-encoded image path) and a real-engine integration test
  (Arabic Markdown with broken local/anchor/image targets, extraction
  of the real image, missing-image warning). Windows GUI behaviour
  still needs a real run.

### Added — PDF page numbers (2026-12-08)

- Convert page: optional page numbers for PDF output, using the
  engine's `--pdf-bates=SPEC` (verified against pinned Weavon v0.3.0).
  The engine stamps sequential numbers at the fixed bottom-right
  corner; SPEC is a prefix plus a trailing integer (the first page's
  number, zero-pad width from its digit count). Styles offered:
  number only (`1`), `Page 1`, Arabic label (`صفحة 1`, needs the
  engine Arabic font), zero-padded (`001`), with a start-at number
  (1–999999) and an approximate preview. No position or total-pages
  (`1 / N`) control is faked — the engine has neither (a spec like
  `1 / 8` increments the trailing 8), and Arabic-Indic digits are
  rejected by the engine.
- PDF output + embedded engine only: the engine rejects the flag for
  HTML/DOCX/EPUB (exit 6; EPUB/HTML reflow has no fixed pages), so the
  control is disabled with a note for non-PDF formats and the backend
  fails such requests before spawning. Page numbers combine with the
  watermark in one conversion (verified). Saved in presets.
- Verified: unit tests (allowlist/spec/argv), integration tests
  against the real engine (multi-page PDF with watermark + `Page 5…`
  numbering checked per page via `pdftotext` where available;
  non-PDF/bad-start rejection). Windows GUI behaviour still needs a
  real run.

### Added — PDF watermark (2026-12-08)

- Convert page: optional text watermark for PDF output, using the
  engine's `--pdf-watermark=TEXT` (verified against pinned Weavon
  v0.3.0). The engine stamps a centered diagonal in light gray at low
  opacity on every page and offers no opacity/position/size/rotation/
  color options, so the UI exposes only the text (max 60 characters)
  with an approximate preview — no fake style controls.
- The control is disabled with an explanation for non-PDF output
  formats (the engine rejects the flag there); requesting a watermark
  implies the embedded PDF engine. Watermark text is saved in presets.
- Arabic watermark text is shaped correctly only when the engine's
  Arabic font is installed (`weavon setup --fonts arabic`); without it
  the PDF shows `?` and the engine logs `W_PDF_GLYPH_MISSING`. The UI
  warns when Arabic script is typed. Stamping an existing PDF by
  converting PDF→PDF re-renders the document (layout is not preserved)
  and is not presented as a layout-preserving stamp.
- Verified: unit tests (allowlist, text validation, argv), integration
  tests against the real engine (watermarked PDF contains the engine's
  watermark ExtGState; non-PDF/empty requests fail before spawning),
  and `pdftotext`/content-stream checks on a 10-page sample (stamp on
  all 10 pages). Windows GUI behaviour still needs a real run.

### Added — OCR guided setup (2026-12-08)

- OCR page now guides one-time local Tesseract setup when no engine is
  found: copyable `winget install -e --id UB-Mannheim.TesseractOCR`
  command, link to the UB Mannheim installer page (tick Arabic +
  English language data), and a "Check again" button — no app restart
  needed. Nothing is bundled and no document leaves the device; the
  Weavon engine has no built-in OCR (external `--ocr CMD` only), so a
  zero-install OCR is not possible without shipping a third-party
  engine binary, which is deliberately not done.
- Detection also checks the common Windows Tesseract install folders
  (`Program Files\Tesseract-OCR`, `Program Files (x86)\Tesseract-OCR`,
  `%LOCALAPPDATA%\Programs\Tesseract-OCR`), not just `PATH`, and shows
  the detected engine path, version and installed languages.
- Language is now a selector built from the installed tessdata
  (Arabic + English combined when both are present, the default);
  compound specs like `ara+eng` are validated per language (previously
  rejected despite being documented). A hint appears when Arabic data
  is missing. Run controls are disabled with a reason while no engine
  is installed.
- Verified with unit tests plus a fake-`tesseract` end-to-end test
  (detection, `--version`/`--list-langs` parsing, compound-language
  invocation); real Tesseract OCR still needs a Windows run.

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
  artifact `weavon-GUI-windows` 15.8 MB. (Historical note; CI has run
  green on `main` since, including the v0.1.0 release build.)

### Deferred (evaluated, not implemented)

- Semantic search (no verified local embedding path).
- Text-to-speech / translation (no engine available).
- PDF compression/encryption (no engine flag and no local tool).

[Unreleased]: https://github.com/el3ssal/weavon-GUI/compare/v0.2.2...HEAD
[0.2.2]: https://github.com/el3ssal/weavon-GUI/releases/tag/v0.2.2
[0.2.1]: https://github.com/el3ssal/weavon-GUI/releases/tag/v0.2.1
[0.2.0]: https://github.com/el3ssal/weavon-GUI/releases/tag/v0.2.0
[0.1.0]: https://github.com/el3ssal/weavon-GUI/releases/tag/v0.1.0
