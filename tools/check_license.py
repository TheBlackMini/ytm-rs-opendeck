#!/usr/bin/env python3
"""Check that the license declared in Cargo.toml matches the LICENSE file."""

from __future__ import annotations

import sys
import tomllib
from pathlib import Path

# SPDX identifier -> text that must appear in the LICENSE file.
LICENSE_FILES = {
    "GPL-3.0-only": "GNU GENERAL PUBLIC LICENSE",
    "MIT": "MIT License",
}


def main() -> int:
    root = Path(__file__).resolve().parent.parent
    with (root / "Cargo.toml").open("rb") as file:
        cargo = tomllib.load(file)

    declared = cargo.get("package", {}).get("license")
    if declared not in LICENSE_FILES:
        print(f"Cargo.toml declares unsupported license {declared!r}", file=sys.stderr)
        return 1

    license_file = root / "LICENSE"
    if not license_file.is_file():
        print("missing LICENSE", file=sys.stderr)
        return 1

    expected = LICENSE_FILES[declared]
    if expected not in license_file.read_text(encoding="utf-8"):
        print(
            f"LICENSE does not contain the text for {declared} ({expected!r})",
            file=sys.stderr,
        )
        return 1

    print(f"license ok: {declared}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
