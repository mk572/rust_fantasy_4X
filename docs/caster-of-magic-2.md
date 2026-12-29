# Caster of Magic II

`mods/caster_of_magic_2` follows Caster of Magic for Windows, 1.5.12; `mods/caster_of_magic` follows the DOS mod, 6.08.
Both are version mods (`modding.md`) and neither is laid on the other: a change to a rule both games have is made in both.

Sources, not in the repository: `reference/CoMWin1512/` (the newest tables of units, spells, difficulty and `MODDING.INI`,
and the program's source), and `reference/com-windows/Master of Magic Caster Windows/Data/` for the tables the first lacks.

## Only in II

- **Offers** (`offer` in `rules.ron`): from January 1502, with the chances and sizes of `Game.pas`; Famous gives 30 fame and
  sure offers in its months. In I, Famous gives 10 fame, merchants come twice and mercenaries four times as often, and
  heroes appear from turn 30.
- **Land**: a river mouth gives 2.5 food, a volcano 7% production to its owner; minerals are rolled in blocks (`ore_blocks`),
  and a start is judged by food and minerals. In I, a volcano gives no production and minerals follow the program's table.
- **Eternal Night** weakens every other wizard's units; in I only enemy units.
- The calendar begins in 1500.
- **Spells**: casting cost, research cost and rarity are those of `spells.ini`, of the spells both games have.
- **Units**: numbers, upkeep, sight, abilities, requirements and the price for a lair's budget (`lair_cost`) are those of
  `UNITS.INI`; the settlers are those of `settler.CAS` (1 gold, no food, and what their race adds). Halfling Bowmen can be
  built, the Thief and the Assassin have Stealth, and many heroes and creatures negate first strike.
- **Buildings**: the Amplifying Tower is cheaper and adds to the casting skill on the map only; the Linking Towers need a
  Library and a Monument and stand beside it. "Replaces" in the Windows table only hides the older building: it still
  works and still costs its upkeep, so no row of II replaces another.
- **Races**: outposts of Dark Elves grow faster, those of Draconians slower; neutral Klackon cities have no Library and
  neutral Troll cities a Smithy.
- **Items**: the 250 premade items of `ITEMS.INI` with their pictures; powers with the prices, types and books of
  `itempow.ini`. The table has five powers more than ours had (Recharge, Egoism, Dark Force, Amplifier, Stealth; in the base
  now) and lacks fifteen. An item's value is the sum of its type, powers and charges. Making it costs, and the anvil counts,
  a curve over that (`worth_curve`): 500 becomes 250, 1500 stays, 3000 becomes 4000.
- **Found items** (`item.rolled`): half are premade, the others get powers drawn by their chances (`draws`, other ones before
  turn 100 and for a dear item) until they are worth three quarters of what was asked. Doom and To Hit shut each other
  out (`clashes`). A merchant's item is worth 12 a turn, after turn 120 1000 to 4000, leaning to the lower end.
- **Lairs**: budgets, guards, treasure and vials are drawn as Warlord's are (`warlord.md`), with II's own numbers; 9 towers,
  14 nodes, 10 hard and 26 easy lairs at 60 by 40, three of the easy ones near each wizard's city. A Hydra is
  the dearer guard half as often as others (`kept_percent`), and a Floating Island guards nothing.
- **Difficulty**: nine levels, Beginner to Phantasm, with the figures of `difficulty.ini`; I has seven of its own. On
  Beginner and Easy lairs have half the guards and twice their worth in treasure, from Expert the computer wizards start
  with 1 to 5 swordsmen more, and from Lunatic with 1 and 2 picks more. The human's cities are the same on every level,
  other than in Warlord. A computer wizard's fortress bolt grows with the level (`computer_percent`, `FortLig.CAS`).
- **Neutral cities**: one in five is big from Normal, all have a citizen more from Normal to Advanced, and the garrison
  is of one kind, the dearest shooter the city can train.
- **Monsters and raiders**: each wizard has a clock of monsters (`monster_clock_each`), from turn 28; raiders come from 25.
- **What Windows added**: 22 spells (Planetary Mastery to Discipline), the Vampire, the Phoenix, the Monument and the Linking
  Towers. Their rows, names, help and pictures are in the base, with Warlord's values, and I, the original and the community
  patch switch them off. II changes them to its own values and names: Philosopher's Stone (617, Warlord's Magic Perimeter),
  Fate Mastery (619, Dance of Death), Call the Wild (623, Nature Embrace), Blazing Eyes (627, Chaos Embrace), Destiny (629,
  Apotheosis), Mislead (630, Liability), Vampire (631, Vampire Lord).
- **Wind Mastery** lets all units of its wizard fly, 1 further; when it ends they hover until they reach land
  (`hovers_after`). Warlord has the same spell. The program lets such a unit fly on the map and walk on water in battle; ours
  walks on water in both.
- **Roads** take a whole move whatever the land, on both planes and for who flies too (`step`); in I an enchanted road and
  Myrror's take half a move. Engineers need 2 turns on easy land and 5 on mountains (`RoadBuildingSpeed`).
- **Events**: one ends from its sixth turn on, by 3 percent more each turn (`end_chance`), and pirates take 30 to 79
  percent. What the moons and conjunctions do while they last is in `running` and `spell_prices`: nodes and temples are left
  alone, units, cities and spells change. Gifts come from turn 80, plagues from 100, rebellions from 120.
- **Battlefields** are laid out as in `CombatTerrain.pas` with the numbers of `[CombatTerrain]` (`scenery.lands` in `battle.ron`):
  dense woods with clearings, bands of woods on hills, half a swamp wet, bare grassland and desert, and on mountains and at Chaos
  nodes blocks of peaks that stop fliers too. Its field has 29 by 29 squares; ours gets as many blocks for its own size.
- **Mystic Surge** draws from II's own list (`SpellMysticSurge.CAS`, `mystic_surge` in `battle.ron`): fine weapons, orihalcon and a
  breath of fire stay after the battle, a warped resistance and what Animate Dead gives do not. The bonuses to a wizard's dispels add
  up (`DPower.CAS`, `dispel_bonuses_add`): a Runemaster with AEther Binding dispels three times as strongly, in I four times.
- **Wizards**: each book beyond eight takes 5% off the price and 8% off the length of research in its realm (`book_research`);
  the fortress gives 10 power and 1.5 for each book of a realm with four or more; skill starts at 10 and the square of those
  books; all that was spent on research shortens the Spell of Mastery. A Conjurer's research takes 75%, a Specialist's 88%.
- **Planes**: most wizards start on the plane of the human (`scratch_wizards.myrran`, `MinimalMyrranWizards`), as in Warlord.
- **Power Link** fills a pool (`power_link.pool`): 7500 at most, and 34% of it is power each turn. Warlord's holds 5000 and
  is lost with the link.
- **Land**: Gaia's Blessing makes forest of volcanoes and swamps, corruption never fades by itself, and there are a volcanic and
  a frozen climate as in Warlord.
- **Heroes** are those of `herodata.ini`. The six that Caster of Magic remakes are heroes of their own, and the originals are
  off, as in I: Beast Hunter (Beastmaster), Orc Archer (Orc Warrior), Spellsword (Warrior Mage), Templar (Swordsman), Arcane
  Archer (Elven Archer), Death Lord (Necromancer). The Huntress shoots (Powershot), and no hero but the Chosen needs a book
  of its realm. Drawn abilities: Capacity goes to who shoots magic, skill to who casts.
- **Library**: what the books open and how many spells are sure (`spell_library`), from `spells.ini`; I has the table of its
  manual, which gives fewer sure ones. An Artificer knows Enchant Item only.
- **Upkeep** of enchantments is that of `upkeep.ini`.
- **Tree of Knowledge** opens the Armorer's Guild, the Fantastic Stable and the Linking Towers, as in Warlord.

## Still to do

II started as a copy of I. What is not named above has not been compared with the Windows game and is still the DOS value.

- **Spell effects** that are in the program (`Combat.pas`, `Overland.pas`) have been compared only where this page names them; II's
  scripts of spells and units (`OLSpell.CAS`, `COSpell.CAS`, `UnitCalc*.CAS`) are empty.
- **Not built**, in Warlord neither: the retiring of weak wizards. Stroke of Genius finishes a spell here; the program adds the average cost of the spells on
  offer, up to 9999, to the research.
- **Monster Invasion and Raising Island** (`events.invasion`, `events.island` in `rules.ron`, Warlord too). The program means an
  invasion to come within three squares of a wizard's city but mixes up the coordinates it measures with; ours measures
  right. Its monsters choose their goal as all roaming monsters here do, the program's go for the wizard they came to.
- **Otherwise by design**: the program halves the growth of neutral cities and ends it by level; ours grow like a wizard's,
  because the race players play like wizards. Compared and found alike: taxes, ready-made wizards, city growth, unrest between races, retorts, events, terrain, minerals, heroes, libraries and upkeep.
- **The numbers of `MODDING.INI`** were compared one by one, for II and Warlord each with its own value (`battle.ron`, `rules.ron`,
  `spells.ron`, `abilities.ron`). What needed a rule of its own is a setting only these two mods switch on: the growing penalty
  of a far shot (`to_hit.far`), the reserve of Counter Magic and of the nodes, the tearing of a web (`web_burn`), poison's
  modifier, experience and fame by the cost of the fallen (`renown.by_cost`), towers under a pact. I (DOS) keeps its own.
  Left as it is: Warlord's cheaper research counts from the sixth book, as its help says; the program looks for nine books
  first (`EffectiveRPCost`), and then counts from the sixth.
- **Score options**: the 29 of `Scoring.ini` with its order and scores, and Warlord's Savage Lairs (88). What is left out or
  differs is in `warlord-parity.md`, "Score options". II's own: Everything Nice bans 13 spells, Inverted Worlds weakens the tower
  guards to 80%, Race to the Unknown puts fewer picks on the other plane.

- **Call the Wild**: the parties of the nodes are those of `Neutrals.pas` (`node_party` in `rules.ron`), as in Warlord.

## Found on the way

- `ITEMS.INI` spells three powers otherwise than `itempow.ini` ("Lion Heart" in II, "Divine Protect" and "Pathfinding" in
  Warlord), so the program leaves them out of 13 and 27 items. We give the items what the file means.
- Pathfinding on an item rested on a spell that I, II and Warlord switch off, so the power and nine items were missing
  without a word. The power gives the ability itself there.
- An item's life steal is a save at -2 in all three mods (`given_life_steal_penalty`).

- In I: three easy lairs near the human's start (its manual) are missing; only Warlord has them (`start_lairs`).
- An enchantment on a unit that was cast on the map resists a dispel with its price there, in every version and in the original
  (`Spells131.c` of ReMoM); before December 2026 ours used the price in battle, and a mod that changed a price kept the old
  resistance.
