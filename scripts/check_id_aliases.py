#!/usr/bin/env python3
"""Check that every content number written in the Rust code has the right alias beside it.

The code writes content by number, in one spelling: the alias in a comment right after the number, inside the
brackets (`BuildingId::new(32 /* city_walls */)`, `spells.id_numbered(53 /* spell_lock */)`). The comment is the
only help for a reader, so it must be there and must be the alias of that number in the content files of the base
game or of a mod. A number with an alias that is written alone (`spawn(w, 104 /* high_men_spearmen */)`) must be
that of some row of the name. Exit status 1 and a list when one is missing, wrong or elsewhere.

`--fix` writes missing aliases and moves those that stand behind the brackets; it never changes a wrong one,
because either the number or the alias may be the mistake.
"""

import argparse
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
# The registry a number is of, by its content file, and the types that name one of its rows.
REGISTRIES = {
    "abilities": ("abilities.ron", ["Ability", "AbilityId"]),
    "buildings": ("buildings.ron", ["BuildingId"]),
    "features": ("features.ron", ["FeatureId"]),
    "item_powers": ("item_powers.ron", ["ItemPowerId"]),
    "items": ("items.ron", ["ItemId"]),
    "races": ("races.ron", ["RaceId"]),
    "retorts": ("retorts.ron", ["Retort", "RetortId"]),
    "spells": ("spells.ron", ["SpellId"]),
    "terrains": ("terrain.ron", ["TerrainId"]),
    "units": ("units.ron", ["UnitId"]),
}
TYPES = {name: registry for registry, (_, names) in REGISTRIES.items() for name in names}
LOOKUPS = "id_numbered|by_num_mut|by_num"
NUMBER = re.compile(
    rf"\b(?P<call>(?P<type>{'|'.join([*TYPES, 'Id'])})::new|(?P<registry>\w+)\s*\.\s*(?:{LOOKUPS}))"
    r"\(\s*(?P<num>\d+)\s*(?:,?\s*/\*\s*(?P<inside>[^*]*?)\s*\*/)?\s*,?\s*(?P<line>//[^\n]*\n\s*)?\)"
    r"(?P<between>[ \t]*[,;)?]*)(?P<after>\s*/\*\s*(?P<block>\w+)\s*\*/|[ \t]*//[ \t]*(?P<rest>\w+)[ \t]*(?=\n))?"
)

# A number with an alias, wherever it stands.
LOOSE = re.compile(r"\b(\d+),?\s*/\*\s*([a-z][a-z0-9_]*)\s*\*/")


def aliases(file: str) -> dict[int, str]:
    """The alias of each number of a content file, from the base game and every mod."""
    found: dict[int, str] = {}
    for path in [ROOT / "crates/f4x-def/content" / file, *sorted(ROOT.glob(f"mods/*/content/{file}"))]:
        if not path.exists():
            continue
        text = path.read_text()
        # Features and terrain write the alias first.
        rows = [(n, a) for n, a in re.findall(r'num: (\d+), id: "(\w+)"', text)]
        rows += [(n, a) for a, n in re.findall(r'id: "(\w+)", num: (\d+)', text)]
        for number, alias in rows:
            found.setdefault(int(number), alias)
    return found


def rust_files() -> list[Path]:
    """The tracked Rust files of the workspace."""
    listed = subprocess.run(
        ["git", "ls-files", "crates/*.rs"], cwd=ROOT, capture_output=True, text=True, check=True
    )
    return [ROOT / line for line in listed.stdout.splitlines() if (ROOT / line).exists()]


def check(text: str, tables: dict[str, dict[int, str]], fix: bool) -> tuple[str, list[tuple[int, str]]]:
    """The text (with the aliases put right if `fix`), and the line and complaint of each problem left."""
    bad: list[tuple[int, str]] = []

    def look(m: re.Match) -> str:
        number, line = int(m["num"]), text.count("\n", 0, m.start()) + 1
        registry = TYPES.get(m["type"]) or m["registry"]
        what = f"{' '.join(m['call'].split())}({number})"
        if registry in tables:
            known = {tables[registry][number]} if number in tables[registry] else set()
        else:
            known = {t[number] for t in tables.values() if number in t}
            if not m["inside"]:
                bad.append((line, f"{what} needs an alias; its registry is not to be seen"))
                return m[0]
        if not known:
            bad.append((line, f"{what} does not exist"))
            return m[0]
        said = m["inside"] or m["block"] or m["rest"]
        if m["inside"] in known:
            return m[0]
        alias = min(known)
        everyones = {a for t in tables.values() for a in t.values()}
        if said and said != alias and (m["inside"] or said in everyones):
            bad.append((line, f"{what} is {alias}, not {said}"))
            return m[0]
        if not fix:
            bad.append((line, f"write {m['call']}({number} /* {alias} */)"))
            return m[0]
        after = "" if said == alias else (m["after"] or "")
        return f"{m['call']}({number} /* {alias} */){m['between']}{after}"

    fixed = NUMBER.sub(look, text)
    for m in LOOSE.finditer(NUMBER.sub("", text)):
        if not any(t.get(int(m[1])) == m[2] for t in tables.values()):
            line = text.count("\n", 0, text.find(m[0])) + 1
            bad.append((line, f"no row numbered {m[1]} is called {m[2]}"))
    return fixed, bad


def main() -> int:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument("--fix", action="store_true", help="write missing aliases and move misplaced ones")
    args = parser.parse_args()
    tables = {registry: aliases(file) for registry, (file, _) in REGISTRIES.items()}
    bad = []
    for path in rust_files():
        text = path.read_text()
        fixed, problems = check(text, tables, args.fix)
        bad += [f"{path.relative_to(ROOT)}:{line}: {problem}" for line, problem in problems]
        if fixed != text:
            path.write_text(fixed)
    print("\n".join(bad) if bad else "every content number has its alias beside it")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
