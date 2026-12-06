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
`weavon-v0.2.0-x86_64-unknown-linux-gnu.tar.gz` (6,920,710 bytes), verifies
its SHA-256 against the pinned value, extracts the binary here, and verifies
the extracted binary's SHA-256 too.

- Tarball SHA-256 (official `SHA256SUMS.txt`, verified 2026-12-06):
  `7d85443c36619bb7328804484096a510e4b1aa67053511a62127d46492289590`
- Extracted binary SHA-256 (reference value, verified 2026-12-06):
  `291b14363358502e33f893b94fc53e083ef3f440703949670c0befba249f3b8f`
- `weavon --version` → `weavon 0.2.0` (compatible with Pandoc 3.13),
  Features: `+server +lua`.

## How the app finds the engine

The Rust adapter resolves the binary in this order:

1. `WEAVON_GUI_ENGINE_PATH` environment variable (explicit override, dev only).
2. Sidecar in this directory matching the host triple
   (`weavon-<target-triple>`; on Windows: `weavon.exe` next to the app).
3. `weavon` on `PATH` (last resort, version-checked; must be exactly v0.2.0).

## Windows

The Windows binary is downloaded at packaging time by
`.github/workflows/windows.yml` from the pinned release asset
`weavon-v0.2.0-x86_64-pc-windows-msvc.zip` and its SHA-256 is verified
(`8c90513a7afa66f3ac919afbbcf997f1da1b83e3e981dfba6e7bdf9eb86fa1ea`)
before bundling. See `docs/ENGINE_PIN.md`.

## Replacing the binary

Do not drop in a different version. A version bump requires updating
`docs/ENGINE_PIN.md`, `THIRD_PARTY_NOTICES.md`, the capability allowlist,
`scripts/fetch-engine.sh`, and re-running the engine audit tests.
