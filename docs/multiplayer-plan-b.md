# Multiplayer, plan B: the game on a server, the browser as screen and speaker

Status: planned, nothing built. Decided by the user on 2 January 2027:

- **Version 1** is for friends, who get an invitation to a game. Turns are played one after another, and the others may
  look around meanwhile.
- **Version 2** adds simultaneous turns for the human players, once the server and the network part work (section 7).
- **Version 3**, when that works perfectly, may open it further.
- One player is the **game admin** and sets the **deadline** for each turn. The AI plays the turn of a player who misses
  it, for that turn only.
- It runs on the **Mac at home**; a Linux machine is there as well, so the server must run on both. Whoever runs the server provides the art and sound.

## 1. The idea

One Rust program on a server holds the game, the AI **and the client of every player**. The browser shows a page that
can do three things: draw pictures where it is told, play sounds it is told to, and send back mouse and keys. It has no
game code and is never sent game data. Whoever is invited plays; nothing is installed.

**Plan A** is the direction in `design.md` section 11: the real client runs at the player's, and the server sends it
what that player may know. It was never worked out further.

| | Plan A: client at the player's | Plan B: client on the server |
|---|---|---|
| Keeping secrets | every message and event must be filtered, and the client, which reads the whole world today, rebuilt to live without it | the world never leaves the server; what leaves is what the screen shows |
| Work | wire format for world, commands and events; the client's reads of the world replaced in all screens | the drawing, sound and input doors of the client redirected; the screens stay as they are |
| Version and mods | must match on both sides | the server's alone |
| Player needs | an installed client, or a browser build | a browser |
| Response | instant, only commands travel | a click takes a round trip, hover and scrolling do not (section 4) |
| Server load | small | grows with each player |
| Offline play | yes | the desktop game stays as it is |

**Recommendation: plan B.** Its cost is delay and server load, which suit a turn-based game. Plan A's cost is a rebuild
of the client in which each oversight is a leak.

## 2. Draw commands, not video

The server could render each player's picture and stream it as video. That needs a graphics card or software rendering
and an encoder per player, and it blurs pixel art. Sending the **draw commands** ("picture 812, this part of it, here,
this tint") is sharper, cheaper, and close to what exists:

- `crates/f4x-client/src/gfx.rs` is already the only door to the window, enforced by `clippy.toml`.
- It already has a mode without a window that records each draw. The tests run every screen that way.
- `Input` is already one plain value per frame, handed down to every screen.
- Hotseat (`turn-structure.md` 11) already keeps each person's view in a `Chair`, and their news as filtered mail.

Measured on 2 January 2027, 1280x720, with art, 42 screens, in about the format of section 4:

| Screen | Draws | Raw | Compressed |
|---|---|---|---|
| Overland map, game start | 546 | 8 KB | about 2 KB |
| Overland map, all revealed | 2367 | 33 KB | 8 KB |
| Battle | 2634 | 46 KB | 8 KB |
| Largest screen (upkeep) | 2524 | 36 KB | 9 KB |
| Median screen | | | 1 KB |

**Bandwidth is no concern.** These are whole screens, sent once when one opens. After that only changes travel: nothing at
all on 37 of the 42 screens, and under 1 KB a frame on the others, except while the view scrolls. Scrolling shifts
hundreds of draws by the same distance, so it is sent as one offset for the group plus what comes into view at the edge.
The sizes leave out which picture is drawn, its part and its tint, and count text as strings; step 1 measures the real
ones, which are somewhat larger.

## 3. The parts

```
browser page  <-- WebSocket: draws, sounds -->  f4x-web  --  one game process per game
              --- mouse, keys, window size ->   (HTTP, links, seats)     Game + Master + AIs
              <-- HTTP: pictures, songs ---                              App with a chair per player
```

- **`crates/f4x-web` (new):** a small web server. It serves the page, the pictures and the sounds, knows which link
  belongs to which seat, and passes messages on. HTTPS comes from an ordinary proxy in front of it.
- **A process per game.** A crash or a runaway turn ends one game, not all. The client also keeps state per process and
  thread (`ART_SCALE`, the pointer, and the made button pictures), which then needs no change.
- **One `App` in each process, one chair per player.** For each connected player in turn: sit them down, run
  `App::frame` with their input, their clock and their window size, and send what was drawn. There is one world, one
  copy of the art, and no synchronising.
- **The page:** one HTML file with plain JavaScript and WebGL. All it draws is rectangles cut from pictures, with a tint,
  plus flat triangles, a clip and the additive glow.

`f4x-client` has no library target today; `f4x-web` needs one (also listed as open in `f4x-client-test-design.md`).

## 4. What travels

**To the browser**, binary, compressed, one message per changed frame:

| Message | Content |
|---|---|
| Frame | the list of draws, sent as the difference to the last one; nothing if nothing changed |
| Picture | sent before its first use: a number for this session and an address to fetch it from |
| Off-screen picture | begin, end: for the page turn and the plane shift, which draw into a texture |
| Pointer | which picture; the page moves it itself, so the mouse never lags |
| Sound | play, stop, loop, volume, by address |
| Notice | "it is your turn", for the tab's title or a browser notification |

Text is sent as letters cut from the font picture, so the page needs no fonts or line breaking. Pictures made while
playing (units in a player's colours) are addressed by a hash of their content and kept by the browser for good.

**What the page does by itself** (the user's idea): what changes only the look, not the game or the screen.

- **Hover.** Each frame names its *hot areas*: a rectangle and what to draw while the mouse is in it, such as the glow of
  a button. The page draws that at once and sends nothing. The server knows both looks when it draws the button, and
  nearly all buttons go through a few functions.
- **Scrolling** the map and the battlefield: the page gets a strip more than fits the window, shifts it at once, and asks
  for more as the edge comes near. The strip holds only what the player's own screen would show there.
- **The pointer**, lists that are already complete, and typing into a name field until it is confirmed.
- **Not** in the page: any rule of the game. Whether a move is legal, what a fight would cost, what a square holds is
  asked of the server. Boxes that show such facts on hover are areas marked *ask*: the page reports that the mouse came
  in or left, not each movement.

This is added once the plain version works (step 2), area by area; what is not marked simply goes to the server.

**To the server:** clicks with their place, entering and leaving an *ask* area, the mouse position only while dragging, wheel, keys, typed characters, pasted text, window size. They are sent as
*events in order*, not as a state, so that a quick click between two frames is not lost. Nothing else is accepted.

Browser details: F5 is Diplomacy here and "reload" there; the page catches it, as it does Tab, the right click and
Ctrl+L. A few (Ctrl+W, Ctrl+N) cannot be caught; no action uses them. Sound may start only after a click, so the page
opens with a "Join" button.

## 5. No leaks

What the design rules out: no world, save, event, seed or entity number has a message that could carry it. A player who
takes the page apart finds the draws of their own screen.

What remains, and needs work:

1. **Drawn but covered.** A draw list, unlike video, includes what lies beneath a box or outside the window. The server
   drops draws outside the window or clip and everything before a full clear.
2. **Bugs of the client.** It reads the whole world, so a screen that shows too much leaks here as it does today.
   **The test for it:** take a game, change something the player cannot know (a hidden army, a rival's treasury, an
   unmet wizard's spell), draw every screen again; the bytes sent must be the same. This extends `c4_know`, which looks
   only for names.
3. **Names of files.** Pictures and sounds go by hash or session number, never by a name such as the spell's.
4. **Things made for one trusted person:** the console and its cheats, save and load, mods, the setup program, quit.
   Server mode turns them off for everyone, the admin too, who is a player like the others. A save file is the whole
   world and is never offered.
5. **Timing:** how long a rival's turn takes is visible. Accepted, as at a table.

## 6. Turns in version 1: one after another

The turn order and the rules stay as they are (`turn-structure.md` 1).

- **While another plays**, a player may look at their own map, cities and books, but give no order. The game already
  refuses commands out of turn (10.4); the client must also show its buttons as disabled. Hotseat never needed that, so
  this is new work in the screens.
- **An attack or a proposal** opens at once on the screen of the one it concerns, instead of the hand-over page.
- **A battle between two humans** is seen by both, each from their side; only the side to move can act.
- **Computer turns** run on the game's thread and hold up everyone's screen for that moment. Measure on a large late
  game; only if it is too long, step the master between frames.
- Undo stays off, as in hotseat.

### The admin and the deadline

- The admin makes the game (rules, mods, wizards, number of humans), invites, and sets the deadline: minutes for an
  evening together, a day for a game by and by, or none. They may change it later, pause the game, and send a new link
  to a player who lost theirs.
- The clock starts when the turn does and is shown to everyone. It is saved with the game and stands still while the
  server is down.
- **At the deadline the AI plays what is left of that turn**, whether the player never came or stopped half-way. The next
  turn is theirs again. They find the news of what was done in their name.
- **Answers to an attack or a proposal** hold up another player's turn, so they have a shorter deadline of their own.
  Then the AI fights the battle (`Seating::absent` has it do so today), and a proposal lapses.
- **The stand-in is new work.** The seat of a human gets an `AiController` of its own beside the `HumanSeat`, which asks
  it only after the deadline. It starts without memory of earlier turns, and whatever standing orders it gives must end
  with the turn, or its plans would go on moving the player's units. Proposed: it makes no war, peace or treaty, since
  those outlast the turn (section 12).

One after another, deadlines add up: four humans with a day each may need four days for a round.

## 7. Turns in version 2: humans at the same time

A setting of the game, with the order of version 1 as the other choice. In a round all humans start their turn together
and play; when all have ended it, or at the deadline, their turns end in the usual order. Then the computer players take
their turns one by one as now. A round then lasts one deadline, not one for each human.

The server applies orders in the order they arrive, so nobody needs to agree on anything and the replay log stays true.
What has to change in `f4x-master`:

- **Whose turn it is** is one player today (`Phase::Acting(player)`, `Game::turn`, the turn check of 10.4); it becomes a
  set.
- **One battle at a time:** the `Game` holds a single battle and a single waiting attack, and a fight holds the turn. At
  first, others can go on with what touches no fight, and a second attack waits. Several battles at once is a larger
  step.
- **Being attacked during one's own turn:** the question opens over whatever the player is doing, and their orders must
  survive units that are suddenly gone.

### Attacker against runaway

Player A wants to attack a stack that player B is moving away. Three cases:

| Case | First click alone | With speed |
|---|---|---|
| B leaves first | A finds the square empty and may follow with the moves left | the same: a faster stack catches up by following, a slower one does not |
| A attacks first | B must fight, however fast | a faster stack may withdraw |
| A moves at the end of a round and again at the start of the next | B is struck after two moves with no chance to answer | not solved: speed says nothing about it |

**The speed rule** (the user's idea): a stack attacked by a human in the shared turn may withdraw instead of fighting, if
its speed is above the attacker's, it has moves left, and a free square lies further from the attacker. A stack is as
fast as its slowest unit; the full speed counts, not what is left of it, or every approach would tire the attacker. On a
tie there is a battle. Withdrawing costs moves as usual, so a stack cannot run for ever. The choice is one more button in
the question an attacked player gets already.

**Proposed: humans at war with each other take turns, all others play at once.** From the round after the war begins,
B moves only when A has finished, as in version 1. That removes all three cases, the double move too, needs no new rule
of war, and makes only the two of them wait. The speed rule then covers what is left: the surprise attack out of peace,
in the round in which the war begins.

This departs from `turn-structure.md` 1 on purpose, and needs a design of its own there before it is built.

## 8. Security

- **The invitation is a long random link for one seat.** The admin copies it into whatever they write to friends with;
  the server sends no mail. The first visit turns it into a cookie, and the admin can void it. No passwords or e-mail
  addresses are kept. The admin's page has a link of its own.
- Each message has a size limit and a rate limit, and a malformed one ends the connection. The WebSocket accepts only
  its own site as origin.
- Player text is drawn as letters, never put into the page as HTML.
- The game process runs as a user without rights, writes only its own save folder and opens no connections.
- Nothing is listed: without a link the server shows an empty page.
- Autosave each round, as now; the process restarts from it after a crash. Mail is not saved and would be lost.

## 9. Art and sound

The server uses the art and sound folders of whoever runs it, the same `assets-local/` as the desktop game, given by the
same options (`--assets`, `--audio`). Without them the game runs on the art in the repository, flat colours and silence.
The repository and the server program ship none of the originals, as now (`local-assets.md`). Players get each picture and
sound when it is first needed, and only with a valid seat.

## 10. Delay and load

- A click shows its result after one round trip plus a frame. That should feel fine at 50 ms and sluggish from about
  150 ms (an expectation, to be tried in step 1 with an artificial delay). Hover and scrolling have no delay once the
  page does them itself (section 4).
- The server draws a player's frame on input and while something moves, otherwise a few times a second.
- Not known yet: processor time per frame and memory per game. Step 1 measures both; they say what the home computer
  can carry.
- **The line at home** is no limit: orders are a few bytes, changes of the screen mostly under 1 KB (section 2), and each
  picture is fetched once and then kept by the browser. Songs are the largest files, 0.5 MB on average and 2 MB at most,
  also fetched once. What the network adds is only the delay of the first point.
- **Reaching it from outside** takes either an open port on the router with a name that follows the changing address,
  or a tunnel service that forwards to the computer and needs no open port. HTTPS comes from the proxy and a free
  certificate for that name, or from the tunnel. Decide in step 7.
- The computer must stay awake for games played over days: on the Mac sleep has to be held off while a game is open. The
  Linux machine may suit such games better. A game moves between the two with its save and the same version, mods and art.

## 11. Steps

Each step is useful or answers a question by itself.

**Version 1**

1. **One player in a browser, on this computer.** Library target; `gfx.rs` gets a third mode that records complete draws
   (picture number, part, tint, triangle corners, which the test mode leaves out); the page; mouse and keys. No sound, no
   seats. *Answers:* does it look right, how does it feel with 50, 100 and 200 ms added, what does a frame cost.
   **Stop here if it feels bad.**
2. **Complete output:** hover and scrolling in the page, sound through a door like `gfx.rs`, frame differences, off-screen pictures, glow, paste, resize,
   reconnecting.
3. **Server mode:** section 5's list switched off, the covered draws dropped, the hidden-change test.
4. **Several chairs at once:** what the `App` still keeps for one person (open screen and pages, zoom, preferences,
   help, battle view, sound) moves into `Chair`; looking on while another plays; attacks and duels on two screens.
5. **Invitations:** the admin's page, links, seats.
6. **Deadlines:** the clock, the stand-in AI, notices.
7. **At home:** reachable from outside (section 10), a process per game, restart from the autosave, a game with friends.

**Version 2:** the design of section 7 in `turn-structure.md`, then the turn check, then the client.

**Version 3:** open; nothing in versions 1 and 2 depends on it.

The desktop game and hotseat keep working throughout: they use the same screens with the window mode of `gfx.rs`.

New dependencies, to be agreed first: a WebSocket and HTTP library and a compression library for `f4x-web`. Step 1 is
built and tried on the Mac, and ends with a start on the Linux machine, without screen and sound card if it has none:
macroquad's audio needs ALSA there.

## 12. Open questions

1. What may the stand-in AI do? Proposed: everything except war, peace and treaties.
2. For version 2: do humans at war take turns (proposed, with the speed rule for the surprise attack), or does the speed
   rule alone decide, with some other answer to the double move?
