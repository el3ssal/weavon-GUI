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
`weavon-v0.3.1-x86_64-unknown-linux-gnu.tar.gz` (7,564,826 bytes), verifies
its SHA-256 against the pinned value, extracts the binary here, and verifies
the extracted binary's SHA-256 too.

- Tarball SHA-256 (official `SHA256SUMS.txt`, verified 2026-12-16):
  `737de0503131d3741b324823d593f6bfe07a8b92a99a1b6a376ef54831aaba6e`
- Extracted binary SHA-256 (reference value, verified 2026-12-16):
  `a3bfc0df929b17a49a3ff12b345026b91464bc821475dc58615e295492139e9e`
- `weavon --version` → `weavon 0.3.1` (compatible with Pandoc 3.14),
  Features: `+server +lua`.

## How the app finds the engine

The Rust adapter resolves the binary in this order:

1. `WEAVON_GUI_ENGINE_PATH` environment variable (explicit override, dev only).
2. Sidecar in this directory matching the host triple
   (`weavon-<target-triple>`; on Windows: `weavon.exe` next to the app).
3. `weavon` on `PATH` (last resort, version-checked; must be exactly v0.3.1).

## Windows

The Windows binary is downloaded at packaging time by
`.github/workflows/windows.yml` from the pinned release asset
`weavon-v0.3.1-x86_64-pc-windows-msvc.zip` and its SHA-256 is verified
(`cb9502f9d928cff9c946f84203c508c08a7b5a6a25e6d35936691f5b72c73710`)
before bundling. See `documentation/ENGINE_PIN.md`.

## Replacing the binary

Do not drop in a different version. A version bump requires updating
`documentation/ENGINE_PIN.md`, `THIRD_PARTY_NOTICES.md`, the capability allowlist,
`scripts/fetch-engine.sh`, and re-running the engine audit tests.
