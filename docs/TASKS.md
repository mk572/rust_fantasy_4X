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
| 911 | High | Core / AI | `PlayerView` answers only what its player knows: paths over the squares it has explored, the positions of units it sees, the events it is told (`notice`) |
| 920 | Medium | AI | AI tests, classes 3 and 4 finished: the situations made on purpose, the deep run's slowest turns, finite scores through one shared ranking helper, older saves (`docs/f4x-ai-test-design.md`) |
| 921 | Medium | AI / Battle | AI tests, class 5: the battle AI over `f4x-battle`'s matrix, every command accepted, `battle_problems` empty, every battle ends, the budget kept (`c5_battle.rs`) |
| 922 | Medium | AI | AI tests, class 6: `plan_problems` (an independent checker of the plans) with a negative test per rule, run after every turn of the played games; units adrift bounded (`c6_plans.rs`) |
| 923 | Medium | AI | AI tests, class 7: every lever read, every spell, building and unit given a kind or named, the value functions' properties, numbers by alias (`c7_coupling.rs`) |
| 925 | Low | AI | AI tests, class 9: the five whole-game capabilities moved from `behaviour.rs` to `c9_capability.rs`, still ignored, listed in `docs/testing.md` |
| 926 | Medium | AI | AI tests, class 11: the decision tests reviewed against the design's rules; those a class replaces removed, with a table of successors |
| 927 | Low | AI | AI tests: a mutation pass on the guards (`lib.rs`, `plan_clock.rs`, `roles.rs`, `dispatch.rs`, `battle/order.rs`, `battle/cast.rs`), survivors in the guards as findings |
| 929 | Low | AI | A turn sends about 25 bookkeeping commands whatever the player holds, many changing nothing (`ReleaseMany` of no unit, `TidyMusters` several times): found by the AI tests' class 3 |
| 936 | Medium | AI / Core | Settling across planes: a settler walks through a tower to a site on the other plane, so that Myrror (or Arcanus) is settled from the other side too; found by task 931 |
| 940 | Medium | Battle / Core | The battle holds each side's spell list, prices, unit casts and mana, lists, checks and pays its casts itself *Needs:* 938, 939 |
| 944 | Medium | Battle / Core | Raise Dead and Animate Dead inside the battle: the unit is rebuilt from the facts the battle kept, the world takes the change at the outcome *Needs:* 940 |
| 945 | Medium | Battle / Core | Chaos Channels (and Call Chaos' channel) decided inside the battle, the mutation written to the world at the outcome *Needs:* 940 |
| 946 | Medium | Battle / Core | Dispel inside the battle: the overland enchantments of a unit are in the facts, the ones dispelled are removed at the outcome *Needs:* 940 |
| 941 | Medium | Master / Core / Client | The battle moves from `World` into `Game`: a battle sub-phase of the turn, `Controller::fight`, saved with the game, recorded command by command *Needs:* 938, 939, 940, 944, 945, 946 |
| 942 | Medium | AI / Master | The AI's turn resumes after an attack: it sends the attack, the master fights the battle, and `play` goes on in the same turn *Needs:* 941 |
| 943 | Medium | AI / Battle | The battle AI behind a side: one brain per player on a `BattleView`, no `World`, no global scripted AI, no gateway exception; monsters keep the scripted brain until 829 *Needs:* 941, 942 |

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

**911. A view that knows only what its player knows.** Split out of task 906, 5 December 2026. The AI now reads
only `PlayerView` (task 906), but some of the view's answers still reach past what the player knows: the paths
(`path`, `way`, `reachable`, `reaches_any`, `can_reach`) are searched over the whole map, unexplored squares
too; `unit_position` answers for any unit, seen or not; and the AI's `notice` is handed every event of a step, not
only those its player is told. Each is narrowed to what the player knows (a path over explored squares, a
position only of a unit in sight, the events of the player's own log), tested in core by a metamorphic test that
changes only hidden things (`docs/f4x-core-test-design.md`, class 10), and measured by `soak-versus`, since it
changes how the AI plays.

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
Best after 938 and 943: the battle AI then takes a `BattleView`, and the matrix cases drive it directly in `f4x-battle`, with no world built through core.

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

**929. Bookkeeping commands every turn.** Found by the AI tests' class 3 (`c3_robust.rs`), 5 December 2026: a turn
sends about 25 commands whatever the player holds, many of them changing nothing (`ReleaseMany` of no unit,
`TidyMusters` several times). Each costs a refusal check, a record entry and a settle of the world. Send each only
when it has something to do, keep the ceiling of class 3 at twice what is measured after, and refresh the pins.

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

**940. Spells in the battle.** Asked for by the user, 6 December 2026. *Needs:* 938 and 939. The facts hold each
side's spell list with the real price (the retort discounts of `World::casting_cost`), its unit casts (heroes,
items, creatures: today `legal_unit_casts`), whether a demon can be summoned, the upkeep, and the extras a cast
reads from the world (`CastWorld`, `AimWorld`: the kind of each unit's overland unit, the summoning circles, the
Evil Omens, `confirmed`). The battle lists the legal casts, checks them (`check_cast`) and pays them
itself, mana included; core takes the mana back only at the outcome (`BattleOutcome::mana`). `sync_battle_mana`,
`battle_spells`, `legal_battle_casts`, `legal_unit_casts`, `can_summon_demon` and the casts' queries of the world go
away (the callers, the AI, the client and the console, ask the battle). The four casts that change the overland
world in the middle of a fight (Raise Dead, Animate Dead, Chaos Channels, Dispel on the overland enchantments) stay
in core, called from the battle's cast, until tasks 944 to 946 take them in. The pins stay. Tests: the legal casts
and prices of a battle against what the world gave before, and a cast paid from the battle's own mana.

**944. Raise Dead and Animate Dead in the battle.** Asked for by the user, 6 December 2026 (the effects on the
overland world are deferred to the outcome, not done in the middle of the fight). *Needs:* 940. The battle keeps the
`UnitFacts` it was built from; Raise Dead rebuilds the unit from them with no wounds, no enchantments and half its
figures, Animate Dead as an undead unit at full strength, on a free square of its side, as `raise_dead` and
`animate_dead` do now. The outcome says which units were raised and which animated; `apply_battle_outcome` strips
their wounds and spells and makes them undead then, not at the cast. This moves the play where a raised unit is
read overland during the fight (the pins show where). Tests: the units after each cast against what core made
before, and the outcome's write-back.

**945. Chaos Channels in the battle.** Asked for by the user, 6 December 2026. *Needs:* 940. The mutation (armor,
wings or breath, drawn from the battle's own dice among those that suit the unit: `mutations_for`) is decided and
applied to the battle unit by the battle; the rules numbers (`config.abilities.mutation`) are in the content the
battle holds, and whether a unit may be mutated (`check_mutate`: kind, undead, already mutated) is in its facts. The
outcome names the mutation of each unit and `apply_battle_outcome` gives the overland unit the same one. Call
Chaos' channel is the same code. The draw comes from the battle's dice, not the game's: the pins move.

**946. Dispel in the battle.** Asked for by the user, 6 December 2026. *Needs:* 940. A unit's facts hold the lasting
spells on its overland unit (the spell and the wizard who cast it); the battle works out the strength of a dispel
(`dispel_power`) and the difficulty of each spell (`dispel_difficulty`, with the retorts of its caster in the
wizard sheet) itself, takes the spells off the battle unit and names them in the outcome, and
`apply_battle_outcome` removes them from the overland unit. Dispel's dice come from the battle's, so the pins move.

**941. The battle in the game.** Asked for by the user, 6 December 2026. *Needs:* 938, 939, 940, 944, 945 and 946. `Game` (in
`f4x-master`) builds the battle (`World::battle_facts`, `Battle::from_facts`), holds it, and writes its outcome back
(`World::apply_battle_outcome`); `World` keeps no battle (`battle`, `battle_command`, `in_battle`, the brains and
`set_battle_ai` leave it). The battle is a sub-phase of the turn, like the held attacks: the master asks the
controller of the side to play for its command (`Controller::fight`, a human's client answers `Waiting`), applies
it and goes on until the battle is over. The open battle is saved with the game (`battle/save.rs` moves; the save
format changes, and the task says whether older saves load). Each battle command is recorded as an entry of its
own, so the special record of an auto-resolved battle's orders goes. `Command::Battle` is applied by the game.
The client and the console read the battle through the master's API (about 100 places). The pins stay.

**942. The AI's turn resumes after an attack.** Asked for by the user, 6 December 2026. *Needs:* 941. The AI sends
an attack and gives control back; the master fights the battle; the master calls `play` again in the same turn
(no other player moves between). A turn that returns at an attack and goes on after it must give the same play as
one that does not stop: first read `play_kept` and the five places that start a fight (`engage` from `attack.rs`,
`military.rs` and `monster.rs`, `assault.rs`) to see what a job keeps in local variables across an attack; a job
either goes on from where it stopped or is run again from the current world with the same result. Then the
attack commands (`AutoResolve`, `BeginBattle`, `EnterSite`) are held until the battle is done. The seat's kept view
is rebuilt after each stop. Test: a turn with an attack, run both ways, gives the same commands in the same order;
the drift pins show whether anything moved.

**943. The battle AI behind a side.** Asked for by the user, 6 December 2026 (what task 907 was). *Needs:* 941
and 942. `f4x-battle` gives `BattleView`, the battle as one side may see it, with its caster's facts, spell list and
budget. The battle AI (`f4x-ai/src/battle/cast.rs`, `order.rs`) takes a `BattleView` and no `World`; the lint
allowance of `battle/mod.rs` goes. Each AI player has its own brain (`Controller::fight` of `AiController`);
`MonsterController` gets the scripted brain until 829 moves the monsters onto the standard AI, and loses it then.
`set_battle_ai`, the brains in the world, `gateway::battle_sender`, the exception of `gateway::send` and the
`next_battle_command` use in `assault.rs` are removed: a seat sends battle commands only as its own player. The AI no
longer reads the enemy wizard's mana (Mana Leak, Counter Magic): that moves the play, so measure with `soak-versus`
and refresh the pins. Update `docs/f4x-ai-test-design.md` (the boundary section, the lint allowances).
