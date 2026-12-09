# TTS / Translation Evaluation (Phase 3)

> **Historical record.** This document describes the state at its date
> (see header); numbers and status in it are as of then and are not kept
> current. For the present state see `README.md`, `ROADMAP.md`, and
> `docs/ENGINE_PIN.md`.


**Date:** 2026-12-06 | **Status:** Evaluated only — nothing implemented beyond diagnostics.

## Findings on this VM (verified with `which`)

| Tool | Present? |
|---|---|
| `espeak`, `espeak-ng` | No |
| `festival` | No |
| `spd-say` (Speech Dispatcher) | No |
| `say` (macOS) | No (Linux VM) |
| `pico2wave`, `flite` | No |
| `argos-translate`, `trans`, `apertium` (offline translation) | No |

**Conclusion: no TTS engine and no offline translation tool is
available on this machine.** The `tts_diagnostics` command reports
`available: false` with that reason, and `translation_available: false`.
No synthesis or translation code is implemented, because there is
nothing verified working to drive — adding an untested engine call
would be inventing a capability.

## What a future implementation needs

### TTS
1. Pick ONE engine and verify it on the target OS. Candidates:
   - **eSpeak-NG** — offline, small, ships Windows builds; robotic voice
     but reliable and dependency-free.
   - **Windows SAPI** — built into Windows, better voices, but needs a
     native bridge from Rust (no pure-Rust SAPI binding is vetted here).
   - **Piper** — neural, offline, good quality; needs a voice model
     download (pin + checksum the model file before use).
2. Drive it argv-only with a timeout (same pattern as `ocr.rs`),
   writing audio to a user-chosen file. Never auto-play without an
   explicit user action.
3. Test with Arabic text explicitly: eSpeak-NG has Arabic support but
   quality varies; do not promise Arabic TTS until a real sample is
   heard on Windows.

### Translation
1. Pick an offline pack. **Argos Translate** (OpenNMT models, per
   language pair) is the usual offline choice; models are downloaded
   per pair and must be checksum-pinned before use.
2. **Never send document text to an online translator without explicit
   per-document user consent.** Offline-first is the requirement in
   the features catalogue (§C).
3. Quality varies wildly by language pair; Arabic↔English needs a
   real evaluation sample before any promise.

## Related: semantic search

Same reasoning, recorded here for completeness: semantic search is
deferred, not implemented. There is no verified local embedding path
— shipping one would require downloading an embedding model from an
unvetted source (no checksum-pinned model chosen for this app) plus a
vector store. Full-text search (SQLite FTS5) is implemented instead
(see `core/src/search.rs`).
