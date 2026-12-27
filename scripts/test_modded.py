#!/usr/bin/env python3
"""Run the test suite on a changed game, to find tests that assume what the settings are.

A test mod (`crates/f4x-def/tests/mods/NAME`, default `shifted`) lies over the shipped content of every test that
loads it with `f4x_def::testdir::shipped()` (`F4X_TEST_MOD`). A test that fails here and passes in the normal run
carries a number, a count or a name of the shipped game: it should read it from the content, or set up what it
needs. Left out are the tests that compare with records of the shipped game (pins, regression saves, saved games).

The whole suite runs with `test_all.py`; with a filter or a crate named, nextest runs the choice.

Writes the saved new games of the changed game to `target/test-mod-saves/NAME`, nothing else.
"""

import argparse
import os
import subprocess
import sys
from pathlib import Path

import test_all

ROOT = Path(__file__).resolve().parent.parent
MODS = ROOT / "crates/f4x-def/tests/mods"
# The tests whose expected result is a record of the shipped game itself: modules, by crate.
RECORDS = {
    "f4x-battle": ["c12_drift::"],
    "f4x-core": ["c8_drift::"],
    "f4x-ai": ["c10_drift::", "c11_work::"],
    "f4x-master": ["drift::", "regression::"],
}


def but_records() -> str:
    """The filter of nextest that leaves the records out."""
    left_out = [
        f"(package({crate}) & test(/^{module}/))"
        for crate, modules in RECORDS.items()
        for module in modules
    ]
    return f"not ({' | '.join(left_out)})"


def run(args: list[str], env: dict[str, str]) -> int:
    """The exit status of a command run from the project's folder."""
    return subprocess.run(args, cwd=ROOT, env=env).returncode


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--mod", default="shifted", choices=sorted(p.name for p in MODS.iterdir() if p.is_dir()))
    parser.add_argument("rest", nargs="*", help="passed on to cargo nextest (after --): a filter, -p CRATE")
    args = parser.parse_args()
    env = {**os.environ, "F4X_TEST_MOD": args.mod}
    fixtures = ["cargo", "test", "-q", "-p", "f4x-newgame", "--test", "it", "fixtures"]
    status = run(fixtures, {**env, "F4X_REFRESH_FIXTURES": "1"})
    if status:
        return status
    if not args.rest:
        return test_all.run_all(skip=RECORDS, env=env)
    scope = [] if "-p" in args.rest else ["--workspace"]
    suite = ["cargo", "nextest", "run", *scope, "--no-fail-fast", "--status-level", "fail", "-E", but_records()]
    return run([*suite, *args.rest], env)


if __name__ == "__main__":
    sys.exit(main())
