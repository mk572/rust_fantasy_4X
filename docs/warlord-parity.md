# Warlord: what is missing for parity

The goal is the whole gameplay of the original mod (`reference/CoM2ModWarlord1.5.12.9.1/WARLORD/`; its tables
win over its manual). What is built is described in `warlord.md`; this file lists what is not, and the
judgement calls made while closing gaps. The original's computer player (`AI*.CAS`) is not ported: the game's
own AI plays the mod (`design.md` section 8).

The original numbers its units in its own `UNITS.INI`; map them to the game's numbers **by name and race**,
never by the number in a script.

## Scripts, checked one by one

| Script | State |
|--------|-------|
| `CreateUnit.CAS` | checked: race changes, race buildings, Military Workshop, Caravanserai, starving recruits |
| `UnitCalcPre.CAS` | partly: the enchantments, global enchantments, masteries and lords; not the hero abilities or the score options |
| `DisAbil.CAS`, `UnitCalc.CAS` | not checked (unit statistics) |
| `EnterCombat.CAS`, `CombatEndTurn.CAS`, `EndofCombat.CAS` | not checked |
| `Eco*.CAS`, `ProdCost.CAS`, `CCost.CAS` | the economy rules in `warlord.md`, with siege, herds, idle research and industry; not audited line by line |
| `OverlandEndTurn.CAS`, `EnterGame.CAS`, `OLSpell.CAS`, `COSpell.CAS`, `DisInfo.CAS`, `MASTER.CAS` | not audited |

## Diplomacy

The numbers are in (`diplomacy.md` 5). Not taken over: the feelings an overland enchantment and a curse on a city
stir (`Diplomacy.pas` `GlobalEnchantmentCastDiplomacy`, `GlobalEnchantmentPerTurnDiplomacy`; the curses' values are
in `Spells.pas`): Warlord still uses the base game's table.

## Judgement calls

- A script's movement of 2 is one square (its stats count halves), and `CDFOOD` below the citizens (in halves
  twice the citizens) is read as starvation.
- Idol of Divine Bull: a quarter more hit points, without the original's least of one.
- Altar of the Moon: a Witchdoctor's poison value 100 is read as "no poison"; it steals life at -1.
- Altar of Storm and Dragon Mound: a unit has one thrown or breath attack, so the breath replaces a thrown one.

## Spells built in part

From their help texts ("Not in effect yet"):

- 303 `ice_age`: no tundra conversion, no tundra effects.
- 434 `planetary_mastery`: great spells raise no earthquake.
- 336 `gospel_of_evangelism`: no religious power for the caster, no combat penalty for the defenders.
- 357 `denouncement`: uses Subversion's relation penalty; no reputation loss.
- 623 `nature_embrace`: rampaging monsters, lairs and nodes are not changed.
- 392 `magical_physics`: it is researched, and does nothing.
- 397 `temporal_engineering`: the units they carry are not hidden.
- 344 `spirit_link`: a fantastic creature does not earn experience, and a regular unit gets no bonus meant for fantastic ones.
- 620 `clairvoyance`: invisible units and guardians stay hidden, nodes counter as before.
- 666 `aether_surge`: slow spells of casters are not recharged.
- 633 `disillusionise`: the cost does not grow with what there is to end.
- 619 `dance_of_death`: no meteors strike them.
- 343 `conjuring_pact`: the creature is not learned for summoning.
- 337 `clockwork_tinmen`: they help no construction.
- 645 `sacred_ancient`: nothing holds it to its place, and it gives its side no resistance beyond its own gifts.
- 648 `mariner_mastery`: swimmers that do not walk on water gain nothing in battles at sea, and summoned ships gain nothing.
- 326 `mark_of_conqueror`: a destroyed hold is not raised again.
- 626 `roots_of_genesis`: no wild game or nightshade; what the AI thinks of it is what it thinks of any enchantment.
- 539 `altar_of_duality`: the standing is read from the treaties (war -100, none 0, pact 50, alliance 100), not from the AI's feelings.

- 329 `marionette`: each wizard has its own Wanderer (hero class `Each`, `heroes.ron` `maker`). Not built: she does
  not count as fantastic; the Logistics a Procurator gives her is the plain one, not the doubled; Archmage gives
  no mana (she casts by charges); a wizard without Channeler cannot get a strayed one; Resurrection does not offer
  her (Marionette brings her again).
- 380 `air_support_doctrine`: the drones do not improve with technology; they can be called from anywhere.

- 479 `rune_formation_array`: Spell Blast is not countered.

## Retorts

The three Warlord renames and makes over have numbers of their own (301 Procurator, 302 Benefactor, 303 Enchanter); the
other fifteen keep the base game's.

Offers, from `Game.pas` and `MODDING.INI` of the Windows game (both mods): heroes and merchants from turn 25 (January
1502), mercenaries from 25 (Caster of Magic) or 19 (Warlord); the guaranteed months of Famous and Benefactor wait for
the same turns.

Seen in the same code and not taken over: the chances of an offer. There a mercenary comes on `1 + fame / 5` percent
(cap 33, computer wizards 10 more) and a hero on one in 6, 12, 24, 36, 48, 48 (computer wizards one in 6); both mods
still use `1 + fame / 12` (cap 20) and 6, 12, 36, 48, 48, 48, 144.

## Still switched off

- **Spells** (`disable` in `spells.ron`): 328 tactical_recall (a unit ability the game has as Tactical Retreat),
  695 goblin_pox. 350 to 355 are
  messages. Off in the original too: 340, 675, 682.
- The goblins' myceliums (buildings 1066 to 1074) stay off: their units name the land they need themselves.
- A Warlord spell numbered 6xx is the original's spell 2xx (649 is its 249).
- **Premade items** carry `ITEMS.INI`'s values. The file has no prices: a row that differs from ours is priced by
  our crafting formula (power and charge costs), so its value is not the original's.
- **Item powers** are all built. Binding does not keep a Fantastic bearer from being banished and does not draw the
  computer's dispels.

## Other areas (the old "Deferred" list)

Book picks and starting power, retort extras, the realms' spell lists, difficulty levels,
rampaging lords, new summons, score; world events; the computer wizards playing the Outlander (task 1234).
