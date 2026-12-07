#!/usr/bin/env bash
# fetch-engine.sh — download the pinned Weavon engine binary for local dev.
#
# The engine binary is NOT committed to git (it is a 13.7 MB binary, and the
# GitHub connector can only push text files). Run this once after cloning:
#   ./scripts/fetch-engine.sh
# It downloads the official release tarball, verifies its SHA-256 against the
# pinned value, and extracts the binary to src-tauri/binaries/.
# Windows CI does the equivalent download inside .github/workflows/windows.yml.
set -euo pipefail

VERSION="0.3.0"
TRIPLE="x86_64-unknown-linux-gnu"
TARBALL_SHA256="ffe74a7d08e9ecf68b7690189ff8c11e1626b6caf279608a3a511109e9991712"
EXPECTED_BINARY_SHA256="b9dedf2d1c8a2881eac8dd7607bc90b0788c0fbb023442743158e9624cbf41a5"

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT_DIR="$REPO_ROOT/src-tauri/binaries"
BIN_NAME="weavon-$TRIPLE"
TARBALL="weavon-v$VERSION-$TRIPLE.tar.gz"
URL="https://github.com/weavon/weavon/releases/download/v$VERSION/$TARBALL"

mkdir -p "$OUT_DIR"
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

echo "Downloading $URL ..."
curl -fsSL -o "$TMP_DIR/$TARBALL" "$URL"

echo "Verifying SHA-256 ..."
if command -v sha256sum >/dev/null 2>&1; then
  echo "$TARBALL_SHA256  $TMP_DIR/$TARBALL" | sha256sum -c -
elif command -v shasum >/dev/null 2>&1; then
  echo "$TARBALL_SHA256  $TMP_DIR/$TARBALL" | shasum -a 256 -c -
else
  echo "ERROR: neither sha256sum nor shasum is available." >&2
  exit 1
fi

echo "Extracting ..."
tar -xzf "$TMP_DIR/$TARBALL" -C "$TMP_DIR"
# The tarball contains a top-level versioned folder (same layout as the
# Windows zip): weavon-v$VERSION-$TRIPLE/weavon — NOT a bare binary at
# the archive root (the old mv path was wrong and failed).
BIN_IN_ARCHIVE="$TMP_DIR/weavon-v$VERSION-$TRIPLE/weavon"
if [ ! -f "$BIN_IN_ARCHIVE" ]; then
  echo "ERROR: binary not found at $BIN_IN_ARCHIVE after extraction." >&2
  exit 1
fi
mv "$BIN_IN_ARCHIVE" "$OUT_DIR/$BIN_NAME"
chmod +x "$OUT_DIR/$BIN_NAME"

echo "Verifying extracted binary SHA-256 ..."
if command -v sha256sum >/dev/null 2>&1; then
  ACTUAL="$(sha256sum "$OUT_DIR/$BIN_NAME" | awk '{print $1}')"
else
  ACTUAL="$(shasum -a 256 "$OUT_DIR/$BIN_NAME" | awk '{print $1}')"
fi
if [ "$ACTUAL" != "$EXPECTED_BINARY_SHA256" ]; then
  echo "ERROR: extracted binary SHA-256 mismatch (got $ACTUAL)." >&2
  rm -f "$OUT_DIR/$BIN_NAME"
  exit 1
fi

# Stage the engine's license files next to the binary. The release archive
# ships LICENSE-MIT, LICENSE-APACHE, THIRD_PARTY_LICENSES.html and
# THIRD_PARTY_NOTICES.md; they are bundled into the installed app via
# `bundle.resources` in src-tauri/tauri.conf.json (Apache-2.0 §4 requires
# the license text to accompany redistribution). Windows CI stages the
# same files from the Windows zip (see .github/workflows/windows.yml).
LICENSE_DIR="$REPO_ROOT/src-tauri/resources/weavon"
mkdir -p "$LICENSE_DIR"
for f in LICENSE-MIT LICENSE-APACHE THIRD_PARTY_LICENSES.html THIRD_PARTY_NOTICES.md; do
  if [ ! -f "$TMP_DIR/weavon-v$VERSION-$TRIPLE/$f" ]; then
    echo "ERROR: license file $f missing from the release archive." >&2
    exit 1
  fi
  cp "$TMP_DIR/weavon-v$VERSION-$TRIPLE/$f" "$LICENSE_DIR/$f"
done
echo "OK: license files staged in $LICENSE_DIR"

echo "OK: $OUT_DIR/$BIN_NAME"
"$OUT_DIR/$BIN_NAME" --version
