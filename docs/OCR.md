# OCR — Evaluation & Design (Phase 3)

> **Historical record.** This document describes the state at its date
> (see header); numbers and status in it are as of then and are not kept
> current. For the present state see `README.md`, `ROADMAP.md`, and
> `docs/ENGINE_PIN.md`.


**Date:** 2026-12-06 | **Status:** Implemented as an external-engine adapter with honest diagnostics.

## Findings on this machine

| Check | Result |
|---|---|
| `which tesseract` | **Not installed** — no OCR engine on PATH |
| `which pdftotext` | `/usr/bin/pdftotext` — present, but it only extracts embedded text from born-digital PDFs; it is **not OCR** and is reported separately in diagnostics |
| Weavon built-in OCR | **None** — Weavon v0.2.0 delegates via `--ocr CMD` on `extract` (verified from `extract --help`); `chunk --help` shows **no** `--ocr` flag, correcting the Phase 0 audit note that said chunk accepts one |
| `weavon doctor` PDF engines | embedded only; scanned pages warn `W_PDF_SCANNED_PAGE_NEEDS_OCR` (audit §6) |

## What the app does

- `ocr_diagnostics` reports `{available, engine, version, languages, reason, pdftotext_available}`.
  On a machine without Tesseract, `available` is `false` and the reason says so plainly.
  The UI must show that state — never present an OCR button as working when it is not.
- `ocr_image` (job-based) runs `tesseract IMAGE stdout -l LANG --psm 3` via argv-only
  spawning with a 120 s timeout and the same output caps as the engine module.
  It fails with a clear error when no engine is present or the language is not installed.
- Language list comes from `tesseract --list-langs` at diagnostics time; the requested
  language is validated as a short identifier (`[A-Za-z0-9_+-]+`) before spawning.

## What is NOT done

- No OCR engine is bundled. Bundling Tesseract (plus language data) is a packaging
  decision for a later phase; it needs a Windows build, size review, and license
  notes (Apache-2.0).
- No scanned-PDF pipeline yet: `extract --ocr CMD` integration is possible once an
  engine exists, but is out of scope for this round.
- No camera scanning (Phase 4 / mobile).

## Windows note

On Windows, Tesseract must be installed separately (e.g. via the official Windows
builds) and be on `PATH`; the adapter detects it the same way. This is pending a
Windows run.
