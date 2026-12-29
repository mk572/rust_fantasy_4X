#!/usr/bin/env python3
"""Writes `crates/f4x-client/content/sound.ron`: which of the original's sounds each spell and unit plays.

Reads the spell table (`SPELLDAT.LBX`, byte 30 of a record: the cast sound, positive is a `SOUNDFX.LBX`
entry and negative a `NEWSOUND.LBX` entry, and byte 32: the music of a global enchantment) from the
author's own copy of the game, and the units' sound bytes (high nibble the move sound, low nibble the
melee sound) from the ReMoM clone (`NEXTTURN.c`, which sets them at start-up). The numbers come from the
committed `crates/f4x-def/content/spells.ron` and `crates/f4x-def/content/units.ron`. A spell added after the
original takes the cast sound of the Caster of Magic DLC's row of the same name (`--dlc`; the DLC adds no unit
sounds), and an added global enchantment that row's music; Warlord's Tree of Knowledge has no row there and stays silent. What plays when is `docs/sound.md`.

Usage:
    python3 -I scripts/sound_table.py [--game DIR] [--dlc DIR] [--remom DIR] [--out FILE]
"""

import argparse
import re
import struct
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
DEFAULT_GAME = REPO / "reference/mom-classic/Master of Magic Official Release"
DEFAULT_DLC = REPO / "reference/mom-classic/Master of Magic Caster of Magic DLC"
DEFAULT_REMOM = Path.home() / "projects/ReMoM"

# Global enchantments whose music is entry 19 + the spell row's byte 32 (`WIZ_GlobalSpellAnim`).
# By id (the name in `spells.ron`), never by number: the numbers are the content's own and have moved (task 1065).
GLOBAL_SPELLS = [
    "eternal_night",
    "evil_omens",
    "zombie_mastery",
    "aura_of_majesty",
    "wind_mastery",
    "suppress_magic",
    "time_stop",
    "nature_awareness",
    "herb_mastery",
    "chaos_surge",
    "doom_mastery",
    "great_wasting",
    "meteor_storm",
    "armageddon",
    "tranquility",
    "life_force",
    "crusade",
    "just_cause",
    "holy_arms",
]
# Global enchantments added after the original: their music is in the same byte of the DLC's row of the same name.
ADDED_GLOBAL_SPELLS = [
    "aether_binding",
    "seismic_mastery",
    "fairy_ring",
    "power_link",
    "doomsday",
    "divine_order",
    "enlightenment",
]
# The heroes a later version remakes sound like the hero they are made from, whose pictures they have too.
REMADE_HEROES = {
    "beast_hunter": "beastmaster",
    "orc_archer": "orc_warrior",
    "spellsword": "warrior_mage",
    "templar": "swordsman",
    "arcane_archer": "elven_archer",
    "death_lord": "necromancer",
}
# The original's unit table has this many rows; the rows after them are the later versions, and have no sound byte here.
ORIGINAL_UNITS = 198
# Spells the original gives another spell's piece (id: MUSIC entry).
BORROWED = {"death_wish": 23, "great_unsummoning": 24}

HEADER = """\
// Which of the original's sounds each spell and unit plays (`docs/sound.md`, section 4). Written by
// `scripts/sound_table.py`; the numbers are entries of the original's sound files, which the
// client finds under `assets-local/audio` (`f4x-extract audio`). Without the files the game
// is silent.
//   spells:       the cast sound of a spell: a file under the audio folder, without its extension
//                 (`soundfx/093` is `soundfx/093_name.ogg`, a mod's own `mymod/zap` its `zap.ogg`); no entry is silent.
//   units:        the file of a unit's move sound (each square it walks) and of its melee sound; a missing one is silent.
//   global_music: the file of the scene of a global enchantment, or of a city spell with a piece other than its realm's.
"""


def sound_path(sound):
    """The file of a SPELLDAT cast sound: positive is a `SOUNDFX` entry, negative a `NEWSOUND` entry."""
    return f"soundfx/{sound:03}" if sound > 0 else f"newsound/{-sound:03}"


def move_path(n):
    """The file of a unit's move byte: 0 is silent and 13 is `NEWSOUND` entry 0."""
    return None if n == 0 else "newsound/000" if n == 13 else f"soundfx/{n:03}"


def unit_row(move, melee):
    parts = []
    if move_path(move):
        parts.append(f'move: "{move_path(move)}"')
    if melee != 8:
        parts.append(f'melee: "cmbtsnd/{melee:03}"')
    return "(" + ", ".join(parts) + ")"



def read_lbx(path):
    data = path.read_bytes()
    count, magic = struct.unpack_from("<HH", data, 0)
    if magic != 0xFEAD:
        raise ValueError(f"not an LBX file: {path}")
    offsets = struct.unpack_from(f"<{count + 1}I", data, 8)
    return [data[offsets[i]:offsets[i + 1]] for i in range(count)]


def spell_name_texts():
    """The English names of the spells by number (`name/spell.ron`)."""
    text = (REPO / "crates/f4x-lang/content/text/en/name/spell.ron").read_text(encoding="utf-8")
    return {int(n): name for n, name in re.findall(r'^\s*(\d+):\s*(?:\(text: )?"([^"]+)"', text, re.M)}


def numbered(path):
    """The (number, name) of each row, in the order of the file."""
    return [(int(n), i) for n, i in re.findall(r'\(num: (\d+), id: "(\w+)"', path.read_text(encoding="utf-8"))]


def main(argv):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0], formatter_class=argparse.RawDescriptionHelpFormatter, epilog=__doc__.split("\n", 2)[2])
    ap.add_argument("--game", type=Path, default=DEFAULT_GAME, help="the original game folder")
    ap.add_argument("--dlc", type=Path, default=DEFAULT_DLC, help="the Caster of Magic DLC folder")
    ap.add_argument("--remom", type=Path, default=DEFAULT_REMOM, help="the ReMoM clone")
    ap.add_argument("--out", type=Path, default=REPO / "crates/f4x-client/content/sound.ron", help="file to write")
    args = ap.parse_args(argv)

    spell_rows = numbered(REPO / "crates/f4x-def/content/spells.ron")
    unit_rows = numbered(REPO / "crates/f4x-def/content/units.ron")

    spell_nums = [n for n, _ in spell_rows]
    unit_nums = [n for n, _ in unit_rows]
    spell_names, unit_names = dict(spell_rows), dict(unit_rows)
    spell_by_id = {name: n for n, name in spell_rows}
    unknown = [i for i in GLOBAL_SPELLS + ADDED_GLOBAL_SPELLS + list(BORROWED) if i not in spell_by_id]
    if unknown:
        sys.exit(f"not in spells.ron: {unknown}")
    global_nums = {spell_by_id[i] for i in GLOBAL_SPELLS}

    entry = read_lbx(args.game / "SPELLDAT.LBX")[0]
    count, size = struct.unpack_from("<HH", entry, 0)
    rows = [entry[4 + i * size:4 + (i + 1) * size] for i in range(count)]
    # The original's spells are the first rows of spells.ron (row 0 of SPELLDAT is "None"); later versions add after them.
    if count - 1 > len(spell_nums):
        sys.exit(f"SPELLDAT has {count} rows, spells.ron {len(spell_nums)} spells")
    spells, music = {}, {}
    for i, row in enumerate(rows[1:]):
        sound = struct.unpack_from("<b", row, 30)[0]
        if sound:
            spells[spell_nums[i]] = sound
        if spell_nums[i] in global_nums:
            music[spell_nums[i]] = 19 + row[32]
    # The spells added after the original take the cast sound of the DLC's row of the same name (its SPELLDAT.LBX),
    # compared without regard to case; the DLC lacks Tree of Knowledge (Warlord's), which stays silent.
    dlc_entry = read_lbx(args.dlc / "SPELLDAT.LBX")[0]
    dlc_count, dlc_size = struct.unpack_from("<HH", dlc_entry, 0)
    dlc_sound, dlc_music = {}, {}
    for i in range(dlc_count):
        row = dlc_entry[4 + i * dlc_size:4 + (i + 1) * dlc_size]
        name = row[:19].split(b"\0")[0].decode("latin1").lower()
        dlc_sound[name] = struct.unpack_from("<b", row, 30)[0]
        dlc_music[name] = 19 + row[32]
    names = spell_name_texts()
    for n in spell_nums[count - 1:]:
        sound = dlc_sound.get(names.get(n, "").lower(), 0)
        if sound:
            spells[n] = sound
    for spell in ADDED_GLOBAL_SPELLS:
        music[spell_by_id[spell]] = dlc_music[names[spell_by_id[spell]].lower()]
    for spell, entry_no in BORROWED.items():
        music[spell_by_id[spell]] = entry_no
    missing = [s for s in global_nums if s not in music]
    if missing:
        sys.exit(f"no music read for: {[spell_names[m] for m in missing]}")

    text = (args.remom / "MoM/src/NEXTTURN.c").read_text(encoding="latin1")
    units = {}
    for off, name, value in re.findall(
        r"_unit_type_table\[(?:\(0x([0-9A-Fa-f]+) / sizeof\(struct s_UNIT_TYPE\)\)|(ut_\w+))\]\.Sound = (\d+);", text
    ):
        index = int(off, 16) // 36 if off else {"ut_Dwarf": 0, "ut_Nagas": ORIGINAL_UNITS - 1}[name]
        units[unit_nums[index]] = (int(value) >> 4, int(value) & 15)
    if len(units) != ORIGINAL_UNITS:
        sys.exit(f"{len(units)} unit sounds for the original's {ORIGINAL_UNITS} units")
    by_id = {name: num for num, name in unit_names.items()}
    for hero, original in REMADE_HEROES.items():
        units[by_id[hero]] = units[by_id[original]]

    out = [HEADER, "(\n    spells: {\n"]
    out += [f"        {k} /* {spell_names[k]} */: \"{sound_path(v)}\",\n" for k, v in spells.items()]
    out += ["    },\n    units: {\n"]
    out += [f"        {k} /* {unit_names[k]} */: {unit_row(m, ml)},\n" for k, (m, ml) in units.items() if unit_row(m, ml) != "()"]
    out += ["    },\n    global_music: {\n"]
    out += [f"        {k} /* {spell_names[k]} */: \"music/{v:03}\",\n" for k, v in music.items()]
    out += ["    },\n)\n"]
    args.out.write_text("".join(out), encoding="utf-8")
    print(f"{args.out}: {len(spells)} spells, {len(units)} units, {len(music)} global spells")


if __name__ == "__main__":
    main(sys.argv[1:])
