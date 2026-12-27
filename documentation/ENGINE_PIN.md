# Engine Pin — Weavon v0.3.2

**Pinned version:** Weavon **0.3.2** (released 2026-12-22). This is the
source pin; the published weavon-GUI v0.2.0 download still bundles
v0.3.1 until the next GUI release.
**Upstream:** https://github.com/weavon/weavon
**License:** MIT OR Apache-2.0 (dual)
**Previous pin:** v0.3.1 (2026-12-13) — superseded by this bump; see the
v0.3.2 section in `documentation/ENGINE_AUDIT.md` for the re-verification
evidence. Historical v0.3.1/v0.3.0 notes below stay labelled as such.

## SHA-256 (from the official release `SHA256SUMS.txt`, verified 2026-12-27)

| Asset | SHA-256 |
|---|---|
| `weavon-v0.3.2-x86_64-pc-windows-msvc.zip` (8,762,020 B) | `92f5db52bcf80481eea0c924f81c9cc408882e97c93b972f79776dee196345d9` |
| `weavon-v0.3.2-x86_64-unknown-linux-gnu.tar.gz` (8,689,673 B) | `848363283791c439af92ecd895d13e401e6d53badca9bec8fd862354977c728b` |

Both archives were downloaded on 2026-12-27 and their hashes verified to
match the official `SHA256SUMS.txt` before extraction (`sha256sum --check`
OK for both). The extracted Linux binary
(`src-tauri/binaries/weavon-x86_64-unknown-linux-gnu`, fetched at setup,
not committed) has SHA-256 `69d518d008429d4a093ebac0de3c18f8535b58e617420b37755059476100c064`; the extracted Windows `weavon.exe`
(15,788,544 B) has SHA-256 `ee5f9fedb28e612a6d44e589662a74868643c1d76f61d5fab8bedfbe1d4a117d` (archive and extracted-file hashes are
different values by nature). The archives ship `LICENSE-MIT`,
`LICENSE-APACHE`, `THIRD_PARTY_LICENSES.html`, `THIRD_PARTY_NOTICES.md`
and `third_party/licences/*`; the first four are staged into the
installer exactly as before (the notices/licenses changed with the
engine and are re-staged from the verified archive, never edited).

## How the binary is obtained

- **Dev (Linux):** fetched by `scripts/fetch-engine.sh` into
  `src-tauri/binaries/` (see its README). The adapter resolves the engine
  as: `WEAVON_GUI_ENGINE_PATH` env var → `weavon.exe`/`weavon` next to the
  app executable (the installed/portable sidecar name, triple suffix
  stripped) → sidecar matching the host triple (next to the exe, in
  `resources/binaries/`, or in a dev checkout's `src-tauri/binaries/`) →
  `weavon` on `PATH`.
- **Windows packaging:** the GitHub Actions workflow (`.github/workflows/windows.yml`)
  downloads the pinned Windows zip from the release, verifies its SHA-256
  against the table above, extracts `weavon.exe`, and bundles it as the app
  sidecar. The build FAILS if the hash does not match. CI pins v0.3.2
  (`WEAVON_VERSION: "0.3.2"` + the Windows SHA-256 above); workflow
  edits need the browser (the GitHub App cannot edit
  `.github/workflows/`).
- **Never** download a different version, and never run `weavon` from an
  unverified source. A version bump requires updating this file, the
  capability allowlist, and the audit notes — together.

## Verified capability surface (v0.3.2 re-verified 2026-12-27; older notes labelled)

- `--version` → `weavon 0.3.2 (compatible with Pandoc 3.14)`, Features
  `+server +lua +pdf-edit +office-edit +index`. Format counts unchanged:
  56 input / 83 output. All 98 allowlisted long flags are still present
  in the `--help-all` / subcommand help surface (checked mechanically
  against `ALLOWED_LONG_FLAGS`); no flag was removed or renamed, so the
  allowlist itself is unchanged. New upstream surfaces (`edit`, `pdf`,
  `check --checks injection`, `preflight`, `index`/`grep`/`read`) are
  NOT allowlisted or exposed yet — later batches, deliberately.
- Citation containment: a folder build reads front-matter
  `bibliography`/`csl` only from the project, the input folders,
  `--resource-path` folders and data folders (outside path stops the
  file, verified live). Files named by `--bibliography`/`--csl`
  options stay readable; the citations render now also names each
  picked bibliography/CSL folder via `--resource-path=<dir>` so it
  holds under the same rule.
- Symlink outputs: `extract`/`chunk`/`diff`/`redact -o` refuse a
  symbolic-link output (exit 6, verified live), but plain convert
  still follows one and blocks on a FIFO. `validate_output_path`
  therefore refuses symlink and non-regular outputs uniformly,
  before any spawn; a regular existing output may still be
  overwritten.
- Upstream issue #603 (open in v0.3.2, verified live): a hard line
  break after a `data:` URI image becomes a bare `\\` LaTeX line
  that stops XeLaTeX. `latex_guard` rewrites that line to
  `\strut \\` (the Pandoc shape) after LaTeX conversions whose
  input carries a `data:` URI; remove when the pin fixes #603.
- Scanned-PDF diagnostic message changed shape ("Page N has images
  and no text…" vs "ScannedPageNeedsOcr: page N contains…");
  `scanned_pages_from_diagnostics` now matches case-insensitively
  (caught by the real-binary integration suite).
- `doctor` gained mode/lua/server/features lines; the
  `pdf engines:` / `embedded: built-in (pure Rust)` lines the parser
  relies on are unchanged (core suite green against the binary).

### v0.3.1 notes (2026-12-16)

- `--version` → `weavon 0.3.1 (compatible with Pandoc 3.14)`, Features
  `+server +lua`. Format counts unchanged: 56 input / 83 output.
  97 of the 98 allowlisted long flags still exist in the
  `--help-all`/subcommand surface; the exception is
  `--trust-config`, **removed upstream in v0.3.1** (exit 6, hint to
  `weavon trust` or `--config PATH`). Project-build trust now rides
  solely on `--config=<abs>` built from a recorded grant (verified
  live: book build with `--config` succeeds; a discovered config
  with dangerous keys still refuses, exit 6). `--variable` joined
  the allowlist restricted to two PDF keys (below), so the total
  stays 98 long + 7 short.
- PDF footnotes are page-bottom by default in native mode;
  `--variable=pdf-notes=endnotes` reverts to a closing section
  (both verified live, exposed as a Convert option).
- Embedded-PDF image budget: default 256 MiB of stored image
  bytes, no silent downscale; `--variable=pdf-max-image-mib=N`
  (1..4096) sets it — over-budget images become alt text with
  `W_PDF_IMAGE_FALLBACK` (verified live with a 6.7 MB PNG at
  N=1 vs the default; exposed as a Convert option).
- Per-glyph font fallback: Arabic PDF now renders WITHOUT the
  optional font pack — the engine embeds NotoSansArabic
  (verified: no `W_PDF_GLYPH_MISSING`, extract round-trips the
  Arabic text, embedded subsets are NotoSansArabic + Arimo).
  The DroidNaskh pack is now an optional typeface choice.
- Raw HTML blocks lay out in embedded PDF (verified live);
  inline-code/table-cell CSS comes with the engine.
- Quarto path verified in pandoc drop-in mode (argv0 `pandoc`):
  `+RTS -N -RTS` is accepted and `init.lua` loads from
  `--data-dir` — the #142/#143 fixes are in 0.3.1. (In native
  `weavon` mode `+RTS` is still an unknown option.)
- `--fail-on` defaults unchanged in 0.3.1 (lint `warning`, audit
  `dropped`, from `--help`); the default-to-`error` change seen
  on upstream main is post-0.3.1 and not in this pin.

- `--version` → `weavon 0.3.0 (compatible with Pandoc 3.14)`, Features
  `+server +lua`. (v0.2.0 printed version and compat note on two lines;
  the parser accepts both.)
- Pandoc baseline is now **3.14**. `--compat=pandoc-3.13` still works as an
  alias (verified), `--compat=native` unchanged. The adapter still allows
  ONLY `--compat=native`.
- `--list-input-formats`: **56** formats (v0.2.0: 54);
  `--list-output-formats`: **83** formats (unchanged).
- All allowlisted flags from the v0.2.0 pin are still present in the
  v0.3.0 `--help-all` / subcommand help surface. The allowlist is now
  **98 long flags + 7 short flags + 5 forbidden**: 66 long flags as of
  the v0.3.0 bump, plus `--dry-run` and `--scrub-metadata` added
  2026-12-10 (A1) after live verification — `metadata.rs` had been
  running them outside the allowlist — plus `--fonts`,
  `--data-dir` and `--fail-if-warnings` added 2026-12-10 (B, guided
  Arabic font setup), plus `--loss-report` and `--format` added
  2026-12-10 (C, advanced convert options + audit/loss-report),
  plus `--report`, `--verify`, `--term`, `--pattern`,
  `--ignore-case` and `--exit-code` added 2026-12-10 (D, deep
  redact/diff/lint/fmt/inspect), plus `--clean-markup`,
  `--no-cache` and `--ocr` added 2026-12-10 (item 8, extract/PDF
  reader/llms.txt; `--ocr` is the shape-locked exception below),
  plus `--data`, `--data-format`, `--sheet`, `--range`,
  `--filename`, `--css` and `--strict` added 2026-12-10 (item 9,
  mail merge), plus `--target`, `--cache-dir`, `--clean-output`,
  `--verbose` and `--trust-config` added 2026-12-10 (item 10,
  project build; `--trust-config` left the forbidden list as a
  build-category-only flag gated on a recorded, content-bound
  trust grant — see below), plus `--interval` and `--port` added
  2026-12-10 (item 11, live watch/preview; both value-restricted),
  plus `--resolve-citations` and `--citations-lockfile` added
  2026-12-10 (item 12, deep citeproc; value-restricted),
  all after live verification (see below).
  Value-bearing flags are restricted: `--compat=native` only,
  `--pdf-engine=embedded` only, `--diagnostics=json|sarif` only (the
  `=value` form is required), `--profile` only
  `pii|secrets|metadata|all`, `--fonts` only `list|arabic`,
  `--data-dir=<absolute path>` only, `--fail-if-warnings` bare or
  `=true` only, and (C) `--pdf-preset=article|report|book|letter|
  resume|slides`, `--pdf-standard=a-2b|a-2u|ua-1`, `--toc-depth=1..6`,
  `--wrap=auto|none|preserve`, `--eol=lf|crlf|native`,
  `--dpi=<1..10000>`, `--loss-report=json` only, `--format=json` only
  (audit), `--fail-on` restricted per command, `--metadata=key=value`
  with identifier keys, `--reference-doc=<absolute .docx|.pptx|.odt>`,
  and `--embed-resources`/`--number-sections`/`--math-svg`/
  `--self-contained` bare or `=true` only.
- Subcommands now grouped under category headers in `--help`
  (Convert / Check and compare / AI and retrieval / Project and setup /
  Servers). New since v0.2.0: `merge` (mail merge) and `audit`
  (loss reporting) — `setup`, `completions` and `git-setup` already
  existed in v0.2.0. The capability
  parser skips category headers.
- `doctor` output reworded (mode/lua/server lines added); the
  `pdf engines:` section and `embedded: built-in (pure Rust)` are unchanged.
- Arabic/RTL: with an Arabic font installed (`weavon setup --fonts arabic`
  installs DroidNaskh, SHA-256 verified by the engine), an Arabic Markdown
  document converted to PDF via `--pdf-engine=embedded` and extracted back
  with `weavon extract` round-trips with correct shaping, logical order,
  and mixed RTL/LTR + numbers. **Without** an Arabic font the embedded
  engine emits `W_PDF_GLYPH_MISSING` and the PDF shows `?`. Font
  provisioning is now guided in-app (B, 2026-12-10): Settings →
  "Arabic font for PDF" probes `setup --fonts list --dir
  <data_dir>/fonts`, installs via one explicitly consented download
  or an offline `--from DIR` folder (engine SHA-256 verification
  either way; missing/mismatched file exits 4 and installs nothing;
  a corrupt installed file probes as `[not installed]`), and the
  spawn gate appends `--data-dir=<resolved data dir>` to every
  convert/build so the pack under `<data_dir>/fonts` is actually
  found (portable runs keep it next to the exe). The download is
  `DroidNaskh-Regular.ttf`, 91,340 bytes, Apache-2.0, from a
  commit-pinned `raw.githubusercontent.com/google/fonts` URL;
  `WEAVON_OFFLINE=1` makes the engine refuse it (exit 61) — `setup`
  itself rejects `--offline`/`--no-config` (exit 6) but accepts
  `--compat=native`. Convert also exposes `--fail-if-warnings` for
  PDF: any warning then fails the conversion (exit 3, no output
  written) instead of producing a glyph-less PDF.
- New flags verified present in `--help-all` but **NOT** allowlisted or
  exposed in the UI yet (follow-up):
  `--pdf-prepend=FILE`, `--pdf-append=FILE`,
  `--loss-report-file=PATH`. (`redact --verify` was allowlisted
  and exposed 2026-12-10 (D) after live verification.) `--loss-report=json` and the `audit` subcommand were
  allowlisted and exposed 2026-12-10 (C) after live verification:
  audit writes one JSON object to stdout (`summary` + `events`,
  fidelity score), `--fail-on` defaults to `dropped` (exit 1) and
  this app passes `never` so it never blocks a conversion; audit
  accepts `--compat=native` only from the hardening set
  (`--no-config`/`--offline`/`--diagnostics` exit 6) and its argv
  category rejects every other flag. Convert `--loss-report=json`
  writes the same schema as one stderr line before the diagnostics
  JSON array and never changes the exit code. Advanced convert
  options verified the same day: `--pdf-preset`/`--pdf-standard`
  (PDF only in this app; the engine ignores them elsewhere),
  `--toc-depth` 1–6, `--number-sections`, `--embed-resources`
  (HTML; inlines local images as data URIs — `--self-contained` is
  deprecated upstream and warns), `--math-svg` (HTML),
  `--wrap`/`--eol`/`--dpi` (integer > 0), `--reference-doc`
  (styles docx/pptx/odt output, silently ignored elsewhere, so the
  app requires the extension to match), and `--metadata=key=value`
  (malformed pairs and duplicate keys are silently dropped by the
  engine, so the app rejects them). `--pdf-watermark=TEXT` was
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
  Item 8 (2026-12-10) verified the protocol live and exposes it:
  CMD runs once per scanned page, receives the WHOLE PDF on stdin
  with `WEAVON_OCR_PAGE`/`WEAVON_OCR_WIDTH_PT`/`WEAVON_OCR_HEIGHT_PT`/
  `WEAVON_OCR_IMAGE_COUNT` in the environment, and its stdout is
  inserted at that page's position (born-digital pages never invoke
  it; a failing CMD exits extract 0 with a warning and the
  `W_PDF_SCANNED_PAGE_NEEDS_OCR` diagnostic kept). CMD is split
  shell-style with quote grouping — pipes/semicolons/`$(…)` are
  literal arguments, there is no shell. The app passes only its own
  fixed command (this binary's `--weavon-ocr-page` helper mode +
  detected Tesseract), shape-validated at the spawn gate; see
  `documentation/EXTRACT_PDF.md`. `extract` itself: `--to=markdown|
  llm-markdown|json`, bare `--clean`/`--main-content` (`=true`
  exits 6), `--compat=native` only from the hardening set
  (`--no-config`/`--offline`/`--diagnostics`/`--data-dir` exit 6;
  offline via `WEAVON_OFFLINE=1`; URL input needs
  `--allow-network`, forbidden). `build --emit-llms-txt` writes
  `llms.txt` + `llms-full.txt` + converted pages into
  `--output-dir` (no `=PATH` form — exit 6).
- **No PDF compression/encryption flags** (unchanged, re-verified).
- **No `reader` subcommand** (unchanged).

## Verified flag allowlist (v0.3.2 only — the adapter may pass ONLY these)

Conversion: `-f/--from`, `-t/--to`, `-o/--output`, `--standalone`,
`--toc/--table-of-contents`, `--toc-depth`, `--metadata`, `--template`,
`--pdf-engine=embedded` (only value allowed), `--pdf-preset`,
`--pdf-standard`, `--pdf-watermark=TEXT` (PDF output + embedded engine
only; text validated, max 60 chars), `--pdf-bates=SPEC` (PDF page
numbers, PDF + embedded only; spec restricted to UI-producible shapes),
`--self-contained`, `--embed-resources`, `--resource-path`,
`--variable=pdf-notes=endnotes` / `--variable=pdf-max-image-mib=1..4096`
(only these two template-variable keys; PDF only in this app),
`--extract-media`, `--number-sections`, `--wrap`, `--eol`, `--dpi`,
`--citeproc`, `--reference-doc`, `--sandbox`, `--offline`, `--output-dir`.
Native: `--compat=native` (only value allowed; never silently switch to
a pandoc-* compat mode), `--diagnostics=json|sarif`, `--clean`,
`--main-content`, `--profile` (redact: `pii|secrets|metadata|all`
only; build: a declared weavon.yaml profile under trust),
`--config=<absolute .yaml>` (full trust upstream — only ever built
from a recorded trust grant, item 10),
`--print-config`, `--no-config`, `--keep-going`, `--emit-llms-txt`,
`--math-svg`.

Subcommands: `--max-tokens`, `--overlap`, `--dir`, `--check`, `--write`,
`--columns`, `--disable`, `--no-check-files`, `--fail-on`, `--from-old`,
`--from-new`, `--author`, `--date`, `--no-word-level`, `--stats`,
`--extensions`, `--meta`, `--ast`, `--json`, `--jobs`, `--base-url`,
`--pdf-fallback`, `--bibliography`, `--csl`.
Redact: `--dry-run`, `--scrub-metadata` (with `--profile
pii|secrets|metadata|all` only), plus (D) `--report=json` only
(counts + metadata key names, never matched values), `--verify`
(bare only; cannot combine with `--dry-run`, exit 6; a failed
verify exits 1 and the output is not published), `--term=WORD` /
`--pattern=GLOB` (bounded, no control characters), `--ignore-case`
(bare only). Diff (D): `--exit-code` (bare only; exit 1 = differ),
`--author=NAME` / `--date=YYYY-MM-DD`, six `-t` formats only.
Lint (D): `--disable=W001..W010` list, `--fail-on=error|warning|never`,
`--diagnostics=json|sarif` to stdout. Fmt (D): `--check`,
`--wrap=preserve|auto|none`, `--columns=20..500`; the app never
runs `fmt --write` (the fmt argv category rejects it). Each of
redact/diff/lint/fmt/inspect has an argv category gate (like
audit) accepting only the shapes the app builds.
Font setup / PDF guard: `--fonts list|arabic` (only values allowed;
`setup --from <absolute DIR>` / `--dir <absolute DIR>` paths are
backend-built), `--data-dir=<absolute path>` (backend-built from the
resolved data dir, convert/build only), `--fail-if-warnings`
(bare/`=true` only).
Loss reporting: `--loss-report=json` (convert only), audit
`--format=json` + `--fail-on=dropped|degraded|any|never` (audit argv
category: `--to` required, every other flag rejected).
Extract (item 8): `--clean`/`--main-content` bare only, `--to=`
markdown|llm-markdown|json only, and `--ocr` ONLY as the
backend-built fixed command inside the extract argv category
(exact shape `"<abs helper exe>" --weavon-ocr-page --lang SPEC
--tesseract "<abs tesseract path>"`, validated by
`security::validate_ocr_command`; the generic gate and every other
category reject `--ocr`). Build llms.txt: `--emit-llms-txt`,
`--clean-markup`, `--no-cache` bare only.
Mail merge (item 9): `merge TEMPLATE --data=<abs> --output-dir=<abs>
[--data-format=csv|tsv|json|yaml|yml|xlsx] [--sheet=S]
[--range=A1:B2] [--filename=PATTERN] [-f FROM] -t TO
[--pdf-engine=embedded] [--pdf-preset=P] [--pdf-standard=S]
[--template=<abs>] [--css=<abs .css>] [--standalone] [--strict]
--keep-going [--dry-run] --sandbox --json` — the merge argv
category gate accepts only this shape: `--sandbox`/`--keep-going`/
`--json` mandatory, `--css`/`--template` local absolute paths only
(a `--css` URL is refused), sheet/range XLSX-only, PDF flags
PDF-only, duplicates and `--jobs` refused. Merge rejects
`--no-config`/`--offline`/`--diagnostics`/`--data-dir`/`--force`
(exit 6, verified live), so hardening appends `--compat=native`
only and offline rides on `WEAVON_OFFLINE=1`; the app-data Arabic
font pack therefore does not reach mail-merge PDFs.
Live (item 11): `--interval=<50..60000>` (watch), `--port=0` only
(preview; `--open` is never passed).
Citeproc (item 12): `--resolve-citations=lockfile|update`,
`--citations-lockfile=<absolute .json>`.
Informational: `--list-input-formats`, `--list-output-formats`,
`--version`, `--help`. Short: `-f -t -o -s -w -j -h`.
Total: 98 long + 7 short; source of truth is `ALLOWED_LONG_FLAGS` /
`ALLOWED_SHORT_FLAGS` / `FORBIDDEN_FLAGS` in
`src-tauri/core/src/security.rs`.
**Forbidden:** `--filter`, `--lua-filter` (no auto-run of untrusted code),
`--request-header`, `--no-check-certificate`, `--allow-network`.
(`--ocr` left this list in item 8 as the documented shape-locked
exception above — never a user-supplied command. `--trust-config`
was removed upstream in v0.3.1 and is off the allowlist entirely;
project trust rides on `--config=<abs>` built only from a recorded
grant bound to the config's exact SHA-256, child cwd pinned to the
project. `--target`/`--profile` require `--config` in the same
argv, and hardening drops `--no-config` only for those trusted
shapes. Book mode rejects `--data-dir` (exit 6, verified), so the
spawn gate never appends it to `--target` builds.) Anything not on this list must be added deliberately
with a test, never by parsing `--help` output.

## Hardening flags by command (verified live, v0.3.0 2026-12-10; re-verified v0.3.1 2026-12-16 and v0.3.2 2026-12-27 via the core test suite)

`Engine::command` is the single spawn gate: allowlist validation, then
these flags appended (never duplicated), then re-validation, with the
working directory set to the input document's folder. Acceptance was
measured by running the fetched, SHA-verified binary per command:

| command | --compat=native | --no-config | --offline | --diagnostics=json |
|---|---|---|---|---|
| convert (default + subcommand) | yes | yes | yes | yes (stderr) |
| build | yes | yes | yes | yes (stderr) |
| lint | yes | yes | **no** (exit 6) | yes (stdout) |
| chunk / diff / inspect / fmt / init / redact / doctor / setup / audit / extract / merge | yes | no (exit 6) | no | no |
| --version / --list-* / --help | accepted, not appended | | | |

`--offline` is appended only while Settings "Allow the engine to use the
network" is off (the default); `--allow-network` is never passed.
Diagnostics JSON shape (stderr for convert/build, stdout for lint):
`[{"code":"W_PDF_IMAGE_FALLBACK","severity":"warning","message":"…",
"location":null,"secondary":[],"help":"…","suggestion":null}]`, `[]` when
clean. Logs/errors render it as `severity[CODE]: message (file:line:col)`.

## Engine upgrade checklist

The pin is functional in these places — update **all** of them together,
then re-verify; a partial bump breaks CI or the version gate:

1. `src-tauri/core/src/engine.rs` — `PINNED_VERSION` const (line 21).
2. `.github/workflows/windows.yml` — `WEAVON_VERSION` (line 60),
   `WEAVON_WINDOWS_SHA256` (line 63), and the literal zip name
   `weavon-v<version>-x86_64-pc-windows-msvc.zip` (line 154; the URL and
   extraction paths derive from the env var). Workflow edits need the
   browser (GitHub App gets 403 on `.github/workflows/`).
3. `scripts/fetch-engine.sh` — `VERSION` (line 12), `TARBALL_SHA256`
   (line 14), `EXPECTED_BINARY_SHA256` (line 15).
4. This file, `README.md` (engine pin + hashes), and
   `THIRD_PARTY_NOTICES.md` (version, hashes, Pandoc-compat note).
5. Re-verify against the new binary, live: `--version` shape, format
   list counts, every allowlisted flag still exists (98 long + 7 short),
   the hardening matrix above per command, diagnostics JSON shape and
   stream, exit codes the parsers rely on (lint 0/1, usage errors),
   and the parsers (inspect `--json`, lint diagnostics, diff `--stats`,
   doctor `pdf engines:`, redact counts, audit/loss-report JSON schema).
6. Run the full core test suite with the fetched binary and a real
   conversion; only then let Windows CI judge the packaging.

Full audit: `documentation/ENGINE_AUDIT.md` (§11 is the v0.3.2
re-verification; earlier sections are historical).
