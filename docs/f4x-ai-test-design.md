# f4x-ai: test design

`f4x-ai` is the computer player: one [`Ai`] per wizard (and per neutral race), which looks at the game and answers
with `Command`s sent through `Game::apply`, as a human does through the client (`docs/design.md` section 8). Its
parts:

- **the strategic AI**, about seventy modules (`lib.rs` `play_turn` calls them in a fixed order):
  - the economy, the builder, the taxes and alchemy;
  - research and spells (`wizardry`, `spellhelper`);
  - the army ledger and its jobs (`roles`, `dispatch`, `assembly`, `escort`, `pickup`, `reinforce`, `garrison`);
  - scouting, settling, ships (`naval`, `bridge`);
  - war (`war`, `war_plan`, `attack`, `raid`, `raze`);
  - diplomacy (`diplo_b*`, `opinion`, `memory`, `statecraft`, `trade`, `offer`);
  - the plan clock (`plan_clock`).
- **the battle AI** (`battle/order.rs`, `battle/cast.rs`): `next_command(&World)` gives the next `BattleCommand`
  of the side to move, and `install` names it the game's scripted battle player.
- **the controllers** (`AiController`, `play_round`), which `f4x-master` calls in each seat's turn.
- **the plans in a save**: `to_text` and `from_text`, `Ai::recall`, the import of older saves.
- **the levers**: `ai_strategy.ron` and `ai_battle.ron` in `f4x-def`, which the environment can override
  (`AIS_<NAME>`, `AIK_<NAME>`).

It reads `f4x-core`, `f4x-battle`, `f4x-def` and `f4x-master`. Nothing in the workspace below `f4x-tools` depends on
it. The frozen reference AI (`crates/f4x-ai-ref`) is outside the workspace and outside this plan.

This document says what the crate's tests must guard, from the ways a computer player can go wrong. It is written
from the code and the rules (`design.md` section 8, `ai-design.md`), not from the 625 tests there are today. The
way of working is the one of `docs/f4x-core-test-design.md` and `docs/f4x-battle-test-design.md`: a test comes
only for a need this document names.

## The boundary comes first

The game may one day run as a server, with each computer player a client of it. Such a client has no `World`
and no `Game`: it has what its player is told and a channel to send commands. So the AI must use only that
interface now. Testing that it plays fair while it holds the whole game would guard the wrong thing.

Today it does not. Master's `Controller` trait hands each seat `&mut Game` in `play` and `react`, and `&Game` in
`notice`. `Game` dereferences to `World`, mutably too. So the AI can read and change anything:

- **Reads.** 88 functions take `&World`, 24 `&Game` and 152 `&mut Game`. About 150 calls read
  `units()`, `economy()` and `map()` directly, on any square and any player (`units_at`, `army_at`, `unit_owner`,
  `city_production`, `lair_at`). Beside `PlayerView`, the AI asks the game for:
  - paths and reach: `find_path`, `reachable_squares`, `reaches_any`, `attackers_reaching`, `can_attack_onto`,
    `why_no_path`, `blocker_at`, `task_destination`;
  - diplomacy: `treaty`, `have_met`, `check_proposal`, `trespass_choices`, `trespassers`, `bound_by_treaty`,
    `war_age`;
  - the battle: `battle`, `legal_battle_casts`, `legal_unit_casts`, `preview_spell_damage`,
    `in_battle`, `max_battle_side`;
  - the turn: `round`, `game_over`, `waiting_attack`, `is_call_to_arms`, `map_news`, `levers`, `tally`;
  - the shortfalls: `upkeep_shortfall`, `treasury_shortfall`.
- **Writes.** It sends commands through `Ai::order` and `Ai::send`, but also through direct `game.apply` calls in
  `economy.rs`, `wizardry.rs`, `diplo_b_talk.rs` (twice) and `task_writer.rs`. *Since then:* all of them,
  `Ai::submit` too, go through `gateway::send`, the one caller of `Game::apply`, and `crates/f4x-ai/clippy.toml`
  refuses `Game::apply` anywhere else. Some still send as another player (the answer to a
  threat) or probe (a tax rate, a power split): `gateway.rs` lists them. It also runs the game's vision
  cache itself (`keep_for_turn`, `drop_kept`, `begin_kept_budget`, `end_kept_budget`).
- **The battle AI.** *Since task 943:* it reads the `Battle` alone (`next_command(&Battle)`), and each AI seat plays its own
  side through `Controller::fight`. The battles no seat plays (a human's auto-resolve) are played by the brain the host names for its `Game` (`Game::set_battle_brain`, `f4x_ai::battle::brain()`; task 950): the AI's test games name it too, and a game reloaded from a save needs it named again. Tests below the AI use `f4x_battle::testutil::drive::battle_policy`.
- **Shared memory.** The AIs share their memories through the game's `Diplomats` table, so that one AI can
  answer a proposal made to another. *Done, step 4:* each AI keeps its own.
- **Events.** `notice` hands every AI every event of every step, not only those its player is told.
- **Diagnostics.** The refused-order log reads the world to explain a refusal (`rejection_detail`,
  `side_detail`, `step_detail`). That is the host's job, not the player's.

### The work (task 906)

1. **A seat.** `f4x-master` gets a `Seat`: it holds the game and the player privately and offers only
   - `view()`, the player's `PlayerView`;
   - `send(Command)`, which applies it for the player and returns the events or the refusal;
   - what a player's screen shows of the turn: the round, an attack waiting, a proposal made to it.

   `Controller::play` and `react` take a `Seat`, and `notice` takes the events the player is told.
   *Built:* `f4x-master/src/seat.rs` (the master's table of who plays which player is `PlayerSeat`).
   Until the AI reads only `PlayerView`, a `Seat` dereferences to `&Game` (never `&mut`), and
   `Seat::game_mut` serves the hosts that play a player by hand and the reference AI; the AI's
   controllers still take the game from it until its functions take the `Seat`. The host
   (master) runs the vision cache around a seat's turn, and keeps the refused-order log with its details.
   *Since then:* the AI's functions take `&mut Seat` (tests make one with `Seat::new(&mut w, P0)`), the seat
   keeps the caches around a turn and a round of city builds (`Seat::kept_turn`, `Seat::kept_budget`), and
   `clippy.toml` refuses `Seat::game_mut` in the AI; `gateway.rs` lists where it still reaches past the seat.
   The refused-order log is still the AI's.
2. **The queries.** Each query above that a player may ask moves into `PlayerView` and answers from what the
   player knows: a path over the squares it has seen, the treaties it is party to, the battle as its side sees
   it. A query a player may not ask goes away, and the AI does without it.
   *Begun:* the tax and power-split probes, which set a rate or a split to read the forecast, are questions of
   the view now: `PlayerView::budget_at_tax` and `income_at_split`, which change nothing (core tests them
   against the rate or split really set).
   *Measured 5 December 2026,* with `Seat`'s `Deref` taken out for a build: 557 places in the AI still reach
   the game. 347 pass it to one of 99 functions that take `&World` or `&Game`; 66 of those are the diplomacy
   AI (`trade`, `opinion`, `statecraft`, `memory`, `diplo_b*`), which judges as the player asked (`rate(game,
   judge, asker, ..)`) and so moves with step 4. About 120 are the turn's public facts, which the seat now
   answers itself (`Seat::round`, `game_over`, `content`; the levers through `Levered for Seat`). The rest
   are some 30 kinds of question (treaties, paths, the battle, the shortfalls) for the view.
3. **The AI's functions** take `&PlayerView` (or the `Seat`) in place of `&World` and `&Game`. The battle AI
   taking the battle as its side sees it, and the host driving each side's battle commands, is task 943.
4. **One AI, one player.** Each AI keeps its own memory and answers only for its own player. The `Diplomats`
   table stops being a shared channel between AIs.
   *Done 5 December 2026.* A proposal waits for the player asked until the master asks it (`Controller::react`),
   counter-offers included, so two AIs negotiate over the end of the proposer's turn and not inside it
   (`statecraft::propose` no longer settles at once). `answer_proposals` and `settle` are gone; the client asks
   the AI of the player it proposed to (`App::answer_proposals`), and `answer_resales` takes the host's AIs.
   Measured with `soak-versus` (16 seeds, 300 turns, 4 wizards): mixed games 2 won by each side, 28 without a
   winner; the diplomacy counts of the new AI within those of the reference (accepted proposals 3.9 to 4.1 a
   wizard and game, trades done 2.2 to 2.5).
   *The opinions narrowed (5 December 2026, `docs/player-knowledge.md`):* the AI's feelings read what their owner
   knows. soak-versus: mixed games 2 won by each side, 28 without a winner; diplomacy counts as the reference's.
   In the new-only games the wizards were at war 33 turns of 300 against 47 in the run before (an empire is now
   judged too large by the cities found of it, fewer of them); one set of 16 seeds, so noted, not acted on.
   *The diplomacy narrowed (5 December 2026):* trade, statecraft, stance, talks, bargains and calls to war read
   through the view. First measured, trades fell to 0.6 a wizard and game against 2.4 (proposals accepted 1.9 against
   3.9): the AI asked for another's unit only when it saw that unit was not the last defender of its city, and it
   rarely sees inside another's city (found by asking the old and the new code for their offers on the same saves).
   The user decided the asker does not know where another's units stand, so it no longer guesses that; the owner
   weighs it when it answers. Measured again: mixed games 1 won by each side, 30 without a winner; trades done 2.2
   (reference 2.4), proposals accepted 3.5 (3.9), refused or lapsed 12.7 (9.0: more asks the owner turns down).
   *Units traded by kind and level (task 910, 5 December 2026):* a trade names a unit lot, the giver picks the unit
   (the AI one that is not the last in its city), and it appears at the receiver's summoning circle. The reference
   was repaired to name lots too; it picks no unit, so the core sends its least experienced. soak-versus: mixed
   games 0 won by the new AI, 2 by the reference, 30 without a winner; trades done 2.1 (reference 2.4), proposals
   accepted 3.8 (3.8), refused or lapsed 12.1 (7.3).
   *The turn's own questions (5 December 2026):* the shortfalls, the trespass answers, the own units' attacks, ways,
   ships and items, the sales, the room on a square and the refused-order log's details are questions of the view
   (`player/view/turn.rs`); `Travel::of` builds the doors from the view; the battle AI's sender is a `gateway.rs`
   exception (task 943). The drift pins did not move. With `Seat`'s `Deref` taken out, 3 places remained, all the swap
   of maps (`map_swap.rs`), which read how much of the world the other has explored.
   *The boundary closed (5 December 2026):* the user chose that the Diplomacy screen shows, by the swap of maps, how
   many squares the other's map holds and how many of them are new (`PlayerView::map_news`); the AI reads the same.
   `Seat`'s `Deref` is gone; the reference AI, kept as it was, wraps the game in a seat of its own (`src/seat.rs` of
   the local copy). The AI's notice, feelings and soak notes take its view; the host's side (`controller.rs`,
   `offer::answer_resales`) holds the game. The drift pins did not move. What the view still answers beyond the
   player's knowledge (paths over unexplored squares, the positions of unseen units, every event to `notice`) is
   tasks 951 to 953.
   soak-versus (16 seeds, 300 turns, 4 players): mixed games 0 won by the new AI, 2 by the reference, 30 without a
   winner, as in the run before; trades done 2.2 (reference 2.4), proposals accepted 3.6 (3.8), refused or lapsed
   11.3 (7.3).

**Steps that move nothing and steps that do.** A step that only reroutes (a `game.apply` through `send`, a
query moved unchanged into `PlayerView`) must leave the play the same: the drift pins of class 10 stay equal.
That is why the pins come before the work. A step that narrows what the AI knows (a path over seen squares
only) changes its play rightly. Such a step refreshes the pins and is measured by `soak-versus` against a
reference forked before the work.

**Later, for a real server.** `PlayerView` borrows the `World` today. A network client would back it with its
own copy of what the player was told, and commands would name units by serial rather than by entity. Once the AI
uses only `PlayerView` and `send`, that change is behind the interface and does not reach the AI.

### The guard against regressions

- **Types.** Nothing hands the AI a `World` or a `Game`: its controllers get a `Seat`, and `PlayerView` has no
  way back to the world.
- **A lint.** `crates/f4x-ai/clippy.toml` lists `World`, `Game` and `Game::apply` as disallowed types and
  methods, so `cargo clippy --workspace --tests` fails where one comes back. Test support that builds a world says so
  with an `allow` on its module, and only there: a test builds the world, then hands the AI a `Seat` over it.
  *Built (task 906):* the types are refused; the allowances are the test modules (`testworld.rs`, each `mod tests`,
  the integration tests' root), the host's side (`controller.rs`, `offer::answer_resales`) and the battle AI
  (`battle/cast.rs`, until task 943).
- **What is left to test.** Whether `PlayerView` itself answers only what the player may know is core's
  question (`docs/f4x-core-test-design.md`, class 10): a metamorphic test that changes only hidden things and asks for
  the same answers. Whether `send` is the only way in is the types' and the lint's.

## Why an AI needs its own kind of testing

An AI has no rule of its own to be right about. A wrong choice still makes a legal game, and the soaks measure
whether it plays well (`ai-design.md` section 11, `docs/testing.md` "Soaks and AI comparisons"). So the tests do
not judge how well it plays. They guard the things it must never do, whatever it chooses:

- **reach past its seat.** It sees more than a player sees, or changes the game other than by a command a
  player could send (`design.md` section 8, the two rules). After task 906 the interface itself prevents this,
  and the tests only check that the interface still holds.
- **waste or jam its turn.** It sends commands the game refuses, sends the same refused order every turn, leaves
  a unit without a task for ever, or keeps a plan whose target is gone.
- **break the game around it.** It panics, does not end its turn, takes ever longer, or plays a battle that
  never ends.
- **play differently from the same inputs.** It plays otherwise after a save and a load, plays otherwise in two
  runs, or lets an environment variable or the order of a hash map choose.
- **lose touch with the content.** A lever, spell, building or unit appears that the AI never reads or values.

Its decisions are the other half: one module, one situation, the choice it makes. Those are examples, and the
625 tests today are mostly that (class 11).

## What the crate's tests can and cannot use

- **Real games.** A game is made by `f4x-newgame` from the shipped content, as the soaks make it. The
  hand-made `testworld` (two islands, one wizard on each) is for the decision tests. Every class that plays
  whole rounds reads **one set of played games**. It is made once per test process and shared, so a round is
  played once for all the classes that look at it. Today three whole-game tests take 14 to 25 s each, and they
  are most of the crate's 34 s.
- **The game's own checkers.** The world's invariants are core's (`f4x_core::check::world_problems`), and the
  battle's are `f4x_battle::testutil::battle_problems`. The tests here call them after each AI turn and each
  battle command. They are no rule of this crate, but an AI is the fastest way to reach strange states, so it
  is also where those checkers are run most.
- **Shipped content and the shipped levers only.** They are read through `f4x_def::testdir`. Units and spells are
  named by number with the alias as a comment. No number of the rules and no lever value is typed into a test.
  A test that needs another lever sets it on a copy through its type, never through the environment.
- **No reference AI.** `f4x-ai-ref` is never a dependency of a test.
- **What belongs elsewhere:**
  - whether the AI plays well: the soaks and `soak-versus`;
  - win rates of units: the duels;
  - whether a command is legal, and whether `PlayerView` answers only what the player may know: core;
  - whether a battle follows its rules: `f4x-battle`;
  - the difficulty bonuses: core and the settings.

## The play matrix

A *game* is `(seed, wizards, settings, rounds)`:

- **wizards**: 2, 4 and the most the settings allow. One game has a single wizard, and one has the neutral races
  and the monsters with no wizard left standing.
- **settings**:
  - the shipped defaults;
  - every difficulty level;
  - a game with the difficulty bonuses set to none through the advanced settings;
  - heroes off, lairs off;
  - Mastery off;
  - the smallest and the largest map.
- **seeds**: the soak seeds that put the wizards on separate land masses and on separate planes (ships, towers
  and Plane Shift are played), and some that put them close (war early).
- **situations made on purpose**, by commands from a starting game:
  - a wizard with no city, or only its fortress;
  - no gold and no mana;
  - at war with everyone;
  - another wizard keeping Time Stop going;
  - a wizard defeated in the middle of a round;
  - a wizard casting the Spell of Mastery;
  - a save of an older format, with the plans' `roles` and `assemblies`.

The normal run plays a cut of it: each setting once, a few dozen rounds, in a few seconds over the shared set.
The deep run (`F4X_DEEP=1`) plays every game of the matrix for hundreds of rounds, as `f4x_def::testdir::deep`
says.

## The failure classes (objectives)

### 1. The AI reaches past its seat

After task 906 this is held by the types and the lint above, not by a test of play. What a test adds:

- **The turn is its commands.** The seat records what the AI sends. A clone of the game from before the turn,
  with the same commands applied by the test, equals the game after the turn. This catches a write the types
  let through (a cache, an interior mutability, a static).
- **No back channel.** The source check (in the manner of `scripts/imaginary_tests.py`) finds no `static`
  with interior mutability, thread-local or global that carries state between AIs, beyond `LAST_ORDER` (for a
  panic report) and the levers read once.
- **The lint is on.** A test reads `crates/f4x-ai/clippy.toml` and checks that it still lists `World`, `Game`
  and `Game::apply`, so the guard cannot be dropped quietly.

*Built (5 December 2026, `c1_seat.rs`):* the turn is checked over whole games: every game of the cut is recorded
from its first round and played again from its record (the commands and the turn order's steps), and the world and
the generator's draws end equal. The master's own resume state, which a save carries, is left out of the
comparison. A planted draw past the seat (`seat.game_mut().next_u64()` after a turn) fails it. The source check
lists four kept statics (the levers read once, `LAST_ORDER`) and flags any other static, thread local, clock or
generator.

### 2. The AI sends commands the game refuses

A refused command is a wasted step at best. At worst it is a loop: the same order refused every turn, and a unit
that never moves again. The AI keeps its refusals (`record_refusals`, `take_refusals`) with the line that sent
them, and the soaks count them, but no test bounds them.

**Guard:** over the played games of the matrix, with the refusals recorded:

- every refusal's reason is on a list of the **refusals the AI may meet**, each with why it cannot be known in
  advance. An example is a walking order stopped by a stack that moved in since the AI looked, which
  `retry_blocked` sends again. Any other refusal fails the test, naming the sending line and the reason.
- the same command from the same line is not refused in two turns running.

The list starts from what the soaks show today (the refused-order log). Each entry that comes from a mistake of
the AI is a finding, not an entry.

*Built (5 December 2026, `c2_refusal.rs`):* the shared play keeps each AI's refused-order log (`record_refusals`;
the log leaves out the refusals the AI asks for on purpose, `Keep`). The reasons are matched without their detail.
The list was started from the cut played deep (300 rounds, 7 games): `NoPath(CutOff)` (a way over unexplored
squares), `NoPath(OnlyThroughFullSquares)` and `OrderFailed StackFull` (stacks that moved in since), and
`Site(NoSite)` (the probe of a site whose guards cannot be seen). Four more were mistakes: findings 912 to 915
below, which `FINDINGS` in the test lets through until their tasks are done. Task 915 left `BadPassenger` on the
list the AI may meet for one case only: a walk to the boarding tile that core stopped (a fight on the next step),
after which the look over the passengers drops the unit and the AI books it again; a loop of it is still a finding. The loops found are findings 913 and 916 to 918
(`LOOP_FINDINGS`); 913 and 916 to 918 are done, each found by replaying the deep run's record to the round of the
refusal and looking at the game there. The normal run's 15 rounds meet only
`NoPath(CutOff)`; the deep run is where this class finds things.

### 3. A turn panics, does not end, or grows without bound

`play_turn`, `react`, `answer_resales` are called by every host at every turn.

**Guard:**

- **No panic** over every game of the matrix and every situation made on purpose. After each turn, core's
  `world_problems` is empty.
- **The turn ends.** `play_turn` returns, and a round of `play_round` moves the round on. The commands the AI
  sends in one turn are counted and bounded by what its player holds: a fixed part and a part for each unit and
  city. No figure of the game bounds the AI's bookkeeping commands (about 25 a turn whatever the player holds,
  5 December 2026, many of them empty: `ReleaseMany` of no unit, `TidyMusters` several times), so the bound is a
  ceiling of twice what was measured, named in the test: it catches a loop, it does not rate the play.
- **Time.** No wall clock is asserted in the normal run. The deep run reports the slowest turns, so that one
  path search too many shows up (`headless-ai-performance.md`).
- **The defeated and the gone.** A defeated wizard's AI sends nothing. A player that is neither a wizard nor a
  race player sends nothing. When the game is over, nothing is sent.
- **Scores.** Many choices are `f32` scores. A NaN or an infinity in one can make a sort panic or depend on the
  order of the list. Every score a module ranks by is finite over the played games. This means a debug assertion
  at each ranking, one helper the modules share, and that helper sorts with `total_cmp`.

*Built (5 December 2026, `c3_robust.rs`):* over the played games of the cut, each call of a computer player's
controller is watched: core's checker after it, the round moved on by each round, nothing sent by a defeated
player or after the game's end, and the ceiling on commands.
*Built (7 December 2026, task 920):* `c3_situations.rs` plays worlds made on purpose (two islands, a rival across
the planes, a strait, a land crowded with cities, a stack at the enemy's door, no gold and no mana, an army alone)
with core's checker after each round; the deep run prints its ten slowest calls
(`the_deep_run_reports_its_slowest_turns`, run it with `scripts/test_deep.sh --no-capture`; 27 531 calls, the
slowest 1.2 s); every score is ranked by `Rank::rank_cmp` (`src/rank.rs`: `total_cmp` and a debug assertion that
the score is finite), and a source check flags a `total_cmp` or `partial_cmp` anywhere else.

### 4. The same inputs give another play

The soaks, the replays, `soak-versus` and the saved plans all rely on this (`ai-design.md` section 1, rule 3).

**Guard:**

- **Determinism.** Two AIs made the same way, on two clones of a game, send the same commands for a whole game of
  the cut. Each `HashMap` has its own random hasher, so this also catches an iteration order that reaches a
  choice.
- **Plans in a save.** At every round of the cut, the AI is written with `to_text` and read back with
  `from_text`, and the game is saved and loaded by the game's own path. The play that follows equals the
  straight play, command for command. Today this is checked once, for one game (`rounds.rs`). The text of the
  same plans is the same every time (`persist::sorted`).
- **Older saves.** Plans with the old `roles` and `assemblies` go into the army ledger once, and the play that
  follows equals a game whose ledger already had them.
- **The environment.** The tests run with no `AIS_` or `AIK_` variable set. A test asserts that none is, so an
  override left in a shell cannot make the suite pass or fail. The overrides themselves are tested by setting a
  lever through the override function, not the environment.
- **No dice of its own.** The AI draws no random number of its own. The source check of class 1 flags any
  generator or clock it constructs.

*Built (5 December 2026, `c4_persist.rs`):* each game of the cut played again, straight and with a save and a load
at the end of every round (new AIs recalling the plans), against the shared play: the same record entry for
entry, the same world and draws, the same plans. The environment holds no override.
*Built (7 December 2026, task 920):* older saves: at the end of every round each AI's ledger is written into its
plans as the old `roles` and `assemblies` and taken out of the world; the game ends as the straight play does (a
player that fell out in the last round keeps them in its plans, it gets no turn to take them back).

### 5. The battle AI orders what the battle refuses, or plays a battle that never ends

`next_command` is called for every command of every battle a computer side fights, including the auto-resolve of
a human's battle.

**Guard:** battles in a world, one for each case of `f4x-battle`'s matrix (its `testutil`: the cases, the stub
world, `battle_problems`), built through core, with the AI on both sides:

- every command it gives is accepted. A cast passes `check_aim`.
- after every command, `battle_problems` is empty.
- every battle ends by the turn limit at the latest.
- the wizard's spending in a battle stays within the budget the strategic AI gave it (one example exists, in
  `cast.rs`).
- a side under Confusion, Possession or Time Stop is ordered as its rules say: the battle accepts the command and
  the side to move is the one asked.

The battle AI's choices against expected numbers are no test (memory "no tests on unit ratings"). Its value
functions keep their property tests (class 7).

*Built (7 December 2026, task 921, `c5_battle.rs`):* since task 943 the AI reads a `Battle` alone, so the cases are
played directly in `f4x-battle` terms, with no world built through core: the matrix moved from that crate's test
support to `f4x_battle::testutil::matrix`, and both crates play it. Each wizard is given every spell a battle can
play at its listed cost (the matrix's wizards know none). Each command is carried out by `testutil::act` (a cast
goes through the battle's own price, ward and `check_aim`), and `step_problems` and `battle_problems` follow it.
The normal run plays the 453 cases (a part of them in the tests that play each case more than once); the deep run
plays one case in 24 of the 39,000, because the AI searches every spell and aim at each command (one in 4 takes five
minutes and passes). The tests: every case ends, every command is accepted and orders a unit of the side to move; a budget made for
each case from half of what the unlimited fight cost the wizard in casts is kept; Confusion on every unit lends
units to the enemy and the orders are still accepted and for the side to move; a unit taken by Possession on each
side is ordered by the side it fights for. Time Stop has no effect in a battle (the wiki's article says combat is as normal; the original's
`HELP.LBX` says nothing of combat), so no test of it is here. The spending is counted from the casts, not from the
reserve, because a Mana Leak field drains the reserve apart from any cast.

### 6. Plans that never end, and units left without a task

The army ledger, the war plan, the sites, the naval plan and the campaign are kept from turn to turn. The way they
fail:

- a unit in the ledger that is dead or no longer the player's;
- a task whose target is gone;
- a plan older than the plan clock allows;
- a unit with no task for ever (counted as "units adrift" by the soak).

**Guard:** an independent checker `plan_problems(&Ai, &Game) -> Vec<String>` (in `testutil`), written from what the
plans mean:

- every unit in the ledger exists and belongs to the player;
- the campaign, the war plan's target and the naval plan's landing are places the player knows of;
- no plan is older than its limit on the plan clock;
- a site in the site book is not a city;
- a city marked threatened is the player's.

It has a negative test per rule (a plan broken on purpose) and runs after every turn of the played games. A unit
that stays without a task beyond a bound read from the levers fails it.

*Built (7 December 2026, task 922, `c6_plans.rs`):* the checker reads the plans as the text a save keeps
(`Ai::to_text`) and the ledger as its own text, so it needs no accessor on `Ai`; it runs at the end of each
player's own turn (the shared play's controller around the AI's, `support::Watched`), not after the round, because the site book and the threatened
list are made in the AI's turn and another player's move later in the round makes them old. Two rules are
stated for that: a site that is a city is a problem only while the book agrees with the world on how many cities
there are (a book made earlier is made anew on the AI's next turn, `SiteBook::refreshed`); the bound for a
unit awaiting orders is `plan_timeout_turns`, and only soldiers count (`UnitDef::is_fighter`, as the roles
audit) that stands in the field: a soldier in a city of its own is the spare the city keeps on purpose
(`garrison.late_spare`; `garrison::thin_out` lets it go late in the game; task 971). In the deep run settlers and
magic spirits wait longer than that (task 970).

### 7. The code and the content disagree

The AI reads the levers, and it values every spell, building and unit of the content.

**Guard:**

- **Every lever is read.** For each lever the levers' `each` lists, a source check finds it read in the crate.
  A lever no code reads is a finding: it is removed, or the code that should read it is found.
- **Every spell has a kind.** Every spell of the content is sorted into a kind the AI casts, or is named as one
  it does not cast, overland and in battle (two tests exist: `spells_are_sorted_into_the_kinds_the_ai_casts`
  and `every_battle_spell_has_a_value_or_waits_for_what_it_needs`). The same holds for every building the
  builder can choose and every unit it can hire or build: each has a value, or is named.
- **Value functions:**
  - every value is finite;
  - a unit immune to a spell's damage gets none of its value;
  - a stronger unit or stack is never worth less;
  - the order of a list does not change its value;
  - the value read from the content changes when the content changes, which is tested on a copy.
- **Numbers by alias.** Every `N /* alias */` in the tests names that unit or spell (the check of
  `f4x-battle` class 8, shared).

*Built (7 December 2026, task 923):* the lever and alias checks are in `c7_coupling.rs`; the rest is inline, where the
private functions are.
- **Levers** (`every_lever_is_read`): each lever of the strategic and the battle AI is read as a field in the code of
  `f4x-ai`, `f4x-core` or `f4x-master` (the transport levers are read by core's `voyage.rs`, since task 830), tests and
  comments left out. No lever was unread.
- **Spells:** overland, `every_overland_spell_is_cast_for_an_intent_or_left_alone_on_purpose` (task 509, `LEFT_ALONE`);
  in battle, `every_battle_spell_has_a_value_or_waits_for_what_it_needs` and the new
  `the_worth_of_every_battle_spell_on_every_unit_is_finite_and_nothing_for_the_immune` (`battle/cast.rs`): every spell
  against every unit of the content as the one enemy is worth a finite number, never negative, and nothing when the
  damage engine stops the damage (the preview has no odds) or the unit is immune to a slaying spell. Note the two
  tests of immunity in `f4x-battle` differ (`stops` for damage, `meets` for slaying): Psionic Blast on skeletons is
  worth something because the engine does not stop it.
- **Buildings and units** (`builder.rs`): every building is in the autobuild order, adds to a stat the builder asks
  for, lowers unrest or leads to a unit, or is named (`BY_THE_LIST_ONLY`: the war college); every unit is a fighter,
  a settler, a worker or a ship.
- **Strengths** (`view.rs`): `unit_strength`, `stack_strength`, `fighting_strength` and `party` over a unit of every
  type: finite, never negative, never lowered by a unit added, the same in any order. *Not tested:* that the value
  follows a changed copy of the content: `unit_strength` is core's measured rating (`unit_power`), whose table no test
  enforces.
- **Aliases** (`every_number_with_an_alias_names_the_row_of_its_alias`): every `N /* alias */` in `src` and `tests/it`
  names a unit, spell, ability, building, race, item, terrain or feature of that alias. It found `104 /* spearmen */`
  and `113 /* paladins */` (the aliases are `high_men_spearmen` and `high_men_paladins`), now corrected.

### 8. Diplomacy answers

`Ai::react` answers a proposal made to its player: when the master asks it at the end of a turn, or at once when
a human waits on the diplomacy screen. Each AI answers with its own memory.

**Guard:**

- a proposal is answered in the call;
- the same state gives the same answer;
- an answer the core would refuse is never sent;
- the memory table after a save and a load equals the one before;
- a wizard defeated or gone is never answered nor approached.

Diplomacy changes only by a player's decision (memory "core never changes diplomacy"). The core tests that side,
and here only the AI's side of it is tested.

*Built (5 December 2026, `c8_diplomacy.rs`, task 924):* each game of the cut is played again to its end, and there
each wizard that has met another proposes it every kind of deal (core refuses those that do not fit; 24 in the
normal run). The one asked answers at its own seat: nothing is left waiting, nothing is refused, and an AI read again
from its saved plans gives the same game. The plans of every AI write the same text after a save. No refusal of the
played games is `Diplomacy(NotWizards)`, and after a wizard with a proposal waiting is defeated, neither the one
asked nor any AI's turn deals with it. That last check found a proposal of a defeated wizard left waiting, which the
AI answered and the game refused: core now lets it lapse on the defeat (`the_proposals_of_a_defeated_wizard_lapse`).

### 9. Whole-game capabilities

A few things the AI must be able to do at all:

- cast the Spell of Mastery and win;
- find the world by ship from an island;
- cast Earth Lore and see more;
- scout further than the garrison walks.

These are the four ignored tests of `tests/it/c9_capability.rs`, moved from `behaviour.rs` (task 925). A fifth,
that the AI stops making settlers once it has the cities its objective wants, was dropped: the AI settles on while
there is ground for a city (`economy.rs`), so the rule it guarded is gone. They stay ignored (slow), are run when
the AI changes, and are listed in `docs/testing.md`. Each asserts only that the capability happens within a bound read from the
game, never how well.

### 10. A change moves the AI's play without being seen

`f4x-master`'s drift pins play rounds without the AI, because master does not depend on this crate. Without pins
of its own, a change to the core, the content or the AI moves the soaks, and the soaks are seen only when someone
runs them.

**Guard:** pinned digests of a few played games of the matrix, in `tests/pins/ai_drift.txt` (`tests/it/c10_drift.rs`).
The games are played as the soak plays them: one `Ai` for each wizard and each race player (`computer_ais`) under
the master, kept across the rounds, each with its own memory. Today: 2 wizards (seed 5) and 4 wizards (seed 9),
digested at rounds 10, 40 and 80 (about 5 s). A line is the world's save cut at its fields and hashed, plus the
hash of each AI's plan text (`plan_N`, wizards and race players), using `f4x_def::testdir::pin`.
A failure names the games and the fields that moved. Refreshing is
`F4X_REFRESH_PINS=1 cargo test -p f4x-ai --test it c10_`, and `scripts/refresh_records.sh` refreshes them with the
others. They are no rule: they say what the AI does today, so that a move is seen and reviewed.

### 11. Decisions

One module, one situation, one choice: a city with an enemy stack near calls in its troops; a curse is not cast
on a neighbour at peace; a ship parks in the strait as a bridge. These are the 625 tests of today, mostly inline
on `testworld`. They stay as the examples of the crate, reviewed against the rules below, and are moved onto a
`Seat` as task 906 changes the functions they call. Those that classes 2, 4,
6 or 7 replace for every game or every spell are removed with a successor named in a table, as for the battle.

## What a test here may not do

- Carry a rule of the game or a lever's value. It reads it from the content, the levers or the game.
- Assert how well the AI plays: games won, battles won, turns to a win. That is the soaks' job.
- Test unit ratings, or a choice against expected numbers of strength.
- Read an `AIS_` or `AIK_` variable, or depend on one being unset without asserting it.
- Depend on the reference AI.
- Assert the wording of a refusal: it is matched by its variant.

## The suite

The integration tests are `crates/f4x-ai/tests/it/`, one test program:

| Module | Class | Holds |
|---|---|---|
| `support.rs` | | the play matrix's cut, the controllers watched, the shared played games and their record |
| `c1_seat.rs` | 1 | the turn is its commands; no back channel; the lint is on |
| `c2_refusal.rs` | 2 | refusals over the played games against the list of those the AI may meet |
| `c3_robust.rs` | 3 | no panic, the turn ends, the count of commands, the defeated, finite scores |
| `c4_persist.rs` | 4 | determinism, plans through a save at every round, older saves, the environment |
| `c5_battle.rs` | 5 | the battle AI over `f4x-battle`'s matrix, with its checker |
| `c6_plans.rs` | 6 | `plan_problems` and its negative tests; units adrift |
| `c7_coupling.rs` | 7 | levers read, kinds of every spell, building and unit, value properties |
| `c8_diplomacy.rs` | 8 | answers to proposals |
| `c9_capability.rs` | 9 | the whole-game capabilities (ignored) |
| `c10_drift.rs` | 10 | the pinned digests |

The cut is played once for each build of the test binary and each content: nextest runs every test in a process
of its own, so a `OnceLock` alone would play it again in each. The first process plays it and writes the record
(`target/tmp/ai_played/`, keyed by the binary and the content's fingerprint); the others wait for it and read it.
The shared play lets the AIs fight their own battles (`Watched` hands `defers_fights` and `fight` on, as in a game)
and runs the checker of class 6 after each AI's turn (`Played::plan_problems`), so `c6_plans` plays no game of its
own. Class 10 plays games of its own (longer, at fixed checkpoints) and keeps its pins.

In `src`, the decision tests of class 11 stay inline, on `testworld`. The command recorder, `plan_problems`, the
play matrix's games and `testworld` itself move to `src/testutil.rs` behind a `testutil` feature, so that
`f4x-tools` (the soak) can run the same checkers.

## Order of work

1. `testutil`: the shared played games. Class 10 (the pins) on them, so that the boundary work can show which of
   its steps move nothing.
2. Task 906, the boundary, step by step as above. Rerouting steps keep the pins; narrowing steps refresh them
   and are measured by `soak-versus`. The lint goes on when the last `&World` is gone.
3. Class 1 on the seat; then classes 3 and 4 (robustness, determinism and saves) over the played games.
   *Built 5 December 2026,* but for the made situations, the finite scores and the older saves (see each class).
4. Class 2, starting the list of refusals from a soak's refused-order log. Each mistake found is a finding.
   *Built 5 December 2026,* from the cut played deep; findings 912 to 918.
5. Classes 5 and 6 (`plan_problems` with its negative tests); then 7 and 8 (tasks 921 to 924). What step 3
   leaves is task 920.
6. Class 9, moved from `behaviour.rs` (task 925). *Built 11 December 2026.*
7. Class 11: the existing tests reviewed against the rules above. Those replaced are removed, with a table of
   successors (task 926).
8. A mutation pass (task 927) (`scripts/test_deep.sh --mutants`), with its findings below:
   - on the guards: `lib.rs` (`order`, `send`, `retry_blocked`), `plan_clock.rs`, `roles.rs`, `dispatch.rs`
     (`revalidate`);
   - on `battle/order.rs` and `battle/cast.rs` (the commands they give).

   A mutant that survives in a weight or a score is expected: that is what the soaks measure. Only survivors in
   the guards count.

The normal run of the whole crate is to drop from 34 s to a few seconds, by sharing one set of played games. The
deep run and the long games are for a failure, a release or the night.

## Findings

From class 2's deep run, 5 December 2026 (each a task, and an entry of `FINDINGS` in `c2_refusal.rs` until done):

| Task | Refusal | Sent from | Count (7 games, 300 rounds) |
|---|---|---|---|
| 912 (done) | war declared by a race that lost its last unit this turn, `Diplomacy(NotWizards)` | `diplo_b_stance.rs` `declare_on` | 2 |
| 913 (done) | a scout sent to the other plane, `NoPath(OtherPlane)` | `scout.rs` | 22 |
| 914 (done) | a raid party refused `StackFull` where it fits | `raid.rs` | 12 |
| 915 (done) | passengers walk elsewhere, `BadPassenger` | `pickup.rs` | 99 |

The loops (the same command, line and reason in two rounds running; `LOOP_FINDINGS`):

| Task | Loop | Sent from | Count |
|---|---|---|---|
| 913 (done) | a scout sent to the other plane again | `scout.rs` | 15 |
| 916 (done) | a scout sent again on a cut-off way (most of it waiting for a ship) | `scout.rs` | 1473 |
| 917 (done) | a voyage cut off again (its units left behind in a port) | `pickup.rs` | 131 |
| 915 (done) | a passenger dropped again (after 917) | `pickup.rs` | 4 |
| 918 (done) | the same empty site probed again (monsters stood on it) | `assault.rs` | 25 |

From class 1's deep run, 5 December 2026: the largest map's game does not play again from its record
(`Unresolved`, task 919, done). The normal run's 15 rounds do not reach it. The cause: a compound command
(`CheckTasks`) that moved a ship and had another of its orders refused was dropped from the record, its move kept.

From class 3's measure, 5 December 2026 (task 929): a turn sends about 25 bookkeeping commands whatever the
player holds, many of them changing nothing.

## Successors

The tests removed because a class replaces them:

| Removed | Successor |
|---|---|
| `rounds.rs` `the_second_ai_plays_on_the_board_the_first_left` | `c4_persist.rs` `the_same_game_played_again_is_the_same_game` |
| `rounds.rs` `a_game_loaded_with_the_ais_plans_plays_on_as_the_saved_one_would_have` | `c4_persist.rs` `a_game_saved_and_loaded_every_round_plays_as_the_straight_one` |
| `rounds.rs` `a_replay_of_a_game_between_ais_writes_their_unit_tasks_again` | `c1_seat.rs` `the_games_are_their_commands` |

## Open questions

- **The tests there are.** The battle crate's tests were removed first and rebuilt. Here the 625 tests are
  mostly decision examples on `testworld`, which class 11 keeps. The suggestion is to keep them and add the
  classes beside them, removing only those a class replaces, rather than removing them all first.
- **The two allowed exceptions** to rule 2 (a player's whole strength from the tally, an unseen lair's apparent
  strength until task 851) become `PlayerView` queries like any other, named as exceptions in `PlayerView`
  rather than in the AI.
- **The pins during task 906.** Many steps narrow what the AI knows, and each refreshes the pins. The suggestion
  is that each such step is its own commit, with its `soak-versus` line in its message.
- **The pins of class 10.** They move with every change to the AI's play, which is most changes to this crate.
  The suggestion is a few games, few checkpoints, and one refresh command, so that a move costs a reviewed
  refresh and nothing more.
- **Refusals.** Should the list of refusals the AI may meet be a list of reasons (any number allowed), or reasons
  with a bound on how many per game (class 2)? The suggestion is reasons only, plus the rule that the same command is not
  refused two turns running.
