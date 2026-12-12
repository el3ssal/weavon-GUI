# Extract, PDF reading and scanned-PDF OCR (item 8)

Date: 2026-12-10. Engine: pinned Weavon v0.3.0, verified live
against the real binary before implementation.

## What the engine actually does (verified)

- `extract INPUT [--from=F] --to=markdown|llm-markdown|json
  [--clean] [--main-content]` → stdout. `--main-content` keeps only
  the article of an HTML page (nav/header/aside/footer dropped;
  no-op elsewhere). `--clean` strips markup wrappers (bare only;
  `=true` exits 6). `llm-markdown` keeps pipe tables. `-t json`
  returns `{format, metadata, markdown, headings, tables, links,
  code_blocks, citations, media, diagnostics}`.
- Born-digital PDFs read through the same path (headings,
  paragraphs, lists as Markdown). An image-only page contributes
  nothing plus one `W_PDF_SCANNED_PAGE_NEEDS_OCR` diagnostic
  naming the page; mixed PDFs keep their text pages.
- `extract --ocr CMD`: CMD runs once per scanned page with the
  WHOLE PDF on stdin and `WEAVON_OCR_PAGE` (1-based),
  `WEAVON_OCR_WIDTH_PT`, `WEAVON_OCR_HEIGHT_PT`,
  `WEAVON_OCR_IMAGE_COUNT` in the environment; CMD stdout is
  inserted at that page's position. Born-digital pages never invoke
  CMD. A failing/missing CMD does not fail extract (exit 0, warning
  on stderr, diagnostic kept) — so the app reads `scanned_pages`
  from the JSON diagnostics, never from the exit code alone. CMD is
  split shell-style with quote grouping; `|`, `;`, `$(…)` are
  literal argument text (no shell).
- Hardening: extract accepts `--compat=native` only;
  `--no-config`/`--offline`/`--diagnostics`/`--data-dir` exit 6.
  Offline rides on `WEAVON_OFFLINE=1`; URL input would need
  `--allow-network` (forbidden), so extraction is local-file only.
- `build INPUTS --output-dir DIR --emit-llms-txt` writes
  `llms.txt` + `llms-full.txt` AND the converted pages into DIR
  (`--clean-markup`/`--main-content` apply). No `=PATH` form.

## Design

- **Extract page** (17th): output format, clean, main-content
  (HTML only, disabled with reason otherwise), scanned-PDF OCR
  toggle + language, structured result (format/title/counts/
  outline/diagnostics/scanned pages), copy/save (never over the
  input), and the real llms.txt build (refused into the sources'
  own folder, where converted pages would overwrite them).
- **Reader**: PDFs open via `read_pdf_document` (extract pinned to
  PDF); preview renders the extracted Markdown through the engine;
  scanned pages get a banner with language picker + explicit OCR
  button. No silent OCR, no silent gaps.
- **Fixed OCR command** — the one deliberate allowlist exception:
  `--ocr` is accepted only inside the extract argv category and
  only with the exact backend-built shape
  `"<abs helper exe>" --weavon-ocr-page --lang SPEC --tesseract
  "<abs tesseract path>"` (`security::validate_ocr_command`). The
  helper exe is this app's own binary (`current_exe`); the request
  DTO has no command field, so the UI can never supply one. Paths
  are quoted with forward slashes (Windows APIs accept them; the
  engine splitter's backslash handling is unverified, so backslashes
  never appear). `main.rs` intercepts `--weavon-ocr-page` before
  the GUI/single-instance plugin and exits with the OCR text.
- **Page-image extraction** (`pdf_images.rs`, no bundled renderer):
  tolerant object scan (stream bytes skipped by `/Length`),
  object-stream expansion, catalog page-tree order, inherited
  resources, soft-mask exclusion. `DCTDecode` passes through as
  JPEG; `FlateDecode`/raw samples are inflated (flate2/miniz_oxide,
  already in the lockfile), un-predicted (TIFF + PNG predictors),
  and written as PNM for Tesseract. Gray/RGB/CMYK/ICCBased,
  1/2/4/8/16-bit gray, gray `/Decode` inversion.
- **Honest limits**: `CCITTFaxDecode`, `JBIG2Decode`, `JPXDecode`,
  `LZWDecode`, indexed colour, inline content-stream images and
  encrypted PDFs are reported unsupported per page — the engine
  diagnostic stays and the UI says the page still needs OCR.
  Tesseract itself is the guided local install (OCR page); without
  it, OCR controls explain instead of pretending.

## Verification

- Live engine probes (above) on HTML/Markdown/DOCX/EPUB and
  born-digital/scanned/mixed PDFs, incl. the `--ocr` protocol with
  a fake helper and failure modes.
- Core unit tests: argv/security shapes (incl. disguised OCR
  commands), extract JSON parsing, PDF image inventory/decode
  (JPEG, flate gray/RGB+PNG predictor, 1-bit, ObjStm, inherited
  resources, SMask, CCITT refusal), helper body with a fake
  Tesseract.
- Integration tests against the real sidecar: extract modes,
  born-digital read-back, scanned diagnostic, fixed-command OCR
  protocol, real llms.txt build.
- Not yet verified: the Windows GUI run (helper stdout through the
  GUI-subsystem binary, real Tesseract on a scanned Arabic PDF) —
  that is the owner's Windows check; Windows CI compiles + tests.
