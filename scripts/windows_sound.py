#!/usr/bin/env python3
"""Makes `assets-local/audio-windows` from your own copy of Caster of Magic for Windows: its recordings under the original's names.

The Windows version has the original's songs and sound effects as wav files under numbers of its own. This writes them as ogg
under the names the client looks for (`music/NNN`, `soundfx/NNN`, `newsound/NNN`, `cmbtsnd/NNN`: the numbers of the original's
sound files), so that the switch Windows Version Sounds of the Settings screen can play them. Files that exist are kept
(`--force` makes them again). Needs `oggenc` (vorbis-tools). `docs/sound.md` says what the client does with them.

Usage:
    python3 -I scripts/windows_sound.py [--windows DIR] [--out DIR] [--jobs N] [--force]
"""

import argparse
import shutil
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
DEFAULT_WINDOWS = REPO / "reference/com-windows/Master of Magic Caster Windows"
DEFAULT_OUT = REPO / "assets-local/audio-windows"

# The Windows version's song: the original's song. Found by comparing the notes of the recordings and, for the songs of the
# enchantments, the spell tables of both versions. The Windows version lacks song 24 (Suppress Magic), and nothing here
# plays the two songs that only it has (100 and 120).
SONGS = {
    1: 114, 2: 113, 3: 112, 4: 110, 5: 111, 6: 109, 7: 107, 8: 108, 9: 105, 10: 102, 11: 104, 12: 103,
    13: 101, 14: 100, 15: 99, 16: 97, 17: 96, 18: 98, 19: 95, 20: 93, 21: 94, 22: 92, 23: 90, 24: 91,
    25: 89, 26: 88, 27: 87, 28: 86, 29: 84, 30: 85, 31: 83, 32: 81, 33: 82, 34: 79, 35: 80, 36: 77,
    37: 74, 38: 75, 39: 76, 40: 72, 41: 73, 42: 71, 43: 69, 44: 68, 45: 67, 46: 66, 47: 65, 48: 64,
    49: 63, 50: 61, 51: 60, 52: 59, 53: 58, 54: 57, 55: 56, 56: 55, 57: 54, 58: 53, 59: 51, 60: 52,
    61: 49, 62: 48, 63: 47, 64: 44, 65: 45, 66: 46, 67: 43, 68: 42, 69: 41, 70: 39, 71: 38, 72: 36,
    73: 32, 74: 35, 75: 33, 76: 30, 77: 29, 78: 28, 79: 26, 80: 25, 81: 23, 82: 20, 83: 22, 84: 21,
    85: 19, 86: 18, 87: 17, 88: 16, 89: 15, 90: 14, 91: 13, 92: 10, 93: 8, 94: 4, 95: 7, 96: 2,
    97: 106, 98: 0, 99: 115, 102: 70, 104: 40, 105: 37, 107: 34, 108: 31, 110: 27, 112: 11, 113: 12, 114: 9,
    115: 6, 116: 5, 117: 3, 119: 1, 121: 50, 122: 78, 123: 62,
}
# The effects are the original's three sound files one after another: the folder and how many entries it has.
EFFECTS = [("soundfx", 119), ("newsound", 21), ("cmbtsnd", 8)]


def wavs(folder):
    """The number and path of each wav file; the case of the ending differs."""
    return {int(p.stem): p for p in folder.iterdir() if p.suffix.lower() == ".wav" and p.stem.isdigit()}


def pairs(data):
    """Each file to read with the name it gets, and the names whose file is missing."""
    found, missing = [], []
    songs, effects = wavs(data / "Music"), wavs(data / "Sound")
    names = [(songs, n, f"music/{ours:03}") for n, ours in SONGS.items()]
    first = 0
    for folder, count in EFFECTS:
        names += [(effects, first + i, f"{folder}/{i:03}") for i in range(count)]
        first += count
    for files, n, name in names:
        if n in files:
            found.append((files[n], name))
        else:
            missing.append(name)
    return found, missing


def encode(wav, target):
    """Write the ogg beside its place first, so that an interrupted run leaves no half file."""
    target.parent.mkdir(parents=True, exist_ok=True)
    part = target.with_suffix(".part")
    subprocess.run(["oggenc", "--quiet", "-q", "5", "-o", str(part), str(wav)], check=True)
    part.replace(target)


def main(argv):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0], formatter_class=argparse.RawDescriptionHelpFormatter, epilog=__doc__.split("\n", 2)[2])
    ap.add_argument("--windows", type=Path, default=DEFAULT_WINDOWS, help="the folder of the Windows version")
    ap.add_argument("--out", type=Path, default=DEFAULT_OUT, help="the folder to write")
    ap.add_argument("--jobs", type=int, default=2, help="files to convert at the same time")
    ap.add_argument("--force", action="store_true", help="make files that exist again")
    args = ap.parse_args(argv)

    if not shutil.which("oggenc"):
        sys.exit("oggenc is missing (vorbis-tools)")
    data = args.windows / "Data"
    if not (data / "Music").is_dir() or not (data / "Sound").is_dir():
        sys.exit(f"no Data/Music and Data/Sound in {args.windows}")
    found, missing = pairs(data)
    todo = [(wav, args.out / f"{name}.ogg") for wav, name in found]
    todo = [(wav, target) for wav, target in todo if args.force or not target.exists()]
    with ThreadPoolExecutor(args.jobs) as pool:
        list(pool.map(lambda job: encode(*job), todo))
    print(f"{args.out}: {len(todo)} made, {len(found) - len(todo)} kept")
    if missing:
        print(f"not in the Windows version's folder: {', '.join(missing)}")


if __name__ == "__main__":
    main(sys.argv[1:])
