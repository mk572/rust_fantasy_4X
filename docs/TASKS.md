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
| 925 | Low | AI | AI tests, class 9: the five whole-game capabilities moved from `behaviour.rs` to `c9_capability.rs`, still ignored, listed in `docs/testing.md` |
| 926 | Medium | AI | AI tests, class 11: the decision tests reviewed against the design's rules; those a class replaces removed, with a table of successors |
| 927 | Low | AI | AI tests: a mutation pass on the guards (`lib.rs`, `plan_clock.rs`, `roles.rs`, `dispatch.rs`, `battle/order.rs`, `battle/cast.rs`), survivors in the guards as findings |
| 936 | Medium | AI / Core | Settling across planes: a settler walks through a tower to a site on the other plane, so that Myrror (or Arcanus) is settled from the other side too; found by task 931 |
| 947 | Low | Battle | A unit that Chaos Channels mutated in a battle and Raise Dead then brings back in the same fight returns unmutated, and the world never gets the mutation (found by task 945) |
| 954 | High | Core | The metamorphic test of class 10 (`docs/f4x-core-test-design.md`): two worlds that differ only in what a player cannot see give its `PlayerView` the same answers to every query; a query added to the view and not to the test list fails it |
| 956 | Medium | AI | Check whether the AI's exceptions to "reads only its view, acts only through its seat" are necessary: `controller.rs`, `offer::answer_resales`, `gateway::send` for another player |
| 970 | Medium | AI | Settlers and magic spirits wait for orders for more than `plan_timeout_turns` rounds in the played games: find out whether that is right (no site, no node) or a gap (found by task 922) |
| 972 | Medium | Battle | A single-target battle spell (Disintegrate, Banish, Word of Death, Warp Lightning, also Holy Word) takes a unit it did not target from full to 0 in the deep run of the spell sweep: a bug or a gap in the checker |
| 973 | Medium | Core | One way to found a city, whoever owns it: the neutral city stops balancing its own farmers and taxes, and its farmers no longer fall back to the minimum after its garrison is sized |
| 974 | Low | Core | A unit that steps onto a full ship of its owner is refused with "no room", not as impassable |
| 975 | Low | Testing | The aliases written beside numbers in the code are checked by a test, not only by `scripts/check_id_aliases.py` run by hand |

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

**970. Units that wait for orders for over a hundred rounds.** Found by task 922, 7 December 2026. The checker of
`c6_plans.rs` bounds the wait of a soldier at `plan_timeout_turns`; the deep run (`F4X_DEEP=1`, 300 rounds) shows
settlers of every race (types 53, 62, 82, 87, 151) and magic spirits (154) in the role `AwaitingOrders` for over that.
Find out for each case why: no site left (then a settler could join a city or be dismissed), no open node (a
spirit could be dismissed or kept as a garrison), or a gap in the dispatcher. If the waiting is right, say so in
`docs/ai-design.md`; if not, give them a task. Then let the bound in `c6_plans.rs` cover all units, not only soldiers.

**972. A single-target spell takes down a unit it did not target.** Found 10 December 2026 during the
`rand` 0.10 upgrade; there before it too. The deep run of the battle spell sweep
(`F4X_DEEP=1 cargo nextest run -p f4x-battle --test it every_battle_spell_does_what_its_kind_says`,
`crates/f4x-battle/tests/it/c10_magic.rs`) fails with `unit N, not a target, went from H to 0` for
Disintegrate, and before the upgrade for Banish, Holy Word, Word of Death and Warp Lightning, in a few cases of
the matrix after 40 or 80 commands of random play (e.g. attackers `[53]` vs defenders `[21]`, seed 683; `[23]` vs
`[125]`, seed 3971). The normal run passes. Find what takes the other unit down in the same step: a real effect
of the cast that the checker in `effect_problems` does not know (a unit bound to the target, such as a summoned
or a carried one, or the battle ending), or a spell that hits more than its aim. A bug is fixed in the battle; a
rightful effect is taught to the checker. Then the deep run of the sweep passes.

**973. One way to found a city, whoever owns it.** Asked for by the user, 11 December 2026, after task 778 found that
`found_neutral_city` (`city/neutral.rs`) sizes the new city's garrison by balancing its owner's farmers and taxes, then puts
the farmers back to the city's minimum, so a new neutral city does not pay for the garrison it was given until the race's
player sets its farmers on its turn. Every founding ends in `spawn_city` (a settler's outpost, `Command::FoundCity`, the
wizard's capital in `wizard/fortress.rs`, the neutral city), but the neutral one adds steps of its own: a size, the starting
buildings by size, a garrison sized to the budget, and taxes and farmers set by core for the owner (`docs/design.md`
section 8: core decides nothing for a player). Make one founding function that every owner goes through, with the size,
the buildings and the garrison as its inputs; the owner sets its farmers and taxes as any player does. The garrison is
sized against the budget the city has once its farmers feed it, without leaving them changed. The test
`a_neutral_city_starts_with_what_its_land_holds_buildings_it_has_the_needs_for_and_a_garrison_it_pays` (`c9_city`) then
checks the budget without balancing the farmers itself. *Needs:* nothing.

**974. A full ship says "no room".** Found by task 778 (11 December 2026, `c6_setting`,
`a_ship_carries_as_many_units_as_its_setting`): a land unit that steps onto a sea square where its owner's ship is full is
refused with `MoveError::Impassable` (`unit/movement.rs`, `step_entry`), the reason of a sea with no ship. "No room"
(`MoveError::NoRoom`) is told only when land units sail out in a ship's stack. Tell "no room" when a ship of the owner
stands there; mind that `order.rs` keeps an order refused for "no room" for another try, so a standing order that meets
a full ship would then wait instead of failing (decide which is meant), and that path searches ask `step_entry` for
every sea square (no slower for them). The test then asks for `NoRoom`. *Needs:* nothing.

**975. The aliases beside numbers checked by a test.** Found by task 778 (11 December 2026): the old test
`every_written_ability_number_has_the_alias_of_abilities_ron` (removed with the old suite, `d7224b78`) failed when an
`Ability::new(N /* alias */)` in core, the AI or the client named another ability than its comment. Since then only
`scripts/check_id_aliases.py` checks this, wider (buildings, units, spells, realms and more), when someone runs it. Make
it a test (the checks of the script, in Rust, over the sources of the crates), so a wrong alias fails the suite.
*Needs:* nothing.
