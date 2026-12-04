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
| 877 | Medium | AI | The cast ladder goes: every spell competes on one score, and what the AI wants done now multiplies the value of the spells that do it *Needs:* 879 |
| 878 | Low | AI | Research by value: a spell's value to the wizard as it stands for each point of research *Needs:* 877 |
| 879 | Medium | AI | Every overland spell and how the AI values it, in a table like the battle spells' (`docs/battle-spell-ai.md`); the spells no preview shows get a value of their own |
| 880 | Medium | AI / Rules | A player's strength on two axes, tallied by the core: military (the army and ten turns of its cities' output) and turns to Mastery; the diplomacy reads them |
| 881 | Medium | Client | The Astrologer comes back as a subscreen of History: every wizard's military and turns to Mastery *Needs:* 880 |
| 882 | Medium | AI | Retune the diplomacy levers (fear, prey, declaration, leader margins) to the two measures, by AI battle *Needs:* 880 |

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

**877. The cast ladder becomes one score with the needs as multipliers.** Step 3 of the plan of 875. The kinds of
spells are tried in a fixed order (`ai_strategy.ron` `ladder`), so a city buff never competes with a summon on what
it brings. Once every spell carries a value (876, 879), every spell competes on one score, value over lifetime
mana, and the ladder goes. What the AI wants done now does not become a tier of its own but a multiplier on the
value of the spells that do it (the user, 4 December 2026), read by the need code that is there today
(`wizardry.rs`: the targets of `aim_for` and the conditions of the cast loop): a spirit for a node being cleared
(`meld::spirit_wanted`), walkers waiting on a shore for a ship (`cross_target`), a hurt stack (Cure) or a
stranded one (Recall), an enemy stack by a city (the storms, Stasis, the defending spells; `calm_defence` is the
first of these), a curse on an own city (Disenchant), a rival casting a dear spell (Spell Blast), an army too thin
for the war plan (the summons). A spell whose need is not there keeps its plain value, or none when it does
nothing without its target. Each multiplier is a lever of `ai_strategy.ron`. The objective's boost
(`Traits::cast_boost`) becomes a multiplier the same way, on the kinds it likes. The limits that are not a
ranking (the mana room, the upkeep share, saving up for a summon, the army cap) stay as they are. Check the change
with an AI battle (`scripts/ai_battle.py`), not only the drift pins. *Needs:* 879 (a spell worth nothing on the
score is never cast).

**878. Research by value.** Step 4 of the plan of 875. Research picks by the turns a spell takes, times flat
weights for a sort the wizard has or has not (`research_score`). Pick by the spell's value as of now (876) for
each point of research, so that a spell the wizard can use well comes first. *Needs:* 877.

**879. Every overland spell and its value.** Asked for by the user, 4 December 2026, after task 876: some spells
need an evaluation of their own, and not all have been checked. As task 600 did for the battle spells
(`docs/battle-spell-ai.md`), list every spell with an Overland context: its kind for the AI (`wizardry::kind`),
how `spellhelper::rate` values it, and whether that value says what the spell does. Then give a value of its own
to each spell that no preview shows, or that a preview shows only in part, in the same measure (spearmen over
lifetime mana): Nature's Eye, Aura of Majesty, Wind Mastery, Just Cause (fame), Nature Awareness, Detect Magic,
Awareness, Eternal Night, Zombie Mastery, Doom Mastery, Suppress Magic, Time Stop, Meteor Storm, the city
strikes (Earthquake, Call the Void), Chaos Rift, Evil Presence, the gates, Spell Ward, and the defending spells,
which are a share of the garrison and should be a share of what the city is worth (`city_value.rs`, task 873). Done already: Altar of Battle, as
a buff on every fighter the main military city makes (4 December 2026). A test keeps the table true, as
`every_battle_spell_has_a_value_or_waits_for_what_it_needs` does. *Needs:* nothing.

**880. A player's strength on two axes.** Decided with the user, 4 December 2026 (`docs/ai-diplomacy-b.md`,
"Strength"). The diplomacy weighs a player by one number, `Power::score`: the army and 50 turns of city output at
`output_weight` 0.2, a guess that answers neither "who wins a war" nor "who is winning the game". There are two ways
to win, so two measures, and the AI chooses which it heeds:
- **Military** (conquest): the army now (`army_strength`) and what its cities make in `war_turns` (10, a game
  setting in `rules.ron`, the human sees the figure) at `gold_per_rating` resources a spearman, with no discount.
- **Turns to Mastery** (the Spell of Mastery): the research left on it (`Sheet::research_cost`: 60,000 less half of
  every spell gained) at the wizard's research a turn, then its casting cost at its casting skill and power;
  capped when nothing moves it.

Both are worked out by the core in the round's tally (`world/tally.rs`), all-seeing (`design.md` section 8). The
AI: fear, prey, the peace gap, two fronts, `too_strong_pct`, the call of an ally, the busy army and the demands
of a far stronger asker read military; dominance is one ratio of military with the least number of cities
(`dominant_cities` goes); the leader is ahead on either measure (`leader_margin` on military, a new
`mastery_margin` on the turns to Mastery; the caster of the Spell of Mastery stays the leader); the opinion's
drip for a much stronger army stays on the army, as in the original. The diplomacy stops reading
`city_value::output_worth` and `output_weight` (whether the spell values keep them is a question of its own).
Tests on shipped content, mutation-checked. *Needs:* nothing.

**881. The Astrologer as a subscreen of History.** Asked for by the user, 4 December 2026. The original's
Astrologer (F5, `Status_Screen`) was replaced by the Diplomat (task 489). It comes back as a subscreen: a button
on the History screen (`advisor_screen.rs`) switches to it, and it shows what the AI weighs a wizard by (880):
every wizard's military, with its army and its cities' share, and its turns to Mastery. The original's three
scores (`wizard/astrology.rs`: power, army by upkeep, research by place in the realm) are not shown there; record
that in `docs/divergences.md`. Update `docs/screen_list.md` (the F5 row) and `docs/diplomacy.md` (which says the
Diplomat replaces the Astrologer). Every text a key in `crates/f4x-lang/content/text/en/`. *Needs:* 880.

**882. The diplomacy levers on the two measures.** After 880 the fear, prey value, `declare`, `leader_margin`
and `mastery_margin` were set for the old score. Run an AI battle (`scripts/ai_battle.py`, after a hand fork of
the reference AI) and retune them so that wars, peace and coalitions happen at sane rates. *Needs:* 880.
