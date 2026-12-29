# Game flow, map and world rules

The command layer, the turn, movement, economy, saves, the map, lairs, events, the end of the game and what a
player knows. State layout: `ecs-structure.md`. Round and player-turn lifecycle: `turn-structure.md`.

## 1. The loop

```
client / AI / console --queries--> &Game --> &World          (read only)
                      --Command--> Game::apply --> World::apply(command, rng)
                      <--Vec<Event>--
time                  --step-----> World::start_player_turn and others
```

- Everything a player does is a `Command` to `Game::apply`. It refuses commands that are not the sender's
  (`NotYourCommand`), setup-only, out of turn and not a reaction (`NotYourTurn`), or after the end.
  `World::apply` checks no ownership (setup and tests).
- A refusal is `Event::Rejected(reason)`, typed, with a text key; it changes nothing. No panics.
- Queries may be costly: the client caches and refreshes on change.
- **Determinism:** same save, commands and steps give the same result. All randomness is the game's `GameRng`;
  entities are visited in creation order (`Serial`).

## 2. Commands

`world/command.rs`: units and movement, battles, cities, treasury and shortages, magic, items and offers,
diplomacy and resign, setup only (`CreateUnit`, `FoundCity`, `PlaceFortress`), and `Anyway` (a confirmed
pointless command). Events report what happened; not every change has one.

## 3. Movement

### 3.1 Rules

- Moves are `HalfInt`. A step is allowed with any moves left. Step cost:

| Mover | Cost |
|---|---|
| Non-corporeal (ships so made also cross land) | 0.5 |
| Flying, wind-walked, water walkers on water | 1 |
| Sailing | 1 on ocean or own city, else no |
| Swimming | 1 on ocean, else walking |
| Land unit onto water | 0 carried by a ship of the stack, 1 to board an own ship, else no |
| Walking | terrain `move_cost` (min 1) |
| Road to road | 0.5 (0 on enchanted roads; all Myrror roads are) |
| River to river with `river_roads`; Pathfinding | at most 0.5 |
| Forester on forest, Mountaineer on hills/mountains | at most 1 |
| Diagonal with `diagonal_extra_cost` (off) | x1.5, rounded up to half |

- A stack has at most `max_tile` (9) units, twice that on a tower; all pay their own cost or the move fails.
- **Hostile square:** nothing moves, `AttackRequested`; the sender sends `BeginBattle` or `AutoResolve`. An
  undefended enemy city is walked into (monsters wreck it). Attacking a treaty partner is refused.
- **Guarded site:** `SiteEncounter`; `EnterSite` assaults it.
- **Planes:** shift on a tower, with planar travel for all, or at an Astral Gate. A stack in a tower is on both
  planes (room counted over both) unless a Planar Seal holds.
- **Exploration** follows each move: sight 1.5 (the 9 squares), 2.5 for flyers, wind walkers and cities.

### 3.2 Routes, orders and tasks

- `find_path` is A* (wrapping), costing the slowest unit; hostile squares avoided unless the target.
- **Standing orders** (`GoTo`, `BuildRoad`, in the army ledger) move as given and again at the **end** of the
  owner's turn. They never start a fight except as first given; they end when a step fails for another reason
  than moves. Road work ends when a new enemy comes into sight. Moving by hand, patrol, purifying and leaving
  the game end them.
- **Unit tasks** (`unit/task.rs`) say what a unit is for, for human and AI; the helper in core walks them
  (`ai-design.md` section 13.3). The human's Order menu offers Go to, Scout, Meld, Settle, Build road, Escort,
  Reinforce, Bridge, Patrol and Cancel. The client runs the checks at the start of the human's turn; walkers
  with a sea in the way are offered a ship. A waiting unit is not asked for orders. One order is one undo step.
- **Standby:** `Done` skips a unit until the next turn; `Patrol` until it moves or sees a new enemy.

## 4. The turn

A round has one turn per player: the wizards (human first), each race player, then the monsters. The master
runs the steps and asks each controller to act between them.

| Step | World does |
|---|---|
| Round start | counter up, wars age, events and threats |
| Turn start | reopen sales, stasis; (not first round) research, Gaia's Blessing and Chaos Rift, outposts, growth, pestilence, experience and healing; refill moves; offers, purify, ships, road work |
| Turn end | unanswered proposals lapse; standing orders; raze windows close; farmers feed cities; treasury; magic (mana, research, upkeep, casting); production |
| Round end | global enchantments and world effects, volcanoes and corruption, history, diplomacy |

Income and production are at the turn **end** so a new defender helps against the rivals' turns; growth is at
the next start. Monsters only heal and gain experience; Time Stop freezes everyone else.

## 5. Treasury

`World::budget` previews the turn end.

- **Income:** city gold (taxes, trade, mines, buildings) minus building upkeep, +10 per noble hero, spare food
  sold two for one.
- **Food:** units eat their definition's food (halves added, total rounded up). Short, units are let go: most
  food first, then cheapest, newest; heroes and loaded ships last.
- **Gold:** unit upkeep less fame; gold never goes below zero; units are let go the same way. A wizard may
  choose first (`ReleaseTroops`). Lost: `UnitLost`, `UnitsDisbanded`; a hero returns with items to the armory;
  a loaded ship at sea turns neutral and lands.
- A change in citizens readjusts farmers at once: at most the citizens, at least enough to feed them.

**Healing** (turn start, not Death creatures): full with regeneration or under Stream of Life, else 1/20 of hit
points in the field, 1/10 in own city, 1/6 with an animist's guild; +1/5 with a healer in the stack; at least 1.

## 6. Production

- Items: building, unit, Trade Goods (production to gold, 2:1) or Housing. A new city starts on Housing, a
  captured one on Trade Goods; an impossible item falls back to Trade Goods.
- **A finished item ends the production** unless queued; nothing repeats itself. Housing and Trade Goods never
  finish (Housing ends at maximum size). The human's city screen opens for finished cities.
- **Build queue:** each entry buildable after those before it; units may repeat; Trade Goods and Housing last.
  Impossible entries drop; a captured city loses its queue.
- **Can build:** not built yet, race in the building's `races`, requirements built; units in the race's list
  with their buildings; ships and coastal buildings need a coastal city; terrain buildings need that land at
  the start. Settlers need 2 citizens.
- **Cost:** unit cost cut by mines (at most half). **Buying:** 4x the rest if nothing done, 3x under half done,
  else 2x. **Selling:** a third (walls a sixth), one a turn, not if required. Accumulated production belongs to
  the city; surplus over an item is kept only with `keep_surplus_production`. Replaced buildings keep effects,
  cost no upkeep.

### 6.1 Auto-builder

A per-city `BuildPlan` for the human (the AI does not use it; `city/autobuild.rs`): mix (buildings, units, both
with equal production), primary and secondary focus (Magic, Population, Production, Defense, Offense,
Exploration, Gold, or Balanced; numbers in `rules.ron` `autobuild`), settlers from a population, event prompt (stored, not
acting yet). The Grand Vizier is the default plan (buildings, balanced) for cities without one. It chooses when
the queue is empty, in this order: minimum garrison (by size, more near rivals or with Defense), an unrest
building, a gold building when net gold is low, settlers (near the land limit with open sites nearby), the
mix side that is behind. Buildings score focus affinity (`focus` in `buildings.ron`) plus half of what they open,
divided by the root of cost; units by offense, defence and exploration profile over the root of cost, picked by
weighted roll. When nothing is left: gold building, Housing, Trade Goods. Housing and Trade Goods are
reconsidered every turn.

## 7. Saving

`Game::save_file` holds the game's state (seed and draws, round, order, place in the round, open reactions,
end), the world `Snapshot` (settings, map, exploration, players, wizards, heroes, units, cities, features,
items, spells, diplomacy, events, threats, battle) and the AIs' plans. Not content, events or undo.

- Content is referenced **by number**; an unknown number or a changed content fingerprint is refused (the user
  may load anyway). A load checks ranges, positions, unique serials and owners, and leaves the running game on
  error.
- RON text, written to `.tmp` and renamed. Saves in `saves/`, preferences in `settings/`.
- `SAVE_VERSION` is bumped for incompatible layout changes; a save of another layout is refused, not converted.
  A save records the game version (`Cargo.toml`) and loads if at least `OLDEST_COMPATIBLE_VERSION`.
- Keys: F10 quick save, Ctrl-L load; autosave each round and on leaving. `--save` and `--load` on the command
  line. Replays are a save plus every command and step.

## 8. Adding to the flow

A player action is a `Command` handled in `World::apply`, with a `&self` check, events, `command_actor` and a
test. Turn work is a world method called from the turn operations in order, deterministic. New refusals extend
the error enums.

## 9. City borders

The map outlines each city's worked land in its owner's colour (dashed, one pixel); squares two owners share are
split half way. Switch: Settings, City Borders.

## 10. The map

- **Two planes** (Arcanus, Myrror) of equal size (default 60x40, 8 to 1024). `x` wraps, `y` does not.
- **Layers:** base terrain, mineral (one per square, no entity), road, enchanted road, river, lake, corruption
  (grid); towers, nodes, lairs and volcanoes (feature entities); cities and units (entities); exploration (per
  player and plane); visibility is computed.
- **Terrain** classes: ocean, grassland, forest, hills, mountains, swamp, desert, tundra, and three node bases
  (nature counts as forest, chaos as mountain). Definitions in `terrain.ron` (move, food in halves, production
  %, founding, planes). Coasts and shores are derived for drawing.
- **Features** (`features.ron`): minerals give city bonuses (gold, mana, food, unit cost cut, outpost growth),
  doubled for miners, halved when shared; encounter sites, towers (link planes) and nodes block founding.
- **Rivers** and coasts raise city trade (river 20%, mouth 30%, shore 10%). Roads move at 0.5 and link cities
  for a trade bonus (capped at 3 gold per citizen).
- **Cities** need founding terrain, no blocking feature, and 4 squares from other cities. A city works the 5x5
  without corners (21 squares); shared squares count half. Coastal means an ocean neighbour.

## 11. Map generation

`mapgen::generate(seed, params, content)` is deterministic (integer noise, no floats); our own design.
Parameters: size, `land_percent` (30), towers (6), mineral share (6% / 10%), nodes (16 / 14), strong and weak
sites (25 / 32). Elevation picks land; then tundra at poles, mountains top 6%, hills top 20%, desert, swamp,
forest by moisture, else grassland. Then towers (10 apart, both planes), nodes (4 from towers and nodes, type
by terrain), encounter sites (2 apart, 57 in all, 25 strong), minerals by terrain weight (or in blocks with
`ore_blocks`). `f4x-tools mapgen SEED` previews.

## 12. Lairs

`feature/lair.rs`, numbers in `lairs.ron` (a mod may change them).

- Every tower, node and site has guards (monster player's units, **hiding**) and a hoard. `EnterSite` fights
  them; the rest of nine wait in reserve. Winning with no monster left takes the hoard and removes encounter
  sites. The dead stay dead; wounds heal.
- Guards and hoards follow `Create_Lair`: budget by kind and plane, up to 9 guards of two kinds; hoard gold,
  mana, items, a prisoner hero, spells (by realm books, or arcane), books or retorts. A winner takes what it can
  use and the rest is rerolled.
- **Knowledge:** a player knows the guards after fighting for the site or while Nature Awareness or Nature's Eye
  shows them. Else it sees the site's **apparent strength** (worth x a random percentage, kept on the lair),
  which the AI uses; the client does not show it yet.
- Hiding guards cannot be targeted by unit spells until shown.
- Settings: `lairs_enabled`, `heroes_enabled`; patch 1.50 options `stronger_lairs` (bigger budgets, level
  scaling) and `treasure_patch_150` (hoard from the full guard cost).

### 12.1 Raiders and monsters

Two clocks grow each turn (`raiders_enabled`, `monsters_enabled`).

- **Raiders:** a neutral city with a wizard on its landmass raises unpaid troops; its race player turns
  aggressive for good and may take cities. With `sea_raids`, a quarter of raids are a ship with fighters and a
  settler landing on a coast.
- **Monsters:** a lair with guards of a realm other than Life sends a stack bought from a growing budget. They
  attack cities, take empty stands (becoming guards again) and raid. A city they win loses people and buildings
  or is razed to ruins (half the time, never a fortress). Monsters never hold a city.
- **Harsher:** the settings `revolting_raiders` and `monsters_gone_wild` (`community-patch.md`, numbers in `threat` of `rules.ron`).

## 13. Random events

Setting `random_events`; table `events.table` in `rules.ron` (weight, `from_turn`); a mod replaces it. State is
a table in `World` (`world_event/`); events have no timers.

- **Chance:** pressure / 512, growing each quiet turn, none in the first five turns, weighted by difficulty.
  Up to five draws with vetoes (one world event at a time, no city or gold to hit, ...). Victim by power: bad
  events hit the strong, good ones the weak.
- **One-off:** Great Meteor, Gift (item), Disjunction, Diplomatic Marriage (a neutral city joins), Earthquake,
  Piracy (30 to 50% gold), Rebellion, Donation (105 to 600 gold), Depletion, New Minerals.
- **Lasting:** Plague and Population Boom (city, 5% a turn to end after 3); Good and Bad Moon (religious mana
  doubled or halved by life and death books), Conjunctions (one node kind double, others half), Mana Short (no
  power). World events end with growing chance. No Turns-left countdown.
- **Of the Windows versions**: Monster Invasion (one creature in stacks near the wizards' cities, dearer by turn) and Raising
  Island (a volcano in mountains out of the open sea, with guarded ruins); `events.invasion` and `events.island`.

## 14. Game end

- **Conquest** (one wizard left), **human defeated**, or **Spell of Mastery** completed. When no wizard is left,
  every wizard has lost. Race players cannot win but play to.
- A fortress loss only banishes while cities remain (`magic.md` section 12). The order of simultaneous
  conditions: human fallen, Mastery, last wizard. `Event::GameOver`; afterwards commands are refused, saving
  still works.
- **Score:** spells known 1, citizens / 2, 50 per wizard defeated, 2 per fame, `2000 - 2 x turn` while the
  fortress stands and no rival cast Mastery, 250 for Mastery; scaled by `scoring.score_percent`.
  With `score.flat` in the rules (both mods for Windows) none of that counts: a base times the world's size, the level and the
  options, and who loses keeps a percent that grows with the turns.
- The client plays the original's scenes (`end_scene.rs`), then the score screen (new game, look at map, quit).

## 15. What a player knows

A player, human or AI, knows of the others only what the client's screens show, through the same `PlayerView`
methods (`player/view/knowledge.rs`); the AI never reads past them.

- Known players are itself and those met. Visible: diplomacy status and treaties, the Astrologer's scores and
  strength tally, History, the Mirror (books, retorts, fame, personality, treasury, heroes), global spells,
  cities found, units in sight, trade goods and worth, world maps' size.
- Not visible: research, spells beyond tradable ones, unfound cities, units out of sight, unexplored map, plans.
- A trade partner sees unit kinds and levels, not where they are.
- A screen that shows something new adds it to these methods.
