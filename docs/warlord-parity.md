# Warlord: what is missing for parity

The goal is the whole gameplay of the original mod (`reference/CoM2ModWarlord1.5.12.9.1/WARLORD/`; its tables
win over its manual). What is built is described in `warlord.md`; this file lists what is not, and the
judgement calls made while closing gaps. The original's computer player (`AI*.CAS`) is not ported: the game's
own AI plays the mod (`design.md` section 8).

The original numbers its units in its own `UNITS.INI`. A unit's number there is its `source` in
`mods/warlord/content/units.ron`: find the unit of a number in a script by it, never by name or by the game's own
number. `scripts/mod_sources.py warlord` lists the stats that differ.

## Outstanding tasks

Open as of 2026-12-26. Parity is with the mod, so an effect that is rare or random is still to be built.

1. Audit the scripts the table below marks as not checked or partly checked.
2. Make these spells act as in the mod (none rechecked since parity was set as the measure):
   - 626 `roots_of_genesis`: the AI rates it like any enchantment; see what `AI*.CAS` does with it.
3. Go through the judgement calls below and close those that differ from the mod.
4. Show the Wanderer's sheet line: "Channeler's Puppet", "Strayed Puppet" or "Ascended Puppet" (`DisAbil.CAS`).
5. The areas under "Other areas" at the end, with the AI playing the Outlander (task 1234).
6. Difficulty, what is left: the strength of the fortress bolt by level (its script `FortLig.CAS` is not among the mod's files;
   ours is that of the older Caster of Magic).
7. Look on screen at what was only tested in code: the meteor strikes, Tactical Recall, Resurrection of the
   Wanderer.

## Scripts, checked one by one

| Script | State |
|--------|-------|
| `CreateUnit.CAS` | checked line by line |
| `UnitCalcPre.CAS` | checked line by line; the score options in it are open |
| `UnitCalc.CAS` | checked: the battle ground and the smaller rules are in (`warlord.md`, "Small rules of units") |
| `DisAbil.CAS` | checked: it only draws the lines of a unit's sheet; the Wanderer's line is open |
| `EnterCombat.CAS`, `CombatEndTurn.CAS` | checked: ground, storms, surprise, siege curses, Time Stop, springs (`warlord.md`, "The battle ground") |
| `EndofCombat.CAS` | checked: but for Book Collectors (a score option) and a nearly beaten wizard's wish for peace, which is the AI's own decision here |
| `CCost.CAS` | checked: `spell_prices` (`warlord.md`, "Prices of spells") |
| `Eco*.CAS`, `ProdCost.CAS` | the economy rules in `warlord.md` ("City economy"), read line by line; the score options in them are open |
| `OverlandEndTurn.CAS` | the land of the world is in; open: the score options |
| `OLSpell.CAS`, `COSpell.CAS` | read; open: the resistance rolls of Hierophany and Rust under Fate Mastery |
| `DisInfo.CAS` | checked: it only draws |
| `EnterGame.CAS` | read: the wild game on tundra is in; the rest are score options and repairs of old saves |
| `MASTER.CAS` | only the names of numbers |

## Diplomacy

The numbers are in (`diplomacy.md` 5), with the feelings overland enchantments and curses stir (`Diplomacy.pas`, `Spells.pas`)
and "Threat Perception" of `OverlandEndTurn.CAS`. Not taken over from the last: it also raises a hostility of its own by
dice, which our wizards decide from their feelings; and a curse on land beside a city is minded with the Aura of Majesty too.

## Judgement calls

- A script's movement of 2 is one square (its stats count halves), and `CDFOOD` below the citizens (in halves
  twice the citizens) is read as starvation.
- Battle ground: half of the open squares of a battle in a swamp are swamp (`SwampWetChance`); a square changed under a
  unit's feet, at a Sorcery node, never becomes one it cannot stand on.
- Spell prices: the Enchanter's discount and Divine Order's line for summons follow the help text, because the order in
  which the script joins its conditions cannot be read from the sources. Spells cast in battle while time stands still do
  not count as casts since it stopped.
- Blizzard's second strike counts for each figure, like Fire Storm's; the script strikes six times in all.
- Bloodlust does not stop its bearer from casting, as in the script; the mod's help says it does.
- Upkeeps come from `upkeep.ini` where the help differs
  (Domain of the Enchanter costs none).
- Sanctify makes only clergy creatures of life; the mod gives any unit the race without making it Fantastic, which has
  no counterpart here.
- Flame Blade cast in battle: a unit that throws gets +1 to its throw instead of a breath beside it.
- Buried units (Cracks Call) cannot act, but what is lost to other blows can be healed as usual.
- A mountain breaks open only where no city or site stands. The mod lifts the land of a volcanic world by 0 to 3 steps
  of 10; ours has half again as many hills and twice the mountains, 15% of them volcanoes.
- Idol of Divine Bull: a quarter more hit points, without the original's least of one.
- Altar of the Moon: a Witchdoctor's poison value 100 is read as "no poison"; it steals life at -1.
- Altar of Storm and Dragon Mound: a unit has one thrown or breath attack, so the breath replaces a thrown one.
- Spirit Link: a regular unit has its wizard's global enchantment bonuses for creatures; node auras and the like
  go by realm here, so it gains none of them.
- A Necropolis under siege loses food by a formula with the wrong sign in `EcoFood.CAS`, and `EcoProd.CAS` takes a siege's
  part of the land's production alone; here a siege takes its part of all food and production.
- `EcoGrowth.CAS` halves the growth of neutral cities and ends it by level; not taken over (see the race players below).
- Planetary Mastery: the mod puts the wizard to aim the earthquake at once; here it is a free casting of Earthquake, lost
  if it is not used by the end of the turn. A wizard who does not know the spell has it for that long.
- Vials: the mod prices one by the spell that has the number of its ability; ours are worth what they take off their lair. Its
  computer player keeps a vial for a hero it favours; ours gives it at once to the one of the highest level that can learn it.
- Marionette: the mod takes the spell away while a Wanderer lives or six heroes serve; here it stays in the book and
  cannot be cast then.
- Earth Elemental: a square of our battlefield counts as grass, water, ice, woods, rocks, sand or swamp by what stands on
  it and by the land the battle is on (`BattleMap::ground`); the area of a flying fortress is the original's clouds.
- Tangling Roots: who is held cannot leave the square, teleporting included; the script only makes it a ship on land, and
  the help says it cannot move.
- Difficulty (`warlord.md`): the manual's table and the mod's files differ (upkeep, casting cost, the top levels' bonuses); the
  files are taken. `EcoUnrest.CAS` makes 15% more unhappy on Master and 10% on Lunatic, while the help says 10 and 15: the
  script is taken, though it looks like a slip.
- Difficulty: the bonuses the scripts give every player but the human go to the computer wizards only, not to the
  neutral race players, who play like wizards here; so their cities have no limit of growth by level either.
- Monsters: in the mod's code only the human's clock sends a party; here every wizard's does, the computers' at the slower
  pace its settings give them (`MonsterCounterKAI`), as the rules treat all wizards alike.
- The parties a wizard friend of the wild calls out of nodes cost what those of lairs do; the mod has a formula of its own.
- From Advanced the mod makes a computer wizard anew until it can get a strong late spell (`AIRerollDifficulty`,
  `aireroll.ini`). Decided: not taken over; only the number of its spells has to be right.
- Gospel of Evangelism: the 2% per rebel counts exactly; the
  missionaries' power is not raised by what raises religious power.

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

The mod's "Score Modifiers" screen is in, with its 87 lines on six pages and Easy Lairs of Caster of Magic II beside
Savage Lairs (`score_options` of `rules_settings.ron`, texts in `text/en/score_option.ron`). An option without `changes` and
`rules` there is greyed out. The numbers 1 to 29 are Caster of Magic II's too, which has a screen of its own (`caster-of-magic-2.md`).

- Built: 1 to 5, 7 to 29, 42 to 59 the banned races, 81 No Secret in Mastery, 82 Wizard of Oz, 83 Among Us, 88 Savage Lairs.
- **Easy and Savage Lairs**: both are number 5 in their own game. Both mods offer both, one or the other, so a number means
  one thing: 5 is Easy Lairs, 88 Savage Lairs.
- **Left out on purpose: 6 Dumb Neutrals.** It keeps neutral armies from playing for time in battle, and our battle AI has no
  such stalling. In battles worked out at once it also takes flying and invisibility from the units: from neutral ones by the
  help text, from all of them in the program.
- To build: Warlord's own, 30 to 37, 41, 60 to 80 and 84 to 87.
- Differences: the original keeps the land and changes the size of the plane for 9 and 23, ours keeps the size and
  changes the land; 13 foretells every attack, not only those on lairs; 83 makes exactly one Outlander, the
  original at least one and more by the dice. A spell banned by 20 leaves room for another one in the spell book, in
  the original the place stays empty. The numbers of 27 and 28 are added to our own computer wizards' wish for war.
  8 asks before a spell is wasted on an immune unit, the program refuses it. With 25 a wizard of one realm gets 6 to 8
  books, in the program 6 or 8, and the program's computer wizards hold lairs ten times as dear, ours do not. With 14 an
  item, a unit or gold can still be traded.
- Open in the built ones: 22 is a must on the easy levels of the original; with 4, 21 and 24 its computer wizards hurry to
  the towers and to Plane Shift.

## Other areas (the old "Deferred" list)

Book picks and starting power, retort extras, the realms' spell lists,
rampaging lords, new summons, score; world events; the computer wizards playing the Outlander (task 1234).
