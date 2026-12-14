# The Warlord mod

`mods/warlord` follows Caster of Magic for Windows: Warlord, version 1.5.12.9 (by Suppanut, on Seravy's Caster of Magic for Windows).

## Decisions (14 December 2026)

- **Standalone** over the base game; it does not require `caster_of_magic`. Rows that match are copied from it.
- **First cut:** economy, races, units. Magic, items and the world are decided after that has been played.
- **One-time importer** for the tables. It is not kept; afterwards the files are edited by hand.
- **Adds, never replaces:** what Warlord brings is new rows; where it has the same thing under the same name, the base row takes its values.
- **Our AI.** Warlord's AI scripts and `.ini` AI fields are not ported.
- **Left out for now:** the New Game+ options and the Outlander wizard (with its reforms and technology spells).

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
| Penalty on gold, food, production and power by distance from the fortress | Engine |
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

## Item powers

| Powers | State |
|---|---|
| Costs, item kinds, realms and books of the powers the game has; the Caster of Magic ones Warlord has too | in the mod |
| +1 to +6 Health, Zeal, Immolation, Insulation, Mystic Power, Nature Link | in the mod (task 1038) |
| Colossal Power, Sacred, Vampiric | task 1039 |
| Egoism, Dark Force, Amplifier, Recharge, Stealth (also on Invisibility), Healing Aura, Binder | task 1040 |
| Chaos Conduit, Plague Lord, Eye of Storm | task 1041 |

Powers of the base game that Warlord's table lacks (holy avenger, chaos, power drain, giant strength, righteousness, endurance, planar travel, +4 movement) stay. The table's `Artifact` column means that only Create Artifact adds the power (`artifact_only`); Enchant Item's limit of cost is lifted, so the column alone decides. Six powers have no item type at all (+5 and +6 Defense, +5 and +6 Resistance, Life Steal, Lionheart): neither spell adds them (`found_only`). The file says so of Life Steal ("disable"); for Lionheart, which the manual once priced for crafting, this is not confirmed in the game. +1 to +3 Health come from the manual's item costs and `itempow.ini`; their effect is in the program, taken to be the hit points they name.

## Unit and hero abilities the game lacks

Names as in `UNITS.INI` and the scripts. "Units" is the number of rows of `UNITS.INI` that carry it; 0 means a script gives it.

| Ability | Units | Task |
|---|---|---|
| Lightning Resistance | 18 | 1038 (done) |
| Stealth | 17 | 1042 |
| Bloodsucker | 9 | 1042 |
| Healing Aura | 2 | 1042 |
| Dark Force, Egoism, Amplifier | 2, 2, 6 | 1040 |
| Create Power | 12 | 1042 |
| Destruction, Death Touch, Exorcise with a value | 1, 1, 6 | 1042 |
| Goblin Horde, Mechanical Expert, Pox Host, Primal Lord, Night Vision | 0 | 1043 |
| Budding Clones, Install Trap, Sapping Wall, Construct Catapult, Submerge, Junk Repair, Reinforcement Unit, Tactical Retreat | 0 | 1044 |
| Spell charges on units (`Spellability`, `Spellcharges`) and their recharge | 96 | 1044 |
| Custom attributes (`Custom1`, `2`, `13`, `16`, `17`, `19`), Ignorepact | 1 to 51 | 1042: decode each from the scripts first |
| The 12 new heroes' abilities (`heroabil.ini` 24 to 37: Powershot, Rampage, the Chosen ones, Mechanical and Elemental Master, Irresistible Charge, the Wards, Chaos Boon, Death Ascension) | heroes | 1045 |

## Deferred: decided after the first cut is played

Book picks, starting power and skill; retorts and their exclusive spells; the spell lists of the five realms (about 400 sections in `spells.ini`); premade items; difficulty levels; rampaging lords and new summons; score.

## Order

1. Skeleton and art (1026), ability list (1027, done), item powers and unit abilities (1038 to 1045).
2. Buildings and economy: 1028 to 1032.
3. Races and units: 1033 to 1035.
4. Play it, then decide on the deferred part.
