# Modding

A mod is a **folder of `.ron` files and assets**, no Rust and no scripting. It can change the content tables, the
settings, the AI's numbers, art, audio, text, languages and client data. It cannot add a rule the engine has no
primitive for. Files and hooks: [`modding-reference.md`](modding-reference.md). Examples: `mods/`.

## Layout

```
mods/<mod id>/
    mod.ron            manifest
    content/           patches of the content
    ai/                patches of the AI's settings, only in a mod made elsewhere (see below)
    client/            client data (hotkeys, art tables, sound, colours)
    text/<lang>/       text and names; a new folder is a new language
    assets/            own art and audio, committed
    assets-local/      imported from the player's copy of a game, gitignored
```

```ron
(
    id: "dark_ages",               // [a-z0-9_], the folder's name
    name: "Dark Ages", version: "1.2.0", game: ">=0.1.0",
    author: "...", description: "...",
    requires: [("core_fixes", ">=1.0.0")],   // active and loaded before
    compatible: ["light_ages"],
    version_of: Some("Master of Magic 1.31"),   // only for version mods
)
```

**The AI's settings of a mod.** A mod that needs the computer players to play otherwise says so in the AI's crate, not in
its own folder: `crates/f4x-ai/mods/<mod id>/ai_strategy.ron` and `ai_battle.ron`, as `Patch(...)`. Every future mod
of the game does it there. The files are built into the program (build it again after a change), and a frozen reference
AI keeps its own copy of them. Only a mod made elsewhere, which cannot add to the crate, brings them in its folder
`ai/`; `soak-versus` refuses such a mod, as the reference has no copy of them.

## Load order and compatibility

- Mods come from `mods/` and `--mod DIR`; the active list and order are in `settings/mods.ron`. The shipped
  game loads first, then each mod; a later one wins.
- Two mods go together only if one lists the other in `compatible` or `requires`; otherwise the player may
  "load anyway" (`--mods-anyway`).
- The start menu's *Mods* screen lists, orders and switches mods and shows manifest and content problems. OK
  applies at once and starts a new game; if the new list does not load, nothing changes.
- Two mods setting the same field is allowed but reported.

## Version mods

The base content is the **union** of the original 1.3, the community patch, both Casters of Magic and Warlord, built
on Warlord's rows. A **version mod** (`version_of`) switches off what its version lacks (`disable`) and restores
its values (`change`). At most one is active; the mods screen turns the other off, and nothing lifts the
conflict. Without one the player has the whole union (a sandbox). Tests play the base with `original_1_3`
(`f4x_def::testdir::shipped`; `shipped_base` is the sandbox).

A version mod also carries its rule values as `Patch`es of `rules.ron` and `rules_settings.ron`, including the
one setting set a new game starts with.

## The patch

A content file has the shipped file's name. A file starting with `[` replaces all rows; with `(` it patches:

```ron
(
    change: [ (num: 39 /* dwarven_swordsmen */, cost: 40, level_path: None) ],
    remove: [ 34 /* bard */ ],
    add:    [ (num: 1200, id: "ogre_shaman", ... a complete row ...) ],
    disable: [ 35 ],
    enable:  [ 36 ],
)
```

Applied in the order change, remove, add, disable, enable. A field in `change` replaces the whole field; `id`
and `num` cannot change. Unknown fields, ids or duplicate rows are issues naming the mod, file and path.

- **disable** keeps the row (saves and names still find it) but no list offers, rolls or chooses it, the AI
  included. It cascades: buildings, units and heroes depending on it go off, and lists drop it. A race left
  unable to build anything, or a rule naming a disabled row it needs, is an issue. At least one race stays on; a
  plane left without a race of its own takes those of the other (`Rules::race_lives_on`). `terrain.ron` refuses it.
- **remove** takes a row out; its number stays empty, and a removal still referred to is refused.
- Patchable tables: `races`, `units`, `abilities`, `buildings`, `spells`, `items`, `item_powers`,
  `level_paths`, `retorts`, `wizards`, `terrain`, `features`. `heroes.ron` is keyed by `unit` and `realms.ron`
  by `realm` (rows can be changed, not added or removed). A new hero needs a unit row and a template row.
- **Record files** (`rules`, `battle`, `lairs`, `rules_settings`, `unit_estimate`, and the AI's `ai_strategy`
  and `ai_battle`) take `Patch(field: value, ...)`: values replaced whole, structs merged field by field. `More([...])` as the
  value of a list adds to its end. A file without `Patch` replaces the record.

## Numbers

Everything refers to a row by its **number**, with the name as a comment. Shipped rows keep their numbers; a mod
adds rows with numbers no row has had (Warlord uses 300 and 1000 up).

Up to 197 a unit's number is the one of the original game's unit table (1.31 and the community patch). The tables
of the mods number some units otherwise, so a unit of a Caster of Magic or of Warlord says its row there in
`source`, with the original's name as a comment: `(num: 158 /* fire_elemental */, source: Some(153 /* Fire Elemental */), ...)`.
No rule reads it. A unit without a row of its own has no `source`; no two units share
one. The settlers of a race have none where the mod has one Settlers unit for all races (`divergences.md` section
60). `scripts/mod_sources.py` compares by it; never pair units by name or by likeness.

## Assets, text and client data

- Art and sound are looked up in the active mods (last first, `assets/` then `assets-local/`), then the player's
  extracted assets. A missing asset that a mod's row names is reported; the row plays without it. No original
  art or sound is committed. Fonts are not moddable.
- Text is merged key by key, names by row number, help by topic, event sentences by event and voice; English is
  the fallback. A row with no name in any language stops the start.
- `client/*.ron` rows are matched by the number of what they show; hotkeys sit between the game's and the
  player's.

## Extensible lists in the content

- `rules.ron`: `magic_levels` and, with three entries, `mineral_amount_percent`; `climates`, any number, each with an `id` its name is found by (the settings
  are grey with one level). Level words are text keys `options.magic_<id>`.
- `rules_settings.ron`: `land_sizes`, and difficulty `levels` (easiest first; `id`, `rank`, never falling, that the rules read
  as the difficulty number, the figures). A version replaces the list whole.
- `threat.clocks` of `rules.ron` changes how raiders and monsters are timed.
- `spell_prices` of `rules.ron`: what makes spells cheaper or dearer (`cause`: an enchantment kept by `Anyone`, the `Payer` or `Others`, an event, casts since time stopped, much land and many wizards), for which `spells` (one spell, a realm, a kind) but `except`, and by which `share` (parts of so many) for each step.
- `second_strike` of a spell of the map: while its caster keeps this enchantment, the named `spells` strike again with `percent` of their strength. `UnitHits` gives hit points to a whole unit, shared among its figures; `ToHit` and `ToBlock` are in percent points (10 is the "+1" the player reads), as are `MeleeToHit`, `RangedToHit` (thrown too), `ShotToHit` (shots alone) and `ThrownToHit`.

## Shipped mods

| Mod | What |
|---|---|
| `original_1_3` | Master of Magic 1.31 (version mod) |
| `community_patch` | community patch 1.6 (version mod), see `community-patch.md` |
| `caster_of_magic` | Caster of Magic I: the DOS mod, 6.08 (version mod); art from the setup program or `f4x-extract mod-art` |
| `caster_of_magic_2` | Caster of Magic II: Caster of Magic for Windows, 1.5.12 (version mod), see `caster-of-magic-2.md` |
| `warlord` | Warlord (version mod), see `warlord.md` |
| `more_stuff` | More Stuff on top of `caster_of_magic_2`: seven races, units, buildings, heroes, creatures, spells and score options, see `more-stuff.md` |
| `half_upkeep` | half upkeep for spearmen and swordsmen |
| `cavalry_halberdier_abilities` | First Strike and Negate First Strike for the rows that lack them |
| `large_city_walls` | 6 by 6 city walls in battle |

Neutral cities differ per version (`city.neutral` of `rules.ron`, `neutral_buildings` of `races.ron`): size,
buildings and garrison follow each program, but a city keeps only the soldiers its player can feed and pay.

## Saves

A save records the active mods (id, version, hash of their `.ron` files; pictures and sounds excluded). A strict
load reports every difference; the player may cancel, **load with its mods** or load anyway.

## Tools and tests

`f4x-tools validate --mod DIR ...` prints issues and doubly set fields; `f4x-tools mod new <id>` and
`mod hooks`. The shipped mods are tested (`c12_shipped_mods`, `mods.rs`, `mod_small.rs`); no other test reads a
mod except the version under test. A mod's units are rated by the estimate, so they need no table.

Not planned: new Rust logic, scripting, downloading or publishing mods, changing the asset extraction.
