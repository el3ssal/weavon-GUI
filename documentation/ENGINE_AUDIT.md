# Weavon Desktop — Engine Audit

> **Historical record.** This document describes the state at its date
> (see header); numbers and status in it are as of then and are not kept
> current. For the present state see `README.md`, `ROADMAP.md`, and
> `documentation/ENGINE_PIN.md`.


**Date:** 2026-12-05 (Africa/Cairo)
**Auditor:** Muse (with delegated web/environment research, then direct verification)
**Engine under audit:** Weavon v0.2.0 — `github.com/weavon/weavon`
**Status:** Engine EXISTS and was verified by running the real binary. No repository for Weavon Desktop itself exists yet (greenfield).

## 1. How this audit was done

- Web research on the upstream repo, releases, crates.io, weavon.org, and independent write-ups.
- Direct download of the official Linux x86_64 release tarball (6,920,710 bytes) to `/tmp/weavon-audit/` and execution of the real binary:
  `weavon --version`, `weavon --help`, `weavon doctor`, `weavon --list-input-formats`,
  `weavon --list-output-formats`, per-subcommand `--help`, plus real conversions
  (see §5). Nothing in §5 is taken from the README alone.
- One discrepancy was caught and resolved by re-checking: an early browser fetch
  reported crates.io `weavon` as 404; a direct `curl` with a browser User-Agent
  returned HTTP 200 and the crate record (see §2). The 404 was a fetch/proxy artifact, not a fact.

## 2. Identity (verified)

| Fact | Value | Evidence |
|---|---|---|
| Repo | https://github.com/weavon/weavon | HTTP 200; `git ls-remote` HEAD `b8fc1f96…` |
| Created | 2026-11-09 | GitHub API |
| Language | Rust (Cargo workspace) | GitHub API + README |
| License | Apache-2.0 (repo also ships LICENSE-MIT; dual MIT OR Apache-2.0) | GitHub API + release tarball contents |
| Latest release | **v0.2.0, published 2026-12-04T16:01:25Z** | GitHub Releases API |
| Previous release | v0.1.0, 2026-12-02 | dev.to / release history |
| Stars / forks | 608 / 13 (at audit time) | GitHub API |
| Default branch | `main` | GitHub API |
| Site | https://weavon.org/ (HTTP 200) | direct check |
| crates.io | `weavon` 0.2.0, published 2026-12-04, **17 downloads**, ~48 sibling crates (`weavon-core`, `weavon-ast`, …) at 0.2.0 | crates.io API, verified by curl 2026-12-05 |
| Windows asset | `weavon-v0.2.0-x86_64-pc-windows-msvc.zip`, 6,504,055 bytes, with `SHA256SUMS.txt` | GitHub Releases API |
| Linux asset (tested) | `weavon-v0.2.0-x86_64-unknown-linux-gnu.tar.gz`, 6,920,710 bytes | downloaded + extracted |

**Age warning:** the project is 26 days old at audit time, v0.2.0 is 1 day old, download
counts are in the tens. Treat the CLI as *current but churn-prone*: pin the exact binary
(v0.2.0 + SHA-256) and design the adapter so upstream flag changes are a config change,
not a rewrite.

## 3. What it claims to be

A clean-room Rust reimplementation of Pandoc 3.13 (no Pandoc Haskell source in the repo,
per README). Claimed conformance: 65,891/65,937 baseline units (99.93%), 2,228/2,231
Pandoc test-suite tests. Claimed speed: 15.3–49.7× Pandoc on 1 MB inputs. An independent
dev.to check confirmed byte-identical output for md→html/json/latex on a synthetic 1 MB
doc and ~33–40× speedups, but did **not** re-run the 65,937-unit harness — the 99.93%
figure remains the author's number, not mine.

**Caution flag (not a finding):** the Hacker News launch thread raised questions about
the clean-room/GPL-washing claim (Pandoc is GPL; Weavon is MIT/Apache). Note it as a
reputational/legal-discussion risk; it does not block bundling under the stated license,
but keep `THIRD_PARTY_NOTICES.md` and attribution in the app.

## 4. CLI surface (verified by running the binary)

No separate `convert` subcommand: conversion is the default Pandoc-style invocation
`weavon input -f FROM -t TO -o OUT`. Native features are **off** in compat mode
(invoked as `pandoc`, or `--compat=pandoc-3.13`); on when invoked as `weavon`.

`weavon --version` output (real):
```
weavon 0.2.0
Weavon 0.2.0 (compatible with Pandoc 3.13)
Features: +server +lua
```

Subcommands confirmed in `--help` (all 18):
`init`, `build`, `watch`, `chunk`, `diff`, `lint`, `fmt`, `inspect`, `doctor`,
`setup`, `completions`, `mcp`, `lsp`, `preview`, `extract`, `redact`, `git-setup`, `server`.

`weavon doctor` output (real, on this Linux VM):
- mode: native; lua: yes (Lua 5.4 with LPeg); server: yes; highlight syntaxes: 195
- pdf engines: `embedded` built-in (pure Rust); pdflatex/xelatex/lualatex/typst/
  tectonic/wkhtmltopdf/weasyprint/prince/groff/context/pdfroff: **not found**
- pandoc on path: not found; user data dir `/home/hatch/.local/share/pandoc` (missing)

Key native options (from `--help`): `--compat`, `--diagnostics=human|json|sarif`,
`--clean`, `--main-content`, `--base-url`, `--profile`, `--config`, `--trust-config`,
`--print-config`, `--output-dir`, `-j/--jobs`, `--keep-going`, `--emit-llms-txt`,
`--pdf-engine=embedded`, `--pdf-preset=article|report|book|letter|resume|slides`,
`--pdf-standard=none|a-2b|a-2u|ua-1`, `--pdf-fallback`, `--math-svg`, `--offline`,
plus the full Pandoc 3.13 flag set (`--citeproc`, `--reference-doc`, `--lua-filter`,
`--filter`, `--sandbox`, `--toc`, `--extract-media`, `--self-contained`, …).

### Formats — measured, not quoted

- `--list-input-formats`: **54 lines** (includes `pdf`, `docx`, `epub`, `pptx`, `odt`, `obsidian`, `html`, `latex`, `typst`, …)
- `--list-output-formats`: **83 lines** (includes `pdf`, `docx`, `epub`, `epub2/3`, `pptx`, `odt`, `html4/5`, `json`, `latex`, `typst`, …)
- README says 52 in / 77 out; the binary lists more. **Do not hard-code a format list
  in the UI — query the bundled binary at runtime** (`--list-input-formats` /
  `--list-output-formats`) and build the picker from that.

### Per-subcommand notes (from `--help` output, saved in audit notes)

- `chunk`: JSON Lines, heading path + token estimate per chunk; `--max-tokens`, `--overlap` via `extract`; `--ocr CMD` accepted (external command, stdin = PDF).
- `extract`: `--format markdown|json|chunks`, `--clean`, `--main-content`, `--allow-network`, `--timeout` (default 30s), `--ocr CMD`.
- `preview`: serves live preview on `127.0.0.1`, hot reload; `--format html|slides|pdf`.
- `diff`: semantic diff (README: Word tracked changes, CriticMarkup, HTML, Markdown, JSON).
- `lint`: `--diagnostics=sarif` (README: 10 rules, SARIF 2.1.0).
- `init`: `--template book|paper|resume|slides|invoice|report` (README); writes starter `weavon.yaml` with web/pdf/llm profiles.
- `build` / `watch`: parallel batch conversion / re-convert on change.
- `server`: HTTP conversion server; `mcp` / `lsp`: MCP + LSP servers.

## 5. Real conversion tests (executed 2026-12-05, sample Markdown incl. Arabic + code block)

| Test | Command (essence) | Result |
|---|---|---|
| md → HTML | `weavon sample.md -o out.html` | ✅ 449 bytes, correct headings/emphasis/Arabic |
| md → PDF (embedded) | `weavon sample.md -o out.pdf --pdf-engine=embedded` | ✅ 16,293 bytes, `PDF document, version 1.7, 1 page(s)` — no TeX needed |
| chunk / RAG | `weavon chunk sample.md --max-tokens 512 -o chunks.jsonl` | ✅ valid JSONL, 2 chunks, `heading_path` + `token_estimate` + `char_count` present |
| inspect | `weavon inspect sample.md` | ✅ format markdown, extensions list, counts (7 blocks, 2 headings, 1 code block), outline |
| lint | `weavon lint sample.md` | ✅ exit 0, no diagnostics on clean file |
| diff | `weavon diff sample.md sample2.md` (one line added) | ✅ CriticMarkup `{++Extra line added.++}` |
| md → docx → md round-trip | `weavon sample.md -t docx`, then `-f docx -t markdown` | ✅ works; note: round-tripped Markdown gains anchor spans (`[]{#_… .anchor}`) on headings — the UI must not present round-trip output as byte-clean |

## 6. Capability matrix for the Desktop UI

| Capability | Status | Basis |
|---|---|---|
| Convert (Pandoc formats) | **CONFIRMED** | ran md→html/docx/pdf |
| Embedded PDF (no TeX) | **CONFIRMED** | ran; PDF 1.7 |
| Chunk / JSONL + token estimates + breadcrumbs | **CONFIRMED** | ran; schema observed |
| Semantic diff | **CONFIRMED** | ran (CriticMarkup) |
| Lint (+ SARIF flag) | **CONFIRMED (basic)** | ran clean file; SARIF output not yet exercised |
| fmt (Markdown) | **CONFIRMED (exists)** | `--help` verified; formatting behaviour not yet tested |
| inspect | **CONFIRMED** | ran |
| doctor / version / capabilities | **CONFIRMED** | ran |
| build / watch / init templates | **EXISTS, NOT YET RUN** | `--help` verified; needs a real project-folder test |
| preview server (127.0.0.1) | **EXISTS, NOT YET RUN** | `--help` verified; needs a live-server test + sandboxing review before embedding in UI |
| extract (text/chunks) | **EXISTS, NOT YET RUN** | `--help` verified |
| redact | **EXISTS, NOT YET RUN** | `--help` verified |
| server / mcp / lsp | **EXISTS, NOT YET RUN** | `--help` verified; desktop use is Phase 3+ at most |
| PDF reader (`pdf` input) | **PARTIAL / UNVERIFIED** | listed as input format; README says opt-in `reader-pdf` feature, born-digital only, no OCR; scanned pages warn `W_PDF_SCANNED_PAGE_NEEDS_OCR`. Needs a real PDF test |
| OCR | **NOT BUILT IN** | delegated to external `--ocr CMD`; Desktop OCR needs a separately bundled engine — Phase 3, do not advertise |
| Full LaTeX / TikZ in embedded PDF | **NOT SUPPORTED** | README: embedded PDF supports a subset of raw LaTeX, no TikZ (use lualatex) |
| Exact Pandoc DOCX styling | **PARTIAL** | own default styles; needs `--reference-doc` for Pandoc parity |
| `reader` subcommand | **DOES NOT EXIST** | no such subcommand in `--help`; Reader UI must compose convert/extract/inspect |

## 7. Distribution / bundling

- Windows x86_64 `.zip` (6.50 MB) per release, with per-file `.sha256` + `SHA256SUMS.txt`.
  Bundle the **pinned v0.2.0 Windows binary**, verify SHA-256 at build/packaging time.
- No crates.io dependency needed for the first slice: the Desktop app talks to the
  binary via a Rust adapter (subprocess, argv arrays, no shell). The `weavon` library
  crates exist but are 1 day old on crates.io; a library binding is a later optimisation,
  not the starting point.
- Install routes (README): PowerShell `irm https://weavon.org/install.ps1 | iex`,
  Scoop, Homebrew, `cargo binstall --git …`, Docker, npm `weavon`, PyPI `weavon`.
  For the Desktop app, **bundle** — do not depend on the user having installed it.

## 8. Risks / unknowns

1. **Upstream churn:** 42 commits, 2 releases in 3 days. CLI flags/formats may change; capability registry must be runtime-derived.
2. **Conformance claims unverified by us:** 99.93% / speed figures are the author's; our tests cover happy paths only. Fixture suite (incl. Arabic/RTL PDF, large files, malformed docs) is still required.
3. **Arabic PDF shaping:** embedded-PDF Arabic output not yet tested — must be validated before promising Arabic PDF.
4. **Preview server security:** `weavon preview` binds 127.0.0.1 and serves rendered HTML; embedding it needs sandboxing review (scripts off, no `file://` access). Do not assume it is a safe previewer.
5. **Windows behaviour untested here:** all runs above are the Linux binary on a Linux VM. Windows binary behaviour (paths with spaces/Arabic filenames, WebView2, installer) must be tested on Windows/CI.
6. **Legal-discussion risk:** see §3 HN thread note.

## 9. v0.3.0 re-verification (2026-12-07)

Upstream released **v0.3.0** on 2026-12-07 and announced it in
el3ssal/weavon-GUI issue #3 (dvgyl), addressing several items from this
audit. The pin was bumped from v0.2.0 to v0.3.0 after re-running the
capability capture against the real binary. Everything below was verified
by running the downloaded, hash-checked Linux binary — not from the
release notes.

**Artifacts (official `SHA256SUMS.txt`, verified before extraction):**

| Asset | Size | SHA-256 |
|---|---|---|
| `weavon-v0.3.0-x86_64-pc-windows-msvc.zip` | 6,715,637 B | `489b347f1c4f491e0e9ed57233ed7da7e370b9ecca9f497ec75b83f7fedd6361` |
| `weavon-v0.3.0-x86_64-unknown-linux-gnu.tar.gz` | 6,517,499 B | `ffe74a7d08e9ecf68b7690189ff8c11e1626b6caf279608a3a511109e9991712` |
| extracted Linux `weavon` binary | — | `b9dedf2d1c8a2881eac8dd7607bc90b0788c0fbb023442743158e9624cbf41a5` |

The release also ships `weavon-c-*` C ABI archives and musl builds
(incl. `aarch64-unknown-linux-musl`). Whether the aarch64 musl binary is
an Android (bionic/NDK) build or a static Linux binary that also runs on
Android was asked upstream in issue #3 — the Android engine decision is
**not** treated as solved until that is answered.

**Verified changes vs v0.2.0:**

- `--version` is now one line: `weavon 0.3.0 (compatible with Pandoc 3.14)`,
  Features `+server +lua`. Pandoc baseline **3.13 → 3.14**;
  `--compat=pandoc-3.13` still works as an alias (ran it), and
  `--compat=native` is unchanged. The adapter still allows only `native`.
- Input formats **54 → 56**; output formats **83** (unchanged).
- All **64 allowlisted flags** from the v0.2.0 pin still exist in the
  v0.3.0 help surface (`--help-all` + subcommand help). Allowlist unchanged.
- `--help` groups subcommands under category headers; new subcommands
  since v0.2.0: `merge`, `audit` (`setup`, `completions`, `git-setup`
  already existed in v0.2.0 — corrected 2026-12-11). The capability
  parser was fixed to skip category headers.
- `doctor` reworded (mode/lua/server/highlight lines); `pdf engines:`
  section unchanged, `embedded: built-in (pure Rust)`.
- **Arabic/RTL smoke test (real binary):** Arabic Markdown → PDF
  (`--pdf-engine=embedded`) → `weavon extract` round-trips with correct
  shaping, logical order, and mixed RTL/LTR + digits — **but only after**
  `weavon setup --fonts arabic` installs DroidNaskh (Apache-2.0,
  SHA-256 verified by the engine). Without an Arabic font the embedded
  engine warns `W_PDF_GLYPH_MISSING` and the PDF shows `?`. Font
  provisioning is therefore part of any future Arabic-PDF promise.
  No visual GUI check was possible in this environment; verification is
  at the extracted-text level.
- **Watermarks/Bates (known gap, now engine-backed):** `--pdf-watermark=TEXT`
  and `--pdf-bates=SPEC` exist in `--help-all`; `--pdf-watermark=DRAFT`
  was smoke-tested end-to-end (stamped PDF produced). Also new:
  `--pdf-prepend/--pdf-append`, `--loss-report[=human|json|sarif]`,
  `--loss-report-file`, `redact --verify`. None of these are allowlisted
  or exposed in the UI yet — recorded here as the follow-up list.
- **Unchanged:** no built-in OCR (`extract --ocr CMD` external only, no
  `--ocr` on `chunk`), TikZ external, no PDF compress/encrypt flags,
  no `reader` subcommand.

**CI blocker:** `.github/workflows/windows.yml` still pins v0.2.0
(`WEAVON_VERSION` + Windows SHA-256) because the pushing GitHub App lacks
the `workflows` write permission. Until those two lines move to v0.3.0
(`WEAVON_VERSION: "0.3.0"`,
`WEAVON_WINDOWS_SHA256: "489b347f1c4f491e0e9ed57233ed7da7e370b9ecca9f497ec75b83f7fedd6361"`)
and CI is green, this bump must not merge.

## 10. v0.3.1 re-verification (2026-12-16)

Upstream released **v0.3.1** on 2026-12-13. Both archives were
downloaded 2026-12-16 and verified against the official
`SHA256SUMS.txt` before extraction (Windows zip
`cb9502f9d928cff9c946f84203c508c08a7b5a6a25e6d35936691f5b72c73710`,
Linux tarball
`737de0503131d3741b324823d593f6bfe07a8b92a99a1b6a376ef54831aaba6e`,
extracted Linux binary
`a3bfc0df929b17a49a3ff12b345026b91464bc821475dc58615e295492139e9e`).

Verified live against the Linux binary:

- `--version` → `weavon 0.3.1 (compatible with Pandoc 3.14)`,
  Features `+server +lua`; 56 input / 83 output formats
  (unchanged); `doctor` shape unchanged for the parsers.
- 97/98 allowlisted long flags still in the help surface.
  `--trust-config` was **removed upstream** (exit 6, hint to
  `weavon trust` or `--config PATH`); the app now builds trusted
  project argv with `--config=<abs>` only, from the same recorded
  grant. Book build with `--config` succeeds; a discovered config
  with dangerous keys still refuses (exit 6), and book+targets
  refuses `filters` outright.
- Footnotes page-bottom by default; `--variable=pdf-notes=endnotes`
  reverts (both produce valid PDFs, sizes differ).
- Image budget: a 6.7 MB PNG embeds under the 256 MiB default;
  `--variable=pdf-max-image-mib=1` falls back to alt text with
  `W_PDF_IMAGE_FALLBACK` naming the option (up to 4096).
- Arabic without the font pack: no `W_PDF_GLYPH_MISSING`,
  embedded subsets NotoSansArabic + Arimo, extract round-trips
  the Arabic text. The DroidNaskh pack is now optional.
- Raw HTML block + Arabic + symbols convert to PDF cleanly.
- Quarto fixes present in pandoc drop-in mode: `+RTS -N -RTS`
  accepted, `init.lua` loaded from `--data-dir` (#142/#143).
- `--fail-on` defaults unchanged (lint `warning`, audit
  `dropped`); the post-0.3.1 main change is not in this pin.
- Full core suite green against the fetched binary (385 tests),
  frontend contract + UI tests + production build green.

## 11. v0.3.2 re-verification (2026-12-27)

Upstream released **v0.3.2** on 2026-12-22. Both archives were
downloaded 2026-12-27 and verified against the official
`SHA256SUMS.txt` before extraction (`sha256sum --check` OK):
Windows zip (8,762,020 B)
`92f5db52bcf80481eea0c924f81c9cc408882e97c93b972f79776dee196345d9`,
Linux tarball (8,689,673 B)
`848363283791c439af92ecd895d13e401e6d53badca9bec8fd862354977c728b`,
extracted Linux binary
`69d518d008429d4a093ebac0de3c18f8535b58e617420b37755059476100c064`,
extracted Windows `weavon.exe` (15,788,544 B)
`ee5f9fedb28e612a6d44e589662a74868643c1d76f61d5fab8bedfbe1d4a117d`.
The archives ship `LICENSE-MIT`, `LICENSE-APACHE`,
`THIRD_PARTY_LICENSES.html`, `THIRD_PARTY_NOTICES.md` and
`third_party/licences/*` (notices/licenses changed vs v0.3.1 and are
re-staged from the verified archive by `scripts/fetch-engine.sh` /
Windows CI, never hand-edited). The engine remains unsigned; no
signing is claimed.

Verified live against the Linux binary:

- `--version` → `weavon 0.3.2 (compatible with Pandoc 3.14)`,
  Features `+server +lua +pdf-edit +office-edit +index`;
  56 input / 83 output formats (unchanged); `doctor` parser lines
  unchanged.
- All 98 allowlisted long flags still in the `--help-all` /
  subcommand help surface (mechanical check); none removed or
  renamed, allowlist unchanged. New surfaces (`edit`, `pdf` incl.
  redact/verify-redaction, `check --checks injection`, `preflight`,
  `index`/`grep`/`read`) are not allowlisted/exposed yet.
- Citation containment: batch build with front-matter
  `bibliography` outside the input folders fails (capability
  policy); adding `--resource-path=<bib folder>` or naming the file
  via `--bibliography` succeeds. A book build whose `weavon.yaml`
  names an outside bibliography stops with "resolves outside
  allowed root". The GUI citations render now passes
  `--resource-path=<dir>` for each picked bibliography/CSL folder.
- Symlink outputs: `extract`/`chunk`/`diff`/`redact -o` refuse a
  symbolic link (exit 6); plain convert follows it and blocks on a
  FIFO, a folder output exits 1. The GUI now refuses symlink /
  non-regular outputs in `validate_output_path` for every path.
- Upstream issue #603 reproduced in v0.3.2: `data:` URI image +
  hard break → bare `\\` LaTeX line (Pandoc: `\strut \\`).
  Guarded in the GUI (`latex_guard`) for LaTeX conversions.
- Scanned-PDF diagnostic message changed shape ("Page N has
  images and no text…"); the GUI parser now matches the page
  number case-insensitively (integration suite caught it).
- Full core suite (391 tests) + frontend tests/build against the
  fetched binary: see the upgrade PR for the run record.

**CI blocker (same as every bump):** `.github/workflows/windows.yml`
and `release.yml` pin the engine version/hash, and the pushing
GitHub App lacks the `workflows` write permission. Those files must
move to v0.3.2 (exact lines in the PR body) from the owner's
signed-in browser, and CI must be green, before this bump merges.
No GUI release is part of this bump; the published v0.2.0 download
still bundles v0.3.1.

## 12. v0.3.3 re-verification (2026-12-27)

Upstream released **v0.3.3** on 2026-12-27, hours after weavon-GUI
v0.2.1 shipped with v0.3.2. Both archives downloaded and SHA-256
verified against the official `SHA256SUMS.txt` (Windows zip
`a163fe04…`, Linux tarball `01a6ea8d…`).

Verified live against the Linux binary:

- `--version` → `weavon 0.3.3 (compatible with Pandoc 3.15)`,
  Features `+server +lua +pdf-edit +office-edit +index`;
  67 input / 86 output formats.
- JSON output: `pandoc-api-version` [1,24], metadata order preserved.
- `--compat=pandoc` conversion succeeds (Pandoc 3.15 compat).
- Redact with an empty `--term` exits 6, writes no output file.
- New upstream surfaces (`pdf sign`, `check --citations/--source/
  --signatures`, `diff --matrix`) are NOT allowlisted/exposed yet —
  later batches, deliberately. Windows CLI now links VCRUNTIME
  statically (upstream release notes; not independently verified
  here — no Windows machine in this environment).

**CI blocker (same as every bump):** `.github/workflows/windows.yml`
and `release.yml` pin the engine version/hash, and the pushing
GitHub App lacks the `workflows` write permission. Those files must
move to v0.3.3 (exact lines in the PR body) from the owner's
signed-in browser, and CI must be green, before this bump merges.
No GUI release is part of this bump; the published v0.2.1 download
still bundles v0.3.2.
