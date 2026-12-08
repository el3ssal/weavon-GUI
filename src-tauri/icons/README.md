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

The weavon-GUI logo (designed by Ahmed, 8 Dec 2026): a document cut by a
diagonal band. The OS icon files use the solid variant — black document,
grey band — fitted to the canvas with ~8% padding. Inside the app the logo
is theme-aware (`LogoMark` in `src/components/icons.tsx`): solid black in
light mode, white outline in dark mode. Source SVGs live in `src/assets/`
(`logo-light.svg`, `logo-dark.svg`).

`tray.rgba` is the system-tray icon: the same logo with a white outline
(source `src/assets/logo-tray.svg`), so it stays visible on both light
and dark Windows taskbars. It is stored as raw 48×48 RGBA bytes and
embedded with `include_bytes!`, deliberately avoiding an
image-decoding dependency for one small icon.

To regenerate after a design change, re-render every size from the source
SVG and rewrite the entries in `icons.b64.json` (base64 of the new files) —
do not commit binary icons directly.

## Files expected by `tauri.conf.json`

`128x128.png`, `128x128@2x.png`, `32x32.png`, `icon.png`, `icon.ico`,
`icon.icns`, plus the Windows Store square logos (`Square*.png`,
`StoreLogo.png`).
