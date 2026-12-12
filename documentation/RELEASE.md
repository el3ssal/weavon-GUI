# Releasing weavon-GUI

Releases are automated by `.github/workflows/release.yml` on version
tags. The build itself is `.github/workflows/windows.yml` (read-only
permissions); only the release job in `release.yml` holds
`contents: write`, and it only stages already-built artifacts and
attaches them to the GitHub Release.

## Normal release

1. Bump the version in all four places and keep them identical:
   `package.json`, `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml`,
   `src-tauri/core/Cargo.toml`. CI fails fast if they drift.
2. Move the `CHANGELOG.md` `[Unreleased]` entries under the new
   version heading with the release date.
3. Merge to `main` with green CI.
4. Tag and push: `git tag vX.Y.Z && git push origin vX.Y.Z`.
   The tag must equal the app version or the build fails before
   anything is published.
5. The workflow builds the NSIS installer, the MSI and the portable
   zip, stages them under their public names
   (`weavon-GUI_X.Y.Z_x64-setup.exe`, `weavon-GUI_X.Y.Z_x64_en-US.msi`,
   `weavon-GUI-X.Y.Z-portable-x64.zip`), generates `SHA256SUMS.txt`,
   and publishes the release. A missing or duplicated asset fails
   the release job explicitly — no partial release is published.
6. Verify the published release: four assets, hashes in
   `SHA256SUMS.txt` match the downloads, website download links
   point at the new version.

The build is unsigned; the release notes say so and point at
`SHA256SUMS.txt` verification (SmartScreen warning expected).

## Manual fallback

If the release workflow is broken and a release cannot wait:

1. Run the **Windows build** workflow manually (`workflow_dispatch`)
   on the release commit and wait for green.
2. Download the `weavon-GUI-windows` and `weavon-GUI-portable-windows`
   artifacts from that run.
3. Rename the portable zip to `weavon-GUI-X.Y.Z-portable-x64.zip`
   (drop the short-SHA suffix) and keep the installer/MSI names.
4. Generate `SHA256SUMS.txt` over the three assets
   (`Get-FileHash -Algorithm SHA256` on Windows, `sha256sum` on
   Linux), one `hash  filename` line per asset.
5. Create the GitHub Release for tag `vX.Y.Z` and attach exactly the
   four files. Reuse the notes text from `release.yml` (unsigned /
   SmartScreen / SHA-256 verification wording stays).
6. Fix the workflow afterwards; do not let the manual path become
   the norm.
