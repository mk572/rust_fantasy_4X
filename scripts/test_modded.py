#!/usr/bin/env python3
"""Run the test suite on a changed game, to find tests that assume what the settings are.

A test mod (`crates/f4x-def/tests/mods/NAME`, default `shifted`) lies over the shipped content of every test that
loads it with `f4x_def::testdir::shipped()` (`F4X_TEST_MOD`). A test that fails here and passes in the normal run
carries a number, a count or a name of the shipped game: it should read it from the content, or set up what it
needs. Left out are the tests that compare with records of the shipped game (pins, regression saves, saved games).

Writes the saved new games of the changed game to `target/test-mod-saves/NAME`, nothing else.
"""

import argparse
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MODS = ROOT / "crates/f4x-def/tests/mods"
# The tests whose expected result is a record of the shipped game itself.
RECORDS = " | ".join(
    [
        "(package(f4x-battle) & test(/^c12_drift::/))",
        "(package(f4x-core) & test(/^c8_drift::/))",
        "(package(f4x-ai) & test(/^(c10_drift|c11_work)::/))",
        "(package(f4x-master) & test(/^(drift|regression)::/))",
    ]
)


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
    scope = [] if "-p" in args.rest else ["--workspace"]
    suite = ["cargo", "nextest", "run", *scope, "--no-fail-fast", "--status-level", "fail", "-E", f"not ({RECORDS})"]
    return run([*suite, *args.rest], env)


if __name__ == "__main__":
    sys.exit(main())
