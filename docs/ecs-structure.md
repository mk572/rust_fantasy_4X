# How game state is stored (and how that differs from the original)

**Version: 0.1.0** (`Cargo.toml`). Saves and replays of another version of the game are refused (section 3.9).

The original game keeps its world in fixed-size arrays of packed records and refers to
things by array index. This project keeps it as entities with components, typed ids into
definition tables, and values computed on demand. This document explains the layout of
`f4x-core`, why it differs, and the rules to follow when adding to it.

Facts about the original come from the ReMoM clone's headers (a faithful port of the
original code): `MoX/src/MOM_DAT.h` and `MOM_DEF.h`. Record sizes are for the original
16-bit layout.

## 1. The original's model in brief

| What | Original |
|---|---|
| Units | One array, 1009 slots of 32-byte records. A unit stores its type index, position, owner, level, experience, damage, remaining moves, and its enchantments and mutations as bit flags in 16/32-bit words. In the code a stack is not a stored object: it is whatever units share a square. |
| Cities | One array, 100 slots of 114-byte records. Buildings are a status byte per building (36 of them: unbuilt, replaced, built...), city enchantments are 26 bytes holding "0, or the casting player's index + 1", and the current product is one integer (below 100 a building, 100 and above a unit type). Computed yields (gold, food, mana, research, production, upkeep) are cached in the record and recalculated when something changes. |
| Players | A fixed array of 6 wizard records of 1224 bytes each: picks, known-spell table, global enchantments (24 flags), up to 6 heroes, mana, gold, research, tax rate. |
| Map (see `map-layers.md`) | Two planes of 60x40 terrain-type numbers (762 of them, including the shore and river variants that make autotiling work), plus separate per-square bitfields for specials, flags and exploration. |
| Sites | Fixed arrays: 102 lairs, 30 nodes, 6 towers, 138 magic items. |
| Combat | A separate temporary `Battle` record of battle units copied from the overland units at the start of a fight (not part of the `hecs` world); see `combat.md`. |
| Content | Tables of records (units, buildings, spells, races), some in the executable's data segment and some in the `.lbx` files; code refers to them by index and by compiled-in constants (`bt_Barracks`, `spl_Fireball`). |

Consequences of that model that matter here: hard limits (a 101st city is impossible),
meaning hidden in index ranges and flag bits, cached values that can go stale, and
behaviour that depends on slot order.

## 2. This project's model

```
World                                  (world/mod.rs; the owner and the orchestrator)
├── ecs: hecs::World                   every kind of thing that has an identity: units (heroes are units with a
│                                      `Hero`), cities, players, wizards, terrain features, spell instances,
│                                      items (section 3)
├── player_index: HashMap              `PlayerId` to the player's `Entity` (`World::player_entity`)
├── monsters: Entity                   the monsters' neutral player (`MONSTERS`), in no player list
├── map: Option<Map>                   the dense grids of two planes (docs/map-layers.md) and the index from a square
│                                      to its feature entity; the tiles are not entities
├── fog: Fog                           what each player has explored
├── content: Content                   definitions loaded from data (content.rs bundles them): terrains (`map/terrain.rs`), features (`feature/def.rs`), rules
│   └── rules: Rules                   registries: races, units, abilities, buildings, realms, spells,
│                                      items, level paths
├── diplomacy: Diplomacy               contact, relations, treaties, proposals (diplomacy/mod.rs)
├── battle: Option<ActiveBattle>       the fight in progress: a `Battle` plus the overland units it
│                                      was copied from (battle/); saved with the
│                                      world (`Snapshot.battle`, battle/save.rs)
├── settings                           the game's settings (`world/setting.rs`)
├── human: Option<PlayerId>            the human wizard
├── mastery: Option<PlayerId>          the wizard who completed the Spell of Mastery
├── next_serial                        the counter behind `Serial` (section 5)
├── events, item_awards                random events going on; items that fell to wizards from slain heroes
├── override_log                       the console's override (cheat) commands that changed the game, saved; a game with entries is `cheated` and does not enter the Hall of Fame
└── auto_orders                        the orders of the last auto-resolved battle, and those given to the next in a replay
```

In the code `World` is the game's world (the map and everything on it), `ecs` is its entity store and `hecs::World` is always written in full.

Section 3 is the design of the entities; section 3.9 is the save.

What a player does reaches the world as `World::apply(Command, rng) -> Vec<Event>`; commands name
entities by `hecs::Entity`; events report what happened. The `World` does not advance time: a
`Game` (`f4x-master`) owns it, passes the players' commands on (`Game::apply(player, command)`), calls
the turn operations (`turn.rs`) and holds the random numbers. The client and the AI go through the
game; tests of core use the world alone.

### Three kinds of data

1. **Entities with components**: things that have identity and different attributes
   (units, cities). State that changes during play lives here.
2. **Definitions**: static content loaded once into registries (`Registry<UnitDef>` and so
   on). Never mutated at runtime. An entity points at its definition with a typed id.
3. **Resources owned by `World`**: things that are numerous, dense or global (the map
   grids, fog). They are plain fields, not entities.

The rule of thumb: if it has an identity that other things refer to and a varied set of
attributes, it is an entity; if it is addressed by coordinates or is one per player, it is
a field of `World`. A player is one per player and still an entity, because other things point at it.

### Who may read and change what

The fields of `World` (`ecs`, `map`, `fog`, `content`, `player_index`) are private to `f4x-core`. The
other crates ask the game through its queries (`units()`, `economy()`, the handles `player(id)` and `wizard(id)`, and `world/access.rs`:
`content()`, `map()`, `player_ids()`, `is_explored`, `city_buildings`...), play through
`Game::apply`, and set a game up by hand (tests, scenarios, tools) through the setters of
`world/access.rs` and the `cheat_*` mutators of `world/cheat.rs`, which the console's override commands, debug screens and tests use. An AI wizard reads through a `PlayerView` (`player/view.rs`): its own things, the cities of
others on squares it has explored and the units on squares it sees, so it cannot know more than a
human player. Tests of other crates may read a component with the hidden
`World::component::<T>`.

### Domains: how the code is organised

A **domain** is a part of the rules with state of its own and rules that mostly concern that
state: diplomacy, a wizard's magic, the battle engine, the map and fog, the modifier engine.
`World` owns the state and orchestrates; it does not hold the rules. The base rule is in
[`design.md`](design.md) section 3, the audit and the plan are in
[`architecture-plan.md`](archive/architecture-plan.md). In short:

1. **A new rule goes on the domain it belongs to**, as a method of that domain's struct or a
   function over the pieces it needs, not as another `impl World` method. `World` only gets
   orchestration: routing a `Command`, building the arguments, applying what comes back.
2. **A domain's fields are private to its module.** Other modules call its methods; they do
   not reach into its fields. (`Diplomacy` is private in this sense; the wizard's rules are
   methods of the wizard handles in `wizard/sheet.rs`, over components of the wizard entity.)
3. **A domain takes what it needs, not `&mut World`.** Its methods take `&Content`, `&mut GameRng`
   or numbers the game worked out, or a context value (`DiplomacyCtx`).
4. **The rest of the world is asked of a read-only `&World`**: its handles (`player`, `wizard`) and a
   few questions with plain-data answers in `world/view.rs` (what a wizard sees, a player's units,
   a city count). There is no fake of the world: a domain's tests build a real game
   (`testutil`), so they run on the code the game runs. A question goes into `view.rs` when two
   domains need it.
5. **What a domain wants changed outside itself comes back as outcomes**, not as writes:
   diplomacy leaves `Outcome::Gold` and `Outcome::Spell` in its context, and `World` applies
   them. Events are returned the same way.
6. **Random numbers come from a `GameRng`** that the caller passes in (`f4x-def`'s `rng.rs`, re-exported by core's `world/rng.rs`). It is the
   `Game`'s (`f4x-master`), not a field of `World`: each operation that draws takes `&mut GameRng` as
   its last argument and hands it on to the domain.

Three ways to give a domain what it needs, all in use:

- **Borrowing the fields apart**, where the domain's state is a field of something `World` can
  borrow beside the content (the wizard handles: `World::wizard`, `World::wizard_mut`).
- **Lending the domain out for a call**, where its rules need the whole game as a read-only
  view (`Diplomacy`: `World::with_diplomacy` takes the state out of the world, runs the rules
  over `&World`, puts it back and applies the outcomes; a rule that draws is also handed the
  generator). The spell executor's host (`WorldHost`) holds the borrowed generator for one cast.
- **A read handle over a few fields** where the domain's state lives in the ECS (units:
  `UnitView<'a>` holds `&hecs::World` and `&Content`, made by `World::units()`; the city's yields likewise in `Economy<'a>` over the `hecs::World`, the map and the content, made by `World::economy()`; what changes
  units is a function over `&mut hecs::World`, such as `unit::spawn`, `experience::gain_xp` and
  the `spell/temp_effect.rs` functions). A test builds a `hecs::World` and the content and no `World`.

Components are given with `World::put` / `put_bundle` and taken off with `World::strip` (`put_in`,
`strip_in` for a bare `hecs::World`): a component that is not there is fine, an entity that is gone
stops a debug build. Failures are typed errors (`MoveError`, `ItemError`) or events
(`Event::OrderFailed`); the AI records what it gives up with `Ai::note_failure`. `PlayerView` is the
boundary that keeps the AI from holding a `&World`: it reads only what a human sees.
`scripts/find_wrappers.py` lists functions that only pass a call on.

Every domain of the game follows this, and the battle engine, the rules layer, the map and the fog always did. `f4x-tools world-methods` reports the number of `impl World` methods per file, as a guideline.


## 3. The entity model

A wrong structure is moved and not worked around, and names are singular.

### 3.1 The entity kinds

| Entity | Module | Components |
|---|---|---|
| **Player** | `player/` | `PlayerId`, `Treasury {gold, mana}`, `Tax`, `Bonus`, `History`, `GrandVizier`, `Offers`, `Defeat`, `PlayerKind` (a wizard, human or computer; a race, with its race; the monsters), `WizardLink`, `PlayerItems` (once it has held an item), `Serial` |
| **Wizard** | `wizard/` | `Name`, `Portrait`, `Banner`, `CapitalRace`, `Books`, `Retorts`, `Skill`, `PowerSplit`, `Research`, `KnownSpells`, `Candidates`, `Fame`, `Origin`, `Personality`, `Objective`, `Fortress`, `SummonAt`, `Banishment`, `PlayerLink`, `Serial` |
| **Unit** | `unit/` | `Unit`, `Owner`, `Position`, `Hurt`, `Experience`, `WeaponQuality`, `MovesLeft`, `Standby`, `Serial`, `Bridge` (a ship parked as a bridge, `unit/transport.rs`), and the other components it has today |
| **Hero** | `hero/` | `Hero` (type number, name, abilities, casting skill, spells), `HeroState`, `Owner`, `Experience`, `Serial`; the unit components while serving, `ItemSlots` among them |
| **City** | `city/` | `City`, `Position`, `Owner`, `Population`, `Farmers`, `Buildings`, `CityRace`, `Production`, `BuildQueue` (when something is queued behind the current item), `Serial` |
| **Spell instance** | `spell/` | `SpellCast {def}`, `Caster`, `SpellTarget`, `Serial`; `Owed`, `Crafting` on a cast in progress |
| **Terrain feature** (active: tower, node, encounter site, volcano) | `feature/` | `TerrainFeature(FeatureId)` (all but a volcano), `Position`, `Serial`; `Node` and `Lair` (a node and a tower have both), `Volcano`; `Owner` where owned |
| **Item** | `item/` | `ItemKind`, `Name`, `Bonus`, `Powers`, `Charges`, `Prefab`, `HeldBy`, `Serial` |

Everything with a `Serial` can be named in a save and in a command log (section 3.9). Definitions
(`SpellDef`, `UnitDef`, `FeatureDef`, `ItemDef`...) stay registry data and are never entities.

### 3.2 Player and wizard

Two entities, because they answer different questions.

- The **player** is who plays. It has what it owns and does: gold and mana, the tax rate, its offers,
  what kind of player it is (`PlayerKind`: the human's wizard, a computer's, a race's player or the monsters), whether it is defeated, and through `Owner` its units, cities and
  heroes. Mana is the player's resource (the reserve pays the upkeep); casting skill is the wizard's.
- The **wizard** is what the wizard creation screen makes, and what follows from it: name, portrait,
  banner colour, the capital race, spell books, retorts, the spells known and on offer, research,
  casting skill and the split of power between mana, research and skill, fame, personality and objective, and the fortress and summoning circle (a wizard's
  home) with the banishment that follows from losing it.
- A player may have no wizard. The neutral player of each race (all its independent cities) and the monsters' owner are players
  with a `PlayerKind` other than `Wizard` and no `WizardLink`. Code that reads a wizard for "every player" (before the rework
  `player.magic`) must handle the missing wizard explicitly.
- The two refer to each other (`WizardLink`, `PlayerLink`) and are made together by game setup and
  by the AI wizard builder. `World::player(id)` and `World::wizard(id)` return read handles.

Where a thing goes when it is not obvious: **fame** is the wizard's (it is on the wizard sheet);
**offers** are the player's (a pop-up a turn brings); **the armory** is the player's (vault slots hold
item entities held by the player); **defeat** is the player's, **banishment** the wizard's.

### 3.3 Links and ids

- **Inside the world, links are `Entity` values**: `Owner(Entity)` on a unit, city, hero or feature
  points at a player; `Caster(Entity)` on a spell instance at a wizard; `SpellTarget`, `HeldBy`,
  `WizardLink` and `PlayerLink` hold entities. A link to something that has gone is a bug; the lifecycle
  rules in 3.8 say who despawns what so that none dangles.
- **`PlayerId` is the key for what lives outside the world**: the fog, the diplomacy pairs, the map's
  owner fields, saves, console commands and display ("wizard 3"). It is defined in `player/`, is a
  component of the player entity and is never reused. One index `PlayerId` to `Entity` on `World`
  turns one into the other. No owner is ever a raw `u8`.
- **A unit, hero or city is always owned by a real player**: a human wizard, an AI wizard, an
  independent city's player, or the monsters' player. Nothing is ownerless and nothing has a
  placeholder owner. Tests build only such situations; a test of a situation the game cannot
  create in normal play exists only to test error handling (a rejected command, a refused save).
- The neutral player of a race has the id `FIRST_RACE_PLAYER` (100) plus the race's number (`player/race_player.rs`: `race_player_id`, `World::race_of_player`, `race_player`, `seat_of`); every race has its player from the start of a game to its end (`add_race_players`). One with no city and no unit is dormant (`is_dormant`): it takes no turn and nobody deals with it, but it keeps its treasury and vault, so a list of all players (`player_ids`) includes it. The one player
  that owns the monsters is made with the game (`World::monsters`, id `player::MONSTERS`, kept at
  255; the save does not store it, the game makes it). It is an entity with `PlayerId` and `PlayerKind::Monsters`,
  and is in no list of players (`World::has_player` is false for it). What a player is, is its
  `PlayerKind` component (`World::player_kind`, `is_wizard`, `is_neutral_player`, `race_of_player`; task 908),
  never an id test; the numbers stay as they are, and only a save from before the kind reads it from them
  (`PlayerSave::kind`).
- `World::set_owner(thing, player)` hands a unit or city to a player; `units().unit_owner` and
  `economy().city_owner` give the `PlayerId` back, `unit_owner_entity` and `city_owner_entity` the
  entity. `economy().cities()` returns `CityInfo` (name and owner id) for display code.
- A **position index** (square to entity, for terrain features) is the one other index. It is kept
  in the `Map` (which the economy handle already holds), is updated when a feature is spawned or
  despawned, and is never saved: loading spawns the features again.

### 3.4 Spell instance

A spell cast is an entity only while it lasts or while it is being paid for. An instant spell does its
work and leaves no entity.

- `SpellCast { def: SpellId }`: which definition. `Caster(Entity)`: the wizard. `SpellTarget`:
  `Global`, `Wizard(Entity)`, `City(Entity)`, `Unit(Entity)`, `Feature(Entity)` or `Battlefield`.
  There is no timer: every spell of the game is instant or lasts until it is dispelled or its caster
  loses it (`SpellDef::duration`).
- A **cast in progress** is a spell instance in a casting state, with the mana still owed, owned by
  the wizard; finishing it either does the instant effect and despawns, or turns the instance into
  the lasting one. Crafting an item and raising a hero are casts of the same kind.
- One query covers what is now eight containers: "the enchantments on this city", "this wizard's global
  spells", "the upkeep this wizard pays", "what dispel can reach". Dispel, upkeep and the removal when
  a caster loses them are queries over spell instances.
- **Battlefield enchantments** stay in `Battle` (`fields`, the counter magic reserve, the wall of fire, the
  wards): a `Battle` is cloned and a `hecs::World` cannot be, and a side is no wizard entity.
- Not spell instances: corruption and enchanted roads (map layers: the original keeps them as flags of
  the square, they have no caster, no upkeep and are read for every step of a path), the random events
  (a table, 3.10), volcanoes (feature entities, 3.6), and the temporary effects the rules engine puts on a
  unit or city (`TempEffects`, a component: the rules, not only spells, cause them).

### 3.5 Hero

A hero is an individual, and an entity that outlives its body. There is **one hero of each of the 35
types in the whole game**, made when the game starts with the abilities and casting skill that
the original's `Init_Heroes` rolls for it (rolled once for the game, not for each wizard; `f4x-newgame`'s setup adds all 35, `World::add_hero` rolls one). No wizard owns a hero
until it is hired.

- `HeroState`: `Free` (no one's: it may be offered, summoned or hired; also a hero that was let go,
  with the experience it has), `Serving` (one wizard's: no other wizard can hire, be offered or
  summon it), `Dead` (no one's; any wizard may raise it with Resurrection), `Gone` (lost for good).
- The entity is `Serial`, `Hero`, `HeroState`, `Experience`. Serving, it also has `Owner` (the
  wizard's player) and the unit components (`Unit`, `Position`, `MovesLeft`, `Hurt`...), and is found
  by any unit query. When the body leaves, `remove_unit` takes the owner and the unit components off
  (the entity keeps its handle and serial) and sets the state by the way it left (`Fate`): `Dead`,
  `Free` or `Gone`. The spells on the body go with it. `hero::world::remove_unit` stays the one exit.
- **A hero is named by its type number** (`Hero.kind`, the index in `Rules::hero_templates`): it is
  unique in the game, so offers, events, `Target::Hero` and the save use that number and
  the log needs no serial for a hero. (This replaces the rule in 3.9 for heroes.) Resurrection
  names its hero when the cast is finished (`Target::Hero`); if the hero is not dead then, the cast
  finds nobody and fails like any summoning that finds nobody.
- Hiring a hero takes it off every wizard's offers. An offer that is answered after the hero was
  taken is refused.
- A wizard may have any number of heroes serving, all 35 in theory (the original stops at six). What limits the supply is the roster: every place that brings a hero in (offers, Summon Hero and Champion, Incarnation, a freed prisoner) checks that a free hero exists and falls back when none does (no offer, the cast is refused before it is paid, the prisoner is rerolled into the hoard).
- A wizard that is defeated lets its heroes go: they are `Free` again with their experience (their
  items go with the wizard).
- The hero's own spell list stays a list of spell ids on `Hero`: a hero's casts happen in a battle
  (`Battle`, 3.4), and nothing it knows lasts on the map, so there is no spell instance to make.
  The armory is a component of the player entity.

### 3.6 Terrain feature

The map keeps the per-tile layers: terrain, roads, rivers, lakes, corruption. Everything placed on it
that has identity and state is an entity.

- **Only active features are entities**: those something happens on when a unit enters the square
  (a fight, treasure, a claim). Kinds (`FeatureKind` in `crates/f4x-def/content/features.ron`): encounter sites,
  towers, nodes; and volcanoes, made and cooled by spells. **Minerals are passive and stay a map
  layer** (a feature id per square in `Grid`), like roads and corruption: they have no state and
  no entity. A spell that adds or removes one (Transmute, Change Terrain) edits the layer.
- `Node` (realm, power, aura squares, guardian, warped; its owner is the entity's `Owner`) and
  `Lair` (intact, gold, mana, loot values, prisoner, special; the guards are units, below) are components on the feature
  entity; a node and a tower have both. A cleared tower or node stays; a cleared encounter site is
  despawned. A tower is one entity at one `(x, y)`, found on both planes through the index (the
  two lairs of the old tower were always the same). A **volcano** is an entity with `Volcano`,
  `Position`, `Serial` and `Owner` and no `TerrainFeature`: it is no feature of the content and is
  found through the same index; the square under it is plain mountains. Its owner gets a point of
  power a turn, and only its owner.
- **Node base terrain.** A node square also has the node's base terrain (`sorcery_node`,
  `nature_node`, `chaos_node`: their own food, production and movement values), as in the original.
  The aura squares keep their terrain.
- **Lair guards are units** of the monsters' player (task 829), made with the site (`Placement::guards`,
  `World::spawn_guard`) and standing on its square (a tower's on its own plane) with the `unit::Hiding` marker:
  other players do not see them (`Economy::unit_visible_to`), they are no hostile stack (`hostile_at`), and the
  monsters' controller leaves them be. A stack that steps onto the square meets the site (`Entry::Site`); the
  assault fights all of them (those that do not fit in the battle wait as its reserve), and they keep their
  wounds, which heal as any unit's. `LairInfo::guards` is worked out from the hiding units on the square. The site is
  cleared when no monster is left on it. A save of before task 829 has them as counts and wounds, and the loader
  makes the units. The hoard holds item *values*; the items are made as entities when a winner claims the lair (`claim_lair`).

### 3.7 Item

An item instance is an entity (`item/entity.rs`). Its data is one component, `Item` (name,
kind, cost, icon, `ItemBonus`, power ids, charges, optional prefab id, and `made`, the parts of a default name), next to `Serial` and
`HeldBy`: `Hero(entity, slot)`, `Vault(player, slot)`, `Crafting(player)` or
`Offered(player)`. Moving an item changes `HeldBy`; an item with no holder is despawned.
The holders name their items too: a serving hero's body carries `ItemSlots`, the item entities in
its three slots, and a player `PlayerItems` (the vault by slot, the offers oldest
first, the item being crafted), so what a hero or a wizard holds is read off the holder and not
found by a scan of the items. Both are derived, not saved: the item moves (`spawn_item_with`,
`hold_item`, `despawn_item`, and `item::entity::forget` before a despawn outside `World`) keep
them equal to `HeldBy`, and `check::world_problems` compares the two (`item-slot`, `item-list`).
The prefabs already made stay a registry on `World` (`prefab_taken`).

- **The vault has no limit** (the original's four slots are the size of the item screen, which shows
  four at a time and scrolls by page). `World::give_item` and `place_item` fill the first free slot;
  `Placed::Lost` remains for a player that does not exist. There is no award list (the original's
  waiting list for a full vault); an older save's award items load into the first free vault slots.
- **Reads** go through `ItemView` (`World::items()`): `item`, `held_by`, `held`, `carried` (a hero's
  items with their slots), `hero_items`, `armory` (the vault as one value for
  `plan_move`), `crafting`. `Armory` and `HeroItems` are such values, not components.
- **Loot** is not a holder: `claim_lair` makes the items from the hoard's values and hands them to
  the winner at once (`give_item`); `Event::SiteCleared` carries copies for the message box.
- **An offer** keeps the item's description (`Offer::Item { item, price }`, what the client shows)
  and the item itself is an entity held as `Offered(player)`, found by its description; buying it
  moves it to the vault, turning it down or letting it lapse despawns it.
- **A hero's items** pass to the heir by changing `HeldBy` when it is slain, and are despawned with a
  hero that is gone or whose winner is the monsters (`remove_unit_to`; a neutral race player takes the items into its vault).
- **The save** lists the item entities (`Snapshot.items`, in `Serial` order, a hero named by its
  creation number).

### 3.8 Lifecycles: who is created and removed when

| Event | What is spawned | What is despawned | What stays |
|---|---|---|---|
| Game setup | players and wizards (together), the player of every race, the monsters' neutral player, features, neutral cities | | |
| Unit created | the unit entity | | |
| Unit dies or is disbanded | | the unit; spell instances targeting it | a hero's entity (state `Dead`); its items pass to the heir or winner by changing `HeldBy`, or are despawned when lost |
| City founded | the city | | |
| City conquered | | | the city, with its new `Owner`; its enchantments as today (`conquest.rs` decides) |
| City destroyed | | the city; spell instances targeting it | |
| Neutral city taken or destroyed | | the city, if destroyed | its race's neutral player, dormant once it has no city and no unit |
| Wizard banished | the Spell of Return, as a cast in progress | the fortress and summoning circle (components of the wizard) | player, wizard, `Banishment`, the wizard's other spell instances |
| Wizard defeated | | all the spell instances the wizard cast (global, on cities, on units, the cast in progress), as `aftermath` does; the wizard's units; its nodes are freed (`Owner` removed) | player, wizard and `Defeat`; its cities become neutral cities of their race's player |
| Spell cast (lasting) | a spell instance | | |
| Spell expires, is dispelled or cancelled | | the spell instance | |
| Feature cleared (encounter site) | | the feature | |
| Raise Volcano / cooled | a volcano feature / | / the volcano feature | |
| Item made, bought, crafted, won | the item | | |
| Item scrapped or lost | | the item | |
| Battle starts / ends | | | the battle's own state |

No player and no wizard is despawned during a game: the score, the history and the diplomacy
log refer to them, and a race that returns finds what it had.

### 3.9 Saving and replaying

- A saved game is a `SaveFile` (`f4x-master`, `game/save.rs`): the versions, the game's own state (`game`:
  round, phase, game over), the world (`world`, a `Snapshot`, which also loads on its own) and the
  computer players' `plans` (`docs/turn-structure.md` 10.8).
- The world's part (`world/save.rs`, `SAVE_VERSION = 7`) writes each entity kind as its own list: `players`,
  `wizards` (one for each player that is no neutral player, naming its player by id), `heroes`,
  `units` (a unit with the creation number of a hero is that hero's body), `cities`, `features`,
  `items` and `spells` (every spell instance: the lasting ones and the cast in progress, with its
  caster's player id, its target and the mana still owed). The lists but `players` and `wizards` are in `Serial` order; a
  link is written as the linked entity's creation number (a hero's item holder, a spell's target)
  and `PlayerId`s are written as values. Everything that has a number in the content is written by that number (version 4): spells (the enchantments of units, cities and wizards, a hero's spells, an item's charges), item powers, prefab items, abilities, units, realms, races, buildings and retorts. The content files refer to each other by number only (`UnitDef.race`, `BuildingDef.races` and `requires`, `RaceDef.units`, the realm of a spell, an item power or a wizard's books, the spells, abilities and units of an effect rule, a hero template, the spell library of `rules_settings.ron`): the loader reads numbers and resolves no name, and a number that is no definition of its kind is a validation error. The `id` of an entry is a readable alias for the author and for the console; nothing in the game looks a definition up by it (`Registry` finds a definition by `id_numbered(n)` or `by_num(n)`; the console and the client's own tables match an alias with a small helper over `Registry::iter`). Code that has to name one definition writes its number with the alias beside it (`UnitId::new(169) /* demon */`, `spells.id_numbered(54) /* spell_lock */`, `Ability::new(24) /* flying */`) and `scripts/check_id_aliases.py` checks the alias; a rule that applies to many definitions is a tag on them in the data (`hireable` on a unit, the `gate` hook (argument `earth` or `astral`) and the `heroism` hook on their spells, `realm` and `holy` on a feature), not a constant in the code. Display names live only in the client (`crates/f4x-lang/content/text/<lang>/name/`, by number). The enchantments are `SpellId`s (`BattleUnit.enchantments`, the city and unit spell components, `has_global(player, SpellId)`); the Warp Creature variants are a `WarpKind` on the battle unit. The numbers of `abilities.ron` and the other tables are frozen (a saved game and the name tables depend on them; a new entry takes the next free number). A replay writes a spell as its number too.
  The map layers (terrain, minerals, roads, rivers, lakes, corruption) and the fog are written as grids; nodes, lairs, towers and volcanoes are feature entities.
  The round's tally (`tally`, `world/tally.rs`: what every city made and every player's strength at the start of
  the round) is written too, so a game loaded within a round reads the same figures; a save without it has it
  worked out at the load.
- **Checks on load** (task 767, `Snapshot::restore_with`). The save's settings must be in range
  (`GameSettings::validate`; a value out of range is refused, not clamped). The save carries `content`, the
  fingerprint of the content files it was made with (`Content::fingerprint`, SHA-256 over the `.ron` files
  of the layers); a different fingerprint is refused (`ContentCheck::Strict`) unless the caller passes
  `ContentCheck::Ignore`, and a save with no `content` (older saves) is not checked. `degraded` lists the
  `(file, row)` pairs the game was played without; a load returns notes for the player: the
  rows the content leaves out now, and rows the game was played without that are back. Both fields are
  optional in the text, so no version bump was needed. Every problem of a load is reported together
  (`LoadError::Content`).
- A battle in progress is the world's `battle` field (`battle/save.rs`).
- **Versions.** The first line of a save is `// f4x save, version 7, game 0.1.0, checksum <hex>`. The
  loader reads the `version` and `game_version` fields before the rest and refuses a file of
  another layout, or a game version outside `OLDEST_COMPATIBLE_VERSION..=GAME_VERSION` (`save.rs`), with a plain message that names the versions. Saves of
  version 4 (game versions 0.0.2 to 0.0.7) are converted when they are read (`f4x-master`,
  `convert.rs`, to be retired by task 823); those of version 5 and before wrote realms by number, and
  are read so (`REALMS_BY_NUMBER_UP_TO`); those of version 6 and before wrote moves as half-moves,
  read so (`MOVES_IN_HALVES_UP_TO`). Moves are saved in squares (`0.5` for a half), and a copy of a
  prefab item as a reference (its number and the charges left), filled in from the content on load. A replay is checked the same way, through the save it
  starts from; older replays are refused.
- **Checksum.** The checksum is a hash (FNV-1a, 64 bits) of the text after the first line. A save
  whose text no longer matches it, or that has none, still loads; `Snapshot::integrity(text)` says
  so and `load_game` returns it, and the client and the console warn (`log.save_edited`). It
  catches an edit, it does not stop one.
- A command that names an entity of a new kind (a hero, an item, a feature) names it by serial in the
  log, as units and cities are named today (a hero by its type number, 3.5).

### 3.10 What stays outside the world

The map layers and the fog (dense grids), the content registries, `Diplomacy` (pairs of players, keyed
by `PlayerId`), the world events table, and the battle in progress (a
`Battle` with its own world for its spell instances). Battle units are not entities in `World::ecs`.
The round counter, the place in the round, the end of the game, the open reactions, the random
numbers, the undo history and the replay log are not the world's: they belong to the game (`f4x-master`).

### 3.11 How the code reads and writes the new entities

The pattern is the one of section 2: a **read handle** over the parts it needs
(`UnitView<'a>`, `Economy<'a>`, and for the new kinds `PlayerView`-style handles from
`World::player(id)`, `World::wizard(id)`), and functions over `&mut hecs::World` for changes. Domain state
is private to its module; a domain returns outcomes for what it cannot change itself. Queries over a `hecs` world have no fixed order: wherever the order is visible (events, the AI's
choices), sort by `Serial`.

### 3.12 The army ledger

Every player entity (the wizards, the race players, the monsters' player) has an `ArmyLedger`
(`unit/ledger.rs`): the player's units by creation number, oldest first. `player_units` and
`player_unit_count` read it, so asking for a player's units costs that player's units, not a search
of everyone's.

- It **points at the unit entities and copies nothing** of theirs: what a unit is and where it
  stands are read from the unit.
- It holds the units' **standing orders** (`unit::Order`, by creation number: go to, road work),
  and with each the enemies its unit knew of when it was given. Nothing else does: an order is not a component of the unit. It is read with
  `World::unit_order`, `unit_has_order` and `unit_destination`, written by `ledger::give_order`,
  `advance_order` and `end_order`, and ends with the unit's place in the ledger (it leaves or changes
  sides). The save keeps each unit's order (and what it has seen) with the unit's record, and the
  loader gives it to the ledger; the road work of an older save is read as an order, and the orders
  that are tasks now are dropped. The core carries
  the orders out (`game-flow.md` 3.2).
- It holds the **unit tasks** the player has set (`unit::task::Tasks`: each unit's role, the target
  of its own job, the turns its role and plan began, the ship that carries it, the musters, and the
  square each gathering force rallies on and attacks from). Players, computer and human (the client's Order menu), change
  them with `Command::Task`, one change (`task::Change`) a command, dated with the round the world is given; a
  change orders no unit about, nothing in the rules acts on the tasks by itself, and core runs none
  of its after-command checks for it (`World::execute`). `World::player_tasks` and
  `PlayerView::tasks` read them, by reference (`ledger::TasksRef`). They speak of living units only:
  a change says nothing of another unit, and a unit's task ends with its place in the ledger. Plans
  that are no unit's own job (a campaign's target, a landing, a plane crossing's square) are not
  here: they stay with the computer player. Saved with each player (`PlayerSave::tasks`, left out
  when empty).
- The **movement helper** (`unit/task_walk.rs`, `unit/travel.rs`) carries out the movement of those
  tasks when it is called: `Command::WalkTasks` walks units to where their tasks send them,
  `Command::CheckTasks` gives back the tasks that have no target any more and sends on the units that
  lost their walk (`ai-unit-registry.md`, "Orders"). Both move units like any walk. `CheckTasks`
  also carries out the ship voyages recorded in the tasks (`unit/voyage_walk.rs`, reading them with
  `unit/voyage.rs`) and keeps the ship bridges (`unit/bridge_walk.rs`).
- A serving hero is in it, like any unit. A hero that is not serving is not: **heroes stay in the hero
  list** (the hero entities, `all_heroes`, 3.5) whatever happens to them. A hero that leaves has the
  parts of its body taken off its entry (`unit::strip_body`, which lists every component a unit can
  carry; a new one is added there, and a debug build stops on a hero that keeps one).
- Only three operations change who is in it: a unit joins (`enlist`: `unit::spawn`, a hero entering service, the
  save loader), changes sides (`transfer`: `World::set_owner`) and leaves (`strike`:
  `despawn_with_spells`, a hero's `release_body`). `Owner` is never written onto a unit in any other
  way.
- It also keeps a **record of every unit that left** (`departed_units`): its creation number, how it
  left (`Departure`: slain, destroyed for good, let go, used up, changed sides), the square it stood
  on, and either its type and experience or, for a hero, a link to its entry in the hero list, which
  says what the hero is and has become since. The records are kept for the whole game and nothing in
  the rules acts on them. A drained unit that rises for the winner is slain to the one who lost it.
  The monsters keep none. Every removal says why: `remove_unit` (from the hero's `Fate`),
  `change_sides` and the two places a unit is used up (founding a city, melding with a node).
- The list of units is not saved: loading builds it again (and the orders with it, from the units'
  records). The records are saved with each player
  (`PlayerSave::departed`, left out when empty). In test builds every change of the world ends with a
  check of the ledgers against the units (`check::army_problems`, also part of `world_problems`).


### 3.13 Who stands where

`World::occupancy` (`unit/occupancy.rs`, task 901) holds, for each square, the units on it oldest first (the serial is kept in the bucket, so `units_at` needs no sort), so
that `units_at` reads one square instead of every unit. Only units are in it (an entity that is
given a square and is no unit is left out), and an answer is read from it without a look at the
ECS: the index is exact within a round and built afresh from the units at the start of
`World::end_round`, so a missed update can live for one round at most. What keeps it exact: every way
a unit gets a square or loses it goes through `World::put` (a `Position` or a `Unit`), `World::strip`
(the same), `World::put_bundle`, `World::spawn_unit`, `World::despawn_with_spells` or `release_body`,
which tell the index; the loader builds it afresh once the units are in. `UnitView` and `Economy` use
it when made by `World::units()` and `World::economy()`; a view over a bare `hecs::World` (a battle,
a free function) looks at every unit as before.
- It is not saved. `world_problems` compares the whole index with one built afresh from the units
  (`unit-index`: a unit missing, one left behind, a square's order); the tests run it turn after turn.
  With `F4X_CHECK_SQUARES=1` every `units_at` answer is also compared with a scan of all units (slow,
  for soaks; in test builds it took two thirds of a long AI test game).
- **Cities** (`city/index.rs`, task 966): `World::city_index` holds the city on each square, for `Economy::city_at`.
  A city never moves: it enters in `found_city` and the loader, leaves in `despawn_with_spells`, and the index is built
  afresh at each round end; checked like the unit index (`city-index` in `world_problems`: the city on each square, the list,
  where each city is in the list).

### 3.14 What a computer wizard's turn keeps of the cities

Task 902. Two kinds of derived values, neither saved:
- **The road networks** (`Grid::road_net`, `map/mod.rs`): each road square carries the number of its
  network (eight neighbours, x wrapping), worked out when first asked and dropped by `Grid::set_road`,
  the only change of a road. Two cities trade by road when their squares are on one network; new and
  razed cities need nothing, as the table is of roads. The original keeps the same per city (ReMoM
  `Reset_City_Road_Connection_Bitfields`), within one plane.
- **The cities as they are between two changes** (`unit/kept.rs`, armed by `World::keep_for_turn`): the
  figures of each city asked for (`World::kept_city_economy`: `PlayerView::city_economy`, `city_report`,
  `farming_headroom`, the budget and the magic income),
  and the list of cities with square and owner (`Economy::city_rows`: road trade, city areas, city
  counts, `can_found_city`). They are dropped when a change of the world begins (`kept::pause`, walks
  included), so no command needs naming; `Command::Task` writes unit tasks only and skips the pause.
  Test and dev builds, and release builds with `F4X_CHECK_CITIES=1`, compare every hit with a value
  made afresh.
