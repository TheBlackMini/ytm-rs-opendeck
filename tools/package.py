#!/usr/bin/env python3
"""Build the plug-in and write the installable archive.

The plug-in is a native binary now, so the archive is built from the compiled
release binary plus the `.sdPlugin` folder. Python's zipfile keeps the archive
portable without needing Node, a zip command, or extra crates.
"""

from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

PLUGIN = "com.theblackmini.ytmrs.sdPlugin"
ARCHIVE = "com.theblackmini.ytmrs.streamDeckPlugin"


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--target",
        help="Rust target triple to build (defaults to the host target)",
    )
    parser.add_argument(
        "--output",
        type=Path,
        help=f"archive to write, relative to the repository root (default: dist/{ARCHIVE})",
    )
    parser.add_argument(
        "--skip-build",
        action="store_true",
        help="reuse an existing release binary instead of running cargo build",
    )
    return parser.parse_args()


def main() -> int:
    args = parse_args()
    root = Path(__file__).resolve().parent.parent
    source = root / PLUGIN
    if not (source / "manifest.json").is_file():
        print(f"missing {source / 'manifest.json'}", file=sys.stderr)
        return 1

    cargo = shutil.which("cargo")
    if cargo is None and not args.skip_build:
        print("cargo is not on PATH", file=sys.stderr)
        return 1

    if not args.skip_build:
        command = [cargo, "build", "--release", "--locked"]
        if args.target:
            command += ["--target", args.target]
        subprocess.run(command, cwd=root, check=True)

    is_windows = os.name == "nt" or (args.target or "").endswith("windows-msvc")
    binary_name = "ytm-rs-streamdeck" + (".exe" if is_windows else "")
    profile = root / "target"
    if args.target:
        profile /= args.target
    binary = profile / "release" / binary_name
    if not binary.is_file():
        print(f"missing {binary}", file=sys.stderr)
        return 1

    target = args.output if args.output is not None else Path("dist") / ARCHIVE
    if not target.is_absolute():
        target = root / target
    target.parent.mkdir(parents=True, exist_ok=True)

    with tempfile.TemporaryDirectory(dir=target.parent) as temporary:
        stage = Path(temporary) / PLUGIN
        shutil.copytree(source, stage, ignore=shutil.ignore_patterns("bin"))
        bindir = stage / "bin"
        bindir.mkdir()
        shutil.copy2(binary, bindir / binary_name)

        # The GPL requires the license text to accompany binary distributions.
        license_file = root / "LICENSE"
        if license_file.is_file():
            shutil.copy2(license_file, stage / "LICENSE")

        with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED) as archive:
            for path in sorted(stage.rglob("*")):
                if path.is_file():
                    archive.write(path, path.relative_to(stage.parent))

    size = target.stat().st_size
    try:
        display = target.relative_to(root)
    except ValueError:
        display = target
    print(f"wrote {display} ({size} bytes)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
