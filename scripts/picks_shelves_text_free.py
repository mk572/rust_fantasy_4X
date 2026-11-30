#!/usr/bin/env python3
"""Make the text-free, widened bookshelves of the custom wizard's picks screen.

Reads the original's picks picture (`newgame` 41, 320x200) from `assets-local/screens/new_game/`
(local-only extractor output) and writes `crates/f4x-client/assets/new_game/picks_shelves.png`,
116x124: the five shelves between the gargoyles without the realm names, wide and low enough to
stand inside the outer portrait frame at (21, 8). The client draws the names itself, so they can be
localised. Needs Pillow (`.venv`).

A shelf is 26 rows of the source: stone, then the plank with its shadow. Its two ends, up to the
lettering, are copied as they are, so they meet the frame as in the original. The middle is made
anew: every pixel is one of the same shelf and row from a column without lettering (the stone is a
fine speckle, so this shows no seams; the same picture every run). In the row of the marks above a
plank the columns are taken 8 apart, which keeps the marks' spacing. One stone row of every shelf
is left out, and the shadow row of the last plank, which the frame's edge replaces.
"""

import argparse
import random
import sys
from pathlib import Path

# Parsed before the heavy imports below, so `--help` and a wrong option never run the script.
if __name__ == "__main__":
    argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    ).parse_args()

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / "assets-local/screens/new_game/newgame_041_00.png"
TARGET = ROOT / "crates/f4x-client/assets/new_game/picks_shelves.png"

SHELVES = 5
# The first row of the top shelf and the rows from one shelf to the next.
FIRST_ROW = 49
SHELF_ROWS = 26
# The stone row of every shelf that is left out (a row without lettering and marks).
DROPPED_ROW = 1
# The row of a shelf with the marks above its plank, and the columns from one mark to the next.
MARK_ROW = 19
MARK_SPACING = 8
# The columns between the gargoyles, first and last.
FIRST_COLUMN = 196
LAST_COLUMN = 285
# The size of the picture.
WIDTH = 116
HEIGHT = 124
# Source column minus picture column at the right end: it keeps the marks' spacing.
RIGHT_SHIFT = 164
# The seed of the choice of pixels, so every run writes the same picture.
SEED = 41


def is_lettering(pixel: tuple[int, int, int]) -> bool:
    """Whether a pixel is a letter: a strong colour or the near white of "Life"."""
    return max(pixel) - min(pixel) > 60 or min(pixel) > 150


def lettering_columns(source: Image.Image, shelf: int) -> set[int]:
    """The columns of a shelf that hold lettering or its shadow (a column beside it)."""
    top = FIRST_ROW + shelf * SHELF_ROWS
    found = {
        x
        for x in range(FIRST_COLUMN, LAST_COLUMN + 1)
        for y in range(top, top + SHELF_ROWS)
        if is_lettering(source.getpixel((x, y)))
    }
    if not found:
        sys.exit(f"shelf {shelf}: no lettering in {SOURCE}: not the picture as written")
    return set(range(min(found) - 1, max(found) + 2))


def source_column(source_row: int, x: int, clean: list[int], chooser: random.Random) -> int:
    """A column without lettering to take the picture's column `x` of a row from."""
    if source_row == MARK_ROW:
        phase = (FIRST_COLUMN + x) % MARK_SPACING
        clean = [column for column in clean if column % MARK_SPACING == phase]
    return chooser.choice(clean)


def picture(source: Image.Image) -> Image.Image:
    """The widened shelves without lettering."""
    chooser = random.Random(SEED)
    out = Image.new("RGB", (WIDTH, HEIGHT))
    y = 0
    for shelf in range(SHELVES):
        lettering = lettering_columns(source, shelf)
        clean = [x for x in range(FIRST_COLUMN, LAST_COLUMN + 1) if x not in lettering]
        # The widths of the two ends that are copied: up to the lettering.
        left_end = min(lettering) - FIRST_COLUMN
        right_start = max(lettering) + 1 - RIGHT_SHIFT
        for row in range(SHELF_ROWS):
            if row == DROPPED_ROW or y == HEIGHT:
                continue
            for x in range(WIDTH):
                if x < left_end:
                    column = FIRST_COLUMN + x
                elif x >= right_start:
                    column = x + RIGHT_SHIFT
                else:
                    column = source_column(row, x, clean, chooser)
                out.putpixel((x, y), source.getpixel((column, FIRST_ROW + shelf * SHELF_ROWS + row)))
            y += 1
    return out


def main() -> None:
    if not SOURCE.is_file():
        sys.exit(f"missing {SOURCE}: extract the art first (docs/local-assets.md)")
    source = Image.open(SOURCE).convert("RGB")
    TARGET.parent.mkdir(parents=True, exist_ok=True)
    picture(source).save(TARGET)
    print(f"wrote {TARGET.relative_to(ROOT)}")


if __name__ == "__main__":
    main()
