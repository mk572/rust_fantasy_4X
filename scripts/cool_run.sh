#!/bin/bash
# Run a long command (training, soak runs) politely on a laptop: low priority, and paused while the
# Mac is under thermal pressure, so it never heats the machine into the slow-down that makes
# everything crawl.
#
#   scripts/cool_run.sh COMMAND [ARGS...]
#   scripts/cool_run.sh --all-cores COMMAND [ARGS...]   soaks: every core, still paused when hot
#   scripts/cool_run.sh --timing COMMAND [ARGS...]   for timing runs: see below
#   scripts/cool_run.sh --boost COMMAND [ARGS...]    full power, thermal check at the start only
#   scripts/cool_run.sh --short COMMAND [ARGS...]    a single run of minutes (a deep test): see below
#   scripts/cool_run.sh --state          print nominal | fair | serious | critical | unknown
#   scripts/cool_run.sh -h | --help      print the usage
#
# How it works:
#   * the command runs under `taskpolicy -b` (background QoS: the efficiency cores, low I/O
#     priority) and `nice -n 19`;
#   * every COOL_POLL seconds the thermal state is read (ProcessInfo.thermalState, no privileges;
#     the same signal the imagegen project uses);
#   * when the state is COOL_PAUSE_AT or worse, the whole command is stopped (SIGSTOP) and only
#     continued (SIGCONT) once the state is better than that, then it rests COOL_REST more seconds;
#   * a state that cannot be read counts as hot.
# --all-cores is the mode for soaks: `nice -n 19` without the background QoS, so the command runs on
# the performance cores too (background QoS keeps it on the efficiency cores). It is paused only when the
# state is serious or worse (COOL_PAUSE_AT=serious unless set) and rests shorter (COOL_REST=15 unless
# set): pausing at fair cost up to 44% of the time of a soak that never got hotter than fair.
# --timing is the relaxed mode for a short run whose wall time is the result (scripts/perf_guard.py):
# it waits for a cool Mac before it starts, then runs at normal priority (background QoS is about six
# times slower, docs/KNOWLEDGE.md) and is never paused (a pause would count in the time). When the
# state reached COOL_PAUSE_AT or worse during the run it says so on stderr, and the times are suspect.
# --boost is for a long run that may use the whole machine (scripts/ladder_run.py runs several at once):
# it waits for a cool Mac before it starts, then runs at normal priority on any core, with no pausing
# and no check afterwards. The command limits its own threads.
# --short is for a single run of ten to twenty minutes (a deep test, one slow test): normal priority on
# every core, paused only when the state is serious or worse (COOL_PAUSE_AT=serious unless set), and a
# shorter rest before it goes on (COOL_REST=15 unless set). The plain mode is for training and other
# runs of hours beside other work, --all-cores for soaks, overnight too.
# Environment (defaults of the plain mode): COOL_PAUSE_AT=fair  COOL_POLL=15  COOL_REST=60
# The command should also limit its own threads (the training tasks use at most 4 of the 10 cores).
set -u
usage() {
    cat <<'USAGE'
Usage: cool_run.sh COMMAND [ARGS...]
       cool_run.sh --all-cores COMMAND [ARGS...]
       cool_run.sh --short COMMAND [ARGS...]
       cool_run.sh --state
       cool_run.sh -h | --help

Run a long command (training, soak runs) politely on a laptop: at low priority, and paused
while the Mac is under thermal pressure, so it never heats the machine into the slow-down that
makes everything crawl.

Options:
  --all-cores   the mode for soaks: low priority on every core, performance cores included,
                paused only when the state is serious or worse, a rest of 15 seconds
                (COOL_PAUSE_AT and COOL_REST still override)
  --short       for a single run of minutes (a deep test, one slow test): normal priority on
                every core, paused only when the state is serious or worse, a rest of 15
                seconds (COOL_PAUSE_AT and COOL_REST still override)
  --timing      relaxed mode for a short timing run: starts only when the Mac is cool, runs at
                normal priority, is never paused, and warns if the Mac got hot during the run
  --boost       full-power mode for a long run: starts only when the Mac is cool, then runs at
                normal priority on any core, never paused and not watched; the thermal state is
                read once, before the start
  --state       print the thermal state (nominal | fair | serious | critical | unknown) and exit
  -h, --help    print this help and exit

COMMAND [ARGS...] is run under `taskpolicy -b` and `nice -n 19` (--all-cores: `nice` alone;
--short: neither);
its exit status is the script's. The command is stopped (SIGSTOP) when the thermal state is COOL_PAUSE_AT or worse and
continued once the state is better than that, after COOL_REST more seconds. A state that cannot be
read counts as hot. The first word must be a command, not an option.

Environment (defaults): COOL_PAUSE_AT=fair  COOL_POLL=15 (seconds between readings)
  COOL_REST=60 (seconds of rest before continuing)  COOL_STATE_BIN=scripts/thermal_state

Needs: swiftc (builds scripts/thermal_state from thermal_state.swift when it is missing).
Writes: progress lines ("cool_run: ...") to stderr. Exit status 2 for a usage error.
USAGE
}
case "${1:-}" in
    -h|--help) usage; exit 0 ;;
    --state|--all-cores|--short|--timing|--boost|"") ;;
    -*) echo "cool_run: unknown option: $1 (see --help)" >&2; exit 2 ;;
esac
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
bin="${COOL_STATE_BIN:-$here/thermal_state}"
if [ ! -x "$bin" ]; then
    swiftc -O "$here/thermal_state.swift" -o "$bin" || { echo "cool_run: cannot build thermal_state" >&2; exit 2; }
fi
state() { "$bin" 2>/dev/null || echo unknown; }
rank() { case "$1" in nominal) echo 0;; fair) echo 1;; serious) echo 2;; critical) echo 3;; *) echo 9;; esac; }
if [ "${1:-}" = "--state" ]; then state; exit 0; fi
timing=0
boost=0
# What puts the command at low priority: by default also on the efficiency cores only.
polite=(taskpolicy -b nice -n 19)
# A soak: low priority, any core; only a serious state pauses it, and the rest is short.
if [ "${1:-}" = "--all-cores" ]; then
    polite=(nice -n 19); shift
    : "${COOL_PAUSE_AT:=serious}" "${COOL_REST:=15}"
fi
# A run of minutes: normal priority, any core; only a serious state pauses it, and the rest is short.
if [ "${1:-}" = "--short" ]; then
    polite=(); shift
    : "${COOL_PAUSE_AT:=serious}" "${COOL_REST:=15}"
fi
if [ "${1:-}" = "--timing" ]; then timing=1; shift; fi
if [ "${1:-}" = "--boost" ]; then boost=1; shift; fi
[ $# -ge 1 ] || { echo "cool_run: no command given (see --help)" >&2; exit 2; }

pause_at="$(rank "${COOL_PAUSE_AT:-fair}")"
poll="${COOL_POLL:-15}"
rest="${COOL_REST:-60}"
log() { echo "cool_run: $(date '+%F %T') $*" >&2; }

# wait before starting, too
while [ "$(rank "$(state)")" -ge "$pause_at" ]; do log "not cool ($(state)), waiting before start"; sleep "$poll"; done

if [ "$boost" = 1 ]; then
    exec "$@"
fi

if [ "$timing" = 1 ]; then
    # Normal priority, never paused; only note whether the Mac got hot while it ran.
    "$@" &
    pid=$!
    trap 'kill -TERM "$pid" 2>/dev/null; exit 130' INT TERM
    hot=""
    while kill -0 "$pid" 2>/dev/null; do
        st="$(state)"
        [ "$(rank "$st")" -ge "$pause_at" ] && hot="$st"
        sleep 1
    done
    wait "$pid"; status=$?
    [ -z "$hot" ] || log "WARNING: thermal state reached $hot during the run; its times are suspect"
    exit "$status"
fi

set -m
"${polite[@]+"${polite[@]}"}" "$@" &
pid=$!
trap 'kill -CONT -- -$pid 2>/dev/null; kill -TERM -- -$pid 2>/dev/null; exit 130' INT TERM

paused=0
while kill -0 "$pid" 2>/dev/null; do
    st="$(state)"; r="$(rank "$st")"
    if [ "$paused" = 0 ] && [ "$r" -ge "$pause_at" ]; then
        kill -STOP -- -$pid 2>/dev/null; paused=1; log "paused: thermal state $st"
    elif [ "$paused" = 1 ] && [ "$r" -lt "$pause_at" ]; then
        log "$st again, resting ${rest}s"; sleep "$rest"
        if [ "$(rank "$(state)")" -lt "$pause_at" ]; then kill -CONT -- -$pid 2>/dev/null; paused=0; log "resumed"; fi
    fi
    sleep "$poll"
done
wait "$pid"
