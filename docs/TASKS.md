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
| 869 | Low | AI / Rules | Ratings for the ships (trireme, galley, warship, floating island), measured at sea *Needs:* more work on sea battles |
| 870 | Medium | AI / Rules | A measured table of what each unit buff is worth (`duel spells`), read by `unit_power_with_spell` *Needs:* 868 |
| 882 | Medium | AI | Retune the diplomacy levers (fear, prey, declaration, leader margins) to the two measures, by AI battle *Needs:* 877 (the spell work first, so it does not move the result) |
| 899 | Medium | AI / Rules | An estimate of the combat rating from a unit's stats and abilities, for the units of a mod that the ladder has not measured |
| 900 | Medium | AI / Rules | Support abilities measured in group fights (Leadership, Prayermaster, Holy Bonus, Resistance to All, Healing, Summon Demon), the ratings and the estimate refitted |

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

**899. An estimate of the combat rating.** Asked for by the user, 4 December 2026. A unit with no row in
`unit_ratings.ron` (a mod's) is worth nothing to the AI. `Rules::combat_rating` falls back to an estimate made
from the unit's stats at its level and its abilities (`unit_estimate.ron`, fitted to the measured ratings by
`f4x-tools duel ladder --estimate FILE`): log rating over attack (figures, hit odds, shots, the figures' worth
over the unit's life), hit points, defence, resistance and moves with their squares and products; the hero
abilities and the bearer's own share of the side bonuses as stats; abilities by the parts of their definition,
the figure-killing ones as one group by their kill chance, a column for the rest; doom gaze and invisibility set
by hand. A row counts only for the unit with its id; ships stay unrated (869). The garrison choice computes a
unit's cost instead of reading `unit_efficiency.ron`. Prototype: half the units within x1.15 of their rating, 90%
within x1.5 (`docs/combat-rating.md`, "The estimate").

**900. Support abilities in group fights.** Asked for by the user, 4 December 2026. The ladder fights one unit
against one, so what a unit gives the others of its side does not show: Leadership, Prayermaster, Holy Bonus
and Resistance to All beyond the bearer, Healing, Summon Demon (the user thinks the chosen and the healer are
rated too low for it). Measure each with `duel teams`: the same group with and without the bearer's bonus, then
correct the ratings and refit the estimate (899).
