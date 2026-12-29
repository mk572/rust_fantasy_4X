#!/usr/bin/env python3
"""Copy the pictures of `mods/warlord` into `assets-local/`, the base's own tree (gitignored): the unit, building and spell
pictures of the Warlord mod's folder, and from the author's copy of the DOS Caster of Magic DLC the two buildings
Warlord takes over from Caster of Magic (runs `f4x-extract`). The base's `icon_art.ron` and `unit_art.ron` name the files;
this script touches no settings. Monument and Linking Towers come from Caster of Magic for Windows
(`--windows`), and so does the Carrack's picture and the renamed heroes'; `--heroes` copies the heroes' pictures alone; `--wizards` makes the new wizard Hadriex's alone; `--units` the placeholder units' alone; `--music` makes the ogg files of the mod's `Music` folder alone (needs `oggenc`). Fortification's is the strip of its wall. A unit's figures and map picture get a mask of
their player-colour pixels (`_banner` files). Needs Pillow (`.venv`).

    .venv/bin/python -I scripts/warlord_mod_art.py [--mod-source DIR] [--game DIR] [--windows DIR] [--heroes] [--units] [--redrawn] [--townsfolk] [--wizards]
"""
import argparse
import shutil
import subprocess
import tempfile
from collections import Counter
from pathlib import Path

from PIL import Image, ImageDraw

REPO = Path(__file__).resolve().parent.parent
MOD = REPO / "mods/warlord"
# The base names these pictures, so they go into the player's own tree, not into the mod's folder (but for `REDRAWN_PORTRAITS`).
BASE = REPO / "assets-local"
# Warlord's building number (`buildings.ini`) of each building it draws: `Building<N>_<frame>.png`.
WARLORD = {
    "barracks": 3, "colosseum": 4, "fighters_guild": 5, "war_college": 7, "ship_wrights_guild": 12,
    "maritime_guild": 14, "parthenon": 24, "builders_hall": 32, "armory": 39, "temple": 40,
    "mercenary_camp": 38, "ship_yard": 42, "hangar": 43, "brewery": 44, "lava_smelter": 45, "tree_of_life": 46,
    "caravanserai": 47, "undercity_hive_network": 48, "baray": 49, "hillfort": 50, "warlords_hold": 51,
    "witches_convent": 52, "academy": 53, "military_workshop": 54, "idol_of_divine_bull": 55,
    "tree_of_magic": 56, "pool_of_repentance": 57, "dragon_mound": 58, "altar_of_storm": 59,
    "ludus_agoge": 60, "altar_of_the_sun": 61, "altar_of_the_moon": 62, "frost_club_hall": 63,
    "sancta_basilica": 64, "mother_fungus": 65, "fortification": 41,
}
# Caster of Magic's building slot (`cityscap.lbx` entry 42 + slot), and who else borrows the picture.
DLC = {13: ["magic_market"], 23: ["amplifying_tower"]}
# Caster of Magic for Windows' `Data/Building<N>_<frame>.png` (its own numbering) of the buildings the DLC lacks.
WINDOWS = {35: "monument", 36: "linking_towers"}
# The size of the original's picture of a global enchantment, which fills the mirror.
GLOBAL_SIZE = (110, 113)


# Warlord's unit number (`UNITS.INI`) of each unit it draws: `Units/u<N>x<facing 1-8>_<frame 0-3>.png`
# are the figures (facing x1 is our direction 0) and `ui<N>.png` is the map picture.
UNITS = {
    "galley": 36, "warship": 38, "beastmen_centaurs": 54, "dark_elf_adepts": 62,
    "dark_elf_warlocks": 64, "draconian_air_ship": 75, "gnoll_jackal_riders": 86,
    "barbarian_gladiators": 87, "barbarian_spellserkers": 93, "high_elf_magicians": 99,
    "high_men_crusaders": 111, "high_men_knights": 118, "lizardman_halberdiers": 122,
    "lizardman_javelineers": 123, "lizardman_dragon_turtle": 126, "troll_chieftains": 129,
    "high_elf_rangers": 135, "orc_legionary": 139, "nomad_cataphracts": 201, "dwarven_steam_tank":
    202, "gnoll_witchdoctors": 203, "klackon_antlions": 204, "klackon_maiden_queens": 205,
    "halfling_scouts": 206, "lizardman_sea_hags": 207, "lizardman_bowmen": 209, "gnoll_hunters":
    210, "high_men_squires": 212, "nomad_sipahis": 213, "barbarian_heavy_cavalry": 214,
    "high_elf_heavy_cavalry": 215, "orc_heavy_cavalry": 216, "dark_elf_shamans": 217, "ballista":
    218, "lizardman_reptile_riders": 219, "klackon_mantises": 220, "halfling_rocs": 221,
    "gnoll_marauders": 222, "beastmen_shieldbearers": 223, "draconian_shieldbearers": 224,
    "high_elf_shieldbearers": 225, "lizardman_shieldbearers": 226, "nomad_shieldbearers": 227,
    "orc_shieldbearers": 228, "troll_shieldbearers": 229, "beastmen_priests": 230,
    "high_men_inquisitors": 231, "draconian_monks": 232, "beastmen_magicians": 234,
    "draconian_disciples": 235, "halfling_disciples": 236, "high_elf_disciples": 237,
    "high_men_disciples": 238, "nomad_disciples": 239, "orc_disciples": 240, "beastmen_crossbowmen":
    241, "dwarven_crossbowmen": 242, "high_men_crossbowmen": 243, "orc_crossbowmen": 244,
    "dwarven_huskarls": 245, "dwarven_arquebusiers": 246, "dwarven_musketeers": 247,
    "troll_rock_throwers": 248, "dark_elf_magic_knights": 249, "beastmen_gugalannas": 250,
    "beastmen_chironean_guards": 254, "klackon_stingers": 255, "barbarian_longships": 256,
    "fire_galley": 257, "lizardman_priests": 264, "dark_elf_pioneers": 265, "high_elf_pioneers":
    266, "halfling_pioneers": 267, "nomad_pioneers": 268, "nomad_dervishes": 332,
    # The units of the four races Warlord adds.
    "xuanyuan_conscripts": 287,
    "xuanyuan_firelancers": 288,
    "xuanyuan_swordsmen": 289,
    "xuanyuan_shieldbearers": 290,
    "xuanyuan_dragon_guards": 291,
    "xuanyuan_engineers": 292,
    "xuanyuan_bowmen": 293,
    "xuanyuan_crossbowmen": 294,
    "xuanyuan_autocrossbowmen": 295,
    "xuanyuan_shamans": 296,
    "xuanyuan_war_monks": 297,
    "xuanyuan_alchemists": 298,
    "xuanyuan_elixir_alchemists": 299,
    "xuanyuan_immortals": 300,
    "xuanyuan_dragon_ship": 302,
    "xuanyuan_cavalry": 303,
    "xuanyuan_heavy_cavalry": 304,
    "xuanyuan_war_wagons": 305,
    "xuanyuan_dragon_horses": 306,
    "rakhshasa_spearmen": 307,
    "rakhshasa_wildhunter": 308,
    "rakhshasa_swordsmen": 309,
    "rakhshasa_jaguar_warriors": 310,
    "rakhshasa_jungle_stalkers": 311,
    "rakhshasa_monks": 312,
    "rakhshasa_blood_priests": 313,
    "rakhshasa_weretiger_mages": 314,
    "rakhshasa_rishi": 315,
    "rakhshasa_ogre_lords": 316,
    "hawkmen_sky_lantern": 301,
    "hawkmen_spearmen": 317,
    "hawkmen_eagle_warriors": 318,
    "hawkmen_swordsmen": 319,
    "hawkmen_tomahawks": 320,
    "hawkmen_huichilobos": 321,
    "hawkmen_harpies": 322,
    "hawkmen_holy_mother": 323,
    "hawkmen_enchantresses": 324,
    "hawkmen_sirens": 325,
    "goblin_spearmen": 346,
    "goblin_swordsmen": 347,
    "goblin_bowmen": 348,
    "goblin_hobgoblins": 349,
    "goblin_warboss": 350,
    "goblin_spider_riders": 351,
    "goblin_tricksters": 352,
    "goblin_rabblerousers": 353,
    "goblin_hexers": 354,
    "goblin_arsonists": 355,
    "goblin_night_goblins": 356,
    "goblin_mechaniacs": 357,
    "goblin_poxbearers": 358,
    "goblin_doom_wheels": 359,
    "goblin_gliders": 360,
    "goblin_midget_submarine": 361,
}
# Units Warlord has that the game lacks (placeholders, tasks 1239 and 1157 to 1163): `u<N>` is their number in `UNITS.INI`.
PLACEHOLDER_UNITS = {
    "phoenix": 200,
    "coatl": 208,
    "ethereal_knight": 211,
    "cloud_giant": 251,
    "killer_wasps": 252,
    "ghost_ship": 253,
    "lesser_chaos_lord": 258,
    "great_chaos_lord": 259,
    "lesser_gaia_lord": 260,
    "great_gaia_lord": 261,
    "lesser_aether_lord": 262,
    "great_aether_lord": 263,
    "valkyries": 269,
    "sacred_ancient": 270,
    "kraken": 271,
    "thunderbird": 279,
    "arch_demon_lord": 282,
    "seraph": 286,
    "wargs": 326,
    "simurgh": 327,
    "cloud_elephant": 328,
    "fire_drake": 329,
    "arch_liches": 330,
    "sea_serpent": 331,
    # The Settlers of the Windows game, renamed by Warlord, which has no files for them.
    "beastmen_refugees": 53,
    "draconian_refugees": 73,
    "high_elf_refugees": 100,
    "lizardmen_refugees": 125,
    "troll_refugees": 151,
    "barbarian_refugees": 333,
    "dark_elf_refugees": 334,
    "dwarf_refugees": 335,
    "gnoll_refugees": 336,
    "halfling_refugees": 337,
    "high_men_refugees": 338,
    "klackon_refugees": 339,
    "nomad_refugees": 340,
    "orc_refugees": 341,
    "xuanyuan_refugees": 342,
    "rakhshasa_refugees": 343,
    "hawkmen_refugees": 344,
    "goblin_refugees": 345,
    "wanderer": 362,
    "clockwork_tinmen": 363,
    "aerial_support_drones": 364,
    "nomad_monks": 233,
}
UNITS |= PLACEHOLDER_UNITS
# Units whose pictures are Caster of Magic for Windows' own (`Data/Units/u<N>x<facing>_<frame>.png`, `Data/ui<N>.png`, its unit number):
# Warlord does not redraw them, but the Windows game does not use the DOS pictures either.
WINDOWS_UNITS = {"lizardman_carrack": 39, "vampire_lord": 199}
# Warlord's twelve new heroes and the Marionette spell's: its unit number (`UNITS.INI`) and the number of its portrait (`Hero<N>.png`, the hero's index in `herodata.ini` minus one).
NEW_HEROES = {
    "warmaster": (272, 35), "gambler": (273, 36), "dreamwalker": (274, 37), "steelbreaker": (275, 38),
    "grand_inquisitor": (276, 39), "crone": (277, 40), "sagittarius": (278, 41), "swarm_queen": (280, 42),
    "sea_lord": (281, 43), "war_chief": (283, 44), "planewalker": (284, 45), "elementalist": (285, 46),
    "wanderer": (362, 47),
}
# Warlord's seven renamed heroes keep the original's pictures: Caster of Magic for Windows' own, by its unit number (the same as its portrait's).
RENAMED_HEROES = {
    "master_engineer": 0, "berserker": 1, "centurion": 6, "bronze_sentinel": 19, "warlord_arcane_archer": 30,
    "everchosen": 33, "avatar": 34,
}
# Heroes of the original that Warlord redraws the portrait of (`Hero<N>.png`, the hero's number): these go into the mod's own
# `assets-local`, because the other versions keep the original's portraits.
# Units of the game that Warlord draws again (`UNITS.INI` number), kept in the mod's own folder: the other versions keep their pictures.
REDRAWN_UNITS = {"dark_elf_spearmen": 57, "high_men_magicians": 109, "night_stalker": 167, "death_knights": 172,
                 "great_wyrm": 189, "air_elemental": 194}
REDRAWN_PORTRAITS = {"druid": 10, "ranger": 16, "warlock": 23}
# The player colour's greens in Warlord's pictures, in the order of a banner's five shades.
SHADES = [(172, 252, 168), (116, 228, 112), (0, 188, 0), (0, 164, 0), (0, 124, 0)]


def with_banner(source, target):
    """`source` as `target`, and beside it the mask that says which pixels take the player's colour."""
    picture = Image.open(source).convert("RGBA")
    mask = Image.new("RGBA", picture.size, (0, 0, 0, 0))
    for y in range(picture.height):
        for x in range(picture.width):
            r, g, b, a = picture.getpixel((x, y))
            if a == 255 and (r, g, b) in SHADES:
                mask.putpixel((x, y), (SHADES.index((r, g, b)) + 1, 0, 0, 255))
    picture.save(target)
    mask.save(target.with_name(f"{target.stem}_banner.png"))


def copy_units(sources, assets, units=None):
    """The figures and the map picture of each unit of `units` (name: number), each file from the first folder of `sources` that has
    it. Warlord's folder lies over the Windows game's in the original too: the mod draws the Phoenix in three facings and one frame
    of the dark elf Spearmen, and has no file for the Refugees that were Settlers; the rest shows the game's own."""
    count = 0
    for name, number in (UNITS if units is None else units).items():
        def find(*names):
            found = next((s / n for s in sources for n in names if (s / n).exists()), None)
            if found is None:
                raise SystemExit(f"no picture {names[0]} ({name}) in {', '.join(map(str, sources))}")
            return found
        target = assets / "art/units" / name
        target.mkdir(parents=True, exist_ok=True)
        for facing in range(8):
            for frame in range(4):
                with_banner(find(f"Units/u{number}x{facing + 1}_{frame}.png"), target / f"figure_{facing}_{frame:02}.png")
                count += 1
        with_banner(find(f"ui{number}.png", f"Units/ui{number}.png"), target / "picture_00.png")
        count += 1
    return count


def copy_portraits(source, assets, portraits):
    """`Hero<N>.png` of `source` as the portrait of each unit folder in `portraits` (name: N)."""
    for name, number in portraits.items():
        target = assets / "art/units" / name
        target.mkdir(parents=True, exist_ok=True)
        Image.open(source / f"Hero{number}.png").convert("RGBA").save(target / "portrait_00.png")
    return len(portraits)


def copy_heroes(source, windows):
    """The pictures of the heroes only: the new twelve from the mod's folder, the seven renamed from Windows' Data folder."""
    new = {name: number for name, (number, _) in NEW_HEROES.items()}
    count = copy_units([source, windows], BASE, new) + copy_units([windows], BASE, RENAMED_HEROES)
    count += copy_portraits(source, BASE, {name: portrait for name, (_, portrait) in NEW_HEROES.items()})
    count += copy_portraits(windows, BASE, RENAMED_HEROES)
    return count + copy_portraits(source, MOD / "assets-local", REDRAWN_PORTRAITS)


def copy_redrawn(source, windows):
    """The units of the game that Warlord draws anew, under their own names in the mod's folder (which the lookup tries first)."""
    return copy_units([source, windows], MOD / "assets-local", REDRAWN_UNITS)


def framed(source, target):
    """`source` in the middle of a dark oval of the mirror's size."""
    picture = Image.open(source).convert("RGBA")
    canvas = Image.new("RGBA", GLOBAL_SIZE, (0, 0, 0, 0))
    ImageDraw.Draw(canvas).ellipse((0, 0, GLOBAL_SIZE[0] - 1, GLOBAL_SIZE[1] - 1), fill=(12, 8, 24, 255))
    at = tuple((c - p) // 2 for c, p in zip(GLOBAL_SIZE, picture.size))
    canvas.alpha_composite(picture, at)
    canvas.save(target)


# Warlord's picture number (`farmer22.png`, `worker22.png`, `rebel22.png`) of the four new races' townsfolk, by the
# name `race_art.ron` gives (`citizens`).
TOWNSFOLK = {"xuanyuan": 22, "rakhshasa": 23, "hawkmen": 24, "goblin": 25}


def copy_townsfolk(source, assets):
    """The farmers, workers and rebels of the four new races, to `assets/townsfolk/<race>_<job>_00.png`."""
    target = assets / "townsfolk"
    target.mkdir(parents=True, exist_ok=True)
    count = 0
    for race, number in TOWNSFOLK.items():
        for job in ("farmer", "worker", "rebel"):
            found = [p for p in source.glob(f"{job}{number}.png")] or list(source.glob(f"{job.capitalize()}{number}.png"))
            if not found:
                raise SystemExit(f"no picture {job}{number}.png ({race}) in {source}")
            shutil.copyfile(found[0], target / f"{race}_{job}_00.png")
            count += 1
    return count


# Warlord's one wizard the base game does not have, drawn by the mod: its portrait number (`wizards.ini`) and the folder
# of its pictures. Our name of each picture of the wizard, and Warlord's (`Wizard/`, `{}` the number, `_N` the frame).
NEW_WIZARDS = {"hadriex": 8}
# The base wizard whose pictures give the shape of the scenes Warlord has no picture for: it had the slot before.
SHAPE_OF = "horus"
WIZARD_PICTURES = {
    "portrait": ["Wizard{}"], "face": ["wizsp{}"], "lab": ["wizlabwiz{}"], "summon": ["SummonWizard{}"],
    "stand": ["bawi{}"], "mirror": [f"Moodwiz{{}}_{n}" for n in range(3)],
    "talk": [f"Diptalk{{}}x_{n}" for n in range(25)], "win": [f"WinWiz{{}}x_{n}" for n in range(25)],
    "appear": [f"Dipfade{{}}_{n}" for n in range(5)],
    # Warlord turns the one picture as the wizard falls; our scenes have five frames of it.
    "lose": ["wizlose{}"] * 5, "sphere_figure": ["wizlose{}"] * 5,
}
# How dark the wizard is in the Spell of Mastery parade, of the lit figure.
PARADE_SHADE = 0.6


def wizard_frames(folder, kind):
    """The frames `kind_NN.png` of a wizard's folder, in order."""
    frames = [Image.open(p).convert("RGBA") for p in sorted(folder.glob(f"{kind}_[0-9][0-9].png"))]
    if not frames:
        raise SystemExit(f"no {kind} pictures in {folder}")
    return frames


def common(pictures):
    """For each pixel, what most of `pictures` (one size) have there: the backdrop the wizards stand in front of."""
    data = [list(p.get_flattened_data()) for p in pictures]
    return [Counter(pixel).most_common(1)[0] for pixel in zip(*data)]


def with_face(frames, shape, face):
    """`shape` (a frame of the base wizard) with `face` in place of what differs from wizard to wizard."""
    usual = common(frames)
    half = len(frames) / 2
    own = [n for n, (p, (value, count)) in enumerate(zip(shape.get_flattened_data(), usual)) if p[3] and (p != value or count <= half)]
    if not own:
        return shape
    xs, ys = [n % shape.width for n in own], [n // shape.width for n in own]
    box = (min(xs), min(ys), max(xs) + 1, max(ys) + 1)
    scaled = face.resize((box[2] - box[0], box[3] - box[1]), Image.NEAREST)
    out = shape.copy()
    for n in own:
        x, y = n % shape.width, n // shape.width
        out.putpixel((x, y), scaled.getpixel((x - box[0], y - box[1]))[:3] + (255,))
    return out


def find_in(part, whole):
    """Where `part` was cut from `whole`."""
    pixels = [(x, y, part.getpixel((x, y))) for y in range(part.height) for x in range(part.width)
              if part.getpixel((x, y))[3]]
    best = max(((x, y) for y in range(whole.height - part.height + 1) for x in range(whole.width - part.width + 1)),
               key=lambda at: sum(whole.getpixel((at[0] + x, at[1] + y)) == p for x, y, p in pixels))
    return best + (best[0] + part.width, best[1] + part.height)


def copy_wizard(source, originals, name, number):
    """The pictures of the new wizard `name` into the mod's own `assets-local`. `originals` is the extracted
    `art/wizards` of the original game, which shapes the scenes Warlord has no picture for."""
    source = source / "Wizard"
    target = MOD / "assets-local/art/wizards" / name
    if target.exists():
        shutil.rmtree(target)
    target.mkdir(parents=True)
    made = {kind: [Image.open(source / f"{stem.format(number)}.png").convert("RGBA") for stem in stems]
            for kind, stems in WIZARD_PICTURES.items()}
    portrait, figure = made["portrait"][0], made["lose"][0]
    shape = originals / SHAPE_OF
    others = sorted(p for p in originals.iterdir() if p.is_dir())

    made["hall"] = [portrait.resize(wizard_frames(shape, "hall")[0].size, Image.LANCZOS)]
    dark = [c.point(lambda v: int(v * PARADE_SHADE)) for c in figure.split()[:3]]
    made["parade"] = [Image.merge("RGBA", (*dark, figure.getchannel("A")))] * 5
    # The hand that reaches out of the picture of the wizard's back.
    made["seize"] = [made["stand"][0].crop(find_in(wizard_frames(shape, "seize")[0], wizard_frames(shape, "stand")[0]))]
    for kind in ("sphere", "parade_rival"):
        columns = [wizard_frames(other, kind) for other in others]
        made[kind] = [with_face([column[n] for column in columns], frame, portrait)
                      for n, frame in enumerate(wizard_frames(shape, kind))]
    # The wizard pulled apart in the lab: the figure, ever taller, before the wall every wizard stands before.
    columns = [wizard_frames(other, "pieces") for other in others]
    made["pieces"] = []
    body = figure.crop(figure.getbbox())
    for n, frame in enumerate(wizard_frames(shape, "pieces")):
        wall = Image.new("RGBA", frame.size)
        wall.putdata([value for value, _ in common([column[n] for column in columns])])
        moved = [i for i, (a, b) in enumerate(zip(frame.get_flattened_data(), wall.get_flattened_data())) if a != b]
        ys = [i // frame.width for i in moved]
        xs = [i % frame.width for i in moved]
        height = max(ys) + 1 - min(ys)
        stretched = body.resize((min(body.width, max(xs) + 1 - min(xs)), height), Image.NEAREST)
        wall.alpha_composite(stretched, ((min(xs) + max(xs) + 1 - stretched.width) // 2, min(ys)))
        made["pieces"].append(wall)

    for kind, frames in made.items():
        for n, picture in enumerate(frames):
            picture.save(target / f"{kind}_{n:02}.png")
    return sum(len(frames) for frames in made.values())


def copy_wizards(source, game_dir):
    with tempfile.TemporaryDirectory() as tmp:
        subprocess.run(["cargo", "run", "--quiet", "--release", "-p", "f4x-extract", "--", "art",
                        str(game_dir / "Master of Magic Caster of Magic DLC"), str(Path(tmp) / "art"), "--loose"],
                       cwd=REPO, check=True)
        return sum(copy_wizard(source, Path(tmp) / "art/wizards", name, number) for name, number in NEW_WIZARDS.items())


def copy_art(source, game_dir, windows):
    assets = BASE
    # Only what this script writes is replaced: the tree also holds the original's art and Caster of Magic's.
    for old in (assets / "buildings", assets / "spells/tree_of_knowledge",
                *(assets / "art/units" / name for name in (*UNITS, *WINDOWS_UNITS))):
        if old.exists():
            shutil.rmtree(old)
    buildings = assets / "buildings"
    spell = assets / "spells/tree_of_knowledge"
    buildings.mkdir(parents=True)
    spell.mkdir(parents=True)
    count = 0
    for name, number in WARLORD.items():
        frames = sorted(source.glob(f"[Bb]uilding{number}_*.png"))
        if not frames:
            raise SystemExit(f"no picture of building {number} ({name}) in {source}")
        for path in frames:
            frame = int(path.stem.split("_")[1])
            shutil.copyfile(path, buildings / f"{name}_{frame:02}.png")
            count += 1
    framed(source / "ux207.png", spell / "global_00.png")
    count += 1 + copy_townsfolk(source, assets) + copy_units([source, windows], assets) + copy_units([windows], assets, WINDOWS_UNITS) + copy_heroes(source, windows) + copy_redrawn(source, windows)
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        subprocess.run(["cargo", "run", "--quiet", "--release", "-p", "f4x-extract", "--", "art",
                        str(game_dir / "Master of Magic Caster of Magic DLC"), str(root / "art"), "--loose"],
                       cwd=REPO, check=True)
        for slot, names in DLC.items():
            frames = list((root / "screens/city_screen/cityscape").glob(f"cityscap_{42 + slot:03}_*.png"))
            if not frames:
                raise SystemExit(f"no picture of Caster of Magic's building {slot}")
            for path in frames:
                for name in names:
                    shutil.copyfile(path, buildings / f"{name}_{path.stem.split('_', 2)[2]}.png")
                    count += 1
    for number, name in WINDOWS.items():
        shutil.copyfile(windows / f"Building{number}_0.png", buildings / f"{name}_00.png")
        count += 1
    return count


# The mod's `Music/NNN.wav` (the Windows program's music numbers, task 1026) and the file of ours it is, under
# `mods/warlord/assets-local/audio/`. 13, 14, 15: the three overland tracks (`Sound.OverlandBGM` of `Caster.exe` plays 13 when
# the wizard's power is under 42% of the best other's, 15 when it is over 110%, else 14), so they take the place of
# our `Bkgrnd_Negative`, `Bkgrnd_Neutral`, `Bkrgnd_Good`. 123: the bad diplomacy piece of Horus (Hadriex in the mod), the eighth wizard
# of the program's own order (`Wizardnames.txt`); the good piece, 50, is among the
# mod's files but is the program's own unchanged. 124 to 128: the scenes of added global enchantments (`CustomSound` in `spells.ini`), named by `sound.ron`.
MUSIC = {
    13: "music/101_bkgrnd_negative", 14: "music/100_bkgrnd_neutral", 15: "music/099_bkrgnd_good",
    123: "music/062_horus_bad",
    124: "warlord/124", 125: "warlord/125", 126: "warlord/126", 127: "warlord/127", 128: "warlord/128",
}


def copy_music(source):
    """Make an ogg of each of the mod's music files that is its own (the others of its list are the program's).
    Returns how many."""
    count = 0
    for number, name in MUSIC.items():
        wav = source / "Music" / f"{number}.wav"
        target = MOD / "assets-local/audio" / f"{name}.ogg"
        target.parent.mkdir(parents=True, exist_ok=True)
        subprocess.run(["oggenc", "--quiet", "-q", "5", "-o", str(target), str(wav)], check=True)
        count += 1
    return count


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--mod-source", type=Path,
                    default=REPO / "reference/CoM2ModWarlord1.5.12.9.1/WARLORD",
                    help="the Warlord mod's WARLORD folder")
    ap.add_argument("--game", type=Path, default=REPO / "reference/mom-classic",
                    help="the folder that holds the DLC's folder")
    ap.add_argument("--windows", type=Path,
                    default=REPO / "reference/com-windows/Master of Magic Caster Windows/Data",
                    help="the Data folder of Caster of Magic for Windows")
    ap.add_argument("--townsfolk", action="store_true",
                    help="copy only the townsfolk of the four new races")
    ap.add_argument("--wizards", action="store_true",
                    help="make only the pictures of the new wizard, into the mod's own folder")
    ap.add_argument("--heroes", action="store_true",
                    help="copy only the heroes' pictures (the twelve new and the seven renamed), not the rest")
    ap.add_argument("--redrawn", action="store_true",
                    help="copy only the six units of the game that Warlord draws again, into the mod's own folder")
    ap.add_argument("--units", action="store_true",
                    help="copy only the pictures of the placeholder units (`PLACEHOLDER_UNITS`), not the rest")
    ap.add_argument("--music", action="store_true",
                    help="make the ogg files of the mod's music only (needs oggenc)")
    args = ap.parse_args()
    if args.music:
        print(f"made {copy_music(args.mod_source)} music files in {MOD / 'assets-local/audio'}")
        return
    if args.wizards:
        print(f"made {copy_wizards(args.mod_source, args.game)} wizard pictures in {MOD / 'assets-local'}")
        return
    if args.redrawn:
        print(f"copied {copy_redrawn(args.mod_source, args.windows)} unit pictures to {MOD / 'assets-local'}")
        return
    if args.units:
        print(f"copied {copy_units([args.mod_source, args.windows], BASE, PLACEHOLDER_UNITS)} unit pictures to {BASE}")
        return
    if args.townsfolk:
        print(f"copied {copy_townsfolk(args.mod_source, BASE)} townsfolk pictures to {BASE}")
        return
    if args.heroes:
        print(f"copied {copy_heroes(args.mod_source, args.windows)} hero pictures to {BASE}")
        return
    print(f"copied {copy_art(args.mod_source, args.game, args.windows)} pictures to {BASE}")
    print(f"made {copy_wizards(args.mod_source, args.game)} wizard pictures in {MOD / 'assets-local'}")


if __name__ == "__main__":
    main()
