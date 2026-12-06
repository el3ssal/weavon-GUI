# src-tauri/resources/ — staged license files (not committed)

This directory is populated at setup / CI time, never by hand:

- `weavon/LICENSE-MIT`, `weavon/LICENSE-APACHE`,
  `weavon/THIRD_PARTY_LICENSES.html`, `weavon/THIRD_PARTY_NOTICES.md` —
  copied from the pinned Weavon v0.2.0 release archive by
  `scripts/fetch-engine.sh` (Linux dev) and by the "Stage Weavon license
  files" step in `.github/workflows/windows.yml` (Windows CI).
- Our own `LICENSE-MIT` / `LICENSE-APACHE` live at the repository root and
  are referenced from `tauri.conf.json` as `../LICENSE-MIT` /
  `../LICENSE-APACHE`.

All of it is bundled into the installed app via `bundle.resources` in
`src-tauri/tauri.conf.json`, so the Windows installer ships the app's and
the engine's license files together (Apache-2.0 §4 requires the license
text to accompany redistribution).

Do not commit anything else here. If `npm run tauri build` fails with a
missing-resource error, run `./scripts/fetch-engine.sh` (or the CI staging
step) first.
