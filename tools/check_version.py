#!/usr/bin/env python3
"""Check that Cargo.toml and the Stream Deck manifest agree on a version."""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from pathlib import Path

MANIFEST = Path("com.theblackmini.ytmrs.sdPlugin/manifest.json")


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--tag",
        help="release tag that must match the package version, for example v1.2.3",
    )
    return parser.parse_args()


def main() -> int:
    args = parse_args()
    root = Path(__file__).resolve().parent.parent

    metadata = json.loads(
        subprocess.check_output(
            ["cargo", "metadata", "--no-deps", "--format-version", "1"],
            cwd=root,
            text=True,
        )
    )
    version = metadata["packages"][0]["version"]
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        print(
            f"Cargo.toml version {version!r} must be a stable x.y.z version",
            file=sys.stderr,
        )
        return 1

    manifest = json.loads((root / MANIFEST).read_text(encoding="utf-8"))
    expected_manifest = f"{version}.0"
    if manifest.get("Version") != expected_manifest:
        print(
            f"manifest Version {manifest.get('Version')!r} does not match "
            f"Cargo.toml version {version!r} (expected {expected_manifest!r})",
            file=sys.stderr,
        )
        return 1

    if args.tag is not None:
        expected_tag = f"v{version}"
        if args.tag != expected_tag:
            print(
                f"tag {args.tag!r} does not match the Cargo.toml version "
                f"(expected {expected_tag!r})",
                file=sys.stderr,
            )
            return 1

    print(version)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
