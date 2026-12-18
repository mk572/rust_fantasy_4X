# Base game as the union, version mods that switch off

Status: decided by the owner on 17 December 2026; task 1062 (`disable`, `enable`) is built, the rest is not. Tasks 1062 to 1069 in `docs/TASKS.md`.
Changes `docs/modding.md` ("The mods the game ships") and `docs/warlord.md` ("Adds, never replaces") once built.

## Goal

Today the base game is the original (about 1.31) and `caster_of_magic` and `warlord` **add** rows on top; both pick numbers from 1000 up
and are not played together because their numbers collide. The change turns this round:

- The base game holds **the union** of the content of the four reference versions: the original 1.3, the Community Patch,
  Caster of Magic and Warlord (their units, heroes, buildings, spells, retorts, items, races, abilities).
- A **version mod** (`original_1_3`, `community_patch`, `caster_of_magic`, `warlord`) **switches off** what its version does not have
  and patches the values where the version differs from the base.
- With no version mod the player has the whole union (the sandbox). A normal game is one version mod, exactly one: the four exclude each other.
  Other mods (`half_upkeep`, ...) go on top of one of them.

## Decisions

1. **The base is built on Warlord's data.** Warlord is the largest of the four and holds most of the others' things, so the base takes its
   rows and values; the other version mods overwrite them where their version differs (`change`) and switch off what they lack (`disable`).
   A thing two versions share under the same name is one row (rule 1 of the content rules).
2. **The numbers are refreshed and the gaps closed** (owner, 17 December 2026): every table is renumbered once, without gaps, in a
   fixed order, by one throw-away script that also rewrites every reference by number (rows, `.ron` content, client files, name
   and help tables, art tables, mods, the example mod). This is the one time the "a shipped row keeps its number" rule is set aside;
   afterwards it holds again. The script is not kept (`docs/KNOWLEDGE.md` on one-time importers).
3. **`disable`, a new part of a table patch**, beside `change`, `remove` and `add`: `disable: [ 34 /* bard */ ]`. A disabled row stays in
   the table with its number and its name, and the game treats it as not existing:
   - it is not offered (build lists, spell books and choices, hire lists, new-game choices of race and retort, item crafting), not rolled
     (events, lairs, neutral cities, found items, mercenaries) and not chosen by the AI, which sees the same lists a human does;
   - **cascade:** what only a disabled row gives goes with it, computed by the loader and not written in the mod. A building whose
     `requires` is disabled is disabled; a unit that needs a disabled building, belongs to a disabled race or is a disabled hero's is
     disabled; a race with no unit it can build is refused (an issue); a reference to a disabled row in a list (race unit lists, `requires`,
     premade items, spell picks of a wizard) is skipped, never an issue;
   - a save that holds a disabled thing keeps it and plays on (the thing exists, it is only no longer offered); a save records the mod list as before.
   `remove` stays for what a mod must take out for good (its number stays empty, as `docs/modding.md` says).
4. **Disabled is data, not a flag in the row**: the loaded `Content` carries the set of disabled numbers per table (`Content::disabled`), so a row a
   mod enables again (a later mod's `enable` list) is the same row. One reader, `Content::is_on(table, num)`, is the single test (no code lists disabled things).
5. **The four version mods exclude each other** by a manifest field `version_of: "<game>"` (only one active mod may carry it; the mods screen
   switches the old one off when another is turned on). The rule-set presets `1.31` and `1.6` of `rules_settings.ron` (game-settings.md) moved into
   the mods that are those versions (MK's mod is deprecated): `original_1_3` and `community_patch` carry their rule values as a `Patch` of `rules.ron` and `rules_settings.ron`.
   What the base holds of rules is the default for a new game with no version mod.
6. **The rules and values a version differs in** (the ruleset booleans such as `death_immunity_exceptions`, numbers such as `max_tile`,
   the map generator) are patched by the mod, never switched in code (content rule 3).
7. **Saves:** no old save is carried over (owner's decision). The game goes to version **0.2.0** with this work; saves of 0.1.0 are refused
   as `docs/ecs-structure.md` section 3.9 says, and the fresh-game fixtures and the pinned digests are refreshed.
8. **Tests read the content.** A test that breaks because the content changed is badly written: it is rewritten to read the content
   and check that the game does what the content says, never moved to the new literal (`docs/rust_coding_rules.md`, `docs/testing.md`).
   Every test found failing in this work is treated so.

9. **Mods keep adding.** `add` stays as it is in `docs/modding.md`: any mod, a version mod too, may add units, buildings, spells, races
   and the rest with new numbers. The version mods use `change` and `disable` because their content is already in the base, but nothing
   in the mechanism limits what another mod adds. After the renumbering the numbers a mod may pick are the ones no row of the table has had;
   the example mod's range (1000 and up) stays clear of the base.

## Built so far: the two original versions (task 1067)

`mods/original_1_3` (`version_of: Master of Magic 1.31`) and `mods/community_patch` carry the rule set of their version as a `Patch` of
`rules_settings.ron` that replaces `setting_sets` with the one set of the version, which is then the set a new game starts with; the
label of the set (`custom.set_<id>`) is in the mod's `text/`. `caster_of_magic` and `warlord` are marked `version_of` too, so the
four exclude each other. **The base content has no sets** (`setting_sets: []`; the levels hold 1.31's values) and **MK's mod set is
deprecated** (17 December 2026; to be rebuilt on the Warlord rules, task 1071). The soak takes `--rules ID`, the id of a version mod,
and loads it; the tests of the setting sets read the sets from the version mods (`f4x_def::testdir::version_settings`). Still to do: the rows
where 1.31 and the patch differ (volcano and mountain costs, the Mountaineer, `docs/divergences.md`) as `change` patches of one of the two mods.

## Renumbering (task 1065, first part)

`abilities`, `buildings`, `spells` and `level_paths` are numbered from 0 without gaps (they had the original game's internal numbers, 1-based
with a hole at ability 102); the other numbered tables already were. The map is monotone, so the order of every list is unchanged. The
version mods' rows moved with it. `terrain` and `features` stay 1-based: their ids are not `Id<T>` and 0 means "none" on a tile.
`scripts/sound_table.py` names the global enchantments by id and reads the rows in file order, so it writes the current numbers.

## The union base (task 1065, second part; 1066)

The base now holds the union: Warlord's rows and values (races 14..17 included), plus the rows only Caster of Magic has (units 327..342, item
powers 72..78 and 83, spell 255; the four units both mods have are Warlord's). The numbers are closed. Every version mod is a set of `disable`
lists (cascading) and `change` rows that restore the version's own values; `warlord` was `disable` lists only until 19 December 2026; it now holds Caster of Magic's files with Warlord's own tables left alone (`docs/warlord.md`, "On top of Caster of Magic"). Orihalcon (feature 23) is in the base, as `features` is a registry too (`disable` works on it); the versions that lack it switch it off. `terrain` stays a plain table that refuses `disable`: no version drops a terrain. Names and help for the shared rows are Warlord's in the base; the other
version mods carry the old names and help (`text/en/name/*.ron`, `help/help.ron`) as overrides. The art tables of the units, spells, races and
icons are in the base (`client/*_art.ron`); their pictures stay in the mods that bring the rows.
The tests play the **base with `original_1_3`** (`f4x_def::testdir::shipped`, one version is always in play); `shipped_base` is the sandbox and
is what the tests of the patch machinery read. A name, art or sound table may hold rows the version in play has switched off.

## Order of work

1. The mechanism (`disable`, cascade, `Registry::is_on`, `version_of`), tested on `mods-example/example`.
2. The base becomes Warlord's rows (with the original's and Caster of Magic's things Warlord lacks added), renumbered without gaps.
3. `warlord` becomes nearly empty; `caster_of_magic` becomes its patches (`change`, `disable`).
4. `original_1_3` and `community_patch` mods, the rule-set presets moved out of `rules_settings.ron`.
5. Mods screen, tests (each version mod loads, plays and equals the old content of its version in every value the old mods set), docs, pins, hashes.

## Risks

- A union base bloats every list a human sees without a version mod; the sandbox is meant for that and the start menu says so.
- Tests that read the shipped content alone now see the union: a test with a count or an order of the old base breaks (the content rules already forbid that).
- The AI's `unit_estimate.ron` rates every unit from stats, so new rows need no table; the drift pins move once at step 2 and 3 and are refreshed by `scripts/refresh_records.sh`.
- Warlord's art is 37 MB of local assets: the pictures stay in the mod folders, the base rows name them, so a base row's picture may be missing without its mod (a `Missing` issue that degrades).
