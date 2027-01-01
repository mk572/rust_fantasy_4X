# f4x-client: test design

The client's failures do not show in the world's state: a button that does nothing, a prompt that cannot be
closed, a leaked name, a bare text key, a lost preferences file, a panic with one more wizard. The tests guard
**what the player can do and is told**, and **how the program fails around the world**, not what the world computes.

## The seam

`src/gfx.rs` has each macroquad function that needs a window. Headless (`App::for_test()`), it records every
draw, takes the clock and window from the test and builds textures and fonts from real data. `clippy.toml`
forbids the originals. `App::frame` runs in tests, and each test app has its own `App::player_dir`.

The suite is inside the binary (`src/suite/`, since the crate has no library target), with `support.rs` (`app()`,
`app_with_rivals`, `frame()`, the `OPENERS` table). `tests/it` holds what needs no app (`text.rs`, `args.rs`,
`coupling.rs`, `inventory.rs`). Old inline tests stay beside their code.

## Failure classes

| # | Guard | Where |
|---|---|---|
| 1 | **A click or key does what the screen says.** The centre of every drawn rectangle and picture and a grid are clicked with both buttons on every opener; nothing panics or draws non-finite; with art every screen has a control (`KEYBOARD_ONLY` lists exceptions). Lists are tested row by row. | `c1_control`, `c1_lists` |
| 2 | **Every prompt and screen can be left** by some key, also after the state under it changed; `MUST_CHOOSE` lists the deliberate exceptions with reasons. A question asked by a frame is answered by the next. | `c2_leave` |
| 3 | **Offered and legal agree**, a refusal reaches the player as a keyed message, every event is shown or deliberately not, no stale handle. | `c3_command` |
| 4 | **Nothing unknown is shown:** no rival names or cities before contact (the same scan finds them after). | `c4_know` |
| 5 | **Text:** every key renders in every language over counts, genders and tags, with the arguments the code gives; a report of lines that pass the window edge, with a bound. | `f4x-lang/tests/it/render.rs`, `tests/it/args.rs`, `c5_fit` |
| 6 | **Hotkeys and preferences:** every chord fires only its action, labels round-trip, every `Pref` survives save and load, unknown lines are kept, a damaged file gives the defaults. | `c6_input` |
| 7 | **Player files:** saves load and save identically; damaged or truncated files are refused and leave the game; writes are atomic; no test writes outside its folder. | `c7_file`, `c7_save` |
| 8 | **Start:** shipped content, each mod, damaged content and texts, missing or junk art: either a started app or an issue naming the fault. | `c8_start` |
| 9 | **Layout:** rectangles inside the grid at six window sizes, `scroll::Window` always inside its list and every row reachable. | `c9_layout` |
| 10 | **Art and sound** tables name what the content has and what the art folder holds (`SKIPPED` without local art). | `c10_art` |
| 11 | **Play:** seeded random input and a policy player through `App::frame`; no panic, no stuck prompt, progress to later rounds. | `c11_play` |
| 12 | **Names the code uses exist:** hotkey actions, unshared modal kinds (`SHARED_KINDS`). | `tests/it/coupling.rs` |
| 13 | **Animations end** within a bound at any step size and leave the same state. | `c13_time` |
| 14 | **Inventory pin:** screens, modal kinds, hotkeys, switches, key counts (`F4X_REFRESH_PINS=1 cargo test -p f4x-client --test it inventory`). | `tests/it/inventory.rs` |
| 15 | **Any seat:** the client plays the game's human whichever wizard that is: screens, turns, saved places, and nothing told of strangers (`c4_know`, a third of the seeds of `c11_play`). | `c15_seat` |
| 16 | **Several people at one screen:** the new game asks each, nothing of one is drawn until the next has sat down, attacks, battles and proposals between two reach the right one, each finds the screen as they left it. | `c16_hotseat` |

## Rules for a test here

No game rule of its own, no message wording, no pixel comparisons, no hand-built content (damage a copy), no window,
no writes outside its `TestDir`, no clock or sleeping, no re-picked seed. A checker is shown able to fail by
breaking the thing in the app. A deciding part inside a draw function is moved out unchanged and tested.

## Deep run and mutation

The normal cut takes every screen and language with a small number of seeds and rounds; `F4X_DEEP=1` takes the
product (`c1_control` about 4 minutes, `c3_command` and `c13_time` 2 each). Mutation runs: `testing.md`; mutants
of draw-only code are not caught by nature.

## Open

- A library split would let the suite live in `tests/it/`; the in-binary tree stands until decided.
- Screenshot tests wait until the pictures are final.
- German research-screen line passes the window edge (bound 1 in `c5_fit`).
- A deleted English text file starts the game with bare keys; only the content hash catches it in a shipped tree.
- Text boxes' sizes are untested (they are in the pictures).
