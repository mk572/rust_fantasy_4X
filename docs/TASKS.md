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
| 873 | Medium | AI | Rework the city part of a wizard's power in statecraft: a city weighs what it is (size, production), not a flat `city_power` |
| 875 | Medium | Core | Preview of a city with one more lasting spell: its economy as it would be with a city or global enchantment, for the AI to weigh |
| 876 | Medium | AI | City, global and curse spells rated by what they change, in spearmen, over their lifetime mana *Needs:* 875 |
| 877 | Medium | AI | The cast ladder becomes tiers: the spells that carry a value compete on one score, the ladder keeps only the spells that answer a need *Needs:* 876 |
| 878 | Low | AI | Research by value: a spell's value to the wizard as it stands for each point of research *Needs:* 877 |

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

**873. A city's weight in a wizard's power.** Asked for by the user, 4 December 2026. The AI's diplomacy weighs a
wizard by `Power::score` (`f4x-ai/src/statecraft.rs`): its army (`army_strength`, in whole spearmen) plus
`city_power` (8 spearmen, `ai_strategy.ron`) for each city it knows. Every city counts the same, a hamlet as much as
a capital: the size of a city and what it produces count for nothing. The score decides who leads the game
(`leader_margin`, the coalitions), the fear of a neighbour and the prey it is (`diplo_b_stance.rs`, `diplo_b.rs`),
the wish for peace and the calls to war (`war_call.rs`). `city_power` was a number picked by hand (task 510,
100 gold of units; converted to spearmen at the median price of a spearman's worth). Plan how a city should weigh
(its size and production as the observer can see them, what it adds to the army it can build, or the garrison the
AI wants there times its average soldier) and make the score follow it, still reading only what a human could see
(`design.md` section 8). Needs planning before any code.

**875. Preview of a city with one more lasting spell.** Step 1 of the plan of 4 December 2026 (the overland AI
rates spells as the battle AI does: one value in spearmen, scored against the mana, `battle/cast.rs`). The battle
AI judges a cast with the game's own previews (`preview_spell_damage`, the save odds) and the overland AI a unit
buff with `unit_power_with_spell`; a city or global enchantment has none. Add to core the economy of a city as it
would be with a given city enchantment on it, or with a given global enchantment kept by its owner
(`Economy` reads its spells in one place that the preview adds the spell to), and expose it in `PlayerView`. Tests:
a spell that adds a yield (Gaia's Blessing: food and production) shows it in the preview and not in the city; a
curse (Famine) shows its loss; a spell already on the city changes nothing.

**876. City, global and curse spells rated by what they change.** Step 2 of the plan of 875. `spellhelper::rate`
gives the spells that do not add to the army their cost over their upkeep, which says nothing of what they do.
Rate them as the army spells: a value in spearmen over `lifetime_mana`. A city buff: the change of the city's
yields (food, production, gold, power, research; resources one to one) over the horizon of 874, in spearmen by
`gold_per_rating`, at the city it does most for (the aim follows the value, not a fixed order). A city's defence
(walls, Heavenly Light, Cloud of Shadow, Spell Ward): a share of the worth of its garrison, as the battle AI rates
its battlefield spells. A global enchantment: the sum of its city changes, and for the spells on every unit
(Crusade, Holy Arms, Charm of Life) a share of the worth of the army. A curse: the same change to the enemy's
city, times a lever for what harm to an enemy is worth against a gain of our own. Every share is a lever of
`ai_strategy.ron`. Tests: two cities of different sizes give one spell two values; a spell with nothing to
change is worth nothing. *Needs:* 875.

**877. The cast ladder becomes tiers.** Step 3 of the plan of 875. The kinds of spells are tried in a fixed order
(`ai_strategy.ron` `ladder`), so a city buff never competes with a summon on what it brings. Once every spell that
adds to the army, a city or the wizard carries a value (876), those kinds compete on one score, value over
lifetime mana; the ladder keeps only the spells that answer a need as it comes (a cure, a recall, Stasis, Spell
Blast, a crossing, Plane Shift, a disenchant, exploring), as the battle AI's tiers do. The objective's boost
(`Traits::cast_boost`) multiplies the value of the kinds it likes instead of moving their step. Check the change
with an AI battle (`scripts/ai_battle.py`), not only the drift pins. *Needs:* 876.

**878. Research by value.** Step 4 of the plan of 875. Research picks by the turns a spell takes, times flat
weights for a sort the wizard has or has not (`research_score`). Pick by the spell's value as of now (876) for
each point of research, so that a spell the wizard can use well comes first. *Needs:* 877.
