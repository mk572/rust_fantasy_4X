# Caster of Magic: what the mod is still missing

Audit of `mods/caster_of_magic` against the manual and the DOS Caster of Magic 6.08 program
(`reference/mom-classic/Master of Magic Caster of Magic DLC/`), done on 2026-12-15. It is a report:
nothing here has been fixed. "Ours" means the game with the mod loaded.

**Fixed since:** the ores' gold, power, unit discounts and outpost growth, Orihalcon ore and its
armor, where the ores lie (the program's Fair mineral setting), mountain and chaos node production,
and the Lizardmen Settlers' movement (2). The Thief's Charmed and Lucky, the Ranger's Poison Immunity and the Death Lord's spells (the program's
Necromancer: Animate Dead, Black Sleep, Gate of Hades, Zombies). Nature's Eye adds 4 research (the manual says so). The fortress gives 1.5 power a book, 3 for each book beyond eight, and nothing for Myrror (`fortress_half_per_book` and two more fields of `rules.ron`, `myrror_fortress_power` of `rules_settings.ron`). A hero in the fortress adds 1/6 of its mana, not half (`hero_fortress_share`). Then the buildings and city income: the tax table and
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
| Hero spell points | (level + 2) × skill, plus a base value per hero | original formula |
| Hero casting skill values | see below | original values |
| Fortress lightning | see below | missing |
| Item bonuses per item type | different limits (`ITEMPOW.LBX`) | original's |
| Summoning Circle | cost 0 | cost 50 (the loader refuses a spell cost of 0, so it stays) |

### Fortress lightning

Each fortress throws a lightning bolt at a random enemy every combat turn:

- strength: (18 + skill / 8) / 2, at most 60; for a computer wizard it is scaled by
  difficulty / 2 before the limit;
- for the first 3 + skill / 20 combat turns.

### Hero casting skill values

| Hero | Program | Ours |
|---|---|---|
| Sage | 7 | 3 |
| Beastmaster, Beast Hunter | 4 | 1 |
| Bard | 3 | 1 |
| Healer | 5 | 2 |
| Druid | 5 | 2 |
| Spellsword | 6 | 2 |
| Magician | 6 | 4 |
| Wind Mage | 5 | 2 |
| Ranger | 5 | 2 |
| Witch | 5 | 3 |
| Golden One | 5 | 2 |
| Warlock | 8 | 4 |
| Unknown | 6 | 3 |
| Illusionist | 14 | 6 |
| Swordsman, Templar | 5 | 2 |
| Priestess | 8 | 4 |
| Elven Archer, Arcane Archer | 7 | 3 |
| Necromancer, Death Lord | 10 | 5 |
| Chaos Warrior | 7 | 3 |
| Chosen | 5 | 2 |

## Found while checking the program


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
