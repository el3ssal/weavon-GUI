# PDF Compression / Encryption Evaluation (Phase 3)

> **Historical record.** This document describes the state at its date
> (see header); numbers and status in it are as of then and are not kept
> current. For the present state see `README.md`, `ROADMAP.md`, and
> `docs/ENGINE_PIN.md`.


**Date:** 2026-12-06 | **Status:** Evaluated only — nothing implemented beyond diagnostics.

## Findings

### The engine (Weavon v0.2.0, verified from real `--help` output)

```
$ weavon --help        # PDF options:
  --pdf-engine=embedded
  --pdf-preset=article|report|book|letter|resume|slides
  --pdf-standard=none|a-2b|a-2u|ua-1
  --pdf-fallback=off|fragment|document

$ weavon build --help  # no PDF-specific flags at all
```

There is **no** `--pdf-compress`, `--pdf-encrypt`, `--pdf-password`,
or any similar flag. The embedded PDF writer produces uncompressed,
unencrypted PDF 1.7 (verified by a real md→PDF run in the Phase 0
audit: 16,293 bytes, `PDF document, version 1.7, 1 page(s)`).

### Local tools on this VM (verified with `which`)

| Tool | Present? |
|---|---|
| `qpdf` | No |
| `gs` (Ghostscript) | No |
| `mutool` | No |
| `pdftk` | No |

**Conclusion: no PDF compression or encryption capability is
available.** The `pdf_diagnostics` command reports
`compress_available: false`, `encrypt_available: false`, with the
reason above. No compression/encryption code is implemented, because
there is nothing verified to drive.

## What a future implementation needs

1. Pick ONE tool. **qpdf** is the usual choice: lossless compression
   (`--object-streams=generate`, `--compress-streams=y`), AES-256
   encryption (`--encrypt user-pass owner-pass 256 --`), actively
   maintained, with Windows builds.
2. Pin a version with a checksum and bundle or detect it like the
   Weavon engine (same `resolve_engine` pattern).
3. Verify its exact CLI on Windows with real PDFs first, including:
   - compression actually shrinks output (measure before/after);
   - encryption round-trip (open with the password, confirm it opens
     without it does not);
   - password handling: pass via file/stdin where the tool supports
     it; argv only as a last resort, and **never log the password**.
4. Re-check Weavon releases: if the embedded writer gains
   compression/encryption flags, prefer the engine path and record
   the version they appeared in.
5. Do not promise "PDF/A + encryption" combinations until tested —
   PDF standards (`--pdf-standard=a-2b` etc.) and encryption interact
   and some combinations are invalid.
