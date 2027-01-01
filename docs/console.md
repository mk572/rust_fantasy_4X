# The console

`crates/f4x-master/src/console/`, opened in the client with the backquote key. The whole game can be played from text;
every client action has a command.

| Kind | Meaning |
|---|---|
| query | reads the game and console settings; always runs |
| legal | what a player may do, sent as the client's `Command`s with ownership checked |
| override | cheats |

`help` lists all commands with their kind; `help <command>` describes one.

## 1. Modes

`legal` (default) or `override`, which also allows cheats. In legal mode queries show only what the player can
see.

## 2. Use

Backquote opens it (Esc closes); Up and Down walk history, Tab completes; a battle started from a line can be
fought by text. `end` ends the turn as the client does, with its computer players; what the turn asks is then
shown over the map. It does not ask about unpaid upkeep first.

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

`mode override` switches the player's cheats on and `mode legal` off. That is a flag of the player in the game
(`Player::is_cheating`), saved with it: a loaded game has the mode it was saved in, a new one starts legal. It is
refused when the game's setting `console_cheats` is off. Cheats are not player commands: not recorded in replays
or undo, and nothing before a switch of the mode can be undone. Without cheats, `as` ends.

| Area | Commands |
|---|---|
| Wizard | `give`, `set books`, `give\|remove retort\|spell`, `learn`, `treasury` |
| Units and cities | `spawn`, `kill`, `restore`, `undead`, `teleport`, `enchant`, `newcity`, `build`, `citizens`, `fortress` |
| World | `terrain`, `reveal`, `lair`, `unlair`, `feature`, `event`, `offer`, `contact` |
| Heroes | `hire`, `dismiss`, `reroll` |
| Game | `eliminate`, `win`, `as`, `history` |

Ownership checks are off and queries see everything. The game is **marked cheated** for good (saved in the
override log), and its score is not entered in the Hall of Fame.

## 5. In the code

`Console::new(player)`; `console.execute(&mut game, &mut master, line) -> Reply` (lines, events, typed error and
perhaps a `Request`). The console holds no game state. It asks the master what it needs of the computer players
(plans for a save, answers to a resale, feelings); what the client shows or replaces (the turn, loading, another
game, closing) is a `Request` the client carries out (`console_screen.rs`). To add a command, write a handler and add it to a `TABLE`; give every
new `Command` of the game a text equivalent.
