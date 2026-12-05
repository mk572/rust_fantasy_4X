# The console

Code: `crates/f4x-console/`. Front ends: the client (backquote key), `f4x-tools console` (headless).
Task P15 (`TASKS-DONE.md`); the MCP server (item 17), an AI player and a remote client are
meant to use the same hooks.

The game can be played entirely from text. Every action the client offers has a console
command, and the commands are split by what they let you do:

| Kind | Meaning | When it runs |
|---|---|---|
| **query** | Reads the game (and the console's own settings). | always |
| **legal** | Anything a player may do in normal play. Sent through `World::apply` as the same `Command`s the client uses, with ownership checked. | always (unless the console is read-only) |

`help` lists every command with its kind; `help <command>` describes one.

## 1. Modes and access

- **Mode** is the toggle, two values: `mode readonly` (queries only: nothing typed can change
  the game, a guard against slips) and `mode legal` (the default: queries and legal commands). Commands the mode does not allow are refused with a message
  that says which `mode` to switch to. Going down a mode is always allowed; going up is limited
  by the console's access (below). A read-only mode console cannot save, load or start a new
  game either.
- **Access** is what a front end may ever do, set when the console is made, and not changeable
  from inside it:

| Access | Allows | For |
|---|---|---|
| `ReadOnly` | queries; starts and stays in read-only mode | a spectator, a read-only remote |
| `Play` | queries and legal commands; may not replace the game | an AI player, a networked player, hardcore games |
| `Full` | everything, including `new`, `load` and `replay` | the local player, developers |

In legal mode the queries only show what the console's player can see: the player's own
units and cities, and others' units and cities on visible squares.

## 2. Using it

**In the client:** The backquote key (`) opens the console as a screen (the same key or Esc closes it). The prompt shows the
mode (`[read-only]>` or `[legal]>`). Up and Down walk through the history and Tab completes a
command name. A battle that starts from a console line keeps the console open, so a fight can
be played from text (`battle`, `bmove`, `battack`, ...).

**Headless:** `cargo run -p f4x-tools -- console [--seed N] [--load FILE] [--content DIR]
[--access readonly|play|full] [--script FILE]` reads lines from standard input (or the script;
blank lines and `#` comments are skipped) and prints each reply. Without `--load` it starts a
new game with the same setup the client's new-game screen makes. Because it needs only the core
crate and content, it also works as a test rig:

```
printf 'status\nproduce 1 barracks\nend\nunits\n' | cargo run -q -p f4x-tools -- console --seed 3
```

## 3. Naming things

Units and cities are named by their **creation number** (`Serial`: stable, never reused, and
the same after saving, loading and undo). `units` and `cities` show them.

| Word | Means |
|---|---|
| `12` or `12,13,15` | those units |
| `@10,5` or `@10,5,m` | every unit on that square |
| `10,5` / `10,5,m` | a square: x, y and the plane (`a` Arcanus, the default, or `m` Myrror) |
| `unit:12` `city:3` `tile:10,5,m` `player:0` | a spell target |
| `spearmen`, `"Fire Bolt"`, `fire_bolt` | a unit, building or spell by id, by name (case and punctuation ignored) or by a unique id prefix |
| `trade`, `housing` | the two production items that are not buildings or units |

A line is split on spaces; double quotes keep a name together. Battle squares are plain `x,y`.

## 4. Every UI action, as text

### Queries

| Command | Shows |
|---|---|
| `help [cmd]`, `commands` | commands (the second is tab separated, for programs) |
| `status` | turn, treasury, mana, power split, research and casting, game over |
| `players` | wizards and whether they are banished or defeated |
| `units [mine\|all\|x,y]`, `unit N` | units, one unit's statistics and abilities |
| `cities [all]`, `city N`, `options N` | cities, one city in full, what it can build |
| `tile x,y`, `map [x,y] [radius]` | a square, a text map (`#` unexplored, `~` water, `.` land, `^` hills, `C` city, `u` unit, `*` yours) |
| `lairinfo x,y` | the monsters of the site on a square, if you know them (you fought for it, or a spell shows them); never its treasure. In override mode the monsters and the treasure |
| `spells` | known and researchable spells |
| `diplomacy [wizard]` | the wizards met: relation word and number, treaty, what may be proposed, proposals waiting |
| `battle` | the battle being fought: units, squares, figures, moves |
| `blegal [unit]` | what your side may do in the battle now: each unit's moves, attacks, shots and wall attacks, and the casts with their aims and mana (the list the learning environment uses) |
| `score [player]` | the score breakdown (`game_end.md`) |
| `mode` | the mode |
| `settings` | the settings the game is played with |

### Legal commands

| Client action | Command |
|---|---|
| End turn | `end` |
| Undo | `undo` |
| Move a stack a step; attack a stack or city; assault a site | `move <units> <pos>` (`attack` is the same). A hostile square starts the battle and a guarded site is assaulted, as in the client. |
| Fight a battle without the tactical map (the battle screen's Auto) | `auto <units> <pos>` |
| Standing order to walk somewhere; cancel it | `goto <units> <pos>`, `stop <units>` |
| Settler founds an outpost | `outpost <unit> [name]` |
| Engineers build a road; purify; meld a node; change plane; teleport by Earth Gate | `road <units> [pos ...]`, `purify`, `meld`, `shift`, `gate <units> <city pos>` |
| Assault a lair, tower or node | `enter <units> <pos>` |
| City production, buying, farmers, selling | `produce <city> <item>`, `queue <city> [item ...]` (the whole build queue), `buy`, `farmers <city> <n>`, `balance-farmers`, `sell <city> <building>` |
| Tax rate, power split, Grand Vizier | `tax <rate>`, `power <mana> <research> <skill>`, `vizier <on\|off>` |
| A city's auto-builder plan | `autobuild <city> <buildings\|units\|both> <focus> [secondary] [settlers[=pop]]`, `autobuild <city> off` |
| Choose research | `research <spell>` |
| Cast; aim a spell paid over turns; give up a cast | `cast <spell> [target]`, `target <target>`, `cancelcast` |
| Give up while banished | `resign` |
| Alchemy | `alchemy <amount> <gold\|mana>` (converts that much gold into mana, or mana into gold) |
| Talk to a wizard you have met: propose, answer, counter, break a treaty, declare war, overlook a trespass, give tribute | `propose <wizard> <pact\|alliance\|peace\|war <third>\|break <third>\|maps\|tradepact\|researchpact\|swap <give> <get>>` (with a partner, under the setting `expanded_diplomacy`: `maps` swaps world maps, `tradepact` and `researchpact` propose those pacts), `answer <wizard> <yes\|no>`, `counter <wizard> <you give> <you get>` (each side a gold amount, a spell or `-`; to an ally's call to arms, `- <price>` names the price of joining, and `answer <wizard> no` ends the alliance), `overlook <wizard>`, `breaktreaty <wizard>`, `declarewar <wizard>`, `givegold <wizard> <amount>`, `givespell <wizard> <spell>` (the query `diplomacy [wizard]` shows relation, treaty and what is waiting) |
| Battle screen: move, melee, shoot, done, end turn, flee | `bmove <unit> <x,y>`, `battack <unit> <target>`, `bshoot <unit> <target>`, `bdone <unit>`, `bend`, `bflee` |
| Save, load, new game | `save [name]`, `load [name]` (`saves/<name>.ron`), `new [seed] [wizard=<preset>] [name=] [books=life:3,nature:2] [retorts=a,b] [race=<id>] [players=2..10] [land=small|medium|large|%] [difficulty=intro..impossible] [magic=weak|normal|powerful] [events=on|off] [event-frequency=half|normal|double]`. `load` and `new` replace the whole game, so they need full access. `record [start|stop [name]|status]` records the commands played from now on (not the cheats); `stop` writes `saves/<name>.replay.ron` (the game as it was at the start, plus the commands and the steps of the turns; a command that auto-resolved a battle is written as `AutoBattle` with the orders given in it, so the replay asks neither the battle AI nor a learned brain, and a recorded order the rules now refuse ends that battle with the side to play fleeing); `replay [name] [count]` replaces the game with that record played to the end (or through the first `count` commands) and goes on recording (needs full access). `new` without `difficulty=` makes the symmetric game (the same gold for everyone, no bonuses for the computer wizards); with it, the original's figures for that level. |
| Quit | `quit` (the front end decides what that means) |

Pure view actions (camera, zoom, screens, selection, help pages) have no command: the queries
give the same information.

### Override commands (cheats)

They run only in the override mode: a console with `Access::Full` (the client's) types `mode override`; a
`Play` or `ReadOnly` console is refused. The prompt of the client's console then reads `[OVERRIDE]>`.
A cheat is not a player's command (`docs/turn-structure.md` 10.4): a replay does not record it, and it
adds nothing to the undo history.

**A game can be made without it** (the setting `console_cheats` off, chosen on the Custom screen and saved
with the game): `mode override` is refused and the reply says why. A console that is in override mode when it
gets such a game (`load`, `new`, `replay`, or the front end loading one) goes back to `mode legal` and to its
own player (the cheat `as` is undone), and says why: with the reply to the line, or when the client's console
is next opened.

| What | Command |
|---|---|
| Gold, mana, fame | `give <gold\|mana\|fame> <amount> [player]` |
| Units: create, remove, heal, undead, move, enchant | `spawn <unit> <x,y[,plane]> [player]`, `kill <units>`, `restore <units>`, `undead <units>`, `teleport <units> <x,y[,plane]>`, `enchant <units> <spell> [player]` |
| Cities: found, buildings, citizens | `newcity <x,y[,plane]> <name> [player] [race=<id>] [pop=<n>]`, `build <city> <building>`, `citizens <city> <n>` |
| A wizard's fortress | `fortress <x,y[,plane]> [name] [race=<id>] [player=<n>]` |
| Terrain, spells, fog | `terrain <x,y[,plane]> <terrain-id>`, `learn <spell> [player]`, `reveal [player]` |
| A wizard's sheet: books, retorts, spells | `set books <realm> <n> [player]` (at most the game's most for a realm; 0 takes them away), `give retort <retort> [player]`, `remove retort <retort> [player]`, `give spell <spell> [player]` (the same as `learn`), `remove spell <spell> [player]` (a known spell goes back to the researchable ones when the books allow it). The casting skill is worked out again from the books and retorts; the spell library, fame and power split stay as they are. |
| Sites and features | `lair <feature> <x,y[,plane]> [strong\|weak]` (an encounter site or tower with guards and treasure made as a new world makes them), `unlair <x,y[,plane]>`, `feature <x,y[,plane]> <feature\|none>` (a mineral, tower, node or encounter site with no guards, treasure or aura, or take the feature off). `lair` and `feature` refuse a terrain that does not allow the feature: no site stands on the sea, a mineral, node or encounter site stands where its spawn rules say (a node also on the node terrain of its realm), and a tower needs land on both planes, whose squares it takes. `lairinfo` (a query) shows the guards and treasure. |
| Heroes | `hire <hero> [player]` (free, on the fortress or in a city; the hero must be free or dead), `dismiss <hero>`, `reroll <hero>` (abilities and spells anew; name, level and items stay). `<hero>` is the unit's id or number |
| A wizard's treasury | `treasury [player]` (gold with its net income, mana, fame); `give` changes it |
| Events, offers, meeting wizards | `event <name> [player]`, `offer <kind>`, `contact [player]` (meet one wizard, or all) |
| End the game, play as another wizard | `eliminate <player>`, `win <player>`, `as <player>` |
| The log | `history` lists every override used |

In override mode the ownership checks of the legal commands are off (an override console may order another
wizard's units) and queries see everything. While a turn is being played (a game loaded from a save made
in one), an order of a player whose turn it is not is given by hand, as a cheat is: it is no part of a
replay. The console has no command to answer an attack: one it causes on the human is fought by the
computer at once.

**A cheated game stays marked.** Switching the mode on writes `mode override` to the game's override log,
and every override command after it; the log is saved, so the mark survives save and load
(`World::cheated()`, true when the log is not empty). Going back to `mode legal` does not clear it. When a
cheated game ends, the score is **not entered in the Hall of Fame** and the game log says so
(`end.hall_cheated`). Debug mutators called from tests or the client's debug screens do not write the
log, only the console and `cheat_event` do.

## 5. Hooks for other front ends

Everything a front end needs is public in `f4x_console`:

```rust
let mut console = Console::new(player, Access::Play);   // one per player/session
let reply = console.execute(&mut game, "cast fire_bolt unit:7");
// reply.ok, reply.lines (text), reply.events (core Events), reply.error (typed)
let all = f4x_console::commands();                      // the table: name, kind, usage, help
let hits = console.complete("spa");                     // names this console may run
```

- **One entry point.** `Console::execute(&mut World, &str) -> Reply` parses, checks the kind
  against the access and mode, runs, and returns text lines, the core `Event`s and a typed
  `ConsoleError` (`Unknown`, `Usage`, `Parse`, `NoSuch`, `NotAllowed`, `Refused`, `Failed`).
- **Introspection.** `commands()` is the same table the console runs, with each command's
  kind, usage and help, so a front end can build its tool list or completion from it (an MCP
  server maps each command to a tool, the `commands` query gives the same as text).
- **Access, not trust.** A front end is given the access it may use and nothing can raise it
  from inside; an AI player gets `Play`, a remote spectator `ReadOnly`.
- **One path to the rules.** Legal commands call `World::apply`. The debug mutators in
  `f4x-core/src/world/cheat.rs` are not reachable from the console.
- **Same state.** The console holds no game state of its own (only the player it acts as, the
  mode and the access); `load` and `new` replace the `World` it was given, so a front end can
  keep its own copy in step by reading `World` after each line.

To add a command: write a handler `fn(&mut Ctx, &Args) -> Result<(), ConsoleError>` in the
fitting module (`query.rs`, `legal.rs`, `meta.rs`), add it to that module's
`TABLE` with its kind, usage and help, and (for a new `Command` of the game) give it a legal
command so every client action keeps a text equivalent.

## 6. Notes and open work

- `new` repeats the client's new-game setup (`f4x-newgame/src/setup.rs`); the client should call it instead
  of keeping its own copy, and the wizard creation screen's remaining choices (spell picks,
  banner) have no text equivalent yet.
- Messages for events are one line each (`describe.rs`); events without a nicer line print in
  their debug form.
- `end` lets the neutral players play, each in its turn (an `f4x_ai::Ai` for each race player, made for the round,
  and the roaming monsters, `f4x_ai::MonsterController`; farmers, taxes and what they build are an AI's decisions, not the game's). The rival wizards are not played by it.
- The AI crate (`f4x-ai`) still plays through `Command`s, not the console; the console is for
  AI *clients* that want text, such as an MCP server.
