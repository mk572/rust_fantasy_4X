#!/usr/bin/env python3
"""What a test touches: its line coverage in the normal run and in the deep run, and the difference.

    python3 scripts/test_coverage.py [--dry-run] PACKAGE TEST_FILTER [--target-test it]

Runs the one test (or the tests whose name contains TEST_FILTER) of PACKAGE twice under `cargo llvm-cov`,
once as the normal run and once deep (`F4X_DEEP=1`, `docs/f4x-core-test-design.md`), each through
`scripts/cool_run.sh --short`, and compares the lines of the workspace's own sources that each run
executed. Prints the counts, and per file the lines only the deep run reaches. A deep run that reaches no
line more than the normal one tries more values of the same code: its extra cases are a candidate to cut
(tasks 989 to 994). Output: `target/test-coverage/PACKAGE-FILTER/{normal,deep}.lcov`.
"""
import argparse
import os
import subprocess
import sys
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / "target" / "test-coverage"


def run(package, target, name, deep, lcov, dry_run):
    cmd = [str(ROOT / "scripts/cool_run.sh"), "--short", "cargo", "llvm-cov", "test", "-p", package,
           "--test", target, "--lcov", "--output-path", str(lcov), "--", name]
    env = {**os.environ, **({"F4X_DEEP": "1"} if deep else {})}
    print(("deep:   " if deep else "normal: ") + " ".join(cmd), file=sys.stderr)
    if not dry_run:
        subprocess.run(cmd, check=True, cwd=ROOT, env=env)


def covered(lcov):
    """{file: set of executed lines} of the sources in crates/*/src."""
    lines, current = defaultdict(set), None
    for row in lcov.read_text().splitlines():
        if row.startswith("SF:"):
            current = Path(row[3:])
            current = current.relative_to(ROOT) if current.is_absolute() and ROOT in current.parents else current
            current = str(current) if "/src/" in str(current) and not str(current).startswith("/") else None
        elif row.startswith("DA:") and current:
            number, hits = row[3:].split(",")[:2]
            if int(hits) > 0:
                lines[current].add(int(number))
    return lines


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0], epilog=__doc__.split("\n", 2)[2],
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("package")
    ap.add_argument("test_filter")
    ap.add_argument("--target-test", default="it", help="the integration test binary (default it)")
    ap.add_argument("--dry-run", action="store_true", help="print the commands, run nothing")
    args = ap.parse_args()
    folder = OUT / f"{args.package}-{args.test_filter.replace(':', '_')}"
    folder.mkdir(parents=True, exist_ok=True)
    for deep in (False, True):
        run(args.package, args.target_test, args.test_filter, deep, folder / ("deep.lcov" if deep else "normal.lcov"), args.dry_run)
    if args.dry_run:
        return 0
    normal, deep = covered(folder / "normal.lcov"), covered(folder / "deep.lcov")
    count = lambda m: sum(len(v) for v in m.values())
    extra = {f: sorted(deep[f] - normal.get(f, set())) for f in deep if deep[f] - normal.get(f, set())}
    print(f"normal: {count(normal)} lines in {len(normal)} files; deep: {count(deep)} lines in {len(deep)} files; "
          f"only deep: {sum(len(v) for v in extra.values())} lines in {len(extra)} files")
    for f, nums in sorted(extra.items()):
        print(f"  {f}: {nums[:40]}{' ...' if len(nums) > 40 else ''}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
