# AI Secrets — Storage Design (Phase 3)

**Date:** 2026-12-06 | **Status:** Implemented (`core/src/ai.rs`).

## Rule

**API keys are stored ONLY in the OS credential store, via the `keyring`
crate (v3). They are NEVER stored in the settings table, the SQLite
database, job logs, or source files.**

## How it works

| Piece | Storage |
|---|---|
| Provider config (`id`, `provider`, `model`, `endpoint`, `enabled`) | `settings` table, key `ai_providers`, JSON array. No secrets. |
| API key per provider | OS credential store, service `weavon-gui`, username = provider id |
| Pending AI edits | In-memory only (`AiEditStore`, `Arc` in app state). Never persisted. |

Backends by OS (provided by the `keyring` crate):

- **Windows:** Windows Credential Manager.
- **Linux:** Secret Service (D-Bus; needs gnome-keyring / KWallet running).
- **macOS:** Keychain (not tested here).

## Diagnostics

`ai_diagnostics` probes the keyring backend by reading a sentinel entry:
"no entry" means the backend answered (available); any other error is
reported verbatim as the reason with `keyring_available: false`.
On this headless Linux VM there is no Secret Service daemon, so the
diagnostics report the backend as unavailable — key operations fail
with that reason instead of silently falling back to disk. There is no
disk fallback by design.

## Edit review flow

1. `ai_preview_edit(provider_id, path, text, instruction)` → provider
   proposes an edit; the command returns `{edit_id, diff, proposed_text}`.
   Nothing is written to disk.
2. `ai_accept_edit(edit_id)` → writes the proposed text to the file.
3. `ai_reject_edit(edit_id)` → discards the proposal; the file is untouched.
4. An edit id resolves exactly once; a second accept/reject errors.

## Providers in this round

- `local-stub` — built-in, deterministic, offline, needs no key. Rules:
  instruction containing "uppercase" → uppercase; "lowercase" →
  lowercase; "trim" → strip trailing whitespace per line; otherwise
  capitalise the first letter of each line. Same input always yields
  the same output (unit-tested).
- Any other provider id → `preview_edit` errors with an explicit
  "no network implementation in this round" message. **No real HTTP
  provider is implemented and no network code to external providers
  exists in this round.** `AiProviderClient` is the extension point: a
  future implementation reads the key from the secret store at call
  time (never logs it) and calls the provider's API.

## What is NOT stored, ever

- API keys in `settings` / SQLite / logs / `result_json` / snapshots.
- Full document text in the database (pending edits live in memory only
  until accepted, and then only as the user's own file on disk).

## Test evidence

`core/src/ai.rs` unit tests: memory-store round-trip, providers saved
without keys in settings JSON (asserted: the raw settings value does
not contain the key), provider validation, stub determinism, line diff,
and the full preview → accept / preview → reject flow including
double-resolve rejection. Integration tests in
`core/tests/phase3_integration.rs` cover diagnostics + the stub flow
end to end.
