#!/usr/bin/env python3
"""Freeze the scripted strategic AI as the reference opponent of `f4x-tools soak-versus`.

Copies `crates/f4x-ai` to `crates/f4x-ai-ref` (an existing reference is only replaced with
`--replace`: it is the baseline of the battles and costly to rebuild), renames the
package, and turns off its own tests (the live crate's tests already cover the same code). The settings
go with it, those of the mods too (`mods/<mod id>/` of the crate): the build puts them into the
reference, which reads none of the live AI's. Edit
`f4x-ai` afterwards; the reference keeps the old behaviour, and plays the neutral cities and
monsters in every versus game.

    python3 scripts/fork_ai.py [--from REF] [--replace]
    python3 scripts/fork_ai.py --mark-stale [REASON]
    python3 scripts/fork_ai.py --is-stale

`--from REF` freezes the AI as it was at a git ref (a commit or tag) instead of the working tree. A ref
from before the mods' AI settings were in the crate (29 December 2026) is refused.

The reference is outside the workspace (`exclude` in the root `Cargo.toml`), so a change to the
core never breaks `cargo build/test --workspace`. When a change does break it, mark it stale and
repair it when needed: `--mark-stale` writes `crates/f4x-ai-ref/STALE`, its `build.rs` then refuses
to build it, and `scripts/ai_battle.py` then stops (it never forks itself). Repair the copy and
delete `STALE`, or fork again; a fork removes the marker. The copy is a standalone package (no workspace inheritance) with that `build.rs`.
"""
import argparse
import io
import re
import shutil
import subprocess
import sys
import tarfile
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LIVE = ROOT / "crates" / "f4x-ai"
REFERENCE = ROOT / "crates" / "f4x-ai-ref"
MARKER = REFERENCE / "STALE"
# The sources and the settings: the reference keeps the levers it was frozen with, those of the mods too.
PARTS = ("src", "content", "mods")
FILES = ("Cargo.toml", "build.rs")

# Put at the start of the copy's `main` in `build.rs`: a stale reference is not built.
STALE_CHECK = """\
    println!("cargo:rerun-if-changed=STALE");
    assert!(
        !std::path::Path::new("STALE").exists(),
        "f4x-ai-ref is stale (crates/f4x-ai-ref/STALE): repair it or run `python3 scripts/fork_ai.py --replace`"
    );
"""
MAIN = "fn main() {\n"


def copy_tree(ref: str | None) -> None:
    """Put a copy of the live crate's manifest and sources in the reference folder."""
    if ref is not None:
        wanted = [f"crates/f4x-ai/{name}" for name in (*FILES, *PARTS)]
        packed = subprocess.run(["git", "archive", ref, *wanted], cwd=ROOT, capture_output=True)
        if packed.returncode:
            sys.exit(f"fork_ai: {ref} cannot be frozen; nothing was changed. {packed.stderr.decode().strip()}")
    if REFERENCE.exists():
        shutil.rmtree(REFERENCE)
    REFERENCE.mkdir(parents=True)
    if ref is None:
        for name in FILES:
            shutil.copy(LIVE / name, REFERENCE / name)
        for part in PARTS:
            shutil.copytree(LIVE / part, REFERENCE / part, copy_function=shutil.copy)  # new mtimes, or cargo keeps a stale build
        return
    with tarfile.open(fileobj=io.BytesIO(packed.stdout)) as tar:
        for member in tar.getmembers():
            inside = member.name.removeprefix("crates/f4x-ai/")
            if inside != member.name and inside:
                member.name = inside
                tar.extract(member, REFERENCE, filter="data")


def own_overrides() -> None:
    """The reference reads its levers from `AIRS_`/`AIRK_`, so that `AIS_`/`AIK_` change the live AI alone."""
    path = REFERENCE / "src" / "overrides.rs"
    text = path.read_text()
    for live, own in (('prefix: "AIS_"', 'prefix: "AIRS_"'), ('prefix: "AIK_"', 'prefix: "AIRK_"')):
        if live not in text:
            sys.exit(f"fork_ai: {live} is not in {path.name}; the reference would share the live AI's overrides")
        text = text.replace(live, own)
    path.write_text(text)


def workspace_settings() -> tuple[dict, dict]:
    """The root manifest's `workspace.package` and `workspace.dependencies`."""
    workspace = tomllib.loads((ROOT / "Cargo.toml").read_text())["workspace"]
    return workspace["package"], workspace["dependencies"]


def toml_value(value) -> str:
    if isinstance(value, dict):
        inner = ", ".join(f"{k} = {toml_value(v)}" for k, v in value.items())
        return "{ " + inner + " }"
    if isinstance(value, list):
        return "[" + ", ".join(toml_value(v) for v in value) + "]"
    if isinstance(value, bool):
        return "true" if value else "false"
    return f'"{value}"'


def dependency_line(name: str, spec, shared: dict) -> str:
    """A dependency without workspace inheritance: the root's spec, plus the crate's own features."""
    base = shared[name]
    base = {"version": base} if isinstance(base, str) else dict(base)
    if "path" in base:
        base["path"] = "../" + Path(base["path"]).name
    extra = spec if isinstance(spec, dict) else {}
    if "features" in extra:
        base["features"] = sorted(set(base.get("features", [])) | set(extra["features"]))
    if extra.get("optional"):
        base["optional"] = True
    if set(base) == {"version"}:
        return f'{name} = "{base["version"]}"'
    return f"{name} = {toml_value(base)}"


def rewrite_manifest() -> None:
    """The copy is its own package, outside the workspace: no `.workspace = true` anywhere."""
    package, shared = workspace_settings()
    manifest = REFERENCE / "Cargo.toml"
    parsed = tomllib.loads(manifest.read_text())
    lines = [
        "[package]",
        'name = "f4x-ai-ref"',
        'edition = "%s"' % package["edition"],
        'version = "%s"' % package["version"],
        'license = "%s"' % package["license"],
        'build = "build.rs"',
        "",
        "[lib]",
        "test = false",
        "doctest = false",
    ]
    for table in ("dependencies", "dev-dependencies"):
        if table in parsed:
            lines += ["", f"[{table}]"]
            for name, spec in parsed[table].items():
                inherited = isinstance(spec, dict) and spec.get("workspace") or spec == {"workspace": True}
                lines.append(dependency_line(name, spec, shared) if inherited else f"{name} = {toml_value(spec)}")
    manifest.write_text("\n".join(lines) + "\n")
    script = REFERENCE / "build.rs"
    text = script.read_text()
    if text.count(MAIN) != 1:
        sys.exit(f"fork_ai: build.rs has no single `{MAIN.strip()}` to put the check of STALE in")
    script.write_text(text.replace(MAIN, MAIN + STALE_CHECK))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--from", dest="ref", help="a git ref to freeze instead of the working tree")
    parser.add_argument("--replace", action="store_true",
                        help="replace an existing reference (refused without it)")
    parser.add_argument("--mark-stale", nargs="?", const="broken by a change", metavar="REASON",
                        help="write the STALE marker instead of forking")
    parser.add_argument("--is-stale", action="store_true", help="exit 1 if the marker is there")
    args = parser.parse_args()
    if args.is_stale:
        return 1 if MARKER.exists() else 0
    if args.mark_stale:
        MARKER.write_text(args.mark_stale + "\n")
        print(f"{MARKER.relative_to(ROOT)} written: the next battle stops until the reference is forked by hand")
        return 0
    if (REFERENCE / "Cargo.toml").exists() and not args.replace:
        print(
            "fork_ai: crates/f4x-ai-ref exists and is the baseline of the battles; nothing was changed.\n"
            "Run again with --replace to overwrite it.",
            file=sys.stderr,
        )
        return 1
    copy_tree(args.ref)
    own_overrides()
    rewrite_manifest()
    source = f"git ref {args.ref}" if args.ref else "the working tree"
    print(f"crates/f4x-ai-ref is now a copy of f4x-ai from {source}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
