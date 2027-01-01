# How game state is stored, and the rules layer

**Version: 0.2.0** (`Cargo.toml`). Saves and replays of another version of the game are refused (section 3.9).

The original keeps fixed arrays of packed records referred to by index, with limits, meaning hidden in index
ranges and flag bits, and cached values. This project uses entities with components, typed ids into
definition tables, and values computed on demand.

## 1. The original in brief

About 1000 units, 100 cities and 6 wizards in fixed arrays; enchantments as bit flags; cached city yields; a
stack is just the units on a square.

## 2. This project's model

`World` owns: the `hecs` store (`ecs`), the player index and monsters' player, the map (two planes of grids
plus a square-to-feature index), the fog, the content, diplomacy, the battle in progress, the settings and a
serial counter. It does not advance time: `f4x-master`'s `Game` passes commands to
`World::apply(Command, rng) -> Vec<Event>`, calls the turn operations and holds the random numbers.

**Three kinds of data:** entities (identity and varied attributes), definitions (immutable registries,
pointed at by typed ids), and resources (dense or global: map grids, fog).

**Access.** `World`'s fields are private to core. Other crates use queries (`units()`, `economy()`,
`player(id)`, `wizard(id)`, `content()`, `map()`), play through `Game::apply`, and set up tests and tools with
the setters and `cheat_*` mutators. An AI reads through `PlayerView`, which shows only what a human sees.

**Domains** (diplomacy, wizard magic, battle, map and fog, modifiers):
1. A new rule goes on its domain, not on `impl World`; `World` routes and applies.
2. A domain's fields are private to its module.
3. It takes what it needs (content, rng, numbers, a context), not `&mut World`.
4. It asks the rest of the world through a read-only `&World` and small queries in `world/view.rs`.
5. Changes outside itself come back as outcomes and events.
6. Random numbers are a `&mut GameRng` passed in.

Ways to lend state: borrow fields apart (wizard handles), take a domain out for a call
(`with_diplomacy`), or a read handle (`UnitView`, `Economy`). Components are added with `World::put` and
removed with `World::strip`. Failures are typed errors or events.

## 3. The entity model

A wrong structure is moved, not worked around; names are singular.

### 3.1 Entity kinds

| Entity | Module | Main components |
|---|---|---|
| Player | `player/` | `PlayerId`, `Treasury`, `Tax`, `Offers`, `Defeat`, `PlayerKind`, `History`, `WizardLink` |
| Wizard | `wizard/` | name, portrait, banner, books, retorts, spells, research, skill, fame, personality, objective, fortress, summoning circle, banishment, `PlayerLink` |
| Unit | `unit/` | `Unit`, `Owner`, `Position`, `Hurt`, `Experience`, `MovesLeft` |
| Hero | `hero/` | `Hero`, `HeroState`, `Experience`; unit components while serving |
| City | `city/` | `City`, `Position`, `Owner`, `Population`, `Buildings`, `Production`, `BuildQueue` |
| Spell instance | `spell/` | `SpellCast`, `Caster`, `SpellTarget` |
| Terrain feature | `feature/` | `TerrainFeature`, `Position`, `Node`, `Lair`, `Volcano` |
| Item | `item/` | `ItemKind`, `Name`, `Bonus`, `Powers`, `Charges`, `HeldBy` |

Everything with a `Serial` can be named in a save and command log. Definitions are never entities.

### 3.2 Player and wizard

Two entities: the **player** is who plays (treasury, offers, units, cities, defeat, cheats on or off); the **wizard** is what
creation makes and what follows (spells, research, skill, fame, fortress, banishment). A player may have no
wizard: each race's neutral player and the monsters' player. What a player is comes from `PlayerKind`, never
from an id range. Fame is the wizard's; offers and the armory are the player's.

### 3.3 Links and ids

Inside the world links are `Entity` values. `PlayerId` identifies a player outside it (fog, diplomacy, saves,
display) and is never reused. Every unit, hero and city has a real owner. Race players have ids from 100 plus
the race number, exist for the whole game and are dormant with no city or unit; the monsters' player is in no
player list. A square-to-feature index in `Map` is never saved.

### 3.4 Spell instance

A cast is an entity only while it lasts or is being paid for; instant spells leave nothing. It has a caster
and a target (global, wizard, city, unit, feature, battlefield) and no timer. A cast in progress holds the mana
owed (also item crafting and hero raising). Dispel and upkeep are queries over instances. Not instances:
battlefield enchantments (in `Battle`), corruption and enchanted roads (map layers), random events,
volcanoes (features) and `TempEffects`.

### 3.5 Hero

One hero of each of the 35 types exists for the whole game, rolled at setup and named by type number.
`HeroState` is `Free`, `Serving` (one wizard), `Dead` (may be resurrected) or `Gone`. `remove_unit` is the one
exit of a hero's body. A wizard may have any number serving; the roster limits supply. A defeated wizard's
heroes are freed.

### 3.6 Terrain feature

Only features something happens on are entities: sites, towers, nodes, volcanoes. Minerals, roads, rivers,
lakes and corruption are map layers. A node has its own base terrain. Lair guards are hidden units of the
monsters' player on the site's square; a site is cleared when none is left. The hoard holds item values,
made into items when claimed.

### 3.7 Item

One entity per item, with `HeldBy`: a hero slot, a vault slot, being crafted or offered; an unheld item is
despawned. `ItemSlots` and `PlayerItems` are derived back-links. The vault is unlimited. A slain hero's items
pass to the heir or winner.

### 3.8 Lifecycles

Removing a unit or city removes the spell instances targeting it. A conquered city changes owner. A defeated
wizard loses its spells and units, its nodes are freed and its cities turn neutral. Players and wizards are
never despawned, so score, history and diplomacy can refer to them.

### 3.9 Saving and replaying

A `SaveFile` (`f4x-master`) holds the versions, the game's state (phase, order of play), the world `Snapshot`
(`SAVE_VERSION` 8) and the AI plans (`turn-structure.md` 10.8).

- Entities are listed by kind in `Serial` order; links are creation numbers. Content is written by its
  number. An entry's `id` is only an alias; code naming one definition writes the number with the alias beside
  it (`scripts/check_id_aliases.py`), and a rule for many definitions is a tag in the data:
  `tags` of a spell, `flags` of an ability (`UnitFlag`; a unit has those of its abilities), the argument of a hook
  for the one spell that does a thing (`UnitEffect::SpellLock.spell_in(rules)`).
- Map layers and fog are grids; the battle in progress is saved too.
- On load: settings in range, content fingerprint equal (else refused), version in the compatible range, and
  all problems reported together. A checksum mismatch loads with a warning.
- Command logs name units and cities by serial (heroes by type).

### 3.10 Outside the world

Map layers, fog, content, `Diplomacy`, world events, the battle, the round (moved on by the game). Turn, game end, reactions, random
numbers, undo and replays belong to the game.

### 3.11 Reading and writing
Read handles over the parts needed; changes are functions over `&mut hecs::World`. `hecs` queries have no
order: sort by `Serial` wherever it shows.

### 3.12 The army ledger

Each player has an `ArmyLedger` (`unit/ledger.rs`): its units by creation number. It points at units and
holds their **standing orders** (go to, road work) and the **unit tasks** (role, target, musters, rallies),
changed by `Command::Task`; the rules never act on tasks by themselves. `Command::WalkTasks` and `CheckTasks`
move units as their tasks say (`ai-design.md` 13.3). Units join (`enlist`), change sides (`transfer`) and
leave (`strike`); departures are recorded. Serving heroes are in it; others stay in the hero list.

### 3.13 Who stands where
`World::occupancy` (units per square) and `city_index` are rebuilt each round and on load, kept exact by the
few operations that move or remove things, and checked in tests (`F4X_CHECK_SQUARES=1`).

### 3.14 Derived caches for the AI
Road networks (per grid, dropped when a road changes) and per-turn city figures (dropped when the world
changes; `F4X_CHECK_CITIES=1` verifies). Neither is saved.

## 4. The rules layer

Data-driven, composable, deterministic, integer only. Types are in `crates/f4x-def/src/rules/`, content in
`crates/f4x-def/content/`, validated by `f4x-tools validate`.

- **Definitions** (races, units, buildings, spells, abilities, realms, items, level paths) refer to each other
  by number; instances hold a def id plus their own state. `rules.ron` holds tunable numbers. Which races can
  build what: `design.md` section 11.
- **Stats** are a closed enum (`stats.rs`); content cannot invent them. A modifier is
  `{stat, op, value, source}` with `Add`, `Percent` (summed), `Min`, `Max`, `Set` (lowest wins), applied in
  that order, then the stat's floor (most stats floor at zero). `Moves`' `Min` raises the base before
  additions.
- **Abilities, spells, buildings and items** use conditions, target selectors and effects (`effects.rs`):
  `Modify`, `GrantAbility`, `Damage`, `Heal`, `Exalt`, `Slay`, `Summon`, `Custom(name, args)` for a registered
  Rust hook (checked against the content).
- **Triggers** are `Passive` and `OnCast` only. There is no event bus: each subsystem reads the rules it
  understands, and the turn is an ordered sequence of calls (`turn-structure.md`). Returned `Event`s are
  notifications.
- **Realms** are a closed enum (Nature, Sorcery, Chaos, Life, Death, Arcane).
- Numbers are small, as in the original: stats of about 1 to 10 with figures per unit.
