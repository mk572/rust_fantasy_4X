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
| 926 | Medium | AI | AI tests, class 11: the decision tests reviewed against the design's rules; those a class replaces removed, with a table of successors |
| 927 | Low | AI | AI tests: a mutation pass on the guards (`lib.rs`, `plan_clock.rs`, `roles.rs`, `dispatch.rs`, `battle/order.rs`, `battle/cast.rs`), survivors in the guards as findings |
| 936 | Medium | AI / Core | Settling across planes: a settler walks through a tower to a site on the other plane, so that Myrror (or Arcanus) is settled from the other side too; found by task 931 |
| 947 | Low | Battle | A unit that Chaos Channels mutated in a battle and Raise Dead then brings back in the same fight returns unmutated, and the world never gets the mutation (found by task 945) |
| 954 | High | Core | The metamorphic test of class 10 (`docs/f4x-core-test-design.md`): two worlds that differ only in what a player cannot see give its `PlayerView` the same answers to every query; a query added to the view and not to the test list fails it |
| 956 | Medium | AI | Check whether the AI's exceptions to "reads only its view, acts only through its seat" are necessary: `controller.rs`, `offer::answer_resales`, `gateway::send` for another player |
| 974 | Low | Core | A unit that steps onto a full ship of its owner is refused with "no room", not as impassable |
| 975 | Low | Testing | The aliases written beside numbers in the code are checked by a test, not only by `scripts/check_id_aliases.py` run by hand |
| 976 | Medium | Battle / Rules | Review whether a unit taken by Possession or Creature Binding is destroyed at the end of a battle: today only when its taker wins, which punishes winning |
| 977 | Medium | Battle / Rules | Wall of Stone cast in a battle raises a wall on a square a unit stands on: decide where the unit goes, and the checker follows |
| 978 | Low | Battle / Testing | The test matrix's Islands ground deploys a ship without a deck on its side's island (land); decide what the Islands case is for |
| 984 | Medium | Battle / Rules | Battles with a flying ship on land: how a ship with Flight (or Wraith Form) deploys and fights, what it carries, and what happens when it loses the spell there |
| 985 | Medium | Battle / Rules | Fliers over squares blocked at ground level: whether a flier may stop on one, and what happens when it is grounded or loses flight there |
| 989 | Medium | Tests | Speed up the deep `c1_seat::the_games_are_their_commands` (710 s): replaying every game of the shared play from its commands |
| 990 | Medium | Tests | Speed up the deep `c8_diplomacy::every_proposal_is_answered_in_the_call_the_same_way_each_time` (697 s) |
| 991 | Medium | Tests | Speed up the deep `c8_diplomacy::a_defeated_wizard_is_never_answered_nor_approached` (689 s) |
| 992 | Medium | Tests | Speed up the deep `c4_persist::the_same_game_played_again_is_the_same_game` (679 s): a second play of every game of the cut |
| 993 | Medium | Tests | Speed up the deep `f4x-master` `matrix::the_game_holds_under_every_value_of_every_rule_setting` (640 s) |
| 994 | Medium | Tests | Speed up the deep `f4x-battle` `c4_legal::the_legal_list_is_what_apply_accepts_at_every_step_of_the_matrix` (398 s) |
| 1015 | Low | Tests | Test the language box's placement with the local art: its background, rows and Cancel button sit inside the box picture (26 mutants of `language.rs` the mutation run left missed) |
| 1020 | Low | AI / Rules | Measure the value of the new Caster of Magic abilities with the duel engine, in place of the fallback value |
| 1023 | Low | Rules | Mark the undead creatures (skeletons, ghouls, zombies, wraiths, death knights) as undead in the unit data |
| 1026 | Low | Mod / Client | Warlord: the music |
| 1029 | Medium | Rules / Mod | Warlord: the penalty by distance from the fortress |
| 1030 | Medium | Rules / Mod | Warlord: what a new unit gets from its city |
| 1031 | Medium | Battle / Mod | Warlord: city defences and buildings that act in a battle |
| 1050 | Medium | Mod / Rules | Warlord: unit and race rules the unit tables do not hold |
| 1051 | Medium | Battle / Rules | Warlord unit attributes: Mariner, Echo of Abyss, Lord of Storm, Rage, Counter Immunity |
| 1052 | Low | Client | The text of a world event can spill out of its box |
| 1055 | Medium | Mod | Warlord: its random events |
| 1056 | Medium | Battle / Mod | Warlord goblin abilities: Goblin Horde, Pox Host, Night Vision |
| 1057 | Low | Mod / Art | Warlord: pictures of the four new races |
| 1059 | Medium | Rules / Client / AI | The unit sheet's ability order is a list written in code |
| 1083 | Medium | Mod / Research | Community patch: its difficulty levels and lair budgets from its `MAGIC.EXE` and `WIZARDS.EXE` |
| 1084 | Medium | Mod / Rules | Caster of Magic: the lair treasure's tiers by turn and level, and what a failed reward pays instead
| 1085 | Low | Mod / Rules | Caster of Magic: the special treasure's book limit (18) and its retort checks
| 1086 | Medium | Mod / AI | Caster of Magic: what overland enchantments and city curses do to the feeling, from the program's tables |
| 1087 | Medium | Mod / Rules | Caster of Magic: the treaty thresholds (pact from 0, alliance from 40) and what an offer's answer counts |
| 1088 | Low | Mod / AI | Caster of Magic: a good or bad deed no longer counts double, and the late-game scaling of what AIs feel for each other |
| 1089 | Low | Mod / AI | Caster of Magic: breaking a treaty and declaring war (the penalties, the war timer) |
| 1090 | Low | Mod / AI | Caster of Magic: the Spell of Mastery's coalition against its caster |
| 1091 | Low | Mod / Rules | Caster of Magic: spell trading and tribute (the patience cost, ties, the +7, tribute scaled by turn) |
| 1092 | Low | Rules / AI | The base opinion table has Suppress Magic at -4; the program's table has -25 |
| 1093 | Low | Mod / AI | Caster of Magic: the starting feeling from shared books and alignment (needs the program checked first) |
| 1094 | Medium | Mod / Rules | Caster of Magic: Famine (the program's Drought) does not halve food; it cuts the city's size and its production bonus
| 1095 | Low | Mod / Rules | Caster of Magic: Dark Rituals no longer slows a city's growth in the program
| 1103 | Low | Mod / Rules | Caster of Magic: a raised unit keeps half its hit points rounded up, not down (task 1101)
| 1104 | Medium | Mod / Battle | Caster of Magic: Animate Dead can take the other side's dead and a Death creature, but not an undead unit (task 1101)
| 1105 | Low | Mod / Rules | Caster of Magic: Lycanthropy takes five enchantments and two mutations off the unit (task 1101)
| 1106 | Medium | Mod / Battle | Caster of Magic: the defenders of a walled city, or one with a Wall of Fire, get +2 defence in the battle (task 1101)
| 1107 | Low | Mod / Battle | Caster of Magic: the to-defend bonus only counts for the first 15 points of defence (the manual; not yet found in the program)
| 1108 | Medium | Mod / Research | Caster of Magic: the spell routines still unread (Battle_Unit_Special_Stats, the dispels, Life Drain, Warp Creature, Call Lightning, Consecration, Earth Lore and the overland casting)
| 1071 | Low | Mod / Rules | Rebuild MK's mod (the options its author wants) on the rules of the Warlord mod, as a version or a small mod *Needs:* 1066 |
| 1069 | Low | Mod / Client | The start menu says the base alone is the union sandbox; a new game asks for a version mod *Needs:* 1064 |
| 1073 | Low | Map / Def | Terrain rework: fold `table.rs` into the `TerrainClass` enum, and make magic nodes terrain features (room for Life and Death nodes) |
| 1035 | Medium | Mod | Warlord: the heroes |
| 1036 | Low | Mod / Legal | Warlord: check the rights to the Civizard map tiles, then decide whether to copy them |
| 1039 | Medium | Rules / Mod | Warlord item powers: Colossal Power, Sacred, Vampiric |
| 1040 | Medium | Rules / Mod | Warlord item powers: Egoism, Dark Force, Amplifier, Recharge, Stealth, Healing Aura, Binder |
| 1041 | Medium | Battle / Mod | Warlord item powers that act on the whole battle: Chaos Conduit, Plague Lord, Eye of Storm |
| 1044 | Medium | Battle / Rules | Warlord unit actions in battle: clones, traps, sapping, catapult, submerging, repair, retreat, spell charges |
| 1045 | Medium | Mod / Rules | Warlord: the new hero abilities |
| 1046 | Low | Mod / Research | Warlord: find out whether the six item powers without an item type can be crafted |
| 1048 | Low | Mod / Art | Warlord: find the missing building pictures |
| 1049 | Low | Rules / Diplomacy | Warlord: units that break no pact, and stealthy units scouting sites |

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
floating island have no measured rating and no estimate; since task 868 they are worth nothing in a fight. Measure them at
sea with the ladder (`f4x-tools duel ladder`, which fights on open ground today), add their rows to the reference
ratings (`crates/f4x-tools/reference/unit_ratings.ron`) and refit the estimate, once sea battles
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

**976. Taken units at the end of a battle.** Asked for by the user, 11 December 2026. A unit taken by Possession or
Creature Binding is destroyed at the end of the battle if its taker won, and goes back to its owner if its taker lost
(`Battle::check_winner` in `crates/f4x-battle/src/battle.rs`, `docs/combat.md` "Possession and Creature Binding at the
end", after ReMoM `End_Of_Combat`). That puts the winner at a disadvantage: the side that loses the battle keeps its
unit, the side that wins makes its owner lose it. Decide the rule by design.md's priorities (play, logic, balance before
the original): for example destroyed whoever wins, back to the owner whoever wins, or the original's rule as a rule
setting. Change `check_winner`, `docs/combat.md` and `docs/divergences.md`, with a test of each outcome (taker wins,
taker loses, a draw by the turn limit, a flight). Two findings of the deep run of 11 December 2026 touch the same code:
a bound unit that Confusion lends back to its owner for a turn has `bound_from` equal to its side, and if the battle
ends in that turn the end judges the binding by the lent side and sends the unit "home" to its taker (`c2_invariant`,
case attackers `[98]` vs defenders `[78]`, seed 2438); and the checker of task 972 counts the end's destruction of a
bound unit as the spell's doing. For now the original's rule stays (the user, 11 December 2026), and both are settled under it: the end judges a taken unit by its taker, and the checker knows the end's destruction (task 972). A change of the rule revisits them. *Needs:* nothing.

**977. Wall of Stone on an occupied wall site.** Since task 1037 the walls stand on the city area's edge, so units are on wall and tower squares more often. Found by the deep run of 11 December 2026 (`c2_invariant`,
`c10_magic`): Wall of Stone cast in a battle at a city raises every wall site, and `BattleMap::raise_walls` leaves a unit
that stands on a site where it is (a square it may not enter), so the checker reports `square: unit N stands on (11, 9)`
(cases attackers `[161, 38, 184, 64]` vs defenders `[130, 24, 61, 192]`, flying city, seed 6148914691236517205; and
attackers `[163, 44, 122, 25]` vs `[3, 188, 62, 101]`, seed 1, after 80 commands). `docs/combat.md` still lists Wall of
Stone in battle as not done. Decide the rule (no wall on an occupied site, the unit pushed to a free square, or the
unit may stay on the wall), write it in `docs/combat.md`, and make `raise_walls` and the checker agree. *Needs:* nothing.

**978. The Islands case of the test matrix.** Found by the deep run of 11 December 2026 (`c2_invariant`, case
attackers `[19, 57, 107, 95]` vs defenders `[64, 39, 5, 38]` on Islands, seed 6148914691236517205): `Case::build`
keeps only the units that may fight at sea on Islands ground, so here the defender's warship (38) alone, and
`place_side` puts it, with no deck (decks are made for `Ground::Sea` only), on its side's island, which is land. The
game never builds such a battle (`attacker_island`/`defender_island` are set by the tests only). Decide what the
Islands case is for (land units on the islands, ships on the water) and build it so; the checker stays. *Needs:* nothing.

**984. A flying ship in a battle on land.** Asked for by the user, 11 December 2026. A ship fights on land only when
Flight or Wraith Form lets it move there (`World::is_landlocked_ship` in `crates/f4x-core/src/battle/facts.rs`;
`UnitFacts::landlocked_ship`); then it joins the battle as a unit, and decks are laid out only for a fight at sea.
Work out and write in `docs/combat.md`, with a test of each: where it deploys, whether the units it carries fight
(deployed beside it, aboard, or kept out), how it moves and attacks, what happens when Flight is dispelled or it is
grounded on a land square (it may not stand there: stranded, destroyed, or kept), and what the world does with it and
its passengers at the end (`apply_battle_outcome`). Follow the original where it is known (ReMoM, cited), else decide
by design.md's priorities and record a departure in `docs/divergences.md`. *Needs:* nothing.

**985. Fliers over squares blocked at ground level.** Asked for by the user, 11 December 2026. In a battle a flier pays
the flying cost to enter any square that is not `Cell::Void` (`BattleMap::enter_cost_as`, `enter_cost`), so it may also
stop on a `Cell::Blocked` square (water in a land battle, an obstacle) that no walker may enter, and it passes the city
walls (`shut_by_walls`). Decide whether a flier may end its move on such a square or only cross it, and what happens to
a flier that stands there when it is grounded (Web, the `Grounds` flag: `may_stand` in `testutil/check.rs` then allows
it only on a walkable square) or loses Flight; then make the movement, the AI's choice of squares and the checker
agree, with tests. Task 904 (flying split from floating) is about the same moment over water; settle the two together
or say which comes first. *Needs:* nothing.

**989. Speed up the deep `c1_seat::the_games_are_their_commands`.** Found by the deep run of 12 December 2026 (`scripts/test_deep.sh` through `scripts/cool_run.sh --short`, 946 s in all, every test in parallel, so a time includes waiting for the CPU); the goal is a whole deep run of about 5 minutes. Profile it first (`sample`, `docs/KNOWLEDGE.md`, "Speed and caches"), alone and in the run; its 710 s include the wait for the
shared play (`support::played`, the 7 games of the cut, 300 rounds deep; the largest map takes 147 s alone) and then a
replay of every game from its recorded commands (`par_map`). Find out how the time splits between the two, and what a
replay spends its time on (the replay plays the whole game again, battles and all). *Needs:* nothing.

**990. Speed up the deep `c8_diplomacy::every_proposal_is_answered_in_the_call_the_same_way_each_time`.** Found by the deep run of 12 December 2026 (`scripts/test_deep.sh` through `scripts/cool_run.sh --short`, 946 s in all, every test in parallel, so a time includes waiting for the CPU); the goal is a whole deep run of about 5 minutes. Profile it first (`sample`, `docs/KNOWLEDGE.md`, "Speed and caches"), alone and in the run; its
697 s include the wait for the shared play; then, for every game, every pair of players and every kind of proposal it
copies the end state twice, has the AI answer in each, and once more through the plans' text (`Ai::from_text`). Find
out how many cases a deep run makes and what a case costs (the copies of the world, the answer). *Needs:* nothing.

**991. Speed up the deep `c8_diplomacy::a_defeated_wizard_is_never_answered_nor_approached`.** Found by the deep run of 12 December 2026 (`scripts/test_deep.sh` through `scripts/cool_run.sh --short`, 946 s in all, every test in parallel, so a time includes waiting for the CPU); the goal is a whole deep run of about 5 minutes. Profile it first (`sample`, `docs/KNOWLEDGE.md`, "Speed and caches"), alone and in the run; its 689 s
include the wait for the shared play; then, for every game and pair with a pact to propose, it defeats the one player
in a copy and plays a whole turn of every other AI there. Find out how many cases it makes and what a case costs.
*Needs:* nothing.

**992. Speed up the deep `c4_persist::the_same_game_played_again_is_the_same_game`.** Found by the deep run of 12 December 2026 (`scripts/test_deep.sh` through `scripts/cool_run.sh --short`, 946 s in all, every test in parallel, so a time includes waiting for the CPU); the goal is a whole deep run of about 5 minutes. Profile it first (`sample`, `docs/KNOWLEDGE.md`, "Speed and caches"), alone and in the run; its 679 s are a
second play of every game of the cut (`beside`), compared entry by entry with the shared play: it costs a whole shared
play by itself. Find whether the second play can be shorter or shared with another test that plays the cut again
(`a_game_saved_and_loaded_every_round_plays_as_the_straight_one` and the older-save test play it too) without losing
what it proves. *Needs:* nothing.

**993. Speed up the deep `matrix::the_game_holds_under_every_value_of_every_rule_setting` (`f4x-master`).** Found by the deep run of 12 December 2026 (`scripts/test_deep.sh` through `scripts/cool_run.sh --short`, 946 s in all, every test in parallel, so a time includes waiting for the CPU); the goal is a whole deep run of about 5 minutes. Profile it first (`sample`, `docs/KNOWLEDGE.md`, "Speed and caches"), alone and in the run; its
640 s load a saved world once for every value of every rule setting (every value in the deep run, the ends in the
normal one), then play each loaded case (`par_map`). Find what a case costs and which settings make the most cases.
*Needs:* nothing.

Done so far (12 December 2026): the ranges of the rule settings were cut to what the design allows
(`min_city_distance` 2 to 5, the arcane cap below the research slots, `farmer_food` and `worker_production` no
settings any more), and the deep run plays at most 10 values of a setting, evenly spaced (`testdir::evenly`).
Alone, deep: 179 to 110 s. Left to look at, by profile first: (1) the loads: the deep run still loads a whole
save for every number from 0 to 100 and 255 of each numeric setting, only to learn which values the game takes;
the range could be read from the validator instead of tried; (2) the refused commands: each case sends every
second command of the sweep (`step_by(2)` in the deep run) and writes the whole game as text twice per command
(`state()` before and after) to see that a refusal changed nothing; fewer commands, or a cheaper comparison than
the full text, would cut most of a case.

**994. Speed up the deep `c4_legal::the_legal_list_is_what_apply_accepts_at_every_step_of_the_matrix`
(`f4x-battle`).** Found by the deep run of 12 December 2026 (`scripts/test_deep.sh` through `scripts/cool_run.sh --short`, 946 s in all, every test in parallel, so a time includes waiting for the CPU); the goal is a whole deep run of about 5 minutes. Profile it first (`sample`, `docs/KNOWLEDGE.md`, "Speed and caches"), alone and in the run; its 398 s play every battle of the matrix at random and, in the deep run, check the whole
legal list against `apply` at the start and every 25th step (`list_problems` with `all`). Find what one full check
costs and how many cases and steps the deep run makes. *Needs:* nothing.

**1015. Test the language box's placement with the local art.** The mutation run of 13 December 2026 (task 755, `docs/mutation-testing.md`) left 26 mutants of `LanguageList::frame` (`language.rs` lines 160 to 194) missed: the sums that place the box's background picture (`draw_pic_rows`, `draw_pic`), the rows and the Cancel button, and the colour of the lit row. The rows, their hit rectangles and the drawn words share one `row_y`, so a click on the words always lands, whatever the sums say; only the picture can show a wrong placement, and it is drawn only with the extracted art (`assets-local/art`, `App::for_test_with_art`, skipped where it is absent). A test with the art: the box's pictures enclose every row and the Cancel button, the rows start below the top picture, the Cancel button is inside the bottom one, and the box is centred in the window; then rerun the 26 mutants (`--re` on `LanguageList::frame`) and list the ones that stay as equivalent. The lit-row colour needs the ink of a draw, which the seam does not record yet: add it to `Draw::Text` or leave that one out. *Needs:* nothing.

**1020. Measure the value of the new Caster of Magic abilities.** The abilities of task 1019 start with a fallback value. Measure each
with the duel engine and put the measured value in its place; this takes long runs (`scripts/cool_run.sh`).
*Needs:* nothing.

**1023. Mark the undead creatures as undead.** Skeletons, ghouls, zombies, wraiths and death knights are undead by nature (decided by
the user, 14 December 2026); demons and werewolves are not. Today only a unit made undead counts as `UnitKind::Undead`; these are
`Summoned`. To decide before building: what the mark does. Proposed: a separate `undead: true` on the unit row that counts for spell
targets and `KindIs` conditions while the unit stays `Summoned`, with upkeep and saves unchanged. The full status of a made-undead unit
would instead raise their upkeep by half and make Dispel Evil and Holy Word harder on them, which the original does only to raised
units. *Needs:* nothing.

**1026. Warlord: the music.** `WARLORD/Music` holds ten `.wav` files that `WARLORD.ini` lists by the Windows program's sound numbers (`File1=Music/124.wav`, `File5023=...`). Find which event or song of ours each one is (with `CoMWin1511`), and copy them in `scripts/warlord_mod_art.py`. The pictures are done. Plan: [`warlord.md`](warlord.md).

**1029. Warlord: the penalty by distance from the fortress.** `EcoProd.CAS` and its sisters ("Corruption"): gold, food, production and power of a city fall with its distance, capped at 30, the other plane at the cap. Off in the base game. Plan: [`warlord.md`](warlord.md).

**1030. Warlord: what a new unit gets from its city.** `CreateUnit.CAS`: bonuses from racial unique buildings, the Alchemist's Guild and ores, permanent on the unit. Plan: [`warlord.md`](warlord.md). `CreateUnit.CAS` also gives starting levels from Barracks and War College; the mod keeps the base thresholds for now.

**1031. Warlord: city defences and buildings that act in a battle.** City Walls, Fortification, Hillfort and the buildings that enchant the defence (manual, "Defensive Structures"; `EnterCombat.CAS`). Plan: [`warlord.md`](warlord.md). Also: Fortification has no picture in the city and no drawn walls (its Warlord picture is a wall strip).

**1050. Warlord: unit and race rules the unit tables do not hold.** By hand, after the import of task 1033: cheaper and dearer ships by race and Academy (`ProdCost.CAS`); the ore discounts on units; what the scripts give a race by itself (Dwarf and Klackon workers, Dwarf taxes and minerals, Goblin tax avoidance, Dwarf farmers and growth where the tables say so); units with both a ranged and a thrown or breath attack; the 40% To Defend of four units and the goblins' 20%; Xuanyuan room (a quarter more, at least one, `EcoMaxPop.CAS`); the growth a race has by the terrain of its city square and area (`EcoGrowth.CAS`); units with two levels of special attack (Sirens poison and death gaze, Poxbearers poison and death touch: the game has one `SpecialLevel`). Plan: [`warlord.md`](warlord.md), "Units".

**1051. Warlord unit attributes: Mariner, Echo of Abyss, Lord of Storm, Rage, Counter Immunity.** `Custom1`, `Custom2`, `Custom17` and `CounterImmunity` of `UNITS.INI` (`HELP.TXT`, `UnitCalc.CAS`). Plan: [`warlord.md`](warlord.md), "The custom attributes".

**1052. The text of a world event can spill out of its box.** Seen with the Conjunction of Chaos: its five lines run below the box (`f4x-client --seed 3 --turns 43 --shot FILE` with the Warlord mod).

**1055. Warlord: its random events.** Check which of Caster of Magic's events (task 1053) Warlord keeps and what it changes (manual, "events"), and set `events` of `rules.ron` in the mod.

**1035. Warlord: the heroes.** Stats, level gains and the 12 new heroes; abilities as far as task 1027's tasks have them. Plan: [`warlord.md`](warlord.md). *Needs:* 1033, 1045.

**1036. Warlord: the Civizard map tiles.** The mod's `tiles/` (1,761 pictures of 20x18) come from the Civizard tileset. The user checks who holds the rights first; the copy script of task 1026 leaves them out until then. Plan: [`warlord.md`](warlord.md). *Needs:* 1026.

**1039. Warlord item powers: Colossal Power, Sacred, Vampiric.** `UnitCalcPre.CAS` (powers 80, 82, 83). Colossal Strength raises the melee and the non-magic ranged attack by 40%; Sacred doubles the base attack and hit points and makes the carrier of the Life realm; Vampiric is life steal -5 with Create Undead. Plan: [`warlord.md`](warlord.md).

**1040. Warlord item powers: Egoism, Dark Force, Amplifier, Recharge, Stealth, Healing Aura, Binder.** `itempow.ini` 69 to 73, 79, 81 and the scripts; Invisibility also gives Stealth (`UnitCalc.CAS`). Egoism, Dark Force and Amplifier are program rules: where the scripts and `HELP.TXT` do not say, ask. Plan: [`warlord.md`](warlord.md).

**1041. Warlord item powers that act on the whole battle: Chaos Conduit, Plague Lord, Eye of Storm.** `UnitCalcPre.CAS` (powers 84 to 86): the battle starts with enchantments or a curse in place. Needs the combat spells they name. Plan: [`warlord.md`](warlord.md).

**1044. Warlord unit actions in battle.** Budding Clones, Install Trap, Sapping Wall, Construct Catapult, Submerge, Junk Repair, Reinforcement Unit, Tactical Retreat, spell charges on units and their recharge (`CombatEndTurn.CAS`). Plan: [`warlord.md`](warlord.md).

**1045. Warlord: the new hero abilities.** `heroabil.ini` 24 to 37 and `UnitCalcPre.CAS`; used by the heroes of task 1035. Plan: [`warlord.md`](warlord.md).

**1046. Warlord: the six item powers without an item type.** +5 and +6 Defense, +5 and +6 Resistance, Life Steal and Lionheart have every item type set to 0 in `itempow.ini`, so the mod treats them as `found_only`. That is certain only for Life Steal (the file says "disable"); the manual once priced Lionheart for crafting. Check in Caster of Magic for Windows with Warlord loaded whether Create Artifact offers Lionheart, or +5 Defense on a shield; also whether found items carry them (row chances of `itempow.ini`). Then correct `mods/warlord/content/item_powers.ron`. Plan: [`warlord.md`](warlord.md).

**1048. Warlord: find the missing building pictures.** Monument and Linking Towers (they borrow the Amplifying Tower's) and Fortification (none; Warlord's `Building41` is a wall strip) have no picture in the mod's folder or the DOS Caster of Magic DLC. They are possibly only in Caster of Magic for Windows (its own graphics data, buildings 35, 36 and 41): look there, and add them to `scripts/warlord_mod_art.py`. Magic Market and Amplifying Tower, taken from the DLC now, may have redrawn pictures there too. Plan: [`warlord.md`](warlord.md).

**1049. Warlord: units that break no pact, and stealthy units scouting sites.** A unit with `Ignorepact` (settlers, engineers, clergy) or Stealth near another wizard's cities is no breach of a pact, and a stealthy unit sees exactly what guards a lair or node (`HELP.TXT`, Stealth). What a pact breach is stays a decision of the players and the AI. Plan: [`warlord.md`](warlord.md).

**1056. Warlord goblin abilities.** Goblin Horde (a Warboss: each goblin unit of its side gives goblins +3% to hit and to defend, at most 20), Pox Host (Poxbearers: goblins -1 attack and armour, others -3, -3 and -1 resistance, while one lives) and Night Vision (+10% to hit and defend in Darkness or Eternal Night) (`HELP.TXT`, `DisAbil.CAS`, `UnitCalc.CAS`, `CombatEndTurn.CAS`). Split from task 1034. Plan: [`warlord.md`](warlord.md).

**1057. Warlord: pictures of the four new races.** They borrow other races' townsfolk (`townsfolk` in `race_art.ron`), Goblin houses are the mounds (Warlord's house type 3 is not drawn). Settlers and Rakhshasa Manticores borrow unit pictures. Plan: [`warlord.md`](warlord.md).

**1059. The unit sheet's ability order.** `LISTED` in `unit_sheet.rs` names the abilities the unit sheet shows and their order. It belongs in a setting file (the content rules in `CLAUDE.md`). Found in task 1058, which did not search the code for every such list.

**1083. Community patch: its levels and lair budgets.** The patch's files are in `reference/com-windows/Master of Magic Community Patch` (`MAGIC.EXE`, `WIZARDS.EXE`, `Readme.txt`, `whatsnew.pdf`). Read them against the Official Release (`ovm2.py`-style overlay diffs, the program wins over the notes) and give the `community_patch` mod its own levels: how many there are, their ids, and every figure a level fills in (the groups of `levels` in `rules_settings.ron`: wizards, ai, world, rules, events, scoring), as tasks 1079, 1081 and 1082 did for Caster of Magic. Also check what the patch changes in the lair budgets and the computer wizards' making (`ai.wizards.way`, `ai.extra_defenders`, the clocks of `threat.clocks`, `lairs.ron`) and set them in the mod. File what the engine has no setting for as a task of its own.

**1084. Caster of Magic: the lair treasure's tiers and fallbacks.** Found in task 1078 by diffing `Lair_Generate_Treasure` (overlay 83) of `WIZARDS.EXE` against the Official Release's. The reward kind of a site (1 to 4 a spell of rising rarity, 5 one pick of special treasure, 6 two picks) is lowered while the game is young: with `limit = 12 * (16 - max(0, level - 3))` (the level counted from 0, so 192 turns up to level 3, then 180, 168, 156), a kind 4 (very rare spell) before turn `limit` becomes kind 5, and a kind 3 (rare spell) before turn `limit - 72` becomes kind 2 and adds a 1600 item to the hoard (a 1600 mana if the hoard already holds three items). What a reward that finds nothing pays also changed: a spell kind that finds no spell pays an item (mana at three items) worth `300 * kind`, a failed kind 5 pays 1800 and a failed kind 6 pays 3600 (the Official Release: 1200 for both, 1000 mana at three items; ours: `docs/lairs.md`, "Items are real"). Needs a setting in `lairs.ron` for the tier limits and the fallback values (the content rules in `CLAUDE.md`), read by `feature/lair.rs`. Not yet read: what the boxes of `Do_Lair_Confirm` (190 bytes changed, mostly texts) show; check them with this task.

**1085. Caster of Magic: the special treasure's limits.** Found in task 1078 by diffing `EZ_SpecialTreasure` of `WIZARDS.EXE`: the "no more books" limit is a total of 18 books (12 in the Official Release), the five two-pick retorts are the program's own ids (two of them renumbered), and the checks that keep Life and Death retorts and books apart are rewritten (the Official Release's never fire, ReMoM `OGBUG`): read them from the program (`rd.py`-style diff, the changed block at 0x1ea of the routine) before changing ours. A prisoner is also picked with 512 tries (100): `Pick_Random_Hero`. Check what `claim_lair` has for the book and retort rewards and make the limits a setting.

**1086. Caster of Magic: what overland enchantments and city curses do to the feeling.** Found in task 1078, from `Change_Relations_For_Enchantments` and its city-curse sibling in overlay 128 of `WIZARDS.EXE` (the program's spell numbers are ours plus one). The program's table, one-time at casting (the value) and each turn (a tenth of it, the divisor 10): Spell of Mastery -50 (Official Release: the same); Eternal Night -12 (same); Evil Omens -20 for **every** wizard (was: only those with Life or Nature books); Suppress Magic -10 (was -25); Great Wasting -20, Meteor Storm -15, Armageddon -25 and Chaos Surge -10 for those without Chaos books (all the same); **Aura of Majesty `max(0, (59 - the feeling toward the caster) / 30)`**, and each turn the whole of it, not a tenth (Official Release: +10, a tenth a turn); **new: Death Wish -12 and Great Unsummoning -6** (the program's table has them, the Official Release's not); switched off (the program's test of the spell number is a jump): Zombie Mastery (was -14), Wind Mastery (-4), Doom Mastery (-8), Life Force (-20), Tranquility (-20), Crusade (-10), Holy Arms (-5), and Nature's Wrath, whose block the program rewrote to "-20 for a wizard with any book but Nature" and then jumped over (the manual lists it as -20; read the call sites in `Cast_Spell_Overland` before deciding; `Diplomacy_Growth_For_Enchantments` also swaps the spell numbers it passes for Nature's Awareness and Nature's Wrath). City curses (all with type 13): Earthquake -9, Corruption -5 (was -25), Raise Volcano -10 (was -50), Chaos Rift -9 (was -5), Call the Void -40 (was -20), Evil Presence -9 (was -5), Famine -9 (was -5), Cursed Lands -9 (was -5), Pestilence -12 (was -8). Give Caster of Magic its own `ai_strategy.ron` `opinion` group (`enchantments`, `city_spells`) with these, and a lever for the Aura's formula (the entries so far are fixed numbers). Check that a mod may replace `ai_strategy.ron` whole (`docs/modding.md`).

**1087. Caster of Magic: the treaty thresholds and what an offer's answer counts.** Found in task 1078, from `Diplomacy_Propose_Treaty` and `Diplomacy_Test`. A wizard's pact needs the other's feeling **0 or more** (Official Release: above 10), an alliance **40 or more** (above 50), and a third offer (probably breaking an alliance, not decoded) 0 or more (above 24). `rules.ron` `diplomacy.pact_relation` and `alliance_relation` read "above", so the values are -1 and 39; check first that our feeling scale (`Ai::feeling`) is the program's -100 to 100. The answer to an offer (`Diplomacy_Test`): the military modifier is `(the human's strength / the AI's strength) * 100 - 115`, half the treaty patience is counted for a treaty offer, +40 for a Charismatic proposer (the manual: pact `patience/2 + hidden + visible + personality + military - 190 + Random(30)`, alliance -240; under -75 refused, to -50 a spell is demanded, to 0 gold, from 0 accepted). Our AI answers by its own score (`docs/ai-diplomacy-b.md`, no dice): decide how much of this belongs in it (the Charismatic bonus and the thresholds do) and what stays the original's.

**1088. Caster of Magic: no double effect, and the late-game scaling.** Found in task 1078, from `Change_Relations`. The Official Release doubles a good deed to someone who dislikes the doer (and caps it at +10) and a bad deed to someone who likes them, and divides a deed by `feeling / 25 + 1` when it points the same way as the feeling; **the program drops all of it** (the manual says so too). It also drops the Lawful doubling and the Maniacal 3/2 and 3/4 factors and the Charismatic doubling and halving, as far as the diff shows (check). After turn **150** (was 200), a deed between two computer wizards is scaled by the difficulty: a bad one by `(12 - level) / 10`, a good one by `(4 + 2 * level) / 10` (0 to 6; was: good doubled, bad divided by `level / 2 + 1`). Our `opinion.rs` `weighed` has the counterpart of the first (`a_good_deed_counts_for_more_when_it_is_needed_and_a_bad_one_when_it_is_not`): make its strengths levers and give Caster none. The late-game scaling needs a lever of its own (a turn and two formulas by level).

**1089. Caster of Magic: breaking a treaty and declaring war.** Found in task 1078, from `Break_Treaties`, `Break_Treaties_` and `Declare_War`. Declaring war sets the war timer `Random(1) + 0` (Official Release `Random(10) + 15`: no minimum war length), marks hostility 2 (was 1) for both, and clears a new byte of the pair. Breaking a pact or alliance now **lowers** the breaker's hidden relation by 10 or 20 (the Official Release's sign was a bug, `docs/diplomacy.md` section 10) and no longer takes 5 more. A human who breaks a treaty through the talk loses `Random(20) + 50` of the feeling (was `Random(6) + 6`), from no higher than -50. Compare with what `diplomacy/` and `opinion.rs` do for an oath broken (`an_oath_broken_is_held_against_the_breaker...`) and decide which of these are rules (a minimum war length is) and which are the original's scoring.

**1090. Caster of Magic: the Spell of Mastery's coalition.** Found in task 1078, from `Change_Relations` (action type 8, a human attacker): the program lets the other wizards, if the deed is large enough (`-value / 2 >= 11`) and they are in the right state, take a new hostility (6, the manual's Jihad) towards the caster and raises the feeling between those wizards by 9, so they act together against the caster; the manual says the Spell of Mastery triggers Jihad and the AI then builds stacks to attack the fortress. We have `MASTERY_ENEMY` and the leader rules (`docs/ai-diplomacy-b.md`): check whether they give the same (all the other wizards turn on the caster, with their whole army), and do not copy the hostility byte.

**1091. Caster of Magic: spell trading and tribute.** Found in task 1078, from `Diplomacy_Exchange_Spell` and `Diplomacy_Offer_Tribute`. A spell trade tires the AI by `Random(40) + 10` (was `Random(50) + 20`); a trade counts +7 (was +5) and is accepted at an equal research value (was: a higher one only); a trade is no longer refused for a spell the receiver already has (the program drops two calls); the gold asked as tribute scales with the turn: `max(100, (100 + 25 * (8 * turn / reserve - 1)) * 8 * turn / 100)`-like (not fully decoded: read `Diplomacy_Offer_Tribute` again before building), where the Official Release capped the reserve at 32000. Compare with `ProposalKind` handling of gifts and trades in the AI (`diplo_b_talk.rs`) before deciding what is a rule.

**1092. The base opinion table's Suppress Magic.** Found in task 1078: the program's table for overland enchantments (Official Release and Caster of Magic alike) has Wind Mastery -4 and Suppress Magic **-25** (the manual says -25 too); ReMoM's listing, which `ai_strategy.ron` `opinion.enchantments` follows, has -4 for both. Check `Change_Relations_For_Enchantments` in the Official Release's `MAGIC.EXE`/`WIZARDS.EXE` against ReMoM's spell numbering and correct the base table (and its test) if ReMoM has the spells in a different order.

**1093. Caster of Magic: the starting feeling from shared books and alignment.** The manual (not yet checked in the program) says a new game starts each pair at +2 for each shared book (every realm) less `3 * (|alignment difference| - 4)`, with alignment `(Nature + Life) - (Chaos + Death)`; the best is +35 and the worst -66. Our `start_feeling` (`opinion.rs`) has the original's way and a colour-wheel way (`color_wheel_relations`). First find the program's start routine (`INITGAME`-side, overlay 49/50 or `Init_Overland`) and check the manual's formula against it; then give `opinion` levers for it (a book weight, an alignment weight, a free zone of 4) and set them in Caster of Magic.

**1094. Caster of Magic: Famine.** Found in task 1078, from `City_Maximum_Size`, `City_Food_Production`, `City_Minimum_Farmers` and `City_Production_Production` of `WIZARDS.EXE` (spell 188). The Official Release halves a city's food and its farmers' need and its maximum size; the program **drops all three halvings**. In their place the maximum size loses a flat amount (the code subtracts 0x18 = 24 from a figure it then clamps at 0; the manual's Drought text says the maximum population falls by 6, so the unit of that figure is not settled: read `City_Maximum_Size` again with its caller) and the percentage production bonus is set to none (`City_Production_Production`: the bonus stops at 100). The manual adds: a city over its new maximum shrinks by 120 people a turn, and units garrisoning a neutral city desert. Ours (`mods/caster_of_magic/content/spells.ron`, num 188): `CityFood` percent -50 and the `famine` city effect. Rebuild it from these, with the same rule for a city over its maximum as the other shrink causes. The unrest part was settled in task 1075.

**1095. Caster of Magic: Dark Rituals and growth.** Found in task 1078, from `City_Growth_Rate`: the Official Release takes 25 percent off a city's growth under Dark Rituals; the program jumps over that line (a `jle` made a `jmp`). The base spell has `CityGrowthPercent -25` (`crates/f4x-def/content/spells.ron`, num 162) and the mod only changes its cost, so the mod still slows growth. Drop the effect in the mod's entry, after checking that nothing else in the program reads Dark Rituals for growth.

**1103. Caster of Magic: a raised unit keeps half its hit points rounded up.** Found in task 1101, from `Cast_Raise_Dead` (overlay 131). The program sets a raised unit to `(figures + 1) / 2` figures when the figure count is odd, with the front figure wounded by half its hit points, and to `figures / 2` whole figures when it is even (one figure: all of it, wounded by half). What is left is half the total, rounded up. Ours (`raise_dead` in `f4x-battle/src/battlemagic/casting.rs`, `raise_dead_health_percent`) keeps `whole * percent / 100` rounded down, so a unit with an odd count of figures and odd hit points a figure comes back with one point less. Round the share kept up, and test it on such a unit with the mod's content (the battle tests load a mod as `a_units_own_to_block_stat_is_the_block_it_fights_with` does in `tests/it/c13_attack.rs`).

**1104. Caster of Magic: who Animate Dead can raise.** Found in task 1101, from `Cast_Animate_Dead` (overlay 131). The program lists every battle unit that is dead or drained (status 4 or 5, not gone, not "not involved"), is no hero, is not gone, has no Magic Immunity unless it is the caster's, and is not already undead (a bit of the overland unit's mutation byte, 0x20). It does not look at the unit's side, and it no longer refuses a creature of the Death realm (the Official Release does). A unit that was not the caster's drops out of the army when the battle ends (the unit's plane is set to 9 and its owner to the caster). The manual says the same ("turn enemy units against their own army after killing them", "even those immune to Death Magic if they were initially your own"). Ours (`can_animate` in `f4x-battle/src/battlemagic/aim.rs`) takes only the casting side's dead, and refuses any unit with Death immunity (`death_immunity_exception`, task 713); `animated_enemy` and `animate_bonus` are ready for the enemy case but nothing can reach it. Let the mod's version take the other side's dead, drop the Death-immunity refusal where the mod says so (a setting in `battle.ron`'s `changes`), keep the refusal of undead and of heroes, and test with the mod's content.

**1105. Caster of Magic: Lycanthropy cleans the unit.** Found in task 1101, from `Cast_Lycantrophy` (overlay 132). After the unit's type, experience and level are reset, the program ANDs the unit's second enchantment word with 0xd66f and its mutation byte with 0xfc: in the Official Release's numbering it takes Flame Blade (0x10), Holy Weapon (0x80), Heroism (0x100), Giant Strength (0x800) and Holy Armor (0x2000) off the unit and clears the first two Chaos Channels mutation bits. Ours (`lycanthropy` in `f4x-core/src/spell/wizard.rs`) keeps the unit's spells and its damage. **To check first:** the program's bit numbering may differ from the Official Release's (the DLC dropped and added unit enchantments), so find what those bits are in the program (the unit view's enchantment list, `USW_Build_Effect_List` of overlay 78) before deciding. Then make the mod's Lycanthropy end those spells on the unit, if they are the same.

**1106. Caster of Magic: defenders of a walled city.** Found in task 1101, from `Calc_Battlefield_Bonuses` (overlay 122). The Official Release adds 3 defence to every unit of the city's owner in a battle at a city (ReMoM marks it an `OGBUG`: a copy of the line in `Strategic_Combat`; ours does not have it). `WIZARDS.EXE` adds 2 instead, only when the city has City Walls or a Wall of Fire (the battlefield's `walled` and `wall_of_fire` words, ReMoM `Combat.h`). Whether it comes on top of the wall's own +3 against attackers outside is not known: check how `Battle_Unit_Attack_Target` and `Battle_Unit_Process_Attack` use the wall (the defence of a unit behind a wall is already `wall_defence`). Then set it in the mod (a `rules.ron` setting beside `wall_defence`) and test with the mod's content.

**1107. Caster of Magic: the to-defend bonus stops at 15 defence.** The manual's changelog says "the bonus To Defend is only applied to the first 15 defense points a unit has; additional defense above 15 is always rolled with the base 3/10 chance". Not found in the program yet (a helper at 0x196a of overlay 122 compares a value with 15; it was not identified). Ours rolls every defence die at the block chance with `to_block` added (`BattleUnit::blocks` in `f4x-battle/src/attack.rs`). Find the rule in `Battle_Unit_Process_Attack` and its helpers (read task 1108's routines first if it needs them), then add a `rules.ron` limit and split the dice.

**1108. Caster of Magic: the spell routines still unread.** Task 1101 did not read: `Battle_Unit_Special_Stats` (overlay 116, 3205 bytes, 2088 changed: the node-alignment bonus at its start and every enchantment's effect on a unit's stats), `Combat_Cast_Dispel` and `Combat_Cast_Disenchant` (overlay 131), `Cast_Disenchant`, `Square_Has_Disenchant_Target` and `Global_Enchantment_Bind` (the Spell Binding routine; overlays 135 and 136), `Cast_Spell_Overland` and `Cast_Spell_Overland_Do` (overlays 134 and 135), `Questionable_Spell_Cast`, and, in overlay 133, the routines for Life Drain, Warp Creature, Call Lightning and Magic Vortex (the names of that overlay's rows in the research notes are one slot off; read each by its content). Also Earth Lore (the manual: it shows the monsters that guard lairs, nodes and towers; ours explores the 12 by 10 block, `earth_lore` in `f4x-core/src/spell/special.rs`), Consecration (`Apply_Consecration`; the manual: corruption nearby may be removed each turn; the earlier note that it also moves relations is not checked) and Corruption (the routine itself was not told apart from its neighbours in overlay 130, where the changes are 22, 25 and 18 bytes). Method: `docs/caster_of_magic_gaps.md`, "Spell routines (task 1101)".

**1069. Start menu for the sandbox.** The base alone is the union; the start menu says so and a new game suggests a version mod. *Needs:* 1064.

**1071. Rebuild MK's mod.** The set `mk_mod` (the author's own options: two-pick Myrran, extended tiny islands, sea raids, river roads, no Spell of Return, half melee against fliers, combat forecast, colour-wheel relations, and what 1.6 has) was deprecated and removed with the presets on 17 December 2026. Build it again on the rules of the Warlord mod, once Warlord is the base (task 1066), as a mod of its own. *Needs:* 1066.

**1073. Terrain rework: the table into the class, and nodes as features.** Two parts, to be decided together (owner, 18 December 2026: not now, the change goes deep).

*Fold `table.rs` into `TerrainClass`.* `f4x-def/src/table.rs` now serves the terrains only (the features are a `Registry` since 1065). Every one of the 11 shipped terrains has a class of its own, so the class already names the row and the table is a lookup from class to the numbers a mod can patch (food, move cost, production, planes). The idea: a tile stores the class (or a stable class number), `terrain.ron` becomes a patchable record keyed by class, and `Terrains`, `TerrainId`, `Table`, the 1-based numbers and the "0 is none" rule go. Costs: modded variants of a class (several terrains of one class, which the `TerrainClass` doc allows) stop being possible; the content rule that every thing has a number written in the data needs the class as that identifier; the map, the save format and the fixtures change (about 100 uses of `TerrainId`, 180 matches on the class). `disable` has no use on terrains (no version drops one), so it does not need this.

*Magic nodes as features, not terrains.* A node square is a terrain of its own today (`SorceryNode`, `NatureNode`, `ChaosNode` classes, with their own food and production, and a feature of the same realm on top). Life and Death nodes would be two more classes. Cleaner: the square keeps its ordinary terrain and the node is only the feature (`kind: Node`, `realm`), with the food, production and move-cost figures on the feature or in a rule. The three node classes then leave the enum. Check what reads them: map generation (`of_node_realm`, `stands_on`), the economy, the node-melding spells, the movement cost and the AI's niches, and the original's `tt_*Node` terrain types that these classes copy (`docs/divergences.md`).
