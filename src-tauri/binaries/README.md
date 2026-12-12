# Weavon engine binary (dev)

The engine binary is **fetched at setup, not committed to git**. The GitHub
connector can only push text files, so no binary is vendored in this
directory anymore (the previously vendored Linux binary was removed from the
working tree in Dec 2026; it remains in local git history only).

## Fetch it (Linux)

```sh
./scripts/fetch-engine.sh
```

It downloads the official release tarball
`weavon-v0.3.0-x86_64-unknown-linux-gnu.tar.gz` (6,517,499 bytes), verifies
its SHA-256 against the pinned value, extracts the binary here, and verifies
the extracted binary's SHA-256 too.

- Tarball SHA-256 (official `SHA256SUMS.txt`, verified 2026-12-07):
  `ffe74a7d08e9ecf68b7690189ff8c11e1626b6caf279608a3a511109e9991712`
- Extracted binary SHA-256 (reference value, verified 2026-12-07):
  `b9dedf2d1c8a2881eac8dd7607bc90b0788c0fbb023442743158e9624cbf41a5`
- `weavon --version` → `weavon 0.3.0` (compatible with Pandoc 3.14),
  Features: `+server +lua`.

## How the app finds the engine

The Rust adapter resolves the binary in this order:

1. `WEAVON_GUI_ENGINE_PATH` environment variable (explicit override, dev only).
2. Sidecar in this directory matching the host triple
   (`weavon-<target-triple>`; on Windows: `weavon.exe` next to the app).
3. `weavon` on `PATH` (last resort, version-checked; must be exactly v0.3.0).

## Windows

The Windows binary is downloaded at packaging time by
`.github/workflows/windows.yml` from the pinned release asset
`weavon-v0.3.0-x86_64-pc-windows-msvc.zip` and its SHA-256 is verified
(`489b347f1c4f491e0e9ed57233ed7da7e370b9ecca9f497ec75b83f7fedd6361`)
before bundling. See `documentation/ENGINE_PIN.md`.

## Replacing the binary

Do not drop in a different version. A version bump requires updating
`documentation/ENGINE_PIN.md`, `THIRD_PARTY_NOTICES.md`, the capability allowlist,
`scripts/fetch-engine.sh`, and re-running the engine audit tests.
