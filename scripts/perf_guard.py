#!/usr/bin/env python3
"""Late-game speed guard: time the soak from fixed late-game snapshots and fail when a game's
cost per turn goes over its limit (task 512).

    scripts/perf_guard.py                run the benchmarks and compare with the limits
    scripts/perf_guard.py --make-bench   (re)build the snapshots first (once, or after a rules change)
    scripts/perf_guard.py -h | --help

The benchmarks are snapshots at turn 400 of a game of 2 wizards (seed 27) and one of 5 (seed 25), kept in soak-out/bench/ (local, gitignored). The game is deterministic, so the same
code on the same snapshot always plays the same turns; only the clock varies. The window is turns
401 to 440. It runs through `cool_run.sh --timing`: it waits for a cool Mac, runs at normal priority (the plain
mode would put the process on the efficiency cores, about six times slower, which the limits do not
allow for) and warns when the Mac got hot during the run.

Exit status: 0 within the limits, 1 over a limit, 2 for a usage error or a missing snapshot.
"""
import argparse
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TOOL = ROOT / "target" / "release" / "f4x-tools"
COOL_RUN = [str(ROOT / "scripts" / "cool_run.sh"), "--timing"]
BENCH_DIR = ROOT / "soak-out" / "bench"
# The seed of each number of wizards: a game that still goes on at LAST_TURN.
SEEDS = {2: 27, 5: 25}
SNAPSHOT_TURN = 400
LAST_TURN = 440
EVERY = 20
# Limit in ms a turn (mean over the window), about 1.6 times what the code took on 13 November 2026
# (2 wizards 44 ms, 5 wizards 88 ms; before the speedups of task 512 it was 57 and 131). Lower a
# limit when a speedup lands; raise it only with a reason.
# 5 wizards: 140 to 160 on 27 November 2026, by the project owner. Since the AI gathers strike
# forces (task 837) the window plays a busier game (151 ms); over turns 401 to 520 the mean was
# the same as before.
# 5 December 2026 (task 902): the snapshots made anew for task 901 play a busier game with 2 wizards
# (163 ms a turn before 902, over its limit of 70); after 902 the code takes 77 and 88 ms, and the
# limits are about 1.6 times that again.
# 7 December 2026 (task 903): the snapshots were made anew after a content change and play a busier
# game with 5 wizards (166 ms before the first step of 903, 154 after); limit about 1.15 times that.
# 7 December 2026 (tasks 953 and 955, paths over what a player knows): the same snapshots take 128 and
# 173 ms a turn; limits about 1.13 times that.
# 25 December 2026: new snapshots (the old ones no longer loaded), after the speedup of that day:
# 146 and 150 ms a turn; limits about 1.15 times that.
# 26 December 2026: new snapshots after the AI's build order and a content change. The game of 5 wizards
# has 1488 units instead of 766 and takes 195 ms a turn instead of 121 to 150; the build order itself is
# 0.4% of the time. Its limit is about 1.15 times that.
LIMITS_MS = {2: 170, 5: 225}

LINE = re.compile(r"turn (\d+): (.*?) \(\d+ entities\) \[[0-9.]+s, (\d+) ms a turn\]")
PHASES = re.compile(r"ms a turn by phase: (.*)")
UNITS = re.compile(r"/(\d+)u")


def snapshot_path(players: int) -> Path:
    return BENCH_DIR / f"p{players}" / f"seed{SEEDS[players]}" / f"t{SNAPSHOT_TURN:04d}.f4x"


def make_bench() -> None:
    for players in LIMITS_MS:
        out = BENCH_DIR / f"p{players}"
        cmd = [str(TOOL), "soak", "--seeds", f"{SEEDS[players]}..{SEEDS[players]}", "--players", str(players),
               "--turns", str(SNAPSHOT_TURN), "--snapshots-every", "200", "--out", str(out)]
        print("making", out, flush=True)
        subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL)


def run_bench(players: int) -> dict:
    """Play turns 401 to LAST_TURN from the snapshot; return the mean ms a turn, the phases and units."""
    cmd = [*COOL_RUN, str(TOOL), "soak", "--from", str(snapshot_path(players)), "--players", str(players),
           "--turns", str(LAST_TURN), "--every", str(EVERY)]
    done = subprocess.run(cmd, capture_output=True, text=True)
    if done.returncode:
        print(f"the soak failed (a snapshot of an older save version? run --make-bench):\n{done.stderr.strip()}",
              file=sys.stderr)
        raise SystemExit(2)
    if "WARNING" in done.stderr:
        print(done.stderr.strip(), file=sys.stderr)
    text = done.stdout
    totals, units, phases = [], [], {}
    for line in text.splitlines():
        if (m := LINE.search(line)):
            totals.append(int(m.group(3)))
            units.append(sum(int(n) for n in UNITS.findall(m.group(2))))
        elif (m := PHASES.search(line)):
            for part in m.group(1).split(", "):
                name, ms = part.rsplit(" ", 1)
                phases.setdefault(name, []).append(int(ms))
    if not totals:
        raise SystemExit(f"no timing lines in the soak output for {players} wizards:\n{text}")
    return {"ms": sum(totals) / len(totals), "units": units[-1],
            "phases": {n: sum(v) / len(v) for n, v in phases.items() if sum(v) > 0}}


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--make-bench", action="store_true", help="build the snapshots first")
    args = parser.parse_args()
    if not TOOL.exists():
        print(f"{TOOL} is missing: cargo build --release -p f4x-tools", file=sys.stderr)
        return 2
    if args.make_bench:
        make_bench()
    missing = [p for p in LIMITS_MS if not snapshot_path(p).exists()]
    if missing:
        print(f"no snapshot for {missing} wizards: run scripts/perf_guard.py --make-bench",
              file=sys.stderr)
        return 2
    failed = False
    for players, limit in LIMITS_MS.items():
        r = run_bench(players)
        verdict = "ok" if r["ms"] <= limit else "OVER"
        failed |= verdict == "OVER"
        phases = ", ".join(f"{n} {ms:.0f}" for n, ms in r["phases"].items())
        print(f"{players} wizards, {r['units']} units at turn {LAST_TURN}: {r['ms']:.0f} ms a turn "
              f"(limit {limit}) {verdict}\n    by phase: {phases}")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
