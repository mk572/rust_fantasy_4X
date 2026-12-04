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
| 866 | Medium | Tests | The test suite of `f4x-battle`, rebuilt from `docs/f4x-battle-test-design.md` |
| 867 | Medium | Client | Save during a battle: the player can save from the battle screen, and a game saved in a battle goes on exactly from there |
| 868 | High | AI / Rules | A unit's worth from the measured ratings alone: the stat formula of `battle::power` goes everywhere |
| 869 | Low | AI / Rules | Ratings for the ships (trireme, galley, warship, floating island), measured at sea *Needs:* more work on sea battles |
| 870 | Medium | AI / Rules | A measured table of what each unit buff is worth (`duel spells`), read by `unit_power_with_spell` *Needs:* 868 |
| 871 | Medium | AI | The battle AI weighs units by their rating and the health they have left, not by `battle::strength` *Needs:* 868 |
| 872 | Medium | AI | Worth in spearmen everywhere: `power_scale` goes and every threshold compared with a worth is rewritten *Needs:* 868, 871 |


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

**866. The test suite of `f4x-battle`.** Asked for by the user, 4 December 2026. Build the suite that
`docs/f4x-battle-test-design.md` describes, in its order of work: the test helpers (stub world, the two
drivers, the checker `battle_problems` with its negative tests), then the classes 1 to 13, the old tests
mapped to their successors and removed, and a mutation pass. The findings go into the design document.

**867. Save during a battle.** Asked for by the user, 4 December 2026. A save made during a battle must bring
the battle back as it stood: where each unit is, its health, the shots and mana it has spent, the wizards' skill
and mana spent, whether they cast this turn, the enchantments and fields in force, the walls, the vortices, the
dice. The engine already writes all of it (`Snapshot.battle`, `f4x-core/src/battle/save.rs`: the whole `Battle`
and the units, items and lair it refers to, checked against the world on load), and the client reopens the
battle screen after loading such a save (`view.rs`, `load`). What is missing:
- the player cannot save during a battle: quick save is read in `overworld_input` only, and the battle screen
  has no save of its own (found by reading the code, 4 December 2026; check the menu too);
- no test saves a game in a battle and plays on: in `f4x-master` (`tests/it/persist.rs`), a battle saved at
  several points (after moves, attacks, a cast, a field spell, an end of turn), loaded, and both games played on
  with the same commands give the same events and the same game. The battle alone (without the world) is class 6
  of task 866.

**868. A unit's worth from the measured ratings alone.** Asked for by the user, 4 December 2026: the stat formula
(`f4x-battle/src/power.rs`: `unit_power`, `kernel`, `ABILITY_BONUS`, `def_formula`) ignores how special
abilities interact and goes from the code everywhere, completely; the measured ratings (`unit_ratings.ron`, task
655, in High Men spearmen) are the measure. What the formula does today and what takes its place:
- a unit with no rating row fell back to the formula: the ships (trireme, galley, warship, floating island) are
  worth nothing as fighters until task 869 rates them; settlers stay worth nothing;
- items, lasting spells and curses moved a unit's rating by the formula's ratio (`UnitView::compute_power`): a
  temporary multiplier in `unit_ratings.ron` takes its place, first assumptions to be stated with the change (for
  example each item +15 percent, each own lasting spell +10 percent, each curse -10 percent); task 724 measures
  the items, task 870 the spells;
- `unit_power_with_spell` uses the same temporary multiplier until task 870 (Heroism keeps the rating of the
  higher level);
- `def_power` (lairs, the city builder, raids, assaults, summons) reads the rating;
- the ladder tool (`f4x-tools/src/ladder.rs`) drops its formula columns; `power_scale` stays as it is (task 872).
`battle::strength` is task 871. *Done* (4 December 2026): all of the above; the placeholders are 0.15, 0.10 and
0.10; a spell that only grants abilities the unit has adds nothing (Regeneration on a troll); the pinned digests
and fixtures moved only by the content fingerprint. *Left:* measure the change with an AI comparison
(`scripts/ai_battle.py`, `docs/testing.md` "Soaks and AI comparisons") against a reference forked by hand from the
commit before it (`python3 scripts/fork_ai.py --from REF --replace`; the reference is marked stale).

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

**871. The battle AI weighs units by their rating.** Asked for by the user, 4 December 2026. The battle AI's worth
of a unit (`f4x-ai/src/battle/order.rs` `worth`) and of a summon (`battle/cast.rs`) is `battle::strength`, the
bare stat formula on the health left. Use the unit's rating at its level (with the temporary multiplier of task
868) times the share of its hit points it has left; a summon is its rating. `battle::strength` goes. The shares of
`ai_battle.ron` that weigh a worth against mana (`worth_floor` and the like) were tuned to the formula's scale:
compare with `scripts/ai_battle.py` and the duel harness and retune. *Needs:* 868.
*Done* (4 December 2026): `Battle::unit_worth(&BattleUnit)` is the rating of the unit's battle level times
`UnitRatings::carried_factor` (items, now on the sheet as `Sheet::items`; its own side's lasting spells overland
and in the battle; the other side's curses) times its health; the AI's `worth` and the summon value read it;
`battle::strength` is gone. The shares of `ai_battle.ron` are all ratios of worths, or a worth over mana where
only the order of the casts counts, so the change of scale alone moves nothing. One test's premise moved with
the measure (draconian spearmen are worth more than High Men swordsmen by the ratings). *Left:* the AI
comparison, together with task 868's.

**872. Worth in spearmen everywhere.** Asked for by the user, 4 December 2026. `power_scale` (105, the median of the
old formula) multiplies the ratings so that the AI's thresholds, tuned to the formula, still hold
(`Rules::combat_power`). Drop it: every number compared with a worth (`ai_strategy.ron`, the constants of
`f4x-ai`, core's `army_strength` and the lair's apparent strength, the forecast) is rewritten in spearmen, so the
behaviour stays the same; then `combat_power` goes and `combat_rating` is the measure. Check with an AI comparison
that nothing moved beyond rounding. *Needs:* 868, 871.
