# Weavon Desktop — Engine Audit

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

Subcommands confirmed in `--help` (all 17):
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
