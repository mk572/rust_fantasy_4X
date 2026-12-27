#!/usr/bin/env python3
"""Run the whole test suite, one process for each test program and several programs at once.

nextest starts a process for each test, and each loads the content of the game again. Here the tests of a program
share it, which takes a third off the run. The tests are those of `cargo nextest run --workspace`: no doctests, no
examples, none marked `#[ignore]`. A test that fails here alone leans on another's leftovers (a static, an environment
variable): run it by itself with nextest.

Reads the workspace (it builds the tests first) and prints a line for each program, and the output of what failed.
Writes nothing but what the build and the tests write. The status is 1 when a test fails or the build does.
`F4X_DEEP`, `F4X_TEST_MOD` and the like reach the tests as usual.
"""

import argparse
import json
import os
import re
import subprocess
import sys
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import NamedTuple

ROOT = Path(__file__).resolve().parent.parent
BUILD = ["cargo", "test", "--workspace", "--lib", "--bins", "--tests", "--no-run"]
# The crates whose programs run longest: they start first, so that none of them ends the run alone.
LONGEST = ["f4x-ai", "f4x-core", "f4x-client", "f4x-master", "f4x-def", "f4x-newgame", "f4x-console"]


class Program(NamedTuple):
    crate: str
    folder: str
    target: str
    path: str


class Result(NamedTuple):
    program: Program
    passed: int
    ok: bool
    seconds: float
    output: str


def build() -> list[Program]:
    """Build the tests and list their programs, the longest first; exits when the build fails."""
    done = subprocess.run(
        [*BUILD, "--message-format=json-render-diagnostics"],
        cwd=ROOT,
        stdout=subprocess.PIPE,
        text=True,
    )
    if done.returncode:
        sys.exit(1)
    programs = []
    for line in done.stdout.splitlines():
        message = json.loads(line)
        if message.get("executable") and message.get("profile", {}).get("test"):
            folder = os.path.dirname(message["manifest_path"])
            target = message["target"]["name"]
            programs.append(Program(Path(folder).name, folder, target, message["executable"]))
    if not programs:
        sys.exit("the build made no test program")
    order = {crate: i for i, crate in enumerate(LONGEST)}
    # Of a crate's programs the integration tests, `it`, run longest.
    return sorted(programs, key=lambda p: (order.get(p.crate, len(order)), p.target != "it"))


def run(program: Program, threads: int, skip: list[str], env: dict[str, str]) -> Result:
    """One program run to its end, as cargo runs it: in the folder of its crate."""
    args = [program.path, "--test-threads", str(threads)]
    for part in skip:
        args += ["--skip", part]
    start = time.monotonic()
    done = subprocess.run(
        args,
        cwd=program.folder,
        env={**env, "CARGO_MANIFEST_DIR": program.folder},
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
        errors="replace",
    )
    counted = re.search(r"^test result: .*?(\d+) passed", done.stdout, re.M)
    # A program that dies before it reports has failed, whatever its status.
    ok = done.returncode == 0 and counted is not None
    passed = int(counted[1]) if counted else 0
    return Result(program, passed, ok, time.monotonic() - start, done.stdout)


def failure_of(output: str) -> str:
    """What the failed tests printed; all of the output when the program did not get to list them."""
    at = output.find("\nfailures:\n")
    return output[at + 1 :] if at >= 0 else output


def run_all(
    skip: dict[str, list[str]] | None = None,
    env: dict[str, str] | None = None,
    at_once: int | None = None,
) -> int:
    """Build and run every test program; `skip` names, by crate, what the names of tests to leave out contain."""
    programs = build()
    cores = os.cpu_count() or 1
    at_once = at_once or max(1, cores * 2 // 5)
    # Some programs wait on one long test or on a file, so together they may have more threads than there are cores.
    threads = max(1, cores * 3 // 2 // at_once)
    start = time.monotonic()
    with ThreadPoolExecutor(at_once) as pool:
        results = list(
            pool.map(
                lambda p: run(p, threads, (skip or {}).get(p.crate, []), env or dict(os.environ)),
                programs,
            )
        )
    for r in sorted(results, key=lambda r: -r.seconds):
        if r.passed or not r.ok:
            state = "ok    " if r.ok else "FAILED"
            print(f"{state} {r.seconds:6.1f} s {r.passed:5} passed  {r.program.crate} ({r.program.target})")
    failed = [r for r in results if not r.ok]
    for r in failed:
        print(f"\n== {r.program.crate} ({r.program.target})\n{failure_of(r.output)}")
    passed = sum(r.passed for r in results)
    print(f"{passed} tests passed in {time.monotonic() - start:.1f} s, {len(failed)} programs failed")
    return 1 if failed else 0


def main() -> int:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument(
        "--at-once",
        type=int,
        metavar="N",
        help="test programs that run at the same time (default: two for every five cores)",
    )
    args = parser.parse_args()
    if args.at_once is not None and args.at_once < 1:
        parser.error("--at-once must be at least 1")
    return run_all(at_once=args.at_once)


if __name__ == "__main__":
    sys.exit(main())
