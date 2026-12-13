#!/usr/bin/env python3
"""Write the mod `mods/caster_of_magic` from the author's copy of the DOS Caster of Magic DLC.

The original content all stays: a unit, building, spell, retort or item of the original takes Caster
of Magic's values where the mod has it under the same name, wherever it moved it, and what the mod
brings new is added with a new number.

Numbers come from the data files and executables of the two games (the original and Caster of
Magic, `reference/mom-classic/`): a unit, building or spell value is changed only where Caster of
Magic differs from the original, so our own differences from the original stay. What the tables do
not say (building effects, spell effects, retorts, heroes' spells) is typed below from the mod's
document (`CASTEROFMAGIC.HTML`, version 6.08). Numbers and names only, no prose.

    python3 -I scripts/build_com_mod.py [--game DIR] [--out DIR] [--art]
"""
import argparse
import collections
import re
import shutil
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(REPO / "scripts"))
from import_mom import cstr, read_lbx, read_records, ron_str, slug  # noqa: E402

CONTENT = REPO / "crates/f4x-def/content"
CLIENT = REPO / "crates/f4x-client/content"
UNIT_TABLE, UNIT_SIZE, UNIT_COUNT = 169532, 36, 198  # in WIZARDS.EXE, the same in both games

# Flag words of a unit row (offset 24: movement, attributes 1, attributes 2, abilities, attacks).
FLAGS = {
    "a1": {0: "fire_immunity", 1: "stoning_immunity", 2: "missile_immunity", 3: "illusion_immunity",
           4: "cold_immunity", 5: "magic_immunity", 6: "death_immunity", 7: "poison_immunity",
           8: "weapon_immunity", 10: "lucky", 13: "spellcaster", 14: "spellcaster_major"},
    "a2": {0: "casts_healing", 1: "casts_fireball", 2: "casts_doom_bolt", 3: "immolation",
           4: "casts_web", 5: "cause_fear", 6: "resist_all", 7: "holy_bonus"},
    "abl": {1: "large_shield", 2: "planar_travel", 3: "wall_crusher", 4: "healer",
            5: "create_outpost", 6: "invisibility", 7: "create_undead", 8: "long_range", 9: "quick_casting", 10: "meld",
            11: "non_corporeal", 12: "wind_walking", 13: "regeneration", 14: "purify",
            15: "negate_first_strike"},
    "atk": {4: "doom_damage", 5: "destruction", 13: "supernatural", 0: "armor_piercing", 1: "first_strike", 2: "poison_touch", 3: "life_steal",
            6: "illusion_attack", 7: "stoning_touch", 11: "dispel_evil"},
    "move": {2: "water_walking", 4: "teleport", 5: "forester", 6: "mountaineer", 7: "merging"},
}
RANGED_ABILITIES = {"bow", "sling", "rock_throwing", "thrown", "fire_breath", "lightning_breath",
                    "nature_bolt", "sorcery_bolt", "death_bolt", "drow_bolt", "shaman_bolt",
                    "fireball_attack", "lightning_bolt", "ice_bolt", "sprite_bolt", "eldritch_weapon",
                    "doom_gaze", "death_gaze", "stoning_gaze"}

# The units Caster of Magic brings: its table slot -> (id, name, plural).
NEW_UNITS = {
    39: ("carrack", "Carrack", False),
    62: ("dark_elf_apprentices", "Dark Elf Apprentices", True),
    70: ("draconian_saints", "Draconian Saints", True),
    72: ("orc_horde", "Orc Horde", False),
    86: ("gnoll_jackal_riders", "Gnoll Jackal Riders", True),
    87: ("barbarian_gladiators", "Barbarian Gladiators", True),
    91: ("halfling_magicians", "Halfling Magicians", True),
    93: ("barbarian_spellzerkers", "Barbarian Spellzerkers", True),
    111: ("high_men_crusaders", "High Men Crusaders", True),
    118: ("high_men_knights", "High Men Knights", True),
    129: ("troll_magicians", "Troll Magicians", True),
    152: ("wild_boars", "Wild Boars", True),
    158: ("water_elemental", "Water Elemental", False),
    182: ("great_lizard", "Great Lizard", False),
}
ORC_WARRIOR = 6  # the hero Caster of Magic arms with a bow and renames: the same hero
SETTLERS = 44  # the one settler row of Caster of Magic, for every race
SHIPS = {35, 36, 38}
CARRACK = 39
# Pictures of the added units: entries of `units2` from here on, which the original does not reach.
NEW_PICTURE = 200

# Building effects (the document, "Buildings"): num -> list of (stat, op, value).
BUILDING_EFFECTS = {
    3: [("StartingXp", "Min", 30)],
    4: [("CityUnrest", "Add", -1)],
    5: [], 6: [], 11: [], 12: [], 14: [], 32: [],
    7: [("StartingXp", "Min", 80)],
    8: [("CityProduction", "Add", 2)],
    9: [("CityProduction", "Add", 2)],
    10: [("FarmerFood", "Add", 1)],
    13: [("CityMana", "Add", 6)],
    15: [("CityProduction", "Add", 6)],
    16: [("CityResearch", "Add", 6)],
    17: [("CityResearch", "Add", 12)],
    18: [("CityUnrest", "Add", -3), ("CitySight", "Min", 4.5)],
    19: [],
    20: [("CityResearch", "Add", 6)],
    21: [("CityMana", "Add", 10), ("CityResearch", "Add", 3)],
    22: [("CityMana", "Add", 2), ("CityUnrest", "Add", -1)],
    23: [],
    24: [("CityMana", "Add", 4), ("CityUnrest", "Add", -1)],
    25: [("CityMana", "Add", 6), ("CityUnrest", "Add", -1)],
    26: [("CityGold", "Add", 8)],
    27: [("CityGold", "Percent", 30)],
    28: [("CityGold", "Percent", 40)],
    29: [("CityFoodFlat", "Add", 2)],
    30: [("CityFoodFlat", "Add", 3), ("CityGrowth", "Add", 50)],
    31: [("CityFoodFlat", "Add", 3), ("CityProduction", "Percent", 10)],
    33: [("CityProduction", "Percent", 35)],
    34: [("CityProduction", "Percent", 25)],
}
# The buildings Caster of Magic brings, by its table slot (the original has another there).
NEW_BUILDINGS = {4: ("colosseum", "Colosseum"), 13: ("magic_market", "Magic Market"),
                 23: ("amplifying_tower", "Amplifying Tower")}
# Buildings a race cannot build (the document, "Races"); what needs one of them goes too.
FORBIDDEN = {0: [32, 25, 34, 16, 11, 6], 1: [14], 2: [14], 3: [11, 33], 4: [13, 9, 4, 17, 23, 28, 27],
             5: [32, 13, 11, 14], 6: [3, 6, 11, 14, 10], 7: [4, 14], 8: [11], 9: [22, 33, 7, 11, 14, 27, 28],
             10: [32, 34, 7, 12, 11], 11: [29, 4, 14], 12: [], 13: [32, 17, 11]}

# Retorts of the original that Caster of Magic keeps: num -> (cost, effects, or None to keep ours).
M = "(effect: Modify(stat: {}, op: {}, value: {}))"
MC = "(condition: {}, effect: Modify(stat: {}, op: {}, value: {}))"
RETORTS = {
    0: (1, None), 1: (2, None), 7: (1, None), 8: (2, None), 9: (1, None),
    10: (1, [M.format("SkillGainPercent", "Percent", 50)]),
    13: (1, None),
    14: (2, [MC.format("RealmIs(Arcane)", "ResearchIncome", "Percent", 100),
             M.format("DispelPower", "Add", 1), M.format("DispelMultiplier", "Add", 1)]),
    15: (1, None), 16: (1, None),
    17: (1, [MC.format("SpellIs(Crafting)", "SpellCostPercent", "Add", -50),
             MC.format("RealmIs(Arcane)", "SpellCostPercent", "Add", -25)]),
}
# The retorts it brings: (id, name, a retort of ours to start the row from, cost, effects).
NEW_RETORTS = [
    ("cult_leader", "Cult Leader", 5, 1, [M.format("ReligiousPercent", "Percent", 75)]),
    ("spellweaver", "Spellweaver", 6, 2, [MC.format("Not(SpellIs(Summoning))", "SpellCostPercent", "Add", -33)]),
    ("astrologer", "Astrologer", 12, 1, [M.format("NodeImmunity", "Add", 1)]),
]

def dmg(amount, types, resistible="true", traits=""):
    t = f", traits: ({traits})" if traits else ""
    return f"(when: OnCast, target: Chosen, effect: Damage(amount: {amount}, types: [{types}], resistible: {resistible}{t}))"


def summon(unit):
    return f"[(when: OnCast, target: Chosen, effect: Summon(unit: {unit}, count: 1))]"


def mod(stat, value, op="Add"):
    return M.format(stat, op, value)


def defence(realms, defense, resist):
    out = []
    if defense:
        out.append(f"(against: [{realms}], effect: DefenceBonus({defense}))")
    if resist:
        out.append(f"(against: [{realms}], effect: ResistanceBonus({resist}))")
    return "[" + ", ".join(out) + "]"


BATTLE_SUMMON = {"contexts": "[Battle]", "target": "Tile", "duration": "Instant"}

# The spells it brings that the engine can say: its slot -> (name, our spell to start from, fields).
NEW_SPELLS = {
    4: ("Wild Boars", 45, {**BATTLE_SUMMON, "effects": summon('"wild_boars"')}),
    7: ("Fairy Dust", 13, {"effects": "[" + dmg(7, "Cold, Magic, NatureRealm", traits="area: true, armor_piercing: true") + "]"}),
    12: ("Construct Catapult", 45, {**BATTLE_SUMMON, "effects": summon(37)}),
    20: ("Great Lizard", 20, {"effects": summon('"great_lizard"')}),
    25: ("Blizzard", 25, {"effects": "[(when: OnCast, target: UnitsOnChosenSquare, effect: Damage(amount: 14, types: [Cold, Magic, NatureRealm], resistible: false, traits: (area: true, armor_piercing: true)))]"}),
    42: ("AEther Sparks", 50, {"effects": "[" + dmg(20, "Magic, SorceryRealm") + "]"}),
    55: ("Water Elemental", 92, {"effects": summon('"water_elemental"')}),
    134: ("Exorcise", 134, {"effects": "[(when: OnCast, target: Chosen, effect: Slay(realm: Life, modifier: -1, only: Fantastic, undead_modifier: -4))]"}),
    148: ("Exaltation", 125, {"effects": "[(when: OnCast, target: Chosen, effect: Heal(8))]"}),
    153: ("Call to Arms", 45, {**BATTLE_SUMMON, "effects": summon(113)}),
    163: ("Zombies", 45, {**BATTLE_SUMMON, "effects": summon(174)}),
    177: ("Reaper Slash", 83, {"effects": "[" + dmg(42, "Poison, Magic, DeathRealm") + "]"}),
    191: ("Summon Demon", 90, {"contexts": "[Battle, Overland]", "effects": summon(169)}),
}
# A spell of the original that changed in more than its cost: our number -> fields to set.
SPELL_CHANGES = {
    2: {"defence": defence("ChaosRealm, NatureRealm", 4, 4)},
    13: {"effects": "[" + dmg(35, "Cold, Magic, NatureRealm") + "]"},
    21: {"defence": defence("ChaosRealm, NatureRealm", 12, 0)},
    46: {"save": "Some((modifier: -2, types: [Illusion]))"},
    50: {"effects": "[" + dmg(18, "Illusion, Magic, SorceryRealm") + "]"},
    53: {"save": "Some((modifier: -4, types: [Illusion]))", "effects": "[" + mod("ToHit", -3) + "]"},
    64: {"effects": "[(when: OnCast, target: Chosen, effect: Slay(realm: Sorcery, modifier: -4, only: Fantastic))]"},
    67: {"effects": "[" + ", ".join([mod("Melee", -3), mod("Ranged", -5), mod("Defense", -5), mod("Resistance", -5)]) + "]"},
    83: {"effects": "[" + dmg(24, "Fire, Magic, ChaosRealm") + "]"},
    88: {"save": "Some((modifier: -2))"},
    89: {"save": "Some((modifier: -5))"},
    91: {"effects": "[" + dmg(36, "Lightning, Magic, ChaosRealm", traits="armor_piercing: true") + "]"},
    96: {"effects": "[" + dmg(12, "Fire, Magic, ChaosRealm", traits="area: true") + "]"},
    101: {"effects": "[" + dmg(12, "Lightning, Magic, ChaosRealm", "false", "armor_piercing: true, decaying: true") + "]"},
    104: {"effects": "[" + dmg(12, "Magic, ChaosRealm, Doom", "false") + "]"},
    109: {"effects": "[(when: OnCast, target: AllEnemyUnits, effect: Damage(amount: 32, types: [Fire, Magic, ChaosRealm], resistible: true))]"},
    121: {"defence": defence("ChaosRealm, DeathRealm", 5, 5)},
    122: {"effects": "[" + dmg(23, "Magic, LifeRealm", "false") + "]"},
    123: {"effects": "[" + mod("Moves", 1) + ", " + mod("Defense", 2) + "]"},
    146: {"effects": "[" + mod("StartingXp", 180, "Min") + "]"},
    145: {"effects": "[" + mod("CityGold", 50, "Percent") + "]"},
    162: {"save": "Some((modifier: -7, types: [Death]))", "effects": "[" + mod("Melee", -3) + ", " + mod("Ranged", -3) + "]"},
    172: {"save": "Some((modifier: -3, types: [Death]))"},
    94: {"effects": "[" + mod("Melee", 3) + ", " + mod("Ranged", 2) + ", (effect: GrantAbility(41))]"},
    107: {"effects": "[(when: OnCast, target: UnitsOnChosenSquare, effect: Damage(amount: 12, types: [Fire, Magic, ChaosRealm], resistible: false, traits: (area: true)))]"},
}
# Spellings that differ between the two games' tables.
SPELL_ALIASES = {"invisibility": "invisiblity", "darkritual": "darkrituals"}
SPELL_REALMS = ["Nature", "Sorcery", "Chaos", "Life", "Death"]  # forty slots each, ten a rarity
RARITIES = ["Common", "Uncommon", "Rare", "VeryRare"]

# Heroes (the document, "Hero types"): unit -> (random picks, innate spells by Caster of Magic name).
HEROES = {
    0: (0, []), 1: (0, []), 2: (0, ["Dispelling Wave", "Phantom Warriors", "Psionic Blast"]), 3: (0, []),
    4: (1, ["Resist Elements", "Wild Boars"]), 5: (0, ["Confusion", "Vertigo"]), 6: (1, []), 7: (1, ["Healing"]),
    8: (1, []), 9: (0, []), 10: (0, ["Petrify", "Web", "Ice Bolt", "Wild Boars"]), 11: (2, []),
    12: (1, ["Web", "Flight", "Fire Elemental", "Black Sleep"]),
    13: (2, ["Flame Strike", "Fireball", "Fire Elemental", "Fire Bolt"]), 14: (1, []),
    15: (1, ["Resist Magic", "Guardian Wind"]), 16: (2, ["Resist Elements", "Fairy Dust"]), 17: (2, []),
    18: (2, ["Black Prayer", "Darkness", "Mana Leak", "Possession"]), 19: (3, []), 20: (3, []), 21: (1, []),
    22: (2, []), 23: (2, ["Lightning Bolt", "Warp Lightning", "Doom Bolt"]), 24: (5, []),
    25: (2, ["Confusion", "Mind Storm", "Phantom Warriors"]), 26: (2, ["Raise Dead", "Healing"]),
    27: (1, ["Exorcise", "Healing", "Holy Word", "Prayer"]), 28: (1, []), 29: (1, []),
    30: (4, ["Elemental Armor", "Flight", "Stasis"]), 31: (2, []),
    32: (0, ["Animate Dead", "Zombies", "Weakness"]), 33: (3, []), 34: (0, ["Lionheart", "Healing", "Mass Healing", "Holy Weapon"]),
}

# Fixed hero abilities ("*" is the doubled one) and caster mana as (at level 1, per level).
HERO_ABILITIES = {
    0: "armsmaster constitution", 1: "might", 2: "sage", 3: "noble logistics", 4: "soul_linker", 5: "leadership", 6: "supply_commander", 8: "blademaster*",
    9: "agility", 11: "agility*", 12: "agility", 13: "arcane_power", 14: "blademaster*", 15: "guiding_beacon", 16: "lucky",
    17: "might", 18: "charmed", 19: "noble", 20: "blademaster", 21: "leadership legendary*",
    22: "blademaster might charmed", 23: "arcane_power*", 26: "blademaster agility constitution armsmaster",
    27: "charmed noble prayermaster* divine_barrier", 28: "legendary might* prayermaster",
    29: "legendary might blademaster constitution", 30: "blademaster",
    31: "leadership* constitution* noble armsmaster* logistics", 32: "arcane_power* sage* soul_linker*",
    33: "constitution arcane_power", 34: "leadership constitution prayermaster might* guiding_beacon divine_barrier",
}
HERO_MANA = {
    2: (19, 7), 4: (14, 4), 5: (16, 3), 7: (20, 5), 10: (15, 5), 12: (19, 6), 13: (36, 6), 15: (19, 5),
    16: (15, 5), 18: (25, 5), 19: (20, 5), 23: (34, 8), 24: (21, 6), 25: (28, 14), 26: (15, 5),
    27: (32, 8), 30: (22, 7), 32: (30, 10), 33: (19, 7), 34: (20, 5),
}
# Hero abilities of the mod that no rule of the game can say.
HERO_UNSAID = ["Ritual Master", "AEther Master", "Capacity", "Battlemage"]

# The pictures of each item type (`ItemKind::icon_range`).
ICON_RANGES = {"Sword": (0, 8), "Mace": (9, 19), "Axe": (20, 28), "Bow": (29, 37), "Staff": (38, 46),
               "Chainmail": (47, 54), "Platemail": (55, 61), "Shield": (62, 71), "Misc": (72, 106),
               "Wand": (107, 115)}

# Level paths (the document, "Levels and Experience"): thresholds and each level's own gain.
HERO_XP = [0, 30, 80, 180, 300, 550, 900, 1400, 2000]
STANDARD_XP = [0, 30, 80, 180]


def copy_art(builder, game_dir, out):
    """Put the pictures of the added units and buildings into the mod's `assets/`, at the picture
    numbers the mod gives them."""
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        subprocess.run(["cargo", "run", "--quiet", "--release", "-p", "f4x-extract", "--", "art",
                        str(game_dir / "Master of Magic Caster of Magic DLC"), str(root / "art"), "--loose"],
                       cwd=REPO, check=True)
        assets = out / "assets" / "art"
        if assets.parent.exists():
            shutil.rmtree(assets.parent)
        count = 0

        def put(source, folder, name):
            nonlocal count
            (assets / folder).mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source, assets / folder / name)
            count += 1

        for k, slot in enumerate(NEW_UNITS):
            entry, unit_type = NEW_PICTURE + k, 120 + NEW_PICTURE + k
            number = unit_type // 15 + 1
            figures = f"figures{number}" if number < 10 else f"figure{number}"
            for path in (root / "art/units" / builder.units[slot]["id"].strip('"')).glob("*.png"):
                parts = path.stem.split("_")
                if parts[0] == "picture":
                    put(path, "units2", f"{entry:03}_{'_'.join(parts[1:])}.png")
                elif parts[0] == "figure":
                    figure = unit_type % 15 * 8 + int(parts[1])
                    put(path, figures, f"{figure:03}_{'_'.join(parts[2:])}.png")
        for slot, number in builder.building_numbers().items():
            # `cityscap.lbx` entry 42 + slot draws building `slot`; the client draws 100 + n for n.
            for path in (root / "screens/city_screen/cityscape").glob(f"cityscap_{42 + slot:03}_*.png"):
                put(path, "cityscap", f"{100 + number}_{path.stem.split('_', 2)[2]}.png")
    return count


class Game:
    def __init__(self, root):
        self.root = root
        self.exe = (root / "WIZARDS.EXE").read_bytes()
        self.units = [self.exe[UNIT_TABLE + i * UNIT_SIZE:][:UNIT_SIZE] for i in range(UNIT_COUNT)]
        first = struct.unpack_from("<H", self.units[0])[0]
        at = self.exe.find(b"Dwarf\0Barbarian\0")
        if at < 0:
            at = next(m.start() for m in re.finditer(rb"Dwarf\0(?=Barbarian\0)", self.exe))
        self.names_base = at - first

    def unit_name(self, i):
        o = self.names_base + struct.unpack_from("<H", self.units[i])[0]
        return self.exe[o:self.exe.index(b"\0", o)].decode("latin1")

    def table(self, name):
        return read_records(read_lbx(self.root / f"{name}.LBX")[0])


def fields(row):
    """Split `(a: 1, b: (..))` into an ordered dict of top-level `name: value` texts."""
    body = row[row.index("(") + 1:row.rindex(")")]
    out, depth, start, quoted = collections.OrderedDict(), 0, 0, False
    for i, ch in enumerate(body + ","):
        if ch == '"':
            quoted = not quoted
        elif quoted:
            continue
        elif ch in "([{":
            depth += 1
        elif ch in ")]}":
            depth -= 1
        elif ch == "," and depth == 0:
            part = body[start:i].strip()
            if part:
                key, _, value = part.partition(":")
                out[key.strip()] = value.strip()
            start = i + 1
    return out


def rows(name, key="num"):
    out = collections.OrderedDict()
    for line in (CONTENT / name).read_text().splitlines():
        if re.match(rf"\s*\({key}: ", line):
            f = fields(line.split("  //")[0].rstrip().rstrip(","))
            out[int(f[key])] = f
    return out


def patch(changes, removed=(), header=""):
    """A table patch file: `changes` is a list of (id, ordered fields, comment)."""
    out = [header, "("]
    out.append("    change: [")
    for ident, f, comment in changes:
        if comment:
            out.append(f"        // {comment}")
        body = ", ".join(f"{k}: {v}" for k, v in f.items())
        out.append(f"        (id: {ron_str(ident)}, {body}),")
    out.append("    ],")
    if removed:
        out.append("    remove: [" + ", ".join(ron_str(r) for r in removed) + "],")
    out.append(")")
    return "\n".join(out) + "\n"


def number(v):
    return str(int(v)) if v == int(v) else str(v)


def unit_flags(row):
    words = struct.unpack_from("<5H", row, 24)
    return {name for word, value in zip(["move", "a1", "a2", "abl", "atk"], words)
            for bit, name in FLAGS[word].items() if value >> bit & 1}


class Builder:
    def __init__(self, game_dir):
        self.old = Game(game_dir / "Master of Magic Official Release")
        self.new = Game(game_dir / "Master of Magic Caster of Magic DLC")
        self.ability_num = {f["id"].strip('"'): n for n, f in rows("abilities.ron").items()}
        self.ability_id = {n: i for i, n in self.ability_num.items()}
        self.units = rows("units.ron")
        self.spells = rows("spells.ron")
        self.names = collections.defaultdict(dict)  # name file -> num or id -> RON value
        self.ranged_of_type = self.ranged_map()
        self.sight_of = self.stat_map(19, "Sight")

    def abilities_of(self, unit):
        text = self.units[unit].get("abilities", "[]").strip("[]")
        return [self.ability_id[int(x)] if x.strip().isdigit() else x.strip().strip('"')
                for x in text.split(",") if x.strip()]

    def ranged_map(self):
        """The ranged-attack type byte -> the ability our rows of the original's units give it."""
        votes = collections.defaultdict(collections.Counter)
        for i in range(UNIT_COUNT):
            kind = struct.unpack_from("<b", self.old.units[i], 4)[0]
            found = [a for a in self.abilities_of(i) if a in RANGED_ABILITIES]
            votes[kind][found[0] if found else None] += 1
        return {kind: c.most_common(1)[0][0] for kind, c in votes.items()}

    def stat_map(self, offset, key):
        votes = collections.defaultdict(collections.Counter)
        for i in range(UNIT_COUNT):
            stats = fields(self.units[i]["stats"].replace("{", "(").replace("}", ")"))
            if key in stats:
                votes[self.old.units[i][offset]][stats[key]] += 1
        return {v: c.most_common(1)[0][0] for v, c in votes.items()}

    # ----------------------------------------------------------------- units

    def unit_change(self, i, j, reused=False):
        """The fields of our unit `i` that Caster of Magic's slot `j` changes; with `reused`, of a new
        unit whose row starts as a copy of `i`."""
        old, new, ours = self.old.units[i], self.new.units[j], self.units[i]
        change = collections.OrderedDict()

        def byte(row, o):
            return struct.unpack_from("<b", row, o)[0]

        def differs(o):
            return reused or old[o] != new[o]

        stats = fields(ours["stats"].replace("{", "(").replace("}", ")"))
        before = dict(stats)
        for key, o in [("Melee", 2), ("Defense", 7), ("Resistance", 8), ("MaxHp", 18), ("Figures", 21)]:
            if differs(o):
                stats[key] = str(byte(new, o))
        for key, o in [("Ranged", 3), ("Ammo", 5), ("ToHit", 6), ("Transport", 20), ("Construction", 22),
                       ("SpecialLevel", 23)]:
            if differs(o):
                if byte(new, o) > 0:
                    stats[key] = str(byte(new, o))
                else:
                    stats.pop(key, None)
        if differs(9):
            stats["Moves"] = number(byte(new, 9) / 2)
        if differs(19) and new[19] in self.sight_of:
            stats["Sight"] = self.sight_of[new[19]]
        if stats != before:
            change["stats"] = "{" + ", ".join(f"{k}: {v}" for k, v in stats.items()) + "}"

        if int(stats.get("Ranged", 0)) > 0 and int(stats.get("Ammo", 0)) <= 0:
            stats["Ammo"] = "1"
            change["stats"] = "{" + ", ".join(f"{k}: {v}" for k, v in stats.items()) + "}"

        cost_old, cost_new = (struct.unpack_from("<h", r, 10)[0] for r in (old, new))
        kind = "Normal" if reused and ours["kind"] == "Fantastic" else ours["kind"]
        if reused or cost_old != cost_new:
            change["cost"] = str(cost_new)
            if "hero" in ours:
                change["hero"] = re.sub(r"hire_cost: \d+", f"hire_cost: {cost_new}", ours["hero"])

        upkeep = fields(ours.get("upkeep", "()"))
        u_before = dict(upkeep)
        value = byte(new, 12)
        summoned = i > 34 and new[13] >= 14 if reused else 154 <= i
        ship = j == CARRACK if reused else i in SHIPS
        if reused and summoned:
            upkeep = {}
        if differs(12):
            key = "mana" if summoned else "gold"
            if value > 0:
                upkeep[key] = str(value)
            else:
                upkeep.pop(key, None)
        # Every unit eats half a food; machines and ships eat nothing, and ships cost nothing.
        if "food" in upkeep or (reused and not summoned and i > 34):
            upkeep["food"] = "0.5"
        if (i == 37 and not reused) or ship:
            upkeep.pop("food", None)
        if ship:
            upkeep.pop("gold", None)
        if upkeep != u_before:
            change["upkeep"] = "(" + ", ".join(f"{k}: {v}" for k, v in upkeep.items()) + ")"

        have = self.abilities_of(i)
        was, now = unit_flags(old), unit_flags(new)
        kind_old, kind_new = byte(old, 4), byte(new, 4)
        if reused:
            abilities = sorted(now, key=self.ability_num.get)
            gone_ranged = None
            extra = self.ranged_of_type.get(kind_new)
        else:
            abilities = [a for a in have if a not in was - now]
            abilities += sorted(now - was - set(abilities), key=self.ability_num.get)
            gone_ranged = self.ranged_of_type.get(kind_old) if kind_old != kind_new else None
            extra = self.ranged_of_type.get(kind_new) if kind_old != kind_new else None
        abilities = [a for a in abilities if a != gone_ranged]
        if extra and extra not in abilities:
            abilities.append(extra)
        if reused and byte(new, 9) >= 8 and j in (86, 118):
            abilities.append("cavalry")

        move_word = struct.unpack_from("<H", new, 24)[0]
        movement = "Flying" if move_word & 8 else "Sailing" if move_word & 2 else "Walking"
        old_word = struct.unpack_from("<H", old, 24)[0]
        if reused or (move_word ^ old_word) & 0b1010:
            if movement != ours["movement"]:
                change["movement"] = movement
            if movement == "Flying" and "flying" not in abilities:
                abilities.append("flying")
            if movement != "Flying" and "flying" in abilities:
                abilities.remove("flying")
        if abilities != have:
            change["abilities"] = "[" + ", ".join(ron_str(a) for a in abilities) + "]"

        req_old, req_new = (tuple(b for b in (r[14], r[15]) if b >= 3) for r in (old, new))
        if 34 < i < 154 and (reused or req_old != req_new or set(req_new) & set(NEW_BUILDINGS)):
            change["requires"] = self.building_list(b for b in req_new if b <= 35)

        if reused:
            race = new[13]
            if i <= 34:
                pass
            elif race < 14:
                change["kind"] = kind
                change["race"] = f"Some({race})"
                change["level_path"] = "Some(2)"
                if "realm" in ours:
                    change["realm"] = "None"
                    change["upkeep"] = "(" + ", ".join(f"{k}: {v}" for k, v in upkeep.items()) + ")"
            elif summoned:
                change["kind"] = "Summoned"
                change["race"] = change["level_path"] = "None"
                change["requires"] = "[]"
                change["upkeep"] = "(" + ", ".join(f"{k}: {v}" for k, v in upkeep.items()) + ")"
                change["realm"] = {16: "Some(Nature)", 17: "Some(Sorcery)", 18: "Some(Chaos)"}.get(race, ours.get("realm", "None"))
        return change

    @staticmethod
    def key(game, i):
        return game.unit_name(i).lower(), game.units[i][13]

    def swordsmen_of(self, settler):
        """The number of the swordsmen of the settler's race: what stays behind a new outpost."""
        wanted = settler["id"].strip('"').replace("_settlers", "_swordsmen")
        return next(row["num"] for row in self.units.values() if row["id"].strip('"') == wanted)

    def units_patch(self):
        theirs = {}
        for j in range(UNIT_COUNT):
            theirs.setdefault(self.key(self.new, j), j)
        changes, self.unsourced = [], set()
        for i, ours in self.units.items():
            if i >= UNIT_COUNT:
                continue
            if self.old.unit_name(i) == "Settlers":
                j = SETTLERS
            else:
                j = i if i == ORC_WARRIOR else theirs.get(self.key(self.old, i))
            if j is None:
                self.unsourced.add(i)
                # Caster of Magic has no such unit; its rule that units eat half a food still holds.
                upkeep = fields(ours.get("upkeep", "()"))
                if "food" not in upkeep or upkeep["food"] == "0.5":
                    continue
                upkeep["food"] = "0.5"
                change = {"upkeep": "(" + ", ".join(f"{k}: {v}" for k, v in upkeep.items()) + ")"}
            else:
                change = self.unit_change(i, j)
                if j == SETTLERS:
                    change["founding_leaves"] = f"Some({self.swordsmen_of(ours)})"
                if "never_built" in ours and 39 <= i < 154:
                    change["never_built"] = "false"
            comment = ""
            if i == ORC_WARRIOR:
                comment = "renamed"
                self.names["unit"][i] = '(text: "Orc Archer", plural: false, short: "Archer")'
            if change:
                changes.append((ours["id"].strip('"'), change, comment))
        text = patch(changes, header="// Units: the original's, with Caster of Magic's values where it has the same unit; then its own.")
        added = ["        (" + ", ".join(f"{k}: {v}" for k, v in row.items()) + ")," for row in self.new_units()]
        return text[:text.rindex(")")] + "    add: [\n" + "\n".join(added) + "\n    ],\n)\n"

    def new_units(self):
        for slot, (ident, name, plural) in NEW_UNITS.items():
            row = collections.OrderedDict(self.units[slot])
            row.update(self.unit_change(slot, slot, reused=True))
            row.pop("num")  # the loader numbers a new row
            row.pop("never_built", None)
            row["id"] = ron_str(ident)
            if row["kind"] == "Summoned":
                row["hireable"] = "false"
            short = name.split()[-1] if plural else name
            self.names["unit"][ron_str(ident)] = f"(text: {ron_str(name)}, plural: {str(plural).lower()}, short: {ron_str(short)})"
            yield row

    def races_patch(self):
        changes = []
        for num, ours in rows("races.ron").items():
            added = [ron_str(ident) for slot, (ident, _, _) in NEW_UNITS.items() if self.new.units[slot][13] == num]
            change = collections.OrderedDict()
            if added:
                change["units"] = "[" + ", ".join([ours["units"].strip("[] ")] + added) + "]"
            if num == 1:
                change["mana_per_citizen"] = "0"
            if change:
                changes.append((ours["id"].strip('"'), change, ""))
        return patch(changes, header="// The new units join their races.")

    # ------------------------------------------------------------- buildings

    def building_numbers(self):
        """The numbers the loader gives the added buildings, by Caster of Magic's slot."""
        first = max(rows("buildings.ron")) + 1
        return {slot: first + k for k, slot in enumerate(NEW_BUILDINGS)}

    def building_list(self, slots):
        """Caster of Magic's building slots as a list that names ours."""
        return "[" + ", ".join(ron_str(NEW_BUILDINGS[b][0]) if b in NEW_BUILDINGS else str(b) for b in slots) + "]"

    def buildings_patch(self):
        old, new = self.old.table("BUILDDAT"), self.new.table("BUILDDAT")
        ours = rows("buildings.ron")

        def values(rec):
            return struct.unpack_from("<16h", rec, 20)

        needs = {n: list(dict.fromkeys(r for r in values(new[n])[:2] if 3 <= r <= 35)) for n in ours}
        allowed = {}
        for race in range(14):
            have = set(ours) - set(FORBIDDEN[race])
            while True:
                lost = {b for b in have if any(r not in have for r in needs[b])}
                if not lost:
                    break
                have -= lost
            # A unit of the original that Caster of Magic lacks stays, so what it needs stays too.
            wanted = [int(b) for i, u in self.units.items()
                      if i in self.unsourced and u.get("race") == f"Some({race})"
                      for b in u.get("requires", "[]").strip("[]").split(",") if b.strip()]
            while wanted:
                b = wanted.pop()
                if b not in have:
                    have.add(b)
                    wanted += needs[b] if b not in NEW_BUILDINGS else []
            allowed[race] = have

        changes, added = [], []
        for num, row in ours.items():
            o, n = values(old[num]), values(new[num])
            ident = row["id"].strip('"')
            change = collections.OrderedDict()
            if o[12] != n[12] or num in NEW_BUILDINGS:
                change["cost"] = str(n[12])
            change["upkeep_gold"] = str(max(0, -n[6]))
            change["requires"] = self.building_list(needs[num])
            if "replaces" in row:
                change["replaces"] = "None"
            change["races"] = str([r for r in range(14) if num in allowed[r]])
            if num in BUILDING_EFFECTS:
                change["effects"] = "[" + ", ".join(M.format(*e) for e in BUILDING_EFFECTS[num]) + "]"
            if num not in NEW_BUILDINGS:
                changes.append((ident, change, ""))
                continue
            # A new building, and the original's one of this slot stays as it was.
            new_id, name = NEW_BUILDINGS[num]
            new_row = collections.OrderedDict(row)
            new_row.update(change)
            for field in ("num", "coastal", "terrain", "replaces"):
                new_row.pop(field, None)
            new_row.update(id=ron_str(new_id), help="None")
            added.append("        (" + ", ".join(f"{k}: {v}" for k, v in new_row.items()) + "),")
            self.names["building"][ron_str(new_id)] = f"(text: {ron_str(name)}, an: {str(name[0] in 'AEIOU').lower()})"
            # The original keeps its races, less those that can no longer build what it needs.
            have = [int(x) for x in row["races"].strip("[]").split(",")]
            need = [int(x) for x in row.get("requires", "[]").strip("[]").split(",") if x.strip()]
            left = [r for r in have if all(b in allowed[r] or b in NEW_BUILDINGS for b in need)]
            if left != have:
                changes.append((ident, {"races": str(left)}, ""))
        text = patch(changes, header="// Buildings: costs, upkeep and requirements from BUILDDAT.LBX, effects and race lists from the document.")
        return text[:text.rindex(")")] + "    add: [\n" + "\n".join(added) + "\n    ],\n)\n"

    # ---------------------------------------------------------------- spells

    @staticmethod
    def spell_key(name):
        key = name.lower().replace(" ", "")
        return SPELL_ALIASES.get(key, key)

    def spell_index(self, game):
        """Name key -> number of every spell of a game."""
        table, out = game.table("SPELLDAT"), {}
        for i in range(1, 215):
            out.setdefault(self.spell_key(cstr(table[i][:19]).strip()), i)
        return out

    @staticmethod
    def slot_place(i):
        """(realm, rarity) of a slot of the five realms, else None."""
        return (SPELL_REALMS[(i - 1) // 40], RARITIES[(i - 1) % 40 // 10]) if i <= 200 else None

    def spells_patch(self):
        old, new = self.old.table("SPELLDAT"), self.new.table("SPELLDAT")
        theirs = self.spell_index(self.new)
        self.spell_ref = {}  # name key -> how a row of the mod names the spell (number or id)
        changes = []
        for i, ours in self.spells.items():
            key = self.spell_key(cstr(old[i][:19]).strip())
            self.spell_ref.setdefault(key, str(i))
            j = theirs.get(key)
            if j is None:
                continue
            change = collections.OrderedDict(SPELL_CHANGES.get(i, {}))
            was_cost, was_research = struct.unpack_from("<hH", old[i], 26)
            cost, research = struct.unpack_from("<hH", new[j], 26)
            if cost > 0 and cost != was_cost and str(cost) != ours["cost"]:
                change["cost"] = str(cost)
            if research > 0 and research != was_research and str(research) != ours["research_cost"]:
                change["research_cost"] = str(research)
            was, now = self.slot_place(i), self.slot_place(j)
            if was and now:
                if was[0] != now[0] and ours["realm"] == was[0]:
                    change["realm"] = now[0]
                if was[1] != now[1] and ours["rarity"] == was[1]:
                    change["rarity"] = now[1]
            if change:
                changes.append((ours["id"].strip('"'), change, ""))

        added, self.new_spell_art = [], []
        for j, (name, source, extra) in NEW_SPELLS.items():
            ident = slug(name)
            row = collections.OrderedDict(self.spells[source])
            row.pop("num")
            cost, research = struct.unpack_from("<hH", new[j], 26)
            realm, rarity = self.slot_place(j)
            row.update(extra)
            row.update(id=ron_str(ident), help="None", realm=realm, rarity=rarity,
                       cost=str(cost), research_cost=str(research))
            added.append("        (" + ", ".join(f"{k}: {v}" for k, v in row.items()) + "),")
            self.names["spell"][ron_str(ident)] = ron_str(name)
            self.spell_ref[self.spell_key(name)] = ron_str(ident)
            self.new_spell_art.append((ident, self.spells[source]["id"].strip('"')))
        known = set(self.spell_ref) | {self.spell_key(name) for name, _, _ in NEW_SPELLS.values()}
        self.missing_new = [cstr(new[j][:19]).strip() for j in range(1, 215)
                            if self.spell_key(cstr(new[j][:19]).strip()) not in known]
        text = patch(changes, header="// Spells: the original's with Caster of Magic's costs and changes; then its own.")
        return text[:text.rindex(")")] + "    add: [\n" + "\n".join(added) + "\n    ],\n)\n"

    def spell_art(self):
        art = dict(re.findall(r'^ *"(\w+)": (\[.*\]),$', (CLIENT / "spell_art.ron").read_text(), re.M))
        out = ["// A new spell shows the pictures of the spell it is built from.", "(", "    spells: {"]
        out += [f'        "{ident}": {art[source]},' for ident, source in self.new_spell_art if source in art]
        return "\n".join(out + ["    },", ")"]) + "\n"

    # ------------------------------------------------------ retorts, wizards

    def retorts_patch(self):
        ours = rows("retorts.ron")
        changes, added = [], []
        for num, (cost, effects) in RETORTS.items():
            change = collections.OrderedDict(cost=str(cost), requires="[]")
            if effects is not None:
                change["effects"] = "[" + ", ".join(effects) + "]"
            changes.append((ours[num]["id"].strip('"'), change, ""))
        for ident, name, source, cost, effects in NEW_RETORTS:
            row = collections.OrderedDict(ours[source])
            row.pop("num")
            row.update(id=ron_str(ident), help="None", cost=str(cost), requires="[]",
                       effects="[" + ", ".join(effects) + "]")
            added.append("        (" + ", ".join(f"{k}: {v}" for k, v in row.items()) + "),")
            self.names["retort"][ron_str(ident)] = f"(text: {ron_str(name)}, an: {str(name[0] in 'AEIOU').lower()})"
        text = patch(changes, header="// Retorts: Caster of Magic's pick costs, without book requirements; then its own.")
        return text[:text.rindex(")")] + "    add: [\n" + "\n".join(added) + "\n    ],\n)\n"

    def wizards_patch(self):
        retorts = rows("retorts.ron")
        by_id = {f["id"].strip('"'): n for n, f in retorts.items()}

        def rebalanced(books_text, retorts_text):
            """Move books of the main realm to keep the pick total under the new retort costs."""
            books = [[realm, int(n)] for realm, n in re.findall(r"\((\w+), (\d+)\)", books_text)]
            have = [x.strip().strip('"') for x in retorts_text.strip("[]").split(",") if x.strip()]
            have = [int(x) if x.isdigit() else by_id[x] for x in have]
            spent = sum(n for _, n in books) + sum(int(retorts[r]["cost"]) for r in have)
            costs = [RETORTS[r][0] if r in RETORTS else int(retorts[r]["cost"]) for r in have]
            now = sum(n for _, n in books) + sum(costs)
            main = max(books, key=lambda b: b[1])
            extra = spent - now
            for book in [main] + books:
                step = max(1 - book[1], min(extra, 11 - book[1]))
                book[1] += step
                extra -= step
            return "[" + ", ".join(f"({r}, {n})" for r, n in books) + "]", retorts_text

        changes = []
        for _, ours in rows("wizards.ron").items():
            change = collections.OrderedDict()
            books, left = rebalanced(ours["books"], ours.get("retorts", "[]"))
            if books != ours["books"] or left != ours.get("retorts", "[]"):
                change["books"], change["retorts"] = books, left
            if "without_heroes" in ours:
                inner = fields(ours["without_heroes"][len("Some("):-1])
                b, r = rebalanced(inner["books"], inner["retorts"])
                change["without_heroes"] = f"Some((books: {b}, retorts: {r}))"
            if change:
                changes.append((ours["id"].strip('"'), change, ""))
        return patch(changes, header="// Premade wizards: books moved so that the pick totals stay under the new retort costs.")

    # ---------------------------------------------------------------- heroes

    def heroes_patch(self):
        changes, self.missing_spells = [], []
        for unit, ours in rows("heroes.ron", key="unit").items():
            picks, names = HEROES[unit]
            spells = []
            for name in names:
                if self.spell_key(name) in self.spell_ref:
                    spells.append(self.spell_ref[self.spell_key(name)])
                else:
                    self.missing_spells.append(f"{self.new.unit_name(unit)}: {name}")
            change = collections.OrderedDict(picks=str(picks), spells="[" + ", ".join(spells) + "]")
            female = self.ability_num["female"]
            have = [int(x) for x in ours["abilities"].strip("[]").split(",") if x.strip()]
            wanted = [self.ability_num[("super_" if a.endswith("*") else "") + a.rstrip("*")]
                      for a in HERO_ABILITIES.get(unit, "").split()]
            change["abilities"] = str(wanted + [female] * (female in have))
            # The game's mana is (skill + 1) * (level + 1) * 2.5: take the skill that fits at level 5.
            first, per = HERO_MANA.get(unit, (0, 0))
            change["casting_skill"] = str(max(1, round((first + 4 * per) / 12.5) - 1) if first else 0)
            body = ", ".join(f"{k}: {v}" for k, v in change.items())
            changes.append(f"        (unit: {unit}, {body}),")
        return "// Heroes: abilities, casting skill, random ability picks and innate spells.\n(\n    change: [\n" + "\n".join(changes) + "\n    ],\n)\n"

    # ----------------------------------------------------------------- items

    def item_powers_patch(self):
        new = self.new.table("ITEMPOW")
        changes, self.renamed_powers = [], []
        old = self.old.table("ITEMPOW")
        for num, ours in rows("item_powers.ron").items():
            cost = struct.unpack_from("<H", new[num], 20)[0]
            if cstr(old[num][:18]) != cstr(new[num][:18]):
                self.renamed_powers.append(f"{cstr(old[num][:18]).strip()} -> {cstr(new[num][:18]).strip()}")
            if str(cost) != ours["cost"]:
                changes.append((ours["id"].strip('"'), {"cost": str(cost)}, ""))
        return patch(changes, header="// Item powers: costs from ITEMPOW.LBX.")

    def items_patch(self):
        """A premade item of the same name takes Caster of Magic's values; the others are added."""
        powers_of, records = {}, self.new.table("ITEMPOW")
        for num in rows("item_powers.ron"):
            mask = struct.unpack_from("<I", records[num], 26)[0]
            if mask:
                powers_of.setdefault(mask, num)
        ours, old = rows("items.ron"), self.old.table("ITEMDATA")
        kinds, by_name = {}, {}
        for num, row in ours.items():
            kinds.setdefault(old[num][0x21], (row["slot"], row["kind"]))
            by_name.setdefault(cstr(old[num][:30]).strip().lower(), num)
        ids = {row["id"].strip('"') for row in ours.values()}
        spells = self.new.table("SPELLDAT")
        changes, added, self.item_icons = [], [], []
        self.unknown_powers, self.lost_charges = collections.Counter(), 0
        for r in self.new.table("ITEMDATA"):
            name = cstr(r[:30]).strip()
            slot, kind = kinds[r[0x21]]
            cost = struct.unpack_from("<h", r, 0x22)[0]
            attack, to_hit, defense, moves, resist, skill, save = struct.unpack_from("<7b", r, 0x24)
            spell, charges = r[0x2B], struct.unpack_from("<h", r, 0x2C)[0]
            mask = struct.unpack_from("<I", r, 0x2E)[0]
            effects = [mod(s, v) for s, v in [("Melee", attack), ("ToHit", to_hit), ("Defense", defense),
                                              ("Moves", moves), ("Resistance", resist)] if v]
            powers = []
            for bit in range(32):
                if mask >> bit & 1:
                    if 1 << bit in powers_of:
                        powers.append(powers_of[1 << bit])
                    else:
                        self.unknown_powers[bit] += 1
            charge = None
            if charges > 0 and spell:
                ref = self.spell_ref.get(self.spell_key(cstr(spells[spell][:19]).strip()))
                if ref:
                    charge = f"Some(({ref}, {charges}))"
                else:
                    self.lost_charges += 1
            f = collections.OrderedDict(slot=slot, kind=kind, cost=str(cost),
                                        effects="[" + ", ".join(effects) + "]", spell_skill=str(skill),
                                        spell_save=str(save), powers=str(powers), charges=charge or "None",
                                        flag=str(bool(r[55])).lower())
            num = by_name.pop(name.lower(), None)
            # The client holds a picture to the range of its type.
            first, last = ICON_RANGES[kind]
            icon = r[30] if first <= r[30] <= last else first
            if num is not None:
                if ours[num]["kind"] != kind:
                    self.item_icons.append(f"        (id: {ours[num]['id']}, icon: {icon}),")
                changes.append((ours[num]["id"].strip('"'), f, ""))
                continue
            ident, n = slug(name), 1
            while ident in ids:
                n += 1
                ident = f"{slug(name)}_{n}"
            ids.add(ident)
            body = ", ".join(f"{k}: {v}" for k, v in f.items())
            added.append(f"        (id: {ron_str(ident)}, {body}),")
            self.names["item"][ron_str(ident)] = ron_str(name)
            self.item_icons.append(f"        (id: {ron_str(ident)}, icon: {icon}),")
        text = patch(changes, header="// Premade items (ITEMDATA.LBX): values for the ones the original has, then the new ones.")
        return text[:text.rindex(")")] + "    add: [\n" + "\n".join(added) + "\n    ],\n)\n"

    # ------------------------------------------------- levels, rules, client

    def level_paths_patch(self):
        def level(gains):
            return "[" + ", ".join(mod(s, v) for s, v in gains) + "]"

        hero = []
        for n, xp in enumerate(HERO_XP, start=1):
            gains = [] if n == 1 else [("Melee", 1), ("MaxHp", 1)]
            if n > 1 and n % 2 == 0:
                gains += [("Ranged", 1), ("Resistance", 1)]
            if n in (4, 8):
                gains.append(("Defense", 1))
            if n in (5, 9):
                gains.append(("ToHit", 1))
            hero.append(f"(xp: {xp}, effects: {level(gains)})")
        standard = [[], [("Melee", 1), ("Ranged", 1), ("Resistance", 1)],
                    [("Melee", 1), ("Ranged", 1), ("Defense", 1)],
                    [("Defense", 1), ("Resistance", 1), ("MaxHp", 1)]]
        bonus = [[("Melee", 1), ("Ranged", 1), ("Defense", 1)], [("MaxHp", 1), ("ToHit", 1)]]
        changes = [
            ("hero_xp", {"levels": "[" + ", ".join(hero) + "]"}, ""),
            ("standard_xp", {
                "levels": "[" + ", ".join(f"(xp: {x}, effects: {level(g)})" for x, g in zip(STANDARD_XP, standard)) + "]",
                "bonus": "[" + ", ".join(f"(effects: {level(g)})" for g in bonus) + "]"}, ""),
        ]
        return patch(changes, header="// Experience thresholds and the gain of each level.")

    def unit_art(self):
        out = ["// Pictures of the new units, at numbers the original does not use (`build_com_mod.py --art`).", "["]
        out += [f'    (id: "{ident}", art: Some(("units2", {NEW_PICTURE + k})), portrait: None),'
                for k, (ident, _, _) in enumerate(NEW_UNITS.values())]
        return "\n".join(out + ["]"]) + "\n"

    def icon_art(self):
        return "\n".join(["// The pictures of the new premade items, and of the ones that changed type (entries of ITEMS.LBX).", "(", "    items: [",
                          *self.item_icons, "    ],", "    battle_info: {},", ")"]) + "\n"

    def name_file(self, kind):
        lines = [f"    {num}: {value}," for num, value in self.names[kind].items()]
        return "{\n" + "\n".join(lines) + "\n}\n"

    def files(self):
        # Spells first: heroes and items name them.
        out = {
            "content/spells.ron": self.spells_patch(),
            "content/units.ron": self.units_patch(),
            "content/races.ron": self.races_patch(),
            "content/buildings.ron": self.buildings_patch(),
            "content/retorts.ron": self.retorts_patch(),
            "content/wizards.ron": self.wizards_patch(),
            "content/heroes.ron": self.heroes_patch(),
            "content/item_powers.ron": self.item_powers_patch(),
            "content/items.ron": self.items_patch(),
            "content/level_paths.ron": self.level_paths_patch(),
            "client/spell_art.ron": self.spell_art(),
            "client/icon_art.ron": self.icon_art(),
            "client/unit_art.ron": self.unit_art(),
        }
        for kind in ("unit", "building", "spell", "retort", "item"):
            out[f"text/en/name/{kind}.ron"] = self.name_file(kind)
        return out


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    ap.add_argument("--game", type=Path, default=REPO / "reference/mom-classic",
                    help="the folder that holds the two games' folders")
    ap.add_argument("--out", type=Path, default=REPO / "mods/caster_of_magic")
    ap.add_argument("--art", action="store_true",
                    help="also write the new units' and buildings' pictures into the mod's assets/ (not committed; runs f4x-extract)")
    args = ap.parse_args()
    builder = Builder(args.game)
    for name, text in builder.files().items():
        path = args.out / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)
    print(f"wrote the mod to {args.out}")
    if args.art:
        print(f"copied {copy_art(builder, args.game, args.out)} pictures to {args.out / 'assets'}")
    print(f"new spells the engine cannot say ({len(builder.missing_new)}): {', '.join(builder.missing_new)}")
    print("item charges of a spell that is not there:", builder.lost_charges)
    print("hero spells not there:", builder.missing_spells)
    print("hero abilities no rule can say:", ", ".join(HERO_UNSAID))
    print("item powers renamed:", builder.renamed_powers)
    print("item power bits without a power:", dict(builder.unknown_powers))
    return 0


if __name__ == "__main__":
    sys.exit(main())
