#!/usr/bin/env python3
"""Regenerate the plug-in's SVG icons from a few small shapes.

Kept in the tree so the artwork is easy to tweak without a drawing program.
Run: python3 tools/make_icons.py
"""

from __future__ import annotations

from pathlib import Path

RED = "#e23b3b"
WHITE = "#f4f4f5"
PLUGIN_NAME = "com.theblackmini.ytmrs.sdPlugin"


def icon(body: str, background: str | None = None) -> str:
    plate = (
        f'<rect x="4" y="4" width="64" height="64" rx="16" fill="{background}"/>'
        if background
        else ""
    )
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" width="72" height="72" '
        f'viewBox="0 0 72 72">{plate}{body}</svg>\n'
    )


def stroke(body: str, color: str = WHITE) -> str:
    return (
        f'<g fill="none" stroke="{color}" stroke-width="5" '
        f'stroke-linecap="round" stroke-linejoin="round">{body}</g>'
    )


ICONS = {
    "plugin": icon(
        f'<circle cx="36" cy="36" r="23" fill="{RED}"/>'
        f'<path d="M31 22v25a6 6 0 1 1-4-5.65V27l18-4v19a6 6 0 1 1-4-5.65V18z" '
        f'fill="{WHITE}"/>'
    ),
    "category": icon(
        f'<circle cx="36" cy="36" r="23" fill="{RED}"/>'
        f'<path d="M31 22v25a6 6 0 1 1-4-5.65V27l18-4v19a6 6 0 1 1-4-5.65V18z" '
        f'fill="{WHITE}"/>'
    ),
    "play": icon(f'<path d="M24 15l33 21-33 21z" fill="{WHITE}"/>'),
    "pause": icon(
        f'<rect x="20" y="15" width="11" height="42" rx="3" fill="{WHITE}"/>'
        f'<rect x="41" y="15" width="11" height="42" rx="3" fill="{WHITE}"/>'
    ),
    "next": icon(
        f'<path d="M17 16l27 20-27 20z" fill="{WHITE}"/>'
        f'<rect x="48" y="16" width="7" height="40" rx="2" fill="{WHITE}"/>'
    ),
    "previous": icon(
        f'<path d="M55 16L28 36l27 20z" fill="{WHITE}"/>'
        f'<rect x="17" y="16" width="7" height="40" rx="2" fill="{WHITE}"/>'
    ),
    "heart-outline": icon(
        stroke('<path d="M36 57L15 38C7 31 10 17 22 17c6 0 11 4 14 9 3-5 8-9 14-9 12 0 15 14 7 21z"/>')
    ),
    "heart-filled": icon(
        f'<path d="M36 58L14 38C6 30 10 16 22 16c6 0 11 4 14 9 3-5 8-9 14-9 '
        f'12 0 16 14 8 22z" fill="{RED}"/>'
    ),
    "dislike-outline": icon(
        stroke(
            '<path d="M18 16h15v24H18z"/><path d="M33 40l11 17c2 3 7 1 7-3l-2-14h11'
            'c4 0 7-4 6-8l-4-13c-1-2-3-3-6-3H33"/>'
        )
    ),
    "dislike-filled": icon(
        f'<path d="M18 16h15v24H18z" fill="{RED}"/>'
        f'<path d="M33 40l11 17c2 3 7 1 7-3l-2-14h11c4 0 7-4 6-8l-4-13'
        f'c-1-2-3-3-6-3H33z" fill="{RED}"/>'
    ),
    "volume": icon(
        stroke('<path d="M14 29h10l13-11v36L24 43H14z"/><path d="M46 26a14 14 0 0 1 0 20"/>')
    ),
    "volume-up": icon(
        f'<path d="M13 29h10L36 18v36L23 43H13z" fill="{WHITE}"/>'
        + stroke('<path d="M44 26a14 14 0 0 1 0 20"/><path d="M54 31v10M49 36h10"/>')
    ),
    "volume-down": icon(
        f'<path d="M13 29h10L36 18v36L23 43H13z" fill="{WHITE}"/>'
        + stroke('<path d="M44 26a14 14 0 0 1 0 20"/><path d="M49 36h10"/>')
    ),
    "volume-muted": icon(
        f'<path d="M13 29h10L36 18v36L23 43H13z" fill="{WHITE}"/>'
        + stroke('<path d="M46 30l14 14M60 30L46 44"/>')
    ),
    "track": icon(
        f'<path d="M31 18v29a7 7 0 1 1-5-6.7V24l22-5v23a7 7 0 1 1-5-6.7V15z" '
        f'fill="{WHITE}"/>'
    ),
    "playlist": icon(
        stroke(
            '<path d="M15 18h42"/><path d="M15 30h42"/><path d="M15 42h26"/>'
            f'<path d="M52 16v28a5 5 0 1 1-4-4.9V22l12-2.8v18a5 5 0 1 1-4-4.9V18z" '
            f'fill="{WHITE}"/>'
        )
    ),
    "shuffle-off": icon(
        stroke(
            '<path d="M14 22h9c11 0 15 28 26 28h9"/><path d="M50 42l8 8-8 8"/>'
            '<path d="M14 50h9c5 0 8-5 11-11"/><path d="M50 14l8 8-8 8"/>'
        )
    ),
    "shuffle-on": icon(
        stroke(
            '<path d="M14 22h9c11 0 15 28 26 28h9"/><path d="M50 42l8 8-8 8"/>'
            '<path d="M14 50h9c5 0 8-5 11-11"/><path d="M50 14l8 8-8 8"/>',
            RED,
        )
    ),
    "repeat-off": icon(
        stroke(
            '<path d="M17 29v-4a6 6 0 0 1 6-6h26"/><path d="M55 43v4a6 6 0 0 1-6 6H23"/>'
            '<path d="M43 13l6 6-6 6"/><path d="M29 59l-6-6 6-6"/>'
        )
    ),
    "repeat-all": icon(
        stroke(
            '<path d="M17 29v-4a6 6 0 0 1 6-6h26"/><path d="M55 43v4a6 6 0 0 1-6 6H23"/>'
            '<path d="M43 13l6 6-6 6"/><path d="M29 59l-6-6 6-6"/>',
            RED,
        )
    ),
    "repeat-one": icon(
        stroke(
            '<path d="M17 29v-4a6 6 0 0 1 6-6h26"/><path d="M55 43v4a6 6 0 0 1-6 6H23"/>'
            '<path d="M43 13l6 6-6 6"/><path d="M29 59l-6-6 6-6"/>',
            RED,
        )
        + f'<path d="M39 28v16" stroke="{RED}" stroke-width="5" stroke-linecap="round"/>'
    ),
    "encoder": icon(
        f'<circle cx="36" cy="36" r="21" fill="none" stroke="{WHITE}" stroke-width="5"/>'
        f'<path d="M31 24v20a5 5 0 1 1-4-4.9V29l15-3.5v15a5 5 0 1 1-4-4.9V21z" '
        f'fill="{WHITE}"/>'
    ),
}


def main() -> None:
    directory = Path(__file__).resolve().parent.parent / PLUGIN_NAME / "assets"
    directory.mkdir(parents=True, exist_ok=True)
    for name, svg in ICONS.items():
        (directory / f"{name}.svg").write_text(svg, encoding="utf-8")
    print(f"wrote {len(ICONS)} icons to {directory}")


if __name__ == "__main__":
    main()
