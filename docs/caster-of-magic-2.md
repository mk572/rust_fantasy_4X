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
- **Units and buildings**: attack, shot, ammunition, defense, resistance, hit points, figures, movement and cost are those of
  `UNITS.INI` (heroes, Engineers, Apprentices, Magicians, Ghouls, War Bears, Nagas); the Amplifying Tower is cheaper.

## Still to do

II started as a copy of I. What is not named above has not been compared with the Windows game and is still the DOS value.

- **Spells II lacks**: Planetary Mastery, Animate Ammo, Abundance, Philosopher's Stone, Darkest Hour, Fate Mastery,
  Clairvoyance, Discipline, Call the Wild, Reinforce Magic, Ruler of Underworld, Roots of Genesis, Blazing Eyes, Inner Power,
  Destiny, Mislead, Vampire, Phoenix, Disillusionise, Ruler of Heaven, Chain Lightning, Breakthrough; and Wind Mastery and
  Tree of Knowledge as Windows has them. Warlord has rows for most, with its own numbers.
- **Units**: the Vampire and the Phoenix; upkeep, abilities and breath attacks of all; the settlers (`settler.CAS`).
- **Buildings**: Monument and Linking Towers; requirements and effects of all.
- **Tables not compared**: races, retorts, item powers, ready-made wizards, terrain, taxes, difficulty levels, lairs, the
  effects of the spells.
- **Score options** (`warlord-parity.md`, numbers 1 to 29): belong here too; the screen exists only in Warlord.

## Found on the way

- In I: three easy lairs near the human's start (its manual) are missing; only Warlord has them (`start_lairs`).
- In I, II and Warlord a spell whose casting cost the mod changes keeps the `dispel_difficulty` of the base row: Gaia's
  Blessing costs 100 in II and is dispelled as a spell of 300. To be checked against each program.
