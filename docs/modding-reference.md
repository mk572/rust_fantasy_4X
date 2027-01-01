# Modding reference

For the modder who knows the idea (`docs/modding.md`: what a mod is, how patches, assets, text and saves work). This page is the
list of what a mod may use: the files and their keys, the vocabulary of effects, the hooks the Rust code implements, and the tools.
A mod is data only: `.ron` files and pictures and sounds. Anything a file can say is below; what no file can say needs a change of
the game's code and is not a mod (`docs/modding.md`, "Not planned").

## Tools

| Command | What it does |
|---|---|
| `f4x-tools mod new <id> [--in DIR]` | makes `mods/<id>/` with a `mod.ron` and an empty `content/` |
| `f4x-tools validate --mod DIR [--mod DIR ...] [content-dir]` | loads the mods in the order given over the game's content and prints every issue of every manifest and file, then the fields two mods set (the later wins) |
| `f4x-tools mod hooks` | the hooks of the table below, as the code lists them |
| `f4x-client --mod DIR` | plays with a mod without turning it on in the mods screen (after the screen's mods); `--mods-anyway` accepts mods that do not say they go together (also for `validate`) |

The mods screen of the start menu turns mods on and orders them (`settings/mods.ron`); a change applies when the game starts again.
The mods in `mods/` are working mods; Half upkeep (`mods/half_upkeep`) is the smallest, the two Caster of Magics and Warlord (`mods/caster_of_magic`, `mods/caster_of_magic_2`, `mods/warlord`) use most of what is here: the best places to start.

## Where each kind of file goes

| In the mod | Is laid over | Read as |
|---|---|---|
| `mod.ron` | | the manifest: `id`, `name`, `version`, `game`, `author`, `description`, `requires`, `compatible`, `version_of` |
| `content/<file>.ron` | `crates/f4x-def/content/<file>.ron` | a patch (below) or a complete file |
| `client/<file>.ron` | `crates/f4x-client/content/<file>.ron` | the rows the mod adds or replaces |
| `text/<lang>/...` | `crates/f4x-lang/content/text/<lang>/...` | the keys, names and sentences it sets; a new `<lang>` folder is a new language |
| `assets/art/...`, `assets/audio/...` (imported pictures: the same under `assets-local/`) | the player's `assets-local/` | a file of the same path or the same archive and entry replaces |

## Content files

A **table** file has rows with a number (`num`) and an id (`id`); a mod patches it with `(change: [...], remove: [...], add: [...])`,
rows by number, and every row it adds says its `num`. The shipped files hold the complete rows, which are the best examples.
A **record** file (one struct) is patched with `Patch(field: value, ...)`.

| File | Kind | A row is | Defined in |
|---|---|---|---|
| `races.ron` | table | `RaceDef` | `f4x-def/src/rules/defs.rs` |
| `units.ron` | table | `UnitDef` | same |
| `abilities.ron` | table | `AbilityDef` | same |
| `buildings.ron` | table | `BuildingDef` | same |
| `spells.ron` | table | `SpellDef` | same |
| `items.ron` | table | `ItemDef` | same |
| `item_powers.ron` | table | `ItemPowerDef` | same |
| `level_paths.ron` | table | `LevelPathDef` | same |
| `retorts.ron` | table | `RetortDef` | same |
| `wizards.ron` | table | `WizardDef` | same |
| `terrain.ron` | table | `TerrainDef` | `f4x-def/src/map.rs` |
| `features.ron` | table | `FeatureDef` | `f4x-def/src/feature.rs` |
| `heroes.ron` | table keyed by `unit` (a number or a unit's id), no `num`; `add` puts the row last | `HeroTemplate` | `defs.rs` |
| `realms.ron` | table keyed by `realm`, no `num`; change only | `RealmDef` | `defs.rs` |
| `rules.ron`, `battle.ron`, `lairs.ron`, `rules_settings.ron` (score options: `game-settings.md` 5.4), `unit_estimate.ron` | record | | `RulesConfig` and the structs next to it in `defs.rs`, `rules/lair.rs`, `settings.rs`, `rules/unit_estimate.rs` |

Every struct says in its doc comments what each field means; a field that does not exist, or has the wrong type, is an issue that
names the file and the field. Rows refer to other rows by number, with the name as a comment (`abilities: [9 /* flying */]`), and a list
that holds the numbers of the shipped rows keeps them (`units: [76, 77, "my_unit"]`). A race lists its units, so a new unit of a
race is also a `change` of that race's `units` (see `mods/warlord/content/races.ron`).

A race a mod adds says all of its own in its row, without a `change` of the others: `builds` (the buildings it may build
besides those whose `races` name it), `without` (ships and machines of everybody that it does not build) and `unrest` (for each
other race, `under_us` in that race's cities and `under_them` in its own). A race that does not say it has no unrest with it.

### The vocabulary of effects

What an ability, building, spell or item does is a list of `EffectRule` (`f4x-def/src/rules/effects.rs`): `when`
(`Passive`, `OnCast`), `condition`, `target` and `effect`.

| Part | Choices |
|---|---|
| `condition` | `Always`, `RealmIs(realm)`, `KindIs(kind)`, `SpellIs(Summoning \| Crafting \| Enchantment)`, `Has(ability)`, `LevelAtLeast(n)`, `OfWizard` (the unit is a wizard's), `Sentient` (an enchantment made it so), `OwnerKeeps(spell)` (its wizard keeps this global enchantment), `All(list)`, `Any(list)`, `Not(condition)` |
| `target` | `This`, `Owner`, `AllOwnUnits`, `AllEnemyUnits`, `Tile`, `Chosen`, `UnitsOnChosenSquare`; standing effects of a global enchantment or reform alone: `AllOtherUnits` (everyone else's, also in a battle the wizard has no part in; `AllEnemyUnits` reaches only those that fight the wizard), `AllOwnCities`, `AllEnemyCities` |
| `effect` | `Modify(stat, op, value, types)`, `GrantAbility(id)`, `RevokeAbility(id)` (a battle enchantment's), `Damage(amount, types, resistible, resist_modifier, traits)`, `Heal(n)`, `Exalt(n)` (battle: healing whose surplus is extra hit points), `Slay(realm, modifier, ...)`, `Summon(unit, count)`, `Custom(name, args)` |

A spell says what group it is in with `tags: [Summoning]` or `[Crafting]`; every spell of `duration: Permanent` is an
Enchantment without saying so. `suppresses: [realms]` makes an enchantment of its wizard stop others' overland spells of those realms.

`scaled` (buildings, races, spells; `enemy_scaled` for the cities of others) gives a stat by what the city has: `per` is what
is counted, `ratio` so many for so many, `times` how often, `cap` the most that counts, `halves: true` when the gain is in
halves. Land (`Mineral`, `Terrain`, `Volcanoes`, `WaterSquares`, `ShoreSquares`) counts half where two cities share a square;
`City` counts one. A spell's `builds` is a building its city gets at once, and `keeps_up` one that costs no upkeep under it.

A spell's `trained` list is what units trained under it (or in the city it is on) get: `Grant(ability)`, `Revoke(ability)`, `Modify`, `Cast`, `ByOre`, `Weapons(quality)`, `PerReligiousBuilding(stat, value)`, `Enchant(spell)`, `BetterWeapons(steps)`, `Undead`, `Channel`, `PerStat(stat, from)`, `Rearm`, `Levels(more)`, `FirstLevel`, and around any of them `When(condition, gift)`, `AtFortress(gift)`, `Afloat(gift)`, `Lacks(stat, gift)` (for a unit whose kind has none of the stat), `Ashore(gift)`, `Only(units, gift)`, `Except(units, gift)`, `WithBuilding(building, gift)`, `WithOres(ores, gift)`, `IfUndead(gift)`, `Chance(percent, gift)`. A spell may also name `garrison` rules (what its city enchantment does to the defenders in battle), `war_spells` (battlefield spells in each of its wizard's battles) and `siege_spells`, and count what a city has with `scaled`. `random_shot` (kinds, most) draws a ranged attack for a unit in battle that has none, and `fortress_scorn` lowers what all other wizards feel for the owner of a fortress city.

`OreWeapons` in a city enchantment's `trained` makes the city work the ores in reach as a building with the tag `Weapons` does, and `BetterWeapons(n)` (also in a building's) makes the arms n ores finer. A building with `trains_garrison` gives its `trained` list also to the regular units in its city that lack an ability or enchantment of it, one with `arms_garrison` the arms of new units; both as a turn begins. `retrains` (buildings, reforms, global enchantments) is handed to units already serving by a reform with `each_turn: [Rearm]` once the wizard shares minerals: put an ability into the list that marks who has had it. `trains_in_evil` lets a city enchantment's gifts through under Evil Presence.

An ability's `map_moves` are squares more on the map and not in battle; with `carries_between_planes` its bearer takes its stack to the other plane. Its `on_ground` effects come at sea (`sea`), at a node (`node`), and on any ground `with` one of some abilities or `under` a global enchantment of the owner. With `throwers_only` what an ability adds to the thrown attack is only for a bearer that has a thrown weapon; without it, the bearer gets one.

A spell that calls a unit into a battle may list `summon_gifts`, rows of `(needs: [...], give: ...)` (`MakerGift`):
each row whose needs are all met gives the called unit something for that battle. The needs and gives are those of
`MakerNeed` and `MakerGive` in `defs.rs`: what the wizard knows, holds or has in play, what stands in the fortress
city or lies within its reach, a chance; abilities, values, enchantments, the fortress city's arms and training, undeath
and chaos channels; `Weapons(quality)`. `Ground(kind)` asks for the battle square it is called to (`BattleGround`), `SiteOre(ore)` for
an ore on the map square of the battle. A hero of class `Each` has a `maker` of the same rows, and may have a `strayed` part for a wizard
who lacks the maker's retort: its own gifts, and the summonings that may bring it (`summoned_as`).

`turns_land: Some((on: [classes], becomes: class, deposit: Some((ore, percent))))` changes the land of the square an
overland spell is cast on; a river stays. `lasting_under: Some(spell)` makes a Stasis, or a unit curse of the battle, stay on its target for good if its caster keeps that
global enchantment at the time of the cast. `hovers_after: Some(ability)` on a global enchantment leaves its wizard's units over the
sea that ability when it ends, until they reach land (Wind Mastery). The ability flag `TanglesFeet` holds the enemies beside its bearer that go on
the ground.

### The hooks

`Custom(name: "...", args: [...])` names Rust code. The code lists what it implements (`f4x_core::hook::CUSTOM_HOOKS`); a hook that
is not on the list, or arguments it does not take, is an issue of the spell. A mod can use a hook with other arguments from the
same list, and cannot add a hook. The list as `f4x-tools mod hooks` prints it:

```
unimplemented: no arguments
craft_item: one of: enchant_item, create_artifact
gate: one of: earth, astral
heroism: no arguments
city_effect: one or more of: gaias_blessing, stream_of_life, pestilence, famine, chaos_rift, evil_presence, consecration, natures_eye, dark_rituals, heavenly_light, cloud_of_shadow, flying_fortress, spell_ward, drought, dark_ritual, altar_of_peace, uranus_blessing
battlefield: one of: true_light, darkness, warp_reality, black_prayer, wrack, metal_fires, blazing_march, prayer, high_prayer, terror, call_lightning, mass_invisibility, entangle, mana_leak, blur, gate_of_hades, supreme_light, lightning_storm, rally, breakthrough, beat_of_swiftness, temporal_twist, hurricane, freezing_rain, snowstorm, tabula_rasa, death_reckoning, plague, gloom
terrain_effect: one of: change_terrain, raise_volcano, corruption, enchant_road, warp_node, transmute, earth_lore, floating_island
global_effect: one or more of: nature_awareness, herb_mastery, natures_wrath, wind_mastery, aura_of_majesty, suppress_magic, time_stop, meteor_storm, great_wasting, chaos_surge, doom_mastery, armageddon, just_cause, planar_seal, holy_arms, life_force, tranquility, crusade, charm_of_life, zombie_mastery, eternal_night, evil_omens, detect_magic, awareness, enlightenment, doomsday, roots_of_genesis, rune_array, aether_binding, seismic_mastery, fairy_ring, power_link, divine_order, building_tree, clairvoyance
battle_effect: one of: call_chaos, animate, raise, warp_wood, earth_to_mud, cracks_call, install_trap, bud, sapping_wall, big_red_button, tactical_retreat, tactical_recall, vortex, disrupt, life_drain, wave_of_despair, apocalypse, rust, ice_comet, aether_surge, whispering_echo, conjuring_pact, rocks, puddle, shrapnel, teleport, then a number
recall: one or more of: anyone, hero, refreshed
plane_shift: no arguments
move_building: one of: fortress, summoning_circle
wizard_effect: one of: drain_power, cruel_unminding, spell_blast, subversion
unit_effect: one or more of: spell_lock, black_channels, berserk, invulnerability, black_sleep, holds, web, natures_cures, lycanthropy, chaos_channels, black_wind, stasis, warp_creature, possession, creature_binding, sanctify, land_linking, focus_magic, blood_lust, mystic_surge, holy_armor, shadow_strike, blaze_of_glory, lucky_star, jinx, confusion, frenzy
counter_effect: one of: dispel, disjunction, spell_binding, counter_magic, then a number
summon_hero: one of: hero, champion, torin, resurrection
city_strike: one of: earthquake, call_the_void, divine_judgement, disillusion
world_kill: one of: great_unsummoning, death_wish
spell_of_mastery: no arguments
spell_of_return: no arguments
wall: one of: stone, fire, darkness
```

## The AI's files (`crates/f4x-ai/mods/<mod id>/`)

The AI's settings are its own, not rules of the game: `crates/f4x-ai/content/`. A mod of the game changes them in
`crates/f4x-ai/mods/<mod id>/`, one made elsewhere in its folder `ai/`, with `Patch(...)` as for the records of the
content; one of these files in `content/` is refused. They are no part of what a save compares, so a
save loads after they change.

| File | Holds | Struct |
|---|---|---|
| `ai_strategy.ron` | the levers of the computer players on the map | `f4x-ai/src/setting/strategy.rs` |
| `ai_battle.ron` | the levers of the computer in a battle | `f4x-ai/src/setting/battle.rs` |

## Client files (`client/`)

A mod's file lists only the rows it adds or replaces. It is **not** the `change/remove/add` patch: a row names the thing by its number in the content.

| File | Rows | Merged |
|---|---|---|
| `unit_art.ron` | `(num, picture, figure, portrait, summon)`, each file `Some(file)` or `None`; `summon` is the figure of the summoning scene | by `num`. A file is a path under `assets/` or `assets-local/` without `_NN.png` (`art/example/slingers` is `assets/art/example/slingers_00.png`); a figure's files are `<figure>_<direction>_<frame>.png` |
| `icon_art.ron` | `abilities: {num: (file, position)}`, `buildings: {num: file}`, `items: [(num, file)]`, `missiles`, `walls`, `waterfront`, `sites` | by number; files as above, a building's frames animate |
| `wizard_art.ron` | `(num, pictures, music)` | by the wizard's `num` |
| `race_art.ron` | `(num, townsfolk, score_icon, portrait, gem, hall)` | by the race's `num`; a race without a row has no pictures of its own |
| `spell_art.ron` | `spells: {num: [(file, role)]}`, `shared`, `city`, `glow`, `play`, `curses` | a spell's picture replaces its picture of the same `role`; shared ones are added; `city`, `glow` and `play` say how the spell is shown. Files as above; `Icon`, `Curse`, `CityIcon`, `FieldIcon` and `Ward` are a lasting spell's |
| `sound.ron` | `spells`, `units`, `global_music` maps | key by key |
| `client_settings.ron` | `language`, volumes, `art_scale`, preferences | the fields named |
| `hotkeys.ron` | | the mods' keys are defaults under the player's |
| `help_screens.ron` | by `id` | upsert |

## Text (`text/<lang>/`)

Texts are keys (`docs/text.md`); a mod's key replaces the game's. Names are keyed by the row's **number**
(`name/unit.ron`: `"dwarven_slingers": (text: "Dwarven Slingers", plural: true, short: "Slingers")`); a name of a row a mod removed is
left alone. Help topics (`help/help.ron`) merge by `index`, event sentences (`message/event_texts.ron`) by `(event, voice)`. A
language folder the game lacks adds a language, named by `language.name` in its `language.ron`.

## What a load tells

`validate` and the game say the same things, each with the mod and file: a manifest that does not read, a mod for other versions of
the game, a missing or conflicting mod, an id nothing has, a field that does not exist, a row twice in a patch, a removal something
still needs, a picture or sound a row names that no layer has (the row plays without it), and a field two mods set (a note: the later
mod wins). A save made with other mods names each mod that differs; the player may load it with the mods it was made with.
