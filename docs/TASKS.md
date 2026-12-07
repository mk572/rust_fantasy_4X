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
| 909 | Medium | Console / Client / Tools | The console as the human's UI and a cheat sheet: player commands go as the human through a host shared by the client and `f4x-tools console`; cheats write the world, `as` moves the human's seat |
| 922 | Medium | AI | AI tests, class 6: `plan_problems` (an independent checker of the plans) with a negative test per rule, run after every turn of the played games; units adrift bounded (`c6_plans.rs`) |
| 923 | Medium | AI | AI tests, class 7: every lever read, every spell, building and unit given a kind or named, the value functions' properties, numbers by alias (`c7_coupling.rs`) |
| 925 | Low | AI | AI tests, class 9: the five whole-game capabilities moved from `behaviour.rs` to `c9_capability.rs`, still ignored, listed in `docs/testing.md` |
| 926 | Medium | AI | AI tests, class 11: the decision tests reviewed against the design's rules; those a class replaces removed, with a table of successors |
| 927 | Low | AI | AI tests: a mutation pass on the guards (`lib.rs`, `plan_clock.rs`, `roles.rs`, `dispatch.rs`, `battle/order.rs`, `battle/cast.rs`), survivors in the guards as findings |
| 936 | Medium | AI / Core | Settling across planes: a settler walks through a tower to a site on the other plane, so that Myrror (or Arcanus) is settled from the other side too; found by task 931 |
| 947 | Low | Battle | A unit that Chaos Channels mutated in a battle and Raise Dead then brings back in the same fight returns unmutated, and the world never gets the mutation (found by task 945) |
| 954 | High | Core | The metamorphic test of class 10 (`docs/f4x-core-test-design.md`): two worlds that differ only in what a player cannot see give its `PlayerView` the same answers to every query; a query added to the view and not to the test list fails it |
| 956 | Medium | AI | Check whether the AI's exceptions to "reads only its view, acts only through its seat" are necessary: `controller.rs`, `offer::answer_resales`, `gateway::send` for another player |
| 958 | Low | Core | `ship_room_at` finds the ships on one square through the occupancy index (`units_at`) instead of scanning every unit |
| 959 | Low | Core | `path_crosses_full_square` counts the units on the squares of the path through the occupancy index, not one pass over every unit |
| 960 | Low | Core | `full_squares` asks the occupancy index for the squares' counts instead of counting every unit in each path search |
| 961 | Low | Core | `bridge_squares` walks the owner's army ledger instead of querying every unit with a `Bridge` |
| 962 | Low | Core | The units near a viewer (`world/view.rs`) and the `Walk` effect of the vision recount read one player's units from the army ledgers, not by a query over all units |
| 963 | Low | Core | `hostile_set`'s fallback branch (player entity not found) asks the army ledger or is removed |
| 964 | Low | Core | `transport.rs`: `stranded_ships` and `stranded` scan every unit; look at the ledger and the occupancy index for them |
| 965 | Low | Spell | Spell target tests (`can_cast_anywhere`, `spell/world.rs`, `strike.rs`) loop over all units; narrow them to the units that can be a target |
| 966 | Low | Core | A city index (square to city) kept by the world, for `city_at` and the box scan of `foreign_owners_near` |
| 967 | Low | Core | The city index also holds each city's owner (rows of city, square, owner): `city_rows` reads it, then the scans of cities by owner |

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

**936. Settling across planes.** Found by task 931, 6 December 2026. A settler never leaves its plane: the site
assignment (`city_site::assign`) gives it only sites of the plane it stands on, because the `Settle` role takes no
doors (`takes_doors` in `task_walk.rs` lists Raid, March, Perimeter, Muster and Scout) and its walk is a plain
`go_to`. A wizard whose cities are on one plane settles the other plane only with settlers made there. To let a
settler cross by a tower: (1) the site search counts the squares past a tower as reachable
(`World::reachable_squares_from`, which already walks on after a door), with the tower on the way kept with the
site; (2) `Settle` takes doors in `takes_doors`, and the walk gets that tower as its door, not `ai.crossing`, which
is the campaign's and is shared by every walk; (3) the escort goes along through the tower (its stack moves as
one), and a settler that cannot use a tower (it has no planar travel of its own and the tower is held by an enemy
or a monster) leaves the site to another; (4) the site is judged by the same cost as one on the plane (the way
there is longer by the walk to the tower), so a close site on the plane still wins. Tests: a settler on an island
with a tower and a free site on the other plane founds a city there; one with the tower held by an enemy does not
take the site; the choice of a near site on the plane over a far one past a tower. Measure with `soak-versus`:
how many cities each plane holds, and that the first cities come no later.

**947. Chaos Channels, then Raise Dead, on one unit.** Found by task 945, 6 December 2026. `Battle::revive` rebuilds a
dead unit from the `Revival` facts, which are the world's unit as it was when the battle began, so a unit that Chaos
Channels mutated in the fight and that Raise Dead (or Animate Dead) then brings back is whole but unmutated, and
`BattleUnit::mutation` is reset by `put_unit`, so `apply_battle_outcome` does not give the overland unit the mutation
either. Before 944 and 945 the world did both at the cast, so the mutation stayed. Keep it: `revive` carries the dead
unit's `mutation` over and applies it to the rebuilt sheet (the same change `channel_unit` makes, taken out into one
function), so that the battle unit and the outcome both have it. A unit that fell with the mutation in the battle and is
raised has it. Tests: cast Channels, kill the unit, raise and animate it, check the unit's abilities and realm, and
that `UnitOutcome::mutation` names it. The pin of the battle moves only if a played case does this.

**954. The metamorphic test of class 10.** Split out of tasks 952 and 953, which named it as their test. A core
test builds, for each world and each player, a second world that differs only in what the player cannot see (an
enemy stack added, moved or removed under the fog; an unseen city's production, garrison or buildings; an unseen
lair's guards; another wizard's mana, research or spells; after 953 the terrain of an unexplored square), checks
each change is unseen first, and compares the answers of every `PlayerView` query. The exceptions decided by the
user are named in the test (a player's whole strength from the tally, an unseen lair's stored apparent strength
until task 851). The list of queries is complete: a public query of the view that is not in it fails the test,
naming it. The first run is expected to find leaks; each is fixed or recorded as a decision. Do it before 953's
changes to the paths, so that the test shows what they close.

**956. Are the AI's exceptions necessary?** Asked for by the user, 7 December 2026. Task 906's clippy ban
(`clippy.toml`: `World`, `Game`, `Game::apply`, `Seat::game_mut`) is allowed outside test code in three places:
the host's side (`controller.rs`: `computer_players`, `computer_ais`, `seats`, `play_round`, `AiController::notice`),
`offer::answer_resales` (which holds the game and seats each AI in turn), and `gateway::send`, which calls
`seat.game_mut().apply(player, command)` when the AI acts as a player other than its seat's own. For each, find out
whether it is needed: can the host side live in `f4x-master` or the tools, so that `f4x-ai` never names `Game`;
can the resale answer be a `Controller` step of the master; who sends a command as another player, and why (a
rule that says the AI may do that, or a shortcut)? Remove what is not needed, and for what stays write down the
reason in `gateway.rs` and `docs/f4x-ai-test-design.md`. Tests that build a world keep their allow.

**958. `ship_room_at` through the occupancy index.** Found by the review for task 903, 7 December 2026. `ship_room_at`
(`unit/transport.rs`) is the fallback when no `ship_room` set is armed and `plan_step` asks it for every water step of a land
unit (`movement.rs`). It queries every unit in the world to find those on one square. `units_at(at)` uses the occupancy index;
test the owner and the sailing movement on those few. Prove it by equal saves of the p7 bench and time it (`docs/KNOWLEDGE.md`,
"Ask the ledger before scanning the ECS"). Done 7 December 2026 at the user's request although the p7 bench showed no gain: saves equal, 25.4 s for 40 turns before and after (below the 1% bar). Kept for longer soaks and bigger games; not checked: how often the fallback runs.

**959. `path_crosses_full_square` through the occupancy index.** Found by the review for task 903, 7 December 2026.
`unit/pathing.rs` walks every unit in the world once for each ordered move and does a linear `find` over the path squares for
each. Count the units of each path square with `units_at` instead (cost: the path length, not the unit count). Same proof as
the other speed steps: equal saves, timed. Done 7 December 2026 like 958: saves equal, 25.4 s for 40 turns before and after (below the 1% bar); kept for longer soaks and bigger games.

**960. `full_squares` from the occupancy index.** Found by the review for task 903, 7 December 2026. `Economy::full_squares`
(`unit/movement.rs`) counts every unit on the map, and each path search of a walking stack (`pathing/grid.rs`) asks it. The
occupancy index (`unit/occupancy.rs`) already keeps the units of each square: read the counts from it (the tower rule of one
stack for both planes stays), or keep the set for the turn like the hostile register (`unit/kept.rs`, checked by
`F4X_CHECK_UNITS`). Same proof as the other speed steps. Done 7 December 2026 with the occupancy index (`Occupancy::counts`, checked against a scan under `F4X_CHECK_SQUARES`): saves equal, 25.4 s for 40 turns before and after (below the 1% bar); kept like 958 and 959. Follow-up the same day: the index itself was made exact within a round (units only, no ECS check on a read, built afresh at each round end), 24.75 to 24.2 s user time for 40 turns (2.3%), saves of turns 420 and 440 equal to those before 958. The earlier "25.4 s" figures are wall-clock times of 1 s steps, too coarse to see a 1% step.

**961. `bridge_squares` through the army ledger.** Found by the review for task 903, 7 December 2026.
`unit/transport.rs` queries every unit with a `Bridge` and filters by owner; `pathing/grid.rs` calls it for every search of a
walking stack. Walk `player_units(owner)` and test `is_bridge`, as `ship_room_squares_for` does since task 903. Same proof. Looked at 7 December 2026: the description above was wrong. `Bridge` is a marker component, so the hecs query in `bridge_squares` visits only the archetypes that hold it (the few parked bridge ships), not every unit; walking the owner's ledger would test every unit of the owner instead. Not implemented; close this task unless a profile shows `bridge_squares`.

**962. Player-by-player scans of units.** Found by the review for task 903, 7 December 2026. Two places want one player's
units, or everyone else's, and query all units: `world/view.rs` (the units near a viewer, `unsorted_units` filtered to
`owner != viewer`) and the `Walk` effect of `map/vision.rs` (a query filtered to the owner). The second runs after every walk.
Use `player_units` for the player's own and the ledgers of the other players for the rest. Same proof. Done 7 December 2026: `sightings_where` reads every other player's ledger (`player_ids`, `player_units`), the `Walk` effect reads the player's own, and `foreign_owners_near` (the owners met within a unit's sight radius, asked by a move) reads the units of the squares of its box from the square index; its cities are still queried. Saves equal; 24.12 to 23.91 s user for 40 turns (0.9%, three runs each); soaks clean with `F4X_CHECK_VISION`, `F4X_CHECK_SQUARES` and `F4X_CHECK_UNITS`.

**963. `hostile_set`'s fallback branch.** Found by the review for task 903, 7 December 2026. `Economy::hostile_set`
(`unit/movement.rs`) has a branch for a mover whose player entity is not found, which calls `unit_owner` for each unit. Find out
whether it can happen; if it can, use the ledgers (every other player's units), if not, remove the branch. Not a hot path. Done 7 December 2026: the branch can only be reached by a mover that is no player (test code); it is removed, and one query now serves both cases (`mine != Some(owner)`: such a mover owns nothing). Walking the other players' ledgers instead was tried and was 0.3% slower (23.35 to 23.45 s user for 40 turns), because the query already reads each unit's owner in one pass; dropped. Saves equal, speed unchanged.

**964. Scans of all units in `transport.rs`.** Found by the review for task 903, 7 December 2026. `stranded_ships` and
`stranded` loop over `all_units()` (sorted by serial) and test the position and owner of each. Find out how often they run
(after every command?) and whether the ledger (per player) or the occupancy index (units at sea) gives the same answer in the
same order; the order decides which unit is lost first, so the saves must stay equal.

*Looked at, not changed (7 December 2026).* Both run once per player at the start of the player's turn
(`turn.rs`, `drown_stranded(Some(player))`), once after a battle, and from the dispel and the item swap of a hero
(`dispel.rs`, `armory.rs`, both rare): about 14 passes over the units per round with seven players, each pass a
position, owner and movement test per unit before the early `continue`. The stack and path work happens only for a
ship on land or a land unit at sea, which are rare. That is milliseconds a round against a round of about half a
second, and the hot spots listed from the profiles of the 7-wizard bench do not include them (not searched by name). A ledger walk would also cut the
passes to one player's units, but the per-unit test stays, so the gain is below the 1% bar of the speed steps.

**965. Spell target tests over all units.** Found by the review for task 903, 7 December 2026. The test of whether a spell
can be cast at all (`spell/cast.rs`, `any(|u| ok(Target::Unit(u)))` over `all_units()`) runs the whole target check for each
unit in the world; `spell/world.rs` and `spell/strike.rs` also loop over every unit and then drop those not in a city or not
in range. Narrow each to the units that can be a target first (the player's own from the ledger, the units of a square from
the occupancy index, a unit kind from the spell's target rule). The AI asks this for every spell it considers, so time it with
the 7-wizard bench.

*Looked at, not changed (7 December 2026).* The premise does not hold in the code: `spell/cast.rs` has no
`any(|u| ok(Target::Unit(u)))` loop; its `units()` only feeds `resolve_targets` (`rules/exec.rs`). The loops over every
unit that remain are global by the spell's rule: Meteor Storm (`world.rs:152`, `strike.rs:341`, every unit outside a city)
and the slaying previews (`strike.rs:322`, every unit the spell may kill); nothing there can be narrowed first. Only
`UnitsOnChosenSquare` (ice storm, stasis, fire storm, black wind) could read `units_at` instead of a test over all units,
in the same serial order; it runs once per cast of a rare overland spell, so it would not show in the bench and falls
below the 1% bar. Not changed; do it only if a profile ever shows `resolve_targets`.

**966. A city index.** Found while working on task 962, 7 December 2026. `Economy::city_at` scanned every city unless a computer
wizard's turn had armed a kept map of the squares, and `foreign_owners_near` (`world/view.rs`) scanned every city for the owners
within a unit's sight. `city/index.rs` now keeps the city on each square for the world, like `unit/occupancy.rs` does for the units:
a city never moves, so it enters the index in `World::spawn_city` and the loader and leaves it in `despawn_with_spells`; it is built
afresh at each round end and on a load, is not saved, and test builds and `F4X_CHECK_SQUARES=1` compare every answer with a scan
(`world_problems` reports a city missing from it, `city-index`). The kept map of `unit/kept.rs` is gone. Done 7 December 2026:
saves equal to those before task 958, 23.93 to 23.45 s user for 40 turns (2.0%, three runs each), soaks clean with the four checks.
Still open: other scans of all cities in `economy.rs`, `movement.rs`, `vision.rs` and `feature/entity.rs`; the ones that ask by
owner want a per-owner list of cities, which this index does not give.

**967. Owners in the city index.** Found while working on task 966, 7 December 2026. A city's owner changes in one place only,
`World::set_owner` (`put` of an `Owner` is covered too), so the city index (`city/index.rs`) can hold every city as a row of city,
square and owner, exact within a round. Step 1, done 7 December 2026: `Economy::city_rows` (`own_city_squares`, `can_found_city`, the
trade sum, `city_count`-style counts in `fortress.rs`) reads the rows and no longer queries the cities; the kept list of
`unit/kept.rs` and `made_once` are gone. Saves equal to those before task 958; 23.4 to 22.9 s user for 40 turns (2.1%, three runs
each); soaks clean with the four checks. Step 2, done 7 December 2026: each row also holds the city's place in the order oldest first (serial, entity
id), and the scans of cities read the rows and no longer query: `vision_grid`, the Nature's Eye test, `cities`, `city_places`,
`cities_of`, `city_positions` and the cities of `hostile_set`; the owner is compared as an entity and the sort needs no lookup. No
per-owner list: the rows are few enough to filter. Saves equal; 22.95 to 22.03 s user for 40 turns (4.0%, three runs each).
