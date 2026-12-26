# Fantasy 4X

A Master of Magic-style 4X game in Rust (see `README.md`; design in `docs/design.md`).

**Version: 0.2.0** (the one number is `[workspace.package] version` in `Cargo.toml`; a test keeps this line,
the README and `docs/ecs-structure.md` equal to it).


## Where things are

The crates and who may depend on whom: `docs/design.md` section 2. The world (`f4x-core`) says what is in the game and what can be done; the game (`f4x-master`) advances time (`docs/turn-structure.md` section 10). The state model: `docs/ecs-structure.md`. Lessons: `docs/KNOWLEDGE.md`.

## Commands

- **Test:** `cargo test --workspace --lib --bins --tests` (skips the examples and doctests, which only cost build time; skips the slow AI capability tests and never runs soaks; run those only when asked: `cargo test -p f4x-ai --test it c9_ -- --ignored`, `cargo test --manifest-path tools/f4x-learn/Cargo.toml --test it mirror -- --ignored` (the learning tool is a workspace of its own and does not compile today, task 860), `f4x-tools soak`). The integration tests of a crate are one binary, `tests/it/main.rs` with a `mod` per file, so a crate links one test program, not one per file.
- **Deep tests:** the normal run tries the ends of a range and its default; `scripts/test_deep.sh` (`F4X_DEEP=1`) tries every value, every world, every damage, to find where something breaks (minutes), and `scripts/test_deep.sh --mutants CRATE FILE...` runs cargo-mutants (hours). A test that sweeps takes its values from `f4x_def::testdir::{deep, spread, sample}` (`docs/f4x-core-test-design.md`, "Normal and deep runs"); a failure message of such a test says to rerun deep.
- **Test with nextest:** `cargo nextest run --workspace` runs every test as its own process in parallel (about 2150 tests in a few seconds; the slow ones are skipped as above; nextest does not run doctests).
- **Test on a changed game:** `python3 scripts/test_modded.py` (two minutes) runs the suite with a test mod over the content; what fails only there assumes a setting (`docs/testing.md`, "The changed game"). Run it after adding tests or changing content.
- **Test what changed:** `python3 scripts/test_changed.py` while working (`--dry-run` shows the plan); the full suite (`cargo test --workspace` or nextest) once the code or content of a change is final; a commit made after a green full run, with only docs or notes changed since, needs no new run.
- **Soaks and other long runs** go through `scripts/cool_run.sh COMMAND...` (low priority, paused while the Mac is hot, `docs/learning-ai.md` section 3). Soaks use every core with at most 10 jobs: `scripts/cool_run.sh --all-cores target/release/f4x-tools soak --jobs 10 ...`; other runs of hours use the plain mode (efficiency cores) with at most 4 jobs; a single run of minutes (a deep test, one slow test) uses `scripts/cool_run.sh --short`. `scripts/ai_battle.py` does it by itself.
- **Lint/format:** `cargo fmt --all` and `cargo clippy --workspace --all-targets` (as in CI; `--tests` alone does not see the main code of the client, the setup and the tools)
- **Scripts:** `scripts/` (table in `docs/scripts.md`)

## Conventions

For js, py and bash scripts, follow [`docs/scripting_guidelines.md`](docs/scripting_guidelines.md); read it before writing, changing or running a script (every script has `--help`, and `--help` never runs it).

Refer to `docs/ecs-structure.md`

- **Game rules live in `docs/design.md`** and the topic docs it lists, not here. In particular, read
  design.md section 8 before touching anything the AI decides: the rules treat the AI like a human.

- **Rust and testing rules** (safe coding, error handling, testing on the actual data and rules,
  error handling and quality of tests) are in `docs/rust_coding_rules.md`; follow them when writing or
  changing code and tests. That doc is general: it names nothing of this project, so what is particular
  to this project's tests goes into `docs/testing.md`. A test never carries a game rule of its own (a
  limit, a count, a price): it reads it from the game (`w.max_tile()`, the shipped content);
  `scripts/imaginary_tests.py` flags the offenders. The settings define the game, not the tests: the only check of
  a setting itself is its range, a row in `crates/f4x-def/content/limits.ron` (the AI's levers:
  `limits_ai.ron` beside it; the client's tables: `crates/f4x-client/content/limits.ron`) that one test per crate reads
  (`docs/testing.md`, "The limits of the settings").

- **The `.ron` content is hash-guarded**: each crate with `.ron` files has a `content.sha256` and a test
  that fails when a file differs. After a change of content made on purpose, run
  `python3 scripts/ron_hashes.py --update` and commit the record with it. Never update the record to
  silence the test without knowing who changed the file.
  A change of game behaviour (content or code) also moves the pinned digests of the scripted plays
  (`crates/f4x-core/tests/pins/core_drift.txt`, `crates/f4x-master/tests/pins/drift.txt`,
  `crates/f4x-battle/tests/pins/battle_drift.txt`, `crates/f4x-ai/tests/pins/ai_drift.txt`): the failure names
  the fields that moved and the command that refreshes that file; if the move is meant, run it
  (`F4X_REFRESH_PINS=1 cargo test ...`, `docs/f4x-core-test-design.md` class 8) and review the diff.
  `scripts/refresh_records.sh` refreshes all of these records at once and says which pin fields moved.

- **The three content rules**, without exception:
  1. A content thing has one numeric identifier, written in the data, and it is the single source of truth: everything that refers to the thing (content, mods, art, text, code) uses that number, with the name only as a comment.
  2. All of the setting is defined in setting files.
  3. Game code and tests assume nothing about what the settings are; they read the setting files. No count (races, retorts, ...), list, range or order is written into code: the number of races is what the files hold.

- **Names are singular** for modules, files and types of an entity or a concept (`unit`, `lair`,
  `item`, `UnitView`), also in the other crates. Plural stays for `Vec` fields, registries and `.ron`
  files (`Rules.units`, `units.ron`).
  
- **Player-facing text is never hardcoded**: it is a key in `crates/f4x-client/content/text/en/*.ron` (`docs/text.md`),
  with count, plural and gender forms. A new message adds its key there in the same change. The goal is to support localization.

- **Project lessons** (non-obvious findings of the rework) are in `docs/KNOWLEDGE.md`; add to it when you
  find something like that.

- **Always check what scripts exist** before writing a new one or doing a repetitive job by hand:
  read `docs/scripts.md` (the table of every script in `scripts/`) and list `scripts/`.

- **Log every script in `docs/scripts.md`**, a table with the script's name and what it does. Add the
  row in the same change that adds or changes the script.
