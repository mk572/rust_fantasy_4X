#!/usr/bin/env python3
"""Summarise `f4x-tools soak` logs: results, the full counters, and how races and realms do.

Each log is one soak run (one player count and rule setting). The report has, for every log, the
games and their results and the sum of every counter over all wizards. Over all logs it has the
wizards grouped by starting plane, race, realm, retort, personality, objective and number of wizards,
with how many won, how many wins chance would give them, how many were still alive at the end and what
they averaged; the units trained and standing; the summons; and the spells cast on the map and in
battle. Needs the `profile`, `stats`, `made` and `units` lines the soak prints.

    scripts/soak_report.py soak-out/a-p2.log soak-out/a-p3.log > report.md
    scripts/soak_report.py -h
"""

from __future__ import annotations

import argparse
import re
import sys
from collections import defaultdict
from dataclasses import dataclass, field
from pathlib import Path

RESULT = re.compile(
    r"^seed (?P<seed>\d+): (?:won by player (?P<winner>\d+) \((?P<how>[^)]+)\) on turn (?P<turn>\d+)"
    r"|no winner after (?P<limit>\d+) turns); (?P<body>.*)$"
)
WIZARD = re.compile(
    r"p(?P<id>\d+)\[(?P<objective>[^/\]]+)/(?P<temper>[^\]]+)\] "
    r"(?P<cities>\d+)c\((?P<outposts>\d+)o\)/(?P<units>\d+)u/(?P<gold>-?\d+)g(?P<defeated> \(defeated\))?"
)
PROFILE = re.compile(
    r"^seed (?P<seed>\d+): profile p(?P<id>\d+): race (?P<race>\S+); started on (?P<plane>\S+); "
    r"personality (?P<personality>\S+); objective (?P<objective>\S+); books \[(?P<books>[^\]]*)\]; "
    r"retorts \[(?P<retorts>[^\]]*)\]"
)
DEFEATS = re.compile(r"^seed (?P<seed>\d+): defeats: (?P<body>.*)$")
FAR = re.compile(r"^seed (?P<seed>\d+): far captures: (?P<body>.*)$")
DEFEAT = re.compile(r"p(?P<loser>\d+) by (?P<killer>.+?) \(turn (?P<turn>\d+)\)")
MADE = re.compile(r"^seed (?P<seed>\d+): made p(?P<id>\d+): (?P<what>[a-z ]+): (?P<body>.*)$")
STANDING = re.compile(r"^seed (?P<seed>\d+): units p(?P<id>\d+): [^\[]*\[(?P<body>[^\]]*)\]")
STATS = re.compile(r"^seed (?P<seed>\d+): stats p(?P<id>\d+): (?P<body>.*)$")

# The counters averaged in the race, realm and retort tables.
AVERAGED = [
    "cities captured",
    "cities lost",
    "battles won",
    "battles lost",
    "units built",
    "spells cast",
    "heroes joined",
    "mercenaries hired",
    "items made",
    "production rushed",
    "wizards eliminated",
]


@dataclass
class Wizard:
    """One wizard of one game, from the result, profile and stats lines."""

    game: tuple[str, int]
    slot: int
    race: str = "?"
    plane: str = "?"
    personality: str = "?"
    objective: str = "?"
    realm: str = "?"
    books: dict[str, int] = field(default_factory=dict)
    # Of the game it played in: the number of wizards, and whether anyone won.
    rivals: int = 0
    decided: bool = False
    # By what the `made` lines count (`trained`, `map casts`, ...) and `standing`: numbers by name.
    made: dict[str, dict[str, int]] = field(default_factory=dict)
    retorts: list[str] = field(default_factory=list)
    cities: int = 0
    units: int = 0
    gold: int = 0
    defeated: bool = False
    won: bool = False
    stats: dict[str, int] = field(default_factory=dict)


@dataclass
class Game:
    """The result of one game."""

    log: str
    seed: int
    winner: int | None
    how: str
    turn: int
    # Who defeated each fallen wizard: (loser, killer text such as "p1", "neutral gnoll", "nobody").
    defeats: list[tuple[int, str]] = field(default_factory=list)
    # Cities taken on the plane the taker did not start on, as the soak prints them (`none` if none).
    far: str = "none"


def counts(body: str) -> dict[str, int]:
    """`name 3, other 1` as numbers by name."""
    found = (part.strip().rsplit(" ", 1) for part in body.split(",") if part.strip())
    return {name: int(number) for name, number in found}


def strongest_realm(books: dict[str, int]) -> str:
    """The realm with the most books; two realms with the same count are written `a/b`."""
    if not books:
        return "none"
    top = max(books.values())
    return "/".join(sorted(name for name, n in books.items() if n == top))


def parse(path: Path) -> tuple[list[Game], list[Wizard]]:
    """Read one soak log."""
    games: list[Game] = []
    wizards: dict[tuple[int, int], Wizard] = {}
    log = path.name
    for line in path.read_text().splitlines():
        if m := RESULT.match(line):
            seed = int(m["seed"])
            winner = int(m["winner"]) if m["winner"] else None
            games.append(
                Game(log, seed, winner, m["how"] or "no winner", int(m["turn"] or m["limit"]))
            )
            for w in WIZARD.finditer(m["body"]):
                wizard = wizards.setdefault((seed, int(w["id"])), Wizard((log, seed), int(w["id"])))
                wizard.cities = int(w["cities"])
                wizard.units = int(w["units"])
                wizard.gold = int(w["gold"])
                wizard.defeated = bool(w["defeated"])
                wizard.won = winner == wizard.slot
        elif m := PROFILE.match(line):
            wizard = wizards.setdefault((int(m["seed"]), int(m["id"])), Wizard((log, int(m["seed"])), int(m["id"])))
            wizard.race = m["race"]
            wizard.plane = m["plane"]
            wizard.personality = m["personality"]
            wizard.objective = m["objective"]
            wizard.books = counts(m["books"])
            wizard.realm = strongest_realm(wizard.books)
            wizard.retorts = [r.strip() for r in m["retorts"].split(",") if r.strip()]
        elif m := DEFEATS.match(line):
            for game in games:
                if game.seed == int(m["seed"]) and game.log == log:
                    game.defeats = [(int(d["loser"]), d["killer"]) for d in DEFEAT.finditer(m["body"])]
        elif m := FAR.match(line):
            for game in games:
                if game.seed == int(m["seed"]) and game.log == log:
                    game.far = m["body"]
        elif m := STATS.match(line):
            wizard = wizards.setdefault((int(m["seed"]), int(m["id"])), Wizard((log, int(m["seed"])), int(m["id"])))
            for item in m["body"].split("; "):
                label, _, value = item.rpartition(" = ")
                wizard.stats[label] = int(value)
        elif m := MADE.match(line):
            wizards[(int(m["seed"]), int(m["id"]))].made[m["what"]] = counts(m["body"])
        elif m := STANDING.match(line):
            wizards[(int(m["seed"]), int(m["id"]))].made["standing"] = counts(m["body"])
    decided = {g.seed for g in games if g.winner is not None}
    for w in wizards.values():
        w.rivals = sum(seed == w.game[1] for seed, _ in wizards)
        w.decided = w.game[1] in decided
    return games, list(wizards.values())


def summary(log: str, games: list[Game]) -> str:
    """The results of one log as a table."""
    won = [g for g in games if g.winner is not None]
    by_how: dict[str, int] = defaultdict(int)
    for g in won:
        by_how[g.how] += 1
    kinds = ", ".join(f"{n} by {how}" for how, n in sorted(by_how.items())) or "none"
    lines = [
        f"### {log}",
        "",
        f"{len(won)} of {len(games)} games ended with a winner ({kinds}).",
        "",
        defeat_summary(games),
        "",
        "| Seed | Result | Turn | Wizards defeated, and by whom | Cities taken on the other plane |",
        "|---|---|---|---|---|",
    ]
    for g in sorted(games, key=lambda g: g.seed):
        result = f"p{g.winner} {g.how}" if g.winner is not None else "**no winner**"
        who = ", ".join(f"p{loser} by {killer}" for loser, killer in g.defeats) or "none"
        lines.append(f"| {g.seed} | {result} | {g.turn} | {who} | {g.far} |")
    return "\n".join(lines)


def killer_kind(killer: str) -> str:
    """A wizard (`p1`), independent cities (`neutral gnoll`), the monsters, or nobody."""
    if re.fullmatch(r"p\d+", killer):
        return "a rival wizard"
    return {"monsters": "monsters", "nobody": "nobody"}.get(killer, "independent cities")


def defeat_summary(games: list[Game]) -> str:
    """How the wizards that fell were defeated, and how the conquest wins were made."""
    kinds: dict[str, int] = defaultdict(int)
    for g in games:
        for _, killer in g.defeats:
            kinds[killer_kind(killer)] += 1
    total = sum(kinds.values())
    text = ", ".join(f"{n} by {kind}" for kind, n in sorted(kinds.items())) or "none"
    conquest = [g for g in games if g.winner is not None and g.how == "Conquest"]
    by_winner = sum(
        1 for g in conquest for _, killer in g.defeats if killer == f"p{g.winner}"
    )
    fallen = sum(len(g.defeats) for g in conquest)
    return (
        f"Wizards defeated: {total} ({text}). In the {len(conquest)} conquest wins the winner "
        f"itself took the last city of {by_winner} of the {fallen} wizards that fell."
    )


def totals(wizards: list[Wizard]) -> str:
    """Every counter summed over all wizards of a log, and the mean per wizard."""
    sums: dict[str, int] = defaultdict(int)
    for w in wizards:
        for label, n in w.stats.items():
            sums[label] += n
    lines = ["| Counter | Total | Per wizard |", "|---|---|---|"]
    count = max(len(wizards), 1)
    for label, n in sums.items():
        lines.append(f"| {label} | {n} | {n / count:.1f} |")
    return "\n".join(lines)


def by_chance(members: list[Wizard]) -> str:
    """The wins a group would have if every wizard of a decided game were as likely to win, +- two standard errors."""
    odds = [1 / w.rivals for w in members if w.decided]
    spread = 2 * sum(p * (1 - p) for p in odds) ** 0.5
    return f"{sum(odds):.1f} +-{spread:.1f}"


def made_table(title: str, wizards: list[Wizard], whats: list[str]) -> str:
    """Everything the wizards made of these kinds: how many, by how many wizards, and how many of those won."""
    names: dict[str, dict[str, int]] = defaultdict(lambda: defaultdict(int))
    makers: dict[str, list[Wizard]] = defaultdict(list)
    for w in wizards:
        for name in {name for what in whats for name in w.made.get(what, {})}:
            makers[name].append(w)
            for what in whats:
                names[name][what] += w.made.get(what, {}).get(name, 0)
    sums = {what: max(sum(n[what] for n in names.values()), 1) for what in whats}
    head = [h for what in whats for h in (what, "share")] + ["wizards", "of them won", "by chance"]
    lines = [f"| {title} | " + " | ".join(head) + " |", "|---|" + "---|" * len(head)]
    for name, n in sorted(names.items(), key=lambda kv: (-sum(kv[1].values()), kv[0])):
        cells = [c for what in whats for c in (str(n[what]), f"{100 * n[what] / sums[what]:.1f}%")]
        cells += [str(len(makers[name])), str(sum(w.won for w in makers[name])), by_chance(makers[name])]
        lines.append(f"| {name} | " + " | ".join(cells) + " |")
    return "\n".join(lines)


def casting_table(wizards: list[Wizard]) -> str:
    """Casts a wizard by strongest realm."""
    lines = [
        "| Realm | wizards | map casts | battle casts | summons | different spells cast | never cast a spell |",
        "|---|---|---|---|---|---|---|",
    ]
    groups: dict[str, list[Wizard]] = defaultdict(list)
    for w in wizards:
        for realm in ["all", *w.realm.split("/")]:
            groups[realm].append(w)
    for realm, members in sorted(groups.items()):
        n = len(members)
        per = [sum(sum(w.made.get(k, {}).values()) for w in members) / n for k in ("map casts", "battle casts", "summons")]
        spells = [set(w.made.get("map casts", {})) | set(w.made.get("battle casts", {})) for w in members]
        cells = [str(n), *(f"{x:.1f}" for x in per), f"{sum(map(len, spells)) / n:.1f}", str(sum(not s for s in spells))]
        lines.append(f"| {realm} | " + " | ".join(cells) + " |")
    return "\n".join(lines)


def table(title: str, wizards: list[Wizard], key) -> str:
    """Wizards grouped by `key` (a function giving one or more group names for a wizard)."""
    groups: dict[str, list[Wizard]] = defaultdict(list)
    for w in wizards:
        for name in key(w):
            groups[name].append(w)
    head = ["wizards", "won", "by chance", "alive", "cities", "units"] + AVERAGED
    lines = [
        f"| {title} | " + " | ".join(head) + " |",
        "|---|" + "---|" * len(head),
    ]
    for name, members in sorted(groups.items(), key=lambda kv: (-len(kv[1]), kv[0])):
        n = len(members)
        won = sum(w.won for w in members)
        alive = sum(not w.defeated for w in members)
        cells = [
            str(n),
            f"{won} ({100 * won / n:.0f}%)",
            by_chance(members),
            f"{100 * alive / n:.0f}%",
            f"{sum(w.cities for w in members) / n:.1f}",
            f"{sum(w.units for w in members) / n:.0f}",
        ]
        cells += [f"{sum(w.stats.get(c, 0) for w in members) / n:.1f}" for c in AVERAGED]
        lines.append(f"| {name} | " + " | ".join(cells) + " |")
    return "\n".join(lines)


def report(paths: list[Path]) -> str:
    """The whole report."""
    out = ["# Soak report", ""]
    every: list[Wizard] = []
    for path in paths:
        games, wizards = parse(path)
        every += wizards
        out += [summary(path.name, games), "", "Counters, all wizards:", "", totals(wizards), ""]
    groups = [
        ("Starting plane", "Plane", lambda w: [w.plane]),
        ("Races", "Race", lambda w: [w.race]),
        ("Realms (strongest realm; a tie counts in both)", "Realm", lambda w: w.realm.split("/")),
        ("Realms (any book of the realm)", "Realm", lambda w: list(w.books) or ["none"]),
        ("Number of realms", "Realms", lambda w: [str(len(w.books))]),
        ("Retorts", "Retort", lambda w: w.retorts or ["none"]),
        ("Personalities", "Personality", lambda w: [w.personality]),
        ("Objectives", "Objective", lambda w: [w.objective]),
        ("Number of wizards", "Wizards", lambda w: [str(w.rivals)]),
    ]
    out += [
        "# All logs",
        "",
        "`by chance` is the wins a group would have if every wizard of a game that somebody won were as likely to win as",
        "its rivals, with two standard errors: a number of wins outside it is a sign, one of many rows by luck too.",
        "",
    ]
    for heading, title, key in groups:
        out += [f"## {heading}", "", table(title, every, key), ""]
    makes = [
        ("Units trained, by type", "Type", ["trained types"]),
        ("Units trained, and units standing at the end (summoned and hired ones too)", "Unit", ["trained", "standing"]),
        ("Summoning spells cast (map and battle)", "Spell", ["summons"]),
        ("Spells cast by wizards", "Spell", ["map casts", "battle casts"]),
    ]
    out += ["## Spellcasting", "", casting_table(every), ""]
    for heading, title, whats in makes:
        out += [f"## {heading}", "", made_table(title, every, whats), ""]
    return "\n".join(out)


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    parser.add_argument("logs", nargs="+", type=Path, help="soak logs (one run each)")
    args = parser.parse_args(argv)
    for path in args.logs:
        if not path.is_file():
            print(f"soak_report: no such file: {path}", file=sys.stderr)
            return 2
    print(report(args.logs))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
