#!/usr/bin/env python3
"""Runs the tests that the changes since a git ref can break, instead of the whole workspace.

What it does:
  * Changed files come from `git diff` against REF (default HEAD) plus untracked files.
  * A change in a crate runs that crate and the crates that depend on it.
  * A change in a f4x-core module runs that module's tests and the tests of the modules that
    mention it (`crate::module` in their source), not the other core modules.
  * The slow tests (SLOW below, seconds each in a debug build) run only when their area changed.
  * Content (`crates/f4x-def/content/`), a mod's own files (`mods/`), `Cargo.toml` and `Cargo.lock` run everything;
    docs and scripts alone run only the tests that
    read them (the version the saves carry, the mod hooks list).
  * The plan is one `cargo nextest run` with a filter, so everything selected runs in parallel in one pass; when
    everything is to run, it is `test_all.py`.
  * `--slow` runs every test of the changed crates and of those that depend on them: run it once a change is
    final. Crates the change cannot reach are left out.
  * `--all` is the whole workspace.
The module graph of f4x-core is tightly connected (game, rules, map, unit, wizard, player and city
are used nearly everywhere), so a change there still selects most of the core tests. The saving is
mainly the slow tests of f4x-console, and the crates the change cannot reach. The tools under `tools/`
are workspaces of their own and are not run.
"""

import argparse
import json
import os
import re
import subprocess
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
CORE_SRC = "crates/f4x-core/src"

# Slow tests, by crate: (test name, the areas whose change makes it run). An area is a f4x-core
# module name, or a crate name for a change in that crate's own files.
SLOW = {
    "f4x-console": [
        ("a_neutral_city_whose_garrison_is_gone_trains_a_new_one", {"city", "feature", "unit", "f4x-ai"}),
        ("neutral_cities_keep_their_garrisons_for_sixty_turns", {"city", "feature", "unit", "f4x-ai"}),
        ("neutral_cities_play_by_the_ordinary_rules", {"city", "feature", "unit", "f4x-ai"}),
        ("the_legal_casts_are_the_casts_the_game_accepts", {"spell", "wizard", "battle"}),
        ("rivals_without_ready_made_wizards_draw_a_name_from_their_list", {"wizard", "player"}),
        ("more_city_damage_means_more_lost_citizens_and_buildings", {"spell", "city"}),
    ],
}

EVERYTHING = ("crates/f4x-def/content/", "mods/", "Cargo.toml", "Cargo.lock")
DOC_CHECKS = ("docs/", "README.md", "CLAUDE.md")


def sh(cmd):
    return subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, check=True).stdout


def changed_files(ref):
    files = set(sh(["git", "diff", "--name-only", ref]).split())
    files |= set(sh(["git", "ls-files", "--others", "--exclude-standard"]).split())
    return sorted(files)


def crate_graph():
    """{crate: set of workspace crates it depends on}, from cargo metadata."""
    meta = json.loads(sh(["cargo", "metadata", "--format-version", "1", "--no-deps"]))
    names = {p["name"] for p in meta["packages"]}
    return {
        p["name"]: {d["name"] for d in p["dependencies"] if d["name"] in names}
        for p in meta["packages"]
    }


def crate_folders():
    """{folder of a workspace crate: its name}; a crate may lie inside another's folder."""
    meta = json.loads(sh(["cargo", "metadata", "--format-version", "1", "--no-deps"]))
    return {os.path.relpath(os.path.dirname(p["manifest_path"]), ROOT): p["name"] for p in meta["packages"]}


def crate_of(folders, file):
    """The crate a file belongs to, the innermost one, or None."""
    while file := os.path.dirname(file):
        if file in folders:
            return folders[file]
    return None


def dependents(graph, crate):
    out, todo = {crate}, [crate]
    while todo:
        c = todo.pop()
        for name, deps in graph.items():
            if c in deps and name not in out:
                out.add(name)
                todo.append(name)
    return out


def core_modules():
    base = os.path.join(ROOT, CORE_SRC)
    mods = set()
    for name in os.listdir(base):
        if os.path.isdir(os.path.join(base, name)):
            mods.add(name)
        elif name.endswith(".rs") and name != "lib.rs":
            mods.add(name[:-3])
    return mods


def core_referrers(mods):
    """{module: modules whose source mentions crate::module}, one level."""
    base = os.path.join(ROOT, CORE_SRC)
    uses = {m: set() for m in mods}
    for m in mods:
        paths = []
        if os.path.isdir(os.path.join(base, m)):
            for r, _, fs in os.walk(os.path.join(base, m)):
                paths += [os.path.join(r, f) for f in fs if f.endswith(".rs")]
        if os.path.exists(os.path.join(base, m + ".rs")):
            paths.append(os.path.join(base, m + ".rs"))
        for p in paths:
            text = open(p).read()
            found = set(re.findall(r"crate::(\w+)", text))
            for block in re.findall(r"crate::\{([^;]*?)\};", text, re.S):
                found |= set(re.findall(r"\b(\w+)(?:::|,|\s|$)", block))
            uses[m] |= (found & mods) - {m}
    refs = {m: set() for m in mods}
    for m, used in uses.items():
        for x in used:
            refs[x].add(m)
    return refs


def plan(files, run_all, with_slow):
    """The nextest command to run, as a list of (label, argv): one command, a filter that unites what the changes reach."""
    graph = crate_graph()
    if run_all or any(f.startswith(EVERYTHING) for f in files):
        return [("everything", [sys.executable, "scripts/test_all.py"])]

    crates, areas, core_mods = set(), set(), set()
    unmapped = False
    mods = core_modules()
    folders = crate_folders()
    for f in files:
        crate = crate_of(folders, f)
        if crate is None:
            continue
        crates |= dependents(graph, crate)
        areas.add(crate)
        if f.startswith(CORE_SRC + "/"):
            top = f[len(CORE_SRC) + 1 :].split("/")[0].removesuffix(".rs")
            if top in mods:
                core_mods.add(top)
                areas.add(top)
            else:
                unmapped = True  # lib.rs and the like: no module to narrow to
        elif crate == "f4x-core":
            crates.add("f4x-core")  # tests/ files or Cargo changes in core

    docs_read = any(f.startswith(DOC_CHECKS) or f.startswith("scripts/") for f in files)

    parts, labels = [], []
    if docs_read:
        # Only these tests read the docs: the version the saves carry (README, CLAUDE.md, ecs-structure.md) and the mod hooks
        # `docs/modding-reference.md` lists.
        parts.append("(package(f4x-core) & test(the_docs_state_the_version_the_saves_carry))")
        parts.append("package(f4x-tools)")
        labels.append("the tests that read the docs")
    if "f4x-core" in crates:
        refs = core_referrers(mods)
        wanted = set(core_mods)
        for m in core_mods:
            wanted |= refs[m]
        narrowed = bool(core_mods) and not unmapped and not with_slow
        if narrowed:
            names = "|".join(sorted(re.escape(m) for m in wanted))
            parts.append(f"(package(f4x-core) & kind(lib) & test(/^({names})::/))")
            labels.append("f4x-core " + " ".join(sorted(f"{m}::" for m in wanted)))
        else:
            parts.append("(package(f4x-core) & kind(lib))")
            labels.append("f4x-core (all)")
        # Its integration tests, and the other targets of the crate (bins), whole.
        parts.append("(package(f4x-core) & not kind(lib))")
        labels.append("f4x-core tests/")
        crates.discard("f4x-core")

    for crate in sorted(crates):
        skip = [name for name, triggers in SLOW.get(crate, []) if not (with_slow or areas & triggers)]
        expr = f"package({crate})"
        if skip:
            expr = f"({expr} & not (" + " | ".join(f"test(={n})" for n in skip) + "))"
        parts.append(expr)
        labels.append(crate + (" (slow tests skipped)" if skip else ""))
    if not parts:
        return []
    argv = ["cargo", "nextest", "run", "--no-fail-fast", "-E", " | ".join(parts)]
    return [(", ".join(labels), argv)]


def main():
    ap = argparse.ArgumentParser(
        description="Run the tests that the changes since a git ref can break (see the file header).",
    )
    ap.add_argument("--since", default="HEAD", metavar="REF", help="compare with this git ref (default HEAD; the worktree and untracked files count)")
    ap.add_argument("--all", action="store_true", help="the whole workspace")
    ap.add_argument("--slow", action="store_true", help="every test of the affected crates, the slow ones too (once a change is final)")
    ap.add_argument("--dry-run", action="store_true", help="print the plan, run nothing")
    args = ap.parse_args()

    files = changed_files(args.since)
    if not files and not args.all:
        print("no changes since", args.since)
        return 0
    cmds = plan(files, args.all, args.slow)
    if not cmds:
        print("changes need no tests:", ", ".join(files))
        return 0
    failed = []
    for label, argv in cmds:
        print(f"== {label}\n   {' '.join(argv)}", flush=True)
        if args.dry_run:
            continue
        if subprocess.run(argv, cwd=ROOT).returncode != 0:
            failed.append(label)
    if failed:
        print("FAILED:", "; ".join(failed))
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
