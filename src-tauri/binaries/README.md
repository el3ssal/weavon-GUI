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
`weavon-v0.3.3-x86_64-unknown-linux-gnu.tar.gz` (9,171,011 bytes), verifies
its SHA-256 against the pinned value, extracts the binary here, and verifies
the extracted binary's SHA-256 too.

- Tarball SHA-256 (official `SHA256SUMS.txt`, verified 2026-12-27):
  `848363283791c439af92ecd895d13e401e6d53badca9bec8fd862354977c728b`
- Extracted binary SHA-256 (reference value, verified 2026-12-27):
  `69d518d008429d4a093ebac0de3c18f8535b58e617420b37755059476100c064`
- `weavon --version` → `weavon 0.3.3` (compatible with Pandoc 3.15),
  Features: `+server +lua +pdf-edit +office-edit +index`.

## How the app finds the engine

The Rust adapter resolves the binary in this order:

1. `WEAVON_GUI_ENGINE_PATH` environment variable (explicit override, dev only).
2. Sidecar in this directory matching the host triple
   (`weavon-<target-triple>`; on Windows: `weavon.exe` next to the app).
3. `weavon` on `PATH` (last resort, version-checked; must be exactly v0.3.3).

## Windows

The Windows binary is downloaded at packaging time by
`.github/workflows/windows.yml` from the pinned release asset
`weavon-v0.3.3-x86_64-pc-windows-msvc.zip` and its SHA-256 is verified
(`92f5db52bcf80481eea0c924f81c9cc408882e97c93b972f79776dee196345d9`)
before bundling. See `documentation/ENGINE_PIN.md`.

## Replacing the binary

Do not drop in a different version. A version bump requires updating
`documentation/ENGINE_PIN.md`, `THIRD_PARTY_NOTICES.md`, the capability allowlist,
`scripts/fetch-engine.sh`, and re-running the engine audit tests.
