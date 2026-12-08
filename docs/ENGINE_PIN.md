# Engine Pin — Weavon v0.3.0

**Pinned version:** Weavon **0.3.0** (released 2026-12-07; announced upstream
in el3ssal/weavon-GUI issue #3 by dvgyl)
**Upstream:** https://github.com/weavon/weavon
**License:** MIT OR Apache-2.0 (dual)
**Previous pin:** v0.2.0 (2026-12-04) — superseded by this bump; see the
v0.3.0 section in `docs/ENGINE_AUDIT.md` for the re-verification evidence.

## SHA-256 (from the official release `SHA256SUMS.txt`, verified 2026-12-07)

| Asset | SHA-256 |
|---|---|
| `weavon-v0.3.0-x86_64-pc-windows-msvc.zip` (6,715,637 B) | `489b347f1c4f491e0e9ed57233ed7da7e370b9ecca9f497ec75b83f7fedd6361` |
| `weavon-v0.3.0-x86_64-unknown-linux-gnu.tar.gz` (6,517,499 B) | `ffe74a7d08e9ecf68b7690189ff8c11e1626b6caf279608a3a511109e9991712` |

Both archives were downloaded on 2026-12-07 and their hashes verified to
match the official `SHA256SUMS.txt` before extraction. The extracted Linux
binary (`src-tauri/binaries/weavon-x86_64-unknown-linux-gnu`, fetched at
setup, not committed) has SHA-256
`b9dedf2d1c8a2881eac8dd7607bc90b0788c0fbb023442743158e9624cbf41a5`
(the tarball hash and the extracted-file hash are different values by nature).

## How the binary is obtained

- **Dev (Linux):** fetched by `scripts/fetch-engine.sh` into
  `src-tauri/binaries/` (see its README). The adapter resolves the engine
  as: `WEAVON_GUI_ENGINE_PATH` env var → sidecar matching the host triple →
  `weavon` on `PATH`.
- **Windows packaging:** the GitHub Actions workflow (`.github/workflows/windows.yml`)
  downloads the pinned Windows zip from the release, verifies its SHA-256
  against the table above, extracts `weavon.exe`, and bundles it as the app
  sidecar. The build FAILS if the hash does not match.
  **Known blocker (2026-12-07):** `windows.yml` still pins v0.2.0
  (`WEAVON_VERSION: "0.2.0"` and the old Windows SHA-256) because the
  GitHub App used to push here lacks the `workflows` write permission.
  CI therefore still downloads v0.2.0 while the app expects v0.3.0 —
  do not merge the v0.3.0 bump until those two lines are updated and CI
  is green with v0.3.0.
- **Never** download a different version, and never run `weavon` from an
  unverified source. A version bump requires updating this file, the
  capability allowlist, and the audit notes — together.

## Verified capability surface (v0.3.0, by running the binary, 2026-12-07)

- `--version` → `weavon 0.3.0 (compatible with Pandoc 3.14)`, Features
  `+server +lua`. (v0.2.0 printed version and compat note on two lines;
  the parser accepts both.)
- Pandoc baseline is now **3.14**. `--compat=pandoc-3.13` still works as an
  alias (verified), `--compat=native` unchanged. The adapter still allows
  ONLY `--compat=native`.
- `--list-input-formats`: **56** formats (v0.2.0: 54);
  `--list-output-formats`: **83** formats (unchanged).
- All 64 allowlisted flags from the v0.2.0 pin are still present in the
  v0.3.0 `--help-all` / subcommand help surface. No flag was added to or
  removed from the allowlist in this bump.
- Subcommands now grouped under category headers in `--help`
  (Convert / Check and compare / AI and retrieval / Project and setup /
  Servers). New since v0.2.0: `merge` (mail merge), `audit`
  (loss reporting), `setup`, `completions`, `git-setup`. The capability
  parser skips category headers.
- `doctor` output reworded (mode/lua/server lines added); the
  `pdf engines:` section and `embedded: built-in (pure Rust)` are unchanged.
- Arabic/RTL: with an Arabic font installed (`weavon setup --fonts arabic`
  installs DroidNaskh, SHA-256 verified by the engine), an Arabic Markdown
  document converted to PDF via `--pdf-engine=embedded` and extracted back
  with `weavon extract` round-trips with correct shaping, logical order,
  and mixed RTL/LTR + numbers. **Without** an Arabic font the embedded
  engine emits `W_PDF_GLYPH_MISSING` and the PDF shows `?` — the app must
  not promise Arabic PDF output until font provisioning is handled.
- New flags verified present in `--help-all` but **NOT** allowlisted or
  exposed in the UI yet (follow-up):
  `--pdf-prepend=FILE`, `--pdf-append=FILE`,
  `--loss-report[=human|json|sarif]`, `--loss-report-file=PATH`, and
  `redact --verify` (help-verified only). `--pdf-watermark=TEXT` was
  allowlisted and exposed in the Convert UI on 2026-12-08 after
  re-verification: PDF output + embedded engine only (other formats
  exit 6), fixed centered diagonal style (45°, light gray, `/ca 0.16`,
  no style options), empty text rejected by the engine, Arabic text
  shaped correctly only with the Arabic font installed (otherwise
  `W_PDF_GLYPH_MISSING` and `?` glyphs). `--pdf-bates=SPEC` was
  allowlisted and exposed as PDF page numbers on 2026-12-08 after
  re-verification: SPEC is a prefix plus a trailing integer (first
  page's number; digit count = zero-pad width; 9 → 10), stamped fixed
  bottom-right, PDF + embedded engine only (HTML/DOCX/EPUB exit 6),
  combinable with `--pdf-watermark`, no total-pages placeholder
  (`1 / 8` increments the 8), Arabic-Indic digits rejected, Arabic
  prefix (`صفحة 1`) shaped correctly with the Arabic font installed.
  The allowlist accepts only the spec shapes the UI can produce
  (`1`, `Page 1`, `صفحة 1`, `001`).
- **No built-in OCR** (unchanged): `extract --ocr CMD` delegates to an
  external command; `chunk` has no `--ocr` flag. TikZ remains external.
- **No PDF compression/encryption flags** (unchanged, re-verified).
- **No `reader` subcommand** (unchanged).

## Verified flag allowlist (v0.3.0 only — the adapter may pass ONLY these)

Conversion: `-f/--from`, `-t/--to`, `-o/--output`, `--standalone`,
`--toc/--table-of-contents`, `--toc-depth`, `--metadata`, `--template`,
`--pdf-engine=embedded` (only value allowed), `--pdf-preset`,
`--pdf-standard`, `--pdf-watermark=TEXT` (PDF output + embedded engine
only; text validated, max 60 chars), `--pdf-bates=SPEC` (PDF page
numbers, PDF + embedded only; spec restricted to UI-producible shapes),
`--self-contained`, `--embed-resources`, `--resource-path`,
`--extract-media`, `--number-sections`, `--wrap`, `--eol`, `--dpi`,
`--citeproc`, `--reference-doc`, `--sandbox`, `--offline`, `--output-dir`.
Native: `--compat=native` (default; never silently switch to a pandoc-*
compat mode), `--diagnostics`, `--clean`, `--main-content`, `--profile`,
`--config` (only with `--trust-config` NEVER enabled automatically),
`--print-config`, `--no-config`, `--keep-going`, `--emit-llms-txt`,
`--math-svg`.
**Forbidden:** `--filter`, `--lua-filter` (no auto-run of untrusted code),
`--request-header`, `--no-check-certificate`, `--trust-config`, `--ocr`,
`--allow-network`. Anything not on this list must be added deliberately
with a test, never by parsing `--help` output.

Full audit: `docs/ENGINE_AUDIT.md`.
