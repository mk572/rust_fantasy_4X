#!/usr/bin/env python3
"""Copy each mod's own main menu picture into its `assets-local/` (gitignored, needs Pillow): Warlord's from
its `mainscr000.png` to `mainscr019.png`, Caster of Magic II's from Caster of Magic for Windows. The client draws
the title (the top strip) and the background from separate files, so each picture is cut in two. Replaces the
mods' `assets-local/screens/main_menu` and touches nothing else.

    .venv/bin/python -I scripts/mod_menu_art.py [--warlord DIR] [--windows DIR]
"""
import argparse
import shutil
from pathlib import Path

from PIL import Image

REPO = Path(__file__).resolve().parent.parent
# The height of the title strip of the original's main screen (`mainscrn.lbx` entry 0); the background is the rest.
TITLE_HEIGHT = 41
FRAMES = 20


def copy_menu(source: Path, mod: Path) -> int:
    """Cut `mainscr000.png` and on of `source` into the mod's title frames and background."""
    target = mod / "assets-local/screens/main_menu"
    shutil.rmtree(target, ignore_errors=True)
    target.mkdir(parents=True)
    # The mod's art folder is what the client looks beside for a screen's pictures.
    (mod / "assets-local/art").mkdir(parents=True, exist_ok=True)
    for frame in range(FRAMES):
        picture = Image.open(source / f"mainscr{frame:03}.png").convert("RGBA")
        picture.crop((0, 0, picture.width, TITLE_HEIGHT)).save(target / f"title_{frame:02}.png")
        if frame == 0:
            picture.crop((0, TITLE_HEIGHT, picture.width, picture.height)).save(target / "background_00.png")
    return FRAMES + 1


def main() -> None:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--warlord", type=Path, default=REPO / "reference/CoM2ModWarlord1.5.12.9.1/WARLORD",
                    help="the Warlord mod's folder of pictures")
    ap.add_argument("--windows", type=Path,
                    default=REPO / "reference/com-windows/Master of Magic Caster Windows/Data",
                    help="the data folder of Caster of Magic for Windows")
    args = ap.parse_args()
    for source, name in ((args.warlord, "warlord"), (args.windows, "caster_of_magic_2")):
        print(f"copied {copy_menu(source, REPO / 'mods' / name)} pictures to mods/{name}/assets-local")


if __name__ == "__main__":
    main()
