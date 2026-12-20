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
| 1035 | Medium | Mod | Warlord: the heroes |
| 1036 | Low | Mod / Legal | Warlord: check the rights to the Civizard map tiles, then decide whether to copy them |
| 1039 | Medium | Rules / Mod | Warlord item powers: Colossal Power, Sacred, Vampiric |
| 1040 | Medium | Rules / Mod | Warlord item powers: Egoism, Dark Force, Amplifier, Recharge, Stealth, Healing Aura, Binder |
| 1041 | Medium | Battle / Mod | Warlord item powers that act on the whole battle: Chaos Conduit, Plague Lord, Eye of Storm |
| 1046 | Low | Mod / Research | Warlord: find out whether the six item powers without an item type can be crafted |
| 1048 | Low | Mod / Art | Warlord: find the missing building pictures |
| 1052 | Low | Client | The text of a world event can spill out of its box |
| 1071 | Low | Mod / Rules | Rebuild MK's mod (the options its author wants) on the rules of the Warlord mod, as a version or a small mod *Needs:* 1066 |
| 1073 | Low | Map / Def | Terrain rework: fold `table.rs` into the `TerrainClass` enum, and make magic nodes terrain features (room for Life and Death nodes) |
| 1087 | Medium | Mod / Rules | Caster of Magic: the treaty thresholds (pact from 0, alliance from 40) and what an offer's answer counts |
| 1088 | Low | Mod / AI | Caster of Magic: a good or bad deed no longer counts double, and the late-game scaling of what AIs feel for each other |
| 1089 | Low | Mod / AI | Caster of Magic: breaking a treaty and declaring war (the penalties, the war timer) |
| 1090 | Low | Mod / AI | Caster of Magic: the Spell of Mastery's coalition against its caster |
| 1091 | Low | Mod / Rules | Caster of Magic: spell trading and tribute (the patience cost, ties, the +7, tribute scaled by turn) |
| 1093 | Low | Mod / AI | Caster of Magic: the starting feeling from shared books and alignment (needs the program checked first) |
| 1118 | Medium | Client / Battle | Show the human player a preview of an attack (hit chance, expected damage), from `Battle::attack_preview` |
| 1133 | Medium | Rules / Mod | Warlord: the growth a race has by the terrain of its city square and area (`EcoGrowth.CAS`), and Dwarf farmers |
| 1135 | Medium | Rules / Mod | Warlord: the random events Raising Island and Monster Outbreak (`MASTER.CAS` `EvRaisingIsland` 19, `EvMonsterOutbreak` 20) |
| 1136 | Medium | Mod / Research | Community patch: the lair routines of `MAGIC.EXE`, the monsters' and raiders' extra rules, the neutral cities' size by level |
| 1137 | Low | Mod / Research | Community patch: its five land sizes and five magic strengths |
| 1138 | Low | Audio / Mod | Wire the Windows version's music (`CustomSound`, `Music/NNN.wav`) for the added global enchantments |
| 1139 | Medium | Rules / Mod | Warlord hero grants that have no spell or ability in the game (Divine Protection, Insulation, Spirit Link, Frenzy, Revenant, Exorcise, Righteous Ward's race changes) |
| 1140 | Low | Rules / Mod | Warlord: the Wanderer, the puppet hero of the Channeler wizard |
| 1141 | Medium | Battle / Mod | Warlord: to-hit as a percent per point (units' Hit 30 to 70), the ranged distance penalty and the 16th defence die |
| 1142 | Medium | Rules / Mod | Warlord: the spells its hero templates name that the game lacks (4 of 11 left: Hierophany, Liability, Hurricane, Temporal Twist; parts of Fiery Fury and Animate Ammo) |
| 1143 | Low | Core / Speed | Revisit the old stash of the guarded-lair set for path search (7 December 2026) |
| 1144 | Medium | Battle / Rules | Warlord: Berserk (280): +15% to hit, +1 move, -1 armor, for Troll Medicinemen and War Chief *Needs:* 1141 (to-hit as a percent) |
| 1145 | Medium | Battle / Rules | Warlord: Bloodlust (237): double melee against regular units and heroes, no healing or casting, for the Warmaster and Ogre Lords |
| 1146 | Medium | Battle / Rules | Warlord: Discipline (271): +1 Defense and more by the unit's level, for the Centurion |
| 1147 | Medium | Battle / Rules | Warlord: Elixir of Vitality (275): Endurance for the battle with 4 more hit points shared by the figures, for the Elixir Alchemists |
| 1148 | Medium | Battle / Rules | Warlord: Lucky Star (341): every friendly unit gets +1 attack, armor and resistance while the enchantment stands |
| 1149 | Medium | Battle / Rules | Warlord: Rust (88): a curse that strips magical weapons and permanent enchantments, for the Alchemists |
| 1150 | Medium | Battle / Rules | Warlord: Hierophany (239): a curse that halves Defense and strips immunities, for the Arch Angel |
| 1151 | Medium | Battle / Rules | Warlord: Liability (230): a Jinx on one regular unit weakens every regular unit of its army, for the Hexers |
| 1152 | Medium | Battle / Rules | Warlord: Blaze of Glory (253): a unit trades its armor and ranged attack for melee, for the Rabblerousers |
| 1153 | Medium | Battle / Rules | Warlord: Sea Serpent (293): a summoned serpent on a water tile, or a tile the portal floods *Needs:* 1160 (the unit and the spell row) |
| 1154 | Medium | Battle / Rules | Warlord: Submerge and Torpedo Missile of the Midget Submarine (a unit that is submerged in a sea battle is immune to fire, missiles and weapons; its torpedo needs it) |
| 1155 | Low | Battle / Rules | Warlord: Gigantic Submerger (Great Wyrm, Gaia Lords, Sea Serpent cannot fly or gain Flying; a Flying gain becomes a thrown attack of strength 1) |
| 1158 | Medium | Rules / Mod | Warlord: the Arcane units: Clockwork Tinmen (363) and Aerial Support Drones (364) with their spells 337 and 380, and the mercenary-only Nomad Monks (233) |
| 1159 | Medium | Rules / Mod | Warlord: the Nature summons: Sacred Ancient (270), Thunderbird (279), Lesser and Great Gaia Lord (260, 261) with their spells 245, 263, 309 and 310 |
| 1160 | Medium | Rules / Mod | Warlord: the Sorcery summons: Kraken (271), Cloud Elephant (328), Sea Serpent (331), Lesser and Great Aether Lord (262, 263) with their spells 250, 291, 293, 307 and 308 |
| 1161 | Medium | Rules / Mod | Warlord: the Chaos summons: Fire Drake (329), Lesser and Great Chaos Lord (258, 259) with their spells 290, 311 and 312 |
| 1162 | Medium | Rules / Mod | Warlord: the Life summons: Phoenix (200), Valkyries (269), Simurgh (327), Seraph (286) with their spells 232, 243, 292 and 305 |
| 1163 | Medium | Rules / Mod | Warlord: the Death summons: Vampire Lord (199), Arch Liches (330), Arch Demon Lord (282) with their spells 231, 298 and 306 |
| 1164 | Low | Rules / Mod | Warlord: Archmage's Tutition, the Archmage's reform: +1 spell charge and +15 caster mana for the units the fortress trains |
| 1165 | Medium | Rules / Mod | Warlord: the four technologies that cut what units cost or widen the mines: Standardization, Advanced Mining, Explosive Mining, Strategic Logistics (`ProdCost.CAS`, `EcoProd.CAS`) |
| 1166 | Low | Rules / Mod | Warlord: the Pleasantville scoring option (`ProdCost.CAS`): no cut of the settlers' cost for each city owned |
| 1171 | Low | Rules / Mod | Warlord: a generic unit takes the race of the city that builds it (`SetStat SRace`), not only the racial changes |
| 1172 | Low | Rules / Mod | Warlord: the Goblin cut of a generic unit's attack, ranged attack and hit points as the script rounds it (an integer fifth and half taken off) |
| 1174 | Medium | Battle / Mod | Warlord: the random curses Witches' Convent and Altar of the Moon put on the attackers of the city (`EnterCombat.CAS`, "NOTCURSEDBYWITCH", "NOTCURSEDBYMOON") *Needs:* 1149, 1150 |
| 1175 | Low | Battle / Mod | Warlord: a defender of a walled city with no spell charge gets a charge of Disrupt to tear down its own wall (`EnterCombat.CAS` "NOTMANTHEWALL") |
| 1176 | Medium | Rules / Mod | Warlord: Regeneration with a strength (hit points a turn, not a full heal), and the Tree of Life giving Regeneration 0 to the defenders of its city |
| 1177 | Low | Client / Mod | Look at the city ground of Hillfort, Fortification and Baray in a battle (the cliff's rocks, the moat and flooded city drawn over the ground, `battle_ground.rs`) and tune the pictures; task 1173 laid them without a view of the screen |
| 1179 | Medium | Rules / Mod | Warlord: the Procurator (the game's Omniscient): 25% less "Indirect Control" and "Banished" city penalty, three times the Administrative Skill bonus, and Town Portal (exclusive to it) |
| 1180 | Medium | Rules / Mod | Warlord: the Benefactor's visits by the calendar (a hero for hire every January, an item merchant every July, mercenaries every April and October from 1502) and the spell Bountiful Festivity |
| 1182 | Medium | Battle / Mod | Warlord: the rest of the Tactician: the sneak attack (defenders lose their first action), First Strike for teleporting units, Negate First Strike for the non-corporeal, double terrain bonus with First Strike and its negation, the bonus in strategic combat, and Tactical Drill, Tactical Recall and Strategic Recall |
| 1183 | Medium | Rules / Mod | Warlord: the Runemaster's spell Rune Formation Array (a global enchantment that stores a share of the power others spend) |
| 1184 | Medium | Rules / Mod | Warlord: the Channeler's half range penalty while banished, the spell Marionette and the reform Marionette Ascension |
| 1185 | Medium | Rules / Mod | Warlord: the Charismatic's offers that are far more likely accepted, and the spells Rally, Denouncement and Persuasive Whisperer |
| 1186 | Medium | Rules / Mod | Warlord: the Artificer's Create Artifact as the first Rare spell to research, and the spells Clockwork Tinmen and Rebuild |
| 1187 | Medium | Rules / Mod | Warlord: units of the Warlord may exceed their level limit by one, and the spells Wall of Stone and Mark of Conqueror |
| 1188 | Low | Rules / Mod | Warlord: the Astrologer's spell Dishearten Prophesy |
| 1189 | Medium | Rules / Mod | Warlord: the exclusive spells of the Alchemist, Sage Master, Conjurer and Cult Leader: Philosopher's Stone, Arcane Conference, Conjuring Pact, Spirit Link, Gospel of Evangelism, Divine Judgement (and the starting spell Summoning Circle for the Conjurer) |
| 1192 | Medium | Rules / Mod / AI | Warlord: the rerolls and book changes of `AICustomWizard.CAS` for computer wizards (no Warlord on mono Death, no Cult Leader on mono Sorcery, no Conjurer on mono Life, a Specialist for 9 or more books of one realm, a Procurator for three realms or more) |
| 1193 | Medium | Rules / Mod | Warlord: Merit of Bureaucracy and Radio ease the penalty by distance |
| 1194 | Medium | Rules / Mod | Warlord: the siege penalty on a city's gold, food, production and power |
| 1197 | Low | Rules / Mod | Warlord: the Channeler's reform Marionette Ascension *Needs:* 1140 (the Wanderer, the Marionette) |
| 1201 | Low | Client / Mod | Warlord: how reforms are shown (help text, battle info lines, city breakdown lines) |
| 1202 | Medium | Rules / Mod | Warlord: the curses the Enchanter casts in a battle stay on their units, and Stasis cast on the map is permanent (Domain of Enchanter) |
| 1203 | Medium | Rules / Mod | Warlord: units trained get unit enchantments from their city's buildings and the wizard's global spells (Resist Elements, Bless, Holy Armor, Discipline), permanent with Tattoo Magic |
| 1204 | Medium | Rules / Mod | Warlord: the dispel resistance of a spell by what its caster keeps (`DResist.CAS`: Ruler of Heaven, Darkest Hour, Spell Lock, Necropolis, and less for a global enchantment while the wizards keep many) |
| 1205 | Low | Rules / Mod | Warlord: the spells Fiery Fury and Tactical Drill, which Tattoo Magic also makes permanent |
| 1206 | Low | Rules / Mod | Warlord: does the Guardian's bonus at home match the manual (+10% to hit, +10% to defend, +1 resistance) |
| 1209 | Medium | Rules / Mod | Warlord: the technology Crop Rotation (spell 369) |
| 1210 | Medium | Rules / Mod | Warlord: the technology Fertilizer (spell 370) |
| 1211 | Medium | Rules / Mod | Warlord: the technology Concrete Construction (spell 371) |
| 1212 | Medium | Rules / Mod | Warlord: the technology Industrialization (spell 374) |
| 1213 | Medium | Rules / Mod | Warlord: the technology Printing Press (spell 375) |
| 1214 | Medium | Rules / Mod | Warlord: the technology Xenopsychology (spell 377) |
| 1215 | Medium | Rules / Mod | Warlord: the technology Scientific Process (spell 378) |
| 1216 | Medium | Rules / Mod | Warlord: the technology Air Support Doctrine (spell 380) |
| 1217 | Medium | Rules / Mod | Warlord: the technology Sanitation Reform (spell 381) |
| 1218 | Medium | Rules / Mod | Warlord: the technology Hospital & Surgery (spell 382) |
| 1219 | Medium | Rules / Mod | Warlord: the technology Upgrade & Retrain (spell 384) |
| 1220 | Medium | Rules / Mod | Warlord: the technology Heat Power Engine (spell 385) |
| 1221 | Medium | Rules / Mod | Warlord: the technology Ballistics Training (spell 387) |
| 1222 | Medium | Rules / Mod | Warlord: the technology Military Drilling (spell 389) |
| 1223 | Medium | Rules / Mod | Warlord: the technology Rocketry (spell 390) |
| 1224 | Medium | Rules / Mod | Warlord: the technology Armorclad (spell 391) |
| 1225 | Low | Rules / Mod | Warlord: the technology Magical Physics (spell 392) |
| 1226 | Low | Rules / Mod | Warlord: the technology Techno-Geomancy (spell 393) |
| 1227 | Low | Rules / Mod | Warlord: the technology Magitek Science (spell 394) |
| 1228 | Low | Rules / Mod | Warlord: the technology Magitek Engineering (spell 395) |
| 1229 | Low | Rules / Mod | Warlord: the technology Xenoveterinary (spell 396) |
| 1230 | Low | Rules / Mod | Warlord: the technology Temporal Engineering (spell 397) |
| 1231 | Low | Rules / Mod | Warlord: the technology Energy Beam Weapons (spell 398) |
| 1232 | Low | Rules / Mod | Warlord: the technology Psycho Converter (spell 399) |
| 1233 | Low | Rules / Mod | Warlord: the technology Pneuma Reactor (spell 400) |
| 1234 | Medium | AI / Mod | Warlord: the computer's Outlander (research that avoids spells with a cost until its first book, the technologies' priority, training by the weapon technologies) |
| 1235 | Low | Client / Setup | Warlord: the Custom screen shows the Outlander rows only for a content that has an Outlander (`WizardRules::outlander`) |
| 1236 | Low | Setup | Warlord: which computer wizards are Outlanders by the script's odds (Among Us) |
| 1238 | Medium | Rules / Mod | Warlord: build the 70 placeholder spells that no task has (the Windows Caster of Magic's own spells, the events' and the Mastery-like global spells) |
| 1240 | Medium | Rules / Mod | Warlord: the premade items (`ITEMS.INI`, 250): the 32 placeholders, and the numbers, powers and values of the rest |
| 1241 | Medium | Rules / Mod | Warlord: the Goblin Mycelium (the nine buildings, 1066 to 1074; the Mercenary Camp is done) |
| 1245 | Medium | Rules / Mod | Warlord: the extra Myrran adamantium only when the human wizard is not a Myrran (`Newgame.pas`, `MyrranAdamantium*` of `ore.ini`) |
| 1247 | Medium | Rules / Mod | Warlord: the placeholder units: the casting pools, the Wanderer, the AI numbers and the sound; then switch them on with their spells |
| 1248 | Low | Mod / Art | Warlord: hunt down the pictures that are missing (Vampire Lord, the Refugees of five races, the Phoenix's five facings and its map picture) |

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

**1035. Warlord: the heroes.** The mod has Caster of Magic's heroes for now, and the seven Warlord renames as units 343 to 349 (`docs/warlord.md`). Stats, level gains and the 12 new heroes; abilities as far as task 1027's tasks have them. Plan: [`warlord.md`](warlord.md). *Needs:* 1033, 1045.

**1036. Warlord: the Civizard map tiles.** The mod's `tiles/` (1,761 pictures of 20x18) come from the Civizard tileset. The user checks who holds the rights first; the copy script of task 1026 leaves them out until then. Plan: [`warlord.md`](warlord.md). *Needs:* 1026.

**1039. Warlord item powers: Colossal Power, Sacred, Vampiric.** `UnitCalcPre.CAS` (powers 80, 82, 83). Colossal Strength raises the melee and the non-magic ranged attack by 40%; Sacred doubles the base attack and hit points and makes the carrier of the Life realm; Vampiric is life steal -5 with Create Undead. Plan: [`warlord.md`](warlord.md).

**1040. Warlord item powers: Egoism, Dark Force, Amplifier, Recharge, Stealth, Healing Aura, Binder.** `itempow.ini` 69 to 73, 79, 81 and the scripts; Invisibility also gives Stealth (`UnitCalc.CAS`). Egoism, Dark Force and Amplifier are program rules: where the scripts and `HELP.TXT` do not say, ask. Plan: [`warlord.md`](warlord.md).

**1041. Warlord item powers that act on the whole battle: Chaos Conduit, Plague Lord, Eye of Storm.** `UnitCalcPre.CAS` (powers 84 to 86): the battle starts with enchantments or a curse in place. Needs the combat spells they name. Plan: [`warlord.md`](warlord.md).

**1046. Warlord: the six item powers without an item type.** +5 and +6 Defense, +5 and +6 Resistance, Life Steal and Lionheart have every item type set to 0 in `itempow.ini`, so the mod treats them as `found_only`. That is certain only for Life Steal (the file says "disable"); the manual once priced Lionheart for crafting. Check in Caster of Magic for Windows with Warlord loaded whether Create Artifact offers Lionheart, or +5 Defense on a shield; also whether found items carry them (row chances of `itempow.ini`). Then correct `mods/warlord/content/item_powers.ron`. Plan: [`warlord.md`](warlord.md).

**1048. Warlord: find the missing building pictures.** Monument and Linking Towers (they borrow the Amplifying Tower's) and Fortification (none; Warlord's `Building41` is a wall strip) have no picture in the mod's folder or the DOS Caster of Magic DLC. They are possibly only in Caster of Magic for Windows (its own graphics data, buildings 35, 36 and 41): look there, and add them to `scripts/warlord_mod_art.py`. Magic Market and Amplifying Tower, taken from the DLC now, may have redrawn pictures there too. Plan: [`warlord.md`](warlord.md).

**1052. The text of a world event can spill out of its box.** Seen with the Conjunction of Chaos: its five lines run below the box (`f4x-client --seed 3 --turns 43 --shot FILE` with the Warlord mod).

**1071. Rebuild MK's mod.** The set `mk_mod` (the author's own options: two-pick Myrran, extended tiny islands, sea raids, river roads, no Spell of Return, half melee against fliers, combat forecast, colour-wheel relations, and what 1.6 has) was deprecated and removed with the presets on 17 December 2026. Build it again on the rules of the Warlord mod, once Warlord is the base (task 1066), as a mod of its own. *Needs:* 1066.

**1073. Terrain rework: the table into the class, and nodes as features.** Two parts, to be decided together (owner, 18 December 2026: not now, the change goes deep).

*Fold `table.rs` into `TerrainClass`.* `f4x-def/src/table.rs` now serves the terrains only (the features are a `Registry` since 1065). Every one of the 11 shipped terrains has a class of its own, so the class already names the row and the table is a lookup from class to the numbers a mod can patch (food, move cost, production, planes). The idea: a tile stores the class (or a stable class number), `terrain.ron` becomes a patchable record keyed by class, and `Terrains`, `TerrainId`, `Table`, the 1-based numbers and the "0 is none" rule go. Costs: modded variants of a class (several terrains of one class, which the `TerrainClass` doc allows) stop being possible; the content rule that every thing has a number written in the data needs the class as that identifier; the map, the save format and the fixtures change (about 100 uses of `TerrainId`, 180 matches on the class). `disable` has no use on terrains (no version drops one), so it does not need this.

*Magic nodes as features, not terrains.* A node square is a terrain of its own today (`SorceryNode`, `NatureNode`, `ChaosNode` classes, with their own food and production, and a feature of the same realm on top). Life and Death nodes would be two more classes. Cleaner: the square keeps its ordinary terrain and the node is only the feature (`kind: Node`, `realm`), with the food, production and move-cost figures on the feature or in a rule. The three node classes then leave the enum. Check what reads them: map generation (`of_node_realm`, `stands_on`), the economy, the node-melding spells, the movement cost and the AI's niches, and the original's `tt_*Node` terrain types that these classes copy (`docs/divergences.md`).

**1087. Caster of Magic: the treaty thresholds and what an offer's answer counts.** Found in task 1078, from `Diplomacy_Propose_Treaty` and `Diplomacy_Test`. A wizard's pact needs the other's feeling **0 or more** (Official Release: above 10), an alliance **40 or more** (above 50), and a third offer (probably breaking an alliance, not decoded) 0 or more (above 24). `rules.ron` `diplomacy.pact_relation` and `alliance_relation` read "above", so the values are -1 and 39; check first that our feeling scale (`Ai::feeling`) is the program's -100 to 100. The answer to an offer (`Diplomacy_Test`): the military modifier is `(the human's strength / the AI's strength) * 100 - 115`, half the treaty patience is counted for a treaty offer, +40 for a Charismatic proposer (the manual: pact `patience/2 + hidden + visible + personality + military - 190 + Random(30)`, alliance -240; under -75 refused, to -50 a spell is demanded, to 0 gold, from 0 accepted). Our AI answers by its own score (`docs/ai-diplomacy-b.md`, no dice): decide how much of this belongs in it (the Charismatic bonus and the thresholds do) and what stays the original's.

**1088. Caster of Magic: no double effect, and the late-game scaling.** Found in task 1078, from `Change_Relations`. The Official Release doubles a good deed to someone who dislikes the doer (and caps it at +10) and a bad deed to someone who likes them, and divides a deed by `feeling / 25 + 1` when it points the same way as the feeling; **the program drops all of it** (the manual says so too). It also drops the Lawful doubling and the Maniacal 3/2 and 3/4 factors and the Charismatic doubling and halving, as far as the diff shows (check). After turn **150** (was 200), a deed between two computer wizards is scaled by the difficulty: a bad one by `(12 - level) / 10`, a good one by `(4 + 2 * level) / 10` (0 to 6; was: good doubled, bad divided by `level / 2 + 1`). Our `opinion.rs` `weighed` has the counterpart of the first (`a_good_deed_counts_for_more_when_it_is_needed_and_a_bad_one_when_it_is_not`): make its strengths levers and give Caster none. The late-game scaling needs a lever of its own (a turn and two formulas by level).

**1089. Caster of Magic: breaking a treaty and declaring war.** Found in task 1078, from `Break_Treaties`, `Break_Treaties_` and `Declare_War`. Declaring war sets the war timer `Random(1) + 0` (Official Release `Random(10) + 15`: no minimum war length), marks hostility 2 (was 1) for both, and clears a new byte of the pair. Breaking a pact or alliance now **lowers** the breaker's hidden relation by 10 or 20 (the Official Release's sign was a bug, `docs/diplomacy.md` section 10) and no longer takes 5 more. A human who breaks a treaty through the talk loses `Random(20) + 50` of the feeling (was `Random(6) + 6`), from no higher than -50. Compare with what `diplomacy/` and `opinion.rs` do for an oath broken (`an_oath_broken_is_held_against_the_breaker...`) and decide which of these are rules (a minimum war length is) and which are the original's scoring.

**1090. Caster of Magic: the Spell of Mastery's coalition.** Found in task 1078, from `Change_Relations` (action type 8, a human attacker): the program lets the other wizards, if the deed is large enough (`-value / 2 >= 11`) and they are in the right state, take a new hostility (6, the manual's Jihad) towards the caster and raises the feeling between those wizards by 9, so they act together against the caster; the manual says the Spell of Mastery triggers Jihad and the AI then builds stacks to attack the fortress. We have `MASTERY_ENEMY` and the leader rules (`docs/ai-diplomacy-b.md`): check whether they give the same (all the other wizards turn on the caster, with their whole army), and do not copy the hostility byte.

**1091. Caster of Magic: spell trading and tribute.** Found in task 1078, from `Diplomacy_Exchange_Spell` and `Diplomacy_Offer_Tribute`. A spell trade tires the AI by `Random(40) + 10` (was `Random(50) + 20`); a trade counts +7 (was +5) and is accepted at an equal research value (was: a higher one only); a trade is no longer refused for a spell the receiver already has (the program drops two calls); the gold asked as tribute scales with the turn: `max(100, (100 + 25 * (8 * turn / reserve - 1)) * 8 * turn / 100)`-like (not fully decoded: read `Diplomacy_Offer_Tribute` again before building), where the Official Release capped the reserve at 32000. Compare with `ProposalKind` handling of gifts and trades in the AI (`diplo_b_talk.rs`) before deciding what is a rule.

**1093. Caster of Magic: the starting feeling from shared books and alignment.** The manual (not yet checked in the program) says a new game starts each pair at +2 for each shared book (every realm) less `3 * (|alignment difference| - 4)`, with alignment `(Nature + Life) - (Chaos + Death)`; the best is +35 and the worst -66. Our `start_feeling` (`opinion.rs`) has the original's way and a colour-wheel way (`color_wheel_relations`). First find the program's start routine (`INITGAME`-side, overlay 49/50 or `Init_Overland`) and check the manual's formula against it; then give `opinion` levers for it (a book weight, an alignment weight, a free zone of 4) and set them in Caster of Magic.

**1118. A preview of an attack in the client.** The battle AI reads what an attack is expected to do from `Battle::attack_preview` (`crates/f4x-battle/src/preview.rs`: the hits the dice make and the hit points the defence blocks, with the invisibility misses, armour piercing and immunities counted). The human player should see the same numbers before attacking: on pointing at an enemy, show the chance of a die to hit and to be blocked and the expected damage (and whether the blow can kill), for melee and for a ranged attack. The client calls the battle crate and works nothing out itself: if the preview lacks something the screen needs (a per-die hit chance, a distance penalty for the ranged attack, the figures a kill would take), add it to `attack_preview`, so the AI gets it too. Text is keys in `crates/f4x-client/content/text/en/*.ron` (`docs/text.md`). Note that `attack_preview` does not yet count the ranged distance penalty (task 1117, item 5).

**1133. Warlord: growth by terrain.** `EcoGrowth.CAS` (lines 296 to 620): the growth of a city depends on its race and on the terrain of its own square and of its area (Klackon, Dwarf, Xuanyuan, Goblin and the others have their own tables), and Dwarf farmers. Read the script, find what the game's growth rule (`city/growth.rs`) already holds, and put the rest in data per race and terrain. Plan: [`warlord.md`](warlord.md).

**1135. Warlord: the random events Raising Island and Monster Outbreak.** Task 1055 checked the mod's event table: Warlord names two events the game has not (`MASTER.CAS` `EvRaisingIsland` = 19, `EvMonsterOutbreak` = 20; no script reads them, the engine draws them, and the manual does not describe them). Find out from the game's files or play what they do, add them as event kinds, and list them in `events.table` of the mod. Plan: [`warlord.md`](warlord.md).

**1136. Community patch: the lair routines and the extra rules of monsters and raiders.** Task 1083 gave the mod its levels; the figures it could not read stay the base's by name (`lair_guard_percent`, `lair_treasure_percent`, `stronger_guard_percent`, `neutral_city_size_bonus`, `monster_start_turn` of the levels). Read what the program does: the lair routines of `MAGIC.EXE` overlay 51 (rewritten: guard budget and hoard by level, the monster cost table of `M001`, the treasure budget fixes `M780`, `M781`), the neutral cities' size by level (`IW005`, `W522`, `City_Growth_Rate`), and in `WIZARDS.EXE` overlay 164 what `Make_Monsters` and `Make_Raiders` add: raiders cut by the turn over 80 until turn 80 and halved on Myrror until turn 200, the flag that adds two to the party and sets the clock to 12, monsters from turn 40 under a condition not yet understood. Set what the engine has a field for in the mod, file the rest. *Needs:* 1083.

**1137. Community patch: land sizes and magic strengths.** The program offers five land sizes (Tiny, Small, Fair, Large, Huge) and five magic strengths (0.5x, 1.0x, 1.5x, 2.0x, 2.5x) where the original has three each (the base holds the patch 1.40's fourth land size). Read the landmass loop and the node tables of `MAGIC.EXE` as was done for Caster of Magic (task 1079) and give the mod `land_sizes`, `new_game` and the magic levels with their words. *Needs:* 1083.

**1138. Music scenes of the added global enchantments.** The Caster of Magic spells that are global enchantments (Tree of Knowledge, AEther Binding, Doomsday, Fairy Ring, Seismic Mastery, Power Link, Divine Order, Enlightenment and others) have no `global_music` entry, so their scene plays the generic New_Spell piece. Warlord's `spells.ini` gives each a `CustomSound` (a `Music/NNN.wav` of the Windows version, e.g. 104, 110, 78, 81). Convert the wanted files to ogg under a mod or `assets-local/audio`, add `global_music` rows by path (task 1116 made that possible), and say in `docs/sound.md` where each comes from. Copyright: check that the wavs may be shipped, else the player extracts them. The mod's own pieces (`Music/124.wav` to `128.wav`) are task 1026; `Caster.exe` shows that the program's numbers are not those of our `MUSIC.LBX` (its piece for Holy Arms is 71, ours 38; match by the spell, not by the number, `Uispell.CastOverlandSpell` is the table).

**1139. Warlord hero grants with no spell or ability in the game.** Warlord's hero abilities hand out wards and boons at levels (`grants_by_level` in `abilities.ron`, task 1045) that the game has no spell or ability for: Divine Protection, Insulation, Spirit Link, Frenzy, Revenant, Exorcise, Chaos Channels and the race changes of Righteous Ward level 10 (Fiery Fury is also in task 1142). For each, read what Warlord's `HELP.TXT` and `spells.ini` say it does, say whether the game has an equal (a spell, an ability, a unit effect) or needs a new effect, and add it as content with its rule in `f4x-def`; then give the grant at its level. Plan: [`warlord.md`](warlord.md).

**1140. Warlord: the Wanderer.** `UNITS.INI` 362 and `herodata.ini` 48: the puppet hero of the Channeler wizard (a hero the wizard has in place of its own person). Find what `HELP.TXT`, `wizards` and the scripts say it is and does, decide how a puppet hero works here (does it count as the wizard, is it lost with the fortress, can it be hired or killed), and add it. Plan: [`warlord.md`](warlord.md).

**1141. Warlord: to-hit as a percent per point.** Warlord's own roll is a percent per point (`HELP.TXT` "CHANCE TO-HIT"; its units carry Hit 30 to 70): the combat die is a d100 with a plus of ten sides and its bonuses are exact, but the unit tables' `ToHit` is still whole pluses ((Hit - 30) / 10), so a Hit of 35, 45 or 66 is rounded. Also the ranged distance penalty (10% from 4 tiles, 3% a tile after) and the 16th-defence-die rule are not Warlord's yet. Give a unit a finer to-hit in content and keep the other versions' whole pluses. The racial gifts of generic units (task 1156) give Barbarians and High Elves +1 `ToHit` for the script's +10: scale them with the rest. Plan: [`warlord.md`](warlord.md).

**1142. Warlord: the spells its hero templates name that the game lacks.** Done: Lightning Rage (501, a spell of units alone: `SpellDef::of_units`, no wizard researches it; Warp Lightning at strength 12), Venom (644: poison immunity, Poison Touch, +1 poison), Planewalking (665: Teleport and Planar Travel), Fiery Fury (486: +3 melee, +2 ranged, magical weapons, not with Flame Blade), Shadow Strike (655: the `shadow_strike` unit effect, a thrown attack of 1 + a third of the melee, overland and in a battle), Discipline (671, units alone: `Condition::LevelAtLeast`, read by `SpellDef::level_modifiers` where stats are worked out, so a level gained in a battle counts) and Animate Ammo (481: the unit's ranged and thrown attacks set to 0); the heroes Yramrag (23), Everchosen (348), Dreamwalker (352), Swarm Queen (357) and the Crone (355) have their spells. Left, each with its rule in `f4x-def`, in the battle and on the map, its rows in `disable` of `spells.ron` taken out and the hero templates that name it (`heroes.ron`: Grand Inquisitor 354 Hierophany; Sea Lord 358 Liability and Hurricane; Planewalker 360 Temporal Twist; the Planewalker's Planewalking is on, so is its record once Temporal Twist is): Hierophany (a curse: resist at half the resistance, a third for the undead, or lose half the defense, every immunity, lightning resistance, Negate First Strike and the mobility abilities; neither Resist Magic nor Magic Immunity protects, no dispel in the battle), Liability (Jinx: the army of the target loses 1 on melee, ranged, armor and resistance; -1 save for each two fantastic creatures on the caster's side; none against death or illusion immunity), Hurricane and Temporal Twist (two new battlefield enchantments: no flying, -20% to hit at range, -30% for breath, half the movement of ships; no First Strike, Negate First Strike or Teleport for the enemy, -1 move, -2 for creatures, 0.5 at least), and of Fiery Fury the First Strike of a summoned creature and the change of a living unit into a Chaos creature, and of Animate Ammo the caster's magic that grows by one for each unit it is cast on (and the refusal of a target with no ranged attack). Plan: [`warlord.md`](warlord.md).

**1143. Revisit the old stash of the guarded-lair set for path search.** `git stash list` holds an unfinished speed-up from 7 December 2026 (on top of `747118de`, `f4x-core`: `feature/entity.rs`, `unit/kept.rs`, `unit/pathing/grid.rs`): `Economy::guarded_lair_squares()` builds the set of squares with an intact lair that monsters stand on once per computer wizard's turn (kept with the hostile squares, checked against a fresh build under `F4X_CHECK_UNITS=1`), and `stops_at` asks that set instead of `lair_at(p)` for each square it searches, and skips the ship lookup when there are no ships. Its state is unknown: not checked whether it was finished, builds against today's pathing code or changes what the AI does. Save the stash as a patch file first (`git stash show -p stash@{0}`), apply it to the current code by hand, then measure it by the speed-step bar (`scripts/perf_guard.py`, a step stays only if it is 1% faster with identical soak saves). Keep it with a commit if it passes, otherwise drop the stash and close the task with the numbers.

**1144. Warlord: Berserk.** Unit ability spell 280 (`HELP.TXT` "BERSERK"): a friendly unit gains +15% To-Hit and +1 combat Movement and suffers -1 Armor (Warlord drops Death's Berserk 178; it is not our overland Blood Lust either). Troll Medicinemen and War Chief cast it. A unit enchantment in the data (`Modify`) once to-hit can be a percent: *Needs:* 1141. Plan: [`warlord.md`](warlord.md).

**1145. Warlord: Bloodlust.** Unit ability spell 237 (`HELP.TXT` "BLOODLUST", Death Uncommon, 21/63 mana as a wizard's spell; not our overland Blood Lust 251, which makes the unit undead): the target friendly unit deals double Melee against regular units and heroes, and when cast in a battle it cannot be healed or cast spells until the battle ends. The Warmaster and Ogre Lords cast it. Needs a rule for "double melee against" and for the two bans. Plan: [`warlord.md`](warlord.md).

**1146. Warlord: Discipline.** Unit ability spell 271 (`HELP.TXT` "DISCIPLINE"): a friendly regular unit gains +1 Defense; at least Regular/Myrmidon one more +1 Defense; at least Veteran/Captain +1 Melee and Physical Ranged Attack; at least Elite/Commander +1 Movement. A unit enchantment whose size follows the unit's level (a condition on the level in the data, or a rule of its own). The Centurion casts it. Plan: [`warlord.md`](warlord.md).

**1147. Warlord: Elixir of Vitality.** Unit ability spell 275 (`HELP.TXT` "ELIXIR OF VITALITY"): the target friendly unit gets the Endurance enchantment until the battle ends: +1 Movement and +4 hit points divided evenly between the figures, at least 1 for each figure. Life Ward can counter it. The Elixir Alchemists cast it. Needs the shared hit points (a figure-aware `MaxHp` rule). Plan: [`warlord.md`](warlord.md).

**1148. Warlord: Lucky Star.** Arcane Rare spell 341 (`HELP.TXT` "LUCKY STAR", 35 mana, the Astrologer's signature): the target unit becomes Lucky until the battle ends, and all friendly units in the battle get +1 Attack, Armor and Resistance while the enchantment is in play. A battle-wide enchantment tied to one unit (it ends when the enchantment is dispelled or the unit dies?: to read in `UnitCalc.CAS`). Plan: [`warlord.md`](warlord.md).

**1149. Warlord: Rust.** Chaos Common spell 88 in Warlord's numbering (`HELP.TXT` "RUST", 7 mana): the target enemy regular unit must resist at -3 or loses its magical weapons, their bonuses and its permanent enchantments for good, and must resist again at -5 or suffers -3 Melee and physical Ranged Attack; units lose Thrown Attack and Large Shield until the battle ends. The Alchemists cast it. Needs a permanent loss written back to the overland unit. Plan: [`warlord.md`](warlord.md).

**1150. Warlord: Hierophany.** Life Uncommon spell 239 (`HELP.TXT` "HIEROPHANY", 23 mana): the target enemy unit must resist at half its Resistance (a third if Undead) or loses half its Defense, all immunities, Lightning Resistance, Negate First Strike and its mobility perks. Resist Magic and Magic Immunity do not protect, a dispel in the battle does not lift it. The Arch Angel casts it. Plan: [`warlord.md`](warlord.md).

**1151. Warlord: Liability.** Death Common spell 230 (`HELP.TXT` "Liability", 13 mana): the target enemy regular unit must resist (-1 for each two fantastic creatures on the caster's side) or gains Jinx; every regular unit of that army loses 1 Melee and Ranged Attack, Armor and Resistance (not cumulative, cannot be dispelled). No effect on units with Death or Illusion Immunity. The Hexers cast it. Plan: [`warlord.md`](warlord.md).

**1152. Warlord: Blaze of Glory.** Chaos Common spell 253 (`HELP.TXT` "BLAZE OF GLORY", 20 mana): the friendly non-hero unit gains Armor Piercing, Melee equal to its Armor and Thrown attack equal to its Ranged attack, and loses First Strike, all base Armor, Ranged Attack and Ammo. The Rabblerousers cast it. Plan: [`warlord.md`](warlord.md).

**1153. Warlord: Sea Serpent.** Sorcery Rare spell 293 (`HELP.TXT` "SEA SERPENT", 75 mana, cast by the Sea Lord): summons a Sea Serpent on a battle tile; on land the portal turns the tile into water, and the serpent moves on water tiles only and cannot fly. *Needs:* 1160 (the unit and the spell row; this task is the water-tile rule of the cast). Plan: [`warlord.md`](warlord.md).

**1154. Warlord: Submerge and Torpedo Missile.** `UnitCalc.CAS` 1517 and `HELP.TXT` "UA SUBMERGE" and "UA TORPEDO MISSILE": the Midget Submarine (Warlord 361, ours 325) stays under the water in a battle if it can: in a battle on the sea it is submerged and gains Fire Immunity, Lightning Resistance, Missile Immunity and Weapon Immunity; on land it can submerge only if Non-Corporeal (or in Wraith Form, or under King of the Underworld), otherwise it is not submerged. Torpedo Missile (ranged type 14): the ranged attack works only while submerged, otherwise it becomes a thrown attack of the same strength with no ammunition. Needs the battle to know it is fought on the sea, and a torpedo kind of ranged attack. Plan: [`warlord.md`](warlord.md).

**1155. Warlord: Gigantic Submerger.** `DisAbil.CAS` 344 and `HELP.TXT` "UA GIGANTIC SUBMERGER": the creature is too big to lift off the ground or to gain Flying; if a spell gives it flight (Flight, Wind Walking...), it gets a thrown attack of strength 1 instead. Warlord's units 189 (Great Wyrm), 260 and 261 (Lesser and Great Gaia Lord) and 331 (Sea Serpent). Our Great Wyrm exists; the others wait for tasks 1159 and 1160. Plan: [`warlord.md`](warlord.md).

**1158. Warlord: the Arcane summons and the Nomad Monks.** Clockwork Tinmen (`UNITS.INI` 363, spell 337, Arcane, 120 mana, casts Lucky Star: task 1148), Aerial Support Drones (364, spell "Air Support Doctrine" 380, 80 mana; casts Big Red Button, spell 263 exists) and the mercenary-only Nomad Monks (233, ranged type 35, casts spell 125, Warlord's numbering). Units, spells (Arcane, the version mods switch them off), art, help, names and the `cast` rows. The Aerial Support Drones (364) have both a shot and a thrown attack in `UNITS.INI`: give them `Thrown` as task 1130 does for the other units. The Aerial Support Drones have `ToDefend=70` (`BlockPercent`, task 1131). Plan: [`warlord.md`](warlord.md).

**1159. Warlord: the Nature summons.** `UNITS.INI` 270, 279, 260 and 261 with the spells that call them (`spells.ini` 245, 263, 309, 310): stats, abilities (the Thunderbird carries Lord of Storm, ability 184, task 1051; the Gaia Lords are Gigantic Submergers, task 1155), the spells' costs and research costs, art (`scripts/warlord_mod_art.py`), help, names and the `cast` rows (Sacred Ancient 7, the Gaia Lords 33). In the base, the version mods switch them off, as for the heroes. The Lesser and Great Gaia Lord have `ToDefend=40` (`BlockPercent`, task 1131). Plan: [`warlord.md`](warlord.md).

**1160. Warlord: the Sorcery summons.** `UNITS.INI` 271, 328, 331, 262 and 263 with the spells that call them (`spells.ini` 250, 291, 293, 307, 308): stats, abilities (the Kraken carries Echo of the Deep and the Sea Serpent Mariner, abilities 182 and 183, task 1051; the Great Aether Lord Counter Immunity, 185; the Sea Serpent is a Gigantic Submerger, task 1155), costs, art, help, names and the `cast` rows (Cloud Elephant 48, Lesser Aether Lord 68, Great Aether Lord 35). Sea Serpent is also task 1153's spell. The Lesser and Great Aether Lord (262, 263) have both a shot and a thrown attack in `UNITS.INI`: give them `Thrown` as task 1130 does for the other units. Plan: [`warlord.md`](warlord.md).

**1161. Warlord: the Chaos summons.** `UNITS.INI` 329, 258 and 259 with the spells that call them (`spells.ini` 290, 311, 312): stats, abilities, costs, art, help, names and the `cast` rows (Fire Drake 96, Lesser Chaos Lord 109, Great Chaos Lord 117). The Lesser and Great Chaos Lord (258, 259) have both a shot and a thrown attack in `UNITS.INI`: give them `Thrown` as task 1130 does for the other units. Plan: [`warlord.md`](warlord.md).

**1162. Warlord: the Life summons.** `UNITS.INI` 200, 269, 327 and 286 with the spells that call them (`spells.ini` 232, 243, 292, 305): stats, abilities, costs, art, help, names and the `cast` rows (Phoenix 137, Valkyries and Seraph 148, Simurgh 125). The Seraph has `ToDefend=50` (`BlockPercent`, task 1131). Plan: [`warlord.md`](warlord.md).

**1163. Warlord: the Death summons.** `UNITS.INI` 199, 330 and 282 with the spells that call them (`spells.ini` 231, 298, 306): stats, abilities (the Vampire Lord has Bloodsucker, Create Undead, Life Steal -2 and `Custom13` 14, a humanoid summon), costs, art, help, names and the `cast` rows (Vampire Lord 175, Arch Liches 163, Arch Demon Lord 191). The Arch Demon Lord has `ToDefend=40` (`BlockPercent`, task 1131). Plan: [`warlord.md`](warlord.md).

**1164. Warlord: Archmage's Tutition.** `spells.ini` 333 "Archmage's Tutition" (Arcane Uncommon, a reform of the Archmage retort: `Disabled`, given by the script to a wizard with the retort, `EnterGame.CAS`; `HELP.TXT`): a unit with casting skill that is trained in the Archmage's fortress city, or already made when the reform comes at a turn's end (`OverlandEndTurn.CAS`), gets +15 caster mana, +1 spell charge and +2 ammo if its ranged attack is magical, once (`SCustomTutition`; the ability line "Archmage's Teaching"). The gift mechanism is done (`UnitGift`, task 1126: a `SpellDef::trained` with `Modify` of `CasterMana`, `Charges` and `Ammo`, but for the fortress city only and the units made before); the reform itself is a `SpellDef::reform` (task 1190, `retorts: [10]`). It does not need the Outlander wizard (I had it so before, wrongly); only the technology Upgrade & Retrain (task 1219) reads it too. Plan: [`warlord.md`](warlord.md).

**1165. Warlord: the spells that cut unit costs.** `ProdCost.CAS` reads technologies of the Outlander (task 1207) the game does not have yet (`SPELLSTATE(W, ST...)`): Standardization (units and buildings 10% cheaper, and 10% more gold from trade), Advanced Mining (the ore's cut counts once more), Explosive Mining (the Miner's Guild gives all of the ore's cut, not half) and Strategic Logistics (one ore of each kind owned in any city counts as in range of every city of the wizard, for the cut and for `EcoProd.CAS`' engines). Find their sections in `spells.ini` and `COSpell.CAS`, add them as spells, and make the unit's cut read them: `CityEconomy::unit_cut` (`city/economy.rs`) already adds the city's `UnitCostPercent` modifiers, so Standardization is a plain modifier of the wizard (Conscription, task 1207, did it with `Stat::UnitCostPercent` as a wizard stat read in `city_modifiers`); the two mining spells and the logistics need a rule in `f4x-def` first. They are reforms of the Outlander (`retorts: [300]`): Standardization has no technology before it, Advanced Mining comes after Explosive and Sanitation Reform (1217), Explosive after Fertilizer (1210) and Concrete Construction (1211), Strategic Logistics after Bureaucratic Reform (1193) and Advanced Mining. Done by task 1128: everything else of `ProdCost.CAS`. Plan: [`warlord.md`](warlord.md).

**1166. Warlord: the Pleasantville option.** `ProdCost.CAS` skips the settlers' cut of 5% for each city owned (`settler_cut_per_city_percent`, task 1128) when the scoring option `SPleasantville` is on. The game has no such scoring option: find what it does in the script's other files (`SCORINGOPTION`), add it to the scoring settings in `f4x-def` (with its Custom screen row and texts) and make `World::unit_cost_percent` read it. Plan: [`warlord.md`](warlord.md). The same option (`SCORINGOPTION(SPleasantville)`) skips the penalty by distance and the siege penalty in `EcoGold.CAS` and its sisters: make `Economy::remote_penalty` read it too.

**1171. Warlord: the race of a generic unit.** `CreateUnit.CAS` sets the race of a generic unit (a machine or a ship) to the race of the city that builds it. Task 1156 gives it that race's changes but the unit keeps no race of its own (`UnitDef::race` is none), so what depends on a unit's race (the racial unrest of a garrison, the race's own abilities that check it, `DisAbil.CAS` line 817 and 876) does not see it. Decide where a unit instance keeps its race and make the rules that read the race use it. Plan: [`warlord.md`](warlord.md).

**1172. Warlord: the Goblin cut of generic units, as the script rounds it.** The script takes `attack / 5` and `hit points / 2` (whole numbers) off a generic unit a Goblin city builds; our gift is a cut of 20 and 50 percent, rounded down, so an attack of 18 is 14 where the script has 15, and 15 hit points are 7 where it has 8. Give the gift the script's rounding (a new operation or a rounding rule for percents) and check the generic units. Plan: [`warlord.md`](warlord.md).

**1174. Warlord: the curses of Witches' Convent and Altar of the Moon.** In a battle at the city every attacker unit not immune to magic gets a random curse on its first turn, a chance of one in four with a Witches' Convent (Misfortune, Vertigo, Weakness, Warp Resist, Warp Defense, Warp Attack, by a die) and one in eight with an Altar of the Moon (Possession or Creature Binding, Soul Flay or Hierophany, Black Sleep, Mind Storm, Shatter, Stasis). Some of the curses are tasks of their own (1149, 1150) and some spells need checking. Decide the data shape (a list of curses a building lays on the attackers, with a chance each) and put it on the two buildings. Plan: [`warlord.md`](warlord.md).

**1175. Warlord: Disrupt for the defenders of a walled city.** `EnterCombat.CAS`: a defender of a city with walls that has no spell charge gets one charge of Disrupt (82) so it can tear down its own wall to run away. Give the defender units the charge in a battle at a city with walls (a rule of the battle's start, in data), and check that the AI uses it as a human would. Plan: [`warlord.md`](warlord.md).

**1176. Warlord: Regeneration with a strength, and the Tree of Life.** Warlord's Regeneration has a strength (Regeneration 1 or 2: hit points a turn); ours (ability 54) heals the unit fully. The Tree of Life gives Regeneration 0 to all defenders that do not have it in a battle at its city (`BuildingDef::cover` can carry the ability once it exists); Frost Club Hall and the War Mammoths want Regeneration 1. Decide what strength 0 is, add the strength as a stat of the unit, and read it in the battle's healing. Plan: [`warlord.md`](warlord.md).

**1177. Look at the city ground of Hillfort, Fortification and Baray in a battle.** Task 1173 turns the ground in the battle map (`BattleMap::lay_city_ground`) and draws it: the cliff as two field rocks on each square (`Look::rocks`), the moat and Baray's flooded city as the sea's picture over the land (`battle_ground.rs`, `BattleMap::is_flooded`). The play and the map are tested; the drawing was built without a view of the screen. Open a battle at a city with each building (cheat-add the building), check that the rocks stand on the ring and not over the walls, that the water frames fit the squares and animate, and that the units and walls stand over them in the right order; tune the picture indexes, the rocks' offsets or the draw order as it needs. Fortification's walls and picture: task 1048.

**1179. Warlord: the Procurator.** Warlord's manual: reduces the "Indirect Control" and "Banished" city penalties by 25%, triples the "Administrative Skill" bonus, gives access to Town Portal (exclusive to the retort; `spells.ini` replaces Earth Gate with it). The game's Omniscient (retort 24) still has Caster of Magic's gain for each book (`per_book`), which Warlord does not have; remove it when the real effect is in. Needs a place for the "administrative skill"; find what `HELP.TXT` and the scripts (`EcoGold.CAS`, `CityCalc`) call these. The penalty by distance is in (task 1029): the Procurator's 25% is the retort effect `Modify(stat: RemotePenaltyPercent, op: Add, value: -25)` (the loader allows it for retorts).

**1180. Warlord: the rest of the Benefactor (Famous).** Done in task 1178: 30 fame, the heroes' bonuses, the twofold chance of merchants and fourfold of mercenaries. Done here: Heroic Heart is known at the start (`spell_library.retort_known` of the mod's `rules_settings.ron`); heroes and mercenaries that offer to join are a level higher at the price of their own level (`Stat::OfferLevels`; the Benefactor's hire cost does not grow with the level). Left (manual): with enough gold a hero for hire is certain in January, an item merchant in July, mercenaries in April and October from 1502 (the game has a calendar in the client only, `advisor_screen.rs`: month = turn mod 12, year 1400 + turn / 12; the year Warlord's game starts in and so what 1502 means is not in the files and has to be found first); the uncommon city enchantment Bountiful Festivity (`HELP.TXT`: growth +10 for each surplus food, unrest -1 for each 10 surplus food; a Benefactor spell: `SpellDef::retorts`, task 1189's note on how a retort spell is added).

**1182. Warlord: the rest of the Tactician.** Done in task 1178: 2 picks, +1 armor for all units, exclusive with the Warlord. Left (manual): the Tactician can sneak attack: the defenders lose their first action, unless it is another wizard's fortress, they have Tactician, or Supernatural Primal power protects them; its teleporting units have First Strike and its non-corporeal units Negate First Strike; its units with a terrain bonus get double the bonus, First Strike and Negate First Strike; a bonus in strategic combat; the spells Tactical Drill, Tactical Recall and Strategic Recall. The game's Tactician (Caster of Magic) gave heroes +2; Warlord does not.

**1183. Warlord: the rest of the Runemaster.** Done: the casting cost cuts by where the spell is cast and what it is (`Condition::InBattle` for a retort's rules; `CCost.CAS`: overland not Arcane, summons and enchantments 25% less, overland Arcane but item making and summons 50%, combat Arcane 25%) and Dispel Magic known at the start. Left: the spell "Rune Formation Array" (cost -/1200, research 30000; `HELP.TXT` line 2693: whenever another wizard casts an overland spell a part of the power goes into the array, up to 5000: base cost x 4 but not more than 500 less the base cost; a third of what is stored comes as power income each turn). It is the Runemaster's alone: a spell row with `retorts: [14]` (see task 1189 for the way a retort's spell is added).

**1184. Warlord: the rest of the Channeler.** Done: the cost of casting in combat 12% lower (`Condition::InBattle`). Left (manual): the range penalties of a banished wizard halved; the spell "Marionette" (the Wanderer, task 1140) and the reform "Marionette Ascension" (task 1190).

**1185. Warlord: the rest of the Charismatic.** Done: -1 unrest in every city (`Stat::CityUnrest` in a retort's rules: one rebel less in each city, `EcoUnrest.CAS`). Left (manual): the offers the wizard makes are far more likely to be accepted; the spells "Rally" (a combat enchantment, 15 mana: +2 resistance for all own units until the end of the battle), "Denouncement" (instant overland on an enemy city: -30 relation with all other wizards and -10 reputation of its owner) and "Whispering Echo" (`SPersuasiveWhisperer`: all enemy units must resist or switch sides, and again or be confused; -2 and -3 for a Charismatic).

**1186. Warlord: the rest of the Artificer.** Done: the machines the wizard trains (the `mechanical` ability) get +1 melee and ranged attack, +1 armor, +2 resistance, +1 move and magic weapons (`RetortDef::trained`, as the building gifts); Enchant Item known at the start; the spell Clockwork Factory (`retorts: [17]`, 200 mana, 4 upkeep, +50 production in the city); the game's -25% for Arcane spells other than crafting is not Warlord's (`CCost.CAS` only halves item making) and is gone from the mod's Artificer. Left: Create Artifact is the first Rare spell the Artificer researches (it is an ordinary Arcane spell to research now); the spells "Clockwork Tinmen" (task 1158) and "Rebuild" (`HELP.TXT`: +2 melee, +2 armor, armor piercing, illusion and death immunity, mechanical; a clergy unit stops being clergy).

**1187. Warlord: the rest of the Warlord retort.** Done earlier: +1 level for the wizard's units, 15% off the military buildings (task 1032), 2 picks, exclusive with the Tactician, and the Warlord's Hold works for the wizard whatever the home race (`GarrisonHall::retorts`, task 1032). Left (manual): non-summoned units may exceed their normal veterancy limit by one level (the game stops a unit at the last level of its path, `Units::level_with`; what the extra level gives is not in the files: the Warlord's own scripts add the level to the list of the Altar of Battle, War College and Barracks levels only); the spells "Wall of Stone" (Arcane uncommon city enchantment, 100 mana, no upkeep: raises the City Wall with arcane power, the city gets the wall's upkeep back in gold, the wall is raised again at the end of the enemy's turn when it is destroyed) and "Mark of Conqueror" (very rare, 300 mana, 3 upkeep: a Warlord's Hold in a city of any race, its upkeep refunded). The game's Nature spell Wall of Stone (num 2) is switched off in the mod; Warlord's is a spell of its own with a number of its own.

**1188. Warlord: the rest of the Astrologer.** Done: +2 power for each year (twelve turns, `node_power_step` 12 in the mod's `rules.ron` and `node_power_per_step: 2`), node immunity, 2 picks. Left: the spell "Dishearten Prophesy" (Arcane uncommon enemy city curse, 100 mana, 1 upkeep: +4 unrest in the city and -2 resistance for the units that defend it in a battle); Lucky Star is task 1148.

**1189. Warlord: the retort spells not yet in the game.** `spells.ini` and the manual: Philosopher's Stone (Alchemist), Arcane Conference (Sage Master), Conjuring Pact and Spirit Link (Conjurer; Spirit Link as a hero grant is in task 1139), Gospel of Evangelism and Divine Judgement (Cult Leader). The Conjurer's "Summoning Circle" is researched at the start. Each spell is its own piece of work; split this task when one is taken up. The other retorts' spells have tasks of their own (1180 to 1188). How a retort's spell is added (done with Clockwork Factory, task 1186): a row in the mod's `spells.ron` with `retorts: [the retort]` (no other wizard researches it, no lair gives it), a name in `text/en/name/spell.ron` and a topic in `text/en/help/help.ron` of the mod; Warlord's own spells are numbered from 300 and the help from 3700.

**1192. Warlord: the rerolls of AICustomWizard.CAS.** The script runs for each computer wizard made at the level Advanced or above (`DiffAdvanced`): a Warlord is never mono Death, a Cult Leader never mono Sorcery, a Conjurer never mono Life (the wizard is made again); a wizard of one realm with more than 8 books and no Specialist gets the retort for one book (and a Specialist keeps only a one-realm template or one whose main realm is not more than the others together); a wizard of three or more realms gets a Procurator by a chance (`RND(60 / realms) < 12`) for one book. `scratch_wizards` has `vetoes` (a retort the lottery does not give) and `lead` (the Specialist); find out which of these the model carries and add what it lacks, with the level threshold (`ai_main_realm_researchable_from` shows how a rank is read).

**1193. Warlord: Merit of Bureaucracy and Radio.** `EcoGold.CAS` and its sisters take 20 off the distance of every city of a wizard who has the spell state `STMeritBureaucracy` before the cap, and 10 off the cap itself with `STRadio` (spells 376 "Bureaucratic Reform" and 379 "Radio" of the Outlander wizard's technology tree, not retort reforms: `OverlandEndTurn.CAS` offers them when the wizard has the technologies before them). The penalty by distance (task 1029) has one number for both, `DistancePenalty::cap`, and `Economy::remote_penalty` reads no wizard stat for them. Give the two a wizard stat each (distance and cap, read in `remote_penalty`) and give the two technologies (in since task 1208: Bureaucratic Reform comes after Standardization and Printing Press, Radio after Scientific Process and Industrialization; research 1400 and 18000).

**1194. Warlord: the siege penalty.** The same scripts take a share off a city's gold, food, production and power for each of the eight squares around it that holds an army of someone who is at war with the owner (or a neutral): 100 times the number of such squares over 8, in percent, off the sum before the penalty by distance. The game has no such rule. Add it as a city rule in `f4x-def` (`CityRules`, Warlord only), read it in `Economy::city_economy_with` and `city_breakdown` (a line `Item::Siege` with its text) and test it with an enemy army next to a city. Read `EcoFood.CAS` for the food, which takes it from what the city grows beyond its eating. *Needs:* nothing.

**1197. Warlord: Marionette Ascension.** Spell 330 (Arcane Rare, the Channeler's reform): the Marionette (task 1140) "develops more ability of its own". Needs the Marionette. A reform of task 1190. *Needs:* 1140.

**1201. Warlord: how reforms are shown.** The client has no handling of `SpellDef::reform` (task 1190): a reform is listed as a spell, with its realm, rarity and a mana cost of 0 in the spell book, and nothing says what it does or that it is no spell to cast. Warlord shows them so (`HELP.TXT`, `DisInfo.CAS`, `EcoGold.CAS`): the help page says "Arcane Uncommon - Reform" and "Effect trigger upon finish research", names the retort it belongs to and gives the numbers of the effect; the battle info of each side has a line for the retort (a Specialist as "Nature Specialist") and one for each reform of it the wizard knows (Gaia Mastery, Lord Protector; Lord Liberator only while the Guardian attacks a city of its home race); the city's gold and research have a line for Education Reform and the building it comes from. To do: (1) the help text of each reform (`mods/warlord/text/en/help/help.ron`, 3701 to 3707, and the German text) with the wording and the effect, and what the spell book says of one (no cost, a mark that it is a reform; check on screen what it shows now); (2) the battle info lines (find where the client lists a side's retorts and global spells in a battle); (3) the lines of the city breakdown (`Source::Spell` of a building's `reformed` effects: check what the line says now) and of a hero's mana and a unit's stats. Check each on screen. 

**1202. Warlord: the Enchanter's curses stay.** Domain of Enchanter (task 1181; `HELP.TXT`, the manual): "all unit curses cast by the Enchanter will become permanent and would not be dispelled at the end of combat". `UnitCalcPre.CAS` (the block after the label `NODOMAINOFENCHANTER` is skipped when the opponent has no Domain) turns the combat enchantments on a unit into permanent unit enchantments after the fight when the opponent keeps the Domain: Warp Attack, Warp Defense, Warp Resistance, Stasis (combat and overland), Shatter, Confusion, Weakness, Mind Storm, Web and the rest of that list (read it whole before building). `OLSpell.CAS` also makes Stasis cast on the map permanent (`EncStasisOverland`) under the Domain. The game's combat enchantments end with the battle and a unit's lasting spells are `Sealed` instances (task 1181); find where the battle hands its curses back to the world and what a curse on a unit is there. Doom Mastery has the same rule for the three Warp curses (the block `NOCHAOSEMBRACE` just above): check whether the game does it before building this one. Plan: [`warlord.md`](warlord.md).

**1203. Warlord: units trained get unit enchantments.** `CreateUnit.CAS` (and `COSpell.CAS`, `OLSpell.CAS` for the units made at a turn's end) give a unit trained in a city enchantments of its own, removable or, for a wizard who knows Tattoo Magic (task 1181), permanent (`Sealed`): Resist Elements for a city with an Animist's Guild under Nature's Embrace (`GECallTheWild`); Bless for a city with a Temple or Cathedral under Consecration; Holy Armor for a city with an Armorer's Guild and a Temple or Cathedral under Crusade; Discipline (always the removable kind) under Enlightenment or the Military Drilling technology (task 1200); none of them in a city under Evil Presence. The game has `UnitGift` (a spell or building gives a unit a modifier or ability for good) but no gift that is an enchantment with a caster, and no condition on a building of the city beside the spell; find how the gift should be held (a spell instance cast by the wizard, free of upkeep, dispellable unless sealed) and give each of the four. The same file also has Necropolis (undead and Wraith Form), Chaos Rift (a one in 30 chance of each Warp curse) and Chaos Bless with Doom Mastery: check which of these the game has and make a task for each it has not. Plan: [`warlord.md`](warlord.md).

**1204. Warlord: the dispel resistance by what the caster keeps.** `DResist.CAS` works the multiplier of a spell's dispel resistance out from a hundred: Spell Lock 150, Necropolis 400, Gospel of Evangelism 300; +100 in the turn of the Sorcery event; the Specialist's primary realm +50 and its Mastery +100 (done, task 1190), the Enchanter +150 (done, task 1178); Darkest Hour +100 for city enchantments and curses; Ruler of Heaven +100. For a **global** enchantment the resistance is lowered by what the wizards keep ("depending on aether fabric meddling"): a weight from 1 to 4 for each global enchantment of the wizard (`OWNGE`, the Domain of Enchanter counts 4), plus the others' (`OTHERGE`) divided by the wizards still alive, taken off; a Banished wizard's city curses resist half; the Domain of Enchanter then doubles the whole (task 1181, done). Check which of these the game has (`dispel_difficulty`, `dispel_percent`; the base game's Spell Lock and Necropolis difficulty) and give the rest, with the weights read from content (a number on each global spell) and not from a table in code. Plan: [`warlord.md`](warlord.md).

**1205. Warlord: Fiery Fury and Tactical Drill.** `spells.ini` 86 "Fiery Fury" (Chaos Common unit enchantment, 10/50 mana, 1 upkeep: a summoned creature gains First Strike and, if not undead, becomes a Chaos creature; a regular unit gets +3 melee and +2 thrown, missile and rock ranged attack and hits creatures with weapon immunity; `HELP.TXT`) and 221 "Tactical Drill" (a Warlord unit enchantment, discipline; the cost is 60) are in the list of the unit enchantments Tattoo Magic makes permanent (`OLSpell.CAS`), and the game has neither. Add them (`sealable: true`) and what they do. Plan: [`warlord.md`](warlord.md).

**1206. Warlord: the Guardian's bonus at home.** The manual and `HELP.TXT` say the Guardian's units defending a city of the wizard have +10% to hit, +10% to defend and +1 resistance. The retort in the game (`retorts.ron` 21, from the base game) gives +1 to hit, +1 armor and +1 resistance (`RetortBattle { at_home, to_hit, defense, resistance }`). Check what the program does (`Caster.exe`, the scripts have no rule for it, so it is in the program) and give Warlord's Guardian the rule of the manual in the mod's `retorts.ron` if it differs; Lord Protector (task 1198) was made to the script's +10% to defend. Plan: [`warlord.md`](warlord.md).

**1209. Warlord: the technology Crop Rotation.** `spells.ini` 369 "Crop Rotation" (Arcane Uncommon, research 440; a reform of the Outlander wizard, `retorts: [300]`; task 1207 made the wizard and its first technology). Before it: none: offered from the start (`OverlandEndTurn.CAS`). What it does (the manual): Each farmer makes 1 food more, and the city makes food equal to half of its overfarming penalty (the food the farmland over its cap would have given). The spell is in (task 1208, `effects: []`, its help says it is not in effect yet): give it its effect, with the rules in `f4x-def` where the engine lacks them, change its help text, and a test on the shipped content. Plan: [`warlord.md`](warlord.md).

**1210. Warlord: the technology Fertilizer.** `spells.ini` 370 "Fertilizer" (Arcane Rare, research 1600; a reform of the Outlander wizard, `retorts: [300]`; task 1207 made the wizard and its first technology). Before it: Crop Rotation (1209), Sanitation Reform (1217) (`OverlandEndTurn.CAS`). What it does (the manual): The city makes food equal to half of its food after the overfarming penalty. The spell is in (task 1208, `effects: []`, its help says it is not in effect yet): give it its effect, with the rules in `f4x-def` where the engine lacks them, change its help text, and a test on the shipped content. Plan: [`warlord.md`](warlord.md).

**1211. Warlord: the technology Concrete Construction.** `spells.ini` 371 "Concrete Construction" (Arcane Uncommon, research 320; a reform of the Outlander wizard, `retorts: [300]`; task 1207 made the wizard and its first technology). Before it: none: offered from the start (`OverlandEndTurn.CAS`). What it does (the manual): Buildings cost 20% less of their base cost. The spell is in (task 1208, `effects: []`, its help says it is not in effect yet): give it its effect, with the rules in `f4x-def` where the engine lacks them, change its help text, and a test on the shipped content. Plan: [`warlord.md`](warlord.md).

**1212. Warlord: the technology Industrialization.** `spells.ini` 374 "Industrialization" (Arcane Very Rare, research 15000; a reform of the Outlander wizard, `retorts: [300]`; task 1207 made the wizard and its first technology). Before it: Heat Power Engine (1220), Advanced Mining (1165) (`OverlandEndTurn.CAS`). What it does (the manual): The city gets +5% production for each Marketplace, Bank, guild and production building (the manual; `MASTER.CAS` says +10%: read the economy scripts). The spell is in (task 1208, `effects: []`, its help says it is not in effect yet): give it its effect, with the rules in `f4x-def` where the engine lacks them, change its help text, and a test on the shipped content. Plan: [`warlord.md`](warlord.md).

**1213. Warlord: the technology Printing Press.** `spells.ini` 375 "Printing Press" (Arcane Uncommon, research 400; a reform of the Outlander wizard, `retorts: [300]`; task 1207 made the wizard and its first technology). Before it: none: offered from the start (`OverlandEndTurn.CAS`). What it does (the manual): Every building that makes research makes 2 points more. The spell is in (task 1208, `effects: []`, its help says it is not in effect yet): give it its effect, with the rules in `f4x-def` where the engine lacks them, change its help text, and a test on the shipped content. Plan: [`warlord.md`](warlord.md).

**1214. Warlord: the technology Xenopsychology.** `spells.ini` 377 "Xenopsychology" (Arcane Uncommon, research 240; a reform of the Outlander wizard, `retorts: [300]`; task 1207 made the wizard and its first technology). Before it: Conscription (in, task 1207), Sanitation Reform (1217) (`OverlandEndTurn.CAS`). What it does (the manual): Each non-religious building that reduces unrest reduces it by 3 more. In combat all regular units of the wizard have +1 resistance. The spell is in (task 1208, `effects: []`, its help says it is not in effect yet): give it its effect, with the rules in `f4x-def` where the engine lacks them, change its help text, and a test on the shipped content. Plan: [`warlord.md`](warlord.md).

**1215. Warlord: the technology Scientific Process.** `spells.ini` 378 "Scientific Process" (Arcane Very Rare, research 5200; a reform of the Outlander wizard, `retorts: [300]`; task 1207 made the wizard and its first technology). Before it: Ballistics Training (1221), Hospital & Surgery (1218), Xenopsychology (1214) (`OverlandEndTurn.CAS`). What it does (the manual): Each city makes 25% more of its total research. The spell is in (task 1208, `effects: []`, its help says it is not in effect yet): give it its effect, with the rules in `f4x-def` where the engine lacks them, change its help text, and a test on the shipped content. Plan: [`warlord.md`](warlord.md).

**1216. Warlord: the technology Air Support Doctrine.** `spells.ini` 380 "Air Support Doctrine" (Arcane Very Rare, research 16000; a reform of the Outlander wizard, `retorts: [300]`; task 1207 made the wizard and its first technology). Before it: Radio (1193), Strategic Logistic (1165) (`OverlandEndTurn.CAS`). What it does (the manual): A spell the wizard casts in a battle (80 mana, 9 upkeep): the Air Support Drones, a new unit of version 1.5.12.9 (a mechanical flier), come as reinforcements, stronger as the fortress city grows and with the magic and technology the wizard has. The unit and the spell are both part of this task. It is a cast spell and so is not among the reforms of task 1208: add the spell (battle, 80 mana, upkeep 9, `needs` Radio and Strategic Logistic, `retorts: [300]`), the unit, and a test on the shipped content. Plan: [`warlord.md`](warlord.md).

**1217. Warlord: the technology Sanitation Reform.** `spells.ini` 381 "Sanitation Reform" (Arcane Uncommon, research 280; a reform of the Outlander wizard, `retorts: [300]`; task 1207 made the wizard and its first technology). Before it: none: offered from the start (`OverlandEndTurn.CAS`). What it does (the manual): Population growth of a city or an outpost +40, and the people a city loses are 25% fewer (`EcoGrowth.CAS`). The spell is in (task 1208, `effects: []`, its help says it is not in effect yet): give it its effect, with the rules in `f4x-def` where the engine lacks them, change its help text, and a test on the shipped content. Plan: [`warlord.md`](warlord.md).

**1218. Warlord: the technology Hospital & Surgery.** `spells.ini` 382 "Hospital & Surgery" (Arcane Rare, research 1280; a reform of the Outlander wizard, `retorts: [300]`; task 1207 made the wizard and its first technology). Before it: Printing Press (1213), Sanitation Reform (1217) (`OverlandEndTurn.CAS`). What it does (the manual): Population growth of a city or an outpost +40, and every regular unit gains the Healer perk. The spell is in (task 1208, `effects: []`, its help says it is not in effect yet): give it its effect, with the rules in `f4x-def` where the engine lacks them, change its help text, and a test on the shipped content. Plan: [`warlord.md`](warlord.md).

**1219. Warlord: the technology Upgrade & Retrain.** `spells.ini` 384 "Upgrade & Retrain" (Arcane Very Rare, research 20000; a reform of the Outlander wizard, `retorts: [300]`; task 1207 made the wizard and its first technology). Before it: Industrialization (1212), Strategic Logistic (1165) (`OverlandEndTurn.CAS`). What it does (the manual): At the end of the turn old units get the permanent upgrade they can have by the technologies the wizard has: the upgrades of Archmage's Tutition and Mariner Mastery and of the buildings Lava Smelter, Baray and Caravanserai, and, for a unit with no racial upgrade, those of the Altar of Storm and the Academy (`OverlandEndTurn.CAS`, the upgrade protocol). The spell is in (task 1208, `effects: []`, its help says it is not in effect yet): give it its effect, with the rules in `f4x-def` where the engine lacks them, change its help text, and a test on the shipped content. Plan: [`warlord.md`](warlord.md).

**1220. Warlord: the technology Heat Power Engine.** `spells.ini` 385 "Heat Power Engine" (Arcane Very Rare, research 4600; a reform of the Outlander wizard, `retorts: [300]`; task 1207 made the wizard and its first technology). Before it: Strategic Logistic (1165), Scientific Process (1215) (`OverlandEndTurn.CAS`). What it does (the manual): Every base production building of a city makes 6 production more, and 3 more if the city has Coal. Every mechanical unit trained afterwards has the Power Engine permanent enchantment (+1 movement). The spell is in (task 1208, `effects: []`, its help says it is not in effect yet): give it its effect, with the rules in `f4x-def` where the engine lacks them, change its help text, and a test on the shipped content. Plan: [`warlord.md`](warlord.md).

**1221. Warlord: the technology Ballistics Training.** `spells.ini` 387 "Ballistics Training" (Arcane Rare, research 2200; a reform of the Outlander wizard, `retorts: [300]`; task 1207 made the wizard and its first technology). Before it: Military Drilling (1222), Bureaucratic Reform (1193) (`OverlandEndTurn.CAS`). What it does (the manual): In combat all regular units and Sapiens summons have +20% to hit with their ranged attack, breath and thrown attack. The spell is in (task 1208, `effects: []`, its help says it is not in effect yet): give it its effect, with the rules in `f4x-def` where the engine lacks them, change its help text, and a test on the shipped content. Plan: [`warlord.md`](warlord.md).

**1222. Warlord: the technology Military Drilling.** `spells.ini` 389 "Military Drilling" (Arcane Rare, research 1800; a reform of the Outlander wizard, `retorts: [300]`; task 1207 made the wizard and its first technology). Before it: Conscription (in, task 1207), Standardization (1165) (`OverlandEndTurn.CAS`). What it does (the manual): Every regular unit trained afterwards gains the Discipline permanent unit enchantment; mechanical units heal 3 hit points each turn while they are below half. The spell is in (task 1208, `effects: []`, its help says it is not in effect yet): give it its effect, with the rules in `f4x-def` where the engine lacks them, change its help text, and a test on the shipped content. Plan: [`warlord.md`](warlord.md).

**1223. Warlord: the technology Rocketry.** `spells.ini` 390 "Rocketry" (Arcane Very Rare, research 5800; a reform of the Outlander wizard, `retorts: [300]`; task 1207 made the wizard and its first technology). Before it: Scientific Process (1215), Explosive (1165) (`OverlandEndTurn.CAS`). What it does (the manual): Every regular unit trained afterwards that has a physical ranged attack, a thrown attack or fire breath gains the Blackpowder weapon upgrade. The spell is in (task 1208, `effects: []`, its help says it is not in effect yet): give it its effect, with the rules in `f4x-def` where the engine lacks them, change its help text, and a test on the shipped content. Plan: [`warlord.md`](warlord.md).

**1224. Warlord: the technology Armorclad.** `spells.ini` 391 "Armorclad" (Arcane Very Rare, research 4900; a reform of the Outlander wizard, `retorts: [300]`; task 1207 made the wizard and its first technology). Before it: Advanced Mining (1165), Military Drilling (1222) (`OverlandEndTurn.CAS`). What it does (the manual): Every regular mechanical unit trained afterwards gains the Armorclad permanent enchantment (+6 armor; `MASTER.CAS` adds +6 resistance). In combat every regular unit that is not mechanical has the Battle Armor perk (+3 armor). The spell is in (task 1208, `effects: []`, its help says it is not in effect yet): give it its effect, with the rules in `f4x-def` where the engine lacks them, change its help text, and a test on the shipped content. Plan: [`warlord.md`](warlord.md).

**1225. Warlord: the technology Magical Physics.** `spells.ini` 392 "Magical Physics" (Arcane Uncommon, research 480; a reform of the Outlander wizard, `retorts: [300]`; task 1207 made the wizard and its first technology). Before it: none: offered from the start (`OverlandEndTurn.CAS`). What it does (the manual): Offered once the wizard has a book (`BOOKNUM>0`): fire, lightning, cold, poison and non-magical direct damage spells also deal non-magical damage of the same element, at half strength, to their main target. The spell is in (task 1208, `effects: []`, its help says it is not in effect yet): give it its effect, with the rules in `f4x-def` where the engine lacks them, change its help text, and a test on the shipped content. Plan: [`warlord.md`](warlord.md).

**1226. Warlord: the technology Techno-Geomancy.** `spells.ini` 393 "Techno-Geomancy" (Arcane Rare, research 2300; a reform of the Outlander wizard, `retorts: [300]`; task 1207 made the wizard and its first technology). Before it: Magical Physics (1225) (`OverlandEndTurn.CAS`). What it does (the manual): A Monument, a Linking Tower and an Amplifying Tower give twice the casting skill. The spell is in (task 1208, `effects: []`, its help says it is not in effect yet): give it its effect, with the rules in `f4x-def` where the engine lacks them, change its help text, and a test on the shipped content. Plan: [`warlord.md`](warlord.md).

**1227. Warlord: the technology Magitek Science.** `spells.ini` 394 "Magitek Science" (Arcane Very Rare, research 6000; a reform of the Outlander wizard, `retorts: [300]`; task 1207 made the wizard and its first technology). Before it: Techno-Geomancy (1226), Scientific Process (1215) (`OverlandEndTurn.CAS`). What it does (the manual): The mithril, adamantium, quork, crysx and orihalcon ores give 100% more; a unit with Armorclad or Battle Armor has Resist Magic. The spell is in (task 1208, `effects: []`, its help says it is not in effect yet): give it its effect, with the rules in `f4x-def` where the engine lacks them, change its help text, and a test on the shipped content. Plan: [`warlord.md`](warlord.md).

**1228. Warlord: the technology Magitek Engineering.** `spells.ini` 395 "Magitek Engineering" (Arcane Ultra, research 22000; a reform of the Outlander wizard, `retorts: [300]`; task 1207 made the wizard and its first technology). Before it: Magitek Science (1227), Heat Power Engine (1220) (`OverlandEndTurn.CAS`). What it does (the manual): Each city turns 20% of its production into power, three production for one power. In combat a unit with the Power Engine has +2 movement, +20% to defend and a Large Shield. The spell is in (task 1208, `effects: []`, its help says it is not in effect yet): give it its effect, with the rules in `f4x-def` where the engine lacks them, change its help text, and a test on the shipped content. Plan: [`warlord.md`](warlord.md).

**1229. Warlord: the technology Xenoveterinary.** `spells.ini` 396 "Xenoveterinary" (Arcane Ultra, research 40000; a reform of the Outlander wizard, `retorts: [300]`; task 1207 made the wizard and its first technology). Before it: Magitek Science (1227), two Nature books (`OverlandEndTurn.CAS`). What it does (the manual): In combat fantastic creatures have +10% to hit and +25% hit points (at least 1 more). They can have the Armorclad upgrade once Upgrade & Retrain is known. The spell is in (task 1208, `effects: []`, its help says it is not in effect yet): give it its effect, with the rules in `f4x-def` where the engine lacks them, change its help text, and a test on the shipped content. Plan: [`warlord.md`](warlord.md).

**1230. Warlord: the technology Temporal Engineering.** `spells.ini` 397 "Temporal Engineering" (Arcane Ultra, research 40000; a reform of the Outlander wizard, `retorts: [300]`; task 1207 made the wizard and its first technology). Before it: Magitek Engineering (1228), two Sorcery books (`OverlandEndTurn.CAS`). What it does (the manual): Every unit with the Power Engine has Haste. A sailing unit with it gains Flying and Illusion Immunity, and the units it carries gain Stealth. The spell is in (task 1208, `effects: []`, its help says it is not in effect yet): give it its effect, with the rules in `f4x-def` where the engine lacks them, change its help text, and a test on the shipped content. Plan: [`warlord.md`](warlord.md).

**1231. Warlord: the technology Energy Beam Weapons.** `spells.ini` 398 "Energy Beam Weapons" (Arcane Ultra, research 40000; a reform of the Outlander wizard, `retorts: [300]`; task 1207 made the wizard and its first technology). Before it: Magitek Engineering (1228), two Chaos books (`OverlandEndTurn.CAS`). What it does (the manual): The shot of every ranged unit with the Power Engine becomes a beam: +50% ranged attack, Doom damage, and it triggers Destruction with a save penalty of 1 for each 15% of its ranged to hit. In combat the melee attack of every regular and Armorclad unit deals Doom damage. The spell is in (task 1208, `effects: []`, its help says it is not in effect yet): give it its effect, with the rules in `f4x-def` where the engine lacks them, change its help text, and a test on the shipped content. Plan: [`warlord.md`](warlord.md).

**1232. Warlord: the technology Psycho Converter.** `spells.ini` 399 "Psycho Converter" (Arcane Ultra, research 40000; a reform of the Outlander wizard, `retorts: [300]`; task 1207 made the wizard and its first technology). Before it: Magitek Engineering (1228), two Life books (`OverlandEndTurn.CAS`). What it does (the manual): In combat every regular and Armorclad unit gains to hit and to defend, in percent, half its resistance times its level, rounded down. The spell is in (task 1208, `effects: []`, its help says it is not in effect yet): give it its effect, with the rules in `f4x-def` where the engine lacks them, change its help text, and a test on the shipped content. Plan: [`warlord.md`](warlord.md).

**1233. Warlord: the technology Pneuma Reactor.** `spells.ini` 400 "Pneuma Reactor" (Arcane Ultra, research 40000; a reform of the Outlander wizard, `retorts: [300]`; task 1207 made the wizard and its first technology). Before it: Magitek Engineering (1228), two Death books (`OverlandEndTurn.CAS`). What it does (the manual): Every undead unit gains Bloodlust for good at the end of the turn. In combat every regular and Armorclad unit gains Life Steal as strong as half its base resistance. The spell is in (task 1208, `effects: []`, its help says it is not in effect yet): give it its effect, with the rules in `f4x-def` where the engine lacks them, change its help text, and a test on the shipped content. Plan: [`warlord.md`](warlord.md).

**1234. Warlord: the computer's Outlander.** `AIRes.CAS` makes an Outlander wizard put the spells that need casting skill last until it has a book, and the technologies first ("AI research priority for technologies is raised across the board"); the unit training of an Outlander counts each weapon technology it has (manual, versions 1.5.12.8 and 1.5.12.9). The game's AI is not the script's (`docs/design.md` section 8: it plays by the rules of a human), so first play Outlander games (`wizards.outlanders.ai`) with the AI and see what it does with a library of technologies only and no casting skill: whether it researches, casts the Tree of Knowledge, finds a book and builds; then fix what is wrong in the AI's own terms. A first play (task 1207; three wizards, two of them Outlanders, 120 rounds, no panic): the Outlanders found cities (6 and 9 by the end) but never cast the Tree of Knowledge, which costs them nothing, most likely because the AI's list of spells to cast leaves out every spell that costs 0 (`f4x-ai/src/wizardry.rs`, `cost > 0`; not tested), so 27 of the buildings were never open to them; and with no research income (no books, no spells) one of them took over 80 rounds to learn Conscription and the other had not by round 120. Fix the Tree first. *Needs:* nothing.

**1235. Warlord: the Outlander rows of the Custom screen.** The two rows of `wizards.outlanders` (the human wizard is an Outlander; how many computer wizards are) are on the Wizard tab for every version, and do nothing in a content with no `WizardRules::outlander`. Leave them out of the screen for such a content (the row list is `f4x-def/src/settings/row.rs`; the screen knows the content) and keep the setting valid in a save. Plan: [`warlord.md`](warlord.md).

**1236. Warlord: the odds of Among Us.** `EnterGame.CAS` gives each computer wizard a sum for its retorts (Artificer 3; Warlord, Tactician and Guardian 2; Sage Master, Channeler, Procurator, Benefactor, Cult Leader, Conjurer and Charismatic 1), makes it an Outlander if the sum is 4 or more and at least a roll of 10, and, if nobody was made one, makes the last wizard one without the retorts that are magic. Task 1207 picks at random among the wizards with none of those retorts. Put the sums in the content (a number on each retort, read by `f4x-newgame` `outlander.rs`) and use the script's rule, with a test on the shipped content. Plan: [`warlord.md`](warlord.md).

**1238. Warlord: build the placeholder spells that no task has.** The rows are in (task 1237, `disable`d). Read each section of `WARLORD/spells.ini` and the scripts (`OLSpell.CAS`, `CSpell.CAS`) and the manual, then give the row its contexts, target and effects, take it out of `disable` and test it on the shipped content; make a task of its own for any that needs engine work. The Windows Caster of Magic's spells below 300 (number = script + 400): Nature's Witness (403), Killer Wasps (409), Nature Link (416), Planetary Mastery (434), Lightning Storm (435), Coatl (455), Cloud Giant (465), Altar of Duality (539), Spirit of Chivalry (553), Abundance (616), Magic Perimeter (617), Dance of Death (619), Clairvoyance (620), Nature Embrace (623), Reinforce Magic (624), Ruler of Underworld (625), Roots of Genesis (626), Chaos Embrace (627), Inner Power (628), Apotheosis (629), Disillusionise (633), Chain Lightning (635), Breakthrough (636), Dissolution (638), Spirit of Community (641), Heart of Solidarity (642), Magocracy (649), AEther Sink (651), Beat of Swiftness (654), Vampirism (657), Chaos' Blessing (658), Natural Selection (659), Angelic Guardians (661), Inquisition (662), Transmute Equipment (664), AEther Surge (666), Blood and Iron (667), State of Rot (669), Pillar of Faith (677), Eye of Heaven (679), Freezing Rain (684), Corrosive Blast (685), Goblin Pox (695), Ice Comet (696), Incinerate (697). The spells from 300 up that no task has: Death Reckoning (301), Great Unbinding (302), Ice Age (303), Wargs (304), Lesser Gaia Lord (309), Ghost Ship (313), Sabotage (340). The spells that the script uses for events and counters (the five books found and the retort learned; they may be no spell at all but a message of the script): Nature Book Found (350), Sorcery Book Found (351), Chaos Book Found (352), Life Book Found (353), Death Book Found (354), Specialist Retort Learned (355). Spells 357 to 368 (`spells.ini` does not say who casts them; read `CSpell.CAS` and the manual): Denoucement (357), Tabula Rasa (358), Force of Nature (359), Mystery of Sorcery (360), Conduit of Chaos (361), Day of Life (362), Night of Death (363), Power of Nature (364), Power of Sorcery (365), Power of Chaos (366), Power of Life (367), Power of Death (368). Plan: [`warlord.md`](warlord.md).

**1240. Warlord: the premade items.** `WARLORD/ITEMS.INI` has 250 premade items (name, type, picture, attack, defense, to hit, move, resistance, spell skill, hit points, charges and the abilities they give); the game's `items.ron` has the original's 250 and Caster of Magic's own, which Warlord's list replaces (Warlord is on the original's numbers 1 to 250). The 32 whose names the game has no item of are placeholders (task 1239, number = the script's + 1000): Master Sword, Orb of Steaming, Scyth of the Reaper, Fire Extinguisher, Bow of the Goddess, Key to the Unknown, Staff of Darkness, Brain Blaster, Banisher of Evil, Holy Priestess Robe, The Forceful Healer, The Dark Pact, Shield of the Lover, Nurse Wand, The Decline, the four Eggs, Ninth Orb of the Fairy, Rod of Freezing, Plate from Hell, Hairpin of Stalking, Robe of Witches, The Lone Wolf, Katana of the Half-Ghost, Queen of Death, The Lurking Evil, Irresistable Material, Gem of Greed, Fallen Angel Plate, Gungnir. Give each its values and powers, take it out of `disable`, and compare the other 218 with `ITEMS.INI` (their names match, their values and powers have not been compared), and decide which version's premade list a game uses. Plan: [`warlord.md`](warlord.md).

**1241. Warlord: the Goblin Mycelium.** `buildings.ini` 66 to 74 (the Trickster, Rabblerouser, Hexer, Arsonist, Night Goblin, Mechaniac, Poxbearer, Glider and Spider Rider Mycelium, each requiring the one before; cost 0): placeholders now (task 1239, 1066 to 1074). Read `buildings.ini`, `BUILDESC.INI`, the manual and the scripts for what each does (the Mycelium let the Goblins train their unit of that name), give the rows their rules and races, take them out of `disable`, and test them on the shipped content. The Mercenary Camp (1038) is done: a mark that no race builds, which the Halberdiers of the Dwarves and Klackons, the Nomad Monks and the Refugees need, so they come only in mercenary contracts. Plan: [`warlord.md`](warlord.md).

**1245. Warlord: the extra Myrran adamantium only when the human wizard is no Myrran.** `Newgame.pas` rolls `random(MyrranAdamantium*) = 1` for each Myrror hills, mountain or desert ore to make it adamantium, but only `if not Wizards[0].retorts[Myrran]`: it is a guarantee for the endgame opponents when the player starts on Arcanus ("without giving this advantage to the player when they start on the Myrran side", `ore.ini`). Our `rules.mineral_bonus` (`[40, 20, 10]`) holds always. Give the bonus a condition on the human wizard's retort in the content (the Myrran retort by number), read by the generator, and test both cases on the shipped content. Plan: [`warlord.md`](warlord.md).

**1247. Warlord: the placeholder units: what is left.** The rows of the 47 placeholder units hold all that `UNITS.INI` says and the rules express: stats, attacks and their kinds, immunities, the movement, Regeneration 5 (ability 187), Doom (`doom_damage`, also on the Great Chaos Lord, the Doom Bat and the Jungle Stalkers), Quick Casting, the Amplifier (ability 188: in a battle where a unit of the side that has it stands, the side's spells deal or heal one more; also on the Dreamwalker, Swarm Queen, Elementalist and Sky Lantern), the spell a unit casts (`cast`, found by the spell's name in `spells.ini`) and the Mercenary Camp the Refugees and the Nomad Monks need. Multiple Heads is the unit's `Figures` (each head a figure) and needs no rule. They stay in `disable` until the tasks that give their spells and rules land (1140, 1157 to 1163, 1158; the sea units 1153 to 1155): enable each with its task and test it. The casting pool of each caster is `Stat::CasterMana` from `Caster` (the Djinn's 35 and the Efreet's 40 stay as `HELP.TXT` says; the file has 40 and 39; the Gorgons and the Druid have a number in the file and no caster ability here). Still missing: the Wanderer's hero record (1140), `Aiproduction`, `Aigarrsion` and `Sound` of each unit, `Custom13` 14 (a label that scripts read), and the item power Amplifier (1040). Plan: [`warlord.md`](warlord.md).

**1248. Warlord: hunt down the pictures that are missing.** The six units of the game that Warlord draws again (dark elf spearmen, high men magicians, Night Stalker, Death Knights, Great Wyrm, Air Elemental) are in the mod's own `assets-local` under their own names (`scripts/warlord_mod_art.py --redrawn`), so the other versions keep theirs. Still without a picture: the Vampire Lord (`UNITS.INI` 199) and the Refugees of the Beastmen, Draconians, High Elves, Lizardmen and Trolls (53, 73, 100, 125, 151), which have no `u<N>x*` or `ui<N>` file in Warlord's folder; the Phoenix (200) has three of its eight facings and no map picture (the script gives the missing facings the nearest drawn one). Look for them where Warlord might keep them: its other folders and `.INI` files (a picture number in `UNITS.INI`, a shared or renamed file such as the Refugees of other races), the Windows program (`Caster.exe`, `Data`), the DLC's `LBX` files, the manual; take what is found (copy it, add its row to `mods/warlord/client/unit_art.ron`) and say in `docs/warlord.md` what was not found. Plan: [`warlord.md`](warlord.md).
