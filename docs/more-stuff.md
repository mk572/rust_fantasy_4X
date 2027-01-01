# More Stuff

`mods/more_stuff/`: the mod More Stuff (version of 22 May 2026, made for Caster of Magic for Windows) as an addition
to our Caster of Magic II (`caster-of-magic-2.md`). It requires `caster_of_magic_2`. All of it is in its own folder;
the engine has only general fields for it.

## Numbers

A race keeps the number it has in the mod (22 to 28). Units, spells, buildings are 2000 and their number there
(`UNITS.INI` 231 is unit 2231); abilities count from 2001, help topics from 20000 (the 3000s are taken).

## Pictures

`import.tsv` in the mod's folder lists what `f4x-extract mod-art --mod mods/more_stuff FOLDER` takes from the folder
`Mods/More Stuff` of a copy of the mod into `assets-local/`. The setup program does not import them yet.

## In

- **The seven races:** Gnome (22), Bug (23), Vikings (24), Birdmen (25), Draugr (26), Goblin (27), Atlantean (28),
  each with its growth, unrest and start, its units and buildings.
- **Units for the races of II**, and its ships, units and spells as the mod changes them.
- **The buildings** 2039 to 2073, also for the races of II that the mod lets build them, with what they do in a siege:
  the curses of the Witchhouse, the Brewery, and the Disrupt of defenders behind a wall. Old neutral cities of some
  races have one that nobody can build (`neutral_buildings`).
- **The heroes** and the changed values of those of II.
- **The creatures**, with the spells that call them. Awaken Tree and Call Oathbreakers stand beside Construct Catapult
  and Call to Arms, which the original replaces. The Old Willow only guards lairs.
- **The spells** of wizards and of units. A unit that casts what a wizard casts on the map alone has a battle version
  (2123, 2161, 2166, 2410 to 2414).
- **Retorts, two wizards, and the score options** 30 to 40.
- **Rules of battles:** loot of pirates, bounty for heroes, defenders who win take up the weapons their city makes,
  and the home ground of races, units and creatures (`battle.ron`, `ground`).

## Different from the original

- Building 2057 is the Warriors Lodge here: Caster of Magic II has a Fighters Guild already.
- The Ferryboat of the Gnomes has no shot: the original gives it one without ammunition.
- The Labyrinth and the Sea Maze are rings with gaps and not the original's exact squares.
- A building costs at least 1, so the Witchhouse and the devices cost 1 and not 0.
- The Tinmen have the strength of Lionheart from the start, not from their first battle on.
- A unit under which rocks rise steps aside. Fortify raises no fortifications. A Snowstorm freezes only the enemy.
  Recall takes the unit out at once. A Lagoon does not flood squares with units or cities.
- The Rose Garden and the Box Hedge are part of Retreat. The Burglar's ring is one Invisibility, without the wound.
- Start With Hero gives the hero at once, in place of a spell for the first turn. Bookworm always finds an unknown
  spell, and its book is drawn when a wizard is banished or defeated.
- Loot goes to the winner's treasury. The home ground counts in the battles of computer wizards too.
- A Buried unit cannot leave its square in a battle, but may strike, and is not lost with its side.
- Life steal and the gazes of the Wheel share one strength on a unit, as all special attacks here do.
- The AI casts Create Rocks by a rule of our own: under a unit that shoots, while enemy walkers are still coming.
- The Carrack keeps its name, and the Nodemaster is our astrologer.

## Not in

- The size of Earth Lore, the loss of power links, the Reloads Counter, the races of heroes.
- The settings of the original's AI (the first turn it breaks towers, how near a city it curses units): our AI has its
  own way of deciding both, so there is nothing to set.
- Warlord: not possible yet, since the mod requires Caster of Magic II; Warlord's buildings ask for others that the
  Vikings cannot build (`merchants_guild`, `wizards_guild`).

## What Warlord has too

Compared by name and values with Warlord 1.5.12.9.1. Numbers are those of the two mods' own files (More Stuff /
Warlord).

- **Nearly the same unit:** Griffin Riders (136 / 136), Mantises (228 / 220), Crossbowmen of the Orcs (353 / 244) and
  of the High Men (354 / 243).
- **The same idea, other values:** Maiden Queens (229 / 205), Hobgoblins (301 / 349), Spider Riders (303 / 351),
  Marauders (373 / 222), Ballista (306 / 218), Druids (329 / 99), Rock Throwers (286 / 248), War Monks (315 / 297),
  Huskarls (233 / 245), Longship (240 / 256), Antlion (230 / 204).
- **The same name only:** Valkyries, Thunderbird, Ghost Ship, Harpies, Sirens, Sea Serpent, Tinmen.
- **Spells:** Install Trap (261 / 283), Astral Gate (268 / 327), Sea Serpent (286 / 293; another creature), Nautic
  Mastery (251 / Mariner Mastery 248), Recall (255 / Tactical Recall 328), Word of Recall (315 / Strategic Recall
  349), the five book spells (310 to 314 / 350 to 354). Wall of Stone (238 / 325) is in the base game as well. More
  Stuff has a Berserk (247 / 280) that its scripts mark as not used.
- **Buildings:** Shipyard, Hangar, Monastery, Mercenary Camp, Brewery, Caravanserai; the Witchhouse is like the
  Witches' Convent.
- **Races:** both have Goblins (27 / 25) and a bird people (Birdmen 25 / Hawkmen 24). Bug units resemble Warlord's
  Klackon.
