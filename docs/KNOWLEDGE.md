# Lessons of this code base

Non-obvious findings, one rule up front in bold. General lessons (shell, tools) are in
`~/projects/KNOWLEDGE_BASE.md`; the design is in `ecs-structure.md`; the history of each task is in git.

## Tests

- **Run a domain's tests on a real `World`, never on a fake world.** The diplomacy tests ran on a
  fake view until task 336; on the real game a test failed because two players were at war at random,
  a state the fake had hidden. A test that needs a fixed relation sets it (`set_rel`,
  `diplomacy/tests.rs`).
- **A crate above core cannot be used by core's unit tests** (task 458). `f4x-newgame` builds a `World`,
  so it sits above `f4x-core`; a unit test in core that depended on it would see two copies of every
  type. Core tests that need a whole new game load a saved one (`world::testutil::fresh`,
  `crates/f4x-core/tests/saves/fresh_w*_s*.save` and `.rng`); the test `fixtures` in `f4x-newgame` fails when a file
  no longer equals what `new_game` makes. After an intended change to the setup or the generator,
  refresh the files (the command is in the failure message) and look at the core tests that depend on a
  seed's map. To check that a move of setup code changed nothing, rebuild the regression saves
  (`F4X_REFRESH_REGRESSION=saves`) and see that `git status tests/regression` stays empty.
- **A bare integer beside a `HalfInt` compiles and means whole units** (`PartialEq<i32>`). After
  converting an amount counted in halves, halve every literal compared with it and run the tests; the
  compiler only catches the other direction.
- **A helper that takes `&mut World` goes round the game when it is handed a `Game`.** With
  `testutil`, `Game` derefs to its world, so `busy_round(&mut game)` written over a `World` applies its
  commands without recording them or keeping them for undo, and nothing fails to compile. A test of
  history takes `&mut Game` (`f4x-master/tests/it/support.rs`).
- **A restored world lacks what the caller handed in**, not only caches: the name lists (`set_names`)
  and the battle players are not in a snapshot. Undo restores a snapshot, so it hands the names over;
  the old undo did not (found in task 822).
- **A restored world gives the computer wizards their difficulty bonuses** (`apply_wizard_settings`, on
  load), and the AI's hand-built test world (`f4x-ai` `testworld::game`) never applies them. A copy of
  such a world (a snapshot restored) makes half as much again as the original, and a preview made on
  a copy and compared with the original is off by that: such a test calls `apply_wizard_settings`
  first (found in task 889, when the land previews were copies; task 888 made them copy-free). The test world does not apply them everywhere: the
  diplomacy tests are tuned to cities without them.
- **`set_human` changes who is human, not the bonuses**: the fresh saves have no human, so every
  wizard has the computer's bonuses; a test that makes one of them human with `set_human` and then
  compares the game with a loaded copy finds the human's cities making half as much again in the
  original. Call `apply_wizard_settings` after `set_human` (`f4x-master` `support::field`, found in
  task 867).
- **A lock that expires by age must outlast the longest holder** (11 December 2026). The AI tests share their
  played games through a record and a lock file (`f4x-ai` `support::shared`); a lock older than 600 s counted as
  dead, but the deep run's games take longer, so the waiting processes took a live lock and played the same games
  again. The player now touches the lock every 5 s and a lock untouched for 60 s is dead. One sweep test that runs
  its cases in a loop also ended the deep run by itself (the master matrix, 1,416 s alone at the end):
  `testdir::par_map` runs independent cases on every core (`docs/testing.md`, "The deep run's time").

## The model

- **A player is not always a wizard.** The neutral players of the races (100 plus the race number) and the monsters' player
  (`MONSTERS`, 255) have no `WizardLink`, and their `PlayerKind` says what they are (task 908); the monsters' player is in no player list
  (`World::has_player` is false; `World::player_ids` leaves it out). Whatever goes over every player who plays
  (seats, a round's turns) takes `Game::turn_players`, which has it; task 908 first seated from `player_ids`, and
  the monsters silently stopped roaming, and task 829 did so again until 1 January 2027 (a test in the client now
  compares the seats with the order of the turns). Handles answer for a missing wizard (`banner` is `NEUTRAL_BANNER`,
  `portrait` 0, `treasury` 0/0). Keep a fallback wherever an id might be unknown (console input, a
  defeated neutral player).
- **A handle borrows the `World`.** A `Player<'_>` or `Wizard<'_>` held across a `&mut self` call does
  not compile; read what the screen needs into locals first.
- **Lending state to a domain.** `World::with_diplomacy` takes the state out of the world,
  runs the rules over `&World`, puts it back and applies the outcomes: the domain never sees
  `&mut World`. Rules that draw get the game's generator as an argument.
- **Saved numbers keep their meaning.** `HalfInt` is written as the
  amount (`1.5`). A changed meaning bumps `SAVE_VERSION`, and older saves are refused.
- **A new saved list that is usually empty is left out when empty** (`#[serde(default, skip_serializing_if =
  "Vec::is_empty")]`, the trade picks of task 910): every save then reads as before, and the fresh-game fixtures
  and the drift digests, which hash the saved text, do not move for a field no game has filled yet.
- **Check first, change second** (tasks 547 to 549). Any step that can answer `None` or `Err` goes
  before the first change (`scrap_item` took the item out, then failed on a missing treasury). A spell
  chosen on one turn and resolved later is checked at both times. A caller of a function with two
  failure causes must not answer both with the same fallback (`destroy_city` callers despawned the city
  on any error). A made-up fallback value is worse than a refusal. Where a rule decides a city is
  gone, call `World::remove_city`, not `destroy_city`.
- **A battle can be won without its command saying so.** `Battle::winner` is set by `check_winner`;
  `Ended` is only in the events of the command that set it, and a cast or end-of-turn effect can settle
  it earlier. `World::finish_if_over` closes any battle with a winner after every battle command and
  after `auto_resolve`.
- **A rebellion makes a city independent without any event in an all-AI game** (`EventKind::Rebellion`
  calls `make_city_neutral`; the notice is pushed only when a human hears of it), so the soak's tally
  cannot count the loss and `founded_cities_account_for_the_cities_a_wizard_ends_with` fails on a seed
  where one happens. The test pins seed 4; an AI change that rolls the dice differently may need another.
- **Guard.** `f4x-tools world-methods` reports files with more than 12 methods on `World`. It is a tool,
  not a test; the singular-name rule has no test on purpose.
- **Every race player exists from the start, most games leaving some dormant.** `World::player_ids`
  includes them. Code that lists players to the human or picks someone to deal with asks
  `is_dormant` (or `PlayerView::is_diplomat`); treaties need no such check, since a dormant race
  has none. `takes_part_in_diplomacy` stays true for them, so that the rules still note that the
  others have met them. Do not add a player to a game world in a test: take one that is there.

- **An independent city has a diplomatic owner, and its war can end with the capture.** The owner is
  the race's player (`race_player_id`, made by `World::add_race_players`); a player made by hand
  without a race's kind is no diplomat, so `DeclareWar` on it fails in a test. A race that loses its last city ends its
  wars (`IndependenceLost`): to test that war was declared before a capture, check the order of the
  events, not the treaty afterwards.

## An accepted order is not a unit that has moved (task 830)

- Standing orders walk at the **end** of the owner's turn (27 November 2026; before, at its start). A
  `GoTo` that finds no moves left is accepted and walks later: code that then frees whatever carried
  the unit (a ship) has to check that the unit has left the square (`unit/voyage_walk.rs`,
  `advance_voyage`; `scout.rs`, `put_ashore`).

## A gathering force changes what a test sees (task 837)

- **A force that stands together marches in the same turn.** Since task 837 the soldiers gather on the way of the one
  that arrives last, so soldiers on one square need no muster turn and a weak town falls within a few turns. A test
  that watches the army hold its soldiers must look while the town is still the enemy's.
- **Blocking a gathering square in a test:** fill it with the AI's own units up to `max_tile`; an enemy put beside
  the test target changes more than the square.
- **The speed guard's game is not the same game after an AI change.** The snapshots are fixed, but the AI plays other
  turns from them (more battles, more marches), so compare the profile by function, not only the ms a turn.

## An order given inside a command (task 830)

- The movement helper gives its orders from within `Command::CheckTasks`, so the player never sends
  them and sees only their events. Give them through `World::helper_order` (`unit/task_walk.rs`): a
  refused or stopped one is then told as `Event::HelperOrderFailed` with the order. Without that the
  refused-order log cannot name it, and a walk a full square stopped is not sent again.

## A new command (task 830)

A new `Command` variant is not enough in `command.rs`, `actor.rs` and `World::execute_command`:

- `VisionEffect::of` (`map/vision.rs`) ends in `_ => Recount`, so a command that moves nothing
  compiles without being listed and silently costs a computer player a recount of its sight. List it.
- `World::execute` runs the after-command checks for every command but `Command::Task`, which
  touches nothing they read. A command that changes more than the task records needs them.
- The refusal sweep (`world/testutil/sweep.rs`) must make it, or `c1_refusal` fails.
- What the ledger keeps of units is restored after the units are loaded (`save.rs`): set earlier,
  it is filtered away, since the ledger takes nothing about a unit it does not list yet.

## The unit tasks are the world's, not a copy (task 830)

- **A unit that dies loses its task at once.** While the computer player worked on a copy, a dead
  unit stayed listed until the next audit, so, for example, a settler whose escort had just fallen
  got no new one that turn. To compare two builds across such a change, switch the one difference off
  for a run and check that the games are then the same line for line.
- **Read, drop, write.** `Ai::tasks` borrows the world. A value read from it in the head of a `for`
  or an `if let` keeps the borrow alive through the body: bind it with `let` first.
- **A game that is over takes no command**, so a test that ends the game cannot look for a task
  change made after that.

## The base roles change at the end of the AI's turn (task 970)

`roles::audit` at the end of the dispatcher calls `sync`, which works out each city's garrison posts again from the
soldiers standing in it now: a stack that passed into the city this turn counts, so a spare that held `Garrison` all
turn can end it `AwaitingOrders`. A step that judges the units by their base role (`crowd.rs`) runs after the audit;
before it, it sees other roles than the checker at the end of the turn (`c6_plans`). A probe that replays a record to a
moment and runs one step there shows what the step does; it does not show what the turn did (the same step ran
correctly on the replayed position and did nothing in the game).

## Pins and reference games after a content change

- `f4x-master` does not depend on `f4x-ai`: its pinned plays (`tests/pins/drift.txt`) and the
  reference games (`tests/regression`) say nothing about a change of the computer player. After a
  change of content they should move in the content fingerprint only.
- `F4X_REFRESH_REGRESSION=saves` builds the reference games anew, so their targets can differ widely
  even with no change of behaviour. When only the content fingerprint changed, replace it in the saves
  and update the checksum of the first line (FNV-1a of the rest): the old targets then still hold.

## Orders that stop (tasks 515, 555)

- **A step that fails must be reported, not dropped.** `follow_orders` used to end a `GoTo` on any refused
  step with `path.clear()` and no event, so units waited for hundreds of turns while the AI believed
  they were on their way. It now raises `Event::OrderFailed` (units, squares, reason), which the soak
  counts as a refused order; running out of moves stays silent because the order goes on.
- **A command can be accepted and still not go.** `World::apply(GoTo)` gives no `Rejected` when the
  order is taken, and the first step can fail at once. `Ai::send` reports that as `SendError::Stopped`;
  a caller that sends several units to one square stops at the first refusal for want of room. When a
  soak counts refused orders, look at the sources first: one loop was two thirds of 13,888.

## A switch that never switches back (task 898)

- **An AI flag set on "nothing left" must be worked out again, not kept.** The AI's `frontier_closed`
  was set once no scout had new ground in walking reach and was lifted only by a planar scout's
  crossing or the search by sea. Conquest, landings and cleared towers widen the reach later, which
  the flag never saw: in an AI battle a wizard with 300 units stopped scouting on turn 270 with half
  its plane seen and never found the cities on the other plane. A fact like this is recomputed each
  turn (`nothing_on_foot`), or the routine simply asks again (a unit becomes a scout only when it has
  a target).
- **A unit marked for a ship must be one a ship can help**: a scout sent to unseen ground that turned out to be
  sea was marked by the mission sweep, unmarked by the passenger check and marked again, each turn, for up to 120
  turns. `scout.rs` (`a_ship_helps`) waits only where the way is cut off, not where the square itself is shut.
- **A scout's target is an explored square when the new ground is across water**: the shore beside
  it. The mission sweep (`task_walk.rs`) therefore keeps a scout's target while unseen ground lies
  within the scout's sight of it, not only while the square itself is unexplored, or the target was
  given up by the sweep in the turn it was chosen.

## Speed and caches (tasks 428, 512, 514)

- **Mod features made the base game two to four times slower, and no test saw it (25 December 2026).** The games were
  the same, only slower, and `perf_guard.py` could not even load its old snapshots. The causes, all outside the path
  search: `global_unit_rules` copied every wizard's known spells for every unit to look for reforms, which the base
  game has none of (32 to 39% of a turn; now `Rules.reforms`, a list made at load); `hero_grants` worked out the
  level of every unit before it asked whether the unit is a hero; `Rules.sight_unmodified` searched the debug text of
  the content for "Sight" and a description with "True Sight" switched the short way off; `self.content().clone()`
  copied the whole rule set for each trained unit (take `shared_content()`); `towers()` built the guards and hoard of
  every lair. Ask the cheap question first (is it a hero, does the spell do anything here), and the wizard after.
  Now `c11_work.rs` of `f4x-ai` counts the work of a turn.

- **A write that cost nothing on a copy costs a command in the world.** When the computer player's
  task records moved from its own memory into the army ledger, one command a change, the 5-wizard
  speed benchmark doubled: 2,800 commands a turn, 2,400 of them base roles of which under 100 changed
  anything. The ledger writes took 0.4 ms a turn, the after-command checks about 160. Send only what
  changes, in one command where there are many, and run no check that cannot find anything (task 830).
  To find such a cost, count the commands by kind and time the command and its checks apart.
- **What follows every command is on the hot path.** `World::settle` runs the check of what orders
  and patrols see after each command, with the kept unit values paused, so every `unit_sight` there
  is worked out anew. The first version of it for orders cost the 5-wizard speed benchmark about 30 ms
  a turn. Look at every unit once (one query, not a lookup for each), ask about an owner pair (a
  treaty) once, and work out a watcher's sight only when a unit that counts could be seen
  (`Economy::company_of`, task 830).
- **Take what does not depend on the square out of a search's loop.** `unit_abilities` and `hostile_at`
  are queries over the world; for each of eight neighbours of each square a reachability search cost
  100 ms. `reachable_squares` and `find_path` take a unit's `StepProfile` once. Hash maps keyed by
  `Position` or `Entity` on a hot path use `crate::fast` (`FastMap`, `FastSet`).
- **A computer wizard's vision is counted once per turn and patched** (`map/vision.rs`).
  `Ai::play_turn` calls `World::keep_for_turn`; `PlayerView::sees` reads a `VisionGrid` of counts.
  `World::execute` calls `vision_after` with the command's `VisionEffect`: `None` for commands that
  cannot touch a unit, city or spell, `Walk` for `MoveStack` and `GoTo` (moved units are lifted and
  put down; the rest stays), `Recount` for everything else and for any command whose events are not all
  harmless. **A new command is a `Recount` until it is named.** Anything that changes the game outside
  `World::apply` during the turn breaks this.
- **A unit's modifiers, abilities and strength are kept for the same turn too** (`unit/kept.rs`, a
  thread-local cache armed by `keep_for_turn`). `World::execute` empties it after every `Recount`; a
  command that changes what a unit is made of must therefore be one.
- **Emptying a cache after a command is not enough: set it aside during the command.** A command
  changes units (experience from a fight, a spell turned off) and its own later rules read them: the
  dead-unit sweep at its end saw the values from before it. `execute` and `advance` hold
  `kept::pause()`. After touching the cache or adding to it, play the late 5-wizard snapshot with
  `F4X_CHECK_UNITS=1` (`soak --from soak-out/bench/p5/seed25/t0400.f4x --players 5 --turns 440`).
- **Prove a speedup by the games it plays.** Games are deterministic: build the commit before into a
  second worktree (`git worktree add DIR HEAD`, `CARGO_TARGET_DIR=OTHER cargo build --release -p
  f4x-tools`), play the bench snapshots with both binaries (`soak --from soak-out/bench/p5/seed25/t0400.f4x
  --players 5 --turns 460 --snapshots-every 20 --out DIR`) and `diff -r` the saves.
- **Battle code is judged by how an order's time grows with the units** (`f4x-tools duel speed`), not by its share of
  a soak: battles of nine are 2% of a game, yet one order of 60 a side took 3 ms, 50 times one of nine. While an
  order is chosen, `Battle::hold` keeps what each unit gets from the others; the borrow makes a stale value impossible.
  What a spell may be aimed at and is worth does not hang on which unit casts it, so it is asked once for the side.
- **A `PlayerView` works out what the player sees on first use, so one view serves a whole read-only pass.** The
  passenger check made two for each marked unit; that and saying where each way is cut off, which nobody read,
  took a fifth of a late turn. Ask `is_cut_off`, not `why_no_path`, when only yes or no is wanted.
- **A cache gets an equality check on the read path, not where the value is made.** The env checks
  (`F4X_CHECK_VISION`, `F4X_CHECK_UNITS`, `F4X_CHECK_BUDGET`) work the answer out afresh and compare.
  The budget check once ran only when the value was worked out, so a stale memo (kept across a building
  that completed mid-turn) went unseen; equal saves on one bench game did not see it either. Check
  every hit, on late-game snapshots of 2 and 5 wizards and on new games, against a build that never
  caches. Refresh at the moments the old code recomputed, not where the new code thinks something changed.
- **The pinned plays and regression games do not run the strategic AI** (`f4x-master` does not depend on
  `f4x-ai`), so they stay equal through a change that breaks how the AI plays. For a change of the AI that must
  not move play, play the same seeds with the build before and the build after (`soak --seeds 1..8 --turns 250
  --players 5`) and compare the logs with the timings stripped (task 831: 4,677 equal lines).
- **Profile** with `sample PID 15 -file OUT` on `f4x-tools soak --from ...` in the background (the release
  binary keeps symbols): self time at the top of the stack, shares in the call graph tree.
- **Where a late soak spends its time (tasks 901 and 902, 5 December 2026).** The 5-wizard bench
  snapshot, turns 401 to 480, sampled. Before 902 the city economy was 55% (`Economy::city_economy_with`,
  mostly from `PlayerView::city_economy`), `units_at` 3%. After 902 (216 to 88 ms a turn) the city
  economy is 13%, and no single thing stands out: path searches 13%, `end_orders_on_sight` 8%, unit
  modifiers 9%, the battle AI's casts 5% (task 903).
- **A borrowed answer from the square index is not worth it (11 December 2026).** `Occupancy::units_on`
  copies a square's units into a new `Vec`; a slice or iterator was proposed. Profile of a 5-wizard game
  (seed 25, turns 201 to 280 from its turn-200 snapshot): `units_at` is 0.6% of the time and the allocation
  in it 0.1%, under the 1% bar. A slice would also need the index to keep the entities apart from their
  sort keys, and the scan used when there is no index has nothing to borrow.
- **A self-check on every answer of an index made the tests slow (12 December 2026).** The square and
  city indexes compared each answer with a scan of every unit or city in test builds: two thirds of
  the largest AI test game (10 wizards, 90 by 60, 300 rounds: 411 s alone). A missed update lives
  until the round end, so one comparison of the whole index with one built afresh in `world_problems`
  (run turn after turn by the tests) finds the same holes: 147 s. Check an index at checkpoints, not on
  every answer; keep the per-answer check behind a switch (`F4X_CHECK_SQUARES`).
- **Task 903 (7 December 2026), steps found and not found.** Found: `Battle::preview_spell_damage` cloned the
  unit 24 times and each clone derived its stats again (`set_from` clears the memo): it now copies one
  `DefenderState` (p0 of the 5-wizard bench 47 to 38 ms a turn, saves equal). Not worth it (under 1%, dropped):
  a `guarded_lair_at` that skips building a `LairInfo` for each square of a path search. Open, in order of size:
  `PlayerView::sees_now` builds the whole plane's vision for each new view, and `go_to` makes a view for each
  order (4 to 6%; most of it is `unit_sight` working out modifiers under `kept::pause`); `World::settle`
  works out the hit points of every hurt unit after each command, also under the pause (3%). A fix of either
  must keep the saves equal: the sight of a unit changes in the middle of a walk.
  After tasks 953 and 955 (planning over what a player knows) the bench takes 173 ms a turn (5 wizards) and
  `find_path_from` is 20% of it, `Searcher::stopped` 10%. Tried and dropped (under 1%, saves equal): reading
  the kept vision in `order_path` for a direct `Command::GoTo`. The `sees_now` plane counts come mostly from
  inside a command (`check_tasks` -> `send_on` -> `go_to`, `walk_tasks`, `Travel::step`), where the kept vision
  is stale, so a fix has to move one unit's sight inside the walk, not read the kept grid.
- **A 7-wizard end game (task 903, 7 December 2026).** Snapshot `soak-out/bench/p7/seed7/t0400.f4x` (local:
  `soak --seeds 7..7 --players 7 --map 90x60 --turns 400 --snapshots-every 200`; 90x60 is the largest map and
  every 7-wizard game ends by Spell of Mastery before turn 600). Alone it takes 700 to 830 ms a turn from turn
  300 on. Profile of turns 401 to 470: path searches 40% (`find_path_from`; of it `Searcher::stopped` 17%,
  the search proper about 15%), `vision_grid` 11% (a whole plane's unit sights for each new `PlayerView`
  asking `sees_now`, nearly all of it `unit_sight`), unit modifiers 12%. Found: `spell_shows_units` listed,
  named and sorted every city for a yes or no, for each unit of `end_orders_on_sight` (about 9% of the run, 5%
  of the time after the fix). Tried and dropped: reading the kept vision in `sees_now` for a walk (a
  `CheckTasks` command also sails ships and shifts planes, so `F4X_CHECK_VISION` found the kept counts stale in
  it; limited to `GoTo` and `MoveStack` it gained nothing); a kept per-player ship room (`ship_room_squares_for`
  is asked inside commands, where nothing is kept); cities without names in `vision_grid` (0.3%). Of 4000
  searches a turn only 12% repeat their question within one command, so a path memo gains little. What is left
  is the search itself and the whole-plane sight count; both need a change that can move a tie (A*, a
  per-unit sight kept across a command) or a check of what a command may change.
- **`Searcher::stopped` (17% of the 7-wizard turn 400 profile) was mostly not the square test** (task 903).
  `lair_at` built a whole `LairInfo` per square; that is now a flag in the register of the turn
  (`kept::Register`, one byte a square for both planes: hostile, guarded lair; read by the search's own square
  number, so a square with nothing on it is never turned into a `Position`). Swapping the hash sets for the
  byte array changed the time by less than the noise (27.5 s either way), so hashing was not the cost. The
  profile (`sample`, top of stack) put `ship_room_squares_for` next: every search of a walking stack scanned
  every unit of the world for the owner's ships; it now walks the owner's army ledger (`player_units`), with
  nothing kept. 7-wizard bench, 40 turns: 27.5 to 26 s, saves equal. Ask the ledger before scanning the ECS
  for "a player's units".
- **Look for work repeated inside an AI loop before caching the engine.** The largest single win of 902
  was in the AI: a curse's loss per citizen depends on the spell and the enemy, but was worked out again
  (every own city, twice) for each enemy city weighed. Profile by caller (`sample`, then sum the counts
  by parent frame) to find such loops.
- **A `hecs` query costs its setup on every call**, however few entities match: it walks the
  archetypes. Scans of the cities made in many places (road trade, city areas, city counts, owned
  squares) were 5% of the soak in query setup; one list kept per change of the world took 8 to 9% off.
- **A value kept for an AI turn can be dropped when any change begins** (`kept::pause`) instead of
  after the commands named harmful: nothing to name, nothing to forget, and the AI asks most often
  between two commands anyway. The city values of task 902 are kept so (`docs/ecs-structure.md` 3.14).
- **A unit gets a square through `World::put`, `put_bundle` or `spawn_unit`** (the hero's body comes
  by `put_bundle`). Anything that keeps track of squares hooks there (`unit/occupancy.rs`, the tile
  sanity watch).
- **Timing a soak: not through plain `cool_run.sh`.** It runs under `taskpolicy -b` (efficiency cores):
  820 ms a turn against 130 ms plain. Timing runs (`scripts/perf_guard.py`, `soak --every`) use
  `cool_run.sh --timing` or plain. `soak --every N` prints milliseconds per phase.

## Sea battles (ship decks, 28 November 2026)

- **A battle unit with no square vanishes without a word.** `place_side` says which units found one
  and `start_battle` pushes only those: the others are neither in the battle nor in `left_out`. A
  test of who fights counts the units of each side in the battle.
- **A hull is drawn wider than its deck**: over the water at the narrow ends and about half a square
  past each side. Deployment keeps a square clear of the decks' rectangles (`hull_cells`); a screenshot,
  not the squares in a test, shows whether a unit looks aboard.
- **A deck size lives in two places and a script**: `deck` in `units.ron`, the picture table of
  `f4x-client/src/ship_art.rs`, and a rerun of `scripts/make_ship_art.py`.

## Fitting to the measured ratings (task 899)

- A fit to the measured ratings (`f4x-tools/reference/unit_ratings.ron`) learns the ladder's blind spots with it: one unit against one never shows what
  a unit does for its side (Leadership, Prayermaster, Holy Bonus beyond the bearer, Healing), so such an
  ability gets no input rather than a learned near-zero weight. Same for walls (wall crusher).
- A hero's fixed abilities, picks, casting skill and spells are in `heroes.ron`, not in its `units.ron` row;
  anything that judges a hero from `units.ron` alone misses most of it.
- Details and the numbers: `docs/combat.md` 10.

## Who a unit fights for at the end of a battle (task 866)

- `check_winner` counts a unit **lent by Confusion** (`turned_from`) for its owner, but a unit taken by
  **Possession or Creature Binding** (`bound_from`) for the side it fights on. So possessing the enemy's last
  unit ends the battle at once, and the taken unit is then destroyed (as in the original, `End_Of_Combat`); a
  side left with only lent units loses them on the spot.
- A battle test that wants a wizard's casts must check the mana as core does (`mana as i32`, `TooLittle` below
  the cost): `testutil::drive::check_wizard_spell` is that check; the random plays and the drift pins depend on it.

## The original (ReMoM) did it this way

- **An outpost becomes a city at 10 tens, not 100** (`Apply_City_Changes`: `Pop_10s >= 10`, keeps the
  tens, a new outpost starts with 3, one at 0 or less is destroyed). We had 100, start 0 and no death,
  which looked like an AI problem in the soak. When a number looks off in a soak, check the original's
  constant first.
- **Forester, Mountaineer and Pathfinding do nothing in battle** (`Battle_Unit_Movement_Mode` maps them
  to ground movement). A `Min` on `Moves` (Flight) is applied before the bonuses (`rules/stats.rs`).
- **`FLIC_Draw` advances the animation one frame per call.** Code that draws one picture several times
  in a row layers successive frames: the city's river and ocean overlay is drawn `water counter / 2 + 1`
  times, the victory and conquest scenes draw frames 0 to the current one over each other. Read the
  call count before the frame number.
- **The books hide the realm titles on the new-game picks screen** ("Life" shows as "ife"). The original
  does the same: do not move them. (Our picks screen has the shelves in the portrait frame, the names drawn
  as text under the books.)
- **Palette colour 187 of the new-game screens is dark**: it is the light brown pictures' ink (names on
  the buttons), unreadable on the dark panels; light text there is colour 50.

## Tools and builds

- **An upgrade of ron moves every pin without moving play (ron 0.9, 10 December 2026).** The digests and saves are
  ron text, and ron 0.9 writes a variant named `None` (`Tier::None`, `Wall::None`, `SpellAim::None`) as `r#None`
  and indents some closing brackets differently; it still reads the old plain `None`. To prove play did not move,
  run the same soak (`--snapshots-every 20`) with a binary of each version and compare the saves with `diff -w`
  after `sed 's/r#None/None/g'`. A pin test checks the same way against the old pin file with the digest text
  given that `replace`. ron 0.9 also reads `-0` into an unsigned field, and an error where a file is cut off
  names what it expected instead of the end of the file (`ContentError::parse` checks the end itself). ron 0.12 writes
  very small floats in exponent notation (`-9.536743e-7`), which moves an AI plan pin; dump the plan texts of
  both versions to compare.

- **A content change moves the fingerprint of every save in the tests; do not rebuild the regression
  saves for it.** `F4X_REFRESH_FIXTURES=1` (the core's fresh games) changes only the fingerprint, but
  `F4X_REFRESH_REGRESSION=saves` plays the games anew with today's code, which gave quite different
  games and targets (task 832). For a change that must not move play, load the old saves with
  `ContentCheck::Ignore` and check that the targets stay, then replace only the `content:` fingerprint
  in them and the checksum of the first line (FNV-1a of the rest, `world/save.rs`).

- **A client screenshot run with `--turns N` overwrites the player's `saves/autosave.ron`** (the game
  autosaves at every round, also from a source checkout). Copy the file aside first.
- **A client screenshot is the same every time only with `--seed N`.** Two runs of `--city` without it differ in
  about a million pixels; with `--seed 5` they are equal. So a change in how pictures are read (task 471, the sprite
  packs) is checked by shooting a dozen screens (`--city`, `--armies`, `--unit-list`, `--magic`...) from the loose
  files and from the packed ones and counting differing pixels: 0.
- **A script that changes pictures works on loose files.** `f4x-extract unpack`, run it, `f4x-extract pack`
  (`docs/local-assets.md`). A loose file next to a sheet is merged into it by the next `pack`; until then the
  sheet wins, so an edited loose file looks unchanged in the client.
- **A font atlas must stay under 16384 pixels in each direction.** The BMFont atlases stack one copy
  of the glyphs per colour set; past the limit the texture fails to load and the text is a black box.
  `BM_COLUMNS` in `f4x-client/extract/src/fonts.rs` is 48 for this reason; check the size when adding ramps.
- **`scripts/fork_ai.py` must give the copy new mtimes** (`copy_function=shutil.copy`), or cargo keeps
  the old build of `f4x-ai-ref` and `soak-versus` plays a stale reference. Check a new reference with a
  null test (identical copy, identical columns).
- **`target/debug` grows without bound.** Cargo never deletes old test binaries and incremental
  caches (592 GB in 2.8 million files once). `cargo clean --profile dev` is always safe, but slow on a
  huge directory; do not `du` it meanwhile. The dev and test profiles keep `debug = "line-tables-only"`
  for workspace crates and none for dependencies; for a debugger use `cargo test --profile debug-full`.
  `scripts/prune_target.sh` cleans both past 10 GB; the pre-push hook (`--install-hook`) runs it.
- **A tally of per-player counts must have a slot for every player that can appear.** The soak's `Tally`
  (`f4x-tools/src/metrics.rs`) sized its slots by the players that existed at the start; the neutral race
  players are made later (when a city of the race turns neutral), so their counts fell into the monsters'
  slot. It now reserves `FIRST_RACE_PLAYER` plus the number of races.
- **Most forwarding functions have a purpose; look before removing.** The audit of call chains (task 725,
  20 November 2026, `scripts/find_wrappers.py --chains`) found few real needless layers. Of the 125 chains the
  script lists, nearly all were name matches (`find`, `new`, `any`) or one of: the `PlayerView` forwarders
  (the boundary that keeps the AI off `&World`), a method that binds the player's own id (`income`,
  `treaty_with`), a method that wraps private data (`World::treaty` over `Diplomacy`), or a ladder that fixes a
  default (`red_button` to `red_button_face` to `red_button_face_sized`). What was removed: the free functions
  `grant_ability`/`remove_ability` under `World::grant_temp_ability`/`remove_temp_ability` and
  `App::open_diplomacy` over `try_open_diplomacy`. The rule is in `docs/rust_coding_rules.md` (Layers of calls).
- **A saved game taken in the middle of a battle before commit d13e885c does not load.** That commit made a battle unit keep only real state (the `Sheet` the game hands over, what it lost, spent and used) and work its numbers out when asked, so the old saved units have no sheet. Saves taken since load; `restore_battle` refuses a battle that disagrees with the world with a reason (`LoadError`), and `a_saved_battle_that_disagrees_with_the_world_is_refused_with_the_reason` covers each way. Saves taken between battles are not affected.
- **A city's citizens change through `World::change_population` only** (`city/growth.rs`, task 841). It
  readjusts the farmers; a direct write to `Population` left more farmers than citizens (a finished
  settler was enough), which the game computes around (`min(farmers, citizens)`) but the loader then refused (it now lowers the farmers),
  so the game saved and did not load. A rule the loader checks needs one writer that keeps it; the check
  that finds a gap is to save and reload after every turn of a soak (a temporary line in `soak.rs`).
- **A test that runs many rounds runs each through `World::advance`.** The steps (`start_round` and the
  like) put units on squares without a limit ("units put on a square are never refused"); the limit of a
  square is applied by `advance`, as after every command. Called bare, a long run piles up more units than
  a game can hold and `world_problems` or a battle fails for it.
- **Landmass numbers belong to a plane.** `World::landmasses(plane)` numbers each plane from 1, so two
  numbers are comparable only together with their planes (the code of task 842 forgot; compare with `World::same_land`).

- **A game's content is its own changed copy; choices for the next game read `as_loaded()`.**
  `World::apply_content_settings` writes settings into the world's content (retort costs, unit
  capacities and the other settings it names). `set_content` and
  `new_game` take the loaded content back out of such a copy, so a new or loaded game starts clean.
  Code that reads the content for a game that does not exist yet (the new-game screens, console
  `new`) must call `content().as_loaded()` itself.

- **The city screen's "worth ten" icons are `backgrnd` 88 to 92 (14 by 7), not 34 to 38.** 34 to 38 are 12 by 13
  pictures of the outpost screen; the city screen drew them for each ten until the symbol font (ReMoM `LOADER.c`
  `city_big_resource_icon_seg`, 93 the black gold of upkeep). Read the entry in ReMoM's loader before taking an
  icon number from a neighbour.

- **Under nextest a `OnceLock` shares nothing between tests.** nextest runs each test in a process of its own, so
  a fixture kept in a static is built again by every test that reads it (`f4x-ai`'s played games: six tests, six
  plays of the cut, the slowest tests of the workspace). Share it through a file instead: the first process takes
  a lock file (`create_new`), builds the fixture and writes it under `CARGO_TARGET_TMPDIR` (renamed into place
  whole); the others wait and read it. Key the file by the test binary (path, size, modified time) and by the
  content's fingerprint, since the content is read at run time and can change without a rebuild
  (`crates/f4x-ai/tests/it/support.rs`).

## The MT-32 music (`tools/xmi-play`, 4 December 2026)

- **SysEx addresses are flat or printed, never mixed.** The MT-32 manual prints addresses as three 7-bit
  bytes (`08 00 00` for timbre memory); arithmetic on them must happen on the flat form
  (`(a & 0x7f0000) >> 2 | (a & 0x7f00) >> 1 | a & 0x7f`). The player passed printed addresses to an encoder
  that expects flat ones, so every timbre went to `20 xx 00` (the display) and every patch to `14 xx xx`:
  all songs played on the factory sounds, unnoticed, because the emulator ignores such writes silently. The
  player now reads the unit's memory back after the upload and fails on any difference.
- **XMI ticks are a fixed 1/120 s.** MIDIFORM built the MIDI tempo into the delays and left the tempo events
  in the stream; the Miles driver ignores them (ScummVM forces them to 500 000 us). Applying them made most
  songs 30 to 80 percent longer (the main menu 102 s instead of 69 s). `--tempo-events` keeps the old
  timing to compare.
- **`fat.mt` (GTL):** 256 directory entries of (patch, bank, 4-byte offset), ended by `ff ff` (2 bytes,
  not a 6-byte entry); records are a size of 248 that counts itself, then 246 bytes of timbre. Ten records
  of bank 60 are all zero (unused). The songs use bank 55 and, for the rhythm keys, bank 127, which the
  driver never installs: a song's rhythm keys sound as the startup song set them up.
- **The game sets the unit up before any music** (`tools/xmi-play/src/driver.rs`, read from the MT-32
  driver, `SNDDRV.LBX` entry 16, with capstone). Entry 20 (`Roland_Timbre_Init` in ReMoM's
  `MoX/src/SOUND.c`) is an XMI song with no notes: it installs the 28 drum timbres of bank 60 into timbre slots 0 to 27 and protects them,
  points rhythm keys at them (a SysEx to `03 01 10` and the driver's controller 58), sets reverb mode 1,
  time 3, level 2 (controllers 61 to 63) and master volume 50 (the SysEx queue of controllers 32 to 36,
  which also sends one byte past the system area). A song's own timbres then take the next free slots,
  and a program change points its patch at the cached slot only when the channel's bank (controller
  114) differs from what the patch points at; bank 0 points it back at the unit's own sound. Without
  this init the songs played the factory drums, reverb and volume. No file of the original is in the
  repository: `tools/xmi-play/src/startup.rs` holds what the song sets, as numbers. Also the channels'
  banks: bank 55 stays selected on channels 2 to 9, so a song's program change without a bank select
  of its own still gets bank 55.
- **The emulated unit's output depends a little on the time between the setup and the song**: the
  same settings, applied 32 000 frames or 48 000 frames before the song, give a render that differs
  by about 3 percent RMS (peaks of 2500). Only an equal lead-in gives equal renders; "the setup is
  the same" is shown by a bit-identical render at the matching lead-in, not by comparing at any lead-in.

- **A `Contestant` method in an optional macro group vanishes with the group** (`f4x-tools/src/contestant.rs`).
  The trait's defaults do nothing, so a version whose macro call drops the group still builds and plays, only
  without `react` or `notice`: every proposal to it lapses. Methods every version has stay outside the `$( )?`
  groups; `the_live_ai_answers_a_proposal_made_to_its_player` checks the live one.
- **When a narrowing step drops a soak-versus count, ask the old and the new code the same question on the same
  saves.** Guessing from the totals cost two runs (task 906: trades fell from 2.4 to 0.6; race gold was blamed, and
  it was not). A git worktree of the commit before, with an ignored test that loads `soak-out/.../tNNNN.f4x`
  and prints the decision (`trade::offer` for every pair), diffed against the same test in the live tree, named
  the cause in one go: `will_give`'s last-defender check, which saw no one in another's city.
- **When the live AI and the frozen reference take different arguments, a small trait in `contestant.rs` bridges
  them, not the macro.** The `contestant!` macro is the same for both crates, so a call whose arguments differ (the
  AI's `notice` takes its view, the reference's the game) cannot sit in it. `Reads` has one impl per
  crate, and the macro calls `Reads::notice`. Likewise an interface taken away from the AI (task 906: `Seat`'s
  `Deref`) is given back to the reference in its own copy (`src/seat.rs`), not left open in the master for it.
- **A refusal of the AI tests' deep run is best looked at in the game, at its round.** The shared played games
  (`target/tmp/ai_played/*.ron`, `crates/f4x-ai/tests/it/support.rs`) keep each game's `Replay`; an ignored test
  that counts the `Step::StartRound`/`PlayRound` entries to the turn wanted, calls `Replay::play(content, count)`
  and prints the player's units and tasks there (the events of each entry come back too) named the causes of
  tasks 917 and 918 at once, where the refusal's text had pointed the wrong way ("cut off", "no site"). A game
  that no longer replays (task 919) cannot be looked at this way past the round it parts.
- **A unit in a port is not its ship's passenger** (`Economy::passengers_of` is empty in a city): the units are
  in the city. A check that asks "aboard?" through the passenger list takes them for strays; one that asks
  "on the ship's square?" does not, and a ship that sails out of the port moves alone unless they are sent with
  it (task 917).
- **A booked passenger has three states, and each check must ask the same question** (task 915, eight causes). A
  unit booked on a ship is aboard (on its own ship's square, a port included), on its way (a walk whose last square
  is its boarding tile, not any order), or waiting for the walk to boarding. Every place that asked a looser
  question dropped units: "has an order" (an old walk elsewhere), "aboard a ship" (another ship than its own),
  "the ship sails" (alone, out of a port where its units stand in the city). A job that moves, stops or retargets a
  booked unit (a fight won on the enemy's square, a stop near an enemy, a new target) ends the booking itself. To
  find which: replay the record entry by entry to the refusal's round and print the unit's position, order and
  booking after each entry that changes them; the entry before the change names the job.
- **A command's `Event::Rejected` must mean it changed nothing.** The game (`Game::apply`) drops a command whose
  events hold a refusal from the record and from the undo history. A compound command (`CheckTasks`, whose helper
  sends several walks) that let one inner refusal through, after another inner order had moved a ship, was
  dropped while its move stayed: the game no longer played again from its record, a hundred rounds later and far
  from the cause (task 919). An inner order's refusal is told inside the command's own event
  (`HelperOrderFailed::why`), never as a refusal of the command. To find such a parting: hash the world after
  every round of a recorded play, halve to the first round whose replay hashes differently, then diff the two
  worlds' save texts there (one unit stood elsewhere) and look for what moved it outside the record.
- **A refusal of the game can be news the AI could not know.** The AI sees only what is in sight
  (`PlayerView::known_army_at`), so a square it keeps for a target (`assembly::beside`) can fill with another
  wizard's units unseen, and the game refuses the walk for room every turn. The log's detail (`march_detail`) lists
  only the squares the AI sees, so it says "no square with units" beside a full one. A job that keeps a choice across
  turns takes such a refusal as a fact and chooses again the same turn (task 914). To see what the log hides when the
  refusal is not among the recorded commands: replay to the start of the turn, play the AI's turn from a fresh
  `Ai::new(player)` (`record_refusals(true)`, `take_refusals()`), and print the refusing step inside the core.

- **Timing a speed step and proving equal saves (task 903, 7 December 2026).** `/usr/bin/time -p` reports wall time
  in whole seconds under `cool_run.sh --timing`: a 1% step (0.25 s of 25) cannot be seen. Compare the `user` line over
  three runs of each binary instead. A soak from a snapshot writes a save only at the turns `--snapshots-every` names
  (it writes none without it, and an old output directory keeps its old saves): pass `--snapshots-every 20`, use a new
  `--out`, and compare every save with `cmp`. Three steps of task 903 were first "proved" against a stale save.

- **Macroquad has no headless mode; the client's `src/gfx.rs` is the seam (12 December 2026).** Macroquad keeps its
  context in a private `static mut`, filled only when its window starts; every `draw_*`, `Texture2D` and
  `screen_width()` panics without it (and `#[macroquad::test]` opens a real window). The client therefore takes those
  calls from `crate::gfx`, which has the same names and, after `gfx::headless::on()`, records instead of drawing.
  Shadowing by name made the change cheap: an explicit `use crate::gfx::draw_rectangle;` beats the prelude's glob, so no
  call site changed. `crates/f4x-client/clippy.toml` (`disallowed-methods`) keeps the seam whole: a new file that calls
  `macroquad::shapes::draw_rectangle` fails clippy. The font engine's `BmFont` needs a texture to be built, so
  `gfx::BmFont` keeps only the glyph data when headless (same measures, no drawing). A rename that matters: a local
  variable called `clip` shadows the function `clip`.
- **A client test that sends keys to a screen can write the player's files.** Settings, the hall of fame, the language
  and the mods were saved to paths relative to the working folder. `App::player_dir` is the root now; `for_test` gives
  each app a folder of its own. A new file the client writes goes under `app.player_dir`, never a bare path.

- **Finding callers in the DOS `WIZARDS.EXE`** (Borland overlays): a function in an overlay is reached from outside through a
  stub (`CD 3F 00 00`, then the overlay's file offset from the `FBOV` mark + 16, its size, and 5-byte entries `CD 3F offset`).
  A far call from another overlay names not the stub's segment but its index in the segment table (in the `FBOV` header)
  times 8, so search for both forms, and for near calls inside the module.
- **Caster of Magic's unit record** (36 bytes in `WIZARDS.EXE`) reuses the special-attack byte at `0x17`
  (`Spec_Att_Attrib`) as the hit points a regenerating unit heals each combat turn.
- **A test that changes a game's content** must set `content.loaded = None` on its copy before `World::set_content`: a copy
  taken from a game names the content it was made from, and `set_content` takes that one, so the change is silently dropped.
- **Refreshing the client's inventory pin** needs the one test by its full name (`F4X_REFRESH_PINS=1 cargo test -p f4x-client --test it -- --exact inventory::the_screens_prompts_keys_switches_and_messages_are_what_was_pinned`):
  the filter `inventory` also runs `the_pin_can_fail`, which then writes its deliberately wrong value into the pin.

## Caster of Magic for Windows and Warlord: rules inside `Caster.exe`

`Caster.exe` (the same file in `reference/CoMWin1511/` and in the Warlord folder) is Delphi with its debug info
left in, so a rule the `.ini` and `.CAS` files do not hold can be read. The `.debug` section starts with 0x20 bytes
of padding, then Borland TD32 data (`FB09`): subsection 0x130 is the name table, 0x125/0x129 hold procedures
(records 0x204/0x205) and variables (0x201/0x202); segment 1 is `.text` at 0x401000. That names about 10000
procedures (`Newgame.GenerateNewGame`, `Init.LoadUnitsINI`). Disassemble with `capstone` (in `.venv`). Game
state is reached through the pointer `Caster.GD`; a unit record's fields are matched to `UNITS.INI` keys by
reading `LoadUnitsINI`. Delphi adds a range and overflow check to nearly every index: drop the `IntOver` and
`BoundErr` calls when reading, but not the `jbe` lines, some of which are real branches.

## The two Caster of Magics are different programs

`mods/caster_of_magic` ports the **DOS** game (`reference/mom-classic/Master of Magic Caster of Magic DLC/`),
`mods/caster_of_magic_2` **Caster of Magic for Windows**, on which Warlord is built. Their rules differ; read each mod's
own program and manual. A rule from an `.ini`, a `.CAS` or `Game.pas` never goes into the DOS mod: once it did, and Famous
gave 30 fame there instead of 10. The DOS
programs are the original's, patched (16-bit, same size within a few hundred bytes): find a function by ReMoM's
overlay names, compare the bytes with the Official Release's `MAGIC.EXE`, disassemble the changed runs with
`capstone` (`CS_MODE_16`). `Generate_Neutral_Cities` is at file offset 0x3D872 of `MAGIC.EXE`; tables lie in
the code (the neutral buildings at 0x3E14A: 11 bytes a race, indexed by population, each the flag's offset in the
city record, 0x1F + building number). In the DOS program's own numbering, 4, 13 and 23 are Colosseum, Magic
Market and Amplifying Tower; translate its tables by name. The mod appends those three buildings and leaves ours
(Armory, Shipyard, Temple) as they are.


## Converting content references (14 December 2026)

- To change how content files are written, dump the loaded `Rules` of every mod with `{:#?}` before and after: an identical dump proves nothing moved (the output is stable from run to run).

## Reading MAGIC.EXE (the new-game program, 18 December 2026)

- The map generator is overlay 51 of `MAGIC.EXE` (`MGC o51` in ReMoM), and the routines the DLC rewrote are cut into new code in the freed space of their neighbours, so a jump can land in the next routine; read the whole overlay, not one routine. ReMoM's `BUGS_AND_QUIRKS.txt` names the routines by their address in the overlay (`Place_Minerals` 0x8a13, `Generate_Climate_Terrain_Types` 0x173b).
- The two new settings are the data-segment words `[0x87f8]` (minerals: 0 poor, 1 fair, 2 rich) and `[0x87fa]` (climate: 0 dry, 1 normal, 2 wet). The mineral table is 19 bytes a row (the mineral's special code, then 18 percents: hills, mountains, desert, each plane by level) at overlay offset 0x8df1.

## Adding races (Warlord, 14 December 2026)

- A game made before the content had a race has no neutral player for it; a test that swaps a mod's content into a running game calls `World::add_race_players`, or `found_neutral_city` panics.
- Refresh a client pin with the one test's name (`inventory::the_screens...`): with `F4X_REFRESH_PINS=1` and a wider filter, `the_pin_can_fail` writes its broken copy over the pin.
- `f4x-tools soak --content mods/<mod>/content` plays a mod: the folder is layered over the shipped content. The client's `--turns` stops at the first popup, so it is no long play.

## Compile time (19 December 2026)

- Measure a rebuild with `cargo nextest run --workspace --no-run --timings` (the report is in `target/cargo-timings/`). A change of a function body anywhere rebuilds in about 7 s; a new `pub` item on a type many crates use (a method on `Rules`) takes about 1 min 30 s, because the crates above recompile their checks and code. That is the cost of the shape of the workspace, not of a setting.
- `f4x-def` is slow to compile (about 45 s) because 73 % of its LLVM code is the `Deserialize` of the rule structures (`SpellEffectRules`, `DiplomacyLevers` and the like, thousands of lines each), 25 s of it in the crate's local thin LTO. None of these helped: fewer codegen units, no incremental, `lto = "off"` (builds 15 % faster, but the tests run 30 % slower), opt-level 3. Opt-level 0 for the workspace crates builds in a third of the time and the tests run six times slower, because every test process parses the content; `f4x-def` and `f4x-lang` must stay at level 1, and the other crates at 0 gained nothing on the wall clock.
- A unit test in a crate's `src/` compiles the whole crate a second time (in `f4x-def`: 58 s on the critical path of a rebuild). The unit tests of `f4x-def` are in `tests/it/c13_unit.rs` for that reason; keep new tests of it there, and make an item `pub` that such a test needs.

## A global enchantment reaches units by two routes

The map (`f4x-core`, `global_unit_rules`) and a battle (`f4x-battle`, `global_modifiers`) each apply a global's
standing rules, both through `f4x_def::rules::standing`. The battle sheet therefore takes only the unit's own abilities
and modifiers. Write what a global does as an effect of the spell, never as code beside one of the routes: Eternal
Night's resistance loss was a number in `rules.ron` for the map and an effect as well, so it counted twice on the map
and once or never in battle. `a_standing_spell_does_the_same_to_a_unit_on_the_map_and_in_a_battle` compares the two.

- **A row a mod switches off is still found by `try_get`** (`Registry` parks it; `iter` skips it). What hands things out by
  number (a lottery, a list in content) must ask `is_off`; for retorts `retort_in_game` does. A mod that replaces a row
  also has to repoint the lists that name the old number.

- **Turn 1 is a January** (`RulesConfig::date`, `first_year` in the rules). Do not work out months from `round % 12`.
- **No version mod is laid on top of another**: Caster of Magic II and Warlord carry their own copies of the rules they
  share, so a change to such a rule is made in both, and in the DOS mod only if its own program or manual has it.

## A rule asks what a thing does, not which one it is (25 December 2026)

- A number in code misses a mod's replacement: Death Wish is spell 198 in the original and 233 in Caster of Magic and
  Warlord, and the code read the switched-off 198. Ask `Effect.spell_in(rules)`, `Effect.is_in(def)`, a `UnitFlag` or a
  field of `rules.ron`. A number stays only for a thing that is meant as itself.
- `spell_in` finds only what is switched on; `id_numbered` finds parked rows too.
- The flags of a battle unit are derived again from the abilities it has left. Adding to the old set keeps the flag of
  an ability that was taken away.

## Tests that hold in a changed game (25 December 2026)

- `Registry::id_numbered` also answers for a row that is switched off, and `get` on it panics. A test that names a
  number takes one the game holds.
- Most tests that broke in the changed game leaned on speed (a unit crosses in one turn), on what the first wizard of a
  seed happens to be, or on the first unit of a kind being a walker. Set the moves, forget the spells, ask the unit.
- A Great Unbinding reaches only the units that fight its wizard, an Eternal Night those of everyone in any battle: the
  target says which (`AllEnemyUnits`, `AllOtherUnits`). Two wizards who keep the same spell count once.

## Results that are dropped, and state in the thread (25 December 2026)

- All crates warn of `unwrap`, `expect`,
  `panic!` and dropped results outside tests. What cannot fail says why with `#[expect(..., reason = "...")]`; what may
  fail goes through a helper that says which failure: `put` and `strip` (a component), `despawn_in` (gone already), the
  AI's `go_on` (the unit stays and is planned for again), `paths::remove_file_if_there` (only "not there" is fine).
- `cargo clippy --tests` checks a program's `main.rs` and its modules only as a test, so a lint for `not(test)` never
  fires there. `--all-targets` checks both.
- A summoned hero came through a dropped `Result`: a spell without `only_one` would have taken the mana and brought
  nobody. A hero is one of a kind whatever the spell says (`has_the_only_one`).
- A thread-local that stands in for an argument (`unit/bare.rs`, `settings::with_fallback`) puts back what was there
  when it ends, in a `Drop`, so it holds when nested and after a panic.

## Food (26 December 2026)

- A city's food is worked out twice: `city_economy_with` in full, and `food_basis`/`food_at` in short for the farmer
  balance. The short one left out what a siege takes (Warlord), so every balance ended a few units short of food and a
  Warlord wizard starved 137 units in 200 turns with workers to spare. `check::world_problems` now compares the two in
  every played test game; whatever changes a city's food goes into both.
- What eats changes during a turn, so the AI balances the farmers again before it lets a unit go for lack of food.

## Help and the rules (26 December 2026)

- Caster of Magic showed the help of the original 1.3 for nearly every building ("+2 research" for a Library that gives
  6), because no test read the help of a mod against its rules. The building help is now written from the rules, and the
  numbers in the help of spells, retorts and abilities are checked for every folder in `mods/`.
- `Supposed::Building` asks the economy what a city would make with one more building; the AI's build order and the
  production screen ("Provides") use the same answer.
- Warlord's buildings agree with its `buildings.ini` in requirements, land, cost and upkeep (62 compared).

## What the AI's measurements said (26 December 2026)

- `hero_prospect` (how much more than its rating a summoned hero is worth) at 1.5, 4 and 10, Caster of Magic, 16 maps of
  200 turns against the reference AI: 2.0, 2.4 and 3.2 heroes a wizard, but score +61, +100 and +81 (+-73 to 102) and no
  more production or survival. It stays at 1.5.
- Build order and danger rule together, the same 16 maps: gold +13,482 +-5,480, power +11,680 +-2,994, research
  +12,846 +-2,594 a wizard; 12 of 64 wizards wiped out, 14 with the reference.
- `AIS_NAME=VALUE` sets a lever of the live AI for one run. The reference AI (local, not in git) reads `AIRS_NAME`.
- Buying production only at its lowest price, 16 maps of 200 turns, production a wizard over the reference: base game
  +5,936 before, +9,296 with the longest item first, +8,308 with the cheapest first (+-777 to 1,195); Warlord +20,614,
  +17,502, +13,572 (+-4,006 to 5,264); Caster of Magic, where the price never falls, +13,790, +10,079, +12,950
  (+-5,484 to 7,763), no difference that can be told from chance.
- Not training the cheap soldiers that `garrison.rs::thin_out` would dismiss brought nothing (16 maps of 200 turns:
  production +179 +-147 in the base game, -726 +-508 in Caster of Magic, -664 +-774 in Warlord). Not kept.
- `f4x-tools` reads the content from the working folder while it runs: a content edit during a soak breaks or changes the
  games of an older binary. Play a measurement from a copy (`crates/f4x-def/content` and `mods`) as the working folder.
- Several operations at once (`front.rs`), 16 maps of 300 turns against the reference: Caster of Magic cities +5.5 +-1.4,
  production +39,739 +-10,821, score +272 +-83, 2 wins against 0; Warlord cities +2.8 +-0.9, production +26,149 +-8,503,
  score +21 +-71. Before it a wizard with 1,430 units ran one landing at a time.
- Summoning creatures stronger than the average fighter also with a full army: +3,530 +-2,585 production on maps 1-16 and
  -5,198 +-2,368 on maps 17-32 of Caster of Magic, nothing in Warlord. Not kept.
- Dividing a spell's worth by the turns of casting where mana is plenty, and summoning with a full army while few
  soldiers are as strong as the creature: no gain either (32 games each against the reference, 18 and 20 wins with it, 19
  and 21 without). Not kept.
- A mistyped `AIS_NAME` only prints a warning and the run plays with the content's value: look for "names no strategic
  lever" in the log before believing that a lever makes no difference.
- Long games (800 to 900 turns, four current AIs, 16 maps a mod): in 20 of 28 nobody ever crossed to the other plane,
  because one stack of nine is weaker than a tower's guards (853 against 5,806 on one map, with 1,143 soldiers idle).
  A 200-turn soak does not show it: the wizard there still has land of its own to fill.

## A stat that stops at 0 swallows what is taken from it

`compute` ends at 0 unless `Stat::floor` lists the stat. A percent that starts from nothing and is only ever lowered
(Ice Age's food, Darkest Hour's temples, Dark Rituals' growth) was therefore no change at all, and no test noticed,
because the tests asked whether the row was there. Test what the city makes with and without the spell.

## Warlord's scripts count in halves

`Eco*.CAS` counts food in halves (a citizen eats 2) and the greatest size in quarters, and `OREINRANGE` and
`TERRAININRANGE` count a square twice, or once if another city shares it. Taking a script's number as it stands
doubled the food of Warlord's buildings and halved what its ores give.

## A switched-off row is still in play

A mod's `disable` list stops a spell from being offered; it does not remove it from the game. Warlord switches off
Berserk and Righteousness, yet its hero abilities still give them (`grants_by_level`). `Registry::get` panicked on
such a row, and 4 of 16 Warlord games of 800 turns died of it, between turns 319 and 622, when a hero reached the
level. So `get` finds switched-off rows too; whoever offers things goes through `iter` or `is_on`. No soak of 300
turns had shown it: a new mod needs a few games played to the end.

## A number of a mod's table may be a whole, not a bonus

`ToDefend=20` in Warlord's `UNITS.INI` is the chance itself (the program reads it with a default of 30), but was
imported as a bonus, and 31 units blocked 30 points too well. Before importing a column, read the default with which the
program loads it. And a unit too coarse for the data hides mistakes: to hit was kept in tenths, so every 5% was
rounded away without a word; and a stat whose `floor` is 0 swallows every penalty (the old `BlockPercent`: Goblins never
lost their 10% to block). `exe_routines.py dis` shows jump targets relative to the routine, but the targets of
`call` as offsets in the overlay.

## The `.CAS` scripts group to the right

The interpreter of the Windows game (`Scripts.pas`, `EvaluateExpression`) knows no precedence: every operator takes all
that follows it up to the closing bracket as its right side. `A-B+C` is `A-(B+C)`, `A*B+C` is `A*(B+C)`, `A %AND B %OR C` is
`A %AND (B %OR C)`, and `X>0 %AND (Y>0)` is `X>(0 %AND (Y>0))`, so the test of `Y` counts for nothing. Few lines of Warlord depend
on it, because its author sets brackets; read those few with this in mind.

## A reference game compares only what is kept apart (29 December 2026)

- Until now both sides of `soak-versus` fought with the live battle AI, read the same AI files of a mod and took the same
  `AIS_` overrides, so a change of any of these showed a gain of exactly 0. A gain of 0.0 +-0.0 on every line means that
  the two sides are the same, not that the change does nothing. Play a null test after each fork, and one with a lever
  changed: the first must be zero, the second not.
- Two Warlord wizards, 100 turns: a quarter of the wizards are wiped out, nearly all by an independent race next door
  (most between turns 20 and 60), which starts with a bigger city than theirs.
- Against the AI of 28 December, 60 maps of 100 turns each, wizards wiped out (reference : new). `neighbour_fortress` 1.0
  with `neighbour_city` 0.3: 29:24 and 25:24, no proof alone. `early_turn` 1 alone: 29:23, at the price of research. Both
  together: 35:20 and, on maps not used for choosing, 35:21; with four wizards (15 maps) 17:8. Warlord has both.
- No gain: a larger guard (2.0), a smaller one (0.5), and a value for every further battle spell in research (27:21 on the
  maps it was chosen on, 26:26 on new ones).
- The power split 50 mana, 30 research, 20 skill (`AIS_BASE_MANA` and its like) against 30, 40, 30, games won (new :
  reference), each on its own maps: 27:17 and 23:11 over 100 turns (60 maps each), 22:10 over 200 turns (40 maps). The
  same AI without it on the maps of the second: 20:21. Research is lower after 100 turns (2199 against 2620) and no
  longer after 200 (15007 against 14254). Warlord has it; the base game was not tried.
- Over 200 turns (30 new maps, two wizards) 16:10, with more production, power and research than the old AI.
- No gain (Warlord, 60 maps of 100 turns, games won new : reference): calling creatures for the capital at once while a
  neighbour is stronger, whatever the mana share and the reserve, 19:18; with 20 more of the power moved to mana for it,
  17:18; with it and upkeep spells allowed up to 80 instead of 55 percent of the power on mana (`most_mana_share`), 19:18.
  Not in the game.

## An AI and its frozen copy share whatever is outside the crate (29 December 2026)

- The settings of the mods were in `mods/*/ai` and some choices of the AI (what to sell first, what to pay for heroes,
  items and mercenaries) in the rules, so a change of them could reach the reference as well. Now all of it is in
  `crates/f4x-ai` and built into it. Still shared on purpose: the rules of the game, and the build ranking
  (`autobuild_rank`), which the player's auto-builder uses too.
- To show that a change of structure leaves the play alone, play the same seeds with the build before and after it and
  compare the logs line by line.

## An Outlander's technologies hardly move its choice of soldiers (29 December 2026)

- `building.arms_reform` (each known technology that makes soldiers better raises `first_gain`) at 0.1, 0.25 and 0.6, games
  of two Outlanders against the reference on 40 maps over 150 turns: 7 won to 8, 8 to 7 and 7 to 8, 65 of 80 open. No
  strength stands out; 0.25 stays because it plays as the mod's script asks, not because it wins.
- A soak plays Outlanders only with `--difficulty N` and `outlanders: (human: 0, ai: 2)` in the settings of that level: without
  the option it takes the game's own settings and leaves the mod's row out.

## A scene without a picture is not shown at all (29 December 2026)

- `enqueue_global_cast` returns without a word when a spell has no picture of the role `Global`, so its music is never heard
  either. A new global enchantment needs a row in `spell_art.ron` as well as one in `sound.ron`.

## The import of pictures writes into the mods, so it must refuse what it does not know (30 December 2026)

- `f4x-extract mod-art` once took any argument for a folder. Run with an option that did not exist yet, it took a copy of More
  Stuff for Warlord and wrote 11,583 files into `mods/warlord/assets-local/`, which git does not know. Its commands now check
  their arguments before anything else (`COMMANDS` in `extract/src/main.rs`); a new command needs its row there.
- What the import wrote is told from what was there by the files' time of birth; the pictures come back the same from a new import.

## What the battle orders gain from (2 January 2027)

- `duel orders`, 400 pairs on each field. Counting what an attack costs the attacker is the gain: about 10 hundredths of
  an army on every kind of field, 60% of the fights. Weights of 1, 1.5 and 2 for the own loss play alike, 0.5 is worse. An extra
  value for the chance to destroy a unit outright gave nothing and is not in the game.
- Finding the way round obstacles alone (own loss at 0) wins no more fights between equal armies, but the attacker no
  longer stands before a wall or a chasm until time runs out: 8 of 250 walled cities against 74.
- Whole games (`soak-versus --mixed-only`, 6 seeds of 4 wizards, 150 turns), a wizard with the new orders against the
  old in the same seat: cities +1.7 +-0.4, battles won +8.5 +-1.8, units lost in battle -10.4 +-4.8. No game was over by then.

## What 400 games of the AI look like (2 January 2027)

Commit `9668beb4`, seeds 1 to 100 with each of 2 to 5 wizards, 1000 turns, rules of 1.31 (`original_1_3`, the default of `f4x-tools soak`; `soak_report.py`). "Chance" is
the wins of a group if all wizards of a game were alike, +- two standard errors.

- Every game was won, the last on turn 715. Two wizards: 75 of 100 by conquest. Three or more: 268 of 300 by the Spell of Mastery.
- Myrror is a handicap: 63 wins, chance 100 +-17. Its wizards live longer but have fewer cities and units.
- Race decides most: barbarians, halflings and lizardmen win 45 to 50%, high elves 9% (chance 30%), trolls 1 of 88 (chance 22).
- Warlord (45 wins, chance 28 +-9) and Alchemy (34, chance 25 +-8) are the strong retorts. The realm of magic makes no difference.
- Independent cities took the last city of 186 of the 563 defeated wizards, 58 of them before turn 100 (rival wizards: 3 by then).
- 48 of the original's 214 spells were never cast by a wizard, Sprites and Mana Leak among the common ones. Web is a fifth of all battle casts.
- Winners also train and cast more of nearly everything, because they live longer: a unit's or spell's share of wins shows nothing about its worth.

### Why the high elves lose, and the food bonus that starved cities

- It is their growth (-20 people a turn), not their starts: the same 104 games with growth 0 gave the elf seats 24 wins instead of 9 (chance 31),
  with the high men's growth, units and buildings 17. Their attacks succeed as often as others'; they have too few cities and soldiers from turn 75 on.
- The difficulty's food bonus counted for the farmers a city needs (`food_at`) but not for its hunger (`growth_rate`): a tenth of the city-turns
  of computer wizards shrank though the city showed food enough. Fixed on 2 January 2027; production of a computer wizard by turn 100 at
  difficulty 4 rose by 57 to 85%. Only the base game and 1.31 have such a bonus. The baseline above is from before the fix.
- Settlers from the city of the fastest-growing race won 258 of 480 mixed games against the AI without it (chance 240 +-22). High elves stay weak:
  6 of 79 seats (4 without it). Seven changes of settler and building settings (`economy`, `building`, `cities_wanted`) moved nothing beyond chance.

### The same 400 games after the fix

Commit `b4a4f0b1`, same seeds and seats.

- Games end sooner: the middle win comes 22 to 39 turns earlier for each number of wizards. Conquest (110 of 400) and defeats by
  independent cities (183 of 554, 70 before turn 100) are about as before.
- Races are closer: barbarians 35% (50% before), halflings 39% (46%), klackons 29% (36%); beastmen 32% (19%), draconians 27% (19%).
  Still below chance: high elves 14% (chance 30%), trolls 6% (25%), dwarves 6% (25%).
- Myrror 82 wins (63 before), chance 100 +-17: still low, but only just. Warlord 48% and Alchemy 39% stay the strong retorts.

### The same with Caster of Magic II

`--rules caster_of_magic_2`, same seeds and build.

- Every game was won, the last on turn 954, 219 of 400 by conquest (1.31: 107).
- Independent cities took out 265 wizards, 125 of them by turn 50 (1.31: 14) and 60 by turn 24, before raiders may come: a neighbour's first
  soldiers take the only city. Look here first; it blurs every other win rate.
- Chaos wins 40% (137, chance 96 +-16), Nature 20% (66, chance 92 +-16); under 1.31 realms were level. Warlord 54%, Astrologer and
  Channeler 44%. High elves are the weakest race again (19%). Myrror is an advantage here (43 wins, chance 28 +-9).
- For each turn alive a wizard casts twice the map spells and three times the battle spells of 1.31, and builds twice the units.
