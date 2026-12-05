#!/usr/bin/env python3
"""Run an AI battle that needs the reference AI (`f4x-tools soak-versus`, or `soak` with a reference).

    python3 scripts/ai_battle.py soak-versus --seeds 1..8 --turns 400

Everything after the script name goes to `f4x-tools`. The reference (`crates/f4x-ai-ref`) is
outside the workspace; when a change breaks it, it is marked stale and repaired (or forked again)
when a battle needs it. Before the battle this
script never forks it: if it is missing, marked stale (`crates/f4x-ai-ref/STALE`) or no longer
builds, the script stops and says so, and the reference is forked by hand
(`python3 scripts/fork_ai.py --from REF`, with `--replace` over an existing one). A reference is the
baseline of a measurement and is expensive to rebuild: nothing replaces it behind your back. It
builds `f4x-tools` with the
`reference` feature (adding the reference to the `f4x-tools` manifest for the build, then
restoring the manifest and `Cargo.lock`) and runs it through `scripts/cool_run.sh --all-cores` (low
priority on every core, paused while the Mac is under thermal pressure; `AI_BATTLE_NO_COOL=1` runs it
plainly) with eight games at once unless `--jobs` says otherwise. A fork from the working tree makes the reference equal to the live AI,
so a battle right after one compares the AI with itself: freeze the AI before editing it (task 478).
"""
import argparse
import os
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
COOL_RUN = ROOT / "scripts" / "cool_run.sh"
# Games played at once unless --jobs is given: two of the machine's ten cores stay free.
DEFAULT_JOBS = "8"
REFERENCE = ROOT / "crates" / "f4x-ai-ref"
FORK = ROOT / "scripts" / "fork_ai.py"
MANIFEST = ROOT / "crates" / "f4x-tools" / "Cargo.toml"
LOCK = ROOT / "Cargo.lock"
DEPENDENCY = 'f4x-ai-ref = { path = "../f4x-ai-ref" }'
BUILD = ["cargo", "build", "--release", "-p", "f4x-tools", "--features", "reference"]


def refuse(reason: str) -> int:
    """Stop: the reference is never forked here, only by hand (it is the baseline of the battle)."""
    print(
        f"ai_battle: the reference AI (crates/f4x-ai-ref) {reason}. Nothing was forked or replaced.\n"
        "Fork it by hand: python3 scripts/fork_ai.py --from REF   (add --replace over an existing one)",
        file=sys.stderr,
    )
    return 1


def build() -> subprocess.CompletedProcess:
    """Build with the reference's dependency line added to `f4x-tools`; the files come back as they were."""
    saved = {path: path.read_bytes() for path in (MANIFEST, LOCK)}
    try:
        text = MANIFEST.read_text().replace("[dependencies]\n", f"[dependencies]\n{DEPENDENCY}\n", 1)
        MANIFEST.write_text(text)
        return subprocess.run(BUILD, cwd=ROOT, capture_output=True, text=True)
    finally:
        for path, content in saved.items():
            path.write_bytes(content)


HELP = """\
Arguments after the script name go to `f4x-tools` unchanged (it validates them); `--jobs 8` is added
unless given. `AI_BATTLE_NO_COOL=1` runs without `cool_run.sh`. The reference is the one frozen by hand from the live
AI. It is never forked here: when it is missing, marked stale or no longer builds the script stops and says
so (fork it by hand: `scripts/fork_ai.py --from REF`, `--replace` over an existing one).
"""


def parser() -> argparse.ArgumentParser:
    return argparse.ArgumentParser(
        prog="ai_battle.py",
        description=__doc__.split("\n\n")[0],
        epilog=HELP,
        usage="ai_battle.py [-h] f4x-tools-arguments...   (e.g. soak-versus --seeds 1..8 --turns 400)",
        formatter_class=argparse.RawDescriptionHelpFormatter,
    )


def main() -> int:
    args = sys.argv[1:]
    # --help anywhere (also after `soak-versus`) only prints: nothing is forked or built for it.
    if "-h" in args or "--help" in args:
        parser().print_help()
        return 0
    if not args:
        parser().print_usage(sys.stderr)
        print("ai_battle.py: no f4x-tools command given (see --help)", file=sys.stderr)
        return 2
    if not (REFERENCE / "Cargo.toml").exists():
        return refuse("does not exist")
    if subprocess.run([sys.executable, str(FORK), "--is-stale"], cwd=ROOT).returncode:
        return refuse("is marked stale")
    built = build()
    if built.returncode and "f4x-ai-ref" in built.stderr:
        sys.stderr.write(built.stderr)
        return refuse("no longer builds (repair it or fork again)")
    sys.stderr.write(built.stderr)
    if built.returncode:
        return built.returncode
    binary = ROOT / "target" / "release" / "f4x-tools"
    if "--jobs" not in args:
        args = [*args, "--jobs", DEFAULT_JOBS]
    # Like every soak: at low priority on every core, paused while the Mac is hot (scripts/cool_run.sh).
    # AI_BATTLE_NO_COOL=1 runs it plainly.
    cool = [] if os.environ.get("AI_BATTLE_NO_COOL") else [str(COOL_RUN), "--all-cores"]
    return subprocess.run([*cool, str(binary), *args], cwd=ROOT).returncode


if __name__ == "__main__":
    sys.exit(main())
