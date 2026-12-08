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
diagonal band. The OS icon files (approved by Ahmed, 8 Dec 2026) use the
solid variant — black document, grey band — large (~90% of the tile
height) inside a **sharp-cornered white square tile**, so the icon reads
on dark taskbars and desktops; the favicon (`public/favicon.svg`) uses the
same white-tile design for dark browser themes. Inside the app the logo
stays theme-aware (`LogoMark` in `src/components/icons.tsx`): solid black
in light mode, white outline in dark mode. Source SVGs live in
`src/assets/` (`logo-os.svg` for the OS icon/favicon, `logo-light.svg`,
`logo-dark.svg`, `logo-tray.svg`).

Note: Windows caches app icons, so after updating, the old icon may keep
showing on the taskbar/desktop until the cache refreshes (re-pinning or
signing out/in usually forces it). This cache behaviour has not been
tested on a real Windows machine yet.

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
