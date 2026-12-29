# Warlord: what is missing for parity

The goal is the whole gameplay of the original mod (`reference/CoM2ModWarlord1.5.12.9.1/WARLORD/`; its tables
win over its manual). What is built is described in `warlord.md`; this file lists what is not, and the
judgement calls made while closing gaps. The original's computer player (`AI*.CAS`) is not ported: the game's
own AI plays the mod (`design.md` section 8).

The original numbers its units in its own `UNITS.INI`. A unit's number there is its `source` in
`mods/warlord/content/units.ron`: find the unit of a number in a script by it, never by name or by the game's own
number. `scripts/mod_sources.py warlord` lists the stats that differ.

## Outstanding tasks

Open as of 2026-12-29. Parity is with the mod, so an effect that is rare or random is still to be built.

1. Make these spells act as in the mod (none rechecked since parity was set as the measure):
   - 626 `roots_of_genesis`: the AI rates it like any enchantment; see what `AI*.CAS` does with it.
2. Look on screen at the Resurrection of the Wanderer, which was only tested in code.
3. The ground of a battle: both Windows games lay it out by `CombatTerrain.pas` with the numbers of `[CombatTerrain]` in
   `MODDING.INI`; ours uses the original's generator in every version, so that table is not in use. Theirs has dense woods with
   clearings, blocks of mountain only units without a body cross, half a swamp under water, and bare grassland and desert.

## Scripts, checked one by one

| Script | State |
|--------|-------|
| `CreateUnit.CAS` | checked line by line |
| `UnitCalcPre.CAS` | checked line by line |
| `UnitCalc.CAS` | checked: the battle ground and the smaller rules are in (`warlord.md`, "Small rules of units") |
| `DisAbil.CAS` | checked: it only draws the lines of a unit's sheet |
| `EnterCombat.CAS`, `CombatEndTurn.CAS` | checked: ground, storms, surprise, siege curses, Time Stop, springs (`warlord.md`, "The battle ground") |
| `EndofCombat.CAS` | checked: but for a nearly beaten wizard's wish for peace, which is the AI's own decision here |
| `CCost.CAS` | checked: `spell_prices` (`warlord.md`, "Prices of spells") |
| `Eco*.CAS`, `ProdCost.CAS` | the economy rules in `warlord.md` ("City economy"), read line by line |
| `OverlandEndTurn.CAS` | checked |
| `DResist.CAS`, `DPower.CAS`, `TreaSpell.CAS`, `SpellCracksCall.CAS`, `SpellMysticSurge.CAS`, `settler.CAS` | checked |
| `OLSpell.CAS`, `COSpell.CAS` | checked; the second resistance roll under Dance of Death counts for every spell that asks for one, Divine Judgement too |
| `DisInfo.CAS` | checked: its lines are the `battle_lines` of `client/icon_art.ron`, without those for ores, events and score options |
| `EnterGame.CAS` | checked: the wild game on tundra, the retorts' spells and the score options are in; the rest are repairs of old saves and lines for debugging |
| `MASTER.CAS` | only the names of numbers |

## Diplomacy

The numbers are in (`diplomacy.md` 5), with the feelings overland enchantments and curses stir (`Diplomacy.pas`, `Spells.pas`)
and "Threat Perception" of `OverlandEndTurn.CAS`. Not taken over from the last: it also raises a hostility of its own by
dice, which our wizards decide from their feelings; and a curse on land beside a city is minded with the Aura of Majesty too.

## Judgement calls

**The same as the mod:**

- A script's movement of 2 is one square, and `CDFOOD` below the citizens is starvation.
- Half of the squares of a battle in a swamp are swamp (`SwampWetChance`).
- The Enchanter's discount: the interpreter (`Scripts.pas`) knows no precedence and groups to the right, so the script says
  what the help says (`KNOWLEDGE.md`).
- Bloodlust does not stop its bearer from casting (the help says it does). Domain of the Enchanter costs no upkeep (`upkeep.ini`).
- A Witchdoctor's poison value of 100 at the Altar of the Moon is "no poison". Altar of Storm turns a throw into breath, and
  the Draconians of the Dragon Mound have breath and no throw.
- Spirit Link: node auras and wards go by the unit's race in the program too, so a regular unit gains nothing from them.
- Difficulty: where the manual's table and the files differ, the files are taken.

**Slips of the scripts that are not copied:**

- `EcoUnrest.CAS` has the unrest of Master and Lunatic swapped (15% and 10%); here it is 10% and 15%, as the help says.
- Divine Order: the script's test for summons (`SP<>SSummonHero %OR SP<>SSummonchampion`) holds for every spell, so everything
  is dearer for the others.
- `EcoFood.CAS` has the sign of a siege's part wrong, so a siege feeds the city; here it takes its part.

**Different from the mod:**

- A square changed under a unit's feet, at a Sorcery node, never becomes one it cannot stand on.
- A mountain breaks open only where no city or site stands. The mod lifts the land of a volcanic world by 0 to 3 steps
  of 10 in its own map generator; ours has half again as many hills and twice the mountains, 15% of them volcanoes.
- `EcoGrowth.CAS` halves the growth of neutral cities and ends it by level, and the scripts give every player but the human the
  difficulty's bonuses; here the neutral race players play like wizards, without either.
- Dispels: `DResist.CAS` gives the global enchantments of every computer wizard a tenth of their resistance, so that the human can
  always take them. Not taken over: the rules treat all wizards alike.
- Dispels, too: `DPower.CAS` makes the Disjunction of a computer wizard ten times as strong. Not taken over, for the same reason.
- Budding: `COSpell.CAS` gives a unit budded by a wizard's own cast a level, magic weapons and a change of chaos. Only units can cast the
  Buddings here, so there is no such cast.
- Vials: the mod's computer player keeps a vial for a hero it favours; ours gives it at once to the one of the highest level that can learn it.
- Marionette: the mod takes the spell away while a Wanderer lives or six heroes serve; here it stays in the book and
  cannot be cast then.
- Earth Elemental: a square of our battlefield counts as grass, water, ice, woods, rocks, sand or swamp by what stands on
  it and by the land the battle is on (`BattleMap::ground`); the area of a flying fortress is the original's clouds.
- Tangling Roots: who is held cannot leave the square, teleporting included; the script only makes it a ship on land, and
  the help says it cannot move.
- Monsters: in the mod's code only the human's clock sends a party; here every wizard's does, the computers' at the slower
  pace its settings give them (`MonsterCounterKAI`), as the rules treat all wizards alike.
- From Advanced the mod makes a computer wizard anew until it can get a strong late spell (`AIRerollDifficulty`,
  `aireroll.ini`). Not taken over; only the number of its spells has to be right.

## Spells built in part

- 626 `roots_of_genesis`: what the AI thinks of it is what it thinks of any enchantment (the mod's computer
  player is not ported).
- 539 `altar_of_duality`: the standing is read from the treaties (war -100, none 0, pact 50, alliance 100), not
  from the AI's feelings, which the game's core does not hold. Decided: it stays so.

## Retorts

The three Warlord renames and makes over have numbers of their own (301 Procurator, 302 Benefactor, 303 Enchanter); the
other fifteen keep the base game's.

Offers, from `Game.pas` and `MODDING.INI` of the Windows game (both mods): heroes and merchants from turn 25 (January
1502), mercenaries from 25 (Caster of Magic) or 19 (Warlord); the guaranteed months of Famous and Benefactor wait for
the same turns.

Chances, company sizes and the limit of six heroes are those of that code in both mods. Not taken over, because they are
the computer player's own decisions here: there it pays half for a merchant's item.

## Still switched off

- **Spells** (`disable` in `spells.ron`):
  695 goblin_pox is the Poxbearers' ability (`pox_host`). 350 to 355 are
  messages. Off in the original too: 340, 675, 682.
- The goblins' myceliums (buildings 1066 to 1074) stay off: their units name the land they need themselves.
- A Warlord spell numbered 6xx is the original's spell 2xx (649 is its 249).
- **Item powers** are all built. Binding does not keep a Fantastic bearer from being banished and does not draw the
  computer's dispels.

## Score options

The mod's "Score Modifiers" screen is in, with its options sorted into tabs by topic instead of six pages, and Easy Lairs of Caster of Magic II beside
Savage Lairs (`score_options` of `rules_settings.ron`, texts in `text/en/score_option.ron`). An option without `changes` and
`rules` there is greyed out. The numbers 1 to 29 are Caster of Magic II's too, which has a screen of its own (`caster-of-magic-2.md`).

- Built: all but 6.
- **Easy and Savage Lairs**: both are number 5 in their own game. Both mods offer both, one or the other, so a number means
  one thing: 5 is Easy Lairs, 88 Savage Lairs.
- **Left out on purpose: 6 Dumb Neutrals.** It keeps neutral armies from playing for time in battle, and our battle AI has no
  such stalling. In battles worked out at once it also takes flying and invisibility from the units: from neutral ones by the
  help text, from all of them in the program.
- **As the scripts have it, where the help says less or something else:** 35 Uphill Battle strengthens neutral units too; 36 Gods
  Play Dices rolls for every unit alike (the help gives the computer's units half the chance); with 31 creatures heal after a
  battle and not in it.
- **Not as the scripts have it:** 71 gives a new castle after a Spell of Return only to the other wizards (`OLSpell.CAS` asks
  nobody whose it is); 75 gives the workshop to the human's fortress (the script writes to city 1); with 86 a wizard has no
  Narcissist's Cult Leader, an objective ours do not have; with 82 and 85 together the human is an Outlander with books, whose
  technologies go on and whose skill grows at half (the scripts give six technologies and no more, and the full skill);
  36 rolls in battles worked out at once too; with 30 the loser keeps the spell it is just researching.
- Differences: the original keeps the land and changes the size of the plane for 9 and 23, ours keeps the size and
  changes the land; 13 foretells every attack, not only those on lairs. A spell banned by 20 leaves room for another one in
  the spell book, in the original the place stays empty. The numbers of 27 and 28 are added to our own computer wizards' wish for war.
  8 (Targeting Aid) is not offered: in every version the game asks before a spell is wasted on an immune unit. With 25 a wizard of one realm gets 6 to 8
  books, in the program 6 or 8, and the program's computer wizards hold lairs ten times as dear, ours do not. With 14 an
  item, a unit or gold can still be traded.
- Open in the built ones: 22 is a must on the easy levels of the original; with 4, 21 and 24 its computer wizards hurry to
  the towers and to Plane Shift.

## Other areas

Compared with the tables and the program's source on 29 December 2026: picks, starting retorts and the fortress's
power, retorts and their costs, the spells of the realms (which are on, realm, rarity, costs), summoned units and lair costs, the
creatures that roam, world events with their first turn, and the score. What is left that differs:

- The size of the world in the score: the program goes by the land it plans, which grows with the number of wizards; ours by the
  squares of the map, once for two planes of 60 by 40.
- The spells only units cast keep the rarity of the base content; no wizard can learn them.
