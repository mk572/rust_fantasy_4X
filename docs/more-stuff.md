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
  Death; the fury of the Ulfhethnar, which the Barbarian, the Berserkers and the Werewolves have too.

## Not in

- Of the Vikings' things: Frozen and the lost ammunition among the curses of the Witchhouse, the attackers too drunk to fight
  at a Brewery, the Kiss of Death making undead of what it kills, and that a Witchhouse falls only with its city. A
  Witchhouse costs 1, not 0, the least a building may cost. Only Vikings build the two buildings so far.
- The other six races: Gnome (22), Bug (23), Birdmen (25), Draugr (26), Goblin (27), Atlantean (28).
- The other buildings, spells, summons and heroes, the ships and catapults of the races of II, the score options, the changed
  retorts, two changed wizards, and the settings of the AI.
- Warlord: not possible yet, since the mod requires Caster of Magic II; Warlord's buildings ask for others that the Vikings
  cannot build (`merchants_guild`, `wizards_guild`).

## What Warlord has too

Compared by name and values with Warlord 1.5.12.9.1. Decide for each, before it is built, whether the row or the engine's
rule for it can be shared. Numbers are those of the two mods' own files (More Stuff / Warlord).

- **Nearly the same unit:** Griffin Riders (136 / 136), Mantises (228 / 220), Crossbowmen of the Orcs (353 / 244) and of the
  High Men (354 / 243).
- **The same idea, other values:** Maiden Queens (229 / 205), Hobgoblins (301 / 349), Spider Riders (303 / 351), Marauders
  (373 / 222), Ballista (306 / 218), Druids (329 / 99), Rock Throwers (286 / 248), War Monks (315 / 297), Huskarls (233 / 245),
  Longship (240 / 256), Antlion (230 / 204).
- **The same name only:** Valkyries, Thunderbird, Ghost Ship, Harpies, Sirens, Sea Serpent, Tinmen.
- **Spells:** Install Trap (261 / 283), Astral Gate (268 / 327), Sea Serpent (286 / 293; another creature), Nautic Mastery
  (251 / Mariner Mastery 248), Recall (255 / Tactical Recall 328), Word of Recall (315 / Strategic Recall 349), the five book
  spells (310 to 314 / 350 to 354). Wall of Stone (238 / 325) is in the base game as well. More Stuff has
  a Berserk (247 / 280) that its scripts mark as not used.
- **Buildings:** Shipyard, Hangar, Monastery, Mercenary Camp, Brewery, Caravanserai; the Witchhouse is like the Witches' Convent.
- **Races:** both have Goblins (27 / 25) and a bird people (Birdmen 25 / Hawkmen 24). Bug units resemble Warlord's Klackon.
