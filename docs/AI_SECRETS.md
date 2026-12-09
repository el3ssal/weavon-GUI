# AI Secrets — Storage Design (Phase 3)

> **Historical record.** This document describes the state at its date
> (see header); numbers and status in it are as of then and are not kept
> current. For the present state see `README.md`, `ROADMAP.md`, and
> `docs/ENGINE_PIN.md`.


**Date:** 2026-12-06, updated 2026-12-08 (real providers) | **Status:** Implemented (`core/src/ai.rs`).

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

## Providers

- `local-stub` — built-in, deterministic, offline, needs no key. Rules:
  instruction containing "uppercase" → uppercase; "lowercase" →
  lowercase; "trim" → strip trailing whitespace per line; otherwise
  capitalise the first letter of each line. Same input always yields
  the same output (unit-tested). Makes no network calls.
- Any configured provider — real OpenAI-compatible chat-completions
  call (`OpenAiCompatibleClient`, added 2026-12-08):
  `POST {endpoint}/chat/completions`, default endpoint
  `https://api.openai.com/v1` when none is configured. Covers OpenAI,
  OpenRouter (`https://openrouter.ai/api/v1`), Groq
  (`https://api.groq.com/openai/v1`), Together, and local servers
  (Ollama `http://localhost:11434/v1`, LM Studio) via a custom
  endpoint. The key is read from the secret store at call time, sent
  as a Bearer token only to that endpoint, and never logged; document
  text leaves the machine only in that explicit, user-triggered call.
  HTTPS is required except for loopback hosts (localhost / 127.0.0.1 /
  [::1], where no key is required); endpoint URLs with embedded
  credentials are rejected; redirects are not followed; timeout
  120 s; response size capped. Errors carry stable codes
  (`ai_error:<code>:<detail>`) that the UI localises (Arabic/English);
  the detail is sanitised and never contains the key. Disabled or
  unknown providers error explicitly — no silent stub fallback.

## What is NOT stored, ever

- API keys in `settings` / SQLite / logs / `result_json` / snapshots.
- Full document text in the database (pending edits live in memory only
  until accepted, and then only as the user's own file on disk).

## Test evidence

`core/src/ai.rs` unit tests: memory-store round-trip, providers saved
without keys in settings JSON (asserted: the raw settings value does
not contain the key), provider validation, stub determinism, line diff,
and the full preview → accept / preview → reject flow including
double-resolve rejection. The OpenAI-compatible client is tested
against a local mock HTTP server on 127.0.0.1 (no real network, no
real keys): success (asserts path, Bearer header, model, text),
localhost without a key, 401/404/429 error mapping with key
non-leakage, malformed/empty responses, timeout, missing-key and
disabled-provider refusal, endpoint validation (https required,
loopback http allowed). Integration tests in
`core/tests/phase3_integration.rs` cover diagnostics + the stub flow
end to end. **Not yet verified:** a real call to a real provider with
a real key — that is the owner's test with his own key.
