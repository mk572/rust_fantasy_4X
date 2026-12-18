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
  The lair budgets are done (task 1080, below).
- **Checked, no gap:**
  - Legendary: (level + 1) * 5 fame, Super Legendary (level + 1) * 7.5; the help text's 3 is stale.
  - Huntress without Web: the manual's change log removes it ("Removed Web Spell from Huntress hero").
  - The Nomads' road bonus is +50 percent trade before the cap (`City_Gold_Production`): `trade_percent` of the race.
- **Found, not done:**
  - Zombies have -1 to block in a battle (`Battle_Unit_Regular_Stats`); ours has no such stat.

## Difficulty levels (tasks 1079, 1081, 1082)

Read from the DLC's programs (`WIZARDS.EXE`, `MAGIC.EXE`), which win over the manual's change log and
`Difficulty.ods` (they describe other versions: score 60, 100, 130 and so on, Normal production 90).

**Done (task 1079):** seven levels, Easy, Normal, Fair, Advanced, Expert, Master and Lunatic (ranks 0 to 6; a
new game starts at Normal, as the DLC does).

| What | Where in the program | Value by level |
|---|---|---|
| AI growth, production, gold, power, research, food, upkeep | `WIZARDS.EXE` data 0x1FEA, eight words a level | the table in `rules_settings.ron` of the mod |
| Score | `WIZARDS.EXE` overlay 107 near 0xa8c | 50, 100, 120, 150, 175, 200, 250 percent |
| Event pressure | `Determine_Event` (jump table) | 50, 66, 75, 80, then 100 percent |
| Raiders | `Make_Raiders` | `(level + 2) / 8` of the troops (the original's `level / 6`) |
| Safe flee | `Retreat_From_Combat` | the human on Easy only |
| Human's gold | `MAGIC.EXE` overlay 56 | `(8 - level) * 20`; no mana |
| Computer wizard's gold, mana | overlay 56, table at 0x2b0 | 0, 120, 140, 250, 500, 700, 900; mana a quarter of it |
| Computer wizard's picks | overlay 56 | `max(12, 8 + level)` |
| Lair monsters | overlay 51 near 0x3234 | halved on Easy, the same on every other level |
| Lair treasure | overlay 51 | none: the original's `loot * 4 / (level + 1)` is gone |

**Not done:**
- Done (task 1081): the table's second word, where the original had the outpost growth, is the computer
  wizards' overland spell cost (100, 80, 80, 66, 50, 50, 40 percent; Spell of Mastery and Return excepted),
  `ai.spell_cost_percent` and the spell's `ai_cost_exempt`.
- Done (task 1081): the outposts of a computer wizard grow by `100 + 10 * (level - 1)` percent where a
  human's by 100 (`WIZARDS.EXE` overlay 142 near 0x20c2; `outpost_growth_percent` 90 to 150, which the
  steady outpost formula adds to its percents as points instead of multiplying); the fortress lightning's
  strength was done before and its length is the level's share of a human's (0, 100, 100, 200, 300, 300, 300
  percent, overlay 133 near 0x4a0; `ai.lightning_turns_percent`); a computer wizard's heroes get `level / 2`
  times the experience of a battle (0 to 300 percent, overlay 123 near 0x124; `ai.hero_xp_percent`); what a
  wizard's conquest adds to the chance of a building's loss is 10, 20, 20, 28, 35, 40, 45 (overlay 123 near
  0x434; `world.conquest_toll_percent`; the monsters' keep the rules' own). Not copied: a floor of 30 for a
  computer wizard's figure in the outpost routine (overlay 142 near 0x210e), whose use is not clear.
- Done (task 1082, part 2), `WIZARDS.EXE` overlay 164 (`threat.clocks` of `rules.ron`, the mod's `rules.ron`):
  - Monsters' clock (`Make_Monsters`): it grows each turn by `Random(3) - 1 + rank` (the original: a roll of 1 to rank + 1)
    and goes off at 75 over the number of players in the game (`_num_players`: the human and the computer wizards; the
    first report called it the land size, which it is not; ours counts the wizards still living), not at 50 less 5 a
    rank. Before turn 32 the clock keeps its count (the original starts it again from nothing), so on the hardest levels
    the monsters come at turn 32 itself. More than three lairs must be intact, and the lairs of Life guards send monsters
    too. The budget is `(rank + 2) * (turn + rank - 24) + 16`, where the original's is two rolls of the rank times
    the turn over 5, with no cut on a land of the computer wizards only.
  - Raiders (`Make_Raiders`): the clock goes off at 20 (the original 30) and only from turn 26, keeping its count
    until then. The party is `(rank + 2) * troops / 8` (`raider_percent`), with no cut for a fortress city or for Myrror,
    and before turn 65 it is that times the turn over 65, at least one.
  - Not copied: a flag at data word `0xbdb2` that adds two to the party and sets the raider clock to 12 (what it
    stands for is not known). The routine at 0x467 of the overlay computes `((turn * 5 / 4 - 33) * rank / 2) + 60`, but
    its result is never read; the budget passed is the one above.
- Done (task 1061), `MAGIC.EXE` overlay 51 near 0x1164 (the capital's start) and `WIZARDS.EXE` overlay 77 near 0x1c5
  (a new outpost): the Official Release gives a capital a Smithy, a Barracks and a Builder's Hall; the program gives
  it a Smithy and a Sawmill (the Builder's Hall is set to "not built", the Barracks is left out), as the manual says.
  The mod's `buildings.ron` takes the `CapitalStart` tag off the Barracks and the Builder's Hall and puts it on the
  Sawmill, which every race can build, so the Halfling capital no longer holds a Barracks it cannot build. A new
  outpost starts with a Smithy in the program only (`outpost.buildings`, already in the mod).
- Done (task 1077): `Stat::ToBlock`, a unit's own to-block plus (Lucky and the spells add on top), set to -1 on the
  mod's Zombies.
- Done (task 1080), `MAGIC.EXE` overlay 51 near 0x2f43 to 0x3063 (`lairs.ron` of the mod, `node_tiles`):
  - The task's text was off: the land size (`3 * size + 3` hard sites, `20 + 4 * size` easy ones) only counts the
    sites, it is not a budget (the counts are task 1079's). What the program does to the budgets:
  - **Tower and sites** come from a table of five rows `(rolls, step, base)` read by the same routine (the original's
    switch of the budgets is nopped out): tower (58, 50, 1750), hard site on Arcanus (48, 50, 850) and on Myrror
    (70, 50, 850), easy site on Arcanus (40, 30, 100) and on Myrror (50, 30, 100). With `Random(n)` being 1 to n these
    are the manual's ranges (hard 900 to 3,250 and 900 to 4,350, easy 130 to 1,300 and 130 to 1,600); the tower comes to
    1,800 to 4,650 where the manual says 4,700. The mod's `lairs.ron` sets `tower_budget`, `strong_budget` and `weak_budget`.
  - **A node's budget** no longer reads the magic level or the power squared: `(3 + Random(3)) * (power - 0 on Arcanus,
    2 on Myrror) * 50` (the manual writes tiles - 3 and - 5; the program's code takes 0 and 2 off the node record's
    power, and the program wins). Ours: `LairRules::node_tiles` (`None` is the original's formula), set by the mod.
  - **The level** no longer scales a lair by `(difficulty + 1) / 4`; the budget is halved on Easy only (the mod's
    `lair_guard_percent` of 50 on Easy and 100 above, from task 1082).
  - Not read: the guard choice and the hoard of `Create_Lair` in the program (`lairs.ron` keeps the original's).
- Done (task 1082, part 1), `MAGIC.EXE` overlay 56 near 0x1164 and overlay 51 near 0x12ca (`ai.wizards.way`,
  `ai.extra_defenders`, `scratch_wizards` of `rules.ron`; the way is in `docs/game-settings.md` 4.8):
  - Easy and Normal take a random ready-made wizard as it is (`Ready`); from Fair on a wizard is made from nothing
    (`Scratch`): one realm of 7 to 10 books (24 percent) or two of 4 to 6, retorts by chances of the realms (the
    lead retort rises with the level: 34, 49, 64 percent), the rest of the picks on books or on a lottery, the
    portrait of the closest ready-made wizard. The Myrran count of the set is held to a table by the number of wizards.
  - The retorts' numbers in the program's lists are its own (Specialist 2, Tactician 3, Omniscient 4, Cult Leader 5,
    Guardian 6, Astrologer 11, Spellweaver 12); the content's are by `retorts.ron`.
  - A computer capital starts with `max(2, rank)` of the race's first defender (the human's 2): 0, 0, 0, 1, 2, 3, 4 more.
  - Not copied: the program restarts the whole set when one wizard comes out over its picks (ours makes that wizard
    again); the program's realm roll past the five realms at four retorts (see 4.8).

## Wrong in the first report

- **Dwarf taxes:** ours did not lack them, it doubled them.
- **Dark Rituals:** the program's version is in the mod as a spell of its own, "Dark Ritual" (237),
  beside the original's.
- **Retorts and buildings:** the program has 18 retorts, with Specialist, Tactician, Omniscient, Cult Leader, Guardian, Astrologer and Spellweaver in the slots of Chaos, Nature and Sorcery Mastery, Infernal and Divine Power, Mana Focusing and Node Mastery; and no Armory, Ship Yard or Temple (the Colosseum, Magic Market and Amplifying Tower have their slots). The mod switches the originals off (task 1113).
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

- Difficulty: covered by the section "Difficulty levels" above (tasks 1079, 1081, 1082). The computer players: the program replaced its AI wholesale (manual, "AI"), ours is its own design (`docs/design.md` section 8), so no routine of `AI*.c`/`CMBTAI.c` is copied; what is rule-like is settings already (the levels' bonuses, the way a wizard is made, extra defenders). What global enchantments cost a computer wizard (the manual says 40 percent more) is not in `Casting_Cost`, which has no term for the computer or the level; it was not found elsewhere (task 1100), so it stays unconfirmed and unset. Not copied on purpose: the AI's rules for buying production (10000 gold, a Sawmill, a Wizard's Guild or a Nightmare, or 12 times the cost).
- Checked, gaps filed (task 1078): diplomacy, tasks 1086 to 1093 (`Change_Relations*`, `Diplomacy_Propose_Treaty`, `Diplomacy_Test`, `Declare_War`, `Break_Treaties*`, `Diplomacy_Exchange_Spell`, `Diplomacy_Offer_Tribute`). Not decoded: `Diplomacy_Growth` (it moves a feeling toward a target every sixth turn by `(target - feeling +- 8) / 9`; the target is not read), `Modifier_Diplomacy_Adjustments`, the `G_DIPL_*` war rolls and `NPC_*` routines (the manual states their formulas; our AI does not use the original's rolls).
- Checked, gaps filed (task 1078): treasure sites, tasks 1084 and 1085 (`Lair_Generate_Treasure`, `EZ_SpecialTreasure`). The table row "Lair treasure" above is the level part only.
- Checked, gaps filed (task 1078): city growth, tasks 1094 and 1095. `City_Growth_Rate` and its siblings hold what the mod already has: the Granary (+5 size, no growth) and the Farmers' Market (+50 growth, no size) and the Housing formula (170, 8, 13, 13, 10, 40; `housing_formula`), the outposts (task 1081). Not copied on purpose: the neutral cities' own rules (size cap of level + 4 and growth of 3 at most in the program; `docs/design.md` section 8). The growth counter now fills at 1000 where the original's filled at 10, which our growth in people a turn already matches.
- Checked for spells (task 1078, partly): the overland and city spells whose changed routines are small. No gap: Meteor Storm spares its caster (`meteor_spares_own`), Warp Node shares power (`warp_node_share`), Crack's Call (the mod's `fissure_damage: Some((21, 5))` from task 1016 is the program's `max(21, 5 * figures)`, and `can_fall_in_fissure` spares the same units: flying, noncorporeal, Merging, which is bit 0x80 of the flag word; task 1096), Raise Volcano, Transmute, Stasis and Plane Shift. Gaps filed: tasks 1097 to 1099. The rest were read in task 1101: see "Spell routines (task 1101)" below.
- Checked, no gap (task 1078, 18 December 2026): events. The changed routines of `WIZARDS.EXE` (`Determine_Event`, `Event_Twiddle`, `Pick_Random_City`) hold exactly what `docs/events.md` lists for Caster of Magic: the pressure and the difficulty weights dropped (`event_pressure_percent`), the five-turn start, Marriage from turn 100 (Meteor stays at 150), the Rebellion tie, Piracy and Donation (5 x turn x Random(5)), the Gift, and Disjunction and Mana Short replaced by Stroke of Genius and AEther Flux. The rest of the byte changes are code moved by the compiler.

## Spell routines (task 1101)

Read on 18 December 2026 by diffing the changed routines of `WIZARDS.EXE` against `MAGIC.EXE` (capstone, 16-bit,
recursive descent from the routine's start, since the DLC patched by padding with NOPs and jumping to helpers in the
overlay's spare space). **The names of the research notes are one slot off in several overlays, so a routine is told
apart by its content** (the spell number it pushes, the strings, the structures it touches, ReMoM's source of the
same routine). Found so: the row `Cast_Corruption` of overlay 130 is Transmute (805 bytes: the DLC's two ore cycles,
silver, mithril, quork, iron and gold, adamantium, crysx, coal; gems stay; already in the mod's `features.ron`),
`Apply_Drain_Power` there is the Black Wind slot (spell 187: the DLC overwrote it with a helper that picks a random
known spell), `Cast_Earth_Lore` is Drain Power, `Cast_Change_Terrain` is a routine that teaches a spell to a wizard,
and the first row of overlay 133 (`Apply_Warp_Creature`) is Call Chaos's list of five effects.

No gap:

- **Drain Power:** the target loses 180 mana and a thirty-third of what it has left, and the caster gains that as
  skill; the mod has `drain: Some((180, 3))` (3 percent against 1/33, a difference of a point at most for a reserve
  of a few hundred).
- **Summon Hero:** the program's changes are the unit limit (1950 and 1980 for 950 and 980) and how the messages are
  shown. The call that picks the hero is the same in both programs.
- **Resurrection:** the program picks the dead hero by level plus a bonus of its type for a wizard run by the
  computer (the manual says so); a human chooses. Ours decides for itself, as it does for every AI choice.
- **Dispel difficulty** (`Calculate_Dispel_Difficulty`): strength times (2, plus 1 when the caster is a Specialist of
  the realm, plus 3 when a Runemaster) over 2; the Official Release doubled for each Mastery. The mod's
  `dispel_resist_percent` (Runemaster 150, Specialist 50) adds in the same way.
- **Raise Dead:** half the hit points back, a unit raised once only, and a creature until the battle ends
  (`raise_dead_health_percent`, `unhealable`, `surged`); not "not involved" units. Only the rounding differs (task 1103).
- **Word of Recall** (`Cast_Word_Of_Recall`, 18 bytes): a moved store. Corruption itself was not told apart from its
  neighbours in overlay 130 (task 1108); the three routines near it changed by 18, 22 and 25 bytes. The start of
  `Apply_Wrack` is replaced by a jump to new code, not read (task 1108).

Task 1108 read the rest (18 December 2026): Gate of Hades is the program's `Apply_Wrack` (the DLC put it in Wrack's
slot of the spell table; Dispelling Wave took Disenchant True's), Life Drain and Syphon Life share one routine, and Call
Lightning, a dispel of a square, Earth Lore and Spell Binding gave the settings `fields.call_lightning`,
`dispel_squares` and `earth_lore_shows_guards` of the mod; `Battle_Unit_Special_Stats` (task 1109) matched the content but for Vertigo's to-block; task 1110 priced a city's own Wall of Fire or Darkness at the overland difficulty in a dispel (`city_walls_resist_as_overland`) and found the end of `Cast_Spell_Overland` to be Fairy Ring (no gap); the confirmation box `Questionable_Spell_Cast` and Corruption (entry 12 of overlay 130) were read to the end: interface changes only (Planar Seal and Disjunction True gone from the checks; the map view is not put back after a Corruption), and entry 11, the routine with 805 changed bytes, is Transmute, whose cycle is the mod's. Nothing in the spell routines stays unread.

The mod's spell list follows the DLC's `SPELLDAT.LBX` (owner, 18 December 2026): the 41 spells of the Official Release whose names the DLC's table no longer holds (their slots went to the DLC's own spells, which are rows 215 and up here) are in the `disable` list of `mods/caster_of_magic/content/spells.ron`. The program's `Invisiblity` is only a respelling of Invisibility. Compared by name, so a spell the DLC kept under a new name would be listed wrongly: none is known. The units were compared with the program's unit table, which is in the data segment of `WIZARDS.EXE` (198 records of 36 bytes at file offset 169532, `struct s_UNIT_TYPE` of ReMoM; the name pointer is an offset from 169120; `scripts/exe_routines.py` does not read it yet). Per race, the DLC's table matches the mod's active units but for the Orc Warrior hero (Orc Archer in its place), the Basilisk (Great Lizard), the Draconian Shaman and Engineers (Saints), and the Gnoll, Halfling and Nomad Bowmen, and the five heroes Beast Hunter to Death Lord, which are not in the table; those are in the mod's `disable` list of `units.ron` now. Not decided: the program's table has fewer race Settlers than the mod (the DLC's slots for some races hold other units and a Settlers unit of race 14, the manual's single Settlers at 150), so the mod's race Settlers stay as they were.

Gaps filed: 1103 (a raised unit's hit points round up), 1104 (Animate Dead's targets), 1105 (Lycanthropy takes
enchantments off the unit), 1106 (+2 defence for the defenders of a walled city; `Calc_Battlefield_Bonuses`),
1107 (the to-defend bonus up to 15 defence; from the manual only). Not read, task 1108: `Battle_Unit_Special_Stats`,
the dispel and disenchant routines, Spell Binding, the overland casting routines, Life Drain, Warp Creature, Call
Lightning, Earth Lore's guards, Consecration.

## Differences kept on purpose

The mod removes nothing from the original game (`docs/modding.md`), so these stay, although Caster
of Magic drops or replaces them:

- Armory, Temple and Ship Yard (in the program the Amplifying Tower takes the Temple's place);
- Draconian Shaman and Engineers; Gnoll, Halfling and Nomad Bowmen; the Basilisk;
- several spells, retorts and item powers;
- the old heroes beside the new ones.

The settlers were put back to the original game's stats, with only the cost changed (and the
Lizardmen's movement, 2).
