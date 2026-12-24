# The console

`crates/f4x-console/`. Front ends: the client (backquote key) and `f4x-tools console` (headless). The whole
game can be played from text; every client action has a command.

| Kind | Meaning |
|---|---|
| query | reads the game and console settings; always runs |
| legal | what a player may do, sent as the client's `Command`s with ownership checked |
| override | cheats |

`help` lists all commands with their kind; `help <command>` describes one.

## 1. Modes and access

**Mode** (typed): `readonly`, `legal` (default) or `override`. Going down is always allowed. **Access** is set
when the console is made and cannot be raised: `ReadOnly` (queries; spectators), `Play` (queries and legal
commands, cannot replace the game; AI or remote players), `Full` (everything, also `new`, `load`, `replay`).
In legal mode queries show only what the player can see.

## 2. Use

In the client, backquote opens it (Esc closes); Up and Down walk history, Tab completes; a battle started from
a line can be fought by text. Headless:

```
cargo run -p f4x-tools -- console [--seed N] [--load FILE] [--content DIR] [--access readonly|play|full] [--script FILE]
printf 'status\nproduce 1 barracks\nend\nunits\n' | cargo run -q -p f4x-tools -- console --seed 3
```

## 3. Naming things

Units and cities by creation number (stable across saves and undo).

| Word | Means |
|---|---|
| `12`, `12,13` | units |
| `@10,5[,m]` | every unit on a square |
| `10,5[,a\|m]` | a square and plane |
| `unit:12`, `city:3`, `tile:10,5,m`, `player:0` | spell targets |
| `spearmen`, `"Fire Bolt"`, `fire_bolt` | by id, name or unique id prefix |

## 4. Commands

**Queries:** `help`, `commands`, `status`, `players`, `units`, `unit N`, `cities`, `city N`, `options N`,
`tile x,y`, `map`, `lairinfo x,y`, `spells`, `diplomacy [wizard]`, `battle`, `blegal`, `score`, `mode`,
`settings`.

**Legal:**

| Area | Commands |
|---|---|
| Turn | `end`, `undo` |
| Units | `move`/`attack`, `auto`, `goto`, `stop`, `outpost`, `road`, `purify`, `meld`, `shift`, `gate`, `enter` |
| Cities | `produce`, `queue`, `buy`, `farmers`, `balance-farmers`, `sell`, `autobuild` |
| Wizard | `tax`, `power`, `vizier`, `research`, `cast`, `target`, `cancelcast`, `resign`, `alchemy` |
| Diplomacy | `propose <wizard> <pact\|alliance\|peace\|war\|break\|maps\|tradepact\|researchpact\|swap>`, `answer`, `counter`, `overlook`, `breaktreaty`, `declarewar`, `givegold`, `givespell` |
| Battle | `bmove`, `battack`, `bshoot`, `bdone`, `bend`, `bflee` |
| Game | `save`, `load`, `new`, `record`, `replay`, `quit` |

`new [seed] [wizard=] [name=] [books=life:3,...] [retorts=] [race=] [players=] [land=] [difficulty=] [magic=]
[events=] [event-frequency=]`. `record` writes the commands (not cheats) to `saves/<name>.replay.ron`;
`replay` plays them back.

### Override commands

`mode override` (Full access only; refused when the game's setting `console_cheats` is off, and a console in
it drops back when it gets such a game). Cheats are not player commands: not recorded in replays or undo.

| Area | Commands |
|---|---|
| Wizard | `give`, `set books`, `give\|remove retort\|spell`, `learn`, `treasury` |
| Units and cities | `spawn`, `kill`, `restore`, `undead`, `teleport`, `enchant`, `newcity`, `build`, `citizens`, `fortress` |
| World | `terrain`, `reveal`, `lair`, `unlair`, `feature`, `event`, `offer`, `contact` |
| Heroes | `hire`, `dismiss`, `reroll` |
| Game | `eliminate`, `win`, `as`, `history` |

Ownership checks are off and queries see everything. The game is **marked cheated** for good (saved in the
override log), and its score is not entered in the Hall of Fame.

## 5. For other front ends

`Console::new(player, access)`; `console.execute(&mut game, line) -> Reply` (lines, events, typed error);
`commands()` and `complete()` for tool lists. The console holds no game state. To add a command, write a
handler and add it to the `TABLE` of `query.rs`, `legal.rs` or `meta.rs`; give every new `Command` of the game a
text equivalent.

`end` also plays the neutral players and monsters, not rival wizards.
