# Plugin security note

> **Historical record.** This document describes the state at its date
> (see header); numbers and status in it are as of then and are not kept
> current. For the present state see `README.md`, `ROADMAP.md`, and
> `documentation/ENGINE_PIN.md`.


**Date:** 2026-12-06 | **Scope:** `src-tauri/core/src/mobile/plugins.rs`
(Phase 4). This is a review note for the permission model as built,
not a full security audit.

## Threat model

A plugin is **untrusted third-party code** that the user installs
into an app holding their documents. Assume a malicious or buggy
plugin will try to:

1. Read documents the user never meant to share with it.
2. Modify or delete documents (including the library database).
3. Exfiltrate document content over the network.
4. Run conversions or OCR as a confused deputy — e.g. converting a
   document the user never selected, or OCR-ing a private scan.
5. Escalate: use one granted permission to obtain another
   (e.g. use `read-library` paths to feed `read-documents`, or use
   `network` to fetch and run further code).
6. Persist across reinstalls or hide its permissions (manifest
   tampering, policy-file tampering).

Out of scope for this model: attacks on the OS, the WebView, or the
engine binary itself; a compromised user account; physical device access.

## What the model prevents

- **Unlisted permissions are denied by default.** `PolicyStore::evaluate`
  returns `Deny` unless an explicit `allow` entry exists. A plugin
  cannot gain a capability by simply not mentioning it — and
  `PluginHost::call` additionally requires the permission to be in
  the plugin's own manifest, so a plugin cannot use a permission it
  never even requested.
- **Explicit deny wins.** A `deny` entry overrides an earlier `grant`
  for the same plugin + permission, and revoking a grant falls back
  to deny. There is no "allow by default" path anywhere.
- **Unknown permissions cannot be smuggled in.** `Permission` is a
  closed enum; manifest parsing rejects unknown permission strings,
  duplicate permissions, bad ids, non-semver versions, and entry
  points that are absolute or contain `..` (`PluginManifest::from_json`).
- **Every host call is checked.** `PluginHost::call` enforces the
  check on every call — there is no unchecked fast path and no
  cached "already authorized" state.
- **Policy is explicit and auditable.** Grants/denies serialize to a
  versioned JSON policy file (`PolicyStore::to_json` / `from_json`),
  so the user (and the UI) can inspect exactly what each plugin may do.

## What the model does NOT cover

- **It does not execute plugin code at all — and that is deliberate.**
  `PluginHost::call` is a dispatch stub that returns an
  acknowledgement; it loads no code, runs no JS/WASM, and spawns no
  process. Nothing in this round can be tricked into running plugin
  code, because there is no execution path to trick.
- **Confused-deputy *within* a granted permission is not prevented.**
  A plugin granted `read-documents` can read *any* document the host
  hands it, not just one file. Per-document scoping (capability
  URLs / per-file grants) is future work for the real host.
- **The policy file itself is not integrity-protected.** A process
  that can write the policy file can grant itself anything. The
  policy file must live in app-private storage and must never be
  writable by plugins. Signing or OS-keystore protection is future work.
- **Manifests are not signed.** A tampered manifest could claim
  fewer permissions than the code wants (to look harmless) or more
  (to be denied and look broken). Signature verification belongs
  with the future distribution story (plugin store / signed bundles).
- **No sandbox exists yet.** When real execution is added, the model
  above is necessary but not sufficient: the executor must also
  sandbox (no raw filesystem / process / network access outside the
  host APIs), cap CPU/memory/time, and keep the permission check in
  the host, never in plugin-reachable code.

## Why no dynamic code loading yet

Loading and running untrusted code is the single highest-risk step
in this feature. Doing it before the permission model, the policy
store, and the host-call enforcement exist would mean bolting
authorization onto an already-running executor — the order that
produces bypasses. The sequence is therefore: **model first
(this phase) → sandboxed executor later**, with the executor built
on `PluginHost::call`'s check, never around it. The executor design
must be reviewed against this threat model before it is attempted,
and must include: a JS/WASM sandbox with no ambient authority,
per-call permission checks in the host, resource limits, and a
kill switch (revoke → already-running plugin stops at the next call).
