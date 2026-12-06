# Open Tasks

Everything not yet implemented.

**Keep this file sorted by task number**: the table and the descriptions below it, both in ascending order. A new task goes at its numeric place in each (a gap is fine; take the next free number across this file and `TASKS-DONE.md`).
Every row has a priority after its number: High, Medium or Low.
Add a summary to the table, then details under Descriptions.

Rules for tasks:

* Keep tasks atomic: work with no dependency between its parts is listed as separate tasks.
* Avoid overlap and "parent tasks":
  * Clearly mark if a task requires another one to start (*Needs:*).
  * Don't keep task A open waiting for task B to finish if no work is left in A that depends on B.
  * The same work is not duplicated across several tasks.

Gaps found while working on the base game are added here as new tasks, not left in notes.

Finished tasks are moved to [`TASKS-DONE.md`](TASKS-DONE.md) with
`python3 scripts/archive_done_tasks.py` (a task is done when its row and its title both say "(done)").

## Table

| # | Priority | Area | Summary |
|---|---|---|---|
| 865 | Low | Tools | Music: does song 111 (lose by magic) repeat its looped part, and does the game loop the song? |
| 869 | Low | AI / Rules | Ratings for the ships (trireme, galley, warship, floating island), measured at sea *Needs:* more work on sea battles |
| 870 | Medium | AI / Rules | A measured table of what each unit buff is worth (`duel spells`), read by `unit_power_with_spell` *Needs:* 868 |
| 882 | Medium | AI | Retune the diplomacy levers (fear, prey, declaration, leader margins) to the two measures, by AI battle *Needs:* 877 (the spell work first, so it does not move the result) |
| 900 | Medium | AI / Rules | Support abilities measured in group fights (Leadership, Prayermaster, Holy Bonus, Resistance to All, Healing, Summon Demon), the ratings and the estimate refitted |
| 903 | Low | Core / AI | A late soak after 902: path searches, orders ending on sight, unit modifiers, the battle AI's casts |
| 904 | Low | Rules | Flying split from floating: a flier that cannot use its wings (a web, sleep) over water crashes, a floater does not |
| 905 | Medium | Code | Signs and bounds: unsigned types for amounts the rules keep at 0 or above, checked spending, the clippy cast lints, crate by crate from `f4x-battle` |
| 907 | Medium | AI / Battle | The battle AI behind a side: the host asks each side's controller for its battle commands, the AI sees the battle as its side does and sends only as its own player |
| 909 | Medium | Console / Client / Tools | The console as the human's UI and a cheat sheet: player commands go as the human through a host shared by the client and `f4x-tools console`; cheats write the world, `as` moves the human's seat |
| 911 | High | Core / AI | `PlayerView` answers only what its player knows: paths over the squares it has explored, the positions of units it sees, the events it is told (`notice`) |
| 914 | Medium | AI | A raid party is refused for lack of room (`StackFull`) where the square holds the whole party: found by the AI tests' class 2 |
| 915 | Medium | AI | Passengers booked on a ship walk elsewhere and the movement helper drops them (`BadPassenger`): found by the AI tests' class 2 |
| 920 | Medium | AI | AI tests, classes 3 and 4 finished: the situations made on purpose, the deep run's slowest turns, finite scores through one shared ranking helper, older saves (`docs/f4x-ai-test-design.md`) |
| 921 | Medium | AI / Battle | AI tests, class 5: the battle AI over `f4x-battle`'s matrix, every command accepted, `battle_problems` empty, every battle ends, the budget kept (`c5_battle.rs`) |
| 922 | Medium | AI | AI tests, class 6: `plan_problems` (an independent checker of the plans) with a negative test per rule, run after every turn of the played games; units adrift bounded (`c6_plans.rs`) |
| 923 | Medium | AI | AI tests, class 7: every lever read, every spell, building and unit given a kind or named, the value functions' properties, numbers by alias (`c7_coupling.rs`) |
| 925 | Low | AI | AI tests, class 9: the five whole-game capabilities moved from `behaviour.rs` to `c9_capability.rs`, still ignored, listed in `docs/testing.md` |
| 926 | Medium | AI | AI tests, class 11: the decision tests reviewed against the design's rules; those a class replaces removed, with a table of successors |
| 927 | Low | AI | AI tests: a mutation pass on the guards (`lib.rs`, `plan_clock.rs`, `roles.rs`, `dispatch.rs`, `battle/order.rs`, `battle/cast.rs`), survivors in the guards as findings |
| 928 | High | AI | The deep run of the AI tests and a `soak-versus` after tasks 912 to 919 and 924, which were each confirmed by a targeted test only |
| 929 | Low | AI | A turn sends about 25 bookkeeping commands whatever the player holds, many changing nothing (`ReleaseMany` of no unit, `TidyMusters` several times): found by the AI tests' class 3 |
| 930 | Medium | AI | A banished wizard's attack job declares war, which core refuses (`Diplomacy(Banished)`, 45 times in one game): found by the AI tests' class 2 |
| 931 | Medium | AI | The escort job walks a settler and its escort to a target on the other plane (`NoPath(OtherPlane)`, `escort.rs` `walk`): found by the AI tests' class 2 |
| 932 | Medium | AI | A walk steps onto a square of a wizard the AI is not at war with (`OrderFailed Treaty`, from `bridge.rs` and `scout.rs`): found by the AI tests' class 2 |

## Descriptions

**865. Song 111's loop.** Asked for by the user, 4 December 2026. `111_lose_by_magic.xmi` has a for loop
(XMI controller 116) of 127 rounds; `tools/xmi-play` renders its part once and warns (`xmi.rs`, the only
warning left of the 116 songs). Find out what the original plays:
- the MT-32 driver (`SNDDRV.LBX` entry 16, disassembled with capstone, `docs/KNOWLEDGE.md` "The MT-32
  music"): the for loop is at `0x19b9`, the next/break (117) at `0x19de`, which ignores a value below 64
  and counts the rounds down; read whether 127 means 127 rounds, 126, or endless as 0 does;
- how the game plays this song (ReMoM `MoX/src/SOUND.c` and the screen that plays it): once, or again
  and again as the other songs.

Then render it so (`render`, the loop events repeated, or a song the game loops as it does now) and drop
the warning.

**869. Ratings for the ships.** Asked for by the user, 4 December 2026. The trireme, the galley, the warship and the
floating island have no row in `unit_ratings.ron`; since task 868 they are worth nothing in a fight. Measure them at
sea with the ladder (`f4x-tools duel ladder`, which fights on open ground today) and add their rows, once sea battles
have had more work. *Needs:* more work on sea battles.

**870. What a unit buff is worth, measured.** Asked for by the user, 4 December 2026. The AI weighs a buff on one
of its units (Iron Skin, Regeneration, ...; `wizardry.rs`, `spellhelper.rs`) by `unit_power_with_spell`, which
uses the temporary multiplier of task 868. Measure each lasting unit spell with `duel spells` (`docs/duel.md`, task
705) as a multiplier of the unit's worth (by unit class where the spell's effect depends on it, as Haste does on
an archer), write the table into content, and read it there; the temporary multiplier for spells goes. Long runs
through `scripts/cool_run.sh`. *Needs:* 868.

**882. The diplomacy levers on the two measures.** After 880 the fear, prey value, `declare`, `leader_margin`
and `mastery_margin` were set for the old score. Run an AI battle (`scripts/ai_battle.py`, after a hand fork of
the reference AI) and retune them so that wars, peace and coalitions happen at sane rates. *Needs:* 880.

**900. Support abilities in group fights.** Asked for by the user, 4 December 2026. The ladder fights one unit
against one, so what a unit gives the others of its side does not show: Leadership, Prayermaster, Holy Bonus
and Resistance to All beyond the bearer, Healing, Summon Demon (the user thinks the chosen and the healer are
rated too low for it). Measure each with `duel teams`: the same group with and without the bearer's bonus, then
correct the ratings and refit the estimate (899).

**903. A late soak after 902.** Found by profiling for task 902, 5 December 2026 (`docs/KNOWLEDGE.md`, "Where
a late soak spends its time"). On the 5-wizard bench snapshot no single thing stands out any more: path
searches (`find_path_from`, `grid_path`) 13%, `World::end_orders_on_sight` 8% (after every command, with the
vision grid it makes), unit modifiers (`compute_modifiers`) 9%, the battle AI's casts 5%, the queries of the
items a hero holds (`UnitView::carried`) 3%. Profile each before changing it; prove a step by equal saves of
the bench games and new games and time it with `scripts/perf_guard.py`.

**904. Flying and floating.** Asked for by the user, 5 December 2026 (task 866 found it: an open question of
`docs/f4x-battle-test-design.md`). Today one flag, `UnitFlag::Flies` (from `MovementType::Flying` and the
abilities), says how a unit moves, and a web or Black Sleep takes it away (`sync_flags` in
`crates/f4x-battle/src/unit/stats.rs`: `Grounds` removes `Flies`). A flier webbed over water is then a walker
standing on water, which the battle accepts. Split the two kinds: a **flying** unit keeps itself up with its
wings and comes down when it cannot move them, so over a square a walker cannot enter it crashes (what that
does: decide from the original, ReMoM `Combat.c`, and the wiki, and write it in `docs/combat.md`); a
**floating** unit (to be listed: the ones that hover without wings) stays up when it is held. Work: (1) the two
kinds in the content (`units.ron`, the abilities and spells that give flight) and in `UnitFlag`; (2) what
grounding does to each, over land and over water, in `f4x-battle`; (3) the AI's and the screen's reading of
the flag; (4) tests: class 2's checker (`may_stand` in `testutil/check.rs`) refuses a grounded flier on a
square it cannot enter, and class 13 shows the crash and the floater held aloft.

**905. Signs and bounds.** Asked for by the user, 5 December 2026 (task 866 found the cases: open questions of
`docs/f4x-battle-test-design.md`). A spell command's mana (`u32`) becomes `mana as i32` in `check_unit_cast` and in
core's check of a wizard's cast, so 2^31 or more wraps negative and is refused as too little instead of too
expensive; `pay_for_spell` subtracts from `BattleCaster::skill_left` (`i32`) without a check, safe only because
every caller asks `affordable()` first. Work, one crate at a time, `f4x-battle` first:
(1) amounts and counts the rules keep at 0 or above (a wizard's skill and reserve, ammunition, charges, figures)
become unsigned, spent with `checked_sub` (a failed spend is a refusal, never a wrap or a panic); differences
(modifiers, damage less blocks, pluses to hit) stay signed;
(2) `clippy::cast_sign_loss` and `clippy::cast_possible_wrap` on for the crate (135 casts in `f4x-battle`, about
1100 in the workspace, 5 December 2026), each cast that crosses a sign or a width made `try_from` with a stated
outcome, or kept with a comment saying why it cannot wrap;
(3) the save checks (`check_shape`) refuse a negative amount where one is still signed;
(4) tests: class 1 refuses the out-of-range spend with the right reason, class 5's fuzz keeps the extremes, and
the crate's normal run stays as fast. Behaviour must not move otherwise: equal drift pins and soak saves.

**907. The battle AI behind a side.** Asked for by the user, 5 December 2026, split out of task 906. Today
the AI plays battles for both sides: core calls `battle::cast::next_command(&World)` as the scripted player of
every side without a brain (`set_battle_ai`); `assault.rs` asks `Game::next_battle_command` (which takes the
game mutably to run the battle brains) and sends each command, and `Ai::send` sends a `Command::Battle` under
the name of whichever side's command it is (`command_actor`), the defender's too. Instead: the host drives a
battle and asks each side's controller (or the scripted player, for a side nobody plays) for that side's
commands; the battle AI takes the battle as its side sees it, and a seat sends battle commands only as its own
player. The battle drift pins (`f4x-battle` class 12) and the AI drift pins (`f4x-ai` class 10) show whether
a rerouting step moves the play.

**909. The console as the human's UI and a cheat sheet.** Asked for by the user, 5 December 2026. The console
(`crates/f4x-console`, `docs/console.md`) has two purposes, and nothing else:
- **The human player's UI.** Its player commands (`legal`) are the human's, sent as the client's own buttons send
  them: through the human's `Seat` (task 906), in the host's turn flow. `end` is the End Turn button.
- **Cheats.** They write the game directly; they are no player's action.

Today the console is a host of its own: `end` runs the rest of the round with `f4x_ai::play_round`, the other
wizards pass (although `end`'s help says they play), and the race players get AIs made for that one round, so they
forget their memory and plans every round. In the client, the backquote console's `end` bypasses the client's
master state, its AIs and the human's answers to attacks.

The work:
1. **One host.** What the client does around its game (the human's seat, an `Ai` for every other computer player
   kept across the rounds, the master and its saved state, the plans saved and recalled, the attacks held for the
   human) moves into a host that the client and `f4x-tools console` (headless) share. The console sends its player
   commands through it and never runs a round itself; `end` asks the host to end the human's turn. The headless
   console's games then play as the client's do, rival wizards included.
2. **Cheats.** A cheat that affects a player names it; without one, it is the game's human (`World::human`), not
   a setting of the console. `as <player>` moves the human's seat to that player (`World::set_human` and the
   host's seats): from then on the host's AI plays the player left behind. The override mode's bypass that lets
   player commands order another player's units goes (`bypassed`): playing another wizard is `as`, changing its
   things is a cheat.
3. **The console's tests** run their games through the shared host.

**911. A view that knows only what its player knows.** Split out of task 906, 5 December 2026. The AI now reads
only `PlayerView` (task 906), but some of the view's answers still reach past what the player knows: the paths
(`path`, `way`, `reachable`, `reaches_any`, `can_reach`) are searched over the whole map, unexplored squares
too; `unit_position` answers for any unit, seen or not; and the AI's `notice` is handed every event of a step, not
only those its player is told. Each is narrowed to what the player knows (a path over explored squares, a
position only of a unit in sight, the events of the player's own log), tested in core by a metamorphic test that
changes only hidden things (`docs/f4x-core-test-design.md`, class 10), and measured by `soak-versus`, since it
changes how the AI plays.

**914. A raid party refused for lack of room.** Found by the AI tests' class 2, 5 December 2026. In the deep run
the march of a raid party (`raid.rs`, `assembly::march`) was refused `StackFull` 12 times, with the detail "party
of 9 to (44, 33), room for 9 on a square; beside it: no square with units": the party fits a square, yet the march
is refused. Find which step is full and why the assembly does not see it, fix it, and the entry leaves `FINDINGS`.
Refresh the pins, measure with `soak-versus`.

**915. Passengers that walk elsewhere.** Found by the AI tests' class 2, 5 December 2026. In the deep run the
movement helper's look over the passengers (`pickup.rs`, `Check::Passengers`) found 99 times a unit booked on a
ship that was neither aboard nor on its way to the boarding tile, and dropped it (`BadPassenger`). Find which job
moves a booked unit elsewhere (it should release the booking first, or leave the unit alone), fix it, and the
entry leaves `FINDINGS`. Refresh the pins, measure with `soak-versus`.
In the deep run after 917, the same unit was dropped four rounds running (a settler booked on another boarding tile
each round, never walked to it): `LOOP_FINDINGS` lists 915 too, until it is done.
Status, 6 December 2026: eight causes fixed, each with a test that fails without its fix. A booked unit that wins a
fight off its boarding tile leaves the ship's list (`attack.rs`). A ship in a port on its way takes its units along
though it holds an order, and so does one leaving a port for its pickup (`voyage_walk.rs`). A new target drops the
booking with the sea tag (`Registry::set_target`). A lone settler walking to its ship is not stopped by an enemy near
(`escort.rs`; the settler loop). A booked unit whose crossing is over is no fault (`look_over_passengers`). Only a
walk to the boarding tile counts as on the way, not an older order elsewhere (`walks_to`). A unit aboard another ship
than its own walks ashore to its tile instead of being passed over as aboard. The deep class 2 run after these met 2
drops (from 99), one stack in "no heroes, no lairs, no Mastery", round 227: its walk to the tile was stopped by core
the turn before (`OrderFailed WouldFight`, a fight on the next step), and the look over the passengers at the start
of the next turn, which runs before the walk to boarding, told it as astray; it was booked again and walked on the
same turn. Open: whether a walk the world stopped counts as a fault (then the AI's drop is right and the entry stays
in `FINDINGS`), or the look over the passengers lets an idle booked unit with a way to its tile wait for the walk to
boarding (then 915 is done and leaves `FINDINGS` and `LOOP_FINDINGS`).

**920. AI tests: classes 3 and 4 finished.** What `docs/f4x-ai-test-design.md` leaves as *Not yet* in classes 3
and 4, built 5 December 2026 without it:
- no panic and an empty `world_problems` in situations made on purpose, not only in the played games;
- the deep run reports the slowest turns (no wall clock asserted);
- every score a module ranks by is finite: one ranking helper the modules share, sorting with `total_cmp`, with a
  debug assertion;
- older saves: plans with the old `roles` and `assemblies` go into the army ledger once, and the play after equals
  a game whose ledger already had them.

**921. AI tests, class 5: the battle AI.** `docs/f4x-ai-test-design.md`, class 5. Battles in a world, one for each
case of `f4x-battle`'s matrix (its `testutil`), the AI on both sides: every command accepted (a cast passes
`check_aim`), `battle_problems` empty after each, every battle ends by the turn limit, the wizard's spending
within the budget the strategic AI gave it, and a side under Confusion, Possession or Time Stop ordered as its
rules say. No test of the choices against expected numbers.

**922. AI tests, class 6: plans and units adrift.** `docs/f4x-ai-test-design.md`, class 6. An independent checker
`plan_problems(&Ai, &Game)` in `testutil`, written from what the plans mean (ledger units exist and are the
player's, plan targets are places the player knows, no plan past its limit on the plan clock, no city in the site
book, a threatened city is the player's), with a negative test per rule. It runs after every turn of the played
games; a unit without a task beyond a bound read from the levers fails it.

**923. AI tests, class 7: the code and the content.** `docs/f4x-ai-test-design.md`, class 7. A source check that
every lever is read; every spell (overland and battle), every building the builder can choose and every unit it
can hire or build has a kind or a value, or is named as one it does not use; the value functions' properties
(finite, immune gets nothing, stronger never worth less, order-free, follows a changed copy of the content); every
`N /* alias */` in the tests names that unit or spell (shared with `f4x-battle` class 8). A lever no code reads is
a finding.

**925. AI tests, class 9: whole-game capabilities.** `docs/f4x-ai-test-design.md`, class 9. The five ignored tests
of `behaviour.rs` move to `c9_capability.rs`, stay ignored, and are listed in `docs/testing.md`. Each asserts only
that the capability happens within a bound read from the game.

**926. AI tests, class 11: the decision tests reviewed.** `docs/f4x-ai-test-design.md`, class 11 and "What a test
here may not do". The decision tests (mostly inline on `testworld`) reviewed against the rules; those a class
replaces for every game or every spell removed, each with its successor in the design's table. Best after 922
and 923, which replace the most.

**927. AI tests: a mutation pass.** `docs/f4x-ai-test-design.md`, "Order of work" step 8.
`scripts/test_deep.sh --mutants` on the guards (`lib.rs` `order`, `send`, `retry_blocked`; `plan_clock.rs`;
`roles.rs`; `dispatch.rs` `revalidate`) and on `battle/order.rs` and `battle/cast.rs`. A survivor in a weight or
a score is expected; survivors in the guards are findings, listed in the design. Best after 921 and 922.

**928. The deep run and a soak after the AI test findings.** Status, 6 December 2026: tasks 912, 913, 916 to 919
and 924 were each confirmed by a test that fails without its fix (and 919 by the deep game of the task 912 commit
replaying to the same end), but not by a finished deep run (`F4X_DEEP=1`, about 25 minutes for class 2) after the
last of them, nor by `soak-versus`. The deep class 2 runs stopped before the last two fixes of 916 still met
`Move(StackFull)` and `Move(BadSelection)` from `scout.rs` in "no heroes, no lairs, no Mastery" (a scout sent
twice to a full square, rounds 297 and 298); the fixes were meant for them and are not checked there. Run the deep
cut (classes 1 to 4 and 8, `scripts/test_deep.sh` or `F4X_DEEP=1 cargo nextest run -p f4x-ai --test it`, through
`scripts/cool_run.sh`), make each new refusal or loop a task, and measure the AI against the reference with
`scripts/ai_battle.py` (`soak-versus`): its strength must not have dropped. The local reference AI
(`crates/f4x-ai-ref`, outside git) was changed only to build against `Event::HelperOrderFailed::why` (task 919).

**929. Bookkeeping commands every turn.** Found by the AI tests' class 3 (`c3_robust.rs`), 5 December 2026: a turn
sends about 25 commands whatever the player holds, many of them changing nothing (`ReleaseMany` of no unit,
`TidyMusters` several times). Each costs a refusal check, a record entry and a settle of the world. Send each only
when it has something to do, keep the ceiling of class 3 at twice what is measured after, and refresh the pins.

**930. A banished wizard declares war.** Found by the AI tests' class 2 (deep run, 6 December 2026, with the
task 915 fixes so far, which changed the course of "the most wizards, the largest map"): `go_to_war` in `attack.rs`
sends `DeclareWar` for player 1 on player 110, and core refuses every diplomacy command of a banished wizard
(`Diplomacy(Banished)`), 45 times in the game. Either the attack job of a banished wizard leaves wizards' units alone,
or it asks the view whether it may declare war first; check design.md section 8 for which is the rule.

**931. An escort walk to the other plane.** Found by the AI tests' class 2 (the same run as 930): `walk` in
`escort.rs` sends a settler and its escort to a square on the other plane (`NoPath(OtherPlane)`, unit 874 of player 3,
door at Arcanus (50, 43), target (32, 47)), 3 times. Find who gave the settler a target across the planes, or whether
the door was meant to carry it over, and stop the walk the movement helper cannot make.

**932. A walk onto a wizard's square without war.** Found by the AI tests' class 2 (deep runs of 6 December 2026, with
the task 915 fixes, each a different course of the games): a walk order steps onto a square held by a wizard the AI
has a treaty with, and core refuses the step (`OrderFailed Treaty`, "step ...: enemy"). Seen from `bridge.rs`
(`GoTo` of unit 580 to Arcanus (65, 46), "the most wizards, the largest map", twice) and from `scout.rs` (`WalkTasks`
of unit 298 of player 2, step (16, 13), "no heroes, no lairs, no Mastery"). Find why the path or the target picks
that square (the square was empty when planned, or the treaty is not read), and keep such walks off it.
