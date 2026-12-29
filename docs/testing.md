# Testing in this project

How `rust_coding_rules.md` applies here. Commands: `CLAUDE.md`. Test design per crate:
`f4x-{core,def,newgame,battle,ai,client}-test-design.md`.

## The shipped content

- Tests load the real content with the game's loader: `f4x_def::testdir::shipped()`,
  `world::testutil::shipped()` in core, `tests/it/support.rs`, the client's `test_app.rs`.
- A mod's game is `f4x_def::testdir::modded("warlord")` (`support::with_mod` in core and newgame). It, the shipped
  content and the saved new games (`testutil::fresh`, `fresh_mod`) are read once a process, and each test gets a world
  of its own: load none of them by hand. A test leaves no static or environment variable changed, since `test_all.py`
  runs the tests of a crate in one process.
- `Content` and `Rules` are not `Clone`. Read them through the shared handle (`w.content()`, `shipped()`; a `clone`
  of it copies nothing); only a test that changes the content takes `copy_to_change()`.
- Do not hand-build units, spells, buildings or terrain. Limits of a game in play come from the game
  (`w.max_tile()`, `w.max_battle_side()`), not from a setting's upper bound.
- Refer to things by number with the alias as a comment (`104 /* high_men_spearmen */`); no name-to-number
  constants.
- A unit always has a real owner.
- Finders: `scripts/imaginary_tests.py`, `scripts/shadow_tests.py`.
- Whether the unit strength estimate matches the battles is checked by the duel harness (`combat.md` 11), not
  by tests.

## The changed game

`python3 scripts/test_modded.py` runs the suite with a test mod (`crates/f4x-def/tests/mods/shifted`) over the
shipped content: other numbers for the units, buildings, spells and rules the tests use most, a race, retorts, spells
and wizards fewer, parked rows switched on. A test that fails there and passes in the normal run assumes a setting.
Run it after adding tests or changing content. How to write a test that holds in both:

- Read the number from the content, or compare with what the same call gives without the change under test.
- Say how many moves a unit has (`testworld::set_moves`, `scenario_set_moves_left`) when a way must take longer than a
  turn; take the slowest unit (`testworld::slowest_soldier`) when it must take several.
- Pick content by what it does (a global enchantment, a retort that gives fame), not from a list of numbers.
- Do not lean on the wizard, city or square a seed happens to give: search for one that shows the effect, or set it up.

The test mod is hand-written. Widen it when a kind of assumption gets past it, and update `content.sha256`.

## The limits of the settings

`crates/f4x-def/content/limits.ron` holds, for every number of the content of `f4x-def`, the least and the greatest
value it may have: what the game can take, not what plays well. A row names the files, the way to the number inside a
record (`city.area_radius`; `*` for any letters of a name, `**` for any number of names, `.0` and `.1` for the parts of a
pair) and the two ends. Of the rows that fit a number the last one counts, so the general rows come first.

- One reader, `f4x_def::load::limit`. The loader refuses content, a mod's too, with a number outside its limits. The
  options of a new game, saved games and setting sets use the same rows
  (`GameSettings::range_of`). The file is built into the program, so no mod changes it.
- One test, `crates/f4x-def/tests/it/c14_limits.rs`: every number has limits and is inside them, and every row is about
  a number there is. Do not write a test for the range of a single setting, nor a range check in code: add a row.
- What depends on a second setting (opponents and the most there may be, a list that rises, a reference to another
  row) is no range. The loader checks it, and `c1_content.rs` tests that the loader does.

The levers of the AI (`ai_strategy.ron`, `ai_battle.ron`) have their limits beside them in
`crates/f4x-ai/content/limits.ron`. `f4x_ai::setting` checks the levers when they load, a mod's too, and an override
from the environment; the one test of their values is `crates/f4x-ai/tests/it/limit.rs`.

The client's own tables (`client_settings.ron`, the pictures, the help areas) have their limits in
`crates/f4x-client/content/limits.ron`, with the same rows and the same reader; `crates/f4x-client/src/limit.rs` checks
each table when it loads, a mod's too, and holds the one test of their values.

A new number in a setting file needs a row only when the general ones do not fit it.

## Content hashes

Each crate with `.ron` files has `content.sha256`; after an intended change run
`python3 scripts/ron_hashes.py --update` and commit the record with it.

## Where a test lives

- Turns, replays and undo are tests of `f4x-master`; a new game's generation belongs to `f4x-newgame`.
- Core integration tests are one module per failure class and subsystem, building situations with `Command`s,
  `cheat_*` and `scenario_*` setters. A core unit test needing a whole game loads
  `world::testutil::fresh(wizards, seed)`; refresh the fixtures with
  `F4X_REFRESH_FIXTURES=1 cargo test -p f4x-newgame --test it fixtures`.
- Temporary files: `f4x_def::testdir::TestDir::new("label")`.

## Regression tests

`crates/f4x-master/tests/it/regression.rs` loads saves from `tests/regression/`, plays them and compares a
summary and checksum. Refresh targets with `F4X_REFRESH_REGRESSION=targets`, or saves and targets (after a
`SAVE_VERSION` or set-up change) with `=saves`; review the diff.

## UI tests of the client

`App::for_test()` runs headless: draws are recorded, clock and window are the test's
(`gfx::headless::{set_time, set_screen, take_draws}`). A test calls `app.frame(&Input::key(..))` and reads
`app.screen`, `app.modals` and the draws. Client files take macroquad's drawing, clock and window calls from
`crate::gfx` (`clippy.toml` forbids the originals). The suite is `crates/f4x-client/src/suite/`
(`support.rs` has `app()`, `frame()`, `OPENERS`); art tests print `SKIPPED` without `assets-local/art`.
Test a prompt by splitting its `frame` into drawing and an answer method, called with `None`,
`Some(false)`, `Some(true)`.

## Ignored tests

Whole-game tests carry `#[ignore]`: the AI capability tests (`cargo test -p f4x-ai --test it c9_ -- --ignored`,
when the AI changes). The learning tool's (`cargo test --manifest-path tools/f4x-learn/Cargo.toml --test it mirror --
--ignored`) wait for task 860: the tool does not compile today.

## Which run to use

- `scripts/test_all.py` runs each test program as one process, `cargo nextest run` each test as its own. Use nextest
  for a filter, a single test, or a test that fails only beside others.
- `cargo test --workspace --lib --bins --tests` runs the same tests, a crate at a time. None of these runs doctests.
- The integration tests of a crate are one program, `tests/it/main.rs` with a `mod` per file, so a crate links once.
- A commit made after a green full run, with only docs or notes changed since, needs no new run.
- `cargo clippy --tests` alone does not see the main code of the client, the setup and the tools: use `--all-targets`.

## The deep run's time

About 20 minutes on a cool machine with nothing beside it (`scripts/test_deep.sh`; the last whole run took 1142 s). The
longest are the play with every mod (590 s in the run), the client's two sweeps of `c1_control` (534 and 503 s) and the
replay of the shared games (`c1_seat::the_games_are_their_commands`, 521 s, 340 s of it the wait for the play). Every
core is busy nearly all the time: starting the longest tests first gave the same 1142 s, so only less work makes the
run shorter. Independent sweep cases use `f4x_def::testdir::par_map`; long tests get a priority in
`.config/nextest.toml`.

## Soaks and AI comparisons

`f4x-tools soak` via `scripts/cool_run.sh --all-cores`, at most 10 jobs. An AI change is measured by the same
seeds with the old AI and then the new AI in some seats (`scripts/ai_battle.py`, `ai-design.md` 11): games won,
cities, land explored, sites held, spells.

## Mutation testing

```
cargo mutants -p CRATE --jobs 4 --minimum-test-timeout 60 --output OUT -- --lib --bins --tests
```

through `scripts/cool_run.sh`. Method:

- Mutants run in file order: sample with `--shard K/N --sharding round-robin`, or `--file` / `--re`.
- Only the mutated crate's tests run; check a miss in a lower crate with `--test-workspace=true` (about
  10 minutes a mutant: one job, `--timeout 1800`, quiet machine).
- `scripts/test_deep.sh --mutants` cannot run `f4x-client` (no `testutil` feature).
- Equivalent mutants go in `.cargo/mutants.toml` with the reason.
- A mutant put in by hand: after restoring the file, `touch` it, or cargo keeps the mutated build.
- Not worth a test: draw arithmetic, `main`/window code, balance formulas (a test would copy them), unit
  ratings.

### Equivalent mutants
`.cargo/mutants.toml` lists those excludable by name, with reasons.
