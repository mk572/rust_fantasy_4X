#!/usr/bin/env python3
"""Copy the pictures of what `mods/caster_of_magic` adds from the author's copy of the DOS Caster of
Magic DLC into the mod's `assets/` (gitignored; runs `f4x-extract`). The mod's settings are its own
files, written by hand; this script touches none of them.

    python3 -I scripts/com_mod_art.py [--game DIR]
"""
import argparse
import re
import shutil
import subprocess
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
CONTENT = REPO / "crates/f4x-def/content"
MOD = REPO / "mods/caster_of_magic"
# Caster of Magic's unit table slot of each added unit: the extractor files a unit's pictures under
# our unit of that number, and `client/unit_art.ron` says which entry of `units2` they become.
SLOTS = {
    "carrack": 39, "dark_elf_apprentices": 62, "draconian_saints": 70, "orc_horde": 72,
    "gnoll_jackal_riders": 86, "barbarian_gladiators": 87, "halfling_magicians": 91,
    "barbarian_spellzerkers": 93, "high_men_crusaders": 111, "high_men_knights": 118,
    "troll_magicians": 129, "wild_boars": 152, "water_elemental": 158, "great_lizard": 182,
}
# The slots of the added buildings (colosseum, magic market, amplifying tower), in the order the
# mod adds them.
BUILDING_SLOTS = (4, 13, 23)


def copy_art(game_dir):
    text = (CONTENT / "units.ron").read_text()
    ours = {int(n): i for n, i in re.findall(r'\(num: (\d+), id: "(\w+)"', text)}
    entries = {i: int(n) for i, n in re.findall(r'id: "(\w+)", art: Some\(\("units2", (\d+)\)\)',
                                                (MOD / "client/unit_art.ron").read_text())}
    buildings = (CONTENT / "buildings.ron").read_text()
    first = max(int(n) for n in re.findall(r"\(num: (\d+),", buildings)) + 1
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        subprocess.run(["cargo", "run", "--quiet", "--release", "-p", "f4x-extract", "--", "art",
                        str(game_dir / "Master of Magic Caster of Magic DLC"), str(root / "art"), "--loose"],
                       cwd=REPO, check=True)
        assets = MOD / "assets" / "art"
        if assets.parent.exists():
            shutil.rmtree(assets.parent)
        count = 0

        def put(source, folder, name):
            nonlocal count
            (assets / folder).mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source, assets / folder / name)
            count += 1

        for ident, entry in entries.items():
            unit_type = 120 + entry
            number = unit_type // 15 + 1
            figures = f"figures{number}" if number < 10 else f"figure{number}"
            for path in (root / "art/units" / ours[SLOTS[ident]]).glob("*.png"):
                parts = path.stem.split("_")
                if parts[0] == "picture":
                    put(path, "units2", f"{entry:03}_{'_'.join(parts[1:])}.png")
                elif parts[0] == "figure":
                    figure = unit_type % 15 * 8 + int(parts[1])
                    put(path, figures, f"{figure:03}_{'_'.join(parts[2:])}.png")
        for k, slot in enumerate(BUILDING_SLOTS):
            # `cityscap.lbx` entry 42 + slot draws building `slot`; the client draws 100 + n for n.
            for path in (root / "screens/city_screen/cityscape").glob(f"cityscap_{42 + slot:03}_*.png"):
                put(path, "cityscap", f"{100 + first + k}_{path.stem.split('_', 2)[2]}.png")
    return count


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--game", type=Path, default=REPO / "reference/mom-classic",
                    help="the folder that holds the DLC's folder")
    args = ap.parse_args()
    print(f"copied {copy_art(args.game)} pictures to {MOD / 'assets'}")


if __name__ == "__main__":
    main()
