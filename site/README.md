# weavon-GUI website

Static site (plain HTML/CSS/JS, no build step, no trackers, no external
fonts/CDN). English: `index.html`, Arabic (RTL): `ar.html`, shared
`style.css` + `app.js`. Screenshots are real captures from the app on
Windows (2026-12-08), cropped of the Windows task/title bars.

Design system (v3 polish, 2026-12-09): monochrome with slate ink (#475569),
alternating black/white sections, one segmented-control pattern with a
sliding thumb, hero document fan, bottom dock with scrollspy, Ctrl+K
palette, motion only on state change, `prefers-reduced-motion` respected.
Original design; principles studied from weavon.org, nothing copied.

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
