# f4x-ai: test design

`f4x-ai` is the computer player: one `Ai` per wizard (and per neutral race), which looks at the game through a
`Seat` and answers with `Command`s, as a human does through the client (`docs/design.md` section 8). Its parts:

- **the strategic AI**, about seventy modules (`docs/ai-design.md`): economy and builder, research and spells,
  the army ledger and its jobs, scouting, settling, ships, war, diplomacy, the plan clock;
- **the battle AI** (`battle/order.rs`, `battle/cast.rs`): `next_command(&Battle)` gives the next `BattleCommand`
  of the side to move, and `battle::brain()` is the scripted player a host names for battles no seat plays;
- **the controllers** (`AiController`, `play_round`), which `f4x-master` calls in each seat's turn;
- **the plans in a save**: `to_text` and `from_text`, `Ai::recall`;
- **the levers**: `ai_strategy.ron` and `ai_battle.ron` in `crates/f4x-ai/content` (tests in `tests/it/setting.rs`), which the environment can override
  (`AIS_<NAME>`, `AIK_<NAME>`).

It reads `f4x-core`, `f4x-battle`, `f4x-def` and `f4x-master`. The frozen reference AI (`crates/f4x-ai-ref`) is
outside the workspace and outside this plan.

This document says what the crate's tests guard, from the ways a computer player can go wrong. The way of working
is the one of `docs/f4x-core-test-design.md`: a test comes only for a need this document names.

## The boundary

The game may one day run as a server, with each computer player a client of it. Such a client has no `World` and no
`Game`: it has what its player is told and a channel to send commands. So the AI uses only that interface:

- **Reads:** through `PlayerView`, which answers from what the player knows (core's class 10 tests that it does).
- **Writes:** through `Seat::send`, by way of `gateway.rs`, the one caller of `Game::apply`. A few sends are as
  another player (the answer to a threat); `gateway.rs` lists them.
- **The battle AI** reads the `Battle` alone, and each AI seat plays its own side through `Controller::fight`.
- **Each AI keeps its own memory** and answers only for its own player; a proposal waits for the player asked until
  the master asks it (`Controller::react`).
- **Types and lint:** nothing hands the AI a `World` or a `Game`; `crates/f4x-ai/clippy.toml` lists `World`,
  `Game`, `Game::apply` and `Seat::game_mut` as disallowed, so `cargo clippy --workspace --all-targets` fails where one
  comes back. The allowances are the test modules (a test builds the world, then hands the AI a `Seat` over it),
  the host's side (`controller.rs`, `offer::answer_resales`) and the battle AI's sender.
- **Where the view still answers beyond the player's knowledge:** paths over unexplored squares, the positions of
  unseen units, and every event to `notice` (tasks 951 to 953).

A step that only reroutes must leave the play the same (the drift pins of class 10 stay equal); a step that narrows
what the AI knows changes its play rightly, refreshes the pins and is measured by `soak-versus`.

## Why an AI needs its own kind of testing

An AI has no rule of its own to be right about. A wrong choice still makes a legal game, and the soaks measure
whether it plays well (`ai-design.md` section 11, `docs/testing.md`, "Soaks and AI comparisons"). So the tests do
not judge how well it plays. They guard the things it must never do, whatever it chooses:

- **reach past its seat**: see more than a player sees, or change the game other than by a command;
- **waste or jam its turn**: send commands the game refuses, send the same refused order every turn, leave a unit
  without a task for ever, keep a plan whose target is gone;
- **break the game around it**: panic, not end its turn, take ever longer, play a battle that never ends;
- **play differently from the same inputs**: after a save and a load, in two runs, or by an environment variable or
  the order of a hash map;
- **lose touch with the content**: a lever, spell, building or unit appears that the AI never reads or values.

Its decisions are the other half: one module, one situation, the choice it makes (class 11).

## What the crate's tests can and cannot use

- **Real games.** A game is made by `f4x-newgame` from the shipped content, as the soaks make it. The hand-made
  `testworld` (two islands, one wizard on each) is for the decision tests. Every class that plays whole rounds
  reads **one set of played games**, made once per test binary and content and shared (nextest runs each test in
  its own process, so the first process plays it and writes the record to `target/tmp/ai_played/`; the others wait
  and read it).
- **The game's own checkers.** `f4x_core::check::world_problems` and `f4x_battle::testutil::battle_problems`
  are called after each AI turn and each battle command; an AI is the fastest way to reach strange states.
- **Shipped content and the shipped levers only**, read through `f4x_def::testdir`. Units and spells by number with
  the alias as a comment. No number of the rules and no lever value in a test; a test that needs another lever sets
  it on a copy through its type, never through the environment.
- **No reference AI** in a test.
- **What belongs elsewhere:** whether the AI plays well (the soaks, `soak-versus`); win rates of units (the duels);
  whether a command is legal and whether `PlayerView` answers only what the player may know (core); whether a
  battle follows its rules (`f4x-battle`).

## The play matrix

A *game* is `(seed, wizards, settings, rounds)`:

- **wizards**: 2, 4 and the most the settings allow; one game with a single wizard; one with the neutral races and
  the monsters and no wizard left standing;
- **settings**: the shipped defaults, every difficulty level, difficulty bonuses off, heroes off, lairs off,
  Mastery off, the smallest and the largest map;
- **seeds**: the soak seeds that put the wizards on separate land masses and planes (ships, towers and Plane Shift
  are played), and some that put them close (war early);
- **situations made on purpose**, by commands from a starting game: a wizard with no city or only its fortress,
  no gold and no mana, at war with everyone, another wizard keeping Time Stop going, a wizard defeated in the
  middle of a round, a wizard casting the Spell of Mastery, a save of an older format.

The normal run plays a cut of it over the shared set. The deep run (`F4X_DEEP=1`) plays every game for hundreds of
rounds (`f4x_def::testdir::deep`).

## The failure classes (objectives)

### 1. The AI reaches past its seat

Held by the types and the lint above. What a test adds:

- **The turn is its commands.** Every game of the cut is recorded from its first round and played again from its
  record (the commands and the turn order's steps); the world and the generator's draws end equal. A planted draw
  past the seat fails it. This catches a write the types let through (a cache, interior mutability, a static).
- **No back channel.** A source check finds no `static` with interior mutability, thread-local, clock or generator
  that carries state between AIs, beyond `LAST_ORDER` (for a panic report) and the levers read once.
- **The lint is on.** A test reads `clippy.toml` and checks it still lists the disallowed types and methods.

### 2. The AI sends commands the game refuses

A refused command is a wasted step at best, a loop at worst. The AI keeps its refusals (`record_refusals`) with the
line that sent them.

**Guard:** over the played games, every refusal's reason is on a list of the **refusals the AI may meet**, each with
why it cannot be known in advance (a way over unexplored squares, a stack that moved in since the AI looked, the
probe of a site whose guards cannot be seen). Any other refusal fails the test, naming the sending line and the
reason. The same command from the same line is not refused in two turns running. A refusal that comes from a
mistake of the AI is a finding (a task), not an entry. The normal run meets few refusals; the deep run is where
this class finds things.

### 3. A turn panics, does not end, or grows without bound

**Guard:**

- **No panic** over every game of the matrix and every situation made on purpose; core's `world_problems` is empty
  after each turn.
- **The turn ends.** `play_turn` returns and a round of `play_round` moves the round on. The commands sent in a turn
  are bounded by what the player holds (a ceiling of twice what was measured; it catches a loop, it does not rate
  the play).
- **Time.** No wall clock is asserted in the normal run; the deep run reports the slowest turns
  (`the_deep_run_reports_its_slowest_turns`, `scripts/test_deep.sh --no-capture`).
- **The defeated and the gone.** A defeated wizard's AI, a player that is neither wizard nor race, and a finished
  game send nothing.
- **Scores.** Every choice ranked by an `f32` goes through `Rank::rank_cmp` (`src/rank.rs`: `total_cmp` and a
  debug assertion that the score is finite); a source check flags a `total_cmp` or `partial_cmp` anywhere else.

### 4. The same inputs give another play

The soaks, the replays, `soak-versus` and the saved plans rely on this (`ai-design.md` section 1, rule 3).

**Guard:**

- **Determinism.** The play that is saved and loaded at every round (below) is a second play of the same game, with
  new hashers, and equals the straight play command for command: an iteration order that reaches a choice shows. A
  plain second play proves nothing more and is not made.
- **Plans in a save.** At every round the AI is written with `to_text` and read back, and the game is saved and
  loaded by the game's own path; the play that follows equals the straight play, command for command. The text of
  the same plans is the same every time (`persist::sorted`).
- **Older saves.** Plans with the old `roles` and `assemblies` go into the army ledger once, and the play that
  follows equals a game whose ledger had them.
- **The environment.** A test asserts no `AIS_` or `AIK_` variable is set; the overrides are tested by setting a
  lever through the override function.
- **No dice of its own.** The source check flags any generator or clock the AI constructs.

### 5. The battle AI orders what the battle refuses, or plays a battle that never ends

`next_command` is called for every command of every battle a computer side fights, including the auto-resolve of a
human's battle.

**Guard:** every case of `f4x-battle`'s matrix (`f4x_battle::testutil::matrix`, shared), with the AI on both sides
and each wizard given every spell a battle can play at its listed cost:

- every command it gives is accepted (a cast goes through the battle's own price, ward and `check_aim`) and orders
  a unit of the side to move;
- after every command `battle_problems` is empty;
- every battle ends by the turn limit at the latest;
- the wizard's spending stays within the budget the strategic AI gave it (counted from the casts, not the reserve,
  because Mana Leak drains the reserve apart from any cast);
- Confusion and Possession: the command is accepted and the unit is ordered by the side it fights for. Time Stop
  has no effect in a battle, so no test of it.

The normal run plays all the cases; the deep run one in 24, because the AI searches every spell and aim at each
command. The AI's choices against expected numbers are no test (memory "no tests on unit ratings").

### 6. Plans that never end, and units left without a task

The army ledger, the war plan, the sites, the naval plan and the campaign are kept from turn to turn.

**Guard:** an independent checker `plan_problems` (in `testutil`), written from what the plans mean:

- every unit in the ledger exists and belongs to the player;
- the campaign, the war plan's target and the naval plan's landing are places the player knows of;
- no plan is older than its limit on the plan clock;
- a site in the site book is not a city (only while the book agrees with the world on the number of cities);
- a city marked threatened is the player's;
- a soldier in the field awaiting orders with an enemy city within its reach waits no longer than
  `plan_timeout_turns`, and one on a full square that can reach a square with room leaves it (a soldier in a city of its own is
  the spare the city keeps on purpose; settlers and magic spirits may wait longer).

It reads the plans as the text a save keeps, has a negative test per rule, and runs at the end of each player's own
turn over the played games.

### 7. The code and the content disagree

**Guard:**

- **Every lever is read** (`every_lever_is_read`): each lever of the strategic and the battle AI is read as a field
  in the code of `f4x-ai`, `f4x-core` or `f4x-master`. A lever no code reads is a finding.
- **Every spell has a kind**, overland (`every_overland_spell_is_cast_for_an_intent_or_left_alone_on_purpose`,
  `LEFT_ALONE`) and in battle (`every_battle_spell_has_a_value_or_waits_for_what_it_needs`); the worth of every
  battle spell on every unit is finite, never negative, and nothing when the damage engine stops the damage or the
  unit is immune to a slaying spell.
- **Every building and unit** the builder can choose is in the autobuild order, adds to a stat the builder asks for,
  lowers unrest or leads to a unit, or is named (`BY_THE_LIST_ONLY`); every unit is a fighter, a settler, a worker
  or a ship.
- **Strengths** (`view.rs`): finite, never negative, never lowered by a unit added, the same in any order.
- **Numbers by alias** (`every_number_with_an_alias_names_the_row_of_its_alias`): every `N /* alias */` in `src` and
  `tests/it` names a row of that alias.

### 8. Diplomacy answers

`Ai::react` answers a proposal made to its player, each AI with its own memory.

**Guard:** each wizard that has met another proposes every kind of deal (core refuses those that do not fit); the
one asked answers at its own seat in the call, nothing is left waiting, nothing is refused, the same state gives
the same answer, and an AI read again from its saved plans gives the same game; the memory table after a save and
a load equals the one before; a defeated wizard is never answered nor approached, and its proposals lapse. Diplomacy
changes only by a player's decision (memory "core never changes diplomacy"); here only the AI's side is tested.

### 9. Whole-game capabilities

Four ignored tests (`c9_capability.rs`): cast the Spell of Mastery and win; find the world by ship from an island;
cast Earth Lore and see more; scout further than the garrison walks. They are slow, run when the AI changes, and
listed in `docs/testing.md`. Each asserts only that the capability happens within a bound read from the game, never
how well.

### 10. A change moves the AI's play without being seen

`f4x-master`'s drift pins play without the AI. **Guard:** pinned digests of a few played games in
`tests/pins/ai_drift.txt` (`c10_drift.rs`). The games are played as the soak plays them: one `Ai` for each wizard
and race player under the master, kept across rounds, each with its own memory; 2 wizards and 4 wizards, digested at
rounds 10, 40 and 80. A line is the world's save cut at its fields and hashed, plus the hash of each AI's plan text.
A failure names the games and the fields that moved. Refresh: `F4X_REFRESH_PINS=1 cargo test -p f4x-ai --test it
c10_` (`scripts/refresh_records.sh` does all pins). The pins say what the AI does today; they are no rule.

### 11. A turn takes more work than it did

Slower code plays the same game, so no other test sees it. **Guard:** `c11_work.rs` plays two AI games of 60 rounds
and counts memory allocations for each unit on the map and round, against the record in `tests/pins/ai_work.txt`;
it fails at more than 15% above. The count is the same on every machine, unlike a time. It does not see slow work
that allocates nothing: `scripts/perf_guard.py` times a late game. After a speedup, or for a cost that is worth it:
`F4X_REFRESH_WORK=1 cargo test -p f4x-ai --test it c11_`. `scripts/refresh_records.sh` leaves this record alone, so
that nobody raises it without meaning to.

### 12. Decisions

One module, one situation, one choice: a city with an enemy stack near calls in its troops; a curse is not cast on a
neighbour at peace; a ship parks in the strait as a bridge. These are the bulk of the crate's tests, mostly inline on
`testworld`. A decision test that classes 2, 4, 6 or 7 replace for every game or every spell is removed. Removed so far:

| Removed test | Replaced by |
|---|---|
| `diplo_b_talk`: the answer is the same every time | class 8, `every_proposal_is_answered_in_the_call_the_same_way_each_time` |
| `memory`: the memory is written and read back | class 8, `the_memory_goes_through_a_save_unchanged`; class 4 |
| `lib`: the memory is saved with the plans and comes back | class 4, the save and load at every round |
| `battle/order`: a whole fight ends | class 5, every case of the matrix played to its end |
| `battle/cast`: death is one way, no live unit without hit points | class 5, by the battle checker (`died`, `came back`, `hit points`) |

## What a test here may not do

- Carry a rule of the game or a lever's value; it reads it from the content, the levers or the game.
- Assert how well the AI plays (games won, battles won, turns to a win): that is the soaks' job.
- Test unit ratings, or a choice against expected numbers of strength.
- Read an `AIS_` or `AIK_` variable, or depend on one being unset without asserting it.
- Depend on the reference AI.
- Assert the wording of a refusal: match its variant.

## The suite

`crates/f4x-ai/tests/it/`, one test program:

| Module | Class | Holds |
|---|---|---|
| `support.rs` | | the play matrix's cut, the controllers watched, the shared played games and their record |
| `c1_seat.rs` | 1 | the turn is its commands; no back channel; the lint is on |
| `c2_refusal.rs` | 2 | refusals over the played games against the list of those the AI may meet |
| `c3_robust.rs`, `c3_situations.rs` | 3 | no panic, the turn ends, the count of commands, the defeated, finite scores; worlds made on purpose |
| `c4_persist.rs` | 4 | determinism, plans through a save at every round, older saves, the environment |
| `c5_battle.rs` | 5 | the battle AI over `f4x-battle`'s matrix, with its checker |
| `c6_plans.rs` | 6 | `plan_problems` and its negative tests; units adrift |
| `c7_coupling.rs` | 7 | levers read, kinds of every spell, building and unit, value properties |
| `c8_diplomacy.rs` | 8 | answers to proposals |
| `c9_capability.rs` | 9 | the whole-game capabilities (ignored) |
| `c10_drift.rs` | 10 | the pinned digests |

Class 6's checker runs after each AI's turn in the shared play (`Played::plan_problems`), so `c6_plans` plays no game
of its own. Class 10 plays games of its own, at fixed checkpoints. The command recorder, `plan_problems`, the play
matrix's games and `testworld` are in `src/testutil.rs` behind a `testutil` feature, so `f4x-tools` (the soak) runs
the same checkers.

A mutation pass (`scripts/test_deep.sh --mutants f4x-ai FILE...`, `docs/testing.md`) is worth running on the
guards (`lib.rs` `order`, `send`, `retry_blocked`; `plan_clock.rs`; `roles.rs`; `dispatch.rs` `revalidate`) and on
`battle/order.rs` and `battle/cast.rs`. A survivor in a weight or a score is expected (the soaks measure those);
only survivors in the guards count.

The pass of 29 December 2026 put 298 faults into these places. What it found unwatched in the guards has a test now
(retried walks, a settler's site, the clock of a plan, a ship under way, walls, merging, vortices, weapon immunity, a
unit's second spell). The survivors that are left are no findings:

- **Reports only:** `PlanKind::name`, `plans_dropped`, the early return of `roles::audit`, the count in `revalidate`.
- **The same behaviour:** `|` and `^` in `square`; the ship check in `roles::bases` (a sailing unit is no fighter); the
  moves left in `wall_order` (`can_attack` asks for them); the signs of the steps in `steer_choice` (both are tried).
- **Weights and ties:** the scores and floors of `cast.rs`, `>` against `>=` at a limit, blow against shot,
  `worth_running`, `sallies`, and in `cast_choice` how much spare mana a spell is judged with (what is cast stays
  within the reserve by a check of its own).
