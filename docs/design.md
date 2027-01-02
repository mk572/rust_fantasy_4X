# High-level design: a Master of Magic-style 4X in Rust

A gameplay-faithful reimagining, not a port of the original's code, data or art.

Topic docs: [`game-flow.md`](game-flow.md), [`turn-structure.md`](turn-structure.md),
[`ecs-structure.md`](ecs-structure.md), [`combat.md`](combat.md), [`magic.md`](magic.md),
[`diplomacy.md`](diplomacy.md), [`ai-design.md`](ai-design.md), [`game-settings.md`](game-settings.md),
[`divergences.md`](divergences.md), [`modding.md`](modding.md), [`sound.md`](sound.md),
[`screen_list.md`](screen_list.md).

## 1. Goals and constraints

- MoM's gameplay: two planes (Arcanus, Myrror), wizards and spells, cities and units, heroes, tactical
  battles, five realms of magic.
- Priorities, in order: (1) playability, (2) internal consistency, (3) balance, (4) what the original's help
  and documentation promise, (5) what its code does. A quirk of the original is copied only if it serves the
  first three; departures are recorded in `divergences.md`. When unsure, follow the original.
- Nothing protected by IP is committed (art, music, sound, help text, code). Those live only in gitignored
  local folders. Game rules (names, costs, stats, effects) are committed. The repository is CC0.
- Mac and Linux; low-res pixel art at integer scales.
- Deterministic: the same seed and command log give the same game.

## 2. Workspace layout

```
crates/f4x-def/      content definitions, loaders, validation; content/ is the shipped rules (RON)
crates/f4x-battle/   the tactical battle
crates/f4x-core/     the world: what is in it and what can be done; no I/O but saves, no rendering
crates/f4x-newgame/  once per game: map, sites, neutral cities, wizards
crates/f4x-lang/     the game's words
crates/f4x-ai/       AI players: see a player's view, answer with Commands; content/ is their own settings
crates/f4x-master/   the game: owns the world, advances time, saves, undo, replays; the text console
crates/f4x-client/   rendering, input, UI (macroquad)
crates/f4x-setup/    extracts the player's copy of the original into the data folder
crates/f4x-tools/    validator, map preview, soak runner
crates/f4x-ai-ref/   frozen AI copy for AI battles, outside the workspace
scripts/             helper scripts (scripts.md)
tools/f4x-learn/     battle AI training, a workspace of its own
```

Local only (gitignored): `assets-local/`, `content-local/`, `reference/`. The ReMoM clone is `~/projects/ReMoM`.

Dependencies point one way: `client -> master -> core -> battle -> def`; `newgame` uses only core's public
API, and `master` uses it for the console's `new`. Core never depends on anything above it, tests included: a
test needing turns, replays or undo lives in `f4x-master`.

`f4x-core`'s `World` applies one operation at a time (a command, a turn start, a round end). It holds
the number of the round and knows no turn order or game end. `f4x-master`'s `Game` moves the round on and owns those, plus open reactions, random numbers, saves,
undo and replays.

A rule of a fight alone belongs to `f4x-battle` (or `f4x-def`). `f4x-core/src/battle` only reads and writes
the overland world: it gathers the facts a battle starts from and writes back its outcome.

## 3. ECS and code structure

`hecs` inside core: only state with identity and varied attributes is an entity; the rest is plain data.

**Domain logic takes the pieces it needs, not `&mut World`.** Write rules as functions over
`(&mut hecs::World, &Content, &mut GameRng)` or a domain struct with a small context. `World` owns state,
routes commands, borrows the pieces and applies results. A domain's state is private to its module; needed
facts from elsewhere come through small read-only traits.

## 4. Entities and map

Players, wizards, units, heroes, cities, spell instances, terrain features (sites, towers, nodes,
volcanoes) and items are entities; definitions are typed registries, not entities; a battle keeps its own
small world. Derived values (unit stats, city yields, rebels, growth) are computed, never stored. See
`ecs-structure.md`; the map is in `game-flow.md` section 10.

## 5. Data-driven content

- Races, units, buildings, spells, abilities, items, terrain and features are RON, validated at load
  (`f4x-tools validate <dir>`); every reference resolves.
- Abilities and spell effects are composed from effect primitives and conditions; stats are a closed enum. A
  rule the engine cannot express uses a hook (`hook.rs`).
- `crates/f4x-def/content/` is committed; `content-local/` (help text, preset wizards from the author's copy)
  is read first by the client, never by tests.
- Mods are folders of RON and assets layered over the game (`modding.md`).

## 6. Game flow

Every action is a `Command` sent to `Game::apply(player, command)`, validated and answered with `Event`s
(refusals are events, not panics). Queries take `&self`. Time passes in rounds of player turns. Details:
`game-flow.md`, `turn-structure.md`.

## 7. Tactical battle

A `Battle` is separate state seeded from the world, using the same stats and abilities; auto-resolve runs
the same rules through the battle AI. Rules, damage types and defences: `combat.md`.

## 8. AI

Strategic, operational and tactical layers, using read-only views and sending commands. Difficulty is one
setting that fills in the original's bonuses for computer wizards and sets how hard the AI plays
(`game-settings.md`).

- **No AI decisions in the game rules.** The core validates and applies; whatever an AI would decide lives in
  `f4x-ai` and arrives as ordinary commands. Race players (the independent cities of one race) and the
  monsters are players with their own `Ai` and seat.
- **No information advantage and no special rules for neutrals.** The AI sees what a human would and obeys
  the same commands; neutral cities and units use the ordinary rules. Difficulty bonuses are the only extras,
  and are settings. Exceptions: the AI judges an unseen lair by its stored apparent strength (temporary, task
  851); diplomacy weighs a player by its whole strength, computed once a round for every player, which the
  human also sees on the Astrologer.
- **The AI is a client.** It has only its `PlayerView` and a `Seat` that sends commands, never `World` or
  `Game`; what it knows of others is what the client's screens show (`game-flow.md` section 15).
- **Race players play to win** like wizards, apart from magic. War, threats and expansion count every
  diplomatic player; only what needs a wizard (spells, books, fortresses) asks for wizards.
- **Human and AI follow the same rules.** An exception needs an unavoidable limitation (the human's UI waits
  for an answer) or a difficulty setting. Where the original gives one side something, give it to both; where
  its AI bypasses a rule, do not copy that.

## 9. Client and art

- macroquad; fixed logical layouts at integer scales. The client reads state and events and sends commands.
- `--shot FILE [--city] [--select] [--turns N]` renders a frame to a PNG.
- Original art is extracted from the author's own copy into `assets-local/`; without it the game falls back to
  flat colours and CI passes. A public release needs only original or freely licensed art.

## 10. Cross-cutting

- **Determinism:** seeded RNG held by `Game` and passed to whatever draws; iteration sorted by creation
  number (`Serial`), never `hecs` id; no floats in rules.
- **Saves:** RON snapshots with content referenced by number, versioned and checked on load; autosave each
  round. **Replays:** command logs naming creation numbers.
- **Testing:** `rust_coding_rules.md`, `testing.md`. `cargo fmt` and `clippy` clean.

## 11. Decisions

- Five realms plus arcane, spell books from picks, per-realm research, heroes and items.
- Modifiers are `Add`, `Percent`, `Min`, `Max`, `Set`, applied in a fixed order.
- Amounts counted in halves are `HalfInt` (food, production, gold, mana, moves, sight); a bare `i32` is whole
  units. A city's land food is a `QuarterInt`, rounded at the end. Population is citizens plus tens.
- Sources that disagree: a bug ReMoM marks in the original is fixed; where the help disagrees with the code,
  the priorities decide and our help says what the game does. The importer fails loudly on mismatches.
- Cities are at least four squares apart and work 21 tiles, shared tiles halved.
- Spare food sells two for one; units that cannot be fed or paid are disbanded; army food is totalled then
  rounded up. Economy and movement rules: `game-flow.md`.
- Which races build a building is its `races` list in `buildings.ron`, complete (empty means nobody);
  `requires` only orders construction, and the loader rejects inconsistent lists.
- Saves are snapshots, not command logs.
- Multiplayer is meant for strangers: a server runs the game and sends each player only what they may know. The
  client plays the game's human whichever player that is (`App::me`), and changes the game in play only by commands;
  it still reads the whole world, which a client for remote play cannot.
- Several people can play at one screen, and against each other (`turn-structure.md` 11).

## 12. Open questions

- Multiplayer (task 811): when, and with which network protocol? A proposal that runs the client on the server too and
  sends browsers only draws and sounds: `multiplayer-plan-b.md`.
- Source of final art.
