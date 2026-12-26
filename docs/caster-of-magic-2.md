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

## Still to do

II started as a copy of I, so every value not named above is still the DOS one: units, spells, buildings, races, retorts, item
powers, wizards, difficulty levels, and the score options (`warlord-parity.md`, numbers 1 to 29).
Open in I: three easy lairs near the human's start (its manual), which only Warlord has (`start_lairs`).
