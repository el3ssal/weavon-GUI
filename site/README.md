# weavon-GUI website

Static site (plain HTML/CSS/JS, no build step, no trackers, no external
fonts/CDN). English: `index.html` + `install.html`, Arabic (RTL): `ar.html` +
`install-ar.html`, shared
`style.css` + `app.js`. Screenshots are real captures from the app on
Windows (2026-12-08), cropped of the Windows task/title bars.

Design system (v10 elevation, 2026-12-09): "editorial instrument" —
monochrome slate ink (#475569) on paper/black, alternating sections,
oversized lowercase headings, sentence-case labels, hero document fan,
opaque header with scrollspy + progress, Ctrl+K palette, sticky
workspace, full-window screenshots, Arabic RTL. One orchestrated hero
load; all other motion answers a state change (view transitions where
supported), `prefers-reduced-motion` respected. Engine benchmark figures
are quoted with attribution from weavon.org; the in-browser Markdown demo
is labeled as a demo of the idea, not the engine. Original design;
principles studied from weavon.org, nothing copied.

**Screenshot privacy:** no personal filesystem paths may appear in any
shot. Paths are shown only in the app's generic `C:\Users\...\` form;
verify every shot full-size (contact sheet + crops) before publishing,
and do not ship unused shots.

**Screenshot format:** each shot is an SVG wrapping a base64 JPEG
(`assets/shots/*.svg`). This is deliberate — binary JPG uploads through
the GitHub MCP arrive as base64 *text* and do not render. Keep new
screenshots SVG-wrapped unless a binary-safe push path is available.

## Publishing (GitHub Pages)

Published from the `gh-pages` branch (contents of this `site/` folder at
the branch root) at https://el3ssal.github.io/weavon-GUI/ — Pages source:
"Deploy from a branch", Branch: `gh-pages`, Folder: `/ (root)`.

To update: copy the new `site/` contents onto `gh-pages` in a normal
(non-force) commit, then verify the live URL serves the new version.
