#!/usr/bin/env python3
"""Cut the tower that marks a wizard's fortress city on the map out of Caster of Magic for Windows' city
pictures into the gitignored `assets-local/art/map/locations/` of `mods/caster_of_magic_2` and `mods/warlord`
(the client draws it over the city's own picture, so it needs no banner colours). Needs Pillow.

    .venv/bin/python -I scripts/mod_fortress_art.py [--windows DIR]
"""
import argparse
from pathlib import Path

from PIL import Image

REPO = Path(__file__).resolve().parent.parent
MODS = ("caster_of_magic_2", "warlord")
# Where the tower stands in `city_0_fortress.png` (left, top, right, bottom).
TOWER = (7, 0, 17, 20)


def tower(source: Path) -> Image.Image:
    """The map picture, the size of a city's, that holds only the fortress's tower."""
    fortress = Image.open(source / "city_0_fortress.png").convert("RGBA")
    city = Image.open(source / "city_0.png").convert("RGBA")
    out = Image.new("RGBA", fortress.size)
    left, top, right, bottom = TOWER
    for y in range(top, bottom):
        for x in range(left, right):
            pixel = fortress.getpixel((x, y))
            if pixel != city.getpixel((x, y)):
                out.putpixel((x, y), pixel)
    return out


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--windows", type=Path,
                    default=REPO / "reference/com-windows/Master of Magic Caster Windows/Data",
                    help="the data folder of Caster of Magic for Windows")
    args = ap.parse_args()
    picture = tower(args.windows)
    for mod in MODS:
        target = REPO / "mods" / mod / "assets-local/art/map/locations"
        target.mkdir(parents=True, exist_ok=True)
        picture.save(target / "fortress_tower_00.png")
        print(f"wrote {target / 'fortress_tower_00.png'}")


if __name__ == "__main__":
    main()
