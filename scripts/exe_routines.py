#!/usr/bin/env python3
"""Compare the overlay routines of the original game's WIZARDS.EXE with the Caster of Magic DLC's.

Both programs hold the game in overlays (FBOV). A routine starts at an entry of its overlay's
stub, or at a `push bp; mov bp, sp` prologue. The DLC patched routines by padding them with NOPs
and jumping to helpers in the spare space after the routine, so a disassembly follows jumps and
reads past the routine's end (`--reach`).

Subcommands:
  list   the routines whose bytes differ, with how many bytes changed
  dis    the 16-bit disassembly of one routine, by recursive descent from its start
  diff   the two disassemblies of one routine, addresses stripped, as a unified diff
  units  the unit table of the program's data segment (`--exe`), or `--diff` for the units the two
         programs do not share, by name and race

The names of ReMoM (`~/projects/ReMoM`, `// WZD o133p02` above a function) are printed beside the
entry numbers. They are one slot off in several overlays: tell a routine by its content.
Needs capstone (the project `.venv`, `requirements.txt`). Task 1101, 1108, 1109;
method in `docs/archive/caster_of_magic_gaps.md`, "Spell routines".
"""

import argparse
import difflib
import re
import struct
import sys
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
GAME_DIRS = {
    "orig": ROOT / "reference/mom-classic/Master of Magic Official Release",
    "dlc": ROOT / "reference/mom-classic/Master of Magic Caster of Magic DLC",
    "cp": ROOT / "reference/mom-classic/Master of Magic Community Patch",
}
PROGRAMS = ("WIZARDS.EXE", "MAGIC.EXE")


def program(tag: str, name: str) -> Path:
    """The file `name` (`WIZARDS.EXE`, `MAGIC.EXE`) of the game `tag`."""
    return GAME_DIRS[tag] / name

REMOM_DIR = Path.home() / "projects/ReMoM"
PROLOGUE = b"\x55\x8b\xec"
DEFAULT_REACH_BYTES = 0x1800
# The unit table (`struct s_UNIT_TYPE` of ReMoM, UNITTYPE.h) is static data of WIZARDS.EXE, at the
# same file offset in both programs; a record's name pointer is an offset from the name base.
UNIT_TABLE_OFFSET = 169532
UNIT_NAME_BASE = 169120
UNIT_RECORD_BYTES = 36
UNIT_RECORD_COUNT = 198


@dataclass
class Overlay:
    """One overlay of a program: its bytes and the entry offsets of its stub."""

    code: bytes
    entries: list[int]


def load_overlays(path: Path) -> dict[int, Overlay]:
    """The overlays of the FBOV block of the program at `path`, by number."""
    data = path.read_bytes()
    header_bytes = struct.unpack_from("<H", data, 8)[0] * 16
    fbov = data.find(b"FBOV")
    if fbov < 0:
        raise SystemExit(f"no overlay block (FBOV) in {path}")
    _, info, count = struct.unpack_from("<III", data, fbov + 4)
    overlays = {}
    for number in range(count):
        segment = struct.unpack_from("<4H", data, info + 8 * number)[0]
        at = header_bytes + segment * 16
        if data[at : at + 2] != b"\xcd\x3f":
            continue
        offset, size, _, entry_count = struct.unpack_from("<IHHH", data, at + 4)
        entries = [
            struct.unpack_from("<H", data, at + 32 + 5 * k + 2)[0] for k in range(entry_count)
        ]
        start = fbov + 16 + offset
        overlays[number] = Overlay(data[start : start + size], entries)
    return overlays


def routine_starts(overlay: Overlay) -> list[int]:
    """The offsets where a routine of the (original) overlay starts, sorted."""
    code = overlay.code
    prologues = [j for j in range(len(code) - 3) if code[j : j + 3] == PROLOGUE]
    return sorted(set([0] + overlay.entries + prologues))


def remom_names() -> dict[tuple[int, int], str]:
    """ReMoM's function names by (overlay, entry): the line after a `// WZD o133p02` comment."""
    names = {}
    if not REMOM_DIR.is_dir():
        return names
    marker = re.compile(r"//\s*WZD o(\d+)p(\d+)")
    function = re.compile(r"^\w[\w\s\*]*?\b(\w+)\s*\(")
    for path in REMOM_DIR.rglob("*.c"):
        pending = None
        for line in path.read_text(errors="replace").splitlines():
            found = marker.search(line)
            if found:
                pending = (int(found.group(1)), int(found.group(2)))
                continue
            if pending and (match := function.match(line)):
                names[pending] = match.group(1)
                pending = None
    return names


@dataclass
class Routine:
    overlay: int
    entry: int | None
    start: int
    size: int
    changed: int


def changed_routines(
    orig: dict[int, Overlay], dlc: dict[int, Overlay]
) -> list[Routine]:
    """Every routine of the original whose bytes differ in the DLC, in overlay order."""
    found = []
    for number in sorted(orig):
        if number not in dlc:
            continue
        a, b = orig[number], dlc[number]
        entry_of = {off: k + 1 for k, off in enumerate(a.entries)}
        starts = routine_starts(a)
        for k, start in enumerate(starts):
            end = starts[k + 1] if k + 1 < len(starts) else len(a.code)
            old, new = a.code[start:end], b.code[start : min(end, len(b.code))]
            changed = sum(x != y for x, y in zip(old, new)) + abs(len(old) - len(new))
            if changed:
                found.append(Routine(number, entry_of.get(start), start, end - start, changed))
    return found


def find_routine(
    orig: dict[int, Overlay], overlay: int, entry: int | None, offset: int | None
) -> Routine:
    """The routine named by an entry number or an offset in its overlay."""
    if overlay not in orig:
        raise SystemExit(f"no overlay {overlay}; the program has {sorted(orig)}")
    a = orig[overlay]
    starts = routine_starts(a)
    if entry is not None:
        if not 1 <= entry <= len(a.entries):
            raise SystemExit(f"overlay {overlay} has entries 1 to {len(a.entries)}, not {entry}")
        offset = a.entries[entry - 1]
    if offset not in starts:
        raise SystemExit(f"no routine starts at offset {offset} of overlay {overlay}")
    end = starts[starts.index(offset) + 1] if offset != starts[-1] else len(a.code)
    return Routine(overlay, entry, offset, end - offset, 0)


def disassemble(overlay: Overlay, routine: Routine, reach_bytes: int) -> list[tuple[int, str]]:
    """The instructions reachable from the routine's start, as (address, text) by address.

    Addresses (and jump targets) are relative to the routine's start; a jump may go before it (the DLC puts helper
    code anywhere in the overlay), so those addresses are negative. A jump further than
    `reach_bytes` beyond the routine's end is not followed.
    """
    from capstone import CS_ARCH_X86, CS_MODE_16, Cs

    disassembler = Cs(CS_ARCH_X86, CS_MODE_16)
    code = overlay.code
    base = routine.start
    limit = base + routine.size + reach_bytes
    seen = {}
    todo = [base]
    while todo:
        at = todo.pop()
        while at not in seen and 0 <= at < min(len(code), limit):
            instruction = next(disassembler.disasm(code[at : at + 8], at, 1), None)
            if instruction is None:
                break
            seen[at] = instruction
            mnemonic, operand = instruction.mnemonic, instruction.op_str
            if mnemonic == "jmp" and operand.startswith("0x"):
                at = int(operand, 16) & 0xFFFF
                continue
            if mnemonic.startswith("j") and operand.startswith("0x"):
                todo.append(int(operand, 16) & 0xFFFF)
            if mnemonic in ("ret", "retf"):
                break
            at += instruction.size

    def text(i) -> str:
        operand = i.op_str
        if i.mnemonic.startswith("j") and operand.startswith("0x"):
            operand = hex((int(operand, 16) & 0xFFFF) - base).replace("0x-", "-0x")
        return f"{i.mnemonic} {operand}".strip()

    return [(at - base, text(i)) for at, i in sorted(seen.items())]


def plain(lines: list[tuple[int, str]]) -> list[str]:
    """The instruction texts with no address and no `nop`, so two programs can be compared."""
    return [text for _, text in lines if text != "nop"]


def label(routine: Routine, names: dict[tuple[int, int], str]) -> str:
    entry = routine.entry
    name = names.get((routine.overlay, entry), "?") if entry else "?"
    return f"o{routine.overlay}" + (f"p{entry:02}" if entry else "p--") + f" {name}"


@dataclass
class UnitRecord:
    """One record of the unit table: what tells a unit apart, what it costs and its stats.

    `ranged_type` is 100 and up for a thrown weapon (100), a breath (101, 102) or a gaze (103 to 105), whose
    strength is then `ranged`; `moves` counts halves of a square."""

    index: int
    name: str
    race: int
    building_1: int
    building_2: int
    cost: int
    melee: int
    figures: int
    ranged: int
    ranged_type: int
    ammo: int
    to_hit: int
    defense: int
    resistance: int
    moves: int
    hit_points: int
    sight: int
    special: int


def load_units(path: Path) -> list[UnitRecord]:
    """The unit table of the program at `path`."""
    data = path.read_bytes()
    units = []
    for index in range(UNIT_RECORD_COUNT):
        at = UNIT_TABLE_OFFSET + index * UNIT_RECORD_BYTES
        record = data[at : at + UNIT_RECORD_BYTES]
        name_at = UNIT_NAME_BASE + struct.unpack_from("<H", record, 0)[0]
        name = data[name_at : name_at + 30].split(b"\0")[0].decode("latin1")
        units.append(
            UnitRecord(
                index,
                name,
                record[0x0D],
                record[0x0E],
                record[0x0F],
                struct.unpack_from("<h", record, 0x0A)[0],
                record[2],
                record[0x15],
                *struct.unpack_from("<7b", record, 0x03),
                record[0x12],
                record[0x13],
                struct.unpack_from("<b", record, 0x17)[0],
            )
        )
    return units


def command_units(args: argparse.Namespace) -> None:
    if not args.diff:
        for unit in load_units(program(args.exe, "WIZARDS.EXE")):
            print(
                f"{unit.index:3} {unit.name:20} race {unit.race:2} cost {unit.cost:5} "
                f"melee {unit.melee:3} figures {unit.figures:2} "
                f"buildings {unit.building_1}/{unit.building_2}"
            )
        return
    shared = {}
    for tag in ("orig", "dlc"):
        shared[tag] = {(u.name, u.race) for u in load_units(program(tag, "WIZARDS.EXE"))}
    for tag, other in (("orig", "dlc"), ("dlc", "orig")):
        print(f"only in {tag}:")
        for name, race in sorted(shared[tag] - shared[other], key=lambda x: (x[1], x[0])):
            print(f"  race {race:2} {name}")


def command_list(args: argparse.Namespace) -> None:
    orig, dlc = (load_overlays(program(t, args.prog)) for t in ("orig", args.other))
    names = remom_names()
    for routine in changed_routines(orig, dlc):
        if args.overlay is not None and routine.overlay != args.overlay:
            continue
        print(
            f"{label(routine, names):48} offset {routine.start:6} "
            f"size {routine.size:5} changed {routine.changed:5}"
        )


def command_dis(args: argparse.Namespace) -> None:
    overlays = load_overlays(program(args.exe, args.prog))
    routine = find_routine(overlays, args.overlay, args.entry, args.offset)
    for at, text in disassemble(overlays[args.overlay], routine, args.reach):
        print(text if args.plain else f"{at:x}: {text}")


def command_diff(args: argparse.Namespace) -> None:
    orig, dlc = (load_overlays(program(t, args.prog)) for t in ("orig", args.other))
    routine = find_routine(orig, args.overlay, args.entry, args.offset)
    old = plain(disassemble(orig[args.overlay], routine, args.reach))
    new = plain(disassemble(dlc[args.overlay], routine, args.reach))
    for line in difflib.unified_diff(old, new, "original", args.other, lineterm="", n=args.context):
        print(line)


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    sub = parser.add_subparsers(dest="command", required=True)

    def other_program_arguments(p: argparse.ArgumentParser) -> None:
        p.add_argument("--prog", choices=PROGRAMS, default="WIZARDS.EXE", help="the program")
        p.add_argument(
            "--other",
            choices=[t for t in sorted(GAME_DIRS) if t != "orig"],
            default="dlc",
            help="the game compared with the Official Release (dlc: Caster of Magic, cp: Community Patch)",
        )

    listing = sub.add_parser("list", help="the routines that differ between the programs")
    listing.add_argument("--overlay", type=int, help="only this overlay")
    other_program_arguments(listing)
    listing.set_defaults(run=command_list)

    def routine_arguments(p: argparse.ArgumentParser) -> None:
        other_program_arguments(p)
        p.add_argument("overlay", type=int, help="overlay number")
        which = p.add_mutually_exclusive_group(required=True)
        which.add_argument("--entry", type=int, help="entry number in the overlay's stub (from 1)")
        which.add_argument("--offset", type=int, help="offset of the routine in the overlay")
        p.add_argument(
            "--reach",
            type=lambda text: int(text, 0),
            default=DEFAULT_REACH_BYTES,
            help="bytes read after the routine's end, for the helpers the DLC put there",
        )

    disassembly = sub.add_parser("dis", help="disassemble one routine")
    routine_arguments(disassembly)
    disassembly.add_argument("--exe", choices=sorted(GAME_DIRS), default="dlc")
    disassembly.add_argument("--plain", action="store_true", help="no addresses")
    disassembly.set_defaults(run=command_dis)

    difference = sub.add_parser("diff", help="the original's and the DLC's routine, compared")
    routine_arguments(difference)
    difference.add_argument("--context", type=int, default=3, help="lines of context")
    difference.set_defaults(run=command_diff)

    table = sub.add_parser("units", help="the unit table of the program's data segment")
    table.add_argument("--exe", choices=sorted(GAME_DIRS), default="dlc")
    table.add_argument("--diff", action="store_true", help="the units only one program has")
    table.set_defaults(run=command_units)
    return parser.parse_args(argv)


def main(argv: list[str]) -> None:
    args = parse_args(argv)
    args.run(args)


if __name__ == "__main__":
    main(sys.argv[1:])
