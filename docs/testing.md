# Testing in this project

How the general rules of [`rust_coding_rules.md`](rust_coding_rules.md) apply here. The test and
lint commands are in `CLAUDE.md`; the design of the tests of single crates is in
`f4x-core-test-design.md`, `f4x-def-test-design.md`, `f4x-newgame-test-design.md`, `f4x-battle-test-design.md`, `f4x-ai-test-design.md` and `f4x-client-test-design.md`.

## The shipped content

- The content is in `crates/f4x-def/content/` (`.ron`) and is loaded with
  `f4x_def::load::load_content`, the same loader and checks as the game's. Tests get it once per test
  process from `f4x_def::testdir::shipped()`; unit tests in `f4x-core/src/` from
  `world::testutil::shipped()`; the integration tests of core and master from their
  `tests/it/support.rs`.
  The client's tests use `test_app.rs` (content, texts, settings and art of spells, parsed once).
- Do not hand-build units, spells, buildings or terrains. A limit of a game in play comes from the
  game (`w.max_tile()`, `w.max_battle_side()`), not from a setting's upper bound
  (`MAX_TILE_LIMIT`, `MAX_STACK`). `scripts/imaginary_tests.py` lists the tests that make things up.
- Call units, spells, realms, races, buildings, terrains and map features by their number (`num` in
  the content), as a save does, written where it is used with the alias as a comment:
  `104 /* high_men_spearmen */`. The number is the single source of truth: no constants, helpers or
  modules that only turn a name into a number. Look the number up in the content file.
- A unit always has a real player as owner (`ecs-structure.md` 3.3).
- `scripts/shadow_tests.py` lists the tests that assert a number and read the content.
- Whether the measure of a unit's strength (the estimate of `unit_estimate.ron`, fitted to the ladder's measured ratings) matches the battles is the job of the
  duel harness (`duel.md`), not of a test.

## Content hashes

Each crate with `.ron` files has a `content.sha256` and a test that holds the files against it
(`f4x_def::content_hash`). A change made on purpose is recorded with
`python3 scripts/ron_hashes.py --update`, and the record goes in the same commit.

## Where a test lives

- `f4x-core` is the world and `f4x-master` the game: a test that needs turns to pass, replays or undo
  is a test of `f4x-master` (`tests/it/`). See `f4x-core-test-design.md`, "What core can and cannot
  use".
- The integration tests of `f4x-core` are one module per failure class and subsystem
  (`c<class>_<subsystem>.rs`, `f4x-core-test-design.md`, "Structure"); the old suite's files and where
  their needs are now: "Old tests and new" there.
- Integration tests of `f4x-core` build situations with `Command`s, `cheat_*` and the `scenario_*`
  setters of `world/access.rs` (add a `scenario_*` setter when one is missing).
  `scripts/classify_core_tests.py` lists the unit tests of core that need only the public API.
- A unit test in `f4x-core/src/` that needs a whole new game (a real map, wizards, cities) cannot
  call `new_game` (its crate sits above core): it loads one with
  `world::testutil::fresh(wizards, seed)`, a saved game in
  `crates/f4x-core/tests/saves/fresh_w<wizards>_s<seed>.save` (its generator beside it, `.rng`). The
  test `fixtures` of `f4x-newgame` keeps the files equal to what `new_game` makes; when it fails,
  refresh them with `F4X_REFRESH_FIXTURES=1 cargo test -p f4x-newgame --test it fixtures` and run the
  tests of core again (a test that then fails depends on the seed's map, which it must not: rewrite it,
  `rust_coding_rules.md`, "Any seed passes"). A test of the generators
  or of `new_game` itself lives in `f4x-newgame`.
- A test that writes files takes its folder from `f4x_def::testdir::TestDir::new("label")`
  (`f4x_core::testdir` re-exports it).

## Regression tests

`crates/f4x-master/tests/it/regression.rs`, with the prepared saves and the targets in
`tests/regression/` (`<name>.save`, `<name>.target`): an early game, a game at war and a game with
global enchantments in force. Each is loaded, played on by a fixed command list and compared with a
target of a short summary plus the checksum of the whole save (the game's version left out, so a
release does not fail them). Change a target on purpose with
`F4X_REFRESH_REGRESSION=targets cargo test -p f4x-master --test it regression` and read the git diff
of `tests/regression/` before committing; after a save format change (`SAVE_VERSION`) or a change of a
set-up rebuild the saves with `F4X_REFRESH_REGRESSION=saves` (it rewrites the targets too).

## UI tests of the client

A frame runs with no window (`src/gfx.rs`, `f4x-client-test-design.md` "Status"): `App::for_test()` turns on the
headless mode, in which every draw is recorded, the clock and the window are the test's (`gfx::headless::set_time`,
`set_screen`, `take_draws`), and textures and fonts have their real sizes and metrics. So a test can call
`app.frame(&Input::key(..))` and read `app.screen`, `app.modals` and what was drawn. The new classes of tests are in
`crates/f4x-client/src/suite/` (`support.rs` has `app()`, `frame()` and the `OPENERS` table of every screen and
prompt). A client file takes macroquad's drawing, clock and window calls from `crate::gfx`, not from the prelude:
`clippy.toml` forbids the originals. A test app keeps the player's files in a folder of its own (`App::player_dir`).
The suite has one module per class of `f4x-client-test-design.md` (`c1_control` to `c13_time`); the text classes
are `f4x-lang/tests/it/render.rs` and `f4x-client/tests/it/args.rs`. Three of them run long in the deep cut
(`F4X_DEEP=1`: `c1_control` with the art, about four minutes; `c3_command` and `c13_time`, about two each); the art
tests use the author's local `assets-local/art` and print `SKIPPED` where it is not there.

The older seams: `App::for_test()` (`test_app.rs`: the shipped content and a new game, no art),
`Input::key(..)` and `Input::click(..)` build one frame by hand, `frame::window_size()` gives tests a
fixed window, and `App::modals` shows which prompts are open. To test a prompt, split its `frame` into
the part that draws and asks (`confirmation_box`, `notify2_box`, which need a window) and a method
that takes the answer, such as `QuitAsk::answered`; call it with `None`, `Some(false)` and
`Some(true)` and check what stays open and what the app did. A key or click is handed to the pure
answer function (`Input::dismisses`, `ui::hit`). Examples:
`the_human_who_loses_units_fleeing_gets_the_notice` (`fled_notice.rs`),
`yes_to_the_quit_question_quits_and_no_does_not` (`menu_screen.rs`), the answer tests of
`sell_prompt.rs`.

## Ignored tests

Tests that play whole games are too slow for the normal run and carry `#[ignore]`. Run them when what they
cover changes:

- `crates/f4x-ai/tests/it/c9_capability.rs`, the AI's whole-game capabilities (`f4x-ai-test-design.md`,
  class 9): `cargo test -p f4x-ai --test it c9_ -- --ignored`, when the AI changes. Each asserts that the
  capability happens within a bound read from the game:
  - `scouts_find_far_more_of_the_map_than_the_garrison_walks`: more than twice the squares seen at the start;
  - `a_wizard_that_knows_the_spell_of_mastery_casts_it_and_wins`: the game ends with its Spell of Mastery;
  - `a_wizard_that_knows_earth_lore_casts_it_and_sees_far_more`: more than half of the spell's block
    (`earth_lore_width` by `earth_lore_height`) above the same game without it;
  - `a_wizard_alone_on_an_island_builds_a_ship_and_finds_the_world`: a unit lands on other land of its plane,
    in the game of the first ten with the smallest home land of its own.

## The deep run's time

The deep run (`scripts/test_deep.sh`) took 44.6 minutes on 11 December 2026 with 12,650 s of processor time on ten
cores: half the cores were idle, a sweep ran its cases one after another to the end, and the AI tests played their
games twice (a lock taken as dead, `KNOWLEDGE.md`). What keeps it short:

- **A sweep whose cases stand alone runs them on every core** with `f4x_def::testdir::par_map`: each case has its own
  world or battle and its own dice, the results come back in the order of the cases, and the first failing case in
  that order is the one reported. Cases that draw from one shared generator draw in the loop's order and run the rest
  in parallel (`c6_persist::a_battle_saved_at_any_point...`).
- **The longest tests start first**: `.config/nextest.toml` gives them a priority, so the run does not end with one
  long test started last. A test that grows long in the deep run joins a group there.
- **The floor is one game of the AI's cut**: `c4_persist::a_game_saved_and_loaded_every_round...` takes 571 s with the
  machine to itself; the whole run cannot be shorter.

## Soaks and AI comparisons

Soaks are `f4x-tools soak`, started through `scripts/cool_run.sh --all-cores` with at most 8 jobs. A change of the
AI is measured by playing the same seed and settings with the old AI, then again with the new AI in
some (not all) of the seats (`scripts/ai_battle.py`, `ai-design.md` section 11), and comparing games won,
cities founded and conquered, land explored, sites and nodes held, and spells researched and cast.

## Reviews

`archive/test-review-log.md` lists the files whose tests were reviewed.
