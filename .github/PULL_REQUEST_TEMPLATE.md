## Summary

<!-- What changed and why, in 2–5 sentences. Link the related issue: Fixes #N. -->

## Changes

- <!-- one bullet per logical change -->

## Verification evidence

<!-- Paste or link the evidence. A PR without evidence is not merged. -->

- [ ] `npm run build` passes
- [ ] `cargo test -p weavon_gui_core --locked` passes (state the count)
- [ ] `cargo clippy -p weavon_gui_core --locked --all-targets` — 0 warnings
- [ ] `cargo fmt --all --check` clean
- [ ] Windows CI (`.github/workflows/windows.yml`) green
- [ ] GUI behaviour verified on Windows (or: explicitly not verified — state why)

## Checklist

- [ ] No dead buttons or placeholder UI in this change.
- [ ] No new feature is advertised that the engine does not confirm.
- [ ] i18n keys added in both `en` and `ar` (if user-visible strings changed).
- [ ] `THIRD_PARTY_NOTICES.md` updated (if dependencies changed).
- [ ] `CHANGELOG.md` updated under `Unreleased`.
- [ ] No secrets, tokens, or API keys in the diff.
- [ ] No workflow or permission changes (or: described below and justified).

## Security notes

<!-- Anything a reviewer should look at: subprocess invocation, path handling,
secret storage, new dependencies, installer changes. Write "None" if there is
nothing. -->
