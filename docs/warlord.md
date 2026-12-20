# The Warlord mod

`mods/warlord` follows Caster of Magic for Windows: Warlord, version 1.5.12.9 (by Suppanut, on Seravy's Caster of Magic for Windows).

**Since task 1065 the base holds Warlord's content.** The base is the union of the original, Caster of Magic and Warlord, and
`mods/warlord` is the version mod that makes the game Warlord: its `content/*.ron` are Caster of Magic's files with Warlord's own
tables left alone (next section), and its `text/` the version's own names. The sections below say where Warlord's rows come from and what was decided for them; the rows are in `crates/f4x-def/content/`,
and their pictures in `assets-local/` (`scripts/warlord_mod_art.py`, see the last section). `docs/mod-versions.md` describes the layout.

## On top of Caster of Magic

Warlord is Caster of Magic with more, so `mods/warlord` holds what `mods/caster_of_magic` holds (19 December 2026): its rules (`rules.ron`,
`rules_settings.ron` with the seven levels, `lairs.ron`, `battle.ron`), spells, retorts, ready-made wizards, heroes, premade items, minerals,
terrain, experience, the levers of its abilities, and the content only it has (the spells, retorts, item powers, premade items and Orihalcon
the version mod used to switch off). A rule or a lever that Caster of Magic gets later goes into the Warlord files too:
`c12_shipped_mods::warlord_has_what_caster_of_magic_has_but_what_its_own_tables_decide` fails until it does.

What Warlord decides itself, because its tables (`UNITS.INI`, `buildings.ini`, `races.ini`, `itempow.ini`, the scripts) say so, stays the base's and is
not patched back: the race units, ships and machines, the buildings, the races (unit lists, growth, neutral buildings, room by terrain),
the item powers' costs and kinds, the neutral cities (`city.neutral`; "above Normal" is rank 2 of the seven levels), the racial unrest of the
18 races, the item limit of Enchant Item, Invisibility giving Stealth, Exorcise by the unit's level, and the Tree of Knowledge. Where the
tables say nothing yet, Caster of Magic's value stands (Dwarf taxes and Halfling research until tasks 1128 to 1134; heroes and summoned creatures
until task 1035).

Switched off, as in Caster of Magic: the spells and retorts the program's tables no longer hold (`spells.ron`, `retorts.ron`).
A unit that is not in Warlord's `UNITS.INI` is off, settlers aside (decided 19 December 2026): Caster of Magic's units 327 to 333
(Carrack, Dark Elf Apprentices, Draconian Saints, Orc Horde, Halfling Magicians, Barbarian Spellzerkers, Troll Magicians) are different
units from Warlord's of the same places, as their pictures differ, so they are off, and so are its heroes 337 to 342 and the Basilisk.
Warlord has the Wild Boars ("Boars"), Water Elemental and Great Lizard: these are on.

Warlord renames and changes seven of the original's heroes (`UNITS.INI` 0, 1, 6, 19, 30, 33, 34). They are added as units 343 to 349 (Master
Engineer, Berserker, Centurion, Bronze Sentinel, Arcane Archer, Everchosen, Avatar: stats from `UNITS.INI`, hero records from `herodata.ini`,
names from `Heronames.INI`) and the seven originals they are based on (Dwarf, Barbarian, Orc Warrior, Golden One, Elven Archer, Chaos Warrior, Chosen) stay on in Warlord
(decided 19 December 2026: heroes with a picture of their own are new heroes, not replacements); the other versions do not have 343 to 349. Their
pictures are Caster of Magic for Windows' own (`warlord_mod_art.py`); the Arcane Archer's ranged type 38 is the Druid's, a nature bolt (ability 46).
**Equipment slots** (task 1114): `herodata.ini` gives each hero three slots by code (1 sword, 2 bow, 3 sword or staff, 4 staff, 5 miscellaneous,
6 armour); where they are not the slots of the hero's `kind` (the Bronze Sentinel and War Monk have no weapon slot, Beastmaster a bow, the Swordsman,
Berserker and Steelbreaker two swords, the Elementalist three miscellaneous, ...) Warlord's `units.ron` writes `hero: (..., slots: Some((..)))`.
**Race** of a hero (`Race` in `UNITS.INI`): not taken; in the game a hero has no race (a race decides what a city builds and its unrest, and a
hero is not built), and Warlord's only use of it for a hero is the unit sheet's line. Caster of Magic's hero values (for the 28 other heroes) stand
until task 1035.

## Decisions (14 December 2026)

- **Standalone** version of the game; it does not go with `caster_of_magic`. Rows that match Caster of Magic's are shared in the base.
- **First cut:** economy, races, units. Magic, items and the world are decided after that has been played.
- **One-time importer** for the tables. It is not kept; afterwards the files are edited by hand.
- **Adds, never replaces** (since task 1065 the new rows are in the base itself): where Warlord has the same thing under the same name, the one row takes Warlord's values, and the other versions restore theirs with `change` rows.
- **Our AI.** Warlord's AI scripts and `.ini` AI fields are not ported.
- **Left out for now:** the New Game+ options (the scoring options, but for the Outlander's two: `wizards.outlanders`, task 1207). The Outlander wizard is in (task 1207) with its first technology; the others are in as spells without effect (task 1208), their effects tasks 1209 to 1233.

## Sources

In `reference/CoM2ModWarlord1.5.12.9.1/` (not in the repository).

| What | Where |
|---|---|
| Descriptions, stock and race stat tables, building costs and tree, unrest table | `Warlord_Manual v1.5.12.9.pdf` |
| Units (365), buildings, races, retorts, spells, items | `WARLORD/UNITS.INI`, `buildings.ini`, `races.ini`, `retorts.ini`, `spells.ini`, `ITEMS.INI`, `itempow.ini` |
| City economy | `WARLORD/Eco*.CAS`, `ProdCost.CAS`, `OverlandEndTurn.CAS` |
| What a new unit gets from its city | `WARLORD/CreateUnit.CAS` |
| Unit abilities and battle rules | `WARLORD/UnitCalcPre.CAS`, `UnitCalc.CAS`, `DisAbil.CAS`, `EnterCombat.CAS`, `EndofCombat.CAS` |
| Base game the mod patches (partial: patch files only) | `CoMWin1511/` |

The rules inside Caster of Magic for Windows' own program are not visible; where a table or script does not say, the manual and `HELP.TXT` are the source. Where manual and tables differ, the tables win.

## Inventory, first cut

**Data**: content and client files say it today. **Engine**: needs a rule in `f4x-def` / `f4x-core` first. The marks come from the manual, the economy script headers and a look at the engine's stats and building fields; each engine task starts by confirming its own gap and reading its script.

### Buildings

| Feature | Mark |
|---|---|
| About 75 buildings (base 33), costs, upkeep, prerequisites, race lists | Data |
| Terrain requirement (forest, river, shore, desert, swamp, tundra) | Data where `terrain` has the class; river and shore to check: Engine |
| Flat production, gold, research, mana, unrest, population | Data |
| Output per farmer, worker or citizen; per resource in range; per maximum population | Engine |
| Brewery: food eaten and sold for gold | Engine |
| Miner's Guild and mineral bonuses | Engine (check) |
| Buildings that unlock only after Tree of Knowledge | Engine |
| Cost cuts for buildings by race, retort | Engine |
| What a new unit gets from its city's buildings and ores (racial unique buildings, Alchemist's Guild, Lava Smelter) | Engine |
| City Walls +3 armour; Fortification (moat, large shield); Hillfort (cliff ring, missile immunity) | Engine |
| Buildings that enchant the battle for the defender (Altar of Storm, Sancta Basilica, Witches' Convent, Baray) | Engine |
| Warlord's Hold: stronger garrison against unrest, cheaper units | Engine |

### City economy

| Feature | Mark |
|---|---|
| Racial unrest table, growth, outpost growth, farmer food, worker production, mana per citizen | Data |
| 18 races in the unrest table (base 14) | Data; check that no array is sized 14: Engine |
| Penalty on gold, food, production, power and research by distance from the fortress (task 1029, done; Merit of Bureaucracy and Radio: 1193) | Engine |
| Trade bonus capped at 2% per citizen; road-like trade bonus for Nomads | Data or Engine (check) |
| Maximum population from terrain per race; percentage and building bonuses | Engine |
| Food upkeep and unit upkeep numbers | Data |
| Difficulty levels (nine, with city penalties for the player) | Deferred with the world |

### Races and units

| Feature | Mark |
|---|---|
| Xuanyuan, Hawkmen, Rakhshasa, Goblin: races, units, names, city names, art | Data |
| Stats, costs, requirements, figures, racial bonuses (they are in each unit's row) | Data |
| Experience table: +1 move a level, other level bonuses | Data (`level_paths`); the move bonus to check |
| Flying or swimming settlers, ships that fly, mountaineers | Data |
| Abilities the game lacks | Engine; listed below |
| Unit auras (resistance to all, holy bonus, warboss count) | Data for the two we have, else Engine |
| Unit art | Data, copied by a script |

### Heroes

Base stats, to-hit 40%, level gains and the 12 new heroes are data; their new abilities are engine work and belong to the ability list.

## Buildings

The buildings of the base (`crates/f4x-def/content/buildings.ron`): 33 base buildings take Warlord's values and 29 are new, for the 14 base races, their lists widened to the four new ones (Mother Fungus is the goblins'; the nine myceliums are not buildings here; Mercenary Camp is a mark no race builds: the Halberdiers of the Dwarves and Klackons, the Nomad Monks and the Refugees need it and so come only in mercenary contracts (task 1241)). Warlord's Dock and Shipyard are the base game's first two shipyards, its Mill, Monastery and City Hall the Sawmill, Parthenon and Builder's Hall. A race that cannot build a prerequisite is not listed for what needs it.

In: cost, upkeep, prerequisites, what replaces what, terrain, river and coast, race lists, sight, and the flat production, gold, research, power, food, growth, unrest and unit cost of the economy scripts (the scripts win over the manual).

Also in (task 1032): the Tree of Knowledge (an arcane spell, 2000 research, 250 mana) without which 27 buildings cannot be started; 15% off for High Men, and for the Warlord, Sage Master and Alchemy retorts on their buildings; Warlord's Hold (its garrison keeps twice the order, and raider wizards share a little of it with their other cities); Monument and Linking Towers add 180 and 1200 to the invested skill that sets the casting skill in battle; Amplifying Tower adds 7 casting skill overland.

Also in (task 1028): what City Hall, the Mill, Mechanician's Guild, Pool of Repentance, Farmer's Market, Brewery, Baray, Dock, Forester's Guild, Tree of Life, Idol of Divine Bull, Sancta Basilica, Temple and Academy give by the city's farmers, workers, citizens, water, minerals or maximum population; Caravanserai's second trade bonus; the Hive's extra room; Lizardmen, Nomad and Troll room from swamp, desert and tundra. Water for the Dock is the ocean squares and the river squares beside them. The Brewery sells at 3 gold a food, as the script does (the manual says 4). The Temple's Orihalcon waits for that mineral.

Not yet: nothing of the first cut; the battle effects are in "Buildings in a battle" below.

## Units

The units of the base (`crates/f4x-def/content/units.ron`) were written once from `UNITS.INI` (edit by hand from now on): the race units, ships and machines of the 14 base races (the four new races' rows were added later, below). Units the game already has take Warlord's stats, cost, upkeep, requirements and abilities; 69 are added. Eight units Warlord does not have are never built (Beastmen Manticores, Draconian Engineers, Dwarf and Klackon and Orc Halberdiers, Gnoll and Nomad Bowmen, Nomad Rangers). Heroes (1035), creatures and mercenary-only units are not in it.

What the import leaves out:

- A unit with a ranged attack and also a thrown or breath attack keeps only the ranged one (19 units, such as Bowmen with Thrown, Musketeers, Steam Tank): the game has one ranged attack per unit (tasks 1128 to 1134).
- `Spellability`, `Spellcharges` and `Custom16`: `UnitDef::cast` (task 1044); Warlord's own unit-ability spells: tasks 1120 to 1123.
- `Custom1`, `Custom17`, `CounterImmunity`: task 1051 (done). `Custom19` 1 (mechanical) is the `mechanical` ability; 2 and 3 wait for 1041. `Ignorepact`: task 1049.
- A `Caster` below 30 is the game's Spellcaster (20 mana), whatever the number.
- Sea Hags require a building number (110) that `buildings.ini` does not have; only their other requirement is kept.

Pictures: the units Warlord draws get its figures and map picture (`scripts/warlord_mod_art.py`); the others look as in the game; the Lizardman Carrack has Caster of Magic for Windows' own picture (unit 39 there). Beastmen Monks and Disciples, Orc Hoplites and Halfling Magisters are not drawn by Warlord and borrow a unit of the game (`client/unit_art.ron`).

## The four new races

Xuanyuan, Rakhshasa and Goblin are Myrran, Hawkmen Arcanian; numbers 14 to 17 (Xuanyuan, Rakhshasa, Hawkmen, Goblin). Their rows were written once from `UNITS.INI` and `races.ini` (edit by hand from now on).

- **Racial unrest** (`rules.ron` of the mod): `races.ini`'s table of all 18, read `[capital race][city race]` as the manual's table is.
- **Growth** of city and outpost: `races.ini` for all 18 races (the base 14 took them here too).
- **Goblin specialists** need a city of 2000 and the land the mycelium script asks (`EnterGame.CAS`), as fields of the unit; Warlord places a free building for it.
- **Settlers** are Warlord's generic settlers with the racial change of `settler.CAS` and the race's cost.
- **Pictures** (task 1057): the farmers, workers and rebels are Warlord's own (`farmer22.png` to `25`, copied by `scripts/warlord_mod_art.py` to `assets-local/townsfolk/`, named by `citizens` in `race_art.ron`; where the files are missing the borrowed set shows). The Goblins' houses are the mounds (house type 2), and Warlord draws no settlers or Manticores of its own for the races (one generic row each), so those borrow unit pictures as Warlord's do.
- **Spells** (task 1237): `spells.ini` has 400 sections; the 137 the game had no row for are placeholders in the mod's `spells.ron` (number = the script's from 300, the script's + 400 below; all in `disable`, so none is on offer); 1238 builds the 70 no other task has.
- **Terrain** (task 1242): `mods/warlord/content/terrain.ron` (mountains 5, chaos node 10, sorcery node one food and 4 trade), a river mouth of 2.5 food, a new volcano's mineral one time in ten; the rest of `TERRAIN.INI` agrees with the game (tasks 1243, 1244 for the volcano owner's production and the ore tables).
- **Ore and starts** (tasks 1243, 1244): a volcano gives its owner's cities 7% production (`volcano_production`), the minerals are rolled in blocks of land as Caster of Magic does (`ore_blocks`), and a start must feed 8, 10 or 12 food by climate with minerals worth 10 at most (`start_food`, `start_ore_max`, `FeatureDef::start_value`); the Myrran adamantium rule is task 1245.
- **Placeholders for the other tables** (task 1239; rows and pictures of the units: 1247, 1248): 47 units, 10 buildings, 12 item powers and 32 premade items, number = the script's + 1000, all in `disable` (tasks 1240, 1241 and the unit and item power tasks build them).
- **Music** (task 1026): the mod's ten `Music` files are the Windows program's numbers; the overland tracks and Sss'ra's bad diplomacy piece replace ours, the scenes of Great Unsummoning and Survival Instinct are named in `client/sound.ron`; `scripts/warlord_mod_art.py --music` makes them. The other global enchantments' pieces are in against the placeholders of task 1237 (1138 is the Windows program's own pieces).
- **Left out:** the battle abilities (1056), heroes (War Monk, Warrior Mage and Bronze Sentinel are Xuanyuan's; 1035), and what tasks 1128 to 1134 lists.

## Item powers

| Powers | State |
|---|---|
| Costs, item kinds, realms and books of the powers the game has; the Caster of Magic ones Warlord has too | in the mod |
| +1 to +6 Health, Zeal, Immolation, Insulation, Mystic Power, Nature Link | in the mod (task 1038) |
| Colossal Power, Sacred, Vampiric | task 1039 |
| Egoism, Dark Force, Amplifier (the unit ability is done: 188, task 1247), Recharge, Stealth (also on Invisibility), Healing Aura, Binder | task 1040 |
| Chaos Conduit, Plague Lord, Eye of Storm | task 1041 |

Powers of the base game that Warlord's table lacks (holy avenger, chaos, power drain, giant strength, righteousness, endurance, planar travel, +4 movement) stay. The table's `Artifact` column means that only Create Artifact adds the power (`artifact_only`); Enchant Item's limit of cost is lifted, so the column alone decides. Six powers have no item type at all (+5 and +6 Defense, +5 and +6 Resistance, Life Steal, Lionheart): neither spell adds them (`found_only`). The file says so of Life Steal ("disable"); for Lionheart, which the manual once priced for crafting, this is not confirmed in the game. +1 to +3 Health come from the manual's item costs and `itempow.ini`; their effect is in the program, taken to be the hit points they name.

## Unit and hero abilities the game lacks

Names as in `UNITS.INI` and the scripts. "Units" is the number of rows of `UNITS.INI` that carry it; 0 means a script gives it.

| Ability | Units | Task |
|---|---|---|
| Lightning Resistance | 18 | 1038 (done) |
| Stealth | 17 | 1042 (done) |
| Bloodsucker | 9 | 1042 (done) |
| Healing Aura | 2 | 1042 (done) |
| Dark Force, Egoism, Amplifier | 2, 2, 6 | 1040 |
| Create Power | 12 | 1042 (done) |
| Destruction, Death Touch, Exorcise with a value | 1, 1, 6 | 1042 (done: the value is the unit\'s special level) |
| Mechanical Expert, Primal Lord | 0 | 1043 (done: `side_skill` and `power`; the engineers carry the first) |
| Goblin Horde, Pox Host, Night Vision | goblins only | 1056 |
| Construct Catapult, Junk Repair | 0 | done (1044, 1056) |
| Install Trap, Trap Immunity | 0 (immunity: 6 units) | 1120 (done) |
| Budding Clones, Reinforcement Unit | 0 | 1121 (done) |
| Sapping Wall | 0 | 1122 (done) |
| Tactical Retreat | 0 | 1124 (done) |
| Spell charges on units (`Spellability`, `Spellcharges`) and their recharge | 96 | 1044 (done: `UnitDef::cast`; the units whose spell is Warlord's own: 1120 to 1123) |
| Custom attributes (`Custom1`, `2`, `13`, `16`, `17`, `19`), Counter Immunity (185) | 1 to 51 | decoded below; 1051 done |
| Ignorepact (ability 181 `ignore_pact`) | 41 | 1049 (done) |
| The 12 new heroes' abilities (`heroabil.ini` 24 to 37: Powershot, Rampage, the Chosen ones, Mechanical and Elemental Master, Irresistible Charge, the Wards, Chaos Boon, Death Ascension) | heroes | 1045 |

### The custom attributes of `UNITS.INI` (`MASTER.CAS`)

| Field | Meaning | Where it goes |
|---|---|---|
| `Custom1` | 1 Mariner, 2 Echo of Abyss | abilities 182 and 183 (1051, done; `on_ground`) |
| `Custom2` | Lord of Storm | ability 184, the mark only until Hurricane exists (1051, 1117) |
| `Custom13` | a label only scripts read (14: a humanoid summon) | nothing until a rule needs it |
| `Custom16` | spell recharge, in turns | 1044 (done) |
| `Custom17` | Rage | ability 179 (done) |
| `Custom19` | 1 mechanical, 2 clergy, 3 tangling root | 1 is the `mechanical` ability (done), 1041 |
| `CounterImmunity` | a charge cast of the unit cannot be countered | ability 185 (1051, done) |
| `Ignorepact` | the unit's presence breaks no Wizard's Pact (settlers, engineers, clergy) | 1049 (done: ability 181) |

Stealth hides a unit from other players on the map, also from those who see the invisible; in Warlord Invisibility gives it too.

## Retorts (task 1178)

Warlord has 18 retorts (`retorts.ini`, the manual): the game's 25 less the seven the Caster of Magic DLC's own retorts replaced (switched off in `retorts.ron`, as in Caster of Magic: Chaos, Nature and Sorcery Mastery, Infernal and Divine Power, Mana Focusing, Node Mastery). Three have another name: Famous is Benefactor, Omniscient Procurator, Spellweaver Enchanter. The mod's `retorts.ron` sets what the manual and `retorts.ini` say where the game's rows differ:

- pick costs: Alchemist 2, Runemaster 1, Astrologer 2, Tactician 2 (the rest as the DLC's);
- Sage Master +33% research; Cult Leader +100% religious power and +50% unrest relief; Enchanter -25% on the cost of enchantments and curses (`SpellTag::Enchantment`, any spell with `duration: Permanent`), +150% dispel resistance, no longer exclusive with the Archmage; Tactician +1 armor for every unit, no bonus for heroes; Benefactor 30 starting fame and +2 melee and ranged attack, +1 armor, +1 resistance for heroes.
- Casting cost cuts by where the spell is cast (task 1183, 1184): `Condition::InBattle` in a retort's rules. Runemaster: overland spells but Arcane, summons and enchantments 25% less, overland Arcane but item making and summons 50% less, Arcane spells in a battle 25% less (`CCost.CAS`; the manual's list). Channeler: spells in a battle 12% less. The Artificer's -25% on other Arcane spells is Caster of Magic's, not Warlord's (the script only halves item making), and is gone.
- Charismatic: one rebel less in every city (`Stat::CityUnrest` in a retort's rules, added to the city's modifiers of its owner). Benefactor: heroes and mercenaries that offer to join are one level higher at the price of their own (`Stat::OfferLevels`). Astrologer: +2 power for each year, a year being twelve turns (`node_power_step` 12).
- Artificer: the machines the wizard trains (units with the `mechanical` ability) have +1 melee and ranged attack, +1 armor, +2 resistance, +1 move and magic weapons for good (`RetortDef::trained`, a list of `GenericGift` like a building's `trained` gifts, with `with`: the ability the unit must have).
- What a retort starts the wizard with (`spell_library.retort_known` in the mod's `rules_settings.ron`): Heroic Heart (Benefactor), Dispel Magic (Runemaster), Summoning Circle (Conjurer), Enchant Item (Artificer).
- A signature spell of a retort (`SpellDef::retorts`, `Unobtainable` in `spells.ini`): only a wizard with that retort researches it, and no book, lair or trade offers it to another. Warlord's own spells are numbered from 300 in the mod's `spells.ron`, their names are in the mod's `text/en/name/spell.ron` and their help from 3700 in its `help.ron`. In: Clockwork Factory (Artificer, +50 production in the city).
- A spell of units alone (`SpellDef::of_units`, `Disabled` in `spells.ini`; task 1142): no book, lair, trade or research offers it to a wizard (`SpellLibraryDef::is_open`); a hero's template or a unit's `cast` has it. In: Lightning Rage (501, Warp Lightning at strength 12; Yramrag) and Discipline (671; a bonus by the unit's level is a rule with `Condition::LevelAtLeast`, read by `SpellDef::level_modifiers` overland and in a battle). Shadow Strike is the unit effect `shadow_strike` (`extra_mods_over` in a battle, `spell_modifiers` overland).
- A reform (task 1190; `spells.ini` groups 95 to 97) is a spell with `SpellDef::reform`: researched, never cast, with passive `Modify` effects on the wizard's stats once known (`retort_stat::stat_modifiers`). In: the five Masteries of the Specialist (spells 320 to 324: half the cost of the realm's spells, +100% dispel resistance, +10% to hit and to defend and +2 resistance for its creatures, only the primary realm's; task 1199), Education Reform (318, buildings: `BuildingDef::reformed`, task 1195) and the Archmage's Guidance (334, +40 mana for heroes through a rule aimed at `AllOwnUnits`, task 1196). Tattoo Magic (347, task 1181) gives `Stat::SealsEnchantments`: the unit enchantments of `SpellDef::sealable` spells that the wizard casts on the map are `Sealed` (no upkeep, no dispel), and the Enchanter's global spell Domain of Enchanter (348) adds one to `DispelMultiplier` while it is kept (`retort_stat::kept_modifiers`); what is left of them is 1202 to 1205. Lord Liberator and Lord Protector (331, 332, task 1198) are battle rules: `Condition::Fights`, `OfHomeRace`, `AtCityOfHomeRace`, `AtCityOfHeldRace` and rules aimed at `AllEnemyUnits`. Open: Marionette Ascension 1197, Archmage's Tutition 1164; Merit of Bureaucracy and Radio are not retort reforms but technologies of the Outlander wizard (task 1193).
- **The Outlander** (task 1207; `EnterGame.CAS` `WDMuggleWizard`, the manual's Wizard of Oz and Among Us): a wizard with no book and no spell of a realm, who keeps the retorts it was made with. It is retort 300 of the mod (`RetortDef::granted`: never a pick, `all_retorts` leaves it out; `WizardRules::outlander` names it). The retort carries the rules: `closed_library` (no arcane spell is open for being arcane and none known to everyone), `opens_with_books` (one book opens Magic Spirit, Dispel Magic, Summoning Circle, Heroic Heart and Enchant Item), `mastery_books` (four for the Spell of Mastery), `skill_books` (casting skill grows only once there is a book) and `SkillGainPercent -50` (half the rate); the Tree of Knowledge is known from the start (`spell_library.retort_known`) and costs it nothing (`Condition::Spell`). The technologies are reforms with `retorts: [300]`: Conscription (388, `Stat::UnitCostPercent` as a wizard stat, read in `city_modifiers`) is in, all the others are spells too, offered by their prerequisites (`SpellDef::needs`, task 1208), with no effect yet: tasks 1209 to 1233 (and 1165, 1193). The setting `wizards.outlanders` (human 0 or 1, computer: how many) is applied by `f4x-newgame/src/outlander.rs` at the start of a game: the human keeps its retorts and loses its books and the spells of them, the computer's Outlanders are drawn among the wizards that hold none of the six retorts the Outlander `excludes`, and the last ones lose them if too few are left (the script's odds are task 1236). Not played with the AI yet (task 1234).
- The ready-made wizards are Warlord's own (`wizards.ini`, task 1191): Merlin, Druk'gyalpo, Tadodaho, Idris, Iansa, Freya, Kongming, Hadriex, Jafar, Ariel, Oberic, Tlaloc, Resheph and Grimhildr, 12 picks each at Warlord's pick costs; the portraits stay in Caster of Magic's order (the names in the mod's `text/en/name/wizard.ron`). The computer wizards of the levels that make one from nothing pick their retorts by `airetort.ini` (`scratch_wizards` in the mod's `rules.ron`, the primary retort 50 percent; `AICustomWizard.CAS` is task 1192).

What each retort still lacks is in tasks 1179 to 1190 (Procurator's whole effect, the Benefactor's visits by the calendar, the Tactician's sneak attack and spells, the Channeler's range while banished, the Charismatic's accepted offers, the Warlord's level limit, the retort spells, the reforms 1197, 1200; how they are shown, 1201). The help text of a retort (`help.ron`) still says what Caster of Magic's does.

## Deferred: decided after the first cut is played

Book picks, starting power and skill; the exclusive spells and reforms of the retorts (tasks 1179 to 1190); the spell lists of the five realms (about 400 sections in `spells.ini`); premade items; difficulty levels; rampaging lords and new summons; score.

## Order

1. Skeleton and art (1026), ability list (1027, done), item powers and unit abilities (1038 to 1045).
2. Buildings and economy: 1028 to 1032.
3. Races and units: 1033 to 1035.
4. Play it, then decide on the deferred part.

## Pictures and help (buildings, the spell)

`scripts/warlord_mod_art.py` (needs Pillow) copies the pictures into the gitignored `assets-local/` (the base's tree, since the base names them): Warlord's own unit and building pictures,
the Tree of Knowledge's (`ux207.png`, centred in an oval of the mirror's size), and Magic Market's and Amplifying Tower's from the
Caster of Magic DLC. Monument and Linking Towers have none in either: theirs come from Caster of Magic for Windows (its `Data/Building35_0.png` and `Building36_0.png`, `--windows`). Fortification has no picture anywhere:
its Warlord picture is a wall strip, and walls are drawn by their own code (task 1031). The help topics (`text/en/help/help.ron`,
our own words) say what the port does now, not what Warlord's manual says: keep them in step when a building gains an effect.


## Hero abilities, goblin abilities and the new heroes (as built)

- Hero abilities 149 to 175 (`abilities.ron`): data-driven through `hero_aura`, `rampage`, `charge` and `grants_by_level`; the side effects are in `Battle::field_bonus_for`. The combat die is a d100 (`combat_die`: a plus is `plus_sides` = 10 sides), so a percent bonus of Warlord is exact (`FieldBonus.hit_sides`, `block_sides`).
- Unit abilities 176 to 180: Goblin Horde (`horde`), Pox Host (`pox`), Night Vision (`night_vision`), Rage (`rage`) and Junk Repair (`repair`). The race that Horde and Pox tell "their own" by is the bearer's `UnitDef.race`, not a number written in code.
- Twelve new heroes, units 350 to 361 (templates in `heroes.ron`); the other versions disable them. The seven renamed heroes keep 343 to 349 and now have their own art (`scripts/warlord_mod_art.py --heroes`).

### Install Trap (as built, task 1120)

Spell 256 (`install_trap`, Arcane, `battle_effect` "install_trap", target none; Warlord's number is 283, `spells.ini`) is a unit's spell only: it is in `arcane_closed`
(no wizard researches it, no lair gives it) and a wizard's cast of it is refused (`SpellType::unit_only`). The unit sets a trap (`Battle::traps`, `battlemagic/trap.rs`)
on its own square; one side's trap per square. At the end of a side's turn (`BattleCommand::EndTurn`) each of its units on the ground (not flying, not bodiless)
that stands on an enemy trap and has no Trap Immunity (ability 186, `trap_immune`) springs it: the trap is used up and attacks the unit with
`trap.strength_per_move` dice for each of **its own** most moves (at least `least_strength`; `CombatEndTurn.CAS` reads the stepping unit's `SCombatMaxMoves`, the help text is
ambiguous), `hit_percent_more` more to hit (twice the normal chance), a blow that is not magical rolled against its defence (`process_attack`, one figure's worth).
A unit that lost hit points is trapped for `trapped_turns` turns of its side (`BattleUnit::trapped`): it has no moves and cannot act at the start of those turns; the count falls at the end
of each of its side's turns, before the traps spring (the script's order); the state ends with the battle. The trap shows to its owner only (`Battle::traps_seen_by`: the client draws
these, the AI reads these; a spell cast is public as in the original), so the enemy walks into it by chance; the cast line in the log reveals that a trap was set, not where.
The Huntress, the Ranger, the High Elf Rangers, the Gnoll Hunters and the Goblin Tricksters cast it (one charge, recharge 3, 5, 5, 7 and 2 turns); the Nomad Rangers do not cast it but are immune.
A hero's item spell takes the place of the spell its definition casts (`f4x-core` `battle/facts.rs`). A trapped unit is held (`is_held`), so it is lost if its side flees. Not done: a flier made to land by
a trap (`UnitCalc.CAS` takes its flight away) is not modelled, as a flier does not spring the trap.

### Budding and Reinforcement Unit (as built, task 1121)

Spells 257 to 260 (`budding_spearmen`, `_swordsmen`, `_hobgoblins`, `_arsonists`; Warlord's are 286 to 289) are unit spells like Install Trap: Arcane, in `arcane_closed`, refused to a wizard
(`SpellType::unit_only`), disabled in the original and community-patch versions. The effect is `Custom(name: "battle_effect", args: ["bud", "310"])`: the second argument is the number of the unit the
bud is (`SpellType::Bud`, `battlemagic/bud.rs`); the target is a free square of the caster's own half (the summoning rule). The Goblin Spearmen, Swordsmen, Hobgoblins and Arsonists (310, 311, 313, 319) have
the cast, one charge and no recharge. The bud (`BattleUnit::bud_of`) is a fresh unit of its kind that keeps what the host has for good: its enchantments (`Sheet::enchantments`) and the modifiers and abilities
its spells gave it, and none of its experience, items or hero abilities. It has the host's share of wounds, never more hit points than the host and at least one left (`bud_wounds`,
`TRANSFERDAMAGE` of `COSpell.CAS`). Reinforcement Unit (the mark that a unit serves for this battle only) is no stored flag: a unit made in the battle has no overland unit behind it (`BattleUnit::source` is `None`,
`is_reinforcement`), which is true of every creature a battle makes, and the Warboss's
horde does not count it (the help text says "not budding"; the script's count takes every goblin, task 1056 had counted all). Warlord's script also has a branch for a unit's own cast (a level 3 unit with a random
Chaos Channels mark) before the host-copy branch; it reads as a test leftover and is not followed. Not done: the transfer of Warp Creature and of Chaos Channels' marks of the host (the battle's own curses
are not part of the sheet), and the "Reinforcement Unit" line on the unit sheet, which has no flag to show it from.

### Sapping Wall (as built, task 1122)

Spell 261 (`sapping_wall`, Arcane, cost 100, `battle_effect` "sapping_wall", target a wall section; Warlord's number is 82, the slot of the original's Disrupt, whose script branch gives the blow) is a unit's spell only
(`arcane_closed`, `SpellType::unit_only`, disabled in the original and community-patch versions). Our Disrupt (81) is unchanged. The cast (`battlemagic/sapping.rs`) breaks the section as Disrupt does, then each active unit of
the side that did not cast it standing on the section takes one blow of `sapping.strength` dice at `hit_percent_more` more to hit (`battle.ron`), rolled against its defence, not magical. The Beastmen, High Men, Klackon, Orc and Xuanyuan
Engineers cast it (one charge). `EnterCombat.CAS`: when the city has walls (`BattleMap::has_city_walls`), each defender with no charges of its own (`UnitCasting::abilities` empty) gets one charge of it in `Battle::start`
(if the rules have the spell); a battle unit's charges do not outlive the battle, so nothing is taken away at its end. The AI (`ground_value`) values it as a wall breach for the attacker and `sap_share` of the worth of the enemies on the section.

### Zeal and Big Red Button (as built, task 1123)

Zeal (262; Warlord's 240) is a plain lasting enchantment in the data, two `GrantAbility` effects (First Strike, Negate First Strike), on a friendly unit; the High Men Inquisitors cast it (2 charges) and the Grand Inquisitor (9).
Big Red Button (263; Warlord's 294, `battle_effect` "big_red_button", target none) is a unit's spell like Install Trap: the unit can set it off only with `self_destruct.at_most_percent` of its hit points or fewer
(`TargetError::TooHealthy`), then every other active unit on its square or next to it, of either side, loses `damage_per_figure` hit points for each living figure, defence ignored, and the unit is destroyed
(`battlemagic/self_destruct.rs`; `COSpell.CAS` "Self-destruction protocol"). The Goblin Doom Wheels and the Goblin Midget Submarine cast it (one charge; Warlord's Aerial Support Drones wait for task 1158). The AI
does not set it off. Both are in `arcane_closed`. The other ten spells of the first plan are tasks 1144 to 1153.

### Tactical Retreat (as built, task 1124)

Spell 264 (`tactical_retreat`; Warlord's `STacticalRetreat` is 300, `battle_effect` "tactical_retreat", target none) is a unit's spell like Install Trap. A unit can use it when it is not the last active unit of its side
(`TargetError::LastStanding`) and has lost at least `retreat.at_least_lost_percent` of its hit points (`TooHealthy`; `UnitCalc.CAS` triggers at three quarters). It then leaves the field (`Status::Retreated`, event `Retreated`): out
of every attack and spell, not counted by the winner check. At the outcome (`Battle::outcome`) its side's victory makes it `Active` again, so it is back in the stack with the wounds and enchantments it had, and a defeat makes it
`Dead`. The script does this with a one-turn undead mark and 1000 damage; the result is the same. The Orc settlers cast it (one charge). The Orc units a city makes of the generic race are task 1156; the AI does not use it.
Submerge, Torpedo Missile and Gigantic Submerger are tasks 1154 and 1155.

### Children of the Mother (as built, task 1126, first part)

`BuildingDef::trained` lists `UnitGift`s: a change of a stat (`Modify`, with `needs`: only a unit whose own record has that stat above 0) or an ability (`Grant`) that every unit finished in a city with the
building starts with, for good (`World::give_trained_gifts` in `city/production.rs`, after the ore abilities). They are temporary effects of the unit (`TempKind::Modifier` now keeps the building it came from, `from`,
as the modifier's `Source::Building`). The Mother Fungus (61; `CreateUnit.CAS` "Mother Fungus", label 12) gives +1 to block (Warlord's +10 to defend), +2 melee, +2 ranged for a unit that has one, +100 percent `Stat::Charges`
and Poison Touch with +1 `Poison` (`Stat::Poison`, the strength of the poison touch, a stat of its own so a gaze is not stronger for it; the script's "poison +1, or 1 if it had none"). `Stat::Charges` is a new stat: `UnitView::unit_cast`
is the unit's own `cast` with its modifiers applied, and the battle takes the charges from it. A bud (`bud_of`) keeps the modifiers of buildings that have gifts, and its charges follow them (`COSpell.CAS`: "check if
original unit has Children of the Mother bonus"). A global enchantment of the unit's wizard gives gifts the same way (`SpellDef::trained`, the modifier's source is the spell), and `UnitGift::ByOre` counts the mineral veins in the city's range:
the Warlord version of Survival Instinct (spell 228, a `change` in the mod's `spells.ron`) gives `BlockPercent` as the script has it: 3 for a silver, 5 for a gold and 7 for a gem vein, the sum halved and rounded down (`divide: 2`; `CreateUnit.CAS` `7*gems/2 + 5*gold/2 + 3*silver/2`; the help text's 3, 5 and 7 percent are twice that, and the mod's help says the halves). `Stat::BlockPercent` is a percent more to block, in sides of the combat die (`battlemagic/field.rs`). A bud keeps the gifts of a spell too
(`COSpell.CAS`, "Guiled"). Focus Magic in Warlord also adds one `Charges` (`UnitCalc.CAS`); the script adds it to the unit's maximum after the Mother Fungus doubled it, here it is added before the doubling, so a
unit with both has one charge more than the script's. Archmage's Tutition is task 1164 (a reform of the Archmage retort).

### Spell charges (as built, task 1044)

`UnitDef::cast` (`spell`, `charges`, `recharge`) is Warlord's `Spellability`, `Spellcharges` and `Custom16`; the mod's `units.ron` has it on 48 units (names from `UNITS.INI`, matched to our units by race and stats, because the numbers differ from 300 on). A battle unit holds each spell it casts for no mana as an `AbilityCast` (`UnitCasting::abilities`: `max`, `left`, `recharge`, `counter`); a `casts_*` ability is the same with one charge, and a `cast` of the same spell replaces it. A spent charge comes back after `recharge` turns (the counter of `CombatEndTurn.CAS`: it runs while a charge is missing, one more turn gives the charge back). Units whose spell the game lacks (Warlord's unit-ability spells) have no `cast` yet: tasks 1120 to 1123. The units the game lacks (creatures, mercenaries): tasks 1157 to 1163; more charges from buildings: 1126; the display: 1127. Warlord's Blood Lust and Berserk are not our overland Blood Lust (251) and Death's Berserk (178, dropped by Warlord), so the Warmaster, Ogre Lords, Troll Medicinemen and War Chief wait for task 1123.

### Spell charges shown (as built, task 1127)

`Battle::unit_charges` (`battlemagic/unit_cast.rs`) tells for each spell a unit casts by charges the charges left, all of them, and the turns of the unit's side until a missing one is back
(`SpellCharge::back_in`: the counter and one more, as `UnitCasting::recharge` runs). The client shows it in the unit's spell box of the battle (`battle.charges_row`, and a spent spell as a grey row with
`battle.charges_spent_row`), in the unit's spell book (the charges in place of the cost, one symbol for each charge left, "Recharge: N turns" under it; a spent spell stays in the list, grey), and as lines of
the unit sheet in a battle and on the map (`battle.charges_line`, `battle.charges_line_back`, `battle.charges_all`, `battle.recharge`). The AI reads `legal_unit_casts`, which lists a spell while a charge is left and
keeps no memory of a spent one, so it casts again as soon as a charge is back (test `a_unit_casts_again_when_a_charge_has_come_back`).

## Unit costs (as built, task 1128)

`World::unit_cost_percent` (`city/production.rs`) is what `ProdCost.CAS` makes of a unit's cost, in percent. The cut is the sum of: the ores in the city's range with the Miner's Guild and Dwarves
(`CityEconomy::unit_cut`, which also takes the city's `UnitCostPercent` modifiers: Warlord's Hold now cuts 25, it did nothing before); the unit's own cuts (`UnitDef::cuts`: `Race` and `Building`, a negative
one makes it dearer: the ships and the two siege engines for High Men, Dwarves, Trolls, Rakhshasas and the Academy); the settlers' cut for each city the wizard owns (`settler_cut_per_city_percent`); and a
computer wizard's difficulty (`ai.unit_cost_cut_percent`: 10 on Master, 20 on Lunatic; also a row of the Custom screen). The cost is then held to `unit_cost_floor_percent` (Warlord 40, the
script's 60 off), or `unit_cost_floor_ai_percent` (20, the script's 80) for a wizard with a cut of its own. `UnitDef::ore_left` is the Crysx engine units (Doom Wheels, Midget Submarine): 60, 40 or 20
percent of the cost off by Crysx and Quork, outside the floor. Nothing costs less than `unit_cost_least_percent` (5, the script's 95 off). The script's unit numbers are Warlord's own; the rows use ours (Ballista 227, Fire Galley 260,
Doom Wheels 323, Midget Submarine 325). The ore's cut with `miners_guild_half_ore` (Warlord) adds up as the script does: the ore's cut, plus half of it for the Miner's Guild, plus all of it for Dwarves (2.5 times for both). Not done: the five
spells (Standardization, Conscription, Advanced Mining, Explosive Mining, Strategic Logistics) are task 1165, the Pleasantville option task 1166.

## What the scripts give a race (as built, task 1129)

Dwarf and Klackon workers (3 production each, `worker_production`) and the Dwarf taxes (150%, `tax_percent`) were in the data already. New: with `miners_guild_half_ore` (Warlord) the gold and mana of a mine
add up as the script has them (`EcoGold.CAS`, `EcoPower.CAS`): the mine's own yield, all of it again for Dwarves, half of it for the Miner's Guild (2.5 times for both; before, the Dwarf doubling was multiplied
by the guild's half: 3 times). `RaceDef::tax_cut_percent` is the Goblin tax avoidance: the race's cities lose half their taxes unless the owner's capital is of that race too (`RaceDef::tax_percent_for`); the player of a race
counts as having its capital in a city of its race (`capital_race` in `city/economy.rs`), so the Goblin player pays in full (the script's neutral player 0 pays the cut; we do not follow it). The task named `EcoUnrest.CAS` 143 as the same rule, but it is the list of raider races of Warlord's Hold: Goblin is now on the
`garrison_hall` races of the building. Not done: the script skips the Goblin cut in a city with a Necropolis (a city enchantment the game does not have).

## Two ranged attacks on one unit (as built, task 1130)

One rule for every version (`docs/combat.md`, "The two ranged attacks"). A unit has up to two ranged attacks: `Stat::Ranged`, a shot of a bow, a sling, a rock or a spell (it needs ammunition), and `Stat::Thrown`,
a thrown weapon, a breath or a gaze made first in melee (it needs none). The abilities 14, 19, 36, 45, 63 and 68 give the second kind (`AbilityDef::thrown_attack`), and every unit that had one of them in any
version now has its old `Ranged` as `Thrown` and no dummy ammunition. Warlord adds `Thrown` to 25 units that also shoot: Barbarian Bowmen and Shaman, Draconian Bowmen, Shaman and Magicians, Nomad Dervishes,
Horsebowmen, Cataphracts and Sipahis, Lizardman Javelineers, Gnoll Hunters, Draconian Monks and Disciples, Dwarven Arquebusiers, Musketeers and Steam Tank, Troll Rock Throwers, Barbarian Longships, Fire Galley,
Xuanyuan Autocrossbowmen and Dragon Ship, Hawkmen Sky Lantern and Harpies, Sagittarius and the Elementalist. The Elementalist has both its breaths (`Thrown` 14, `ThrownSecond` 8, task 1167). Follow-ups: the Chaos Lords, the Aether Lords and the
Aerial Support Drones get `Thrown` with their units (tasks 1161, 1160, 1158); the Dervish hero (task 1168).

## Poison apart from the special level (as built, task 1134)

Warlord's `UNITS.INI` has a number for the poison and one for each other special attack. The game now does too, in every version: `Stat::Poison` is the strength of the poison touch (every unit with the ability
has it, the loader checks the two go together), and `Stat::SpecialLevel` is the penalty of the gazes, touches and life steal and the level of Holy Bonus and Resist All. The poison units of all versions were
moved to `Poison` (the `SpecialLevel` stays where another special attack uses it). The Warlord mod gives the Sirens poison 3 and a special level of 2, the Poxbearers poison 5 and a level of 1. Follow-ups: the
Sirens' stoning touch (task 1169) and the Swarm Queen's Holy Bonus (task 1170).

## To Defend, the Dervish hero, the Sirens and the Swarm Queen (as built, tasks 1131, 1168 to 1170)

`ToDefend` of `UNITS.INI` is `Stat::BlockPercent` (task 1126's stat): 40 for the War Monk, Minotaurs, Golem, Stag Beetle, Dragon Turtle, Colossus, Sea Lord, Xuanyuan's War Monks and Immortals, 30 for the Ogre Lords and the
Goblin Warboss, 20 for the other goblin units (the summoned units that have it come with their tasks, 1158 to 1163). The Dervish hero has `Thrown` 1 and the thrown ability, as the Dervish unit. A zero in the script
means the unit has none (`Ranged=0`), so the Sirens' `StoningTouch=0` takes the stoning touch off them. The Swarm Queen has Holy Bonus at level 1.

## The racial changes of generic units (as built, task 1156)

A generic unit is one with no race (the catapult, ballista, trireme, galley, warship and fire galley); a settler is not one, the settlers are the race's own. `CreateUnit.CAS` "Convert generic units to racial units" gives the unit
the changes of the race of the city that builds it. They are data now: `RaceDef::generic_gifts`, a list of `GenericGift` (a `UnitGift`, and the units (`only`, `except`), unit kinds and stat it needs), given when the unit is
finished (`give_trained_gifts` in `city/production.rs`, with the source `Source::Race`). `UnitGift` has two more variants for it: `Revoke` (an ability taken away) and `Cast` (a spell the unit casts, with its charges; the
spell is a temporary effect `TempKind::Cast` and `UnitView::unit_cast` reads it when the unit has none of its own). The Warlord mod lists the 18 races' changes in `races.ron`: Barbarian forester, mountaineer and +1 to hit;
Beastmen +1 attack and hit point; Dark Elf +2 resistance and a drow bolt for the rock or arrow of ranged units, and the catapult trades its shot for a Fireball of 4 charges; Draconian +1 resistance; Dwarf mountaineer, +3
defence, +2 resistance; Gnoll +2 attack, +1 move; Halfling -1 attack and Lucky; High Elf forester, +1 to hit, +2 resistance; High Men -1 resistance; Klackon +2 defence; Lizardman -1 resistance, +1 hit point; Nomad +2 ammunition,
+3 resistance and +1 move for the machines; Orc a Tactical Retreat; Troll +3 attack, +3 hit points, +1 resistance; Xuanyuan -1 defence, +5 hit points; Rakhshasa forester, +1 defence, +1 move; Hawkmen mountaineer; Goblin -20%
attack and ranged attack, -10 to defend, +2 figures, -50% hit points. Follow-ups: the unit's own race (task 1171) and the Goblin rounding (task 1172).

## Starting levels of new units (as built, task 1030)

`CreateUnit.CAS` "Unit bonus as unit's veterancy" sets a new unit's level to 2 with a Barracks, 3 with a War College and 4 with an Altar of Battle, and none under Evil Presence. The game already did this by experience, not by level: `Stat::StartingXp` (a `Min` modifier of the building or city enchantment, `city_starting_xp`) is the experience the unit starts with, and the Warlord mod's `level_paths.ron` puts its levels 2, 3 and 4 at 30, 80 and 180, the same numbers the buildings give (Barracks 30, War College 80, Altar of Battle 180 in the mod's `spells.ron`). Evil Presence stops the training (`evil_presence_calm`). The test `a_unit_starts_at_the_level_its_city_trains_it_to` (`c9_warlord.rs`) builds a unit under each training building and checks its experience and that each building raises its level.

## Buildings in a battle (as built, task 1031)

A battle at a city starts from what its buildings say (`BuildingDef`, read by `World::battle_facts` and `Battle::from_facts`):

- `siege_spells`: the spells the city casts for its defender at the start. A battlefield enchantment (hook `battlefield`) is raised for the defender, and a wall (hook `wall`) is the city's. Altar of Storm: Call Lightning; Altar of the Sun: High Prayer; Sancta Basilica: True Light; Lava Smelter: Wall of Fire. Warlord has switched True Light off as a spell, but the Basilica raises its field all the same: a switched-off row is still the spell's data (`try_get`; the dispel and the sparing of units read it).
- `cover`: abilities the defenders have in a battle at the city (`SiegeCover`): `inside: true` only while a defender stands in the city area (Hillfort: Missile Immunity; Fortification: Large Shield, and Missile Immunity for a unit that has one already, `instead`); otherwise on every defender from the start (Undercity Hive Network: Merging). The inside ones are worked out when an attack meets the defender (`Battle::apply_city_cover`), since the unit moves.
- `ground` (task 1173, `CityGround`, laid by `BattleMap::lay_city_ground`): a `Ring` of `Cliff` or `Water` round the city area, one outside the other by `layer` (Hillfort's cliff is the first ring out from the walls, Fortification's moat the first, or the second where there is a Hillfort), whole except for its `gaps`: `Gate`, the square outside the gate, and `Opposite`, on the far side on the row that mirrors the gate's (`EnterCombat.CAS` and `UnitCalc.CAS` set the tiles at the same places; Fortification's bridges are the two gaps). `Inside` floods the city area, but not the square of the structure (Baray). Walkers cannot enter a cliff or the water. Fliers cross both, the non-corporeal cross both (`Mover::passes_rock`), swimmers and water walkers cross the water. The cliff is drawn with rocks (`Look::rocks`), the water with the sea's picture over the ground. Baray's defenders all walk on water (`cover`: Water Walking, the manual's "Amphibious"), and the ones inside the city area are immune to fire (script). The manual says the Hillfort's cliff has four ways in on each side; the script leaves one (its `CTrock` tile at the gate), and the script is what is built. Warlord's Ice Age turns the water to ice; the game has no Ice Age, so the water stays water.
- City Walls' +3 defence (+1 where the section has fallen) is the base game's (`wall_defence`, `city_defence` in `battle.ron`).

Not built, with a task each: the curses of the Witches' Convent and the Altar of the Moon 1174; Disrupt for the defenders 1175; Regeneration with a strength and the Tree of Life 1176.
