# f4x-client: test design

`f4x-client` is the game the player sees: a macroquad program of 141 source files and about 64,000 lines. It opens
the start menu, makes a new game through `f4x-newgame`, hands the human's choices to `f4x-master` as commands, shows
what the world says through `PlayerView`, plays the sound, keeps the player's files (saves, preferences, hall of
fame, mods) and draws every screen of the original on a 320 by 200 design grid. Every other crate can be tested
without it; it cannot be tested without every other crate.

What a mistake here looks like is different from the crates below it. A wrong damage number is one line in a
soak report. A wrong *client* is a button that does nothing, a prompt that cannot be closed (the game is stuck, the
player quits), a click that lands on the neighbour's rectangle, a notice about a city the player has never seen,
a message that shows `{count}` or the key itself, a preferences file that the next start cannot read, a screen
that opens with a panic when the world has one more wizard than the author tried. None of it shows in the world's
state, and the world's tests cannot see it. So the tests here guard **what the player can do and what the player is
told**, and **the ways the program fails around the world**, not what the world computes.

## Status (12 December 2026)

Decided and done: the suite is a test tree inside the binary (`src/suite/`, `#[cfg(test)] mod suite;`), and the
windowless seam exists.

- **The seam is `src/gfx.rs`.** It has the name and signature of each macroquad function that needs the window
  (`draw_rectangle`, `draw_texture_ex`, `get_time`, `screen_width`, ...) and the types `Texture2D`, `RenderTarget`
  and `BmFont`. With a window it forwards; after `gfx::headless::on()` (which `App::for_test()` calls) it *records*
  every draw (`Draw`), reads the clock and the window from the test (`set_time`, `set_screen`), and makes textures
  and fonts from the real pixels and glyph data with nothing on the graphics card. A file takes the seam with
  `use crate::gfx::draw_rectangle;` in place of the prelude's: 88 files changed, no call site changed but the
  scissor (`clip`) and the three render-target cameras (`set_camera(zoom, at, &target)`).
- **It cannot be bypassed.** `crates/f4x-client/clippy.toml` forbids the macroquad originals (`disallowed-methods`);
  `cargo clippy --workspace --tests` fails on a direct call. `gfx.rs` is the one file that allows them.
- **`App::frame` runs in a test.** The first frame of a new game draws 526 things; every opener of `suite/support.rs`
  (37 screens and prompts, by the functions the `--shot` flags use) draws three finite frames.
- **The player's folder.** `App::player_dir` holds the root of the player's files (preferences, hall of fame,
  language, mods, default game); `App::for_test()` gives each app a folder of its own (see Findings, 1).
- **What is in `src/suite/`:** `support.rs` (`app()`, `frame()`, `finite()`, the `OPENERS` table), `c0_seam.rs` (the
  seam: a frame draws, is deterministic, reads the test's clock and window), `c2_leave.rs` (every opener draws and
  can be left by a key, with a reviewed `MUST_CHOOSE` list), `c7_file.rs` (no write outside the test's folder).
  The other classes follow the order of work.
- **More of the suite, built after the seam:** `c6_input.rs` (every shipped chord has a readable name and fires with
  its own Ctrl state and not the other; every `Pref` survives a save in both states; a line a newer version wrote
  survives load and save; a preferences file cut at every length or flipped at every byte gives the base, never a
  panic), `c9_layout.rs` (`scroll::Window` over the whole small space: always inside its list, every row reachable,
  the arrows true), `c11_play.rs` (the monkey: seeded random keys, clicks and wheel through the real `App::frame`
  with the clock running; 6 seeds of 1,500 frames in the normal run, 64 of 6,000 under `F4X_DEEP=1`; it checks
  that no frame panics or draws a non-finite number, and that the monkeys together reach round 2 and 4 screens;
  today they reach round 10, 20 screens and 6 kinds of prompt).
- **The rest of the classes, built in the same way (13 December 2026):** `c3_command.rs` (every order the Order menu
  offers is given on a spread of squares, and each click does something or says something; a refusal of the core,
  sent for real, reaches the log as words), `c4_know.rs` (a game with no contact names no rival and no rival city on
  any screen; after contact the same scan finds the rival, so the test can fail), `c5_fit.rs` (the report: a line
  that passes the window's edge, per language, with a bound), `c7_save.rs` (a save loads back and saves the same file
  at each round; a save cut or with a byte flipped is refused and leaves the game; a save made with a mod is not taken
  without it; the hall of fame keeps its order and survives damage), `c8_start.rs` (`startup::load` on the shipped
  folders, on every mod at hand, and on copies of the content, the client's tables and the English texts with a file
  gone, empty, cut, with garbage after it or a byte changed; art folders that are empty or hold junk), `c10_art.rs`
  (every picture the shipped tables name is in the art folder; every music track a screen asks for exists),
  `c13_time.rs` (each scene and animation is still up after its first frame, ends within a bound at steps of 33 ms,
  100 ms, 1 s and 1000 s, and leaves the same game at each). `c11_play.rs` has a second player, who answers whatever is
  up (leave key, a yes, and a click on what is drawn where no key leaves).
- **Test counts:** 682 tests in `f4x-client` and `f4x-lang` run in 7 s with nextest (the normal cut), and the whole workspace
  (3,125 tests) passes; the deep run of the new classes takes a few minutes (`c3_command` and `c13_time` about two
  minutes each, `c1_control` four).
- **Window sizes and rivals:** `frame::window_size()` now reads the seam's window (`headless::set_screen`), so
  `c9_layout` draws every opener at six sizes (320 by 200 to 3000 by 420), and `app_with_rivals(n)` makes a game of
  more wizards: `c2_leave` and `c11_play` use the most the settings allow.
- **Mutation pass:** started on `scroll.rs` and `preferences.rs` (71 mutants, `scripts/test_deep.sh --mutants f4x-client ...`,
  output in `/tmp/mutants-f4x-client`); it was still building at the time of writing, so there is no result yet.
- **Files with no tests:** `diplomacy_text`, `diplomacy_trade`, `cast_anyway`, `resource_breakdown` and `font_ramp` have
  tests now; `wood_button_art`, `alchemy_art`, `craft_art` and `start_menu_art` say what covers them.
- **In `tests/it/` (they read sources and files, so they need no app):** `coupling.rs` (class 12: every action the code
  asks of `Hotkeys` is in `hotkeys.ron`; no two modals share a kind, with a reviewed `SHARED_KINDS` list) and
  `inventory.rs` (class 14: the screens, modal kinds, hotkeys, switches and text-key counts pinned in
  `tests/pins/inventory.txt`, refreshed with `F4X_REFRESH_PINS=1 cargo test -p f4x-client --test it inventory`; a
  test shows the comparison can fail).
- **Class 1 by behaviour, not by hand (`c1_control.rs`).** The seam makes a hand-written table of controls
  unnecessary: a frame records what it drew, so the test clicks the *centre of every drawn rectangle and picture*
  (at most a dozen per screen in the normal run, 400 in the deep) and a coarse grid over the design area, with the
  left and the right button, on each of the 37 openers, the clock running, and calls a point a *control* where a
  click changes the screen, the prompts, the round or the picture at rest. Nothing may panic or draw a non-finite
  number, and (with the art) every screen must have at least one control. Picture buttons have no rectangle
  without the art (`draw_pic` returns `None`), so that second test uses `App::for_test_with_art()`, the author's
  `assets-local/art` loaded headless (textures keep their real sizes), and runs in the deep run only (about
  3.7 minutes on this machine); where the art is absent it says `SKIPPED`. `KEYBOARD_ONLY` lists the screens a
  mouse cannot act on, with the reason (today only the box that names a new outpost).
- `tests/it/text.rs` skips `src/suite/` (test fixtures are not messages).

## What there is today

Measured on 12 December 2026:

- **570 tests, all in `src/`** (`#[cfg(test)]` in 128 of 141 files), none in `tests/it` that touches the code:
  `tests/it` holds only `text.rs` (the messages against the Rust sources of every crate) and `content_hash.rs`.
  They run in **1.9 s** with nextest (the build is the cost: 70 s cold). 60 files build an `App::for_test()`.
- **The crate is a binary, not a library.** `tests/it` therefore cannot call a function of the client; only what is
  `pub` in a file's own `mod tests` is reachable. That decides *where* the suite lives (see "The suite").
- **The seams that exist** (`docs/testing.md`, "UI tests of the client"): `App::for_test()` (the shipped content, a
  new game, no art, silent, autosave to the tests' folder), `Input::key` and `Input::click` (one frame by hand),
  `frame::window_size()` (a fixed window), `App::modals`, and the habit of splitting a prompt into the part that
  draws and the part that answers (`QuitAsk::answered`, `Buttons::answer`, `Hit`).
- **What is good and kept:** the tests run on the shipped content; most answer-function tests (`sell_prompt.rs`,
  `offer_prompt.rs`, `menu_screen.rs`) do an action and look at what the app did, not at a copy of a rule.
- **Nothing draws in a test.** Anything that calls a macroquad drawing function needs a window; a test that reaches
  one aborts. Whole parts of the client are therefore untested *by construction*: 7 files carry a line
  `//! Tests: none, because it only draws and needs a window` (`advisor_screen`, `enemy_city_screen`, `built_popup`,
  `battle_screen/spell_anim`, `battle_screen/specials`, and two that are covered elsewhere), and 9 more have neither
  tests nor a line (`diplomacy_trade`, `diplomacy_text`, `resource_breakdown`, `font_ramp`, `wood_button_art`,
  `alchemy_art`, `craft_art`, `cast_anyway`, `start_menu_art`), which `rust_coding_rules.md` ("Every file has tests")
  calls a gap.
- **The big screens are the weak part.** `view.rs` (3,590 lines, 12 tests), `battle_screen.rs` (3,155 lines, 9
  tests), `diplomacy_screen.rs` (1,784 lines, 9 tests), `main.rs` (1,307 lines, 6 tests: the argument parser).
  `App::frame` is one call that updates the app *and* draws, so a test cannot run a frame; it can only call the
  helpers someone split out.

Weak, in the way the other design docs name it:

- **Examples, not properties.** "The resign question stays until a key answers it" is one prompt. The rule is "every
  modal can be answered, closed and left, by some input, in every state", a loop over every kind.
- **Nobody can say what is not tested.** There are 31 screens (`Screen`) and 46 kinds of modal (28 named in `modal::kind`, 18 more as bare strings in their own files), and
  an uncounted number of prompts that are not modals (confirmation, choice and warning boxes). No test lists them and asks of each the same questions.
- **The client's own contracts with the content are checked in one place** (`text.rs`, the hash) and nowhere else:
  the hotkey actions the code names against `hotkeys.ron`, the help topics against the screens, the art rows against
  the units, spells and buildings of the content, the `Pref` keys against `client_settings.ron`.
- **No attack.** No test feeds a screen random input, a damaged preferences file, a save from a newer version, a
  full disk, a window of another size, a mod that removes a row the client shows.
- **No graphical test, and none planned yet.** `rust_coding_rules.md` ("UI test") asks for screenshots compared with
  targets, and the client has half of it (`--shot FILE` and about 105 flags that prepare a state). It waits: the
  pictures are still being fixed, and a target frozen now would be redone (open question 3).

## What the suite can and cannot use

Can use: the shipped content (`test_app::shipped`: content, texts, settings, names, help, the art tables, each
parsed once per process), `f4x-master`'s `Game` and its `testutil` feature, the saved fixtures of `f4x-core`
(`world::testutil::fresh`), `f4x_def::testdir` (`TestDir`, `deep`, `spread`, `sample`, `par_map`), and the client's
own pure parts: `Input`, `Hotkeys`, `Texts`, `Prefs`, `Scroll`, `Layout`/`Frame` geometry, the `Modal` and `Page`
traits, `Hit`.

Cannot use: a window, a graphics context, an audio device, the art of the original (`assets-local/` is git-ignored;
a test that needs a picture of the original runs when it is there and says that it was skipped when it is not: never
a silent pass), the clock (an animation takes the time it is given), the network, the real `saves/` folder.

**The rule that decides the work:** a function that draws and decides in one body cannot be tested, so the deciding
part is moved out *unchanged* (memory: "move code as is") and the test calls it. Every class below says which
function it calls; where there is none yet, writing it is the first step of that class, and it is a change to the
code with a test that fails without it, not a test of a copy.

## The failure classes (objectives)

### 1. A click or a key does not do what the screen says

The player sees buttons, a list, a map, and expects the left click, the right click (help, or the same as the left
on a button), the wheel, the key printed on the button and Escape to do what the original does. The ways it fails: a
hit rectangle that is not the drawn one (the two are computed in two places), a rectangle shadowed by one drawn over
it, a button that is disabled and drawn enabled, a key that works only when the mouse is over the screen, a right
click that acts as a left one on a destructive button, a key that two actions share on one screen.

Guard: for every screen and prompt that has an `answer`/`hit` function: **a table of its controls** (the rectangle
the code draws and tests, the keys, the effect), and a test that clicks the centre of every control and presses
every key and compares the *effect* with the control's name; clicks on the four corners just outside the rectangle
do nothing; a disabled control does nothing for click and key. One generic helper (`support::click_all`) takes the
control table, so a screen is added by writing its table. The effect is read from the app (`app.screen`,
`app.modals`, `app.game` after the command), never from pixels.

### 2. A prompt or a screen cannot be left

The worst client failure: the game waits for an answer nobody can give. The modal stack takes *all* input while one
is open, `blocks_turn()` stops the turn, `covers_screen()` hides the screen below. A modal whose answer needs a
state that is gone (the city was destroyed, the unit died, the wizard was defeated) stays for ever.

Guard, over every kind in `modal::kind` and every `Screen`: **the stack empties.** Open the modal in a state built for
it, send the inputs the player has (Enter, Escape, Space, a click anywhere, each button's centre) up to a bound read
from the number of its controls plus a margin, and require that the stack is empty or the modal is *deliberately*
persistent (a short list in the test, each with the reason, reviewed when it changes). Then the same after the state
under it changed: the city razed, the unit dead, the other wizard defeated, the game over, a save loaded. For
screens: open, close with the leave key or the back button, and require that `app.screen` is a screen that exists
(`Screen::over_battle` is where the rule of a battle's screens lives: each screen over a battle returns to it), that
the page's state does not leak into the next opening, and that a second opening does not stack a second page.

`ModalStack` itself gets properties: `open` replaces a modal of the same kind and puts the new one on top; `enqueue`
keeps first-in-first-out among equal priorities and puts a lower number first; `take_top` and `restore` return the
stack as it was; `blocks_turn` is true exactly when some modal says so; `has` and `remove` agree with `open`.

### 3. The client asks the world for what the world refuses, or hides what the world said

The client sends `Command`s as the human and shows what comes back. The ways it fails: a button that offers an order
the rules refuse (the refusal is shown as a box, or worse, swallowed), an order the rules accept that no button
offers, a click on a stale entity (the unit died, the city changed owner), a selection that holds a dead unit, a
refusal whose reason the client does not show, an `Event` that is dropped, shown twice or shown in the wrong order.

Guard:

- **Offered and legal agree.** For every state of a small set (a stack on land, on a ship, in a city, with a hero, over
  a lair, with engineers, at war, in a battle), the orders the client offers (`order_menu`, the unit orders, the city's
  production list, the spell lists) are compared with `legal`/the core's refusals: nothing offered is refused, and
  every legal order of the kinds the client has a button for is offered. This is `f4x-battle` class 4, seen from the
  client.
- **A refusal reaches the player.** For every refusal the client can get from a command it sends, the player is told
  with a keyed message (`text.rs` keys it) that names the cause the core gave; no `Err` is dropped. Done by driving
  each send path with the state that makes the core refuse and requiring a notice or a visible reason.
- **Every event is shown, once, in order.** For each `Event` variant: either `App::concerns_human` says it is no
  news, or it becomes a notice (a modal, a message, a sound), and a table in the test lists which; adding a variant
  to the `Event` enum without adding it to the table fails to compile (an exhaustive `match`, no `_` arm).
- **No stale handle.** After every command in a scripted play (class 11) the selection, the open pages and the modals
  hold only entities that are alive and the human's (or that the page is allowed to show: an enemy city).

### 4. The client shows what the player may not know

`PlayerView` is the rule of what a player knows; the client is the one place a leak would be seen. The ways it fails:
a notice about a city of a wizard not yet met (`concerns_human`), a unit list that names an enemy stack under fog, a
tooltip or help line that carries a hidden value (a node's owner, an unexplored tile's terrain, the other wizards'
books), the cartographer or the history screen showing a plane the player has not seen.

Guard: for a set of states (a fresh game, a game after ten rounds, a game after contact, a game with a spell of
Cartographer's kind), every string and every number a screen **produces for the player** is generated by the
screen's *text* function (the part moved out of the draw) and compared with what `PlayerView` gives that player;
and the converse test on fog: a state in which a tile is unseen gives for that tile the same text as a tile never
generated. The test is the independent checker idea of the other docs: it asks `PlayerView` itself and requires the
client's text to contain nothing it did not return. Notices: each event of a rival's, in a game in which the
human has not met that rival, produces nothing.

### 5. The text is wrong

The text is player-facing and localized (`docs/text.md`): a key in `crates/f4x-lang/content/text/<lang>/*.ron` with
count, plural and gender forms. `tests/it/text.rs` already guards the keys against the code (every key named exists,
every key is used, a file holds only its area). Still open: a key that exists and renders badly.

Guard, over every key of every language shipped (and of an *added* language in a copy, which is what a mod does):

- **It renders.** Each key, rendered with the arguments the code gives it (the call sites are found by the same scan
  that `text.rs` does; the arguments are read from them, and the types of the arguments are named in the entry), has
  no leftover placeholder (`{`, `}`), no unfilled `%`, no empty result for a key that is not allowed to be empty.
- **The forms exist.** For each count argument the plural forms the language defines (`f4x_lang::plural`) are present
  in the entry, for the counts 0, 1, 2, 5, 11, 21, 22, 100 and 101 (the cases of the languages' rules), and each form
  is non-empty; for each gendered argument all genders have a form.
- **Every language has every key** (or says it falls back to English: `has_own` against `has`), and a language's keys
  do not name an argument the English entry does not take.
- **It fits.** For each fixed-width box of the 320 by 200 grid (a button label, a title, a table cell), the longest
  rendered text of each language, measured with the real font's advance widths (not a window: the font engine's table),
  fits the box, or the box says it wraps. The shortest list of offenders is printed, longest first: the test is a
  *report with a bound*, not a promise, until the languages are done.
- **It is the player's text, not the developer's.** No key shows its own name (the lookup returns the key on a miss;
  a test asks for every key the code names and requires the result is not the key).

### 6. Input settings, preferences and hotkeys disagree with themselves

`hotkeys.ron`, `client_settings.ron` and the player's own `preferences` file set what a key does and what is on. The
ways it fails: two actions on one chord in one context (the second never fires), an action the code asks for that the
file does not have (`pressed` is false for ever), an action in the file nobody asks for, a chord that does not
round-trip through `Chord::parse` and `label`, a modifier that is swallowed (Shift+Arrow treated as Arrow), a `Pref`
whose key is missing from the defaults, a default that differs between the file and the code, an unknown key in the
player's file that is dropped *and rewritten without it* (lost on the next save), a chord shown in a help text that
is not the one that works (`fill_keys`).

Guard: the coupling tests of class 12 for the names; for the behaviour: every action of `hotkeys.ron`, pressed with
its chord alone, is `pressed` and nothing else is; pressed with an extra modifier it is not (unless the file says it
takes Shift: `pressed_moving`); no two actions that are active in the same context share a chord (the contexts are
the screens' tables in `docs/hotkeys.md`; the test reads the context from the file if it can and the reviewed list
of allowed overlaps otherwise); `label` then `parse` returns the chord; `fill_keys` on every help text of the shipped
content gives a text with no unresolved `{key:...}`. Preferences: save then load is the identity for every value of
every `Pref`; a file with an unknown key keeps the key on the next save; a file with a wrong type, an empty file, a file
of garbage and a missing file each give the defaults and one message, never a panic.

### 7. The player's files are lost, or cannot be read

Saves, the autosave, the quicksave, the hall of fame, the preferences, the mod list, the first-run mark, the packs. A
file is the one thing in the game that outlives a version.

The ways it fails: a save made by this version that does not load in this version (any screen, any mode, with mods);
a save written half (the process is killed, the disk is full) that replaces the good one; a save of a newer
`SAVE_VERSION` that loads and corrupts; a save with a missing mod that is accepted without the mod (task 1012 made the
mods apply at once; the case "load with its mods" has tests; the cases around it do not); a hall of fame that drops
an entry or sorts it wrongly; an autosave that writes the player's folder from a test (found: a screenshot run with
`--turns N` overwrites `saves/autosave.ron`, `KNOWLEDGE.md`); a path with a space or a non-ASCII name.

Guard, in a `TestDir`: the round trip for **every point of a short play** (the game after each of ten rounds, in a
battle, with a modal open that is part of the save, with each screen open that the save remembers) loads equal
(the whole state text); every file kind with a **damaged copy** (truncated at every length of a small file, a byte
flipped, an empty file, a directory in its place, a read-only folder, a newer version number, an older one the loader
migrates) gives a refusal that names the file and the cause and leaves the game and the other files as they were; the
write is atomic (a failure during the write leaves the old file whole: test with a write that fails at every step,
through the same function the client calls); a client run in a test never writes outside its `TestDir`: the test
fixture sets every path (`autosave`, `mods_root`, `client_dir`, the preferences path) and a check after the suite
lists the real `saves/` folder as unchanged.

### 8. The start, the mods and the content fail loudly or not at all

The client starts from a content folder, mod folders, a language, an art folder, an audio folder (`startup.rs`,
`mods_screen.rs`, `issue_screen.rs`, `asset_check.rs`, `first_run.rs`, `language.rs`). The ways it fails: a mod that
breaks content and the game starts anyway on the broken content; a mod removed while a save needs it; a language
that does not load and the game starts in a blank state; an asset a row names that no layer has (task 1011 made it a
`Missing` issue; the reverse, an art file no row names, is `scripts/unused_art.py`); a start with no art (the
developer's machine has it, the player's does not); a second start in the same process (the mods screen applies
mods at once) that keeps state of the first.

Guard: the start is called with each of: the shipped content; each of the shipped example mods (`mods-example/example`); a
copy of the content with one row broken the way `f4x-def`'s attacks do it (the damaged-content copy helper is shared
through `f4x_def::testdir`); a mod that adds a row, one that removes the row a default save needs, one that changes
the language; no art folder; an empty art folder; an art folder with a wrong-sized file. Each gives either a started
app or an `issue` list that names the thing at fault (the `Element` and the file), never a panic and never a started
app with the issue unreported. `startup::load` called twice with different mod lists gives the second list's
content and nothing of the first (a test through `apply_mods`).

### 9. The layout is wrong at some size

The screens are laid out on the 320 by 200 grid of the original and scaled (`resolution.rs`: art scale 1, 2, 4;
`pixel_rect`; the window size). The ways it fails: a rectangle that leaves the grid (a button half off the screen), two
buttons whose rectangles overlap where the original's do not, a list that shows eight rows and holds nine
(`Scroll`: `first + shown > total`), a scroll that cannot reach the last row, a click mapped through the scale to the
neighbouring pixel, a rectangle that gets different integer corners at scale 2 and scale 4 (a one-pixel gap between
two buttons that touch).

Guard: for every screen's control table (class 1) and for the layouts that compute rectangles (`Layout`, `Frame`,
the cityscape, the battle field's grid, the city border): every rectangle is inside the grid; no two *clickable*
rectangles overlap unless the table says they stack (a list of allowed overlaps, each with a reason); `pixel_rect` is
monotone and maps the grid's corners to the window's corners at every scale; a point inside a rectangle maps to a
point inside its scaled rectangle, and a click on its pixel returns the same control at every scale (the function of
class 1, called at each of 1, 2, 4). `Scroll` is a small algorithm and gets its properties: `rows()` never reaches past
`total`; `moved` never goes below 0 or past `total - shown`; `can_up`/`can_down` agree with `moved`; a wheel step of
any size lands on a legal `first`; `scrolls()` is exactly `total > shown`.

### 10. The art and the sound do not match the content

The art tables (`unit_art.ron`, `spell_art.ron`, `wizard_art.ron`, `icon_art.ron`, `font_colour_*.ron`, `sound.ron`)
are rows of the client that name rows of the world. The ways it fails: a unit the content has and the art tables lack
(the game draws a hole or panics), an art row of a unit that is gone, two rows for one number, a frame count of 0, an
animation that names a frame past its strip, a font ramp whose colour index is off the palette, a sound row whose
file is not in the audio index, a music track a modal names that does not exist (`Modal::music`).

Guard: one coupling test per table, the way `f4x-def`'s `c5_coupling.rs` does it: every unit, spell, building, race,
wizard portrait, item, terrain and map feature of the shipped content has the art row it needs (the *needs* are read
from where the client draws: the list of lookups is one function that each draw calls), no art row names a number
the content lacks, every number resolves to the row whose alias the comment gives, no duplicates, frame ranges inside
the strips whose size the art loader knows. The test that needs the *pictures* (strip sizes, palette indices) runs
when `assets-local/` is present and prints `SKIPPED: no local art` when it is not; the CI-less rule of this project
is that the author's machine always has it. `audio.rs` is tested with no device: the choice of track
(`Modal::music`, `Page::music`) is a pure function of the app's state and gets a table: for each screen and each modal
kind, the track, and that a muted app asks for none.

### 11. A played game gets the client stuck, or panics

The failures above are met one at a time. The others need a long play: ten, a hundred rounds with the client's own
driver in the human's seat, with the prompts the turn raises answered by the policy the test states. The ways it
fails: a notice that the next turn raises and nothing closes, a turn that never ends (`turn_pending` stays), the
battle screen that opens when the world says "in battle" and cannot be left, a scene (`end_scene`, `summon_scene`,
`wrath_scene`) that never ends, a panic in a draw-free part after an unusual event (a wizard defeated, a city
destroyed under the open city screen, a hero dying in the open unit sheet, a plane shift with the map open).

Guard: a driver (`support::play`) that, round after round, takes the screen's controls (class 1's tables), answers
every modal by its default and by a **random choice from its legal answers** (seeded, printed on failure), ends the
turn when it can, and checks after every frame: the app is in a state the screens allow, no modal has been open longer
than a bound read from its control count (class 2), the world's own checker (`f4x-core`'s `check`) passes, the
selection and pages are alive. Runs over the matrix below, ten rounds each in the normal run; a hundred in the deep run.
The AI plays the other seats through the master's host, as in the real game (`turn_seats`). This is the client's
counterpart of the soak: a stuck game is a test that fails, not a player that quits.

The driver calls the real `App::frame` (the seam exists, Status above), so the whole frame logic is under test:
`resume_turn`, `run_pending_turn`, `modal_frame`, the events a screen turns into notices.

### 12. The code and the content (of the client) disagree

The client names things of its own content and of the world by string and by number: `hotkeys.ron` actions asked for
by `hotkeys.pressed("console", ...)`, `modal::kind` strings, `Pref` keys, the help topic numbers in
`help_screens.ron`, the screen-to-topic map, the `Screen` variants a table matches, the sound and track names, the
`--shot` flags of `main.rs` and the screens they open, the `Retort`, `Ability` and realm numbers of a screen that
draws them.

Guard: one generic test per coupling point: every action name the code asks of `Hotkeys` is a row of `hotkeys.ron`
and every row is asked somewhere (the scan of `text.rs` reused: a literal in a call to `pressed`, `down`, `label`,
`uses_key`); every `modal::kind` is returned by exactly one `Modal::kind`; every `Pref` has a default in
`client_settings.ron` and every default names a `Pref`; every help topic number in the client's tables exists in the
help file of every language that has help; every screen has either a help topic or a stated reason; every number the
client names resolves to the row whose alias is in the comment (the memory rule "units by number"); every
`--shot` flag opens a screen that exists. Where a coupling can go (a number replaced by a lookup of the alias; a
string replaced by an enum) that is the better fix and the test pins the lookup.

### 13. Animations and scenes do not end, or end wrongly

`battle_anim`, `square_anim`, `wizard_anim`, `summon_scene`, `undead_scene`, `wrath_scene`, `end_scene`,
`city_scroll`, `spell_fx`, `gem`, `cycle` are state machines over time. The ways it fails: an animation that never
reports done (the modal stays: class 2), one that finishes in zero frames, one that ignores the skip key, one that
needs a frame rate (a step of 16 ms and one of 100 ms give different final states), one that reads the wall clock.

Guard: each takes its time as an argument (`seconds`, `dt`; if one reads the clock, the first step is to take it as a
parameter). Properties: it reports done after a bounded total time for every step size in a list (1 ms, 16 ms, 100 ms,
a whole second, one huge step); the *final state* does not depend on the step; the skip key ends it from every
state; a state of two frames is monotone in time (progress never goes back); a looping animation (`cycle`) has the
period its table says at every step size. Same `deep`/`spread` style as the other crates.

### 14. A change moves the screens without anyone seeing it

There is no drift pin in the client. One is wanted:

One text file, `crates/f4x-client/tests/pins/inventory.txt`: the `Screen` variants, the modal
  kinds with their `blocks_turn`/`covers_screen`/priority, the hotkey table with each action's chords, the keys of each
  language, the art rows' numbers, the `--shot` flags. A change of any of it fails with the field that moved and the
  command that refreshes the file (`F4X_REFRESH_PINS=1`, the same switch as the others, `scripts/refresh_records.sh`
  learns it). It is cheap, it makes "I added a screen" a visible, reviewed act, and it is the list class 2 and class 1
  loop over.

The pin guards itself like the others: a test changes a field in a copy and shows the comparison fails.

## The matrix

A "client case" is `(seed, wizards, state, screen or modal, language, art scale, preferences variant)`.

- **state:** a fresh game; ten rounds in; at war; with a hero and an item; with a city under siege; in a battle; with a
  lair under the stack; after the game ended. Built from `world::testutil::fresh` and the master's driver, not by hand.
- **screen/modal:** every variant of `Screen` and every kind of `modal::kind` the state can open (a table says which
  states open which).
- **language:** every language shipped.
- **art scale:** 1, 2 and 4 (class 9).
- **preferences:** each `Pref` on and off against the default, one at a time (never the product), as the settings
  variants of `f4x-newgame`'s matrix.
- **seed:** 0, 1, 2, a few small numbers and the ends of the range, as in the other crates.

The normal run takes a **cut** (every screen and modal on the fresh game and one other state; every language for
classes 5 and 12; every scale for class 9; ten rounds for class 11 on three seeds). `F4X_DEEP=1` takes the whole
product over `par_map`; `F4X_WORLDS=N` plays N extra random games for class 11. A failure names the case as the
arguments to repeat it.

## What a test here may not do

- Carry a game rule: a limit, a count, a price, a distance. It reads them from the content, the settings or the
  game (`w.max_tile()`). A rule of the *client* (the grid is 320 by 200, a scale is 1, 2 or 4) is a `pub const` of the
  client that the test reads.
- Match the wording of a message. It matches the key and the arguments (`text.rs` makes keys the interface) and, for
  the languages, the *forms* it has, never a sentence. Pixels are never compared (no graphical tests yet).
- Hand-build a rule set or content. A damaged-content test copies the shipped content, changes one file through its
  type, and loads it (the helper of `f4x-def`).
- Draw. A test never opens a window; a test that reaches a draw call has found a piece to split, not a reason for a
  window.
- Write outside its `TestDir`, read the player's `saves/`, or depend on the order of the tests: every test builds its
  own app (`App::for_test()` costs milliseconds; parsing the shipped content is shared by `OnceLock`).
- Sleep or read the clock. Time is an argument.
- Re-pick a seed to make a test pass (memory: tests pass any seed).

## Negative tests: the checkers must be able to fail

The controls table, the stuck-modal check, the stale-handle check, the layout check, the leak check and the inventory
pin are checkers; a checker that never fires is not one. For each, one test **breaks the thing in the app itself** and
shows the checker returns that violation: a hit rectangle moved off its drawn one; a modal whose `frame` returns
`Some` for every input (a deliberate trap kept in `#[cfg(test)]`, opened and shown to be reported as stuck); a
selection with a unit killed through the world; a rectangle pushed past the grid; an event of an unmet player made
to produce a notice; a field of the inventory changed in a copy. This is the mutation check for the checkers; the
same sample of the client's *code* is then mutated (below).

## The suite

The crate has no library target, so integration tests cannot reach it. Two ways were weighed:

1. **A library split** (`f4x-client` becomes `lib.rs` with `main.rs` as a thin binary). The honest long-term fix, and
   what makes `tests/it` work like the other crates. It also touches the 64,000 lines' visibility and the build, and
   is not a testing task. Left to the owner (open question 1).
2. **A test tree inside the binary** (recommended for now): `src/main.rs` gets `#[cfg(test)] mod suite;` and the
   classes live in `src/suite/`, one module per class, one test program, with private access to everything. The old
   inline tests stay beside their code (each is a property of a private helper) until a class replaces them. `tests/it`
   keeps what needs no code (`text.rs`, `content_hash.rs`, and the new `inventory.rs` that reads sources).

| Module | Class | Holds |
|---|---|---|
| `support.rs` | | the matrix's cut, `App` builders per state, the controls table and `click_all`, the driver `play`, the damaged-content and damaged-file helpers, the trap modal, the `TestDir` for every path of an `App`, the check that the real `saves/` is untouched |
| `c1_control.rs` | 1 | the controls of every screen and prompt: click, key, disabled, outside |
| `c2_leave.rs` | 2 | `ModalStack` properties; every modal and screen left; stale-state exits |
| `c3_command.rs` | 3 | offered against legal, refusals shown, events shown, no stale handle |
| `c4_know.rs` | 4 | text and notices against `PlayerView`; fog; the unmet rival |
| `c5_fit.rs` | 5 | render, forms, fit (a report), every language. Done as `crates/f4x-lang/tests/it/render.rs` (every key of every language renders over the counts, genders and plural tags its choices read; no empty message; no `few`/`many` form a language never picks) and `crates/f4x-client/tests/it/args.rs` (259 calls that build their `Args` in place give the arguments the English entry reads, by the kind it reads them). Fit is `c5_fit.rs` (a report with a bound). |
| `c6_input.rs` | 6 | hotkeys, preferences, client settings |
| `c7_file.rs` | 7 | saves, the hall of fame, preferences files: round trips, damaged copies, atomic writes |
| `c8_start.rs` | 8 | startup with mods, damaged content, no art, a second start |
| `c9_layout.rs` | 9 | rectangles, overlaps, scale, `Scroll` |
| `c10_art.rs` | 10 | art and sound tables against the content; the track table |
| `c11_play.rs` | 11 | the driver over the matrix; ignored in deep as `c11_deep_` |
| `c12_coupling.rs` | 12 | strings and numbers the client names |
| `c13_time.rs` | 13 | animations and scenes at every step size |
| `c14_inventory.rs` | 14 | the pin and its self-test |

`scripts/test_changed.py` learns that a change under
`crates/f4x-client/` runs this crate's tests (it does for the bin; check that `suite` is covered).

## Order of work

1. This document. No code is removed, and the 570 tests stay: they pass, they run in two seconds and most are the
   kind this design wants. Each is, in a later review, either kept in place or **moved into its class** when the class
   covers it.
2. **The seam first. Done** (see Status): `src/gfx.rs`, the clippy ban, `src/suite/` with `support.rs`, `c0_seam.rs`,
   `c2_leave.rs` and `c7_file.rs`. Every class below can now run the real `App::frame`; the answer-function route stays
   for what is cheaper to test without a frame.
3. (`c1_control` is done by behaviour, above.) `support.rs`, `c14_inventory.rs` (the inventory is the list every other class loops over), then `c12_coupling` and
   `c5_text` (pure, fast, and they find holes at once; done, but for the fit report: they found no hole).
4. `c2_leave` and `c1_control` for the prompts (the 46 modals, the confirmation and choice boxes), then for the
   pages as each is split. **Each hole found is fixed in the code**, with a test that fails without the fix, and
   listed under Findings.
5. `c6_input`, `c7_file`, `c7_save`, `c8_start`, `c9_layout` (`Window` done), `c10_art`, `c13_time`: all in. Left of 9: a test of the text boxes' sizes (they are in the pictures).
6. `c3_command` and `c4_know`: in, by what the seam draws and the orders the menu offers (no screen's text function had to be split out).
7. `c11_play` with the driver: the monkey and the policy player are in.
8. The nine files with no tests and no line, and the seven that say "none, because it only draws": each gets tests
   from its class, or a reviewed `Tests: none` line with the reason (the rule of `rust_coding_rules.md`).
9. The mutation pass (below) and the cost check: the normal cut stays under **ten seconds with nextest** (today 1.9)
    and the deep run under the budget `docs/testing.md` gives the others.

## Attack catalogue

After the suite is built it is attacked, as the other crates were.

1. **Attacks on the input (in the suite):** random `Input` sequences (keys, clicks of both buttons, the wheel, pasted
   text, typed characters including control characters, very long names, unicode) on every screen and every modal, a
   thousand frames each, seeded and printed on failure, with the state invariants of class 11 checked after each;
   a window of the smallest and largest size; art scale 1, 2, 4; a name field with 0 and with 10,000 characters; the
   hall of fame with 0 and with a thousand entries; a save slot list with a hole; a preferences file with every
   damaged form of class 7; a content with a row removed that a screen shows (a race, a building, a spell, a hero
   template); mods that change what is on screen.
2. **Mutations of the code:** `cargo-mutants` (27.1.0, installed; `docs/mutation-testing.md`) on a sample of the
   client by `--shard K/N --sharding round-robin` through `scripts/cool_run.sh` (a build from scratch is 450 s in
   plain mode, then a mutant is a rebuild and a run). A mutant that is not caught is a hole: a test, or shown dead or
   equivalent. Files that only draw will show their mutants as *missed* by nature; those are counted apart (a
   mutant of a draw-only file is *uncatchable here*), not as failures of the suite.
   The result is written under Findings.

## Findings

(The table is filled as the order of work runs, in the form of the other docs: number, hole, class, test, outcome.)

| # | Hole | Class | Test | Outcome |
|---|------|-------|------|---------|
| 1 | Keys sent to the settings screen in a test wrote `settings/preferences.txt` in the working folder: every player's file (preferences, hall of fame, language, mods, default game) went to a path relative to the working folder, with no way for a test to move it | 7 | `c7_file` (`a_test_app_keeps_the_players_files...`, `opening_and_answering_every_screen_leaves_the_working_folder_alone`) | fixed: `App::player_dir`, a folder of its own per test app. The *reads* of `startup.rs` (language, default game, preferences) still use the working folder: a test of the start (class 8) takes them next |
| 6 | The headless clock and window survived from one app to the next on the same thread, so a screen that waits for its time saw time run backwards (found as three screens that "had no control" only under `par_map`) | 0 | `c1_control` | fixed in the seam: `headless::on()` resets the state for every new app |
| 7 | Escape on the crafting screen with no power on the item asked "give up making it?" and, in the same frame, answered it No (the same key), so the question never stayed and a keyboard-only player could not leave the screen | 2 | `c2_leave` (`escape_on_an_empty_crafting_screen_asks_and_yes_leaves`, and the crafting openers in the table) | fixed: a question asked by a frame is answered by the next |
| 8 | The start read the player's files (language, default game, hotkeys, preferences) from the working folder, so a test of the start read the developer's own files | 7, 8 | `c8_start` | fixed: `startup::Env.player`, `App::player_dir` |
| 9 | German: the research screen's line "Wähle einen neuen Zauber zum Erforschen" passes the right edge of the window by 80 pixels at 1280 wide | 5 | `c5_fit` (`KNOWN`) | open: reported, bound 1 for German, 0 for English; a shorter text or a wrap fixes it |
| 10 | A deleted English text file starts the game with the bare keys of what it held (the loader takes a missing file for a language that lacks it, and English is the fallback) | 8 | `c8_start` (`damaged_texts_never_start_the_game_unreported`, `Gone` of `text/en`) | open: the content hash test catches it in a shipped tree; a start that checks the English keys against the code's would catch it in a copy. Damage that leaves the file is refused |
| 11 | The wizard pick drew every rival's name under a grey gem, met or not (`wizard_pick.rs`): the names of rivals the player had not met were on screen | 4 | `c4_know` (`the_wizard_pick_names_only_the_rivals_the_player_has_met`, a game of three rivals, one met) | fixed: an unmet rival's gem has no name. The other openers make contact first (they are fixtures) and are listed in `FIXTURES` |
| 2 | The research choice cannot be left by a key (Escape, Enter, Space, N, Y): the wizard must pick a spell | 2 | `c2_leave` | by design, listed in `MUST_CHOOSE` with the reason (open question 5) |
| 3 | The monkey on the save screen wrote `saves/slot1.ron` ... in the working folder (the slots and the quick save were relative paths) | 7 | `c7_file` (`opening_and_answering_every_screen_leaves_the_working_folder_alone`, over `settings/` and `saves/`), `c11_play` | fixed: the slots and the quick save go under `App::player_dir`. Left: `AUTOSAVE` (the app's own `autosave` field, which a test sets) and `startup.rs`'s reads |
| 4 | A preferences file with a line this version does not know lost it on the next save (a newer version's switch vanished when an older one saved) | 6 | `c6_input` (`a_line_a_newer_version_wrote_survives...`) | fixed: `Preferences` keeps the unknown lines and writes them back |
| 5 | `BuiltNotice` and `FinishedNotice` both answer to the kind `built` | 12 | `coupling` (`SHARED_KINDS`) | by design (both are only enqueued, and `has`/`remove` treat them as one family); listed with the reason so a third modal cannot share a kind by accident |

## Open questions

1. **A library split.** Should `f4x-client` become a library with a thin `main.rs`? The doc assumes the in-binary
   `src/suite/` until the owner decides.
   - *For:* the suite lives in `tests/it/` like every other crate's, with `pub` as the line between what is tested
     and what is private; `f4x-tools` and the console host (task 909: one host shared by the client and
     `f4x-tools console`) can reuse client parts; the compiler then finds dead code (a bin hides it); build and test
     of the library can be split from the macroquad `main`.
   - *Against:* 141 files of `pub(crate)` become a decision each (or a blanket `pub`, which makes the line
     meaningless); it is a refactor of 64,000 lines that is not a testing task and moves every path in `docs`;
     private access, which the inline tests use now, is lost to `tests/it` (the tests that need it stay inline, so
     the suite is split in two places); the macroquad `main` macro and the `Input`/`App` types still tie most of the
     code to the window, so the split buys less than it does in `f4x-ai`.
   - *Not a dependency:* the windowless seam (question 2) is needed either way, and the in-binary tree can be moved to
     `tests/it` later as a mechanical step. So the recommendation stands: tree in the binary now, decide the split on
     its own merits.
2. **A windowless frame. Checked (12 December 2026): not without a seam; the seam is built (Status).** macroquad 0.4.16 keeps its context in a
   private `static mut CONTEXT` (filled when macroquad starts its window); every `draw_*` call,
   `Texture2D` and `screen_width()` goes through `get_context()` and panics when it is empty. Its own
   `#[macroquad::test]` opens a real window, so it needs a display. There is no public way to install a null backend.
   What the client calls is small: `draw_rectangle` (119 calls in 48 files), `draw_texture_ex` (62, 33 files),
   `draw_rectangle_lines` (30), `draw_triangle` (15), `draw_line` (7), `draw_text_ex` (5), `measure_text` (9), plus the
   clock `get_time` (83 calls, 34 files), `mouse_position` (34) and `screen_width/height` (44); the picture is
   `Texture2D` (108 mentions in 18 files; tests already run with no textures through `Art::load("no-art-in-tests")`).
   94 files call a `draw_*` function, but most through the client's own `draw_styled`/`draw_pic` (`font.rs`,
   `frame.rs`), which end in those few primitives. So a `Draw` trait over about ten primitives is realistic: the real
   one forwards to macroquad, the test one records what was drawn. It costs a pass over those ~50 files' call sites
   (mechanical, a `d.` in front) and the `Texture2D` handle type; the clock and the window size become fields of the
   backend. It is not done by this document. See also the pros and cons under question 1: the seam is independent of
   the library split.
3. **Graphical (screenshot) tests: left out, on purpose.** Graphical fixes are still pending, so a target frozen now
   would only be redone. The `--shot` flags stay as they are for looking at a screen. Revisit when the pictures settle;
   the questions then are where targets live (the original's art is local and git-ignored, so targets made with it
   cannot be in the repo) and the tolerance for animated parts.
4. **Class 5's "fits": a report only, decided.** The longest rendered text of each language per fixed box is printed,
   longest first, with a bound on the count; it does not fail the test until the languages are promised finished.
5. **Which prompts may stay.** Class 2 requires that some input closes every modal. Most have a No, a Cancel or any key.
   The ones to read by hand, because their design is "answer or choose": the pick lists (`SelectionBox`, `UnitList`,
   `LanguageList`, `ModsList`, `CityPick`, `WizardPick`, `Global`, `fighter_pick`'s `site_pick`, `OrderMenu`,
   `ChargeMenu`), the name box (`CapitalName`: a new outpost must be named; does Enter on an empty name accept the
   default, and does Escape?), the questions that must be answered (`ProposalAsk`, `TrespassAsk`, `Resurrect`,
   `UpkeepPrompt`, `AttackAsk`), and `ResourceWindow`, which is the one modal that does not block the turn (a
   deliberate difference: a player may leave it open). I have not read each one's close paths yet; reading them is
   the first job of `c2_leave`, and any modal with no Escape or No path is listed there with the owner's reason or
   is a hole to fix.
