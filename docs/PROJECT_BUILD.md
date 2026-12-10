# Project build + weavon.yaml profiles (item 10)

Build a whole book/document project from its `weavon.yaml`: multi-target
book builds (PDF/EPUB/DOCX/HTML and any other declared writer), named
profiles over explicit inputs, and a plain batch mode that never reads
the config. Engine facts below were verified live against the pinned
Weavon **v0.3.0** binary on 2026-12-10.

## Trust model — the point of this feature

A `weavon.yaml` is code-adjacent: under trust it can run filters, read
templates/styles/bibliographies, and write to paths named in the file.
The app therefore never runs the engine on a config the user has not
explicitly trusted:

1. **Inspect first, with our own parser.** Opening a project folder (or
   picking a YAML file) reads the file in this app and shows chapters,
   declared targets, profiles (with the keys each sets), unknown keys,
   the raw file, and — prominently — the **dangerous keys**:
   `filters`, `lua-filters`, `output-file`, `output`, `output-dir`,
   `reference-doc`, `csl`, `bibliography`, `template`, `css`,
   `include-in-header`, `include-before-body`, `include-after-body`,
   `header-includes`, `syntax-definitions`, `pdf-engine` (non-embedded),
   `x_include`, `x_charts` — at top level, inside profiles, inside
   targets, and under `metadata:`. Upstream `--print-config` is
   incomplete (it omits css/template/citeproc), so it is not the UI
   source. The display parser is a YAML subset; anything it cannot
   parse degrades to a warning plus the complete raw file, and a
   line-scan fallback keeps dangerous keys visible even then.
2. **Explicit grant, bound to exact bytes.** Trust is recorded per
   config path + SHA-256 of its content. Editing the file flips the
   state to `changed` and blocks book/profile builds until the user
   reviews the new dangerous keys and grants again. Revoking is one
   click. Picking a YAML file in the picker does **not** trust it by
   itself: upstream, `--config PATH` is full trust with no separate
   flag, so the app asks first, exactly like a discovered file.
3. **Without trust, only plain batch.** Explicit inputs with
   `--no-config` hardening, as before this feature. Profiles and book
   targets are unreachable: the build argv category gate refuses
   `--target`/`--profile` unless the same argv carries
   `--trust-config` or `--config=`, and those forms are only built
   from a `TrustedConfig` token whose sole constructor re-reads,
   re-hashes and compares against the registry — at submit time and
   again in the worker at spawn time.
4. **One trust path per build.** A granted `<project>/weavon.yaml`
   builds with `--trust-config` and the child working directory
   pinned to the project folder, so discovery finds exactly the
   granted file (never a parent's). A picked YAML file with another
   name builds with `--config=<absolute path>`. The two never combine,
   and hardening drops `--no-config` **only** for these trusted
   shapes (it cannot combine with `--config`, exit 6, and would
   silently kill profiles/book mode).

## Modes

- **Book (multi-target):** `build --target=pdf,epub,docx,html
  --output-dir=ABS <trust> [options]`. Chapters come from the config;
  outputs are `book.pdf` / `book.epub` / `book.docx` / `index.html`
  (+ `search.json`). A profile may also apply. Engine-rejected
  combinations (`-t`, `-s`, `--main-content`, `--emit-llms-txt`,
  `--clean-markup`, explicit inputs with chapters) are refused by the
  app with a clear message instead of exit 6.
- **Profile batch:** `build INPUTS… --profile=NAME [-t FMT] [-s]
  --output-dir=ABS <trust> [options]`. The profile must be declared
  in the config (unknown profile is exit 6 upstream; the app checks
  first when it can see the list).
- **Plain batch:** `build INPUTS… [-t FMT] [-s] --output-dir=ABS
  [options]` + `--no-config` hardening. No trust, no config.

Shared options: output folder, parallel jobs (`-j`, 1–32),
keep-going, cache (default / off / custom folder), clean-output,
verbose. Batch/profile additionally: standalone, clean-markup,
main-content, emit-llms-txt.

## Cache side effect, stated plainly

The engine's persistent build cache defaults to a `.weavon-cache`
folder **beside the project**. The page says so, offers `--no-cache`
(off) and a custom `--cache-dir`, and `--verbose` puts hit/miss
statistics in the job log. The folder is safe to delete.

## Result

`--diagnostics=json` makes the engine print one summary object on
stdout (`mode`, `succeeded`/`failed`/`total`, `elapsed_ms`,
`cache_enabled`, `cache{hits,misses}` — verified live). The job stores
the parsed summary plus the output-folder listing in `result_json`
(kept even on partial failure with keep-going), and the page renders
counts, cache stats and written files.

## Verified engine behaviour (v0.3.0, live)

- Book `--target pdf,epub,docx,html` writes `book.pdf`, `book.epub`,
  `book.docx`, `index.html`, `search.json`; implicit book mode (no
  `--target`, config has chapters/targets) builds all declared
  targets — the app always passes `--target` explicitly.
- A discovered config with dangerous keys refuses the build (exit 6)
  with a hint to rerun with `--trust-config`; `--config PATH` applies
  the same keys with no `--trust-config`.
- `--data-dir` is accepted in batch/profile mode but **rejected in
  book mode** (exit 6, unknown option): the app-data Arabic font pack
  cannot be injected into book PDFs, and the spawn gate never appends
  it to `--target` builds. The page states this when PDF is selected.
- `--sandbox` and `--no-config` make book mode see no chapters
  (exit 6); neither is used for trusted builds. Offline still rides
  on `--offline` + `WEAVON_OFFLINE=1`.
- Unknown profile / unknown target format / `-t` with `--target` /
  inputs with `chapters` are all exit 6 upstream and refused earlier
  by the app where it can see them.

## Deferred

- `--optimize-assets` / `--max-image-width` / `--base-url` build
  options (not exposed yet; `--base-url` needs a network-policy
  decision).
- Editing `weavon.yaml` from the page (display + trust only; edit in
  your editor, the changed-content flow re-asks for trust).
- Watch-mode rebuilds (item 11).
