# Game settings

Every number and switch a game is played with is in one record, `GameSettings`
(`crates/f4x-def/src/settings.rs`, whose doc comments define each field). It is chosen when the game is made,
saved with it, and the only place the rules read these values from.

## 1. Scope

Settings are game options, not content: a number the whole game is built around (food of a farmer,
production of a worker, combat tables) is a rule or modding matter. A range stops where the design stops
making sense. Sound, animations and other presentation preferences are client configuration
(`client_settings.ron`), not part of the record.

## 2. Difficulty

One control, as in the original. A level fills in the record, including the computer wizards' bonuses
(city output, upkeep, picks, erasure dice). The levels are data: Intro, Easy, Average, Hard, Extreme,
Impossible (`rank` 0 to 5 is what rules that count in levels read). On top of the figures, the AI's temper
is more aggressive on the higher levels.

## 3. Data model

### 3.1 `GameSettings`
`Split<T>` holds a value for the human and one for the computer wizards. Anything a wizard owns or starts
with is split; rules of the world are one value. The AI group applies to computer wizards only.

| Group | Contents |
|---|---|
| `basic` | difficulty, opponents, land percent, magic power, map size, towers, neutral cities, diagonal step cost, original map generator |
| `wizards` | starting gold and mana, picks (split), book caps per realm and in all, Outlanders |
| `human` | what a level takes from the human's cities (production, gold, food, research), adds to their unrest, or gives (production of each city, power of the fortress) |
| `ai` | food of each city, casting skill, growth of rivals of the other plane; percents for growth, outpost growth, production, gold, mana, food, research, maintenance, unit upkeep and cost cut, spell cost, hero experience, fortress lightning; extra defenders; how computer wizards are made (4.8) |
| `world` | lair guards and treasure, neutral city size, conquest toll, raiders, sea raids, monsters, their start turn and strength, raider size, heroes, lairs, nodes, minerals, the bonus minerals of `rules.mineral_bonus` (extra adamantium on Myrror), climate of each plane, site counts, starting view radius, the shape of the land, guards and creatures of lairs, the start of neutral cities (4.12) |
| `rules` | rule switches and limits (4.3 to 4.7 and `divergences.md`) |
| `events` | random events, pressure, frequency, start turn |
| `scoring` | final score percent |
| `starting_units` | settler, magic spirit, trireme |
| `console_cheats` | whether the console's `mode override` may be used |

### 3.2 Levels and "Custom"
`rules_settings.ron` holds the levels, land and map sizes, setting sets and the spell library;
`GameSettings::for_difficulty` returns a level's record. A game is **Custom** when its wizard, human, AI, world,
rule, random-event or score values differ from its level. Map choices, starting units, console cheats and
the other event figures never make it Custom. `basic.difficulty` keeps the level it was based on.

The AI percents apply at the end of the calculation, to computer wizards only: neutral cities and monsters
get none, the fortress and volcano power are not multiplied, nodes and city mana are.

### 3.3 Saving
The record is part of the snapshot, every field with a default. Old saves are not migrated; out-of-range
values are clamped on load. Settings are fixed once the game starts: no in-game editing and no cheat. Values
the content reads as data (ship capacities, arcane cap, ...) are copied into the game's own content at
creation and load.

### 3.4 Use
`setup::NewGame` carries one `GameSettings`; the console's `new` takes `key=value` pairs, so tests and soaks
set any field without a screen.

## 4. The settings

### 4.1 Gold, mana, picks and books
Gold, mana and picks are split. Mana goes into the treasury at the start. A ready-made wizard with picks to
spare gets extra books in its realms, shared evenly (coin flip for the odd one), then random retorts; one
with more books than the cap loses them and the picks are spent again.

### 4.2 Starting units
Three switches, off by default and set by no level or set, apply to every wizard: a **settler** (the race's
own), a **magic spirit** and a **trireme** (on the water next to the capital, on the largest body of water;
none for an inland capital, and the human is told). The units pay upkeep from the first turn. Otherwise a
wizard starts with a capital of four citizens, the race's start army and three buildings.

### 4.3 Units per square and per battle side
`max_tile` is how many units may walk onto a square (twice as many on a tower); units placed by hiring,
summoning or building are never refused for it. `max_battle_side` (1 to 9) is how many fight on a side;
the rest of a larger stack are a reserve.

### 4.4 Spell of Mastery
`all`, `human_only` or `off`. A wizard it is closed to is not offered it in research and cannot cast it; with
`off` the game ends only by conquest.

### 4.5 Random events
On or off (off on Intro), a frequency of half, normal or double, and a first turn. Pressure is the turns
since the last event times the level's percent; an event fires when a roll of 512 is at most the pressure.

### 4.6 Spell of Return
`all`: a banished wizard starts casting it (a computer wizard with too little skill or no mana resigns).
`human_only`: a computer wizard is defeated at once. `off`: banishment is final.

### 4.7 Fleeing
Each fleeing unit is lost with 50% chance, a hero with 25%; sleeping, confused and webbed units are always
lost. With `safe_flee` (on at Intro and Easy) the side on turn loses nothing.

### 4.8 How computer wizards are made (`ai.wizards`)
**`Original`** (the original's `Init_Computer_Players_Wizard_Profile`):

1. Draw a ready-made wizard not yet taken (`randomise`).
2. With `consolidate_percent`, merge opposed realms into one.
3. Erasure dice by level take books or retorts away.
4. With four or more wizards above Normal and no Myrran drawn, make one or two Myrran (three books for the
   retort; `myrran_rule`). At most two Myrran presets are drawn.
5. Refill to the pick budget: mostly books, else a random retort.
6. Take a banner matching the main realm.
7. Starting spells as usual, plus a known summoning spell of the main realm and, from Hard, one to research
   (`spell_library`).

**`Ready`**: a ready-made wizard as it is. **`Scratch`** (Caster of Magic): made from nothing by
`rules.ron` `scratch_wizards` (focused one-realm or paired two-realm books, retorts to match, then random
buys of books and retorts; the number of Myrrans is kept in the allowed range), taking the name and portrait
of the closest ready-made wizard. `extra_defenders` adds units to a computer capital.

### 4.9 No Myrror (planned)
A one-plane game: no towers linking planes, no Myrran retort, wizards or plane spells, and the map,
client and AI must treat one plane as normal.

### 4.10 Hardcore mode (planned, task 790)
No undo, `spell_of_return = off`, and one continuously written save that cannot be reloaded from earlier.

### 4.11 Taken units
`taken_units_die`: a unit taken by Possession or Creature Binding dies for good when the battle ends, whoever
wins, and its wounds are permanent. Off in the original game and the Community Patch, where the unit dies only
if its taker wins and else goes back; on in Caster of Magic I, II and Warlord, as those have it.

### 4.12 The shape of a new world (`world`)
Every version has them; with the values of the levels a world is the one it was without them.

- **Climate** (`climate`, `climate_myrror`): one of the content's `climates`, for each plane. Myrror has that of Arcanus
  until its own is chosen. It also counts in play (land that changes, droughts, frozen battlefields), by plane.
- **Minerals** (`mineral_level`): poor, fair, rich.
- **Land**: `single_continent` makes one continent of all the land of a plane; else `max_continent_percent` is the most a
  continent may have of the land the plane is to have (100: no limit). Small limits leave less land than asked for,
  since the channels need room. Islands still grow round nodes, towers and starting cities.
- **Water**: without `inland_lakes` no lake is placed, no river ends in one, and water inside the land of up to
  `map.lake_most_squares` squares becomes land. Without `polar_caps` the edges of the map are open sea.
- **Guards**: `tower_guard_percent`, `strong_guard_percent` and `weak_guard_percent` multiply the budget of the guards,
  on top of `lair_guard_percent`. Nodes keep the general percent.
- **Creatures** (`lair_realms_off`): realms whose creatures stay out of lairs and towers. A site whose table has none of them
  takes them in equal parts; with none switched on the rules stand. Nodes keep their own realm.
- **Neutral cities**: the starting population is brought between `neutral_city_least` and `neutral_city_most` (and never
  above what the site feeds; where the two cross, the least holds); with `neutral_advanced_buildings` they start with every building of their list.

## 5. The screens

### 5.1 Options step
Difficulty, opponents, land size, magic power, map size and generator, and a **Custom** button. Choosing a
difficulty keeps the changes made by hand.

### 5.2 Custom screen
`custom_screen.rs` shows every row of `f4x_def::settings::row::rows` in tabs (Version, Difficulty, Wizards,
Races, Map, Lairs and raids, Economy, Magic, Battle, Units, Diplomacy and events). Click steps a value on, right
click back. A label has to fit beside each of its values in every language (a test measures it).
It serves the next game, the default settings and, read-only, a running game. The Version tab of the next
game has the map seed (digits; empty is random; same seed, settings and wizard give the same game).

### 5.3 Setting sets
Three layers: difficulty level, a **setting set** (a version, patch or mod), and changes by hand (shown in
red; what Apply or a level change altered in green).

- A set names only what it changes, by row id. The base content ships none; the version mods
  (`mods/original_1_3`, `mods/community_patch`, `modding.md`) each bring one.
- Players' sets are files in `settings/sets/`:
  `(name: "Big battles", changes: {"max_tile": 18, "spell_of_return": "human_only"})`. Unknown settings and
  values out of range are refused.
- **Load** lists a file; **Save** writes the differences from v1.3 at the chosen level; **Apply** keeps the
  changes by hand, **Apply with Override** drops them.

### 5.4 Score options
A mod may offer a list of its own in place of the custom settings: `score_options` of its `rules_settings.ron`
(`f4x_def::settings::score_option`). Where the list is not empty, the Custom button, the default game settings and
the settings of a running game open `score_option_screen.rs` instead of the Custom screen, so the rows of section
5.2 are not offered there.

- An option has a number (`num`, 1 to 127), the factor of the score (`score_percent`), the numbers it cannot be
  chosen with (`excludes`; one side is enough) and what it changes (`changes`, by row id: `Set(5)`, `Percent(167)`
  of what the level and the map give, `PercentAtLeast(40, 2)`).
- What no row holds is in `rules` (`OptionRules`): on which plane the computer wizards start, the budget of the
  tower guards, the human on the largest continent, races and tempers no computer wizard has, its wish for war on
  the human, spells every wizard starts with cast, banned and changed spells, what lairs hold, a poorer start, a later
  clock, stronger monsters and raiders, what computer wizards leave alone, and wars and peace that the scenario sets;
  what fortresses start with, corrupted land, the spells of retorts, a master wizard, books taken from a fallen wizard,
  how outposts like their land, treaties at the start, a hero of the human, and changes of the battles (`BattleOptions`).
  Each field is explained in `score_option.rs`. `World::option_rules` puts those of the chosen options together; what
  is a change of the content is made once, when the game is set up or loaded (`option_effect::change_content`), and what
  changes the new world once it stands (`World::start_with_options`).
- Against The Worlds and Final War set treaties by rule, which the game otherwise never does (`design.md` section 8):
  the player chose the scenario.
- Bans of races (`ai_races_banned`) hold for the computer wizards' first cities alone. The screen refuses the one that
  would ban the last race (`Content::leaves_a_race`).
- An option without `changes` and `rules` is not built yet: it is shown greyed out and cannot be chosen.
- `score_option_tabs` sorts them into the tabs of the screen, each option in one tab; an option that a mod adds names its tab itself (`tab`). A tab's name is `options.score_tab.NUM`.
- A tab may hold any number of options: a list longer than the screen scrolls, and so does a long help text. The rows
  and the setting sets of the Custom screen scroll the same way (`scroll.rs`).
- The texts are `options.score.NUM` and `options.score_help.NUM` in the mod's `text`.
- The chosen numbers are in `GameSettings::score_options`; `SettingsDef::score_percent` multiplies their factors
  into the score of the level.

### Default game settings
The Settings screen's "Default Game Settings" is the Custom screen for what every new game starts from,
stored in `settings/default_game.ron`. A save that does not name a setting takes it from these.

## 6. Adding a setting
A field with a serde default, a range in validation, a row in the row table and its text key. A test fails
when a field has no row. No screen layout code or save migration is needed.

## 7. Validation
Validation lists all problems, not just the first: ranges, picks that can be spent, opponents and features
that fit the map.

## 8. Tests
Save round trip of a non-default record, clamping, each level's values, Custom detection, split values at
setup, one test per switch.

## 9. Not built
Per-event on/off, a list of starting units with counts, stacks above the battle side limit beyond reserves,
no-Myrror and hardcore modes.
