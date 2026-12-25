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

## Judgement calls

- A script's movement of 2 is one square (its stats count halves), and `CDFOOD` below the citizens (in halves
  twice the citizens) is read as starvation.
- Idol of Divine Bull: a quarter more hit points, without the original's least of one.
- Frost Club Hall: the doubled regeneration of trolls is not built (regeneration heals fully here).
- Altar of the Moon: a Witchdoctor's poison value 100 is read as "no poison"; it steals life at -1.
- Altar of Storm and Dragon Mound: a unit has one thrown or breath attack, so the breath replaces a thrown one.

## Spells built in part

From their help texts ("Not in effect yet"):

- 301 `death_reckoning`: Wrack stands in for its own damage; no Soul Flay or Weakness.
- 303 `ice_age`: no tundra conversion, no tundra effects, ships not slowed.
- 434 `planetary_mastery`: great spells raise no earthquake.
- 336 `gospel_of_evangelism`: no religious power for the caster, no combat penalty for the defenders.
- 357 `denouncement`: uses Subversion's relation penalty; no reputation loss.
- 627 `chaos_embrace`: no Doom Gaze.
- 623 `nature_embrace`: rampaging monsters, lairs and nodes are not changed.
- 392 `magical_physics`: it is researched, and does nothing.
- 397 `temporal_engineering`: the units they carry are not hidden.
- 486 `fiery_fury`: the change of a living unit into a Chaos creature.
- 481 `animate_ammo`: the caster's magic does not grow by one for each unit it is cast on.
- 344 `spirit_link`: a fantastic creature does not earn experience, and a regular unit gets no bonus meant for fantastic ones.
- 629 `apotheosis`: it keeps its realm and experience.
- 657 `vampirism`: its thrown attack is not moved into its blows.
- 620 `clairvoyance`: invisible units and guardians stay hidden, nodes counter as before.
- 302 `great_unbinding`: they are not confused as the battle begins.
- 488 `rust`: the loss does not last beyond the battle and its permanent enchantments stay.
- 630 `liability`: the save gets no harder for the fantastic creatures of the caster.
- 639 `hierophany`: the undead save with half their resistance too, and it can be dispelled.
- 696 `ice_comet`: burning units freeze too, and frozen fliers stay in the air.
- 666 `aether_surge`: slow spells of casters are not recharged.
- 356 `divine_judgement`: units that would survive a blow of their own size die too.
- 633 `disillusionise`: the cost does not grow with what there is to end.
- 625 `ruler_of_underworld`: finer weapons still go through.
- 619 `dance_of_death`: no meteors strike them.
- 669 `state_of_rot`: others can still be healed.
- 346 `whispering_echo`: no second save against confusion, and no harder save.
- 343 `conjuring_pact`: the creature is not learned for summoning.
- 337 `clockwork_tinmen`: they help no construction.
- 645 `sacred_ancient`: nothing holds it to its place, and it gives its side no resistance beyond its own gifts.
- 648 `mariner_mastery`: swimmers that do not walk on water gain nothing in battles at sea, and summoned ships gain nothing.
- 661 `angelic_guardians`: those that already do get no harder.
- 326 `mark_of_conqueror`: a destroyed hold is not raised again.
- 626 `roots_of_genesis`: no wild game or nightshade; what the AI thinks of it is what it thinks of any enchantment.
- 539 `altar_of_duality`: the standing is read from the treaties (war -100, none 0, pact 50, alliance 100), not from the AI's feelings.

- 329 `marionette`: each wizard has its own Wanderer (hero class `Each`, `heroes.ron` `maker`). Not built: she does
  not count as fantastic; the retorts Procurator and Benefactor give nothing (the game has neither); Archmage gives
  no mana (she casts by charges); a wizard without Channeler cannot get a strayed one; Resurrection does not offer
  her (Marionette brings her again).
- 380 `air_support_doctrine`: the drones do not improve with technology; they can be called from anywhere.

- 479 `rune_formation_array`: Spell Blast is not countered.

## Still switched off

- **Spells** (`disable` in `spells.ron`): 328 tactical_recall (a unit ability the game has as Tactical Retreat),
  695 goblin_pox. 350 to 355 are
  messages. Off in the original too: 340, 675, 682.
- The goblins' myceliums (buildings 1066 to 1074) stay off: their units name the land they need themselves.
- A Warlord spell numbered 6xx is the original's spell 2xx (649 is its 249).
- **Item powers:** 1081 binder, 1085 plague_lord. Eye of Storm gives Cold Immunity to its bearer only;
  Dark Force neither heals its bearer at the start of a battle nor wounds it each turn.

## Other areas (the old "Deferred" list)

Book picks and starting power, retort extras, the realms' spell lists, premade items, difficulty levels,
rampaging lords, new summons, score; world events; the computer wizards playing the Outlander (task 1234).
