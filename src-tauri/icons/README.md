# App icons

The binary icon files (`*.png`, `*.ico`, `*.icns`) are **not committed to git**:
the GitHub connector can only push text files, so the icons are stored as
base64 text in `icons.b64.json` and decoded by `scripts/prepare-icons.mjs`.

## Regenerate

Icons are regenerated automatically before every `npm run build`
(package.json `"prebuild"`). To regenerate manually:

```sh
node scripts/prepare-icons.mjs
```

The decoded files are git-ignored; only `icons.b64.json` (this file's
sibling) is committed.

## Current icons

These are the default Tauri template icons (the Tauri logo) — placeholders
until custom `weavon-GUI` branding icons are designed. When branding lands,
replace the entries in `icons.b64.json` (regenerate it with a base64 encode
of the new files) — do not commit binary icons directly.

## Files expected by `tauri.conf.json`

`128x128.png`, `128x128@2x.png`, `32x32.png`, `icon.png`, `icon.ico`,
`icon.icns`, plus the Windows Store square logos (`Square*.png`,
`StoreLogo.png`).
