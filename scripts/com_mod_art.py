#!/usr/bin/env python3
"""Copy the pictures of what `mods/caster_of_magic` adds (units, buildings, abilities, spells) from the author's copy of the DOS Caster of
Magic DLC into `assets-local/`, the base's own tree (gitignored; runs `f4x-extract`; the few pictures that Warlord draws differently go to the mod's `assets-local/`). The mod's settings are its own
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
# Caster of Magic II has the same units and buildings, so the pictures Warlord draws differently lie there too.
SECOND = REPO / "mods/caster_of_magic_2"
# The base's pictures live in the player's own tree (`assets-local/`), where the base's art tables find them
# (Warlord's are put there by `warlord_mod_art.py`). A picture of the same name that Warlord draws differently
# stays in this mod's folder, which the lookup tries first.
BASE = REPO / "assets-local"
SHADOWED = {"barbarian_gladiators", "gnoll_jackal_riders", "high_men_crusaders", "high_men_knights", "colosseum"}


def home(ident):
    """The `assets-local/` folder that holds the pictures of a unit or building."""
    return MOD / "assets-local" if ident in SHADOWED else BASE
# Caster of Magic's unit table slot of each added unit: the extractor files a unit's pictures under
# our unit of that number, and they are copied to `assets/art/units/<added unit>/`, which
# `client/unit_art.ron` names.
SLOTS = {
    "carrack": 39, "dark_elf_apprentices": 62, "draconian_saints": 70, "orc_horde": 72,
    "gnoll_jackal_riders": 86, "barbarian_gladiators": 87, "halfling_magicians": 91,
    "barbarian_spellzerkers": 93, "high_men_crusaders": 111, "high_men_knights": 118,
    "troll_magicians": 129, "wild_boars": 152, "water_elemental": 158, "great_lizard": 182,
}
# Caster of Magic's building slot of each added building; its picture goes to `assets/buildings/<id>`,
# which `client/icon_art.ron` names.
BUILDING_SLOTS = {"colosseum": 4, "magic_market": 13, "amplifying_tower": 23}
# Caster of Magic's redrawn ability pictures: the file under `assets/ability/` that
# `client/icon_art.ron` names, and the picture's number in the original's list (`special.lbx`, then
# `special2.lbx`).
ABILITY_PICTURES = {
    "divine_barrier": 13, "quick_casting": 21, "ritual_master": 65, "aether_master": 66,
    "guiding_beacon": 90, "battlemage": 112, "supply_commander": 115, "logistics": 121,
    "capacity": 142, "soul_linker": 144,
}
# Caster of Magic's redrawn or new pictures of its added spells: the mod spell, and the picture
# under the extractor's output. Each is copied to `assets/spells/<spell>/`, which
# `client/spell_art.ron` names.
SPELL_PICTURES = {
    "seismic_mastery": "art/spells/natures_wrath/specfx_023",
    "fairy_ring": "art/spells/nature_awareness/specfx_022",
    "power_link": "art/spells/suppress_magic/specfx_020",
    "divine_order": "art/spells/planar_seal/specfx_035",
    "aether_binding": "art/spells/wind_mastery/specfx_019",
    "altar_of_peace": "screens/city_screen/cityscape/cityscap_085",
    "supreme_light": "screens/combat/interface/compix_005",
    "gate_of_hades": "screens/combat/interface/compix_009",
    "land_linking": "screens/unit_statistics/ability_070",
    "focus_magic": "screens/unit_statistics/ability_074",
    "mystic_surge": "screens/unit_statistics/ability_084",
    "blood_lust": "screens/unit_statistics/ability_127",
}
# The blue ground of a city under Uranus' Blessing, on Arcanus and on Myrror: the pictures of the extractor's city ground.
GROUND = ("screens/city_screen/cityscape/cityscap_000_00", "screens/city_screen/cityscape/cityscap_008_00")


# Caster of Magic's new map picture of the Orihalcon ore: its entry of `mapback.lbx`, which
# `client/icon_art.ron` names as `terrain/orihalcon`.
ORIHALCON_ENTRY = 90


def copy_art(game_dir):
    text = (CONTENT / "units.ron").read_text()
    ours = {int(n): i for n, i in re.findall(r'\(num: (\d+), id: "(\w+)"', text)}
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        subprocess.run(["cargo", "run", "--quiet", "--release", "-p", "f4x-extract", "--", "art",
                        str(game_dir / "Master of Magic Caster of Magic DLC"), str(root / "art"), "--loose"],
                       cwd=REPO, check=True)
        # Only what this script writes: the pictures of the mod's other scripts stay.
        for own in ("art/units", "buildings", "screens/main_menu"):
            shutil.rmtree(MOD / "assets-local" / own, ignore_errors=True)
        assets = BASE / "art"
        count = 0

        def put(source, ident, name):
            nonlocal count
            folder = home(ident) / "art/units" / ident
            folder.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source, folder / name)
            count += 1

        for ident, slot in SLOTS.items():
            for path in (root / "art/units" / ours[slot]).glob("*.png"):
                if path.stem.split("_")[0] in ("picture", "figure"):
                    put(path, ident, path.name)
        for name, index in ABILITY_PICTURES.items():
            source = root / f"screens/unit_statistics/ability_{index:03}_00.png"
            (assets.parent / "ability").mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source, assets.parent / "ability" / f"{name}_00.png")
            count += 1
        for spell, picture in SPELL_PICTURES.items():
            source = root / picture
            (assets.parent / "spells" / spell).mkdir(parents=True, exist_ok=True)
            for path in source.parent.glob(f"{source.name}_??.png"):
                shutil.copyfile(path, assets.parent / "spells" / spell / path.name)
                count += 1
        ground = assets.parent / "spells/uranus_blessing"
        ground.mkdir(parents=True, exist_ok=True)
        for plane, picture in enumerate(GROUND):
            shutil.copyfile(root / f"{picture}.png", ground / f"ground_{plane:02}.png")
            count += 1
        placed = dict(
            (int(entry), place)
            for lbx, entry, place in (line.split("\t") for line in (root / "index.tsv").read_text().splitlines())
            if lbx == "mapback"
        )
        ore = placed.get(ORIHALCON_ENTRY, f"art/mapback/{ORIHALCON_ENTRY:03}")
        (assets.parent / "terrain").mkdir(parents=True, exist_ok=True)
        shutil.copyfile(root / f"{ore}_00.png", assets.parent / "terrain" / "orihalcon_00.png")
        count += 1
        for name, slot in BUILDING_SLOTS.items():
            # `cityscap.lbx` entry 42 + slot draws building `slot`.
            for path in (root / "screens/city_screen/cityscape").glob(f"cityscap_{42 + slot:03}_*.png"):
                (home(name) / "buildings").mkdir(parents=True, exist_ok=True)
                frame = path.stem.split("_", 2)[2]
                shutil.copyfile(path, home(name) / "buildings" / f"{name}_{frame}.png")
                count += 1
        shutil.copytree(root / "screens/main_menu", MOD / "assets-local/screens/main_menu")
        for own in ("art/units", "buildings"):
            shutil.copytree(MOD / "assets-local" / own, SECOND / "assets-local" / own, dirs_exist_ok=True)
    return count


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--game", type=Path, default=REPO / "reference/mom-classic",
                    help="the folder that holds the DLC's folder")
    args = ap.parse_args()
    print(f"copied {copy_art(args.game)} pictures to {BASE} and {MOD / 'assets-local'}")


if __name__ == "__main__":
    main()
