#!/usr/bin/env python3
"""Compare the units of a mod with the unit table of the original mod, row by row.

A unit in `mods/<mod>/content/units.ron` names its row of the original's unit table (`UNITS.INI`, or the program
itself for the DOS version of Caster of Magic) in `source`, with the
original's name as a comment: `(num: 71 /* draconian_magicians */, source: Some(71 /* Magisters */), ...)`. This script
pairs by that number only, never by name or by likeness, and lists:

  * sources: a number the table lacks, a comment that is not the table's name, a row of the table no unit
    names, and a unit of the mod that is not switched off and names none;
  * stats that differ, as `ours -> the original's`;
  * abilities the table gives and the unit lacks (+) or has besides (-), of those the script knows; not for DOS.

The originals have one Settlers unit for every race (row 44); the game has settlers of each race on purpose
(`docs/divergences.md` section 60), so neither that row nor a race's settlers without a row are listed.
In the Windows program `settler.CAS` sets a settler's stats by its race, whatever its row says, so the stats of
settlers are compared for the DOS version only.

It needs the original mod's files in `reference/` (git-ignored). Exit status 1 when anything is listed.
"""

import argparse
import re
import sys
from dataclasses import dataclass
from pathlib import Path

from exe_routines import UnitRecord, load_units

ROOT = Path(__file__).resolve().parent.parent
BASE = ROOT / "crates/f4x-def/content"
TABLES = {
    "caster_of_magic": ROOT / "reference/mom-classic/Master of Magic Caster of Magic DLC/WIZARDS.EXE",
    "caster_of_magic_2": ROOT / "reference/CoMWin1512/Data/UNITS.INI",
    "warlord": ROOT / "reference/CoM2ModWarlord1.5.12.9.1/WARLORD/UNITS.INI",
}
# The original's one Settlers unit for every race, which the game does not have, and the ability a settler has.
GENERIC_SETTLERS = 44
CREATE_OUTPOST = 11
COMMENT = re.compile(r"/\*.*?\*/")
# The keys of `UNITS.INI` that are an ability here, by its number, and the keys with a strength of their own.
ABILITIES = {
    "ArmorPiercing": 0,  # armor_piercing
    "Fear": 7,  # cause_fear
    "ColdImmunity": 9,  # cold_immunity
    "CreateUndead": 12,  # create_undead
    "DeathImmunity": 15,  # death_immunity
    "FireImmunity": 20,  # fire_immunity
    "FirstStrike": 22,  # first_strike
    "Flying": 23,  # flying
    "Forester": 24,  # forester
    "Healer": 26,  # healer
    "Illusion": 29,  # illusion_attack
    "IllusionImmunity": 30,  # illusion_immunity
    "Immolation": 31,  # immolation
    "Invisibility": 32,  # invisibility
    "LargeShield": 33,  # large_shield
    "LongRange": 37,  # long_range
    "Lucky": 38,  # lucky
    "MagicImmunity": 39,  # magic_immunity
    "Merging": 42,  # merging
    "MissileImmunity": 43,  # missile_immunity
    "Mountainwalk": 44,  # mountaineer
    "NegateFirstStrike": 47,  # negate_first_strike
    "Noncorporeal": 48,  # non_corporeal
    "PoisonImmunity": 51,  # poison_immunity
    "Purify": 53,  # purify
    "StoningImmunity": 64,  # stoning_immunity
    "Teleporting": 67,  # teleport
    "WallCrusher": 69,  # wall_crusher
    "Waterwalking": 70,  # water_walking
    "WeaponImmunity": 71,  # weapon_immunity
    "Windwalking": 73,  # wind_walking
    "Doom": 100,  # doom_damage
    "Supernatural": 105,  # supernatural
    "LightningResist": 136,  # lightning_resistance
    "Stealth": 138,  # stealth
}
STRENGTHS = {
    "DeathGaze": 14,  # death_gaze
    "FireBreath": 19,  # fire_breath
    "LightningBreath": 36,  # lightning_breath
    "DoomGaze": 45,  # doom_gaze
    "Poison": 52,  # poison_touch
    "StoningGaze": 63,  # stoning_gaze
}
# Keys that give the ability by being there, whatever the value (0 is a life steal without a penalty).
PRESENT = {
    "Life Steal": 34,  # life_steal
    "Regeneration": 54,  # regeneration
}
# A movement that does the work of an ability.
MOVEMENTS = {"Flying": (23,), "Swimming": (70,)}  # flying, water_walking
# The first of the DOS program's ranged types that is no shot: thrown (100), breath (101, 102), then the gazes.
THROWN_TYPE = 100
FIRST_GAZE_TYPE = 103
# The original writes the whole chance to hit and to block; the game's rows hold what is above it.
NORMAL_CHANCE = 30


def read_table(path: Path) -> dict[int, dict[str, str]]:
    """The numbered sections of an `.INI` file; the first of a doubled key counts."""
    table: dict[int, dict[str, str]] = {}
    row: dict[str, str] | None = None
    for line in path.read_text(encoding="latin1").splitlines():
        line = line.split(";")[0].strip()
        if line.startswith("["):
            number = re.match(r"\[(\d+)\]", line)
            row = table.setdefault(int(number[1]), {}) if number else None
        elif row is not None and "=" in line:
            key, value = line.split("=", 1)
            row.setdefault(key.strip(), value.strip())
    return table


def fields(row: str) -> dict[str, str]:
    """The fields of a RON struct or map, given without its brackets."""
    parts, depth, quoted, start = [], 0, False, 0
    for i, char in enumerate(row):
        if char == '"':
            quoted = not quoted
        elif quoted:
            continue
        elif char in "([{":
            depth += 1
        elif char in ")]}":
            depth -= 1
        elif char == "," and depth == 0:
            parts.append(row[start:i])
            start = i + 1
    parts.append(row[start:])
    pairs = (part.split(":", 1) for part in parts if ":" in part)
    return {key.strip(): value.strip() for key, value in pairs}


def read_rows(path: Path) -> dict[int, dict[str, str]]:
    """The rows of a content file that writes one row a line."""
    rows: dict[int, dict[str, str]] = {}
    for line in path.read_text().splitlines():
        line = line.strip().rstrip(",")
        if line.startswith("(num:"):
            if not line.endswith(")"):
                sys.exit(f"{path}: a row goes over more than one line: {line[:60]}")
            row = fields(COMMENT.sub("", line[1:-1]))
            rows.setdefault(int(row["num"]), {}).update(row)
    return rows


def switched_off(path: Path) -> set[int]:
    text = re.sub(r"//.*", "", COMMENT.sub("", path.read_text()))
    return {int(n) for block in re.findall(r"\bdisable: \[(.*?)\]", text, re.S) for n in re.findall(r"\d+", block)}


def number(value: str | None) -> float:
    return float(value or 0)


def numbers(text: str | None) -> list[int]:
    return [int(n) for n in re.findall(r"\d+", text or "")]


def our_stats(row: dict[str, str], caster_mana: dict[int, float]) -> dict[str, float]:
    stats = fields(row["stats"].strip("{}"))
    abilities = numbers(row.get("abilities"))
    upkeep = fields(row.get("upkeep", "").strip("()"))
    lair = re.search(r"\d+", row.get("lair_cost", ""))
    mana = number(stats.get("CasterMana")) or max((caster_mana.get(a, 0) for a in abilities), default=0)
    return {
        "attack": number(stats.get("Melee")),
        "ranged": number(stats.get("Ranged")),
        "ammo": number(stats.get("Ammo")),
        "thrown or breath": number(stats.get("Thrown")) + number(stats.get("ThrownSecond")),
        "poison": number(stats.get("Poison")),
        "to hit": number(stats.get("ToHit")),
        "to block": number(stats.get("ToBlock")),
        "defense": number(stats.get("Defense")),
        "resistance": number(stats.get("Resistance")),
        "hit points": number(stats.get("MaxHp")),
        "figures": number(stats.get("Figures")),
        "moves": number(stats.get("Moves")),
        "sight": number(stats.get("Sight")),
        "mana": mana,
        "cost": number(row["cost"]),
        "lair cost": float(lair[0]) if lair else number(row["cost"]),
        "upkeep": number(upkeep.get("mana")) or number(upkeep.get("gold")),
        "food": number(upkeep.get("food")),
    }


def their_stats(row: dict[str, str]) -> dict[str, float]:
    def get(key: str) -> float:
        return number(row.get(key))

    return {
        "attack": get("Attack"),
        "ranged": get("Ranged"),
        "ammo": get("Ammo"),
        "thrown or breath": get("Thrown") + get("FireBreath") + get("LightningBreath"),
        "poison": get("Poison"),
        "to hit": (get("Hit") or NORMAL_CHANCE) - NORMAL_CHANCE,
        "to block": (get("ToDefend") or NORMAL_CHANCE) - NORMAL_CHANCE,
        "defense": get("Defense"),
        "resistance": get("Resistance"),
        "hit points": get("HP"),
        "figures": get("Figures") or 1,
        "moves": get("Moves") / 2,
        "sight": get("Scouting") + 0.5,
        "mana": get("Caster"),
        "cost": get("Cost"),
        "lair cost": get("LairCost") or get("Cost"),
        "upkeep": get("Upkeep"),
        "food": get("Foodupkeep") / 2,
    }


def dos_stats(unit: UnitRecord) -> dict[str, float]:
    """What the DOS program's record says; it has no lair cost, no mana and no chance to block."""
    shoots = unit.ranged_type < THROWN_TYPE
    throws = THROWN_TYPE <= unit.ranged_type < FIRST_GAZE_TYPE
    return {
        "attack": unit.melee,
        "ranged": unit.ranged if shoots else 0,
        "ammo": unit.ammo if shoots else 0,
        "thrown or breath": unit.ranged if throws else 0,
        "to hit": 10 * unit.to_hit,
        "defense": unit.defense,
        "resistance": unit.resistance,
        "hit points": unit.hit_points,
        "figures": unit.figures,
        "moves": unit.moves / 2,
        "sight": unit.sight + 0.5,
        "cost": unit.cost,
    }


@dataclass
class Row:
    """A row of an original's table; `abilities` is None where the table is not read for them."""

    name: str
    stats: dict[str, float]
    abilities: set[int] | None


def original(path: Path) -> dict[int, Row]:
    if path.suffix == ".EXE":
        return {unit.index: Row(unit.name, dos_stats(unit), None) for unit in load_units(path)}
    rows = {}
    for num, row in read_table(path).items():
        abilities = {a for key, a in ABILITIES.items() if row.get(key) == "Yes"}
        abilities |= {a for key, a in STRENGTHS.items() if number(row.get(key))}
        abilities |= {a for key, a in PRESENT.items() if key in row}
        rows[num] = Row(row.get("Name", ""), their_stats(row), abilities)
    return rows


def compare(mod: str) -> int:
    if not TABLES[mod].exists():
        sys.exit(f"{mod}: the original's table is not here: {TABLES[mod].relative_to(ROOT)}")
    path = ROOT / "mods" / mod / "content/units.ron"
    table, changed, off = original(TABLES[mod]), read_rows(path), switched_off(path)
    units = read_rows(BASE / "units.ron")
    for num, row in changed.items():
        units.setdefault(num, {}).update(row)
    mana: dict[int, float] = {}
    names: dict[int, str] = {}
    for file in (BASE / "abilities.ron", path.with_name("abilities.ron")):
        text = file.read_text() if file.exists() else ""
        names |= {int(n): name for n, name in re.findall(r'\(num: (\d+), id: "(\w+)"', text)}
        for line in text.splitlines():
            found = re.search(r"\(num: (\d+)\b.*\bcaster_mana: (?:Some\()?(\d+)", line)
            if found:
                mana[int(found[1])] = float(found[2])
    said = dict(re.findall(r"\bsource: Some\((\d+) /\* (.*?) \*/\)", path.read_text()))
    wrong = [
        f"source {source} is {table[int(source)].name}, not {name}"
        for source, name in said.items()
        if int(source) in table and table[int(source)].name != name
    ]
    sources = {num: numbers(row["source"])[0] for num, row in units.items() if "source" in row}
    title = {num: f"{num} {row['id'].strip(chr(34))}" for num, row in units.items()}
    wrong += [f"{title[n]}: the table has no row {s}" for n, s in sources.items() if s not in table]
    wrong += [f"row {t} {table[t].name}: no unit" for t in sorted(set(table) - set(sources.values()) - {GENERIC_SETTLERS})]
    settlers = {n for n, row in units.items() if CREATE_OUTPOST in numbers(row.get("abilities"))}
    wrong += [f"{title[n]}: no source" for n in sorted(set(units) - set(sources) - off - settlers)]
    differing: list[str] = []
    for num, source in sorted(sources.items()):
        if source not in table or (table[source].name == "Settlers" and TABLES[mod].suffix == ".INI"):
            continue
        ours, row = our_stats(units[num], mana), table[source]
        gaps = [f"{k} {ours[k]:g} -> {v:g}" for k, v in row.stats.items() if ours[k] != v]
        if row.abilities is not None:
            known = {*ABILITIES.values(), *STRENGTHS.values(), *PRESENT.values()}
            has = {*numbers(units[num].get("abilities")), *MOVEMENTS.get(units[num]["movement"], ())} & known
            gaps += [f"+{names[a]}" for a in sorted(row.abilities - has)]
            gaps += [f"-{names[a]}" for a in sorted(has - row.abilities)]
        if gaps:
            differing.append(
                f"{title[num]} (row {source} {table[source].name}): {', '.join(gaps)}"
            )
    print(f"{mod}: {len(sources)} units name one of {len(table)} rows")
    listed = (
        ("Sources", wrong),
        ("Units, ours -> the original's", differing),
    )
    for heading, lines in listed:
        print(f"\n{heading}: {len(lines) or 'nothing'} to see to")
        print("".join(f"  {line}\n" for line in lines), end="")
    return len(wrong) + len(differing)


def main() -> int:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("mod", nargs="*", help=f"the mods to compare (default: {' '.join(TABLES)})")
    args = parser.parse_args()
    unknown = set(args.mod) - set(TABLES)
    if unknown:
        parser.error(f"no table is known for {', '.join(sorted(unknown))}; there are {', '.join(TABLES)}")
    found = 0
    for mod in args.mod or TABLES:
        found += compare(mod)
        print()
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
