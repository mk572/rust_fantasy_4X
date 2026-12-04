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
- **the controllers** (`AiSeat`, `NeutralAi`, `play_round`), which `f4x-master` calls in each seat's turn.
- **the plans in a save**: `to_text` and `from_text`, `Ai::recall`, the import of older saves.
- **the levers**: `ai_strategy.ron` and `ai_battle.ron` in `f4x-def`, which the environment can override
  (`AIS_<NAME>`, `AIK_<NAME>`).

It reads `f4x-core`, `f4x-battle`, `f4x-def` and `f4x-master`. Nothing in the workspace below `f4x-tools` depends on
it. The frozen reference AI (`crates/f4x-ai-ref`) is outside the workspace and outside this plan.

This document says what the crate's tests must guard, from the ways a computer player can go wrong. It is written
from the code and the rules (`design.md` section 8, `ai-design.md`), not from the 625 tests there are today. The
way of working is the one of `docs/f4x-core-test-design.md` and `docs/f4x-battle-test-design.md`: a test comes
only for a need this document names.

## Why an AI needs its own kind of testing

An AI has no rule of its own to be right about. A wrong choice still makes a legal game, and the soaks measure
whether it plays well (`ai-design.md` section 8, `docs/testing.md` "Soaks and AI comparisons"). So the tests do
not judge how well it plays. They guard the things it must never do, whatever it chooses:

- **break the rule of the human.** It sees more than a player sees, or changes the game other than by a
  command a player could send (`design.md` section 8, the two rules).
- **waste or jam its turn.** It sends commands the game refuses, sends the same refused order every turn, leaves
  a unit without a task for ever, or keeps a plan whose target is gone.
- **break the game around it.** It panics, does not end its turn, takes ever longer, or plays a battle that
  never ends.
- **play differently from the same inputs.** It plays otherwise after a save and a load, plays otherwise in two
  runs, or lets an environment variable or the order of a hash map choose.
- **lose touch with the content.** A lever, spell, building or unit appears that the AI never reads or values.

Its decisions are the other half: one module, one situation, the choice it makes. Those are examples, and the
625 tests today are mostly that (class 12).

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
  - whether a command is legal: core;
  - whether a battle follows its rules: `f4x-battle`;
  - the difficulty bonuses: core and the settings.

## The play matrix

A *game* is `(seed, wizards, settings, rounds)`:

- **wizards**: 2, 4 and the most the settings allow. One game has a single wizard, and one has the neutral races
  and the monsters with no wizard left standing.
- **settings**:
  - the shipped defaults;
  - every difficulty level;
  - a symmetric game with no difficulty bonuses (`design.md` section 8 names `GameSettings::flat`, which no longer
    exists; the bonuses set to none);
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

### 1. The AI changes the game other than by a command

The AI holds `&mut Game`, so nothing stops it calling a method that changes the game without a command a human
could send. It sends commands through `Ai::order` and `Ai::send` in `lib.rs`, but also through direct
`game.apply` calls:

- `economy.rs` (the tax rate);
- `wizardry.rs` (the power split);
- `diplo_b_talk.rs`, twice;
- `task_writer.rs`.

**Guard: the turn is its commands.** Every `apply` the AI makes is recorded (a test hook in `testutil`, on the
one path each call goes through). Then a clone of the game from before the turn has the same commands applied
by the test, in order and for the same player. The game after the turn must equal the clone, with the
generator's draws and the AI's own state set aside. Every game of the matrix and every turn of the cut is
checked this way.

A source check (in the manner of `scripts/imaginary_tests.py`) lists the calls on `Game` and `World` that change
them. Outside `testutil` and the tests, it allows only `apply`, `keep_for_turn` and `drop_kept`.

### 2. The AI knows what its player cannot see

Rule 2 of `design.md` section 8 says the AI sees what a human would see. 88 of its functions take a `&World`
rather than a `PlayerView`, and it reads `units().units_at`, `economy().army_at`, `units().unit_owner`,
`economy().city_production` and `economy().lair_at` on squares it has not necessarily seen. Many of these
calls are on its own units or on rules, which is allowed. Which ones reach hidden things is not known today.

**Guard: what it cannot see does not change what it does.** This is a metamorphic test. Take a game, and a
copy that differs only in what the AI's player cannot see:

- an enemy stack added, moved or taken away under the fog;
- an unseen city's production, garrison or buildings changed;
- an unseen lair's guards changed;
- another wizard's mana, research or spells changed.

The AI's first turn sends the same commands in both. Only the first turn is compared, because a command whose
outcome depends on the hidden state (a battle) makes the rest differ rightly. Each change is checked to be
unseen by the player's `PlayerView` before the comparison counts.

**The allowed exceptions** are named in the test, each with its decision:

- a player's whole strength from the core's tally (`PlayerView::strength`, the user, 4 December 2026);
- an unseen lair's stored apparent strength (until task 851).

**An audit** lists every `&World` read the AI makes outside `PlayerView`, each marked as its own units, the
rules, the strength tally, or "to check". The audit is a table here, not a test, and each "to check" becomes
one of the hidden changes above.

### 3. The AI sends commands the game refuses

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

### 4. A turn panics, does not end, or grows without bound

`play_turn`, `react`, `answer_proposals`, `settle` and `NeutralAi` are called by every host at every turn.

**Guard:**

- **No panic** over every game of the matrix and every situation made on purpose. After each turn, core's
  `world_problems` is empty.
- **The turn ends.** `play_turn` returns, and a round of `play_round` moves the round on. The commands the AI
  sends in one turn are counted, and that count is bounded by a figure read from the game (its units, cities and
  the lever of the most retries), not typed in.
- **Time.** No wall clock is asserted in the normal run. The deep run reports the slowest turns, so that one
  path search too many shows up (`headless-ai-performance.md`).
- **The defeated and the gone.** A defeated wizard's AI sends nothing. A player that is neither a wizard nor a
  race player sends nothing. When the game is over, nothing is sent.
- **Scores.** Many choices are `f32` scores. A NaN or an infinity in one can make a sort panic or depend on the
  order of the list. Every score a module ranks by is finite over the played games. This means a debug assertion
  at each ranking, one helper the modules share, and that helper sorts with `total_cmp`.

### 5. The same inputs give another play

The soaks, the replays, `soak-versus` and the saved plans all rely on this (`ai-design.md` section 1, rule 5).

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

### 6. The battle AI orders what the battle refuses, or plays a battle that never ends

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
functions keep their property tests (class 8).

### 7. Plans that never end, and units left without a task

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

### 8. The code and the content disagree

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

### 9. Diplomacy answers

`answer_proposals` and `settle` answer a human's proposal while the human waits. The AI's memory is shared
through the game's `Diplomats` table.

**Guard:**

- a proposal is answered in the call;
- the same state gives the same answer;
- an answer the core would refuse is never sent;
- the memory table after a save and a load equals the one before;
- a wizard defeated or gone is never answered nor approached.

Diplomacy changes only by a player's decision (memory "core never changes diplomacy"). The core tests that side,
and here only the AI's side of it is tested.

### 10. Whole-game capabilities

A few things the AI must be able to do at all:

- cast the Spell of Mastery and win;
- find the world by ship from an island;
- cast Earth Lore and see more;
- stop making settlers when it has enough cities;
- scout further than the garrison walks.

These are the five ignored tests of `behaviour.rs` today. They stay ignored (slow), are run when the AI changes,
and are listed in `docs/testing.md`. Each asserts only that the capability happens within a bound read from the
game, never how well.

### 11. A change moves the AI's play without being seen

Nothing in the test suite pins what the AI does today. `f4x-master`'s drift pins play rounds without it, because
master does not depend on this crate. A change to the core, the content or the AI moves the soaks, and the soaks
are seen only when someone runs them.

**Guard:** pinned digests of a few played games of the matrix, in `tests/pins/ai_drift.txt`. They are the
master's save, cut at its fields and hashed, plus the AIs' plan text, at chosen rounds, using
`f4x_def::testdir::pin`. A failure names the games and the fields that moved. Refreshing is
`F4X_REFRESH_PINS=1 cargo test -p f4x-ai --test it c11_`, and `scripts/refresh_records.sh` refreshes them with the
others. They are no rule: they say what the AI does today, so that a move is seen and reviewed.

### 12. Decisions

One module, one situation, one choice: a city with an enemy stack near calls in its troops; a curse is not cast
on a neighbour at peace; a ship parks in the strait as a bridge. These are the 625 tests of today, mostly inline
on `testworld`. They stay as the examples of the crate, reviewed against the rules below. Those that classes 3, 5,
7 or 8 replace for every game or every spell are removed with a successor named in a table, as for the battle.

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
| `support.rs` | | the play matrix and its cut, the shared played games, the recorded commands |
| `c1_commands.rs` | 1 | the turn is its commands; the source check of what the AI calls |
| `c2_information.rs` | 2 | the hidden changes and the same first turn; the allowed exceptions |
| `c3_refusal.rs` | 3 | refusals over the played games against the list of those the AI may meet |
| `c4_robust.rs` | 4 | no panic, the turn ends, the count of commands, the defeated, finite scores |
| `c5_persist.rs` | 5 | determinism, plans through a save at every round, older saves, the environment |
| `c6_battle.rs` | 6 | the battle AI over `f4x-battle`'s matrix, with its checker |
| `c7_plans.rs` | 7 | `plan_problems` and its negative tests; units adrift |
| `c8_coupling.rs` | 8 | levers read, kinds of every spell, building and unit, value properties |
| `c9_diplomacy.rs` | 9 | answers to proposals |
| `c10_capability.rs` | 10 | the whole-game capabilities (ignored) |
| `c11_drift.rs` | 11 | the pinned digests |

In `src`, the decision tests of class 12 stay inline, on `testworld`. The command recorder, `plan_problems`, the
play matrix's games and `testworld` itself move to `src/testutil.rs` behind a `testutil` feature, so that
`f4x-tools` (the soak) can run the same checkers.

## Order of work

1. `testutil`: the shared played games, the command recorder, `plan_problems` with its negative tests.
2. Classes 1, 4 and 5 over the played games: the contracts everything else relies on.
3. Class 3, starting the list of refusals from a soak's refused-order log. Each mistake found is a finding.
4. Class 2: the audit of the `&World` reads first, then the hidden changes. Each leak found is a finding.
5. Classes 6 and 7; then 8 and 9.
6. Class 11 (pins). Class 10 moved from `behaviour.rs`.
7. Class 12: the existing tests reviewed against the rules above. Those replaced are removed, with a table of
   successors.
8. A mutation pass (`scripts/test_deep.sh --mutants`), with its findings below:
   - on the guards: `lib.rs` (`order`, `send`, `retry_blocked`), `plan_clock.rs`, `roles.rs`, `dispatch.rs`
     (`revalidate`);
   - on `battle/order.rs` and `battle/cast.rs` (the commands they give).

   A mutant that survives in a weight or a score is expected: that is what the soaks measure. Only survivors in
   the guards count.

The normal run of the whole crate is to drop from 34 s to a few seconds, by sharing one set of played games. The
deep run and the long games are for a failure, a release or the night.

## Findings

None yet.

## Open questions

- **The tests there are.** The battle crate's tests were removed first and rebuilt. Here the 625 tests are
  mostly decision examples on `testworld`, which class 12 keeps. The suggestion is to keep them and add the
  classes beside them, removing only those a class replaces, rather than removing them all first.
- **A leak that class 2 finds.** Each is either fixed (the AI reads it from `PlayerView`) or made an allowed
  exception by the user's decision. Until then, the test names it as known.
- **The pins of class 11.** They move with every change to the AI's play, which is most changes to this crate.
  The suggestion is a few games, few checkpoints, and one refresh command, so that a move costs a reviewed
  refresh and nothing more.
- **Refusals.** Should the list of refusals the AI may meet be a list of reasons (any number allowed), or reasons
  with a bound on how many per game? The suggestion is reasons only, plus the rule that the same command is not
  refused two turns running.
