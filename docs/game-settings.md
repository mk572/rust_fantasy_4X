# Game settings: design

Status: **draft, decisions of 16 October folded in**, nothing built. It turns tasks 89 and 94 (and
parts of 148, 155, 68, 69, 82 and former planned items 2, 3 and 8, now task 790 for hardcore) into one plan: a per-game
settings record that is saved with the game, the base settings screen of task 94 on top of it, and
an advanced screen, opened from a button on the base screen, for the numbers the original never
lets the player touch. Larger stacks have their own design, [`large-stacks.md`](archive/large-stacks.md),
for later.

**Built so far (16 October 2026):** stage 1 (task 246) and stage 2 (task 247, with the
settings screen of task 94). The record holds the basic block, the wizard, AI, world, rule, event
and score groups of the levels; `GameSettings::default()` (the Average level of `rules_settings.ron`) is the default of `NewGame` and `World::new`,
so tests, the soak and the learning AI play the real rules, and the client and the console's
`new difficulty=...` start from a level. The number of opponents is `settings.basic.opponents`,
the one place it lives. Not yet read by the rules: `picks.human` (stage 3), the event group
(task 68). Old saves are not migrated.

Read first: `divergences.md` section 4 (starting setup), `game_end.md`, `screen_list.md`
section 3 (the new-game steps). `design.md` section 8 and `divergences.md` section 1 still say
"no AI advantage"; this design reverses that (section 2), so those passages need updating when
it is accepted.

## 1. Goals and what is out of scope

Goals:

1. One typed record, `GameSettings`, that holds every number and switch a game is played with,
   chosen once when the game is made, saved and loaded with it.
2. The **base settings screen** (task 94) is what a player sees first: the original's difficulty,
   opponents, land size and magic power, with difficulty as one setting. Anyone who never opens
   the advanced screen gets the original experience. The screen has an **Advanced settings...**
   button.
3. The **advanced screen** exposes what is hardcoded today: everything the original's difficulty
   touches, starting units, gold and mana, the stack limit, how often random events fire, the
   Spell of Mastery win, the Spell of Return rule, switches for heroes and lairs, and room for more.
   It has a difficulty dropdown (the five levels plus Custom).
4. The record is the only place the rules read these values from. No more `const MAX_STACK`.

Out of scope: a number that the whole game is built around is no setting, because another value would
need a rework, not a switch. The base food of a farmer and production of a worker are fixed
(`f4x_def::rules::FARMER_FOOD` and `WORKER_PRODUCTION`, 2 each; a race may name its own in
`races.ron`); they were settings until 12 December 2026. A setting's range stops where the game
design stops making sense, even if the code would cope (`min_city_distance` 2 to 5, the ships at most
`MAX_SHIP_CAPACITY`, the arcane cap one less than the research slots).

**The base screen is task 94's screen.** It has two parts: the **game** part (this design, saved
with the game) and the **presentation** part (volume, animation and message speeds, "show enemy
moves", end-of-turn summary and wait, strategic-combat-only, spell book
ordering, what the hall of fame records: the original's `Settings_Screen`), which is client
configuration and **not** saved with a game. Only the game part is designed here. Two entries of the
original's list change rules and belong to the game part: **random events** (4.5) and the flee rule
(4.7). "Ask before razing a city" stays a preference. From the start menu both parts can be edited;
in a running game the game part is shown read-only and the presentation part stays editable.

## 2. Difficulty is one setting, as in the original

The base screen has **one** difficulty control, exactly as the original's options step does: Intro,
Easy, Average, Hard, Impossible. It is the whole story for a player who never opens the advanced
screen, and it brings the original's full effect, **including the effects on computer wizards**:
`difficulty_modifiers_table` multiplies the AI's city food, production, gold, mana, research and
growth (Intro 100% up to Impossible 400%, research up to 150%) and cuts its maintenance (to 30%),
Hard and Impossible cut AI unit upkeep, AI wizards get extra picks (13 and 15 against 11), and the
"erasure dice" weaken them on low levels. This reverses the earlier rule of `design.md` section 8
(difficulty only from how well the AI plays); that passage and `divergences.md` sections 1 and 4
are to be updated when this design is accepted.

The advanced screen then **fine-tunes**: every value a difficulty fills in is a stored setting,
and any of them can be changed afterwards. Where it makes sense the setting is **split into a
human value and an AI value**, so a player can, for example, start with 200 gold while the AI
wizards start with 100, or turn the AI's production bonus off on Hard.

Difficulty therefore means two things, kept apart in the data:

| Part | What it is |
|---|---|
| **Preset** | The values the original gives each level (section 3.2). Changing the difficulty fills them in. |
| **Play strength of the AI** | The AI always plays its best; difficulty only adds aggression (task 148): every temper slides towards Maniacal, one step on Hard, two on Impossible (`f4x-ai` `objective::slid`). Read from `basic.difficulty`, not from the numbers. |

## 3. Data model

### 3.1 `GameSettings`

A new module `crates/f4x-core/src/setting.rs`. One struct, grouped in sub-structs so the screen
and the save can walk it, every field `#[serde(default)]` so a new field never breaks an old save.

```rust
pub struct GameSettings {
    pub basic: BasicSettings,        // the original's four choices
    pub wizards: WizardSettings,     // picks, starting gold and mana: human and AI
    pub ai: AiSettings,              // the AI multipliers of the original's difficulty, and AI wizard making
    pub world: WorldSettings,        // map and the neutral world
    pub rules: RuleSettings,         // stack limit, city limits and the like
    pub victory: VictorySettings,    // Mastery, Return, hardcore
    pub events: EventSettings,       // random events
    pub scoring: ScoreSettings,      // final score scale
}

/// A value that can differ between the human wizard and the computer wizards.
pub struct Split<T> { pub human: T, pub ai: T }
```

`Split<T>` is the one mechanism for "human and AI separately". The screen shows it as two
steppers on one row (or one stepper with a "same for both" link that is on while the two are
equal).

Draft of the fields (names are proposals; ranges are enforced by `GameSettings::validate`):

| Group | Field | Type / range | Default (Average) | Today |
|---|---|---|---|---|
| basic | `difficulty` | 0..=4 (Intro to Impossible) | 2 | `World::difficulty` |
| basic | `opponents` | 1..=9 | 1 in the client | `NewGame` wizard count |
| basic | `land_percent` | preset 15 / 20 / 30, free 10..=60 | 30 | `GenParams::land_percent` |
| basic | `original_map_generator` | bool | on in v1.31, off in v1.6 and the MK mod | `GenParams::original_generator`: the land from the original's random walks (`f4x-newgame/src/mapgen/original.rs`) and its fortress sites (`game/setup/original.rs`) instead of the noise-based land. `land_percent` is the land without the polar caps in both |
| basic | `magic_strength` | an index into `rules.magic_levels` (the base: Weak, Normal, Powerful) | 1 | `World::node_power`, `RulesConfig::magic_percent`; `docs/modding.md`, "Levels of the magic power and land size" |
| wizards | `picks` | `Split`, 5..=20 | 11 / 11 | `wizard::PICKS` |
| wizards | `max_books_per_realm` | 5..=13 | 11 | `World::check_wizard_build`, `create_screen.rs` / `newgame_picks.rs` `set_books`, `f4x-newgame/src/computer_wizard.rs` (`book_cap`: `add_books`, the merge of opposed realms, `fit_books` for a ready-made wizard over it, the refill's total of twelve books), `WizardMut::found`. One value for every wizard. A ready-made wizard over it loses the surplus and its picks are spent again (the computer wizard's by the refill, the human's by hand). The spell library stops at row 11: 12 and 13 books start with the spells of 11 |
| wizards | `max_books_total` | 12..=65 | 12 | `f4x-core/src/feature/lair.rs` `award_special` (the original's `Book_Count > 12` in `Lair.c`: a wizard with more books than this finds no book in treasure, the reward turns into a retort, so a wizard reaches one over it), `f4x-newgame/src/computer_wizard.rs` `refill` (the original's `(Trait_Value + Book_Count) > 12` in `INITGAME.c`: the fill-up stops at it), `World::check_wizard_build` (`TooManyBooksInAll`). One value for every wizard; 65 is five realms of 13. The original has no separate figure for the human: its 11 picks are the limit |
| wizards | `outlanders` | `Split<u8>`: human 0..=1, computer 0..=9 | 0 / 0 | `f4x-newgame/src/outlander.rs` (`make_outlanders`) and `World::make_outlander`: a wizard made an Outlander (`WizardRules::outlander`, a `granted` retort: no book, a closed library) at the start of a game; the human keeps its retorts, the computer's are drawn among the wizards that hold none of the retorts the Outlander `excludes`. Does nothing in a content with no Outlander (Warlord has one; task 1235) |
| wizards | `starting_gold` | `Split`, 0..=2000 | 75 / 150 | `Player::new` (`gold: 100`) |
| wizards | `starting_mana` | `Split`, 0..=2000 | 0 / 0 | `Player::new` (`mana: 0`) |
| starting_units | `settler`, `magic_spirit`, `trireme` | bool each | off | built (tasks 581 to 583): `f4x-newgame/src/setup.rs::start_player`, `launch_start_ship` (4.2) |
| – | `console_cheats` | bool | on (every level and rule set) | built (task 825), a field of `GameSettings` itself: **no difficulty level and no shipped set changes it** and it never makes a level "custom". Custom screen row `custom.console_cheats` (Version tab); the console's `settings` shows it. Off: `mode override` is refused with the reason, and a console already in that mode leaves it when it gets such a game (`f4x-console` `Session::sync`: `docs/console.md`, "Override commands"). It closes the console's cheat mode only: the client's screenshot flags (`--offer`, `--event`, `--battle-field`) still change a game |
| ai | `randomise_wizards` and the AI wizard rules | see 4.8 | original | `f4x-newgame/src/setup.rs` |
| ai | `wizards.way` | `Original`, `Ready`, `Scratch` | `Original` | how a computer wizard is made (4.8, "Caster of Magic's ways"); Caster of Magic: `Ready` below Fair, `Scratch` from Fair on |
| ai | `extra_defenders` | 0..=8 | 0 | defenders a computer capital has more than a human's, of the race's first start unit (`start_player`); Caster of Magic 0, 0, 0, 1, 2, 3, 4 |
| ai | `growth_percent` | 100..=800 | 150 | not built (original table) |
| ai | `outpost_growth_percent` | 100..=800 | 150 | not built |
| ai | `production_percent` | 100..=800 | 150 | not built |
| ai | `gold_percent` | 100..=800 | 150 | not built |
| ai | `mana_percent` | 100..=800 | 150 | not built |
| ai | `food_percent` | 100..=800 | 150 | not built |
| ai | `research_percent` | 100..=800 | 100 | not built |
| ai | `maintenance_percent` | 10..=100 | 75 | not built |
| ai | `unit_upkeep_percent` | 10..=100 | 100 | not built (original: 75 Hard, 50 Impossible) |
| ai | `hero_xp_percent` | 0..=800 | 100 | a computer wizard's heroes' experience from a won battle (`Bonus::hero_xp`, `battle/spoils.rs`); Caster of Magic 0 to 300 |
| ai | `lightning_turns_percent` | 0..=800 | 100 | how many turns its fortress throws bolts, of a human's (`FortressLightningRules::turns_for`); Caster of Magic 0 to 300 |
| world | `conquest_toll_percent` | 0..=75 | 10 | the chance added to a building's loss when a wizard takes a city, on top of the damage (`city/conquest.rs`); Caster of Magic 10 to 45 |
| ai | `spell_cost_percent` | 10..=800 | 100 | the computer wizards' share of an overland spell's cost (`Bonus::spell_cost`, `World::casting_cost`); a spell with `ai_cost_exempt` and a combat spell cost the same; Caster of Magic 100 to 40 |
| world | `map_width`, `map_height` | 8..=1024 (the generator's own limits) | 60, 40 | `GenParams` |
| world | `tower_count` | 0..=20 | 6 | `GenParams` |
| world | `strong_sites`, `weak_sites` | `Option<u8>`, 0..=100 | by area: 25 and 32 for a 60 by 40 map | built (18 November 2026): `GameSettings::strong_site_count`, `weak_site_count`, `f4x-newgame/src/setup.rs::gen_params` |
| world | `nodes_arcanus`, `nodes_myrror` | `Option<u8>`, 0..=40 | by area: 16 and 14 for a 60 by 40 map | built (18 November 2026): `GameSettings::node_count`, `gen_params` |
| world | `mineral_percent_arcanus`, `_myrror` | 0..=30 | 6, 10 | built (18 November 2026): `gen_params` |
| world | `mineral_level`, `climate` | 0..=2 (poor, fair, rich; dry, normal, wet) | 1, 1 | built (task 1060): the content lists the levels (`rules.mineral_amount_percent`, `rules.climates`, one level or none: the row is grey and the setting does nothing); the shipped game has none, Caster of Magic three of each. `GenParams`, `place.rs`, `mapgen.rs` |
| world | `lairs_enabled` | bool | on | built (task 587): off, `GameSettings::strong_site_count` and `weak_site_count` are 0 (no encounter sites; towers and nodes stay, with guards and treasure), `monsters_roam` is false whatever `monsters_enabled` says, and a sacked city leaves no ruins (`threat/monster.rs` `rampage_city`). The Custom screen greys the site counts and the monster rows. Soak `--no-lairs` |
| world | `neutral_cities_enabled` | bool | on | always on |
| world | `raiders_enabled`, `monsters_enabled` | bool | on (off in `flat`) | `threat.rs` (task 376) |
| world | `sea_raids` | bool | off (on in the MK mod) | `threat/sea_raid.rs` (task 683): a raid is a landing from the sea in `threat.sea_raid.chance_percent` (25) of the cases |
| world | `myrror_enabled` | bool | on | always two planes (stage 4, 4.9) |
| world | `heroes_enabled` | bool | on | built (task 586), "Heroes and items". Off: no hero or item offers (`player/offer.rs`; mercenaries stay), no item or prisoner in a hoard (`lair/create.rs` `hoard_table`, `claim_lair`: what a site holds already pays out as other treasure), no Gift event, and the spells and retorts marked `needs_heroes` (`spells.ron`: Summon Hero, Summon Champion, Resurrection, Incarnation, Enchant Item, Create Artifact; `retorts.ron`: Artificer) are not in the game. A ready-made wizard takes its `without_heroes` loadout (`wizards.ron`: Kali a sixth sorcery book). Console cheats still make heroes. Soak `--no-heroes` |
| world | `lair_guard_percent` | 0..=300 | from preset | `feature/lair.rs`: `budget * (d + 1) / 4` |
| world | `lair_treasure_percent` | 0..=500 | from preset | `feature/lair.rs`: `loot * 4 / (d + 1)` |
| world | `neutral_city_size_bonus` | -2..=6 | from preset | `f4x-newgame/src/neutral.rs`, `city/neutral.rs`: `(d + 1) / 3` terms |
| world | `raider_percent` | 0..=300 | from preset | `threat/raider.rs` (task 376): the party is `troops * raider_percent / 100`, `troops * d / 6` in the original |
| rules | `max_tile` | `usize`, `max_battle_side`..=50 (`MAX_TILE_LIMIT`, half the sanity limit) | 9 in v1.31 (the original's), 20 in v1.6 and the MK mod (`DEFAULT_MAX_TILE`) | units that may walk onto one square (`World::max_tile()`, `World::tile_limit(at)`: twice as much on a tower). Units put on a square (hired, summoned, built, freed, raised, recalled) are never refused for it; `TILE_SANITY_LIMIT` (100) is the one hard ceiling (`unit/sanity.rs`, `divergences.md`). A prisoner freed from a lair stands on the lair's square in the winner's service. |
| rules | `max_battle_side` | `usize`, 1..=9 | 9 in every shipped set | units one side fights with in a battle (`World::max_battle_side()`, `Battle::max_side`): the strongest of a larger stack fight, the rest are a reserve; summoning stops at it; the AI's parties, garrison sizes of neutral cities and lair guards follow it. `unit::MAX_STACK` is only its ceiling and default. On the Custom screen |
| rules | `max_city_size` | 5..=40 | 25 | built (18 November 2026): `RuleSettings`, read by `Economy::max_city_size` and `World` growth; no longer in `rules.ron`; a cap above 25 still wants the check of task 590's text (art, growth tables, balance) |
| rules | `min_city_distance` | 2..=5 (no cities side by side; at 5 no two worked areas share a square: a wider range is not offered) | 4 | built (18 November 2026): `RuleSettings`, read by `can_found_city`, the neutral-city generator, the surveyor and the AI's site search (`city_site.rs`); no longer in `rules.ron` |
| rules | `safe_flee` | `Split<bool>` | Intro, Easy: on | `battle/world.rs::overland_aftermath` (4.7) |
| rules | `settlers_cost_citizen` | bool | on | `city/production.rs`: on (the original), a city needs two citizens to build Settlers (`ProductionError::TooSmall`) and loses one when they are done; off, Settlers cost production only. Renamed on 30 October 2026 from `settlers_free` (inverted: on now means the cost applies) |
| rules | `keep_surplus_production` | bool | off (on in v1.6 and MK's mod) | `city/production.rs` `apply_production`: off (the original), production above the cost of a finished item is lost; on, it stays with the city for the next item |
| rules | `walls_cover_city` | bool | off (on in v1.6) | `battle/mod.rs` `city_defense_bonus`: off (the original), a unit hit from outside the city area has +3 defence on a standing wall section and +1 elsewhere in a walled city; on (patch 1.40, IW082), +3 anywhere inside the walls |
| rules | `death_immunity_exceptions` | bool | on in v1.31, off in v1.6 and the MK mod | `battle/field.rs` `spares`: label "1.3 Death Immunity exceptions". Off: death immunity stops every Death spell that harms units. On: Black Prayer, Life Drain, Word of Death, Terror, Death Wish and Black Wind (`death_immunity_exception` in `spells.ron`) ignore it, as in the original; Wrack, Death Spell, Weakness, Black Sleep, Possession and raising the dead never do (task 713, `divergences.md` 48) |
| rules | `magic_immunity_exceptions` | bool | on in v1.31, off in v1.6 and the MK mod | `battle/field.rs` `spares`, `immunity.rs` `of_unit_attack`: label "1.3 Magic Immunity exceptions". Off: magic immunity stops every spell that harms units (the battlefield enchantments, Web, Warp Wood included) and every attack of the magic type. On: the spells with `magic_immunity_exception` in `spells.ron` (True Light, Prayer, High Prayer, Cracks Call, Earth to Mud, Entangle, Web, Blur, Warp Reality, Warp Wood, Black Prayer, Darkness) and the attacks with it in `abilities.ron` (illusion, the Chaos item power, the Doom Gaze) get through, as in the original. Thrown and poison touch are not of the magic type either way |
| rules | `illusion_immunity_protects` | bool | on (off in the MK mod) | `battle/spell.rs` `save_types`: label "Illusion Immunity protects from sorcery battle spells". On (the original): illusion immunity refuses Confusion, Vertigo, Mind Storm and Creature Binding (`types: [Illusion]` in `spells.ron`). Off: they work on an illusion-immune unit; illusion attacks are still seen through (task 712) |
| rules | `miners_guild_half_ore` | bool | off (on in v1.6) | `city/economy.rs` `square_economy`: off (the original), a Miner's Guild doubles the unit-cost saving of iron ore and coal (5 to 10 percent, 10 to 20); on (patch 1.50, note 251), it adds half (5 to 7, 10 to 15), as it does to the gold and mana of the other minerals. The ore's saving doubles for a dwarf city first, then the guild's factor applies. |
| rules | `spell_binding_always_succeeds` | bool | off (on in v1.6) | `spell/dispel.rs` `attack_global`: off (the original), Spell Binding is a dispel roll of twenty times the spell's cost (20,000) against the enchantment's difficulty, so it almost always takes the enchantment but can fail; on (patch 1.50, note 269), it never fails |
| rules | `multiple_summoning_circles` | bool | off (on in the MK mod) | `wizard/fortress.rs` (`put_circle`, `move_fortress_to`), `spell/cast.rs` (`spell_needs_target`, `check_target`), `spell/hero.rs`: on, the Summoning Circle spell and Move Fortress (when a circle stood in the old fortress city) add a circle and keep the old ones (a captured or destroyed city loses only its own), and a wizard with more than one circle gives the city (`Target::City`) when casting a summoning spell, every creation at a circle: a creature or hero summon (`Target::City`), Resurrection (`Target::HeroAt`), a hero or mercenaries hired from an offer (`Command::AcceptOffer.at`, refused with `OfferError::Circle` when not given); Word of Recall (`Target::UnitAt`, in battle `SpellAim::UnitTo`, which Recall Hero uses too; the circle where the fight is is not offered) sends the unit to the circle named. The text console: `accept` and `resurrect` take `at=x,y`, `bcast` takes `unit:N@x,y`, a `cast` target `unit:N@x,y`; the cheat `hire <hero> [player] [x,y[,plane]]` takes any square of the map. The AI picks the circle with the most enemy stacks near it (`f4x-ai` `wizardry.rs` `summon_circle`). Off: one circle, replaced by the next. |
| rules | `roads_at_start` | bool | on (v1.31 and v1.6) | `f4x-core/src/map/start_road.rs` `lay_start_roads`, called by `f4x-newgame/src/setup.rs` once for each plane after the neutral cities: on (the original, `Generate_Roads`), two neutral cities on one landmass at a range of 10 or less (the longer side plus half the shorter, the short way round the wrap) are joined by a straight line of roads plotted as `Path_Wrap` does, unless a square of it before the last is ocean; the roads between cities on Myrror are enchanted; every city stands on a road (plain, on both planes). Off, the new world has no road (a road an engineer finishes beside a town still makes a road under that town, whatever the setting says: `map/road.rs` `road_under_towns_beside`). The original's range has no wrap (ReMoM: OGBUG) and its enchanted road under a Myrran city lands on the wrong square; both are done as meant |
| rules | `river_roads` | bool | off (on in the MK mod) | `unit/movement.rs` `straight_step_cost` and `unit/pathing/grid.rs` + `path_grid.rs` (`with_rivers`): on, a step from a river square to an adjacent river square costs half a move like a road step (never less than the square's own cost, never an enchanted road's nothing, also on Myrror; a step where one square has no river, or a road already there, is unchanged). Off (the original): a river does not touch movement. Task 786; the river has no flow direction, so both ways cost the same |
| rules | `expanded_diplomacy` | bool | off in v1.31, on in v1.6 and the MK mod | `diplomacy/mod.rs` `check_proposal`, the client's diplomacy menu (`diplomacy_screen.rs`), `f4x-ai` `map_swap.rs`: on, diplomacy offers what the original does not have: between partners of a pact or an alliance an exchange of world maps, a trade pact and a research pact (tasks 612, 580; surrender and protection, tasks 845 and 846, are to come under it). It also gates their effects (`city/economy.rs`, `wizard/magic_income.rs`). Custom screen `custom.expanded_diplomacy`, label "Expanded diplomacy options". `diplomacy.md`, "Expanded diplomacy options" |
| rules | `allied_trespass_penalty` | bool | on in v1.31, off in v1.6 and the MK mod | `diplomacy/trespass.rs` `minds_trespass`: off, an ally's units near a wizard's cities are not held against it, so allies can use each other's land; on (the original's rule), an ally is warned turn by turn and the owner chooses at the last warning, as with a wizard pact. Custom screen `custom.allied_trespass_penalty`, label "Diplomatic penalty for trespassing while allied". `diplomacy.md` section 6 |
| rules | `defeat_loot` | bool | on (v1.31 and v1.6) | `wizard/fortress.rs` `take_spoils`, the one place for what a winner takes: fame, mana, gold and spells (patch 1.52 notes 771 and 105): on (the original, `Conquer_Player`), the victor who takes a wizard's fortress or last city gets half the loser's mana, and half their gold when the wizard is defeated (a banished wizard who then gives up loses half of what mana is left again, as in `Resolve_Wizard_Conquest`); off, the victor gets neither and the reserves are lost with the wizard. The 5 fame stays either way. |
| rules | `extend_tiny_islands` | bool | off (on in the MK mod) | `f4x-newgame/src/island.rs`, called by `mapgen.rs` `generate` (towers and nodes, either generator) `setup.rs` `build_out_start_island` (each wizard's start town, once it is placed) and `neutral.rs` `generate_neutral_cities` (each neutral city, once its site is chosen): off, the land stays as the generator left it and a wizard, a neutral city, a tower or a node can stand on a speck of land; on, the land mass of each is built out, a square at a time beside the land (towns first within their work radius), to `MIN_LAND` (12) squares and `MIN_NEAR` (4) squares of land to work within two squares of a town; no land bridge to another landmass is made (ships carry units across) |
| rules | `mix_neutral_races` | bool | off | `f4x-newgame/src/neutral.rs` `generate_neutral_cities`: off (the original's way), each independent city rolls its race among the races of its plane, all equally likely; on, among all 14 races by `neutral_weight` in `races.ron` (Arcanus and Myrror weights, 70 in total on each plane and 10 for each race: the Myrran races mostly on Myrror, High Men, High Elf and Halfling mostly on Arcanus) |
| rules | `adamant_alchemy` | bool | off (off in v1.6) | `world/setting.rs` `apply_content_settings` (Alchemy costs two picks in the game's rules: the creation screen, computer wizards and treasure read it there; the creation screen's own `newgame_picks.rs` `retort_cost` does the same before a game exists) and `city/production.rs` `new_unit_start` (community patch, Adamant Alchemy): off (the original), Alchemy costs one pick, gives every unit its wizard builds at least magic weapons, and Mithril and Adamantium ore work only in a city with an Alchemists' Guild; on, it costs two picks and the ore works for an Alchemy wizard's cities without the guild |
| rules | `two_pick_myrran` | bool | off (on in the MK mod) | `world/setting.rs` `apply_content_settings` (community patch, 2-Pick Myrran): off (the original), Myrran costs three picks and a fortress on Myrror adds five to the power base (`rules_settings.ron` `myrror_fortress_power`, read in `wizard/magic_income.rs`); on, it costs two picks and the fortress adds nothing. The in-game help of the retort (topic 700) still tells the original's numbers |
| rules | `color_wheel_relations` | bool | off (on in the MK mod) | `diplomacy/mod.rs` `start_relation`, `wheel_affinity`: off (the original, `Init_Diplomatic_Relations`), relations start from the books (Life against Death hostile, Chaos a penalty, shared realms a bonus); on, the colour wheel Chaos, Nature, Life, Sorcery, Death, back to Chaos: for every pair of books (one from each wizard) the smaller count times +2 for the same realm, +1 for the two next to it (allies), -3 for the other two (opposed), at least -90. Our own rule; the community patch's 1.50 formula (Life and Nature good, Death and Chaos evil) is not offered. |
| rules | `stronger_lairs` | bool | off (off in v1.6) | `f4x-newgame/src/lair.rs`, `f4x-core/src/feature/lair/create.rs`: off (the original), the budgets, divisors (primary 1 to 4, secondary 10 minus the first kind), eight of the first kind and the creature costs of version 1.31, the guards at 25 to 125 percent by level (`world.lair_guard_percent`); on (patch 1.50, notes 001, 013, 015), the budgets of `lairs.ron` `patch_150` (towers 700 to 3,050, weak sites 30 to 600 and 900, strong sites 300 to 4,250 and 4,750), a primary divisor of 1 to 6 and at most six of the first kind, nine less the first kind for the second, the patch's creature costs, and the guards at 25, 50, 75, 100, 125 and 150 percent by level (the setting's percent is not read). `docs/lairs.md`, "Patch 1.50". Nodes keep their budget |
| rules | `treasure_patch_150` | bool | off (off in v1.6) | `feature/lair/create.rs` `fill_hoard_150`: off (the original), the hoard's value is the first guards' cost plus half the second's, times the difficulty's treasure percent (`world.lair_treasure_percent`) and a random share of the plane (50 to 125 percent on Arcanus, 76 to 175 on Myrror), at least 50; on (patch 1.50, notes 016 to 025), the guards' full cost (no half, no reverse of the difficulty, no random) times 100 percent on Arcanus and 125 on Myrror, plus 75, a table of 3 gold, 3 mana, 3 items, 1 prisoner, 4 spells and 1 book or retort of 15 (the patch: 44 percent of the books are thrown back), gold and mana of 50 to 1,000 and 40 to 800 that cost exactly what they give, items of 200 to 5,100 kept at 120 percent, a prisoner for 400, spells at 150 times the rarity squared, one book or retort for 800 (two from 2,000) that no longer clears the rest, and a tower that must qualify for its spell. `docs/lairs.md`, "Patch 1.50" |
| rules | `suppress_spares_return` | bool | off (on in v1.6 and the MK mod) | `spell/dispel.rs` `suppressed_by`: off (the original), an enemy's Suppress Magic can counter the Spell of Return like any spell; on (patch 1.40, IW114), it never does. The Custom screen asks the opposite: "Suppress Magic affects Spell of Return" (`custom.suppress_affects_return`, also its id in a setting set), on in v1.31 |
| rules | `limit_ai_races` | bool | on in v1.31, off in v1.6 and the MK mod | `f4x-newgame/src/setup.rs` race pick: on (the original, `Generate_Home_Cities`), above Normal difficulty an Arcanus computer wizard is Halfling, High Elf, High Men, Klackon or Nomad; off, any Arcanus race. Myrror and the human are never limited; independent cities are not affected (task 379) |
| rules | `ban_life_and_death` | bool | on (v1.31 and v1.6) | `f4x-client/src/newgame_picks.rs` `set_books` (the new-wizard screen refuses the second of Life and Death) and `f4x-newgame/src/computer_wizard.rs` (`refill` and `balance_planes` never give a computer wizard both); off, a wizard may have both. Nothing else enforces the pair: no save check, and the opposition rules (resistance, retort pairs) work with both realms already (task 451) |
| rules | `combat_forecast` | bool | off (on in the MK mod) | `f4x-client/src/attack_prompt.rs` `forecast_line`: the question before an attack adds a line ("The enemy is slightly stronger.", "You are completely outmatched.") from `World::combat_forecast` (`battle/forecast.rs`): the sum of the combat ratings (`unit_ratings.ron`, `docs/combat-rating.md`) of the strongest `max_battle_side` units of each side, compared by the shares `rules.ron` `forecast.bands_pct` (33, 60 and 85 percent, and those turned over: 3.0, 1.7 and 1.2 times). Walls, terrain, spells and skill are not in it. Custom screen row `custom.combat_forecast`; in the Game settings list |
| rules | `melee_vs_fliers` | `zero` / `half` / `full` | zero (half in the MK mod) | `battle/mod.rs` `Battle::fighter`: a unit that does not fly deals no melee damage to a flier (`zero`, the original), half strength rounded up (`half`, a planned mod, what the game did before) or its full strength (`full`, the rule is off); the flier hits back in full, thrown and breath attacks are unchanged. The battle AI's `expected_damage` follows it |
| rules | `spell_of_mastery` | `all` / `human_only` / `off` (`SpellAccess`) | all | built (task 584): `World::mastery_open_to`; `wizard/sheet.rs` `refill_research` does not offer the spell last in research to a wizard it is closed to, and `start_cast_with` refuses it; the Custom screen has a row; `soak --mastery all\|human\|off`. A soak has no human wizard, so `human` there is the same as `off` |
| rules | `spell_of_return` | `all` / `human_only` / `off` (`SpellAccess`) | all (off in the MK mod) | built (task 585): `World::return_open_to`; `wizard/fortress.rs` `banish` defeats a banished wizard it is closed to, at once (its cities turn neutral); the Custom screen has a row; `soak --return all\|human\|off` |
| victory | `hardcore` | bool | off | task 790 |
| events | `random_events` | on / off | on | task 68 |
| events | `event_frequency` | `Half` / `Normal` / `Double` | `Normal` | task 68 |
| events | `event_start_turn` | 1..=50 | 6 | built (18 November 2026) as `events.start_turn`: `Events::pressure` waits `start_turn - 1` draws (and again after each event, as the original does) |
| scoring | `score_percent` | 10..=500 | 100 | `Score::total` |

What is split and what is not: anything a wizard **owns or starts with** (picks, gold, mana,
erasure) is split; anything about **the world's rules** (stack limit, city limits, events, Mastery,
Return) is one value, because a rule that differs by wizard stops being a rule. The AI multipliers
in the `ai` group are AI-only by nature, as in the original. There is no switch that gives them to
the human (task 593, closed): what the human starts with is set by its own half of the split
settings.

`rules.ron` keeps the base values as the defaults of the ruleset; the settings **override** them
(`max_city_size` and `min_city_distance` are read through `world.settings()` instead of
`content.rules`). Combat numbers (`battle.ron`) and tax tables are left as
ruleset data on purpose: changing them changes what every unit and spell means, which is modding
(task 788), not a game setting.

### 3.2 Presets

`Difficulty` is a preset that fills in the record. The figures of the five levels, the defaults of
the new-game choices and the defaults of the Settings screen's switches are data, in
Two files hold the settings (task 420). `crates/f4x-client/content/client_settings.ron` (the client's own `ClientSettings`, optional; the content loader gets the language from it, `f4x_data::load_content_in`) has what no rule reads: the `language` of the messages (read first, to find the texts) and the `preferences`, the starting state of the Settings screen's switches (sound, music, animations, event boxes, the click that moves). `crates/f4x-def/content/rules_settings.ron` (`SettingsDef`, loaded into `Content.settings`, optional, layered like the
other content files; it lists only the settings that exist, and each later one is added when it is
implemented). The file also holds `max_opponents`, the `land_sizes` (Small 15, Medium 20, Large 30 and Huge 40 percent; Huge is patch 1.40's fourth size, 960 of 2400 squares, decided 10 November 2026) and `map_sizes` of the options step (task 343: Small 45 by 30, Medium 60 by 40, the original's, Large 75 by 50 and Huge 90 by 60 squares a plane, always 3 to 2; the choice is `basic.map_width` and `map_height`, saved with the game, and each size also carries its `towers` and its `neutral_cities` (the most on each plane; 3 and 8, 6 and 15, 9 and 23, 14 and 34), which the options step copies into `basic.towers` and `basic.neutral_cities` (task 439; `None` there follows the area, as the console's `map=75x50` does), while `GenParams::sized` makes the counts of nodes and encounter sites follow the area, the original's being for 2400 squares; the noise lattice of the land follows the width; the tested range is 45 to 90 across and 30 to 60 down, checked by `validate`; the console takes `new map=huge` or `map=75x50`, the options step cycles the size on the line under its four buttons and the Settings screen has a row for it) and, per level, `starting_mana`, `start_reveal_radius` (the first view around the capital: a step along a row or column counts 1, a diagonal 1.5, or 1 without `diagonal_extra_cost`, so 2.5 is a 5 by 5 block, without its corners when a diagonal step costs extra) and `events.pressure_percent` (the original's 50, 66, 75, 80 and 100 percent of the turns since the last event, `Determine_Event`). `GameSettings::for_difficulty(&content.settings, d)` returns the
full record; the screens apply it when the player moves the difficulty control. The record also
stores `difficulty` itself, because the AI (task 148) and the hall of fame read it.

**Custom.** Nothing is stored: a game's settings are "Custom" on the screens that say so when they differ
from their level (`GameSettings::is_level`). Choosing another level keeps what the player changed by
hand (5.3).

`is_level` compares the wizard, AI, world and rule groups, the random-events switch and the score
scale with the level's. The map choices (`basic`), starting units, console cheats and the other event
figures never make a game "Custom": a Hard game with settlers added is still "Hard".
`basic.difficulty` keeps the level the game was based on; the AI's play strength (task 148) and the
score label read it.

All values are the original's where it has one (`INITGAME.c`, `EVENTS.c`, `CITYCALC.c`,
`MOM_DAT.c`, `MAPGEN.c`, `SCORE.c`):

| Setting | Intro | Easy | Average | Hard | Impossible |
|---|---|---|---|---|---|
| `starting_gold` human / AI | 125 / 150 | 100 / 150 | 75 / 150 | 50 / 150 | 25 / 150 |
| `picks` human / AI | 11 / 11 | 11 / 11 | 11 / 11 | 11 / 13 | 11 / 15 |
| `ai.wizards.erasure_dice` | 0 | 0 | 1d3 | 2d3 | 2d5 |
| `ai.growth_percent` | 100 | 100 | 150 | 200 | 400 |
| `ai.outpost_growth_percent` | 100 | 100 | 150 | 200 | 400 |
| `ai.production_percent` | 100 | 125 | 150 | 200 | 400 |
| `ai.gold_percent` | 100 | 125 | 150 | 200 | 400 |
| `ai.mana_percent` | 100 | 125 | 150 | 200 | 400 |
| `ai.food_percent` | 100 | 125 | 150 | 200 | 400 |
| `ai.research_percent` | 100 | 100 | 100 | 110 | 150 |
| `ai.maintenance_percent` | 100 | 90 | 75 | 60 | 30 |
| `ai.unit_upkeep_percent` | 100 | 100 | 100 | 75 | 50 |
| `ai.spell_cost_percent` | 100 | 100 | 100 | 100 | 100 |
| `ai.hero_xp_percent` | 100 | 100 | 100 | 100 | 100 |
| `ai.lightning_turns_percent` | 100 | 100 | 100 | 100 | 100 |
| `world.conquest_toll_percent` | 10 | 10 | 10 | 10 | 10 |
| `lair_guard_percent` | 25 | 50 | 75 | 100 | 125 |
| `lair_treasure_percent` | 400 | 200 | 133 | 100 | 100 |
| `neutral_city_size_bonus` | 0 | 0 | 1 | 1 | 1 |
| `raider_percent` | 0 | 17 | 33 | 50 | 67 |
| event pressure (derived from the level, not a setting) | 50% | 66% | 75% | 80% | 100% |
| `random_events` | **off** | on | on | on | on |
| `score_percent` | 50 | 75 | 100 | 200 | 300 |
| `max_stack`, `starting_mana`, `max_books_per_realm`, `max_books_total` | no original effect: 9, 0, 11, 12 at every level | | | | |

Where `ai.mana_percent` applies (checked 24 October 2026 against `Players_Update_Magic_Power`, task 251): to the
power of the wizard's **nodes** (phase 4) and to each city's mana. The cities' mana is added after
the multiplier, and the volcanoes' power after that. The fortress is not part of that function in the original.
So our `base_from` is right: the nodes are multiplied, the fortress and the volcanoes are not.

Notes:

- **This changes today's game.** Our start is 100 gold for everyone and no AI bonus at all, so at
  Average the human starts with 75 instead of 100, the AI with 150, and every AI city gets the
  150% bonuses. The soak baseline changes once, when the AI group lands (stage 2), and the commit
  says so. The old **`flat` preset is gone** (task 459): the console's `new` without `difficulty=` and
  every test play the Average level.
- Rows that are today's numbers (`lair_*`, `neutral_city_size_bonus`) must reproduce the present
  output exactly at every level; a test per level checks it.
- The original applies the AI multipliers to computer wizards' cities and mana only; the human is
  skipped (`CITYCALC.c`: "Skip human player 0"). Neutral cities and monsters are not computer
  wizards and get none. Keep both.
- The Hard-level "knowable starting spell" for AI wizards (`INITGAME.c`, which has bugs the ReMoM
  source marks `OGBUG`) is `spell_library.ai_main_realm_researchable` with
  `ai_main_realm_researchable_from` (the spells the wiki lists, not what the buggy code does).
- The original's AI aggression against the human (+5 target value above Average, again above
  Hard) is AI behaviour, part of task 148, not a number here.
- Two lines in `Combat.c` (3863 and 4075) treat Intro and Easy differently when the current
  player flees. **I have not read them closely enough to say what the effect is**; read before the
  table is final and add a setting if it is a real rule.

### 3.3 Where it lives and how it is saved

- `World` gets `settings: GameSettings` (read through `World::settings()`; the old public
  `difficulty` and `magic_strength` fields are gone, callers read `settings.basic`).
- `Snapshot` (`world/save.rs`) holds `#[serde(default)] settings: GameSettings`. **Old saves are not
  migrated**: the two old fields `difficulty` and `magic_strength` are no longer written or read,
  and a save without the record reads as the defaults. Out-of-range values are clamped on load.
  - Settings that took effect at creation (`picks`, `starting_gold`, map size) are saved too, for
    the screens and the hall of fame; only the ones read during play (stack limit, events, Mastery,
    Return, city limits, scoring) have to be right after a load.
- **The setting sets and the Custom screen** are section 5. The 1.40 patch (task 530) added `rules.trireme_capacity` (2 to 8) and `rules.galley_capacity` (5 to 8), copied into the game's content as the ships' Transport stat; `world.monster_start_turn` (30, 40 or 50, used from Average up; Intro and Easy stay at 50); and a sixth difficulty level, Extreme, between Hard and Impossible (level 4; Impossible is level 5). It is a level like any other and changes no set. Its AI bonuses are the patch's (300% growth, production, gold, mana and food, research 130, maintenance 40); its other figures sit between Hard and Impossible, chosen with the user: your starting gold 40, AI picks 14, units' upkeep 60%, erasure dice (2, 4), lair guards 110%, raiders 60%, event pressure 90%, score 250%; the rest as Hard and Impossible; the rules that count in levels (the raider and monster clocks, the AI's temper, neutral cities, the spell library) read the level number as it is, a six-step scale with Impossible, 5, the highest, so Impossible's clocks and temper run one step above the original's. `arcane_candidate_cap` was content-only; they are now in `RuleSettings` (the content keeps the default for a new game) and are copied into the game's own content at creation and load, so a save keeps them.
- **Settings are fixed once the game starts.** There is no in-game editing, no console `set`
  command and no cheat for them, so a replay of the same seed and commands stays the same game. The
  exception is a deliberately listed set of **mid-game-safe** fields (none in version 1). A game
  that wants a change starts again or goes through the override log (`override_log`, the cheat
  path), which marks the game as modified.
- Snapshot equality tests (`save/tests.rs`) gain a settings round trip; a settings record with
  every field away from its default must round-trip.

### 3.4 Plumbing

Today the values travel in separate places: `setup::NewGame` (difficulty, magic, land percent, a
`WizardBuild`), `GenParams` (map and difficulty) and constants. The plan:

1. `setup::NewGame` carries one `GameSettings` instead of loose fields; `GenParams` is built from
   it by `GameSettings::gen_params()`.
2. `World::with_generated_map` takes the settings and stores them before any rule runs (setup
   already uses `difficulty` at creation).
3. The wizard builder (`wizard/mod.rs`) takes `picks` and `max_books_per_realm` from settings; the
   custom-wizard screen shows "picks left" from the same source.
4. The console's `new` command takes `key=value` pairs for every field (it already takes `land=`,
   `difficulty=` and `magic=`), so tests and the soak can set them without a screen.
5. `f4x-ai` reads the stack limit through `world.max_stack()` instead of `MAX_STACK`
   (`military.rs` chunks of nine, `naval.rs` loads) and checks the Mastery and Return settings
   before planning for them.

## 4. The settings, one by one

### 4.1 Starting gold and mana, picks and books

- `starting_gold` and `starting_mana` are each **two values, human and AI** (`Split`). The preset
  gives the original's: the human `(5 - difficulty) * 25`, every AI 150. This settles
  `divergences.md` section 4 and task 155 item 3 the other way: those entries are rewritten when
  the design is accepted.
- `starting_mana` goes into `Player::mana` at setup. It does not change the mana income or the
  skill split; a wizard with 500 mana can cast at once.
- `picks` is the custom-wizard budget (`PICKS`, 11 today), also split: the preset gives AI wizards
  13 on Hard and 15 on Impossible, as the original does. `max_books_per_realm` caps one realm
  (`MAX_BOOKS`, 11) for everyone. The starting-spell rule ("a realm with `n` books chooses `n - 1`
  common spells") needs no new numbers. Ready-made wizards (the 14 presets) stay on offer when
  the human `picks` is not 11. A preset that has more picks to spend gets them as **extra books in
  the realms it already has**, shared out evenly; when the extra does not divide (an odd book
  between two equal realms) a **50/50 coin flip** from the game's generator decides which realm gets
  it. A realm stops at the book limit (`max_books_per_realm`, 11); when every realm the wizard has
  is full, the remaining picks become **random retorts** the wizard could take (the usual book
  requirements apply, and a retort that costs more picks than are left is skipped). The same
  top-up serves the AI's ready-made wizards when `ai_wizards.randomise` is off and the AI `picks`
  is above the preset's cost. **Fewer picks than a preset costs is not decided** (open question 1).
- The AI builds its wizard from the AI `picks`, then the original's erasure dice (`ai.wizards.erasure_dice`, 4.8)
  take books or retorts away on Average and above. Rolls come from the game's seeded generator.

### 4.2 Starting units and other start values

`f4x-newgame/src/setup.rs::start_player` gives each wizard a capital of four citizens (three farming), the
race's starting army (`start_army` in `races.ron`: spearmen and swordsmen, two swordsmen for a race without
spearmen) and three buildings. Three switches add units to that start (built, tasks 581 to 583, 29 November 2026). They are
a group of their own in the record, `GameSettings::starting_units`: **no difficulty level and no shipped set fills them
in**, so they never make a level "Custom". Each applies to every wizard, human and computer alike, and all are
off by default.

| Switch | What each wizard gets | Where |
|---|---|---|
| `settler` | the race's own settlers (a Myrran race's on Myrror) | the capital |
| `magic_spirit` | a Magic Spirit (`rules.ron` `wizard.start_spirit`) | the capital |
| `trireme` | a Trireme (`rules.ron` `wizard.start_ship`), whether or not the race could build one | a water square next to the capital, on the largest body of water |

- A capital that is not on a coast gets **no Trireme**; the capital's site is chosen as without the switch. The client
  says so to the human in the message log.
- The units are ordinary ones: they pay their normal upkeep from the first turn. A wizard whose mana share cannot pay
  for the Magic Spirit loses it, as with any upkeep (accepted, 16 October 2026).
- The AI treats them as units it built: settlers found a city, the spirit scouts and melds, and the ship
  scouts while it has nothing to carry (`ai-unit-registry.md` "Ships").
- The Custom screen has one row for each; the soak takes `--start-units settler,spirit,trireme`.

Not built: a list of units with counts, a value of its own for the AI, and the creature of the first summoning spell.

Other start values that stay hardcoded for now and have a place in `WizardSettings` when asked:
the capital's size (four citizens), starting fame (10 for Famous), the starting buildings
(smithy, barracks, builders hall).

### 4.3 Maximum units per stack

`MAX_STACK = 9` is read in movement, gates, special spells, transport, the neutral-city garrison,
the lair garrison, the AI's gathering, and the battle code (`MAX_SIDE_UNITS` in `battle/casting.rs`
is a second copy of the same 9, and `battle/world.rs` caps the raised dead by `MAX_STACK`).

- `max_stack` replaces both constants, and **lowering it (1 to 8) is a stage 3 setting**: it only
  makes the existing code stricter.
- **Raising it above nine is a stage 4 setting with its own design, [`large-stacks.md`](archive/large-stacks.md),
  for later.** Until then the range is 1..=9 and a larger value in a hand-edited save is clamped.
- `MAX_SIDE_UNITS` follows `max_stack`. A raised-dead or summoned unit is refused when the side is
  full, as now. The generator caps neutral garrisons and lairs at `max_stack`.
- Settings are fixed once the game starts, so a stack never exceeds a limit that was lowered
  mid-game.
- A galley's five places and the way passengers count are task 236's business; this setting only
  changes the cap they are checked against.

### 4.4 Spell of Mastery victory on / off

(Built as `rules.spell_of_mastery`, task 584: three values, all wizards, the human only, nobody. Where
the text below says `victory.spell_of_mastery = false` it is "nobody".)

Today the Spell of Mastery is always in the spell pool (the research list offers it last, see
`wizard/magic.rs`; `world/endgame.rs` ends the game when it is cast). With `victory.spell_of_mastery = false`:

- the spell is **not offered in research** and cannot be cast (the cast refuses with a clear
  reason, for saves of games that had it started);
- the AI never plans for it (`wizardry.rs` skips the Mastery branch);
- the game then ends only when all other wizards are defeated, or the human is. (A game with no
  other ending can run on indefinitely. That is the point of the setting, and the score screen
  works the same way when the human conquers the world.)
- the final score drops its "Spell of Mastery: 250" line only if nobody cast it, as now.

Interplay: `hardcore` and `spell_of_mastery` are independent.

### 4.5 Random events: switch and frequency

Task 68 is built, and `random_events` and `event_frequency` are read by the draw (task 274: the preferences page's Random Events entry is the default for a new game, and a level that plays without events, Intro, keeps them off; the console's `new events=on|off event-frequency=half|normal|double` and `settings` show the rest; the three-way choice with the chances on a screen waits for the advanced screen (planned item 47); `event_start_turn` is not built, the first five turns are fixed). The original's rule (`EVENTS.c`, `Determine_Event`): every turn, a "pressure"
equal to the turns since the last event (nothing for the first five turns after the game starts, a
flaw the help conflicts list as B18) is scaled by a difficulty fraction (50% on Intro, 66%, 75%, 80%,
100%), and an event fires when `Random(512)` is at most the pressure. The chance therefore grows
the longer it has been quiet, then resets. Intro also switches events off (`LoadScr.c`).

The settings keep that shape so the original's pacing is the default:

- `random_events` (on / off; the Intro preset is off);
- `event_frequency`: **Half, Normal or Double**, a multiplier on the chance. The difficulty's own
  fraction (50% to 100%) is not a setting; it comes from `basic.difficulty` and is multiplied by
  this. At Normal on Average the chance of an event on the turn after *n* quiet turns is
  `0.75 n / 512` (about 1.5% at ten turns); Half and Double halve and double that;
- `event_start_turn`, the first turn events may fire (the original: five turns after launch, which
  is a bug on loading; ours counts from the game's turn, so a load does not reset it).

The screen shows a three-way choice and, beside it, the chance it makes at turns 10, 20 and 40.

The same record holds, later, a per-event on/off list (the original has 18 event types), so that
a player who dislikes Meteor can drop just that one. Not in the first stages.

### 4.6 Spell of Return: off / human only / all

task 585 (was planned item 2). Today `wizard/fortress.rs::banish` always gives the banished wizard the Spell of
Return casting. The check goes there:

| Setting | Human banished | AI wizard banished |
|---|---|---|
| `All` (as the original) | Return casting starts | Return casting starts, unless skill is under 40 or mana is gone: then it resigns (`wizard/fortress.rs`) |
| `HumanOnly` | Return casting starts | defeated at once (`defeat`) |
| `Off` | defeated at once | defeated at once |

`hardcore` forces `Off`, whatever is stored. "Defeated at once" uses the existing `defeat(loser,
winner)` path, so the winner's conquest bookkeeping, the human-defeat game end and the score all
work as for a last-city loss. The Spell of Return stays in the spell data (it is not researchable
anyway); the setting only decides whether the cast starts. The new-game screen says which of the
three is chosen, and the game-over text for a defeat by banishment names the rule.

### 4.7 Where each of the original's difficulty effects lands

| Original effect | In this design |
|---|---|
| Starting gold (human `(5 - d) * 25`, AI 150) | `starting_gold`, split (4.1) |
| Wizard picks (AI 13 / 15 on Hard / Impossible), erasure dice | `picks` split (4.1); `ai.wizards.erasure_dice` (4.8) |
| AI city food, production, gold, mana, research, growth, outpost growth | the `ai` group, applied to computer wizards' cities and mana only |
| AI maintenance and Hard / Impossible unit upkeep cut | `ai.maintenance_percent`, `ai.unit_upkeep_percent` |
| Lair guards, lair treasure | `lair_guard_percent`, `lair_treasure_percent` |
| Neutral city size | `neutral_city_size_bonus` |
| Raiders and roaming monsters | `raiders_enabled`, `monsters_enabled`, `raider_percent` (task 376), `sea_raids` (task 683) |
| Random events on or off, frequency | section 4.5 |
| Final score scale | `score_percent`, applied where the score is made (task 148) |
| Fleeing (`Combat.c` 3863 and 4075) | `rules.safe_flee`, below |
| AI race limits above Normal (nine races, then five); Myrran count rule above Normal with more than three wizards | `ai.wizards.banned_races` and `world.neutral_banned_races`, lists of race ids per level, empty in the shipped file (task 379); the Myrran count rule is not planned |
| Starting spells, researchable spells, the AI's main-realm spells (known; and researchable from Hard) | `spell_library` (the tables) and `ai.wizards.guaranteed_summoning_spell`; `magic.md` section 13 |
| AI aggression against the human | AI behaviour, task 148 |

**The flee rule (read in `Combat.c`).** When a side flees, each of its fleeing units is lost with a
chance: **50%, or 25% for a hero** (the attacker's branch writes it as a survival roll of 50% and
75%; the defender's as a death roll of 50% and 25%). Three details:

- **On Intro and Easy, the player whose turn it is loses nothing when they flee** (`_difficulty <=
  god_Easy && fleeing_player == _current_player`). The test is on whose turn it is, not on who is
  human, so it applies to an AI that flees on its own turn as well. It is one rule for both sides
  of the table: `safe_flee` is a `Split<bool>`, on for both at Intro and Easy.
- **Units that are asleep (Black Sleep), confused or held by a Web (with Web hit points left) are
  always lost** when their side flees, whatever the roll.
- The rolls happen after the battle, per unit, in the order of the original's battle list.

Ours (`battle/world.rs::overland_aftermath`) has all three since task 250: the 50% and 25% rolls,
the sure loss, and the safe flee on Intro and Easy. The safe flee reads `World::difficulty <= 1`
and the attacker side (a battle starts on its mover's turn) directly; stage 2 replaces that test
with the `rules.safe_flee` setting. A Web holds the unit only while it has hit points
left (`docs/combat.md` section 8); a broken one no longer does.

Only one place in the code reads `difficulty` outside the generator today (neutral city size,
`f4x-newgame/src/neutral.rs`, `city/neutral.rs`). The `ai` group is new code: city calculation (`city/mod.rs`, `city/economy.rs`,
`player/finance.rs`) multiplies the city's figures by the owner's percent when the owner is not the human.
All of these are applied **at the end of the calculation**, as the original does, so the figures the
city screen shows for an AI city are the multiplied ones and nothing else needs to know.

### 4.8 How the original makes the AI wizards (`Init_Computer_Players_Wizard_Profile`)

Read in `INITGAME.c`. The original does not build AI wizards from fixed presets in turn; it
randomises them in phases, and several phases depend on difficulty:

1. **Who.** Each AI draws one of the 14 ready-made wizards at random, never one already taken
   (`Random(14)`, retried while taken). Names come from the preset. (Ours picks the next free
   preset from a seed-chosen index; same set, different order and no repeat rule beyond that.)
2. **Books.** The preset's five realm ranks are copied. **Above Normal, one time in five**
   (`Random(5) == 1`), `Consolidate_Spell_Book_Realms` merges opposed realms: where a wizard has
   books in both Death and Chaos, Nature or Sorcery, or Life and Chaos (and so on across the
   opposed pairs), a coin flip moves all books of one into the other. The result is a more
   focused wizard.
3. **Erasure** ("erasure dice"). By difficulty, 0, 0, 1d3, 2d3 or 2d5 rolls; each roll picks one of
   six things and removes a book from Life, Death, Chaos, Nature or Sorcery (never below one), or
   clears the wizard's retorts (the original's loop has an index bug: the ReMoM source marks it
   `OGBUG`; we clear them all, the evident intent). Higher levels erase more, but picks are then
   refilled, so the effect is a reshuffle, not a cut.
4. **Refill to the pick budget.** The picks used (books count one each; Myrran 3; Warlord, Infernal
   Power, Divine Power, Famous and Channeler 2; other retorts 1) are topped up to **11, or 13 on
   Hard, or 15 on Impossible**. Each step rolls a trait: five in eight add 1 to 4 books to a realm
   (Life and Death exclude each other; a realm stops at 11 books, the total at 12), three in eight
   add a random retort (realm masteries and Divine or Infernal Power only for a realm the wizard
   has books in, weighted by books; Warlord, Channeler and Famous only with a pick to spare,
   Myrran only with two to spare).
5. **Myrran wizards.** With **more than three wizards above Normal**, the original redraws the
   whole set of wizards until one or two AI wizards are Myrran. **We do not redraw.** The draw
   in phase 1 takes at most two Myrran presets (once two are in, Myrran presets are skipped);
   then, if no AI wizard is Myrran, the game **picks one or two AI wizards** (a coin flip for the
   count, the wizards chosen at random), **removes three books** from each (random books, weighted
   by the realm's books, the wizard keeping at least one book) and **gives them the Myrran retort**,
   which costs those three picks, so the pick total is unchanged. Done after phase 3 and before the
   refill of phase 4. The condition (above Normal, four or more wizards) is the original's;
   `myrran_rule` turns it off.
6. **Banner colour.** An AI takes the first banner free whose colour matches a realm it has more
   than three books in (green nature, red chaos, blue sorcery, purple death, and white for life),
   else a random free one. The human's banner is excluded.
7. Starting spells come from `Init_Computer_Players_Spell_Library` (the usual starting-spell rules),
   plus the main-realm summoning spell (known) and, from Hard, one uncommon summoning spell to
   research: both in `rules_settings.ron` (`magic.md` section 13). The original's code for them is buggy
   (`OGBUG`: off by one spell); the game gives the spells it means.

The record keeps this as an `AiWizardSettings` block, so each phase can be turned off or tuned:

```rust
pub struct AiWizardSettings {
    pub randomise: bool,              // phase 1 and 4: random preset, refilled to the AI picks
    pub consolidate_percent: u8,      // phase 2: 0, 0, 0, 20, 20 by preset (the original's "above Normal")
    pub erasure_dice: (u8, u8),       // phase 3: dice count and sides: (0,0), (0,0), (1,3), (2,3), (2,5)
    pub myrran_rule: bool,            // phase 5: one or two AI wizards made Myrran (three books for the retort) above Normal with 4+ wizards
}
```

`picks` (4.1) is the budget of phase 4; with `randomise` off the AI uses the presets as they are,
today's behaviour. Everything uses the game's seeded generator, so the soak stays reproducible.
Races are chosen later, in the start: the original limits AI races above Normal
to five of the nine; ours has no limit, and task 379 adds lists of banned races per level (empty by default). Whether a preset wizard keeps its fixed race
or portrait is already handled in `f4x-newgame/src/setup.rs`; this list does not change it.

**Caster of Magic's ways** (task 1082; `MAGIC.EXE` overlay 56 near 0x1164, read from the program). The level says
which way makes its computer wizards (`ai.wizards.way`); the first is the whole of the text above.

- **`Ready`** (Caster of Magic's Easy and Normal): a random ready-made wizard not yet taken, as it is. No
  consolidation, no erasure, no refill, no sharing of the planes.
- **`Scratch`** (Fair to Lunatic): a wizard is made from nothing by the chances of `rules.ron`
  (`scratch_wizards`; each is a d100 roll at most the percent), then takes the name and portrait of the closest
  ready-made wizard.
  1. **Realms.** 24 percent of the wizards are *focused*: one realm of 7 to 10 books. The rest are *paired*: two realms
     (one of ten pairs, equal chances) of 4 to 6 books each. A pair of Life and Death is drawn again where the game
     keeps the two apart (`ban_life_and_death`; the program allows it).
  2. **Retorts that go with them.** A focused wizard may get the *lead* retort (Specialist) at 34 percent, then the
     first retort of its realm at 50 and the second at 30 (Nature: Tactician, Conjurer; Sorcery: Archmage,
     Warlord; Chaos: Sage Master, Astrologer; Life: Guardian, Famous; Death: Cult Leader, Guardian). A paired
     wizard gets the first of its pair at 75 and the second at 30 (the table is in the content).
     Above rank 3 the lead is 15 points likelier, on rank 6 another 15.
  3. **The picks left** (the level's `picks.ai`, 12 to 14 in the program: `max(12, 8 + rank)`) are spent one buy at a time:
     49 percent on 1 to 4 books of a realm drawn by the tenths of a roll (Nature, Sorcery, Chaos, Life, Death, the
     first a little rarer), else a retort of the lottery (the 18 retorts of the program's list; on rank 6 alchemy,
     warlord, tactician and guardian twice). A wizard with four retorts buys books only. Warlord, Guardian, Channeler,
     Myrran, Spellweaver and Runemaster need two picks left; Channeler is not given with Spellweaver, with 4 Sorcery and
     4 Life, or with 7 Sorcery; Spellweaver not with Channeler; Omniscient needs books in three realms. A wizard whose
     picks come out over the budget is made again.
  4. **Myrran.** A Myrran retort is an ordinary draw, but the set is made again until the number of computer wizards
     that are Myrran is within the row of `myrran` for the number of wizards (for example four wizards: none to two
     when the human is not Myrran, exactly two when it is).
  Not copied: when four retorts are held the program lets its realm roll run past the five realms and writes into
  the retort flags; ours takes a realm from the tenths below 50 again. Archmage and Spellweaver, Warlord and Tactician
  exclude each other as in the retort rows. The retort costs are the content's (Myrran 1, as the program).
- **`extra_defenders`**: the program's capital routine (`MAGIC.EXE` overlay 51 near 0x12ca) makes
  `max(2, rank)` of the race's first defender for a computer wizard, 2 for the human: Caster of Magic's 0, 0, 0, 1,
  2, 3, 4 more.

### 4.9 No Myrror (stage 4)

A new-game switch, `world.myrror_enabled` (default on): with it off the game is played on
**Arcanus alone**. The map generator makes one plane, and everything that exists only because
there are two is removed or refused. From the code and data (a first list, **not yet worked
through; each line is a check**):

- **Map and features.** `GenParams::planes` has an entry per plane; the second is skipped. Towers
  are placed at the same square on both planes to connect them, so there are none (or they are
  plain features). The Myrror node count and mineral share are unused; the lairs and sites that go
  on Myrror are dropped from the totals (`strong_sites`, `weak_sites` count both planes today; they
  need halving or a per-plane count).
- **Wizards.** The **Myrran retort** is not offered (it only means starting on Myrror, and Myrror
  spells and units), the Myrran ready-made wizards are hidden from the list and the AI's random
  draw skips them, and the Myrran rule of 4.8 is off. The custom wizard screen's pick budget is
  unchanged.
- **Content that needs Myrror.** Myrror-only races and units (a wizard cannot be one), Planar
  Travel, Plane Shift and Planar Seal (they would have no effect: they are removed from the
  spell pool, as the Spell of Mastery is when off, so they cannot be researched), and the
  overland plane switch in the client (the Plane button, the minimap's second plane).
- **The AI.** Any code that picks a plane or plans plane travel must treat a one-plane map as
  normal. To check how `f4x-ai` reads the plane.
- **Saves.** A saved map with one plane must load; `MapSave` stores planes by list, so to check
  that a missing plane is accepted and that the fog has one plane's layers only.
- **Score.** The final score has no plane term, to check.

Because it removes content, the screen shows what goes ("Myrran wizards, Planar Travel, Plane
Shift and Planar Seal are not in this game"). It is stage 4 because of the number of places that
assume two planes.

### 4.10 Hardcore mode (stage 4)

Designed in task 790 and built on this record as `victory.hardcore`, a switch under
Extras. It bundles three rules:

- **no undo**: the undo of orders (task 90) is off for the game;
- **permanent death**: a banished wizard is defeated at once, which is `spell_of_return = Off`
  forced (4.6), and the Return spell is not available;
- **one save file, constantly updated**: the game saves after every command that matters and at
  every turn end into a single file, cannot be saved elsewhere and cannot load an older state;
  the client refuses the quick-load key and the file picker.

The first two rules are plain reads of the record. The third needs client work (auto-save on
every important command, the file lock, the menu changes) and a note on the hall of fame entry
(task 88), which is why it is stage 4. It is saved in the settings, so a load keeps the rule.
Hardcore does not change the dropdown (it is an extra) but the screen shows it in the base block's
note ("Average + extras").

## 5. The screens

### 5.1 The options step

The original's options step (`options_screen.rs`): difficulty, opponents, land size and magic power,
the map size and the map generator, and a **Custom** button that opens the screen of 5.2. A
difficulty chosen here keeps what the player changed on the Custom screen.

### 5.2 The Custom screen (task 576)

`custom_screen.rs` shows every setting of the table `f4x_def::settings::row::rows`, with tab markers
on the left; a tab with changes by hand shows their number. A headline above the box names the
screen and the open tab ("Custom Rules: Wizards"); a line "Rules: set. Difficulty: level." stays
on every tab. A click steps a value on, a right click back; Up, Down, Left
and Right change the tab. OK keeps the settings, Back drops them. A new setting is one row of the
table (its tab, text key, kind, getter and setter) and its text; a test fails when a field of the
record has no row, and another when a tab no longer fits.

| Tab | Settings |
|---|---|
| Version | the setting sets (5.3), the map seed and console cheats |
| Difficulty | the level, starting gold, mana and picks, the computer wizards' cities' bonuses, neutral city size, raider size, score |
| Wizards | book limits, Life with Death, Myrran and Alchemy variants, starting units, how the computer wizards are made |
| Races | which races the computer wizards and the neutral cities get, food of a farmer, production of a worker |
| Map | opponents, land, size, magic power, generator, towers, neutral cities, roads, nodes, minerals, encounter sites and monsters |
| Economy | settlers, city size and distance, upkeep, production, treasure |
| Magic | Spell of Mastery and Spell of Return, other spell rules, summoning circles |
| Battle | fleeing, units on a square and in a battle, walls, immunities, battlefield, forecast |
| Units | unit abilities, ship capacity, heroes and items |
| Diplomacy and events | relations, diplomacy options, loot, random events |

The same screen serves three uses (`custom_screen::Mode`): the settings of the next game, the
default game settings (below), and a running game's, which is read-only and has no sets.

**The map seed** (task 818). On the Version tab of the next game's settings a field takes the
seed: a click opens it, digits typed or pasted (Ctrl+V or Cmd+V; anything but digits is dropped,
at most 18 digits) go on it, Backspace takes one off, Escape or a click elsewhere closes it, and
**Random Seed** empties it. Empty means a fresh seed. OK keeps it (`App::choose_seed`): the next new
game starts from it, the game after gets a fresh one again; `--seed` fixes the seed of every game
until Random Seed is pressed. The same seed, settings and human wizard give the same game (a test
starts two). A running game shows its seed read-only on the same tab; the console's `new` takes
the seed as its first word.

### 5.3 Setting sets

A game's settings are three layers: the **difficulty level**, a **setting set** on top of it (a
version, a patch or a mod), and the player's **changes by hand** on top of that. The screen shows a
change by hand in red, and in green what the last Apply or difficulty choice changed.

- A set (`f4x_def::settings::set::SettingSet`) names only what it changes of the level, by the ids
  of the rows (the text key without `custom.`). It holds settings alone, no units or spells.
- The base content has **no set** (`setting_sets: []` in `rules_settings.ron`; the values of the
  levels are the original's 1.31). A set comes with a **version mod** (`docs/mod-versions.md`) as
  a `Patch` of `rules_settings.ron` that lists the one set of the version: **1.3 with bugfixes**
  (`v131`, no changes) in `mods/original_1_3` and **1.6 community patch** (`v160`) in
  `mods/community_patch`. The mod is the first and only shipped set, the one a new game starts
  with; its name is the text key `custom.set_<id>` in the mod's `text/`, and `custom.set_none`
  names the base game without a version mod. The soak takes the version as `--rules ID` (the id of
  a version mod, `original_1_3` unless asked). What the original has and 1.31 therefore has on (the
  original map generator and battlefield, the limit on the computer wizards' races, the immunity
  exceptions, the penalty for trespassing allies) is off in the community patch.
- **MK's mod set is deprecated** (17 December 2026) and gone; the options its author wanted are to be
  rebuilt on the rules of the Warlord mod (task 1071). The columns below that say "MK's mod" or "the MK
  mod" describe the set as it was.
- The player's sets are files in `settings/sets/`:

  ```ron
  (name: "Big battles", changes: {"max_tile": 18, "walls_cover_city": true, "start_reveal_radius": 2.5,
                                  "spell_of_return": "human_only"})
  ```

  Without a name the file name is used. A file that names an unknown setting or a value out of range
  is refused with the reason. To import a set, copy its file into the folder.
- **Load...** reads a file and lists it beside the shipped sets without applying it. **Save...** asks
  for a name and writes the settings as they differ from v1.3 at the chosen difficulty, map choices
  included; the saved set becomes the applied one.
- **Apply** puts the selected set under the changes by hand, which stay. **Apply with Override**
  drops them: the settings are the level and the set.
- A change of difficulty keeps the set and the changes by hand.

## 6. Room for more

1. **A new field is a three-line change**: add it to the struct with `#[serde(default = ...)]`, give
   it a range in `validate`, add a row in the advanced screen's table. No save migration.
2. **Groups are fixed, fields are not**; the screen is built from a `&[Row]` table, so a new field
   needs no new layout code. Each row says whether it counts for Custom (a level fills it in) or is
   an extra.
3. **Candidates already named** in other docs: more than four opponents (done, task P3 in `TASKS-DONE.md`); starting
   fame and the capital's size (4.2); per-event on/off (4.5); ruleset switches such as the
   community patch's rule changes (task 787: each patch rule is a setting, default original);
   the undo setting (task 90); stack limits above nine ([`large-stacks.md`](archive/large-stacks.md)); a
   raised city size cap (stage 4).
4. **The human's multipliers**: none; the AI group is for computer wizards only (task 593, closed).

## 7. Validation

`GameSettings::validate` returns a list of problems (not just the first), used by both screens, the
console and the loader:

- every field within its range;
- `picks` at least the cheapest legal wizard; `max_books_per_realm * 5 >= picks - 1` is not
  required (a wizard may leave picks unused? No: the original forces all picks to be spent, and
  `wizard/mod.rs` reports `UnspentPicks`; a `picks` the books cannot absorb is refused here with the
  reason);
- `opponents` fit on the map (a minimum area per wizard; the existing check
  `Fortress sites that feed eight` fails for tiny maps, so a size below it is refused here instead of
  at generation);
- `map_width * map_height * land_percent` leaves room for `tower_count`, sites and nodes (the
  generator's `GenError::BadParams` is the backstop, and the screen explains it);
- `hardcore` forces `spell_of_return = Off` and is shown as such.

A loaded save with an out-of-range value is **clamped, not refused**, and the load reports it, in
the same spirit as `game.magic_strength = self.magic_strength.min(2)` today.

## 8. Tests

- Round trip: a non-default `GameSettings` through snapshot save and load, byte for byte.
- Out-of-range values in a save are brought into range on load.
- Preset check: for each difficulty, `lair_*`, `neutral_city_size_bonus` and `score_percent` give the
  numbers the code produced before (golden values from the current functions).
- Baseline: the internal `flat` preset (100 gold for all, AI percents 100, picks 11, no
  randomisation) reproduces today's soak byte for byte, which proves the plumbing is neutral. The
  Average preset then changes the soak once (3.2); regenerate it and say so in the commit, as for
  task 219. (`flat` was removed by task 459, 2 November 2026: the soak and the learning tools play a real level.)
- Custom: changing any level-filled value shows Custom; putting it back shows the level again;
  changing an extra does not.
- AI wizards: with a fixed seed, no repeated preset, the Myrran rule holds for four or more wizards
  above Normal, picks used equal the budget, consolidation and erasure only where the level says.
- Flee: Intro and Easy lose nothing when the player on turn flees; Average does the roll; a
  sleeping, confused or webbed unit is always lost.
- AI group: an AI city's figures are multiplied by its percents and a human city's are not; a
  neutral city's are not either; the multiplier is applied at the end of the calculation.
- Split values: human and AI wizards get their own gold, mana and picks at setup.
- One test per switch: Mastery off (the cast is refused and research does not offer it); Return in
  its three modes with a human and an AI loser; stack limit 5 (move, gate, spell, battle summons,
  AI gathering all stop at five); starting gold and mana at setup, split human and AI; events off fire
  nothing and `event_frequency` Half fires about half as many nothing over a long run.
- Screen: the pure parts (applying a set, the changes by hand, the row table's ranges) in unit
  tests; drawing is checked by hand with a screenshot, as other screens are.

## 9. Stages

1. **Wireframe, save, load, default difficulty.** `world/setting.rs` with `GameSettings` holding the
   basic block and the groups as empty or default structs; `World::settings()`; the snapshot field
   (old saves are not migrated: a save without the record reads as the defaults);
   `validate`; presets as functions that so far return the same numbers as the code uses today;
   the new-game path takes a `GameSettings`; the console `new` and `settings` commands. **No
   behaviour change**, soak identical, and the default difficulty is Average as now. Tests:
   round trip, `validate`.
2. **The base screen with the original's settings.** Task 94's base block (difficulty, opponents,
   land size, magic power, seed) over the record, and the original's difficulty effects behind it:
   starting gold and picks by level (human and AI), the `ai` multipliers, the AI wizard rules
   (4.8), lair guards and treasure, neutral city size, score scale, safe flee, event frequency and
   the Intro switch-off (with task 68). The soak changes once; `flat` stays for the soak.
3. **Advanced settings that are easy to build.** The advanced screen with the dropdown and Custom,
   and the **Advanced settings...** button. Rows: starting gold, mana and picks (human and AI),
   the AI multipliers, the AI wizard block, starting units (4.2), the switches (Spell of Mastery, Spell of
   Return, heroes, lairs, neutral cities, raiders, random events and their frequency, fleeing),
   the lowered stack limit and city size cap, city distance, map size and counts, score scale.
4. **Hard settings.** **No Myrror** (4.9) and **hardcore mode** (4.10), larger stacks ([`large-stacks.md`](archive/large-stacks.md)), a raised city size cap
   and the other settings that need new art, layout or balance work: more than four opponents, per
   event switches. Each gets its own task and its own tests, and its range on the screen is raised
   only when it is done.

Tasks 89 and 94 become stages 1 to 3 (tasks 246 and 247, and task P47; stage 4 is task P48, formerly tasks 248 and 249); the presentation half of task 94 is separate (not saved per
game).

## 10. Open questions

Settled on 16 October: the screen is task 94's base screen plus an Advanced button; the advanced
screen has a difficulty dropdown with Custom; `flat` is internal; event frequency is Half, Normal
or Double; the human getting the AI multipliers is a custom switch; settlers are a custom option,
not in the default; larger stacks are a later design.

Settled later the same day: ready-made wizards stay on offer with other picks and get the extra
books or retorts as in 4.1; the Myrran AI wizards are made by taking three books, not by
redrawing (4.8); the dropdown covers only what the original's difficulty touches (3.2); the basic
summon is the first summoning spell from the wizard's starting spells (4.2); no Myrror and
hardcore are stage 4.

Still open:

1. **Fewer picks than a ready-made wizard costs.** The extra-picks rule is decided; the opposite
   is not. Remove books by the same rule run backwards (the realm with most books loses one, a coin
   flip on ties, then retorts), or refuse such a count for ready-made wizards and offer the custom
   screen only?
3. **The free spirit's mana.** Settled 29 November 2026: the starting spirit is an ordinary unit that pays its
   upkeep (4.2).
4. **Order of the starting spells.** No longer open: the first summoning spell's creature is not built (4.2).
5. **Which three books** go to a new Myrran AI wizard (4.8): random, weighted by books, keeping at
   least one book, is a proposal.

## Default game settings

The start menu's Settings screen has a "Default Game Settings" button: the Custom screen for the
settings every new game starts from (`settings::DefaultGame`: the set and the settings, kept in
`settings/default_game.ron`; without the file they are v1.3 with bugfixes at the content's level). The
options step starts from them, and a difficulty chosen there keeps what the defaults changed. A
shipped set is read from the content as it is today; a player's own is kept whole in the file. A save
that does not name a setting takes its value from them (`settings::with_fallback`, used by
`App::load_from`), not from the built-in value.
