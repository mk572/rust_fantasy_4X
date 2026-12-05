#!/bin/bash
# Refresh the records a change of content or game behaviour made on purpose moves: the content
# hashes, the fresh games, the regression saves and targets, and the pinned digests of the scripted
# plays (battle, core, master and the AI). Then print which fields of the pins moved, for review: when only
# `content` moved, the change did not alter the scripted plays. Commit the records with the change.
#
#   scripts/refresh_records.sh               refresh all of them
#   scripts/refresh_records.sh -h | --help   print this
#
# Writes: crates/*/content.sha256, crates/f4x-core/tests/saves/fresh_*.save,
# tests/regression/*.save and *.target, crates/f4x-core/tests/pins/core_drift.txt,
# crates/f4x-master/tests/pins/drift.txt, crates/f4x-battle/tests/pins/battle_drift.txt,
# crates/f4x-ai/tests/pins/ai_drift.txt.
set -eu
cd "$(dirname "$0")/.."
usage() { sed -n '2,13p' "$0" | sed 's/^# \{0,1\}//'; }
case "${1:-}" in
-h | --help)
    usage
    exit 0
    ;;
"") ;;
*)
    echo "unknown option: $1 (see --help)" >&2
    exit 2
    ;;
esac
python3 scripts/ron_hashes.py --update
F4X_REFRESH_FIXTURES=1 cargo test -q -p f4x-newgame --test it fixtures
F4X_REFRESH_PINS=1 cargo test -q -p f4x-battle --features testutil --test it c12_
F4X_REFRESH_PINS=1 cargo test -q -p f4x-core --features testutil --test it c8_
F4X_REFRESH_REGRESSION=saves cargo test -q -p f4x-master --test it regression
F4X_REFRESH_REGRESSION=targets cargo test -q -p f4x-master --test it regression
F4X_REFRESH_PINS=1 cargo test -q -p f4x-master --test it drift
F4X_REFRESH_PINS=1 cargo test -q -p f4x-ai --test it c10_
for pins in crates/f4x-battle/tests/pins/battle_drift.txt crates/f4x-core/tests/pins/core_drift.txt \
    crates/f4x-master/tests/pins/drift.txt crates/f4x-ai/tests/pins/ai_drift.txt; do
    moved=$(git diff -U0 "$pins" | awk '
        /^[-+][^-+]/ && /: / {
            side = substr($0, 1, 1); line = substr($0, 2)
            key = substr(line, 1, index(line, ": ") - 1)
            n = split(substr(line, index(line, ": ") + 2), fields, " ")
            for (i = 1; i <= n; i++) {
                split(fields[i], kv, "=")
                if (side == "-") old[key, kv[1]] = kv[2]; else new[key, kv[1]] = kv[2]
                names[kv[1]] = 1; keys[key] = 1
            }
        }
        END {
            for (k in keys) for (f in names)
                if (old[k, f] != new[k, f]) changed[f] = 1
            for (f in changed) printf "%s ", f
        }')
    echo "$pins: moved: ${moved:-nothing}"
done
