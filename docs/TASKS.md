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
| 877 | Medium | AI | The cast ladder goes: every spell competes on one score, and what the AI wants done now multiplies the value of the spells that do it *Needs:* 884 to 896 |
| 878 | Low | AI | Research by value: a spell's value to the wizard as it stands for each point of research *Needs:* 877 |
| 882 | Medium | AI | Retune the diplomacy levers (fear, prey, declaration, leader margins) to the two measures, by AI battle *Needs:* 877 (the spell work first, so it does not move the result) |
| 883 | Medium | AI | Altar of Battle is worth 100 to 900 spearmen, more than a Sky Drake: check and fix `trained_worth` |
| 884 | Medium | AI | The output measure of the spells: `resources_per_rating` and `output_time_value` in place of `output_weight` |
| 885 | Medium | AI | The defending city spells (and Nature's Eye) worth a share of the city and its garrison, a share per spell *Needs:* 884 |
| 886 | Medium | Core | A preview of the losses a strike is expected to cause (units, wounds, buildings, citizens, land) |
| 887 | Medium | AI | The strikes valued by their expected losses, the caster's own counted against them *Needs:* 884, 886 |
| 888 | Medium | Core | Previews of a city's economy with one square changed and with the fortress moved |
| 889 | Medium | AI | The terrain spells and Move Fortress valued by the change of output; Enchant Road and Earth Lore by levers *Needs:* 884, 888 |
| 890 | Medium | AI | The spells on every unit: rivals' gains counted, negative shares, ships and fliers, Doom Mastery, Zombie Mastery *Needs:* 883 |
| 891 | Medium | AI | Values for Detect Magic, Awareness, Nature Awareness, Aura of Majesty, Subversion, Planar Seal, Summoning Circle |
| 892 | Medium | AI | The magic contests valued: what Disjunction, Spell Binding, Disenchant and Spell Blast end; the counter spells by the rivals' books |
| 893 | Medium | AI | Drain Power, Cruel Unminding, Nature's Cures, Stasis, Spell Lock, Chaos Channels, Dark Rituals and Resurrection valued *Needs:* 884 |
| 894 | Medium | AI | Word of Recall, Plane Shift, Earth Gate and Astral Gate join the logic that casts the crossing spells |
| 895 | Medium | AI | Time Stop as a rule: cast when it can be kept three turns, unless going for the Spell of Mastery |
| 896 | Medium | AI | One appraisal of the spells a turn, kept for the turn: value and best target of each spell, read by ranking and aim |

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

**882. The diplomacy levers on the two measures.** After 880 the fear, prey value, `declare`, `leader_margin`
and `mastery_margin` were set for the old score. Run an AI battle (`scripts/ai_battle.py`, after a hand fork of
the reference AI) and retune them so that wars, peace and coalitions happen at sane rates. *Needs:* 880.

**883. Altar of Battle's worth.** Found with `f4x-tools spell-values` on 4 December 2026: Altar of Battle is worth 100 to 900 spearmen at turns 50 to 150, more than a Sky Drake (354). Check how `spellhelper::trained_worth` counts the fighters a city trains over the horizon and what each gains, and fix it; a test that its worth stays below that of the strongest summon of the same mana would only be a guess, so test the count of fighters against the city's production. Doom Mastery (890) is valued the same way.

**884. The output measure of the spells.** Decided with the user, 4 December 2026 (`docs/overland-spell-ai.md`, "The measure"). X resources a turn are worth X × `upkeep_turns` × `output_time_value` ÷ `resources_per_rating` spearmen: two levers in `ai_strategy.ron` `spell_value`, `resources_per_rating: 50` (written, the median over the rated normal units of cost and 50 turns of upkeep per rating, not read from the unit table) and `output_time_value: 0.5`. `city_value::per_output` reads them; `output_weight` goes. The diplomacy (`war_turns`, `gold_per_rating`) is not touched.

**885. The defending city spells.** `docs/overland-spell-ai.md`, "The measure". A defending spell is worth its own share × (the city's worth + its garrison's worth), × `calm_defence` with no enemy near: a table of shares in `spell_value`, 0.25 each until measured, with a test that every spell `spell::city::defends_in_battle` names has a row. Nature's Eye is one of them, counted only at war and with an enemy near. *Needs:* 884.

**886. A preview of a strike's losses.** `docs/overland-spell-ai.md`, "Strikes". Core gives, for a strike spell and target (a lasting one: for one turn), the expected losses by the numbers the spell uses: each unit's chance to die and its expected damage (the battle's odds for a damage spell), each building's chance to fall, the citizens and the land lost, per player. Ice Storm, Fire Storm, Black Wind, Earthquake, Call the Void, Chaos Rift, Great Unsummoning, Death Wish, Meteor Storm, Great Wasting, Armageddon. Tests: the preview of each against the mean of many casts on the same world.

**887. The strikes valued.** `docs/overland-spell-ai.md`, "Strikes". The AI prices the preview of 886: a unit killed its worth, wounds the share of hit points lost × its worth × `wound_share` (0.25), a building its cost ÷ `resources_per_rating`, citizens and land as output; the caster's own losses in full against the spell, a wizard at war at `harm_weight`, others not at all; a lasting strike one turn's loss × `upkeep_turns` × `output_time_value`; at its best target (the stack near a city becomes a need of 877). *Needs:* 884, 886.

**888. Previews of a changed square and a moved fortress.** `docs/overland-spell-ai.md`, "The land" and "Moving". Core gives a city's economy as it would be with one square of its land changed (Change Terrain, Transmute, Raise Volcano, Corruption, Warp Node), and every city's economy of a wizard with its fortress in another city (the capital race sets the racial unrest), as `economy::Supposed` does for a city enchantment (task 875). Tests: each preview equals the city once the spell is cast.

**889. The land spells and Move Fortress valued.** `docs/overland-spell-ai.md`. The change of output of the cities (ours in full, an enemy's at `harm_weight`) by the output measure, from the previews of 888; the target finders pick by that value. Enchant Road: a lever value for each road square it enchants on its route; Earth Lore: a lever value times the unexplored squares it shows. *Needs:* 884, 888.

**890. The spells on every unit.** `docs/overland-spell-ai.md`, "Spells on every unit". The `army_spells` table takes every such spell, with negative shares (Eternal Night) and a group of ships and fliers (Wind Mastery); a spell that changes every wizard's units counts the gains of a wizard at war against it at `harm_weight` (Chaos Surge, Eternal Night, Wind Mastery). Doom Mastery as Altar of Battle, each fighter worth the mean gain of a mutation. Zombie Mastery: nothing at peace, at war `zombies_at_war` (a lever) × a zombie's worth over the horizon. *Needs:* 883.

**891. The spells of sight and standing.** `docs/overland-spell-ai.md`. Lever values: Detect Magic once Spell Blast is known; Awareness and Nature Awareness until cast once (the AI remembers it); Aura of Majesty times a factor of the wizard's personality (a table); Subversion for each wizard that has met the victim (at war); Planar Seal at war; Summoning Circle when the fortress logic picks a better city.

**892. The magic contests.** `docs/overland-spell-ai.md`, "Magic contests". Disjunction, Disjunction True and Disenchant are worth the value of what they end, priced by the rules of the other families from our side, times the chance of success (core's dispel odds); Spell Binding that and the spell's worth to us once held; Spell Blast the full cost of the spell the rival casts at `harm_weight` (seen with Detect Magic); Suppress Magic, Life Force, Tranquility, Evil Omens and Nature's Wrath a lever value times the share of the books in their realms held by the rivals at war, less the caster's own where it is struck too.

**893. Curses on a wizard, the unit spells, Dark Rituals, Resurrection.** `docs/overland-spell-ai.md`. Drain Power: the mana expected ÷ `resources_per_rating`; Cruel Unminding: the skill expected, as a flow by the output measure (both at `harm_weight`, at war); Nature's Cures: the hit points healed as a share of the stack × `wound_share`; Stasis: the enemy units held × a lever share at `harm_weight`; Spell Lock: a share of the enchantments it guards, at war; Chaos Channels: a unit buff (mean mutation); Dark Rituals: a city buff by the preview; Resurrection: as Summon Hero, the worth of the hero. *Needs:* 884.

**894. One logic to move units by magic.** `docs/overland-spell-ai.md`, "Moving". Word of Recall, Plane Shift, Earth Gate and Astral Gate join the logic that casts Water Walking, Wind Walking and Floating Island for walkers that cannot get where they go (`cross_target`): it chooses among the spells that would do it and values them alike.

**895. Time Stop as a rule.** `docs/overland-spell-ai.md`, "Magic contests". Outside the score: a wizard casts Time Stop when its mana and income pay the cast and keep it `time_stop_turns` (3, a lever) turns, unless it is going for the Spell of Mastery itself (researching or casting it).

**896. One appraisal of the spells a turn.** Asked for by the user, 4 December 2026 (`docs/overland-spell-ai.md`, "One appraisal a turn"). The AI works out the value and the best target of each spell it can cast once a turn, in one call, and keeps it for the turn; the ranking, the aim and the need multipliers (877) read it, nothing works a value out twice (today `rate` finds the best city or unit and the aim finds it again). A test keeps the table of `docs/overland-spell-ai.md` true: every overland spell has a value, or is one of the rules outside the score.
