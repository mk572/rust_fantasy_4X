# Modding

Status: built (tasks 996 to 1005 in `docs/TASKS-DONE.md`; they replaced the old task 788, whose scripting question is answered: none),
decided by the owner on 12 December 2026; the game is version 0.1.0 from this work. The list of what a mod may use, the files and
the hooks, is `docs/modding-reference.md`; a working mod is `mods-example/example/`.

## Goal

A mod is a **folder of `.ron` files and assets**, no Rust. It can change what is in the game (rows of the content
tables, the settings, the AI's numbers), what the player sees and hears (art, audio, text, whole languages) and the
client's data (hotkeys, art tables, colours). It cannot add a rule the engine has no primitive for: effects and abilities are
composed from the closed set in `f4x-def` (`docs/design.md` section 5), and new logic is a change of the game.

Built (task 996, `crates/f4x-def/src/modding.rs`): the manifest, the checked list of mods in load order and the layer folders
of each kind of file; `f4x-client --mod DIR` (repeatable) builds the list, and the issue screen names the mod a file came from.
The mods are found in `mods/` and turned on in the mods screen of the start menu (task 1004, `mods_screen.rs`); `--mod DIR`
(repeatable) adds mods after those.

## Decisions

1. **Row patches by number.** A mod does not copy `units.ron`; it lists the rows it changes, adds or removes, each by its
   string `id` (every numbered table has `id` beside `num`).
2. **Several mods at once**, in an ordered list; a later mod wins over an earlier one and over the shipped game.
3. **Assets, text, languages and client data** are all moddable (below).
4. **A save records the mod list and a hash of each mod**; a load with a missing or different mod is an issue, never a silent mix.

## Layout of a mod

```
mods/<mod id>/
    mod.ron            manifest
    content/           patches of the f4x-def content (rules, units, spells, settings ...)
    client/            the client's data files (hotkeys.ron, unit_art.ron, spell_art.ron, sound.ron, colours)
    text/<lang>/       player-facing text and names, a new language folder is a new language
    assets/            the mod's own art/ and audio/ (same paths as under the game's assets-local/), and other pictures
                       its client files name; in the repository
    assets-local/      the same, imported by a script from the player's copy of a game; gitignored
```

`mod.ron` (names, texts of the mod itself and its version are data, not code):

```ron
(
    id: "dark_ages",               // [a-z0-9_], unique, the folder's name
    name: "Dark Ages",
    version: "1.2.0",
    game: ">=0.1.0",               // the game versions it was made for; refused outside it
    author: "...", description: "...",
    requires: [("core_fixes", ">=1.0.0")],   // must be active and load before this mod
    compatible: ["light_ages"],           // mods this one is written to work with
    version_of: Some("Master of Magic 1.31"),   // optional: this mod makes the game a reference version of the original
)
```

`version_of` marks a **version mod** (`docs/mod-versions.md`). At most one active mod has it: a second is a `version_of` conflict of its
manifest, which `compatible` and the player's "load anyway" do not lift, on the command line too. The mods screen turns the active version
mod off when another is turned on.

Where mods are searched: `mods/` beside the game's data folder and `--mod DIR` (repeatable, in the order given). The
choice of active mods and their order is kept in `settings/mods.ron` (not in `saves/`), edited on a start-menu screen.

**Mods are not played together unless one says so.** Two mods go together when either lists the other in `compatible` or in
`requires`. Any other two are refused: the mods screen asks at OK whether to load them anyway and keeps the answer (the pair in
`settings/mods.ron`); on the command line it is `--mods-anyway` (the game and `f4x-tools validate`). Loading a saved game with its
mods accepts them.

### The mods screen

The start menu's *Mods* lists the folders of `mods/` that have a `mod.ron` (a manifest that does not read is listed too, with the
reason): the mods that are on come first in load order, the others after them. A click on the chosen row or *On / off* (Space)
switches it, *Up* and *Down* (or the arrow keys to choose) move it; the later a mod, the more it wins. The manifest's
description and author of the chosen mod are shown, and under them what is wrong with the list as it stands: the manifest
problems, the content problems with the mod each file came from, and the fields two mods set (the notes of task 999). OK applies the
choice **at once** (`startup.rs`: the content, the texts and names, the help, the client's tables, the event sentences, the pictures'
and sounds' folders and the keys are read again for the new list, and a new game is made from the new content) and keeps it in
`settings/mods.ron` (`(active: ["id", ...])`, the ids in load order); Cancel or Esc leaves it. If the new list does not load, nothing
changes and the screen says why. The game that was left for the menu is in the auto-save. The list shows the mods the game is played with now, which after
*Load with its mods* may differ from the file; the file is what the next start uses. The folders found are also what *Load with its mods*
(task 1003) looks a save's mods up in.

## Levels of the mineral and climate settings

`rules.ron` can list the levels of the settings Minerals (poor, fair, rich) and Climate (dry, normal, wet); with no list or one level the setting is grey on the Custom screen and does nothing. `mineral_amount_percent: [40, 100, 160]` is the number of mineral sites at each level as a percent of the setting `mineral_percent_*`; a spawn rule of `features.ron` holds for the levels in its `levels` (all when it names none); `mineral_bonus` turns a mineral site into another mineral by one chance in `one_in[level]`; `climates` scales the desert patches, the swamp patches and the rivers of a plane (`desert_percent`, `swamp_percent`, `river_percent`; the normal climate is 100 each). A list has none, one or three entries (the screen names three).

## Levels of the magic power and land size

`rules.ron` lists the levels of the magic power setting, weakest first: `magic_levels: [(id: "weak", percent: 50), ...]`. A node yields `(power + node.power_add) * percent / 100` (`power_add` is 0 unless a mod sets it); `new_game.magic_strength` in `rules_settings.ron` is the index a new game starts at. The words of a level are the text key `options.magic_<id>`; a mod that brings levels brings their words in its `text/<lang>/options.ron`. The land sizes are `land_sizes` of `rules_settings.ron` (`id` and `land_percent`, smallest first, the words `options.land_<id>`), `new_game.land_percent` the start. The options step, the Custom screen and the console offer what the content lists. The Caster of Magic mod has five of each (`mods/caster_of_magic`).

## Difficulty levels

`levels` of `rules_settings.ron` is the list of difficulty levels, easiest first, as many as a version has. A level has an `id` (its words are the text keys `options.difficulty_<id>` on the options step and `options.level_<id>` on the Custom screen; a mod that brings a level brings them in `text/<lang>/options.ron`), a `rank`, `stronger_guard_percent` (patch 1.50's share of the lair guards) and the figures the level fills in. The `rank` is the number the rules read where the original reads its difficulty: the threat clocks, the size of a neutral city, a computer wizard's temper and every threshold in the content (`big_from_difficulty`, `monster_setting_from_difficulty`, `ai_main_realm_researchable_from`, `limited_ai_races_from`); ranks rise from the first level to the last, and a version may skip numbers. `basic.difficulty` of a game is the index of its level in the list; `new_game.difficulty` is the one a new game starts at. A game made at a level the content lacks is refused. A version brings its own list with a patch file (`levels` is replaced whole): `original_1_3` has the original's five levels (no Extreme, which is patch 1.40's), so its Impossible is rank 4 and the threat clock and the other rank thresholds read it as the original does. `caster_of_magic` has seven (Easy to Lunatic, ranks 0 to 6, the new game at Normal) with the DLC's figures. `threat.clocks` of `rules.ron` says how the raider and monster clocks, the monsters' budget and the raiders' party differ from the original's (the DLC's own way; every field's default is the original's); `caster_of_magic` sets it.

## The patch

A file under `content/` has the same name as the shipped file. A layer's file is read by its first character:

- `[` is a **complete** file: its rows replace all the rows so far (what a mod's file always did).
- `(` is a **patch** of a table file:

```ron
(
    change: [ (num: 39 /* dwarven_swordsmen */, cost: 40, level_path: None) ],   // the fields given replace the row's
    remove: [ 34 /* bard */ ],                                                 // see "Numbers"
    add:    [ (num: 1200, id: "ogre_shaman", cost: 90, ... a complete row ... ) ],
)
```

A fourth part, `disable: [ 35 /* name */ ]`, switches a row off without taking it out (`docs/mod-versions.md`): the row keeps its number
and every field, a lookup by number finds it (a save, a name, a reference), but no list of the table has it (`Registry::iter`, `defs`,
`len`), so nothing offers, rolls or chooses it, the AI included. `enable: [ 35 ]` in a higher layer switches it on again. Both name a row
that is there (else a `Dangling` issue at `disable[35]`) and are for the tables of numbers; `terrain.ron` refuses them (a terrain has a class the code works on, and a tile holds its number). A switched-off feature (`features.ron` is a registry like the others) takes with it the `transmute` that names it and its place in `event_ores`.
`Registry::is_on(num)` is the one test. What a disabled row takes with it is worked out once at load (`cascade` in `load/rules.rs`): a building that requires a disabled one, a unit of a disabled race or that needs a disabled building, are disabled too; a hero template of a disabled unit goes; the lists of races (units, start army, buildings, neutral buildings), of buildings (races) and the building and race lists of `rules.ron` drop what is off. A race left with no unit it can build, or that must start with a disabled unit, is an issue: the mod changes its `start_army`. The same holds for every other list that names rows: a unit's abilities, a spell's `not_with` and `already_able`, a hero template's abilities and spells, a realm's default spells, a wizard's and a garrison hall's races and retorts, a building's discounts, a retort's `excludes`, the lair costs, the ability groups, the outpost's spells and buildings, the sea raid's ships, the AI's spell lists and the spell library of `rules_settings.ron` drop what is off. An item power of a disabled spell or ability is off, and so is an item that has a disabled power or charges of a disabled spell. A rule that names one row it cannot do without (`city_walls`, `trireme_unit`, `alchemy_retort`, the mutation abilities, `endurance`) is a `Conflict` issue when that row is off: the mod changes the rule. The test `nothing_on_offer_names_a_row_a_mod_switched_off` (`c10_patch.rs`) switches off rows of every table in turn and checks that nothing loaded names one (every row with `F4X_DEEP=1`).

The parts are optional and apply in the order change, remove, add, disable and enable (so a layer can park a row it adds itself, a placeholder that holds a number); the layers apply from the game's file up, each over the
result of the one below. A field in `change` is written **whole, as it is written in the file** and replaces the row's field
(a list or a map is replaced as a whole, an `Option` is written `Some(..)` or `None`); a field the row left out is added. `id` and
`num` cannot be changed. A row is read as its own type after the merge, so a field that does not exist or a value of the wrong type is
an issue naming the patch file and `change[id]` or `add[id]`.

Patchable tables (rows with an `id` and a `num`): `races`, `units`, `abilities`, `buildings`, `spells`, `items`, `item_powers`,
`level_paths`, `retorts`, `wizards`, `terrain`, `features`. 
Two tables have another key and no `num` (task 1006). `heroes.ron` is keyed by `unit`, written as a number or as the id of the unit in
quotes (the same row whichever way a patch writes it); `realms.ron` by `realm` (`Nature`). `change` and `remove` name the row by that key;
`add` gives a complete row, keyed the same way, and puts it **last**. A hero's type is its row among the templates, so a hero a mod adds
comes after the game's and the others keep their types. A new hero is two rows of two files: its unit in `units.ron` and its template in
`heroes.ron`; a hero unit without a template, or a template whose unit is gone, is a `Missing` or `Dangling` issue naming `heroes.ron`.
The realms are a closed list that every realm has a row of: a mod changes a realm's row (its colour, its default spells) and cannot
add or remove one (the check of `realms.ron` refuses it).

A file that is **one record** (`rules.ron`, `battle.ron`, `lairs.ron`, `ai_strategy.ron`, `ai_battle.ron`, `rules_settings.ron`,
`unit_estimate.ron`) is patched by a file that begins with the word `Patch`:

```ron
Patch(
    upkeep_turns: 60,                  // a number, a list, a map, an option, a tuple: replaced whole
    casting_range: (base: 12),         // a struct on both sides: merged field by field, the rest stays
)
```

A file of a higher layer that does not begin with `Patch` is a complete file and replaces the record (the layer below it,
patches included, is gone). A field that does not exist or has the wrong type is an issue naming the patch file and the
top-level field. Lists and maps of a record are replaced whole; a list of rows inside a record (the levels of `rules_settings.ron`)
has no patch of its own.

### Numbers

Rows are referred to by number in the game (`abilities: [9, 45]`, saves, `docs/KNOWLEDGE.md` on numbers). So:

- A shipped row keeps its number whatever the mods do.
- A row a mod adds says its own `num`. It must be one no row of the table has had, shipped, added or removed, or the load is
  refused; so two mods that are played together pick different numbers (the example mod uses 1000 and up). The version mods are exclusive
  and hold no rows of their own to number; they switch off or change the base's rows.
- Everything refers to a row **by its number**, a mod's rows too, with the name as a comment (`abilities: [9 /* flying */]`).
  A name where a number belongs is refused. `change` and `remove` name a row by its number.
- `remove` never renumbers (the rule of `content-policy.md` R6): the row is taken out and its number stays empty, and no row
  added later may take it. The registries already
  hold gaps. A removal is refused when something still refers to the row: the rules are checked without it and each
  reference to nothing is an issue naming the row that refers.

### Order and conflicts

Shipped game first, then the mods in list order; each patch is applied to the result of the one before. Two mods that change
the same field of the same row is not an error (the later wins) but is **reported**: the loaded content carries a note for each
(`Content::notes`: the file, `row_id.field` or the path of a record's field, the earlier and the later layer's file), which the mods
screen shows (task 1004). A complete file between the two forgets what was set below it. A patch that
names an id nothing has, a field the row lacks, or a row twice in one patch is an issue (Refuse), with the mod, file and path.

## Assets

Every picture and sound the client reads (`assets-local/art`, `assets-local/audio`, sprite packs; the fonts are embedded in the program and not moddable) goes through one lookup that tries
the active mods' folders last-to-first (in each mod `assets/`, then `assets-local/`), then the player's own extracted assets (`Art::with_mods`, `Audio::scan`; a sound is found by archive and number, so `assets/audio/soundfx/002_mine.ogg` replaces entry 2). A mod's picture replaces by path, so
`assets/art/units/<race>/<unit>.png` is that unit's picture. Rules:

- The mod's pictures are loose PNG files or the sprite packs of `docs/local-assets.md`; a loose file wins over a pack of the
  same folder in a lower layer.
- Audio: the formats the client already plays plus ogg for music; a mod song replaces the song of the same name.
- No original-game art or sound is ever in the repository (`docs/local-assets.md`); a mod ships its own.
- A picture or sound that a row of the mod's own client files names (`unit_art.ron`: the sprite sheet and the portrait; `spell_art.ron`:
  every picture; `sound.ron`: a spell's cast sound, a unit's step and blow, a global spell's piece: each a path under the audio folder without its extension, `soundfx/093` or the mod's own `mymod/zap` for `assets/audio/mymod/zap.ogg`) and that no layer has (the mod's `assets/` and `assets-local/`, the
  other active mods', the player's tree) is a Missing issue of that mod's file at `unit <number>` or `spell <number>`, with the file looked
  for (`asset_check::missing_assets`, `Element::Asset`): the row plays without it. The start lists it with the other left-out parts
  and the mods screen shows it with the mod's other issues. When no sound file is found at all the game is silent and no sound is
  missed; the pictures of a mod's rows in the content files (`items.ron` and the like) are not looked for yet.

## Text and languages

`text/<lang>/*.ron` of a mod is merged key by key over the language's files (`docs/text.md`): a key of a mod replaces the
game's, the other keys stay (`f4x_lang::text::load_texts` over the folders, the last mod first). `text/<lang>/name/*.ron` is merged
row by row; a row is keyed by its **number** (`120: "Orc Archers",  // orc_archers`), so a new unit has a name
without its number being known (`f4x_lang::names::Keys`; an id no row has stops the load, naming the file). The city names of a
race and the names of a hero unit are keyed the same way (by race, by unit). English is the fallback of every language. A mod
may add a language folder with its `language.ron`; it appears in the Language menu. A row with no name in any language stops the
start (`Names::problems`); the mods screen will show it per mod (task 1004).
Help topics (`text/<lang>/help/help.ron`) are merged by `index`, a topic of a mod replacing the game's of that number. Event sentences (`text/<lang>/message/event_texts.ron`) are merged by `(event, voice)` the same way, a mod's sentence replacing the game's; where no layer has a language's file, English is read.

## Client data

`client/*.ron` of a mod lists the rows it adds or replaces; a row it does not name stays as the game has it. A row is found by
the **number** of the thing it shows (`unit_art.ron`, `wizard_art.ron`, `race_art.ron`, the items of `icon_art.ron`, the maps of
`sound.ron`, the spells of `spell_art.ron`, whose pictures are replaced whole while the `shared` pictures are added), by its key
(`icon_art.ron`'s `battle_info`) or by its number as a help screen (`help_screens.ron`). `client_settings.ron` names the switches
it changes (and may name a language).
`hotkeys.ron` of a mod is a default: it goes after the game's and before the player's own in `settings/`, never over them.
The font colour files are made by tools and are not read when the game runs. (Rows are not removed from these files; a row
no unit has is never asked for.)

## The mods the game ships

`mods/` at the root of the workspace holds the mods the game ships. `caster_of_magic` is an overhaul (below); `half_upkeep` and `cavalry_halberdier_abilities` were settings until task 1009 (the Custom screen had
a switch for each; a mod is the same change as a patch of `units.ron` and needs no code, which made them the first test of the mod system).
Both are plain `change` patches by row number:

| Mod | What it does | What it replaced |
|---|---|---|
| `half_upkeep` | the 27 spearmen and swordsmen rows (`kind: Normal`, id ending `_spearmen` or `_swordsmen`) get half their food and gold upkeep, in halves (3 gold becomes 1.5) | the setting `half_upkeep` and `UnitView::upkeep_share` |
| `cavalry_halberdier_abilities` | the orc cavalry gets First Strike, the beastmen, dark elf, draconian, dwarven, high elf, Klackon and orc halberdiers get Negate First Strike (the other cavalry and halberdiers have them in their rows) | the setting `cavalry_halberdier_abilities`, its `targets` lists in `rules.ron` and its code in `apply_content_settings` |
| `large_city_walls` | city walls stand round the houses, six by six squares in battle instead of four by four (`city_wall.ring` and `gate` of `battle.ron`) | the shipped ring of task 733, taken out of the base game by task 1037 |
| `original_1_3` | Master of Magic 1.31, a version of the original (`version_of`): the setting set a new game starts with is the 1.31 set, the only set on offer | task 1067; `docs/mod-versions.md` |
| `community_patch` | the community patch (1.6): the rule set `v160` as the only set on offer | task 1067 |
| `warlord` | Caster of Magic: Warlord (`version_of`): Caster of Magic's rules, spells, retorts, heroes and items on top of Warlord's own units, buildings, races and item powers, which are the base's | tasks 1038, 1065; `docs/warlord.md` |

What the move changed: the effect is in the rows, so every reader sees it (the unit screens, the estimate, the AI, the battle) with no
special case in `f4x-core`; a game's mods are chosen on the mods screen (or `--mod mods/half_upkeep`), recorded in its save, and no longer a switch inside the game; the rule set "MK's mod"
(`rules_settings.ron`) no longer turns the two on. Tests: `crates/f4x-def/tests/it/c12_shipped_mods.rs` (each mod loads over the
shipped content, changes what it says and nothing else, the two together do what each does in either order) and
`crates/f4x-ai/tests/it/mods.rs` (the AIs play on with every shipped mod on).

**Caster of Magic** also has its own random events (`docs/events.md`, last section). **Caster of Magic** (`mods/caster_of_magic`) follows Seravy's mod, version 6.08 for DOS, as far as content can say it. It removes
nothing: the original's units, buildings, spells, retorts and items keep their numbers and take Caster of Magic's values where it has
the same thing under the same name (wherever its tables moved it); what it brings new is **added** (`add:`), each with its `num`:
units, heroes, three buildings, spells, three retorts and premade items. Its settings are its own files: change them by hand. Its settlers are the original's but for their cost (the race table of the program: 150, Barbarians and Nomads 100,
Lizardmen 120, Dwarves 200; the Lizardmen's move 2) and the Swordsmen the new outpost gets as garrison. High Men pay 15% less for every building. Its minerals and terrain are the program's: what each ore
Taxes, Dwarf taxes (`tax_percent` of the race), Halfling research (`research_per_citizen`), the unrest between the races,
the Cathedral's nightshade bonus, the Colosseum's fame, the Amplifying Tower's skill and the terrain its buildings need are the program's too.
gives, where it lies, Orihalcon (`recruit_ability` of a feature: the ability a unit trained there gets), 7% production
for mountains and 10% for a chaos node. It sets fields the two small mods set too, so loading them
together reports those fields (the later mod wins). What it cannot say: tasks 1016 to 1019.

Its pictures are original-game art and not in the repository: `python3 -I scripts/com_mod_art.py` copies them from the DLC.
The base's art tables name them, so they go into the player's own `assets-local/`; the few that Warlord draws differently under the same name (four units and the Colosseum) stay in the mod's `assets-local/`, which the lookup tries first. Without them the new units, buildings and abilities have no picture. How added things get pictures: a row by the thing's number
(`client/unit_art.ron`, `client/icon_art.ron`) names files under the mod's asset folders, which the mod brings under names of its own
(`assets-local/art/units/carrack/`, `assets-local/buildings/colosseum_00.png`, `assets-local/ability/logistics_00.png`).

## Saves

A save records the active mods in order (`mods:` in the save, left out when there are none): the id, the version and the hash
of each mod (`Mod::hash`: the mod's `.ron` files by path and bytes; pictures and sounds are not in it, as they do not change how
the game plays). A strict load compares them with the active list (`modding::differences`): a missing mod, a mod that is
active and was not in the game, another version, changed files and another order are each an issue of the save at `mod <id>`
(or `mods`), all listed together. The whole-content fingerprint stays as the last check and says nothing more when the mods
already did. A save from before mods has none, and loads where no mod is active.

The list that refuses the load offers three answers: cancel, **load with its mods** and **load anyway** (no check). Loading with
its mods looks the save's mods up by id among the mod folders the client has at hand (`mods/` and the ones given with `--mod`),
plays with exactly those from then on (everything a mod changes, as the mods screen does), and checks again; what cannot be found
is told in the list, with nothing more offered. A save that does not load after all leaves the mods as they were. A mod can be turned off for new games only; an old save always asks for its own list.

## Tools and tests

- `f4x-tools validate --mod DIR ...` takes mod folders in load order and prints the issues of the merged result and the fields two
  mods set (`modcmd.rs`).
- `f4x-tools mod new <id>` makes the folder and a manifest; `f4x-tools mod hooks` lists the hooks a spell may name.
- The example mod lives in `mods-example/example/` and is a test: it changes a unit, adds a unit (with a picture, a sound and a name
  in two languages) and takes a building out; it is loaded on top of the shipped content, a game is played, a save is loaded
  back with the mod and refused without it (`crates/f4x-ai/tests/it/mod_example.rs`, and the tables and names in
  `asset_check.rs`). Each decision above has tests in the crate that does it (`c9_modding`, the patch tests of `f4x-def`, the layer
  tests of the client and `f4x-lang`, `c4_persist`). A name of a row a mod removed is no problem (`Content::removed`).
- The existing tests of `f4x-def` keep reading the shipped content alone (a test never reads a mod).
- A mod can break the AI's assumptions (design.md section 8: the AI plays like a human with the same data); every unit, the shipped ones too, is rated by the
  estimate from its stats and abilities (`unit_estimate.ron`, tasks 899 and 1007), so a mod's new or changed units are rated with no
  table to keep; the ladder's measured ratings are the tool's reference (`crates/f4x-tools/reference/`).

## Not in this work

- New Rust logic, scripting languages, WASM. (If ever wanted: a separate design, a new task.)
- Downloading or publishing mods; a mod browser.
- Mods changing the network or save format.
- Mods changing the original-asset extraction (`f4x-extract`).

## Neutral cities of Caster of Magic and Warlord

The two games differ, so the mods do (`city.neutral` of `rules.ron`, `neutral_buildings` of `races.ron`):

| | `caster_of_magic` (DOS, `MAGIC.EXE`) | `warlord` (Windows, `Caster.exe`) |
|---|---|---|
| Citizens | 1 to 5; above the easiest level one city in five 5 to 9, one more on the next two levels | 1 to 5; above Normal one in five 5 to 9, and every city one more |
| Buildings | the program's table by race and population | `races.ini`, `NeutralStartingBuilding` |
| Garrison (`garrison`) | the dearest melee unit for half the citizens (down), the dearest ranged one for the rest; one of them for all if the other cannot be built; at most 9 | one unit, the dearest ranged one or else the dearest melee one, as many as the citizens but 4 to 9 |

`caster_of_magic` also places 7 neutral cities on a plane of 60 by 40 (`cmp di, 7` in the program), others by
area (`rules_settings.ron`).

No city is bigger than its land holds. Unlike the programs, a city here keeps only the soldiers its player can feed
and pay, as every neutral city does (the race's player runs it like any other).

The DOS manual (`CASTEROFMAGIC.HTML`, changes of 3.21) states the garrison rule; the numbers of citizens and the
building table are read from the program of the copy (6.08).
