# Fantasy 4X

A Master of Magic-style 4X game in Rust.

**Version: 0.2.0** (set in `Cargo.toml`; a test keeps this line equal to it)

## Where things are

- Game rules and the crates: `docs/design.md` and the topic docs it lists. Read its section 8 before touching anything
  the AI decides: the rules treat the AI like a human.
- State model: `docs/ecs-structure.md`. Turn structure: `docs/turn-structure.md`.
- The world (`f4x-core`) says what is in the game and what can be done; the game (`f4x-master`) advances time.
- Testing: `docs/testing.md`. Scripts: `docs/scripts.md`.
- Project lessons: `docs/KNOWLEDGE.md`; add non-obvious findings there.

## Commands

- **Test what changed**, while working: `python3 scripts/test_changed.py`
- **Everything the change can reach**, once it is final: `python3 scripts/test_changed.py --slow`. It runs the changed
  crates and those that depend on them; do not run the others
- **One test or a filter:** `cargo nextest run`
- **On a changed game**, after adding tests or changing content: `python3 scripts/test_modded.py`
- **Deep tests** (`scripts/test_deep.sh`), `#[ignore]`d tests and soaks: only when asked
- **Long runs** go through `scripts/cool_run.sh`: soaks with `--all-cores` and at most 10 jobs, runs of hours in the
  plain mode with at most 4 jobs, a single run of minutes with `--short`
- **Lint and format:** `cargo clippy --workspace --all-targets` and `cargo fmt --all`

## Conventions

- **Rust and tests:** follow `docs/rust_coding_rules.md` (general; names nothing of this project) and `docs/testing.md`.
  A test never carries a game rule of its own (a limit, a count, a price): it reads it from the game.
- **Scripts:** follow `docs/scripting_guidelines.md`. Check `docs/scripts.md` before writing one or doing a repetitive
  job by hand, and update its table in the same change.
- **The three content rules**, without exception:
  1. A content thing has one numeric identifier, written in the data, and it is the single source of truth: everything
     that refers to the thing (content, mods, art, text, code) uses that number, with the name only as a comment.
  2. All of the setting is defined in setting files.
  3. Game code and tests assume nothing about what the settings are; they read the setting files. No count, list,
     range or order is written into code.
- **Hashes and pins:** after an intended change of content or behaviour run `scripts/refresh_records.sh`, review the
  diff and commit the records with the change. Never refresh them only to silence a test.
- **Names are singular** for modules, files and types; plural for `Vec` fields, registries and `.ron` files.
- **Player-facing text is never hardcoded:** it is a key in `crates/f4x-client/content/text/en/*.ron` (`docs/text.md`),
  added in the same change.
