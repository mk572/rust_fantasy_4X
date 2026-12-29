#!/usr/bin/env python3
"""Copy the pictures that fill the mirror when a global enchantment is cast, of Warlord and of Caster of Magic for Windows,
into the own folder of each mod (`mods/<mod>/assets-local/spells/<spell>/global_00.png`, gitignored). `client/spell_art.ron`
of the mod names the files. The program calls them `GE<number of the enchantment>.png` (`EnchantmentID` in `spells.ini`);
Warlord brings its own `GE` files and shows the program's for the rest. The program's have black corners, which would hide
the mirror's frame: each picture is cut to its oval. Needs Pillow (`.venv`).

    .venv/bin/python -I scripts/scene_art.py [--mod-source DIR] [--windows DIR]
"""
import argparse
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw

REPO = Path(__file__).resolve().parent.parent

# The program's number of each enchantment the base game has no picture for.
PROGRAM = {
    "planetary_mastery": 9, "darkest_hour": 25, "clairvoyance": 26, "nature_embrace": 28, "reinforce_magic": 29,
    "ruler_of_underworld": 30, "roots_of_genesis": 31, "chaos_embrace": 32, "inner_power": 33, "ruler_of_heaven": 34,
    "dance_of_death": 35, "tree_of_knowledge": 38, "spell_binding": 39,
}
# Warlord's own numbers, and the enchantments of the base game it draws anew.
WARLORD = PROGRAM | {
    "evil_omens": 2, "zombie_mastery": 3, "aura_of_majesty": 4, "aether_binding": 5, "rune_formation_array": 6,
    "herb_mastery": 10, "chaos_surge": 11, "doom_mastery": 12, "doomsday": 13, "meteor_storm": 14, "armageddon": 15,
    "enlightenment": 16, "life_force": 17, "crusade": 18, "just_cause": 19, "holy_arms": 20, "divine_order": 21,
    "charm_of_life": 22, "detect_magic": 23, "survival_instinct": 24, "wind_mastery": 27, "spirit_of_community": 40,
    "heart_of_solidarity": 41, "mariner_mastery": 42, "magocracy": 43, "natural_selection": 44, "angelic_guardians": 45,
    "blood_and_iron": 46, "state_of_rot": 47, "power_link": 48, "death_reckoning": 49, "great_unbinding": 50,
    "ice_age": 51, "arcane_conference": 52, "domain_of_enchanter": 53,
}


def oval(source):
    """The picture without what lies outside the oval that touches its edges."""
    picture = Image.open(source).convert("RGBA")
    width, height = picture.size
    inside = Image.new("L", picture.size, 0)
    ImageDraw.Draw(inside).ellipse((0, 0, width - 1, height - 1), fill=255)
    picture.putalpha(ImageChops.multiply(picture.getchannel("A"), inside))
    return picture


def copy_scenes(mod, numbers, sources):
    """The picture of each enchantment from the first of `sources` that has it. Returns how many."""
    for name, number in numbers.items():
        found = next((s / f"GE{number}.png" for s in sources if (s / f"GE{number}.png").exists()), None)
        if found is None:
            raise SystemExit(f"no GE{number}.png ({name}) in {', '.join(map(str, sources))}")
        target = REPO / "mods" / mod / "assets-local/spells" / name / "global_00.png"
        target.parent.mkdir(parents=True, exist_ok=True)
        oval(found).save(target)
    return len(numbers)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--mod-source", type=Path, default=REPO / "reference/CoM2ModWarlord1.5.12.9.1/WARLORD",
                    help="the Warlord mod's WARLORD folder")
    ap.add_argument("--windows", type=Path,
                    default=REPO / "reference/com-windows/Master of Magic Caster Windows/Data",
                    help="the Data folder of Caster of Magic for Windows")
    args = ap.parse_args()
    print(f"copied {copy_scenes('warlord', WARLORD, [args.mod_source, args.windows])} pictures for warlord")
    print(f"copied {copy_scenes('caster_of_magic_2', PROGRAM, [args.windows])} pictures for caster_of_magic_2")


if __name__ == "__main__":
    main()
