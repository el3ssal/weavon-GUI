# Roadmap

> Status 2026-12-11. "Done" means implemented and backend-tested (Rust
> tests pass); the owner also ran the installed app on his Windows PC on
> 2026-12-08 (conversions/OCR/chunk succeeded, hotkey active, real-key AI
> verified). The first public release, v0.1.0, was published on
> 2026-12-11 (unsigned; see `README.md` Install).

## Done (Phases 0–4)

- [x] **Phase 0 — Foundation.** Tauri 2 + React/TS scaffold, Weavon v0.2.0
  audit + pinning, adapter, capability registry, SQLite store, job manager,
  security module, Windows CI (green).
- [x] **Phase 1 — Core daily workflow.** Convert Studio, Reader, Compare,
  Chunk, Inspect/Lint/Format, History, Command Palette.
- [x] **Phase 2 — Productivity + Windows.** Markdown editor, library,
  templates, merge/split, watch folders, workflow builder, backup/restore,
  Explorer context menu + Send To, NSIS template.
- [x] **Phase 3 — Intelligent and publishing tools.** OCR adapter, citations,
  regex tools, metadata tools, sanitization, repo-to-document, FTS5 search,
  AI review (keyring + OpenAI-compatible providers + offline stub), publishing + print preview.
- [x] **Phase 4 — Mobile and ecosystem (core level).** Shared-core readiness
  review, Android architecture spike, minimal shell scaffolding, share/scan/
  transfer/reader at protocol level, plugin permission model + prototype.

## Done — 2026-12-08

- [x] **App icon.** Custom logo (solid black in light mode, white outline
  in dark in-app; OS icon = slate-blue document, light diagonal band,
  transparent background, approved 8 Dec 2026), full OS icon set,
  slate favicon.
  Sidebar tagline under the app name removed (Weavon attribution kept in
  About/licenses).
- [x] **Drag and drop.** Drop files anywhere on the window; routing follows
  the current page (Convert / Library / Compare / Editor / Reader).
- [x] **Reader find.** `Ctrl+F` with highlighting and match navigation in
  Preview and Source.
- [x] **Compare navigation + export.** Step through changes, richer
  summary (blocks/words from engine `--stats`), Markdown/text report export.
- [x] **PDF watermark.** Convert-page text watermark for PDF output via
  the engine's `--pdf-watermark=TEXT` (fixed centered diagonal style —
  no opacity/position/size/rotation/color controls exist in the engine,
  so none are faked in the UI); disabled with a note for non-PDF
  formats; Arabic-font warning. Backend/integration-tested; Windows GUI
  run pending.
- [x] **PDF page numbers.** Convert-page page numbers for PDF output
  via the engine's `--pdf-bates=SPEC` (fixed bottom-right; styles
  `1` / `Page 1` / `صفحة 1` / `001` + start-at; no position or
  total-pages option exists, so none is faked); disabled with a note
  for non-PDF formats; combines with the watermark; saved in presets.
  Backend/integration-tested; Windows GUI run pending.
- [x] **OCR guided setup.** Local Tesseract detection on `PATH` + common
  Windows install folders, installed-language selector (Arabic+English
  default when present), copyable winget command + installer link +
  recheck when absent. Zero-install OCR is not possible: Weavon has no
  built-in OCR and bundling a third-party engine binary is deliberately
  avoided. Real-engine run pending Windows verification.

- [x] **Windows global hotkey.** Show/focus ↔ hide toggle from anywhere
  (default `Ctrl+Alt+W`, configurable + enable/disable in Settings,
  persisted, re-registered without restart; invalid/reserved/conflicting
  combinations rejected or reported, previous shortcut kept). Official
  `tauri-plugin-global-shortcut` (Apache-2.0 OR MIT), Rust-side only, no
  frontend permissions. Unit-tested parsing/validation/persistence;
  actual Windows keypress pending a real run.
- [x] **System tray + single instance.** Tray icon (logo variant with
  white outline, visible on light/dark taskbars; left-click
  show/focus, right-click Show/Hide + Open Convert + Quit, labels
  rebuilt on language change), opt-in close-to-tray/minimize-to-tray
  (both default off; hiding requires a live tray; tray Quit always
  exits), and single instance via official
  `tauri-plugin-single-instance` (Apache-2.0 OR MIT, desktop-only,
  Rust-side only) forwarding Explorer file arguments to the running
  window. Unit-tested decisions/labels/argv/settings; actual Windows
  tray behaviour pending a real run.
- [x] **Inspect extras.** Rich inspect output (mode/config/counts/
  metadata keys/extensions/leveled outline), links & assets inventory
  from the engine JSON AST with local-file + anchor checking (external
  links listed unchecked — no network calls by design), and asset
  extraction via `--extract-media` into a user-chosen folder.
  Backend/integration-tested; Windows GUI run pending.

- [x] **Portable Windows build.** CI produces a portable zip
  (`weavon-GUI-portable-windows` artifact + SHA-256 file) next to the
  installers: app exe + `weavon.exe` sidecar + licenses +
  `weavon-gui.portable` marker + README. Marker = data (DB/settings,
  plugins, WebView2 profile) in `data/` next to the exe; read-only
  folder falls back to AppData with a surfaced warning; env
  overrides for testing. CI verifies zip contents, checksum and the
  extracted engine version. WebView2 runtime not bundled (documented
  in docs/PORTABLE.md). Unit-tested; USB/clean-machine run pending
  Ahmed's Windows test.

## Next — verification (required before any release)

- [x] **Windows CI.** The 129 Tauri commands and the NSIS template compile
  and package in CI (`.exe` + `.msi` + portable zip, engine SHA-256
  verified); green on `main`.
- [x] **First GUI launch on Windows.** The owner installed the CI build
  and ran it on 2026-12-08: conversions, OCR and chunk jobs succeeded in
  History, the global hotkey was active, Tesseract was detected, and AI
  review worked with a real provider key.
- [x] **Screenshots.** Real screenshots (EN/AR × dark/light) captured from
  the owner's Windows run and used on the project website. Never
  fabricated.
- [x] **First public release.** v0.1.0 published 2026-12-11 with
  SHA256SUMS.txt checksums and install/upgrade/uninstall instructions
  in `README.md`.

## Next — open-source readiness (in progress, this branch)

- [x] Open-source docs (CONTRIBUTING, CODE_OF_CONDUCT, SECURITY, CHANGELOG,
  ROADMAP, SUPPORT, issue/PR templates, CODEOWNERS).
- [x] **License decision (owner).** MIT OR Apache-2.0 (dual), license
  files at the repo root and bundled in the installer; engine license
  files bundled via `bundle.resources`.
- [x] **Going public (owner).** The repository is public permanently,
  with branch protection on `main` (PR + green Windows CI required).
- [ ] **Final workflow config documentation.** (CI strategy step 10.)

## Done — 2026-12-10 (engine hardening A1)

- [x] **Engine spawn gate.** All engine invocations validate against the
  allowlist inside `Engine::command` (the `redact --dry-run` /
  `--scrub-metadata` bypass is closed; both flags are allowlisted),
  value-bearing flags are restricted (`--compat=native`,
  `--pdf-engine=embedded`, `--diagnostics=json|sarif`,
  `--profile pii|secrets|metadata|all`), and hardening flags are appended
  per command category from a matrix verified live against v0.3.0
  (convert/build: `--compat=native --no-config --offline
  --diagnostics=json`; lint: compat + no-config + diagnostics, never
  `--offline`; chunk/diff/inspect/fmt/init/redact/doctor: compat only).
- [x] **Offline by default.** Settings toggle "Allow the engine to use
  the network" (default off) drops `--offline` for convert/build only;
  `--allow-network` stays forbidden. The policy reaches the live job
  worker on save, no restart.
- [x] **Absolute paths + explicit CWD.** Submit/ops boundaries absolutize
  inputs/outputs; the engine runs in the input document's folder so
  relative resources resolve (verified with a relative-image PDF test).
- [x] **Truncation surfaced.** 8 MiB capture-cap truncation fails parser
  paths explicitly and is reported in job logs/errors and ops results
  instead of being silently dropped.
- [x] **Shared argv builders** for convert/chunk/build/render across
  jobs, workflows and documents; diagnostics JSON rendered as readable
  `severity[CODE]: message` lines in logs/errors.

## Later — evaluated, not scheduled

- Semantic search (needs a verified local embedding path).
- Text-to-speech / translation (needs a verified engine).
- PDF compression/encryption (needs a verified tool or engine flag).
- Android app (needs the engine-on-Android decision: library binding vs
  engine-less v1 vs remote engine — see `docs/ANDROID_ARCHITECTURE.md` — plus
  a real device for verification).
- WinGet / Chocolatey / Scoop / Microsoft Store distribution (after the first
  verified public release).
- Product Hunt, Show HN, and launch posts (drafts only; the owner
  approves every publication). The website is live:
  https://el3ssal.github.io/weavon-GUI/
