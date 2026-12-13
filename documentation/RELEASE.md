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

## Proof checklist for the next tag (first automated release)

`release.yml` landed after v0.1.1, so the next tag is its first real
proof. Do not call the workflow "proven" until every box below is
checked against that run; record the run URL and asset hashes in the
release notes / project record.

Before tagging:

- [ ] Version bumped identically in the four files above; `CHANGELOG.md`
      heading + date set; counters on the website (`docs/index.html`,
      `docs/ar.html`) re-verified against source (Rust `#[test]` count,
      EN/AR i18n key count) — initial HTML text must equal the final
      `data-count` value so no-JS visitors never see `0`.
- [ ] `main` CI green judged from the actual Actions run for the head
      SHA (not the combined-status endpoint).
- [ ] Tag is exactly `vX.Y.Z` and equals the app version; no existing
      release/tag with that name.

During the run:

- [ ] `build` job (reused `windows.yml`) green: fmt, clippy, Rust +
      frontend tests, NSIS + MSI + portable artifacts uploaded.
- [ ] `release` job: tag/version gate passed, exactly one `*-setup.exe`,
      one `*.msi`, one `*-portable-*.zip` staged, `SHA256SUMS.txt`
      generated over the three assets, publish step reports the
      release URL and four asset names.

After publishing:

- [ ] Release page shows exactly four assets with the public names
      `weavon-GUI_X.Y.Z_x64-setup.exe`, `weavon-GUI_X.Y.Z_x64_en-US.msi`,
      `weavon-GUI-X.Y.Z-portable-x64.zip`, `SHA256SUMS.txt`.
      Note: the portable name differs from v0.1.1's
      `weavon-GUI-0.1.1-portable-windows-x64-<sha>.zip` — update every
      website download link (EN + AR, home + install pages) to the new
      names, then re-check the live pages.
- [ ] Download all four assets fresh; `sha256sum -c SHA256SUMS.txt`
      (or `Get-FileHash`) matches for the three binaries.
- [ ] Release notes state unsigned / SmartScreen / SHA-256 wording and
      the pinned engine version; no code-signing claim.
- [ ] Install the setup.exe on Windows, launch, convert a sample file;
      unzip the portable build and launch it once.
- [ ] Website version badges/links updated to the new version and
      verified live; README status line updated.

If the run fails: nothing partial should be published (missing or
duplicated assets fail the release job). Fix on `main`, then either
re-run the failed job or delete the tag, re-tag the fixed commit, and
push again — never move a tag that already has a published release
with downloaded assets; cut a new patch version instead. Use the
manual fallback above only if the release cannot wait, and still
complete the "After publishing" checks.
