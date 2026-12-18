# Caster of Magic: what the mod is still missing

Audit of `mods/caster_of_magic` against the manual and the DOS Caster of Magic 6.08 program
(`reference/mom-classic/Master of Magic Caster of Magic DLC/`), done on 2026-12-15. It is a report:
nothing here has been fixed. "Ours" means the game with the mod loaded.

**Fixed since:** the ores' gold, power, unit discounts and outpost growth, Orihalcon ore and its
armor, where the ores lie (the program's Fair mineral setting), mountain and chaos node production,
and the Lizardmen Settlers' movement (2). The Thief's Charmed and Lucky, the Ranger's Poison Immunity and the Death Lord's spells (the program's
Necromancer: Animate Dead, Black Sleep, Gate of Hades, Zombies). Nature's Eye adds 4 research (the manual says so). The fortress gives 1.5 power a book, 3 for each book beyond eight, and nothing for Myrror (`fortress_half_per_book` and two more fields of `rules.ron`, `myrror_fortress_power` of `rules_settings.ron`). The fortress throws a bolt at a random enemy at the start of each of the first 3 + skill / 20 turns of a fight there, (18 + skill / 8) / 2 strong, 60 at most (`fields.fortress_lightning` of `battle.ron`; a computer wizard's bolt is also times difficulty / 2 before the cap, `computer_divide`; the bolt is armor piercing Nature lightning like Call Lightning's, which is a guess). The item powers' costs, item types and book counts are those of the program's `ITEMPOW.LBX` (three powers fit no type and come only on found items: Movement 4, Resistance 5 and 6). A hero in the fortress adds 1/6 of its mana, not half (`hero_fortress_share`). The heroes' casting skills and spell points are the program's: skill × (level + 2) plus a base of the hero's own (`mana_base` in `heroes.ron`, `hero_mana_*` in `rules.ron`). Then the buildings and city income: the tax table and
the tax income (a gold each citizen and half the original's rate), the Dwarves' taxes (+50%, not
double), Halfling research, Beastmen power, the unrest between the races (`TERRSTAT.LBX`), the
Cathedral's Nightshade bonus (and Nightshade needing an Alchemists' Guild), the Colosseum's fame,
the Amplifying Tower's casting skill, the Sawmill, Forester's Guild and Miner's Guild terrain
requirements, the Barracks and Stables of Halflings (their Bowmen are never built) and the Stables of
Lizardmen, and the Miners' Guild adding half to iron and
coal.

## City rules seen in the program, not done

- Famine adds no unrest there (task 1075). Not verified: the manual says nothing of it, and a search of the program's `MAGIC.EXE`
  (capstone, 16-bit) did not find the unrest function in either the DLC's or the Official Release's file.
- Some retorts add to a city's taxes, power or research.

Still open from that work:

- The Poor and Rich mineral settings and the Climate setting do not exist. Neither does the
  program's extra chance of adamantium in Myrror's hills and mountains.
- The events that reveal a new ore never reveal Orihalcon.

It is **not a complete list of differences**, see [Not checked](#not-checked).

## Confirmed in the program's code or data tables

| Area | Program (CoM) | Ours |
|---|---|---|
| Summoning Circle | cost 0 | cost 50 (the loader refuses a spell cost of 0, so it stays) |

## Found while checking the program

- **Checked, no gap:** Blademaster gives +1 to hit for each 3 levels and Super Blademaster for each 2 (the mod's `per_level` has them). Lucky adds +1 to hit, block and resistance once, however it is granted (the program keeps a flag to count it once; ours counts the ability once).


## Not verified

- Huntress lacking Web and Golems lacking Resist Elements: from the manual. The program's unit and
  hero tables show neither, so they may not be real gaps.
- Apprentice mana (manual: 14, ours: 40): not found in the code.
- Astrologer: the manual says node power grows every 6 turns, ours every 12.
- Golden One's Noble and Ranger's Lucky: the manual lists them and ours has them, but the program's
  hero table does not show them.
- The nomad road bonus.
- Legendary fame per level: the help text says 3, the manual 5, ours 5.

## Wrong in the first report

- **Dwarf taxes:** ours did not lack them, it doubled them.
- **Dark Rituals:** the program's version is in the mod as a spell of its own, "Dark Ritual" (237),
  beside the original's.
- **Charmed:** the program still adds 30 resistance, as ours does. "Never fails a resistance roll"
  describes the effect in practice; there is nothing to fix.

## Matches the program

- Unit stats, costs and upkeep, unit abilities and unit building requirements (but see the Ranger
  above).
- Building costs and upkeep.
- Spell costs and research costs (but see Summoning Circle). Where the manual's research costs
  differ, the manual is out of date.
- Premade items.
- The gold, research, production and food bonuses of buildings.
- What the other races can build.

## Not checked

- Treasure sites, diplomacy, the computer players and difficulty: known to be missing as whole
  areas.
- Events, city growth and most individual spell effects.

## Differences kept on purpose

The mod removes nothing from the original game (`docs/modding.md`), so these stay, although Caster
of Magic drops or replaces them:

- Armory, Temple and Ship Yard (in the program the Amplifying Tower takes the Temple's place);
- Draconian Shaman and Engineers; Gnoll, Halfling and Nomad Bowmen; the Basilisk;
- several spells, retorts and item powers;
- the old heroes beside the new ones.

The settlers were put back to the original game's stats, with only the cost changed (and the
Lizardmen's movement, 2).
