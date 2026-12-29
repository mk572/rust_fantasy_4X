# The Warlord mod

`mods/warlord` follows Caster of Magic for Windows: Warlord 1.5.12.9. It is a version mod (`modding.md`): the
base content already holds Warlord's rows (`crates/f4x-def/content/`; pictures and music come from the player's copies through the setup program, `installer-design.md`
6.2, or `f4x-extract mod-art`), and the mod makes the game Warlord.

Sources, not in the repository: `reference/CoM2ModWarlord1.5.12.9.1/` (manual; `WARLORD/` `.ini` tables and
`.CAS` scripts; `CoMWin1511/` patch files). Where manual and tables differ, the tables win. Our own AI is used;
its scripts are not ported. Help topics describe what the game does, not what the manual says. The one-time
importer is gone: edit the files by hand.

## On top of Caster of Magic

The mod holds what `mods/caster_of_magic_2` holds (rules, lairs, battle numbers,
spells, retorts, ready-made wizards, heroes, items, minerals, terrain, experience, ability levers). A rule
added to Caster of Magic goes into Warlord too, unless Warlord's own tables say otherwise.

Warlord's own tables are kept: race units, ships and machines, buildings, races, item powers, neutral cities,
racial unrest, the spells' costs, research costs, rarities and attack strengths (`spells.ini`; an attack at 60%
to hit counts double, as ours hit at 30%), the Enchant Item limit, Invisibility giving Stealth, Exorcise by level and the Tree of
Knowledge. Units not in its `UNITS.INI` are off. All heroes have the numbers and
abilities of that file (compared 27 December 2026). Its Beastmaster, Warrior Mage, Swordsman and Necromancer are Caster of
Magic's separate heroes (Beast Hunter, Spellsword, Templar, Death Lord) with Warlord's numbers. Seven of its heroes are
heroes of their own with their own pictures (Master Engineer, Berserker, Centurion, Bronze Sentinel, Arcane Archer,
Everchosen, Avatar), plus twelve new ones; the other versions disable them. The eleven originals these stand for are off, so
Incarnation brings the Avatar. Heroes have equipment slots
from `herodata.ini` and no race.

## Difficulty

Nine levels, Beginner to Phantasm (`mods/warlord/content/rules_settings.ron`), as in Caster of Magic II; Caster of Magic I has seven of its own.

| From | What |
|---|---|
| `difficulty.ini` | the computer wizards' growth, casting cost, production, gold, power, research, upkeep, hero experience, fortress bolt turns, starting gold and mana; the human's gold; the ruin of a conquest; the score |
| `Eco*.CAS` | from Master the human's cities lose 10, 20 and 25% of gold, food, production and research; from Expert their citizens are unhappier; on Beginner and Easy each has 10 or 5 production more and the fortress 50 or 25 power. From Fair a computer wizard's city has 2 food more a level, its wizard 10% more casting skill on the map a level |
| `EcoGrowth.CAS` | outposts of computer wizards by level; from Fair the cities of a rival of the other plane grow faster (`myrran_growth`, `arcanian_growth`) |
| `ProdCost.CAS` | units 10, 20 and 30% cheaper for the computer from Master |
| `MODDING.INI`, `Neutrals.pas`, `Newgame.pas` | strength and dearest monster of a party of monsters, raiders, lairs (half more guards with a third less treasure for each on Beginner and Easy), extra defenders of computer capitals, picks, neutral city sizes |
| `TreaSpell.CAS` | how long lairs give no rare spells (`lairs.ron`, `young_game`) |

The settings of each are on the custom screen (`game-settings.md`). The mod's number of a level less 2 is its `rank`.

## Buildings

33 base buildings take Warlord's values and 29 are new (lists widened to four new races). Mercenary Camp is a
mark no race builds: its units come only as mercenaries. In: costs, upkeep, prerequisites, terrain, river and
coast, race lists, the economy scripts' yields; the Tree of Knowledge (an arcane spell without which 27
buildings cannot start); cost cuts for High Men and for the Warlord, Sage Master and Alchemy retorts;
Warlord's Hold; towers adding casting skill.

### Buildings in a battle
- `siege_spells`: cast for the defender at the start (Call Lightning, High Prayer, True Light, Wall of Fire).
- `cover`: abilities for defenders, some only inside the city area.
- `ground`: a ring of cliff or water round the city with gaps at the gate and opposite (Hillfort,
  Fortification), or flooding (Baray).
- `siege_curses`: each attacker may start the battle cursed, 4% for each of six curses at the Witches' Convent
  and 8% for each of six at the Altar of the Moon. Who is immune to a curse's damage types is spared.
- A city with the plague, or under Pestilence, defends itself sick (`fields.plague` in `battle.ron`,
  `plague_siege_spell` in `rules.ron`).

### The battle ground
`ground` in `battle.ron` (engine: `crates/f4x-battle/src/battle/land.rs`), from `EnterCombat.CAS`, `UnitCalc.CAS`
and `CombatEndTurn.CAS`. The base game and the Casters of Magic have no such rows, so nothing changes there.
- **`scenery.lands`**: how a field is laid out before anything changes it, as in Caster of Magic II (`caster-of-magic-2.md`), but
  with thinner woods (55%) and more rough rock in the mountains (35%). A Hillfort's cliffs stop fliers as peaks do.
- **`turns`**, once at the start, by the overland square: more rocks on hills, swamp by rivers and in wet
  climates, smog on volcanoes and Chaos nodes, sand and wasteland on corrupted land, and ice under an Ice Age
  (`freezes_land`), where a sea has floes and bergs and moats freeze, except those of the Ice Age's own wizard.
- **`shifts`:** at a Sorcery node swamp and water holes come and go each turn.
- **`hazards`**, for who ends its turn there: smog (poison and fire), corrupted ground (one point, or worse on a
  failed save; clergy are spared), and the woods of a Nature node, in which a unit may lose its way.
- **`home`:** Forester in woods, Mountaineer on rocks and Water Walking on ice or swamp give to-hit and defense.
- **`storms`:** in a wet climate Hurricane or Call Lightning may break over both sides.
- **`springs`:** the Water Elemental and the Elementalist heal and regain shots on wet ground.
- **`movement`:** woods, rocks, swamp and rivers cost more, except to units that know them.
- **Tactician** (`tactics` in `retorts.ron`): attackers surprise the defenders, who lose their first turn unless
  they are warned (a guarded node, a fortress, a Tactician of their own, a unit whose Primal power is above 10, Apotheosis);
  home ground is
  worth twice as much and gives First Strike and Negate First Strike.
- **Time Stop** (`stops_defenders`): defenders who fail a save at -6 stand in stasis when its wizard attacks.

The battle AI does not avoid harmful ground yet.

### The land of the world
From `OverlandEndTurn.CAS` and the engine's `Game.pas`, all in `rules.ron`:
- **Climates** (`climates`, by name): dry, normal, wet, volcanic (more hills and mountains, some of them volcanoes
  nobody owns) and frozen (tundra far from the poles, battles on ice as in an Ice Age).
- **`land_changes`**, for each square each turn: corrupted land goes to waste (3%), and in a volcanic climate or while
  anyone keeps Armageddon mountains break open (1%) and volcanoes cool (3%). Corruption no longer fades by itself.
- **`climate_curses`**: from turn 25 of a dry world, droughts come over wizards' cities in the desert and end again.
  Nature holds them, so nobody pays for them and anyone can dispel them.
- **`land_work`** of a city spell works its city's land: Gaia's Blessing also turns swamp to forest and tundra to swamp.

### A new game

The score options (`game-settings.md` section 5.4) stand in the place of the custom settings; which are built is in
`warlord-parity.md`.

- **Shared with Caster of Magic II** (`caster-of-magic-2.md`), because both run the same Windows program: how events end, their
  first turns and what they do while they last (`events.running`), the pool of Power Link (5000 here, lost with the link),
  fliers on roads, Gaia's Blessing on swamps, and research that shortens the Spell of Mastery. Warlord's own numbers: half
  a move along any road, 4 to 10 turns to build one, 3% off the price for each book beyond six and 6% more research for
  each beyond five; its moons still act on temples.
- **A last look at the computer wizards** (`scratch_wizards.finish` in `rules.ron`, `AICustomWizard.CAS`), from the level Advanced
  on: no Warlord of Death alone, no Cult Leader of Sorcery alone, no Conjurer of Life alone; nine or more books of one realm
  become one fewer and Specialist, and a Specialist of two realms is made again; a wizard of three or more realms often
  gives a book for Procurator. The script's last line takes its own "made again" back; here it counts, as its comments say.
- **The Artificer** can always research Create Artifact (`RetortDef::always_offered`), an Outlander too.
- **Who starts where** (`scratch_wizards.myrran` in `rules.ron`): most of the others start on the human's plane; with four
  others or more at least one starts on the other plane. Wizards are made Myrran or ordinary until that fits.
- **Starting spells** (`spell_library` in `rules_settings.ron`, from `spells.ini` `[SpellsInBooks]`): the numbers of spells
  known, researchable and chosen for 0 to 12 books are the mod's, with at most 10 books of a realm at creation. The uncommon (5
  books and more) and rare (10) spells a wizard chooses are sure to be researchable, not known; the uncommon ones are on offer
  at once from 8 books on (`offer_chosen_from`). A computer wizard gets the same numbers: its sure summoning spell is one of
  them (`ai_main_realm_counts`). Who chooses nothing gets the realm's default spells (`realms.ron`, `[DefaultPick...]`).
- **Lairs** (`lairs.ron`, `MODDING.INI`): budgets of towers, nodes, hard and easy sites; three easy lairs around every
  wizard's first city (`start_lairs`); no guard dearer than 300 where the budget is at most 1500 (`dear_guards`). What a creature takes of a
  budget is its `lair_cost` in `units.ron`, mostly half again to twice its cost.
- **Treasure** (`treasure_plan`, `[Treasure]`): not rolled lair by lair but handed out over the world. The picks of each plane
  (more the more wizards start there) become very rare spells, books and retorts outside of towers; then come so many rare spells, items,
  uncommon and common spells and prisoners, by the number of wizards, each into a lair whose guards are worth enough. What is left of a lair's worth is
  gold, mana or cheap items. Every tower has a spell. The three easy lairs at a wizard's city hold gold alone.
- **Vials** (`treasure_plan.vials`, `item.vials`): each plane has one, and one more for each of its picks, in lairs outside towers.
  A found vial teaches a random hero ability; some are found only early or late. It lies in the vault until it is put on a
  hero, who learns the ability, or has it doubled, and the vial is gone. A hero who could not use the ability cannot learn it.
- **Guards** (`guard_pairs`): two creatures of the realm and numbers of them are drawn until they are worth the budget, within
  2% or a little more where nothing fits. A tower has a creature dearer than 300. The `guard` of a creature in `units.ron`
  keeps it out of lairs or of cheap ones, or from standing alone (`AIFlags.INI`).
- **Counts** on a map of 60 by 40: 9 towers, 15 nodes on each plane, 14 hard and 26 easy sites.
- **Wild game** on 5% of the tundra, 15% in a volcanic climate, but for the 7 rows at each edge (`EnterGame.CAS`,
  `ore_blocks.tundra_game`).
- **Monsters and raiders** (`Neutrals.pas`, `threat.clocks`): raiders from turn 25, monsters from 28. Every wizard has a
  clock of monsters (`monster_clock_each`): it grows as before and goes off at 480 over one more than the wizard's cities, at three times that
  for a computer wizard; the party comes out of a lair within 4 squares of one of its cities, if there are at least three.
  Under Call the Wild a node of others within 8 squares of another's city stirs one turn in 30, with a budget of its own (`node_party`).

## City economy

In: racial unrest of 18 races, growth, farmer food, worker production, mana per citizen, food and unit upkeep,
distance penalty from the fortress, trade caps, ore and start rules (volcano production, ore blocks, start
food and ore limits), Dwarf and Klackon workers and taxes, Goblin tax avoidance (paid in full by the Goblin
player). Each neighbouring square held by an enemy at war (or by monsters, but not the guards of a lair) takes an eighth of a city's food and
gold and of the production its land adds (`siege_squares`). Nomad cities get food from their grassland, desert and tundra (their
herds), and a wizard who researches nothing gets half of the research as gold.

Read line by line against `Eco*.CAS` and `ProdCost.CAS`. The scripts count food in halves (a citizen eats 2, a soldier
1), so 2 of theirs are 1 of ours: Warlord's soldiers eat half a food each. What is particular to Warlord:

- **Food** (`food_with`): farmers bring half beyond the city's greatest size (`by_full_size`), not beyond its land's
  food; then the percents of the fields (Fertilizer), wild game, the percents of the land (Drought -25), the
  buildings, the percents of everything (Ice Age: 10, and 4 for each tundra square, once however many keep it).
  A siege takes its part first, then the distance, then the difficulty.
- **Squares** that two cities share count half (`CityCount::in_half_squares`, `UnitGift::ByOre`).
- **Size**: all of the land and the race is added up before it is rounded; Abundance's least size is that of the city.
- **Growth**: each percent works on what the others left (`growth_percents_multiply`); housing and festivities come
  after them. **Outposts** (`outpost.steady`) lose more the lower the roll, and a rival's gain at least 30 people.
- **Trade**: the Nomads' share comes on top of what the citizens allow (`race_trade_over_cap`).
- **Fortress**: 9 power, 1 a book and a quarter of the square of the books beyond six (`fortress_flat`,
  `fortress_square`). **Skill** starts at (10 + books of realms with four or more) squared, and 32 for each other book
  (`skill_start`); on the map a third of all books is taken off (`books_per_overland_skill_lost`).
- **Wall of Stone** (325) and **Mark of the Conqueror** raise a building and pay its upkeep (`keeps_up`).

**Unit costs** (`World::unit_cost_percent`): the ore cut, the unit's own `cuts`, a settler cut per city and a
computer difficulty cut, held to a floor (40%, or 20% for a wizard with a cut of its own), never below 5%.

## Races and units

Four new races: Xuanyuan, Rakhshasa, Goblin (Myrran) and Hawkmen, with their own settlers, pictures and
goblin specialists. What the settlers of a race have of their own is that of `settler.CAS`. A generic unit (catapult, ships) gets the building race's changes (`generic_gifts`)
and is of that race from then on (`generic_units_take_race`, `UnitView::unit_race`): it counts in the Goblins' horde and as a unit of the home race.
A race's own building, the Military Workshop, the Caravanserai and a starving city change newly trained units
(`CreateUnit.CAS`). New units start at levels 2 to 4 with Barracks, War College or Altar of Battle, by starting experience.
Children of the Mother and Survival Instinct give trained units lasting gifts (`trained`).

What a city gives its units (`CreateUnit.CAS`, `OverlandEndTurn.CAS`; tests in `c9_warlord_arms.rs`):

- Weapons and armor are made in one place, `Economy::city_arms`: an Alchemists' Guild or a Philosopher's Stone works the best ore in reach; a Lava Smelter, and a guild and a Stone together, each make it one ore finer (`BetterWeapons`). Beyond adamantium comes orihalcon armor (`armor_beyond_weapons`). With Strategic Logistic the ores of all the wizard's cities count, but the city still needs its own smith.
- At the start of each turn a Caravanserai gives the regular units in its city those arms (`arms_garrison`), and a Military Workshop its black powder (`trains_garrison`).
- Evil Presence keeps everything from new units but the gifts of their race and of the wizard's retorts, and Necropolis (`trains_in_evil`).
- Upgrade & Retrain gives serving units what the reforms give new ones, and Bloodlust to the undead with a Pneuma Reactor. With Strategic Logistic it adds the best arms of any city and the `retrains` lists of buildings, reforms and global enchantments. The abilities 219 to 223 note what a unit has had, so that nothing is given twice.
- Moves that count on the map alone (Caravan Logistic, the Nomads' Wayfaring) are an ability's `map_moves`.
- Under Doom Mastery (`every_change_under`) Chaos Channels and Chaos' Blessing give all three changes, heroes with one get the rest, and Warp Creature does all three harms.
- A volcano raised near a city of its caster draws a second time for a mineral (`volcano_near_city`). The script's own test for the city is turned round and can never hold; the game does what the help text says.
- The Midget Submarine is submerged at sea, without a body (also under Wraith Form, even one cast in the battle), or under Ruler of Underworld (ability 224). A submerged unit does not fly. Where it cannot submerge, its torpedo is a thrown attack of the same strength without ammunition (`shots_need_it`).
- Whispering Echo asks each enemy unit for two saves, to turn and then to be confused; the caster's `persuasion` (Charismatic, or a hero's Charmed) makes both harder, and Magic Immunity does not help. A Tree of Life halves what unrest is left for a wizard whose home race is the city's (`home_unrest_percent`).

A unit may have two ranged attacks (`combat.md`); Poison is its own stat; `ToDefend` of its `UNITS.INI` is the whole
chance, 30 being the normal one, so `ToBlock` is what it is above or below 30 (`ToDefend=20` is `ToBlock: -10`), as with `Hit`.

## Item powers

Warlord's costs, kinds, realms and books. New powers are in or tasked (1039 to 1041). `artifact_only` powers
need Create Artifact. Six have no item type (`found_only`): the program neither offers them for crafting nor puts them on
random items (`Item.pas`, `RenderUI.pas`); only ready-made items carry some of them.

## Unit and hero abilities

Abilities the game lacked are implemented (Lightning Resistance, Stealth, Bloodsucker, Healing Aura,
Mechanical Expert, Goblin Horde, Pox Host, Night Vision, Rage, Junk Repair, hero abilities 149 to 175, Ignorepact,
custom attributes). The combat die is a d100.

### Small rules of units
From `UnitCalc.CAS`, `SpellCracksCall.CAS` and `EnterCombat.CAS`, each a setting:
- a second Hurricane adds half of the first (`hurricane.both`); Eye of the Storm also keeps its side flying and sailing;
- Cloud of Shadow gives the attackers -10% to defend (`gloom`); True Sight gives shots +5% to hit (`ShotToHit`);
- Cracks Call buries (`changes.burial`) and wounds for good, instead of killing outright;
- what an enchantment gives only when it is cast in the battle has the condition `CastInBattle` (Flame Blade's breath);
- Focus Magic: Stoning and Death Touch go with blows alone (`touches_in_melee_only`), and a unit without shots gets 4;
- Mystic Surge draws from the mod's own list (`mystic_surge` in `battle.ron`), and draws again 77 times in 100. Its last nine
  outcomes stay after the battle (`gifts`): the three changes of chaos, magic weapons, adamant, orihalcon, Spirit Link, Rebuild and
  Vampirism; adamant and orihalcon together become Transmute Equipment (`arms_become`). The unit can be healed in the battle;
- the bonuses to a wizard's dispels add up on the spell's own strength (`dispel_bonuses_add`): Runemaster and Power Link 100%,
  AEther Binding 50%;
- Fairy Dust freezes one unit in three (`freeze_percent`), and Blur strengthens an Invisibility to 40% misses;
- a sanctified unit is of the realm of Life in battle (`sanctified_are_of_life`), and clergy also cast life spells, with 2 mana for
  each point of resistance (`sanctified_clergy`);
- an undead unit with the spell Healing casts Revenant (`undead_cast`);
- energy cannons destroy, the save lowered by 1 for each 15% to hit (`shots_destroy_per`);
- the Sacred Ancient is `rooted` in a battle unless it flies; great beasts are `ponderous` and never fly;
- the curses of a wizard who keeps Domain of Enchanter outlast the battle (`lasting_under`): the unit takes them home, meets them
  in every later battle, and nothing dispels them;
- Just Cause gives the regular units of a side +1 while a hero of it stands (`just_cause`); a Prayer beside a High Prayer still adds 1
  (`prayer_with_high_prayer`); Darkness counts twice for the dead under Eternal Night (`eternal_darkness`), and also for the dead turned
  to chaos (`darkness_knows_its_own`);
- a mutated unit is of the home race for Blood and Iron and a creature for Great Unbinding; a Spirit Link protects from the latter;
- the wards, Chaos Boon and Death Ascension of heroes give spells, abilities, a realm or changes of chaos by level (`grants_by_level`);
- the Planewalker takes its stack to the other plane (`carries_between_planes`);
- a defender of a walled city without a spell of its own can cast the mod's Disrupt, our Sapping Wall, once (`defenders_cast`).

### Spell charges
`UnitDef::cast` (spell, charges, recharge) gives units casts for no mana; a spent charge returns after
`recharge` turns. The battle client and unit sheet show charges and turns until one is back; the AI casts
again as soon as one returns.

### Unit-only spells
In `arcane_closed`, refused to wizards, off in other versions.

#### Install Trap
A unit lays a hidden trap on its square. An enemy ground unit without Trap Immunity ending its side's turn on
it is attacked (dice per its most moves, doubled chance to hit) and, if hurt, is trapped for some turns. Only
the owner sees it.

- **Budding:** a fresh copy of a goblin unit on the caster's half, with the host's lasting enchantments and
  share of wounds; not a horde member.
- **Sapping Wall:** breaks a wall section and strikes the enemies on it; defenders of a walled city with no
  charges get one.
- **Zeal:** First Strike and Negate First Strike.
- **Big Red Button:** a badly hurt unit explodes, hitting every neighbour.
- **Tactical Retreat:** a hurt unit leaves the field and returns if its side wins.

## Retorts

18 retorts with Warlord's pick costs and effects (seven of the base are off). Each grants its starting spells.
The signature spells of a retort are only in a game with the score option More Than Retort (`optional` in `spells.ron`), and the
Conjurer's own creatures are never researched: Conjuring Pact, one of those spells, teaches them (`by_pact`). Reforms are researched spells with passive effects. Casting cost cuts depend
on overland or battle. The ready-made wizards are Warlord's; Hadriex, whom it has in Horus's place, is a wizard of their own here (pictures: `mod_wizard.rs` of the importer), and Horus stays as in Caster of Magic.

**The Outlander:** a wizard with no books or spells but its retorts (`wizards.outlanders`); it researches
technologies instead, some without effect yet. The option Among Us makes them by the sums of `outlander_odds` in
`retorts.ron`, or the last computer wizard if the dice take none. The AI of one without books puts all its power into
research, and spells it cannot cast come after the technologies (`research.reform`). A technology acts
by passive rules (on the wizard, its units, the others' units or the cities), by `trained` gifts to the units
built afterwards, or by a building's `reformed` effects.

## Spells and placeholders

Spells, units and buildings that are not built yet are placeholder rows,
switched off. Own spells are numbered from 300.

A spell that is built only in part says so in its help text ("Not in effect yet: ..."); those sentences and the
`disable` list of `mods/warlord/content/spells.ron` are the record of what is missing. Rows 350 to 355 (books found,
retort learned) and the events 682 and 695 are messages and world events rather than spells.

The vocabulary the mod's spells use beyond the base game's: global enchantments and reforms aimed at cities
(`AllOwnCities`, `AllEnemyCities`) or at the other wizards' units in combat (`AllEnemyUnits`) or everywhere (`AllOtherUnits`); trained gifts
(`Enchant`, `When`, `AtFortress`, `Afloat`, `Weapons`, `PerReligiousBuilding`), also from a city enchantment; a row that
casts other battle spells together (`casts`); enchantments that take abilities away (`RevokeAbility`); battlefield
enchantments no base spell raises; damage traits (to hit, chains, bursts, a kind
of unit destroyed).

### Prices of spells

`spell_prices` of `rules.ron` is the original's `CCost.CAS`: each row names a cause (an enchantment somebody, the payer
or another wizard keeps; an event; the casts since time stopped; a world with much land or many wizards), the spells,
realms or kinds it touches, and the share of the price it moves. The rows are applied in their order, each to the price
the last one left, after what the difficulty changes. A unit's own cast pays none of it.

A storm on the map can strike twice: with Meteor Storm kept, a Fire Storm, Blizzard and the like strike again with three
quarters of their strength (`second_strike`), and Magical Physics adds its second blow without magic, which for a Blizzard
falls on each unit once (`echo_once_a_unit`). The power of Gospel of Evangelism's missions comes to the fortress city as power of
religion, so the moons and the Cult Leader raise it.

Time Stop costs 50 mana more each turn and 250 more for each city taken, makes each spell 2% dearer than the last, and
takes 3% of its keeper's casting skill on the map each turn, at most 90% (`time_stop_growth`, `time_stop_skill_loss`).

Hit points that Endurance, Lionheart and the Elixir of Vitality give are of the whole unit (`UnitHits`), shared evenly
among its figures. Bloodlust, Berserk, Flame Blade, Discipline, Construct Catapult and the like are cast by units, not
by wizards (`of_units`); several base spells the mod dropped are switched off.

A picture Warlord's files lack is that of Caster of Magic for Windows, over whose files the mod lies: the Vampire Lord, the
Refugees that were Settlers (Beastmen, Draconians, High Elves, Lizardmen, Trolls), five facings of the Phoenix and most
frames of the Dark Elf Spearmen and the High Men Magicians.

## Deferred

What is missing for parity with the original is listed in `warlord-parity.md`.
