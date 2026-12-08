# weavon-GUI website

Static site (plain HTML/CSS, no build step, no trackers, no external
fonts/CDN). English: `index.html`, Arabic (RTL): `ar.html`.
Screenshots are real captures from the app on Windows (2026-12-08),
cropped of the Windows task/title bars and resized.

## Publishing (GitHub Pages)

The site is published from the `gh-pages` branch (contents of this
`site/` folder at the branch root), served at
https://el3ssal.github.io/weavon-GUI/ once Pages is enabled in
repo Settings -> Pages -> Source: "Deploy from a branch",
Branch: `gh-pages`, Folder: `/ (root)`.

To update the published site after changing files here, copy the new
`site/` contents onto `gh-pages` in a normal (non-force) commit.
