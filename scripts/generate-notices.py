#!/usr/bin/env python3
"""Regenerate the transitive dependency lists in THIRD_PARTY_NOTICES.md.

Reproducible from the repository alone (no private paths):

    cargo metadata --format-version 1 --locked \\
        --manifest-path src-tauri/Cargo.toml > /tmp/cargo-metadata.json
    python3 scripts/generate-notices.py /tmp/cargo-metadata.json

The script prints the "Rust crates by license" and "npm packages by
license" sections (grouped by SPDX license expression, sorted, with
counts) to stdout; paste them over the corresponding sections of
THIRD_PARTY_NOTICES.md and review the diff. The npm list is read from
package-lock.json at the repo root. Local workspace crates (no registry
source) are excluded from the Rust list.
"""
import json
import sys
from collections import defaultdict
from pathlib import Path


def section(title, groups):
    lines = [f"### {title}", ""]
    for license_expr in sorted(groups, key=lambda k: (-len(groups[k]), k)):
        pkgs = sorted(groups[license_expr])
        lines.append(f"### {license_expr} — {len(pkgs)}")
        lines += [f"- {name} {version}" for name, version in pkgs]
        lines.append("")
    return lines


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    metadata = json.loads(Path(sys.argv[1]).read_text())
    rust = defaultdict(list)
    for pkg in metadata["packages"]:
        if not pkg.get("source"):
            continue  # local workspace crate
        rust[pkg.get("license") or "UNKNOWN"].append((pkg["name"], pkg["version"]))

    lock = json.loads((Path(__file__).parent.parent / "package-lock.json").read_text())
    npm = defaultdict(list)
    for path, entry in lock["packages"].items():
        if not path:
            continue  # root package
        name = path.split("node_modules/")[-1]
        npm[entry.get("license") or "UNKNOWN"].append((name, entry["version"]))

    out = section("Rust crates by license", rust)
    out += section("npm packages by license", npm)
    print("\n".join(out).rstrip())
    print(
        f"\n<!-- {sum(len(v) for v in rust.values())} crates.io packages, "
        f"{sum(len(v) for v in npm.values())} npm packages -->",
        file=sys.stderr,
    )


if __name__ == "__main__":
    main()
