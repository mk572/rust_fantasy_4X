# Caster of Magic: what the mod is still missing

Audit of `mods/caster_of_magic` against the manual and the DOS Caster of Magic 6.08 program
(`reference/mom-classic/Master of Magic Caster of Magic DLC/`), done on 2026-12-15. It is a report:
nothing here has been fixed. "Ours" means the game with the mod loaded.

**Fixed since:** the ores' gold, power, unit discounts and outpost growth, Orihalcon ore and its
armor, where the ores lie (the program's Fair mineral setting), mountain and chaos node production,
and the Lizardmen Settlers' movement (2). The Thief's Charmed and Lucky, the Ranger's Poison Immunity and the Death Lord's spells (the program's
Necromancer: Animate Dead, Black Sleep, Gate of Hades, Zombies). Nature's Eye adds 4 research (the manual says so). The fortress gives 1.5 power a book, 3 for each book beyond eight, and nothing for Myrror (`fortress_half_per_book` and two more fields of `rules.ron`, `myrror_fortress_power` of `rules_settings.ron`). The fortress throws a bolt at a random enemy at the start of each of the first 3 + skill / 20 turns of a fight there, (18 + skill / 8) / 2 strong, 60 at most (`fields.fortress_lightning` of `battle.ron`; a computer wizard's bolt is also times difficulty / 2 before the cap, `computer_divide`; the bolt is armor piercing Nature lightning like Call Lightning's, which is a guess). The item powers' costs, item types and book counts are those of the program's `ITEMPOW.LBX` (three powers fit no type and come only on found items: Movement 4, Resistance 5 and 6). Summoning Circle costs nothing to cast (the loader allows a spell cost of 0). A hero in the fortress adds 1/6 of its mana, not half (`hero_fortress_share`). The heroes' casting skills and spell points are the program's: skill × (level + 2) plus a base of the hero's own (`mana_base` in `heroes.ron`, `hero_mana_*` in `rules.ron`). Then the buildings and city income: the tax table and
the tax income (a gold each citizen and half the original's rate), the Dwarves' taxes (+50%, not
double), Halfling research, Beastmen power, the unrest between the races (`TERRSTAT.LBX`), the
Cathedral's Nightshade bonus (and Nightshade needing an Alchemists' Guild), the Colosseum's fame,
the Amplifying Tower's casting skill, the Sawmill, Forester's Guild and Miner's Guild terrain
requirements, the Barracks and Stables of Halflings (their Bowmen are never built) and the Stables of
Lizardmen, and the Miners' Guild adding half to iron and
coal.

## City rules seen in the program, not done

- Famine: the program's `City_Rebel_Count` no longer adds the 25 percent unrest (the Official Release's does); the mod's spell 188 drops that effect (task 1075).
- Checked, no gap found: the program's city routines (`CITYCALC.c`) read Omniscient's Life books for gold and its Death books for production with the manual's numbers (16 first, 3.5 beyond), Cult Leader for the religious power, and Life Force and Enlightenment for +1 power and +2 research a citizen; ours has all of them in the base. Not found there: Omniscient's power (Chaos books) and research (Sorcery books); ours gives them as the manual says, the program may apply them elsewhere. The player record's bytes 0x482 to 0x499 are the global enchantments (`MOM_DAT.h`), not retorts.

Still open from that work:

- Done (task 1060): the Poor and Rich mineral settings, the Dry and Wet climate setting and the
  extra adamantium on Myrror, from `MAGIC.EXE` (`Place_Minerals` and the climate routines of its
  map overlay). Not done: the program also turns a grassland or forest square it puts a mineral on
  into hills, mountains, forest or swamp, and Dry lowers a limit in its capital placement.
- Checked, no gap: the program's new-ore event (`New_Mineral_Event`) never picks Orihalcon either (coal one time in four, else silver, gold, gems or mithril, on a hill or mountain square). What it changed is the square it needs (no mineral, wild game or nightshade on it, as ours needs no feature) and 120 tries, not 100.

It is **not a complete list of differences**, see [Not checked](#not-checked).

## Found while checking the program

- **Checked, no gap:** Blademaster gives +1 to hit for each 3 levels and Super Blademaster for each 2 (the mod's `per_level` has them). Lucky adds +1 to hit, block and resistance once, however it is granted (the program keeps a flag to count it once; ours counts the ability once).


## Checked against the program (task 1060)

- **Done, Apprentice, Angel and Djinn mana:** the program's `Apply_Enchantment_And_Mutation_Effects` has a
  small table of unit types with their own caster mana: Apprentices 14, Angel 24, Djinn 35 (the manual
  says so too). Every other caster has 20 or 40 by its flags; a unit with both flags has 20, ours
  took the larger. A unit states it as the stat `CasterMana` (`docs/rules-framework.md`).
- **Done, Golem's Resist Elements:** the program's `Battle_Unit_Regular_Stats` puts the Resist Elements
  enchantment on every Dwarven Golem (type 81). Ours: a new ability, `resist_elements` (148), with the
  spell's effect (+4 in this mod), on the Golem. Not the same as the spell: a Golem that is also under
  the spell gets the bonus twice, the program's flag counts once.
- **Done, Astrologer:** the program adds `turn / 6` to each node's power (`Players_Update_Magic_Power`),
  after the conjunctions and doublings: one power for every 6 turns, not two (the manual's text says
  two). Ours was two every 12 turns; it is one every 6 (`node_power_per_step`, `node_power_step`).
- **Done, Golden One's Noble and Ranger's Lucky:** the program's hero table (`_hero_premade_table`
  in `MAGIC.EXE`) gives the Ranger and the Golden One no ability of their own. Lucky, Charmed and
  Noble are among the 23 random picks that every hero draws (the Thief's row has Charmed and Lucky, another hero's row Noble). Ours gave them as fixed, from the manual; the mod's rows
  no longer do.
- **Done, node power and the levels (task 1076):** the program's node power is
  `(power + 8) * (level + 2) / 4` (the guarded node's 3 is `guardian_node_power`), over five levels of
  magic power (Min, Low, Fair, High, Max) and five of land size (Tiny, Small, Fair, Large, Huge; the
  landmass loop asks for 150, 250, 400, 550 and 700 squares of a plane's 2400). Ours: `magic_levels`,
  `node.power_add` and `land_sizes` (`docs/modding.md`, "Levels of the magic power and land size").
  Not done: the lair budgets (task 1080).
- **Difficulty levels (task 1079):** seven (Easy, Normal, Fair, Advanced, Expert, Master, Lunatic; the
  new game starts at Normal, as the DLC does), read from the program. `WIZARDS.EXE` data segment
  0x1FEA: the table of eight words a level (growth, the computer wizards' overland spell cost, production,
  gold, power, research, food, upkeep; the original's outpost growth is gone); the score percent is
  50, 100, 120, 150, 175, 200, 250 (overlay 107 near 0xa8c); the raiders are `(level + 2) / 8` of the
  troops, not `/ 6` (`Make_Raiders`); the events' pressure is 50, 66, 75, 80 and then 100 (`Determine_Event`);
  a fled battle is safe for the human on Easy only. `MAGIC.EXE`: the human starts with `(8 - level) * 20` gold; a
  computer wizard with 0, 120, 140, 250, 500, 700 and 900 gold and a quarter of it in mana (overlay 56); its
  picks are `max(12, 8 + level)`; the lair monster budget is halved on Easy and the same on every other level, the
  lair treasure follows no level (overlay 51). Not in the engine yet (task 1081): the computer wizards'
  overland spell cost (100, 80, 80, 66, 50, 50, 40 percent), the fortress lightning, hero experience and the
  conquest destruction by level; the DLC's own way of making the computer wizards (no erasure dice, no
  consolidation, no Myrran rule; the levels say none); its monster and raider clocks, which are not
  `monster_clock_base - step * level` (`Make_Monsters` adds `Random(3) - 1 + level` to a counter that has to
  pass a number of the land size and the turn); the computer wizards' extra swordsmen; the outpost growth
  (a quarter chance a level above Easy of one to three more).
- **Checked, no gap:**
  - Legendary: (level + 1) * 5 fame, Super Legendary (level + 1) * 7.5; the help text's 3 is stale.
  - Huntress without Web: the manual's change log removes it ("Removed Web Spell from Huntress hero").
  - The Nomads' road bonus is +50 percent trade before the cap (`City_Gold_Production`): `trade_percent` of the race.
- **Found, not done:**
  - Zombies have -1 to block in a battle (`Battle_Unit_Regular_Stats`); ours has no such stat.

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

- Treasure sites, diplomacy, the computer players and difficulty: known to be missing as whole (task 1078)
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
