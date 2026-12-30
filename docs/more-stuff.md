# More Stuff

`mods/more_stuff/`: the mod More Stuff (version of 22 May 2026, made for Caster of Magic for Windows) as an addition to our
Caster of Magic II (`caster-of-magic-2.md`). It requires `caster_of_magic_2`. All of it is in its own folder;
the engine has only general fields for it.

## Numbers

A race keeps the number it has in the mod (22 to 28). Units, spells, buildings are 2000 and their number there
(`UNITS.INI` 231 is unit 2231); abilities count from 2001, help topics from 20000 (the 3000s are taken).

## Pictures

`import.tsv` in the mod's folder lists what `f4x-extract mod-art --mod mods/more_stuff FOLDER` takes from the folder
`Mods/More Stuff` of a copy of the mod into `assets-local/`. The setup program does not import them yet.

## In

- **The Vikings** (24): the race with its growth, unrest and start; its twelve units with the Longship and the Mud Maker in
  place of the ships and the Catapult of everybody; the Brewery and the Witchhouse; the spells Stone Strength and Kiss of
  Death; the fury of the Ulfhethnar.

## Not in

- Of the Vikings' things: Frozen and the lost ammunition among the curses of the Witchhouse, the attackers too drunk to fight
  at a Brewery, the Kiss of Death making undead of what it kills, and that a Witchhouse falls only with its city. A
  Witchhouse costs 1, not 0, the least a building may cost. Only Vikings build the two buildings so far.
- The other six races: Gnome (22), Bug (23), Birdmen (25), Draugr (26), Goblin (27), Atlantean (28).
- The other buildings, spells, summons and heroes, the ships and catapults of the races of II, the score options, the changed
  retorts, two changed wizards, and the settings of the AI.
- Warlord: not possible yet, since the mod requires Caster of Magic II; Warlord's buildings ask for others that the Vikings
  cannot build (`merchants_guild`, `wizards_guild`).
