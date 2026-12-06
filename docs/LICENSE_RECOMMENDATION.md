# License recommendation for weavon-GUI

> **This is a recommendation, not a legal decision. The choice is Ahmed's.**
> No `LICENSE` file is created by this document. Do not publish the
> repository as open source until the owner picks a license and a `LICENSE`
> file exists.

## Facts

- **Copyright holder:** Ahmed Ashraf Elassal (the owner and author). No other
  copyright ownership is claimed or invented here. If other contributors
  submit code, they keep copyright in their own contributions unless they
  agree otherwise (see `CONTRIBUTING.md`).
- **Upstream engine:** Weavon (https://github.com/weavon/weavon) is licensed
  **MIT OR Apache-2.0** (dual). The bundled engine binary ships its own
  `LICENSE-MIT`, `LICENSE-APACHE`, and `THIRD_PARTY_LICENSES.html`. Choosing
  a license for weavon-GUI does **not** change the upstream license, and the
  upstream license files must stay bundled (see `THIRD_PARTY_NOTICES.md`).
- **Existing declaration:** `src-tauri/core/Cargo.toml` already declares
  `license = "MIT OR Apache-2.0"` for the shared core crate. The app crate
  (`src-tauri/Cargo.toml`) declares no license yet. Whatever the owner picks,
  the two manifests must be made consistent.
- **Current state:** no `LICENSE` file exists, so the code is currently
  **all rights reserved by default** — nobody may legally reuse it until a
  license is added.

## Options compared

### Option 1 — MIT OR Apache-2.0 (dual) — RECOMMENDED

The same dual license as the upstream engine and as the core crate already
declares. Downstream users may choose either license.

- **For it:** consistent with upstream (no license friction for anyone
  already using Weavon); the standard convention for Rust crates, so the
  ecosystem understands it immediately; includes Apache-2.0's patent grant
  for users who pick Apache; maximal downstream flexibility; the core crate
  already says this, so nothing needs changing there.
- **Against it:** two license texts to ship (both are short and standard);
  marginally more complex to explain than a single license.
- **Compatibility:** MIT and Apache-2.0 are both permissive and mutually
  compatible; dual licensing is the norm in Rust (`serde`, `tokio`, `tauri`
  itself are all MIT OR Apache-2.0).

### Option 2 — MIT alone

The simplest permissive license: do almost anything, keep the copyright
notice.

- **For it:** one short file, universally understood, lowest friction.
- **Against it:** no express patent grant (relevant if the project ever
  attracts corporate contributors); diverges from the upstream dual license
  and from the core crate's existing declaration (which would need changing).

### Option 3 — Apache-2.0 alone

Permissive, with an express patent grant and a defensive patent-termination
clause, plus NOTICE-file and change-documentation requirements.

- **For it:** strongest patent protection for the project and its users;
  preferred by some companies.
- **Against it:** more obligations for downstream users (NOTICE handling,
  documenting changes); diverges from upstream and from the core crate's
  declaration.

## Recommendation

**Adopt MIT OR Apache-2.0 (Option 1)** for all weavon-GUI application code,
for these reasons:

1. It matches the upstream Weavon license exactly, so the bundled engine and
   the app never create a licensing mismatch.
2. It matches what `src-tauri/core/Cargo.toml` already declares.
3. It is the Rust ecosystem default, which is where the project's
   contributors will come from.
4. It gives every downstream user the most choice while retaining Apache's
   patent grant for those who want it.

If the owner prefers absolute simplicity over the patent grant, MIT alone
(Option 2) is the acceptable fallback — but then the core crate's `license`
field must be changed to match, and the decision should be recorded.

## What the owner must do to adopt it

1. Pick one of the options above (or instruct a different license).
2. Add a `LICENSE-MIT` and `LICENSE-APACHE` file (for the dual option) at the
   repository root, with the copyright line:
   `Copyright (c) 2026 Ahmed Ashraf Elassal`.
3. Set `license = "MIT OR Apache-2.0"` in `src-tauri/Cargo.toml` (app crate)
   to match the core crate.
4. Keep `THIRD_PARTY_NOTICES.md` current (it already records the upstream
   dual license).
5. Record the decision in the tracker. Changing the license later requires
   the consent of every contributor whose code is in the tree, so decide
   before accepting external contributions.

## What not to do

- Do not invent a different copyright holder or date.
- Do not add a license file the owner has not chosen.
- Do not use a copyleft license (GPL/AGPL) without a deliberate decision:
  it would restrict how the app can be distributed and would conflict with
  the project's distribution goals (WinGet, Microsoft Store).
- Do not present the app as "open source" in the README or metadata until
  the `LICENSE` file exists.
