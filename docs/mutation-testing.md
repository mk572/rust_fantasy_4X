# Mutation testing: runs and improvements

Task 755 (the runs) and task 995 (closing the gaps found). `cargo-mutants` 27.1.0 (installed). The runs change
nothing in the game's code; what they find is closed with tests (and `.cargo/mutants.toml` for the equivalent
mutants). The one change to `src` for a test is `World::scenario_set_weapon_quality`, a setter for scenarios.

**Where things stand (13 December 2026).**

| Part | State |
|---|---|
| Night run of 12 December (first files of each crate) | Closed, task 995 (`docs/TASKS-DONE.md`) |
| `f4x-client` (10 logic files, 359 mutants) | Closed by decision: 3 hall-of-fame mutants killed; 26 of `language.rs` left, task 1015 |
| `f4x-core`, a hundredth spread over every file (114 mutants, 48 missed) | Read and closed: killed by 28 new tests (six batches), equivalent (in `.cargo/mutants.toml` or listed), dead code (`near_city_of`) or not tested by rule; one left open on purpose (`event_victim`) |
| `f4x-core` against the whole workspace's tests | Cut after 12 of 122 mutants (10 minutes each); the 9 misses are all dealt with |
| The rest of `f4x-core` (the other 99%), `f4x-master`, `f4x-ai`, `f4x-battle`, `f4x-def` | Not run again: shard it (method findings 13 and 19) |

## How a run is made

```
cargo mutants -p CRATE --jobs 4 --minimum-test-timeout 60 --output OUT -- --lib --bins --tests
```

through `scripts/cool_run.sh` (plain mode, efficiency cores, as the overnight rule says) and `timeout` for a
time slice per crate. A crate with no library target takes `--bins --tests`. `--features testutil` is not
needed (every baseline passed without it). Ignored (slow) tests do not run. The run copies the source
tree per job and builds it from scratch: **the first build costs 5 to 7 minutes in plain mode** (the baseline,
`f4x-core` 413 s, `f4x-def` 449 s, `f4x-client` 450 s), and each mutant of a big crate then costs a rebuild
of the crate and the test run (`f4x-core` and `f4x-ai` tests take 113 to 120 s in plain mode, `f4x-master`
113 s).

Two things learned that decide how a later run is made:

* **cargo-mutants 27.1.0 did not shuffle**: the mutants run in file order, so a time slice covers the first
  files of a crate, not a random sample. A later run picks its sample with `--shard K/N --sharding round-robin`
  (an even spread over every file) or names files with `--file` / `--re` (`~/projects/KNOWLEDGE_BASE.md`, 5
  December 2026).
* **A mutant is tested by the tests of its own crate only** (the default of `-p`). A rule of `f4x-def` or
  `f4x-core` that only the tests of a crate above it catch shows as *missed* here. Check a missed mutant of a
  lower crate against `--test-workspace=true` before writing a test for it.

## The run of 12 December 2026 (02:21 to 08:47, one night)

A first look, not the end of the task: **539 of about 51,000 mutants** (1%), and only the first file or two of
each crate. The slices were 40 min (`f4x-battle`) to 8 min; `f4x-core` managed 36 mutants in 75 minutes because
every one of them rebuilds the largest crate and then runs its 2-minute tests.

| Crate | Mutants in all | Tested | Caught | Missed | Timed out | Unviable | Files reached |
|---|---|---|---|---|---|---|---|
| `f4x-battle` | 4117 | 136 | 121 | 5 | 8 | 2 | `attack.rs` |
| `f4x-def` | 2053 | 11 | 10 | 1 | 0 | 0 | `content_hash.rs`, `content.rs` |
| `f4x-core` | 11306 | 36 | 29 | 7 | 0 | 0 | `check.rs` |
| `f4x-ai` | 6655 | 35 | 26 | 6 | 0 | 3 | `lib.rs` |
| `f4x-master` | 432 | 6 | 0 | 2 | 0 | 4 | `lib.rs` |
| `f4x-newgame` | 1522 | 76 | 75 | 0 | 1 | 0 | `computer_wizard.rs` |
| `f4x-setup` | 212 | 22 | 8 | 12 | 0 | 2 | `flow.rs`, `main.rs` |
| `f4x-lang` | 243 | 21 | 12 | 3 | 0 | 6 | `names.rs` |
| `f4x-console` | 650 | 21 | 15 | 3 | 0 | 3 | `lib.rs` |
| `f4x-tools` | 2371 | 61 | 0 | 61 | 0 | 0 | `main.rs` |
| `f4x-client` | 21693 | 65 | 4 | 57 | 0 | 4 | `action_button_art.rs`, `main.rs` |
| `f4x-extract` (`crates/f4x-client/extract`) | 1953 | 49 | 22 | 25 | 0 | 2 | `accent.rs`, `main.rs` |

A timed-out mutant counts as found (the tests hang on it). Raw results of the run: `target/mutants-755/CRATE/mutants.out/`
(`missed.txt`, `caught.txt`, `timeout.txt`, `unviable.txt`; `target/` is not committed), the driver
`target/mutants-755/run.sh`, the log `run.log`.

## The run of 13 December 2026 (client logic files, a hundredth of core)

Driver `target/mutants-755b/run.sh` (4 jobs, plain `cool_run.sh`, the crate's own tests). `scripts/test_deep.sh --mutants`
cannot run the client: it passes `--features testutil` and `f4x-client` has no such feature, so the baseline fails.

| Crate | What | Tested | Caught | Missed | Timed out | Unviable |
|---|---|---|---|---|---|---|
| `f4x-client` | `scroll`, `preferences`, `hall_of_fame`, `hotkeys`, `startup`, `modal`, `input`, `language`, `player_files`, `client_settings` (359 mutants, 6 h) | 359 | 226 | 88 | 2 | 43 |
| `f4x-core` | `--shard 0/100 --sharding round-robin`: a hundredth spread over every file (5 h) | 114 | 53 | 48 | 0 | 13 |

**Client, closed.** The 88 missed and 2 timed-out mutants were controls and lists with no test of their own. New tests:
the modifier keys, `down`, `pressed_moving`, `uses_key` and the labels of `hotkeys.rs`; `any_key_pressed`; the modal
stack's `has`, `remove`, `music` and defaults; the preferences toggle and the art-scale check on load; `mod_dirs_for`
(`c8_start`); and `suite/c1_lists.rs` for the language box (a click on each row's words chooses it and closes the box,
rows in order and one line apart, Escape and Cancel close it) and the hall of fame (rank, name, score and share in order,
a row apart, each of Escape, Enter and a click leaves). A rerun of those 90 mutants against the new tests: 54 caught,
2 timed out, 29 missed; the 3 missed ones of the hall of fame were killed by a stronger test written after the run
started (checked by mutating the lines by hand, then restoring them).

**Client, left by decision (29 missed in the rerun, 26 in `language.rs`).** They are the arithmetic of where the language
box puts its background picture, its rows and its Cancel button (`language.rs` 160 to 194), and the colour of the lit row
(`||`, `==` at 172). Rows, hit rectangles and the drawn words share one `row_y`, so a click on the drawn words always hits
whatever the sums say; only a picture of the screen with the local art could see them, and the draw calls of the client
are left untested (task 995). `Input::read` needs a real window. `open_test_hall_of_fame` is a table of made-up entries for
the screenshot flags. All three are not worth a test.

**Core, the sample read and part of it closed.** 48 of 114 missed (a hundredth is a sample, not the crate). The list, by
file: `diplomacy/mod.rs` (`set_status`, `Proposal::concerns`), `diplomacy/trade.rs` (`veteran_cost`, `delivery_square`),
`map/mod.rs` (`distance_sq`, `find_road_nets`), `item` (`modifiers`, `crafting::cost`), `unit` (`compute_power`,
`remove_units_without_hit_points`, `step_entry`, `OrderEnd::key`, `send_on`, `sail_marooned`), `world` (`on_map`,
`unit_is_idle`, `score`, `is_zero_u8`), `world_event` (`victim_weights`, `event_victim`), `city` (`building_score`,
`Focus::name`, `ranked_units`, `fame_change`, `city_rebels`, `landmasses`), `feature` (`reroll_hoard`, `fill_hoard`,
`spell_shows_units`), `player` (`item_chance`, `release_order`, `is_rival_wizard`, `city_curses_by`, `road_possible`,
`explored_share`, `retorts`, `has_gate`), `spell` (`ward_turns_away`, `any_global_effect`, `near_city_of`), `threat`
(`monster_first_turn`, `sea_raid_landing`), `wizard` (`mastery_turns`, `banish`, `blight_power`, `start_cast`,
`research_pool`).

*The check against the whole workspace's tests* (`target/mutants-755b/core_ws2.sh`, one job, `--test-workspace=true`,
timeout 1800 s) was cut after 12 of the 122 mutants it matched: a mutant takes about 10 minutes (80 s build, 500 s of
the workspace's tests), 19 hours for the rest. The first try, 4 jobs and a 614 s limit, put the load at 47 on 10 cores
and timed out 8 of its first 12: a timeout of a loaded machine is no result, so the limit and the jobs are set for a
quiet machine (do not run a deep test next to it). Of the 12: 3 caught, 9 missed, 0 timed out. The 9 misses:
`Proposal::concerns`, `Item::from_def` (`spell_save`), `ItemView::modifiers`, `World::on_map` (twice) and
`victim_weights` (twice) are now killed by tests (below); `find_road_nets` (`%` to `+`) is equivalent (the `x` it
computes is only used inside `rem_euclid(w)`, which `+ w` does not change; listed in `.cargo/mutants.toml`); the second
`victim_weights` one (`any(|&w| w > 0)` to `>=`) is equivalent too (the loop runs only while the sum is above
`weight_most`, so some weight is above 0; it has the same description as the real one at the sum, so it cannot be
listed); `FastHasher::write_isize` (`with ()`) is unchecked (probably nothing is hashed as an `isize`).

*New core tests* (each checked by putting its mutant into the source by hand, then restoring it):
`c9_map` (`distance_sq` across the seam, road networks across the seam, `landmasses`), `c9_order` (`unit_is_idle`
with an order, `OrderEnd::key`), `c4_persist` (a weapon quality survives a save, for `is_zero_u8`; it needed
`World::scenario_set_weapon_quality`), `c9_world` (`save_location` on the edges of the map and in the slots,
an off-map move is refused), `c9_item` (`from_def` keeps the spell bonuses, a hero's item bonus shows in its stats),
`c9_event` (weights that add up to `weight_most` are not halved), `c9_diplomacy` (a defeated wizard's proposals lapse and
the others stay, banish at the skill the rules ask for and one below).

*Second batch of tests* (the same check by hand): `c9_player` (`is_rival_wizard`, `explored_share`, `Mirror::retorts`),
`c9_city` (`has_gate` and `city_curses_by` of a player's city), `c9_map` (`road_possible`), `c9_spell_global`
(`any_global_effect`). Found equivalent or not worth a test: `monster_first_turn -> 1` (with it the first raid of a
quiet world comes at round 78 to 123, past the latest first turn the setting allows, 50, so no setting can show it);
`World::start_cast` (a convenience for tests, `testutil` and the console's tests: the game goes through
`start_cast_with`).

*Third batch*: `c9_diplomacy` (`war_gain` counts from the day a war began, started straight from a pact or by a
declaration, and a repeated war treaty does not start it afresh: kills `set_status`'s `==` to `!=` and the lost
`war_age.is_none()`), `c9_spell_global` (Just Cause calms each city of its keeper by one rebel and no other: kills
`city_rebels`' `+=` to `*=`).

*Fourth batch*: `c9_city` (`Focus::name` found again by `Focus::parse`), `c9_spell_strike` (the blight a Great Wasting
keeper works adds its squares to the power base: kills `WorldIncome::blight_power -> 0`), `c9_spell_city` (a Spell Ward
turns away a rival's square spell on the keeper's city and never the keeper's own: kills the `!=` of the Tile arm of
`ward_turns_away`), `c9_diplomacy` (`delivery_square`: the receiver's nearest city on the gift's plane first),
`c9_feature` (a hoard's coins and items come in tens and an item is worth `item_min` or more: tests `fill_hoard`, not
the `reroll_hoard` that the mutant is in). Found dead: `World::near_city_of` is reached only through
`pick_squares(.., spare_cities = true)`, and both callers pass `false`; the parameter and the function could go (a
design call, not done). Still not shown by any test: `event_victim` (`total < 1` to `<= 1`: it differs only when the wizards' weights add up
to exactly 1, and the weights come from the astrology scores (power base, upkeep, spells known), which no setup sets
to a number: left open on purpose).

*Sixth batch*, inline tests (`#[cfg(test)]` in the file of a private function, where no public road leads to it):
`feature/lair.rs` (`reroll_hoard`: tens, items of `item_min` or more, items within the value), `wizard/sheet.rs`
(`research_pool` with the arcane cap at 0 and at what is on offer: kills `cap > 0` and `arcane_on_offer >= cap`),
`city/autobuild.rs` (`building_score`: a food building counts double for a starving city and one at its limit: kills
`||` to `&&`), `feature/entity.rs` (`spell_shows_units`: Nature's Eye over the seam of the map, none far away: kills
`dx > w / 2` to `==`), `unit/transport.rs` (`sail_marooned`: a ship sails only as far as its moves in a turn: kills
`left -= cost` to `+=`). Each was put into the source by hand and failed the test.

*Fifth batch*: `c9_threat` (sea raids over many games, so that the dice reach the whole coast list: an index past
its end panics; kills `sea_raid_landing`'s `-` to `/`), `c9_city` (the exploration focus keeps a third of the cities in
engineers, other focuses a quarter: kills `ranked_units`' `exp > 0.0`), `c9_task_walk` (a march to the other plane is
tagged as waiting for a way between planes; kills `send_on`'s `!=`). A single-unit `WalkTasks` that is refused
is rolled back whole, so the tag a refused walk sets is kept only by a check (`Check::Missions`) or a turn.

*Left from the 48*, to read by hand or to rerun on the new tests: the 25 or so of the "depends on the workspace" group
(`set_status`, `start_cast`, `retorts`, `PlayerView` accessors, `delivery_square`, `ward_turns_away`, `near_city_of`,
`send_on`, `city_rebels`, `spell_shows_units`, `sail_marooned`, `sea_raid_landing`, `reroll_hoard`, `building_score`,
`ranked_units`, `research_pool`); `Focus::name` (no public use to test against); `event_victim`
(`total < 1`, private, reached only through a whole event); `step_entry` (`||` to `&&`, probably equivalent: `World::apply`
refuses an off-map move before it is reached). Not tested by rule: `compute_power` (no tests on unit ratings), and
the balance formulas `fame_change`, `veteran_cost`, `crafting::cost`, `mastery_turns`, `item_chance`, `release_order`
(a test would copy the formula); `fill_hoard` (`guard` is a safety cap, equivalent).

## Improvements found

Sorted by what the missed mutants hide. **Status** is task 995's, 12 December 2026: every closed item was
checked by running the mutants it names again against the new test (`--re` on the mutant, the crate's own
tests; a line-number filter also matched a few neighbours, which are listed under "Found on the way").

### A. A rule with no test

| # | Where | Status |
|---|---|---|
| 1 | `f4x-core/src/check.rs` `world_problems` (7 missed) | **Closed.** Tests in `check.rs`: a world with no map and no unit; a unit on the first square past each edge is found and one on the edge is not; an owner the world does not list; exactly the sanity limit of units on a square is no problem; a vault item, a hero's item, an item being crafted and one on offer are no problem. Left: `check.rs:73` (`most > 0` to `>=` in "unit-dead") is equivalent as long as no unit has 0 hit points at most. |
| 2 | `f4x-ai/src/lib.rs`: `last_order`, `Ai::feeling`, the refused-move detail | **Closed.** `c8_diplomacy.rs`: a feeling that was set is the one read and moves no other; the last order is the answer just sent. `send_tests`: a step into the sea is refused with the square in its detail. |
| 3 | `f4x-master/src/lib.rs`: `defers_fights`, the `FlowError` text | **Closed** in `tests/it/turn.rs`. |
| 4 | `f4x-lang/src/names.rs` `word_table` | **Closed**: a word comes from the language, then the fallback, and a missing one is its key. |
| 5 | `f4x-console/src/lib.rs`: `Mode::name`, `Reply::text` | **Closed** in `tests.rs`. |
| 6 | `f4x-battle`: `level_in`, `shut_by_walls`, `vortex_move`, `carve_river`, `first_decks`, `all_gone`/`all_drained` | **Closed, but for the generator.** `all_gone`/`all_drained` in `c13_attack.rs`; a walker that leaves by the gate may not walk on round the outside of a standing wall or corner (`c13_map.rs`). Left, by decision: `carve_river` and `first_decks` (the generator's wiggle and a placement score: only a property of the whole map could see them, and a test that pins the map is a test of the seed). The first note was: `level_in`: Crusade (not the undead, not the foe), Heroism and Warlord in `c9_facts.rs` (left: `level < lifted` to `<=`, equivalent). Open: `vortex_move` (`lost.points > 0` to `>=`: needs a hit of a vortex that deals nothing); `carve_river` and `first_decks` (generator arithmetic: only a property of the whole map could see it); `shut_by_walls` (`!self.has_wall(site)`): `steps_off_a_wall` also stops a walker leaving by a standing wall, so the guard may be redundant: confirm, then delete or keep with a comment. |
| 7 | `f4x-def/src/content.rs` `as_loaded` | **Closed** in `c8_setting.rs`. |

### B. Entry points nobody tests

| # | Where | Status |
|---|---|---|
| 8 | `f4x-setup`: `parse` (every flag), `flow::target` | **Closed** (unit tests in `main.rs` and `flow.rs`). Open: `run` and `main` (they open windows or the terminal): not worth a test. |
| 9 | `f4x-tools/src/main.rs` | **Closed but for the dispatch.** `map_counts` is checked against an independent count of the map (squares, rivers, lakes, minerals, landmasses by union-find, placements); `content`, `validate` and the bad command lines of `mapgen` have tests. Left: the `main` dispatch (one arm per subcommand); the `GenParams` fields of `mapgen` and `mapgen_stats` (`original_generator`), which only change what is printed: the function would have to return its text; `map_counts` lines 201 (`+` to `-` in the neighbour offsets, which run over `-1..=1`: equivalent). |
| 10 | `f4x-client`: `parse_args` (`--craft`), `spell_num`, `building_num`, `Action::index` | **Closed.** Left: `window_conf` (a constant), `shipped`/`message_dir` (paths that depend on the working folder), the main loop, the draw calls of `battle_icon_button` (graphics). |
| 11 | `f4x-extract`: `BmGlyph::at`, `colour` | **Closed** (`accent.rs`). The `main` dispatch is open like the tools'. |

### C. Equivalent mutants

Listed in `.cargo/mutants.toml` with the reason: `DefenderState::heal_by` (`>` to `>=` twice), `BattleUnit::level_in`
(`<` to `<=`), `Battle::vortex_move` (`>` to `>=`: the crush damage is a positive rule). Not listable (an
`exclude_re` did not match them): the three `Facts` fields of `BattleUnit::global_modifiers`: no shipped
global spell has a passive rule, so the facts are never read. Equivalent too, in the code and not
excludable by name: `map_counts` line 201 (`+` to `-` over the symmetric offsets `-1..=1`), `world_problems`
"unit-dead" (`most > 0` to `>=`) and `shut_by_walls` lines 523, 528 and 529 (the outward diagonal of a
corner, which no walker reaches once the squares beside the standing sections are shut) and 479 (the
fortress branch: a walker inside cannot cross the ring of squares round the city, so the squares beyond it
are never asked).

### Found on the way

* `f4x-extract` `extra_glyphs` (the geometry of the drawn accents, ligatures, bars and dashes): **closed**,
  `the_drawn_extras_grow_with_the_scale_of_the_font` over two scales and a font whose letters differ
  (all 33 mutants caught).
* `f4x-battle` `global_modifiers`: equivalent on the shipped content (see C).

### D. Method findings for the next run

13. The sample of a night is 1% and file-ordered. The next run should shard (`--shard K/N --sharding
    round-robin`, one shard per night is about 1% of a big crate) or go file by file where a task already knows
    a weak spot (task 927 does this for the AI guards). A full `f4x-battle` (4117) at plain priority is about
    8 nights; at `--short` priority it is about 9 mutants a minute with 4 jobs (a 1/200 probe: 21 mutants,
    2 min 15 s after a 45 s baseline).
14. The first build per crate is the largest single cost of a run (5 to 7 minutes in plain mode, four times
    for four jobs). `--copy-target` or a shared `CARGO_TARGET_DIR` per job would cut it; not tried.
15. Task 755 asks for `scripts/mutants.py` with a comparison table: not written. The drivers of the night
    run and of this check are small shell loops (`target/mutants-755/run.sh`, `target/mutants-995/verify*.sh`).
16. A `--re` with a line number also matches the same number as a column of other lines, and a line moves when a
    test or a `derive` is added above it: filter by `--file` and the function name (`in Type::name$`).
17. `--test-workspace=true` on a core mutant is too slow to use as a recheck (every mutant timed out at 138 s
    with the whole workspace's tests): recheck a core mutant with the crate's own tests and look at its callers.
18. The test `c8_coupling::every_number_the_tests_name_is_the_row_of_its_comment` of `f4x-battle` reads a
    `NNN /* alias */` as a unit, spell or ability only: a retort number takes a plain line comment.
19. `--test-workspace=true` on a core mutant is slow on a loaded machine but usable on a quiet one: one job, a
    1800 s timeout, about 10 minutes a mutant (80 s build, 500 s of tests). Four jobs on 10 cores put the load at 47 and
    turned the first 8 of 12 mutants into timeouts (a timeout of a loaded machine is no result). Judge a cut of the
    list by the first few results before leaving it for the night.
20. Putting a mutant into the source by hand to see a new test fail (the check this file asks for) needs the file's
    modification time touched again after it is restored: a restored copy has an older time than the mutated
    build, cargo takes the build for current, and the next plain run of the tests runs the mutant (a test
    that passed a minute ago fails with nothing changed). `touch` the file after restoring it, or restore with
    `git checkout` of a file with no other change; and run the whole crate's tests once on a clean rebuild at the end.
