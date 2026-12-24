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
| `DisAbil.CAS`, `UnitCalcPre.CAS`, `UnitCalc.CAS` | not checked (unit statistics) |
| `EnterCombat.CAS`, `CombatEndTurn.CAS`, `EndofCombat.CAS` | not checked |
| `Eco*.CAS`, `ProdCost.CAS`, `CCost.CAS` | partly (the economy rules in `warlord.md`), not audited line by line |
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
- 434 `planetary_mastery`: node power and earthquakes missing.
- 336 `gospel_of_evangelism`: no religious power for the caster, no combat penalty for the defenders.
- 357 `denouncement`: uses Subversion's relation penalty; no reputation loss.
- 627 `chaos_embrace`: no Doom Gaze, no damage to others' garrisons.
- 623 `nature_embrace`: rampaging monsters, lairs and nodes are not changed.
- 392 `magical_physics`: it is researched, and does nothing.
- 397 `temporal_engineering`: the units they carry are not hidden.
- 486 `fiery_fury`: the first strike a summoned creature gets from it, and the change of a living unit into a Chaos creature.
- 481 `animate_ammo`: the caster's magic does not grow by one for each unit it is cast on.
- 344 `spirit_link`: a fantastic creature does not earn experience, and a regular unit gets no bonus meant for fantastic ones.
- 629 `apotheosis`: it keeps its realm and experience, and the spell can be dispelled.
- 636 `breakthrough`: its regular units do not break down walls.
- 342 `dishearten_prophesy`: its garrison does not lose resistance.
- 628 `inner_power`: they learn no new way of moving.
- 656 `revenant`: it does not become Undead.
- 657 `vampirism`: it does not become Undead, keeps its experience and thrown attack, and the spell can be dispelled.
- 620 `clairvoyance`: invisible units and guardians stay hidden, nodes counter as before and units gain no Forester.
- 302 `great_unbinding`: they are not confused as the battle begins.
- 349 `strategic_recall`: it does not move on in the same turn.
- 488 `rust`: the loss does not last beyond the battle and its permanent enchantments stay.
- 630 `liability`: the save gets no harder for the fantastic creatures of the caster.
- 639 `hierophany`: the undead save with half their resistance too, and it can be dispelled.
- 696 `ice_comet`: burning units freeze too, and frozen fliers stay in the air.
- 364 `power_of_nature`: similar spells may still be cast on it.
- 365 `power_of_sorcery`: similar spells may still be cast on it.
- 366 `power_of_chaos`: similar spells may still be cast on it.
- 367 `power_of_life`: similar spells may still be cast on it.
- 368 `power_of_death`: similar spells may still be cast on it.
- 666 `aether_surge`: slow spells of casters are not recharged.
- 356 `divine_judgement`: units that would survive a blow of their own size die too.
- 633 `disillusionise`: the cost does not grow with what there is to end.
- 625 `ruler_of_underworld`: finer weapons still go through, and oracles give no religious power.
- 619 `dance_of_death`: no meteors strike them.
- 669 `state_of_rot`: the units of the caster that cannot heal do not mend, and others can still be healed.
- 346 `whispering_echo`: no second save against confusion, and no harder save.
- 343 `conjuring_pact`: the creature is not learned for summoning.
- 337 `clockwork_tinmen`: they help no construction.
- 645 `sacred_ancient`: nothing holds it to its place, and it gives its side no resistance beyond its own gifts.
- 648 `mariner_mastery`: swimmers and water walkers gain nothing in battles at sea, and summoned ships gain nothing.
- 661 `angelic_guardians`: those that already do get no harder, and living creatures gain nothing.

## Still switched off

- **Spells** (`disable` in `spells.ron`): 326
  mark_of_conqueror, 328 tactical_recall (a unit ability the game has as Tactical Retreat), 329 marionette, 380 air_support_doctrine, 479 rune_formation_array,
  539 altar_of_duality, 626 roots_of_genesis, 664 transmute_equipment, 695 goblin_pox. 350 to 355 are
  messages. Off in the original too: 330, 340, 675, 682.
- The goblins' myceliums (buildings 1066 to 1074) stay off: their units name the land they need themselves.
- A Warlord spell numbered 6xx is the original's spell 2xx (649 is its 249).
- **Units:** 1362 wanderer, 1364 drones.
- **Item powers** (tasks 1039 to 1041): recharge, egoism, dark_force, amplifier, stealth, healing_aura, binder,
  sacred, colossal_power, chaos_conduit, plague_lord, eye_of_storm; and the items that carry them.

## Other areas (the old "Deferred" list)

Book picks and starting power, retort extras, the realms' spell lists, premade items, difficulty levels,
rampaging lords, new summons, score; world events; the computer wizards playing the Outlander (task 1234).
