# Engine Pin — Weavon v0.2.0

**Pinned version:** Weavon **0.2.0** (released 2026-12-04T16:01:25Z)
**Upstream:** https://github.com/weavon/weavon (`main`, HEAD `b8fc1f96…` at audit)
**License:** Apache-2.0 (dual MIT OR Apache-2.0)

## SHA-256 (from the official release `SHA256SUMS.txt`, verified 2026-12-05/06)

| Asset | SHA-256 |
|---|---|
| `weavon-v0.2.0-x86_64-pc-windows-msvc.zip` (6,504,055 B) | `8c90513a7afa66f3ac919afbbcf997f1da1b83e3e981dfba6e7bdf9eb86fa1ea` |
| `weavon-v0.2.0-x86_64-unknown-linux-gnu.tar.gz` (6,920,710 B) | `7d85443c36619bb7328804484096a510e4b1aa67053511a62127d46492289590` |

The Linux tarball was downloaded on 2026-12-05 and its hash verified to match
the value above before extraction. The vendored extracted Linux binary
(`src-tauri/binaries/weavon-x86_64-unknown-linux-gnu`) has SHA-256
`291b14363358502e33f893b94fc53e083ef3f440703949670c0befba249f3b8f`
(the tarball hash and the extracted-file hash are different values by nature).

## How the binary is obtained

- **Dev (Linux):** vendored in `src-tauri/binaries/` (see its README). The
  adapter resolves the engine as: `WEAVON_GUI_ENGINE_PATH` env var →
  vendored sidecar matching the host triple → `weavon` on `PATH`.
- **Windows packaging:** the GitHub Actions workflow (`.github/workflows/windows.yml`)
  downloads the pinned Windows zip from the release, verifies its SHA-256
  against the table above, extracts `weavon.exe`, and bundles it as the app
  sidecar. The build FAILS if the hash does not match.
- **Never** download a different version, and never run `weavon` from an
  unverified source. A version bump requires updating this file, the
  capability allowlist, and the audit notes — together.

## Verified capability surface (v0.2.0, by running the binary)

- Conversion (default invocation `weavon IN -f FROM -t TO -o OUT`).
- `--list-input-formats`: 54 formats; `--list-output-formats`: 83 formats
  (measured 2026-12-05; README claims 52/77 — trust the runtime lists).
- Embedded PDF: `--pdf-engine=embedded` (no TeX), PDF 1.7 output verified.
- `chunk` (JSONL + heading breadcrumbs + token estimates), `diff`
  (CriticMarkup verified), `lint`, `inspect`, `doctor`, `fmt` (exists).
- `extract`, `preview` (127.0.0.1 server), `build`, `watch`, `redact`,
  `server`, `mcp`, `lsp`: exist in `--help`; behaviour NOT yet exercised.
- **No built-in OCR** (`--ocr CMD` delegates to an external command).
- **No `reader` subcommand.** PDF input is listed but its reader is an
  opt-in feature, born-digital only — do not advertise a PDF Reader or
  Arabic PDF support until real tests pass.

## Verified flag allowlist (v0.2.0 only — the adapter may pass ONLY these)

Conversion: `-f/--from`, `-t/--to`, `-o/--output`, `--standalone`,
`--toc/--table-of-contents`, `--toc-depth`, `--metadata`, `--template`,
`--pdf-engine=embedded` (only value allowed), `--pdf-preset`,
`--pdf-standard`, `--self-contained`, `--embed-resources`, `--resource-path`,
`--extract-media`, `--number-sections`, `--wrap`, `--eol`, `--dpi`,
`--citeproc`, `--reference-doc`, `--sandbox`, `--offline`, `--output-dir`.
Native: `--compat=native` (default; never silently switch to pandoc-3.13),
`--diagnostics`, `--clean`, `--main-content`, `--profile`, `--config`
(only with `--trust-config` NEVER enabled automatically), `--print-config`,
`--no-config`, `--keep-going`, `--emit-llms-txt`, `--math-svg`.
**Forbidden:** `--filter`, `--lua-filter` (no auto-run of untrusted code),
`--request-header`, `--no-check-certificate`, any network flag unless the
user explicitly invokes a network feature. Anything not on this list must be
added deliberately with a test, never by parsing `--help` output.

Full audit: `docs/ENGINE_AUDIT.md`.
