# Open Tasks

Everything not yet implemented.

**Keep this file sorted by task number**: the table and the descriptions below it, both in ascending order. A new task goes at its numeric place in each (a gap is fine; take the next free number across this file and `TASKS-DONE.md`).
Every row has a priority after its number: High, Medium or Low.
Add a summary to the table, then details under Descriptions.

Rules for tasks:

* Keep tasks atomic: work with no dependency between its parts is listed as separate tasks.
* Avoid overlap and "parent tasks":
  * Clearly mark if a task requires another one to start (*Needs:*).
  * Don't keep task A open waiting for task B to finish if no work is left in A that depends on B.
  * The same work is not duplicated across several tasks.

Gaps found while working on the base game are added here as new tasks, not left in notes.

Finished tasks are moved to [`TASKS-DONE.md`](TASKS-DONE.md) with
`python3 scripts/archive_done_tasks.py` (a task is done when its row and its title both say "(done)").

## Table

| # | Priority | Area | Summary |
|---|---|---|---|
| 865 | Low | Tools | Music: does song 111 (lose by magic) repeat its looped part, and does the game loop the song? |
| 869 | Low | AI / Rules | Ratings for the ships (trireme, galley, warship, floating island), measured at sea *Needs:* more work on sea battles |
| 870 | Medium | AI / Rules | A measured table of what each unit buff is worth (`duel spells`), read by `unit_power_with_spell` *Needs:* 868 |
| 882 | Medium | AI | Retune the diplomacy levers (fear, prey, declaration, leader margins) to the two measures, by AI battle *Needs:* 877 (the spell work first, so it does not move the result) |
| 900 | Medium | AI / Rules | Support abilities measured in group fights (Leadership, Prayermaster, Holy Bonus, Resistance to All, Healing, Summon Demon), the ratings and the estimate refitted |
| 903 | Low | Core / AI | A late soak after 902: path searches, orders ending on sight, unit modifiers, the battle AI's casts |
| 904 | Low | Rules | Flying split from floating: a flier that cannot use its wings (a web, sleep) over water crashes, a floater does not |
| 905 | Medium | Code | Signs and bounds: unsigned types for amounts the rules keep at 0 or above, checked spending, the clippy cast lints, crate by crate from `f4x-battle` |
| 906 | High | AI / Core | The strategic AI behind a seat: it reads only `PlayerView` and acts only by `send`, no `World` or `Game` (`docs/f4x-ai-test-design.md`, "The boundary comes first") |
| 907 | Medium | AI / Battle | The battle AI behind a side: the host asks each side's controller for its battle commands, the AI sees the battle as its side does and sends only as its own player |
| 909 | Medium | Console / Client / Tools | The console as the human's UI and a cheat sheet: player commands go as the human through a host shared by the client and `f4x-tools console`; cheats write the world, `as` moves the human's seat |
| 910 | Medium | Rules / Core / Client / AI | Units are traded by kind and level: the partner sees each once, the giver picks which unit goes, and it arrives in the receiver's summoning circle |

## Descriptions

**865. Song 111's loop.** Asked for by the user, 4 December 2026. `111_lose_by_magic.xmi` has a for loop
(XMI controller 116) of 127 rounds; `tools/xmi-play` renders its part once and warns (`xmi.rs`, the only
warning left of the 116 songs). Find out what the original plays:
- the MT-32 driver (`SNDDRV.LBX` entry 16, disassembled with capstone, `docs/KNOWLEDGE.md` "The MT-32
  music"): the for loop is at `0x19b9`, the next/break (117) at `0x19de`, which ignores a value below 64
  and counts the rounds down; read whether 127 means 127 rounds, 126, or endless as 0 does;
- how the game plays this song (ReMoM `MoX/src/SOUND.c` and the screen that plays it): once, or again
  and again as the other songs.

Then render it so (`render`, the loop events repeated, or a song the game loops as it does now) and drop
the warning.

**869. Ratings for the ships.** Asked for by the user, 4 December 2026. The trireme, the galley, the warship and the
floating island have no row in `unit_ratings.ron`; since task 868 they are worth nothing in a fight. Measure them at
sea with the ladder (`f4x-tools duel ladder`, which fights on open ground today) and add their rows, once sea battles
have had more work. *Needs:* more work on sea battles.

**870. What a unit buff is worth, measured.** Asked for by the user, 4 December 2026. The AI weighs a buff on one
of its units (Iron Skin, Regeneration, ...; `wizardry.rs`, `spellhelper.rs`) by `unit_power_with_spell`, which
uses the temporary multiplier of task 868. Measure each lasting unit spell with `duel spells` (`docs/duel.md`, task
705) as a multiplier of the unit's worth (by unit class where the spell's effect depends on it, as Haste does on
an archer), write the table into content, and read it there; the temporary multiplier for spells goes. Long runs
through `scripts/cool_run.sh`. *Needs:* 868.

**882. The diplomacy levers on the two measures.** After 880 the fear, prey value, `declare`, `leader_margin`
and `mastery_margin` were set for the old score. Run an AI battle (`scripts/ai_battle.py`, after a hand fork of
the reference AI) and retune them so that wars, peace and coalitions happen at sane rates. *Needs:* 880.

**900. Support abilities in group fights.** Asked for by the user, 4 December 2026. The ladder fights one unit
against one, so what a unit gives the others of its side does not show: Leadership, Prayermaster, Holy Bonus
and Resistance to All beyond the bearer, Healing, Summon Demon (the user thinks the chosen and the healer are
rated too low for it). Measure each with `duel teams`: the same group with and without the bearer's bonus, then
correct the ratings and refit the estimate (899).

**903. A late soak after 902.** Found by profiling for task 902, 5 December 2026 (`docs/KNOWLEDGE.md`, "Where
a late soak spends its time"). On the 5-wizard bench snapshot no single thing stands out any more: path
searches (`find_path_from`, `grid_path`) 13%, `World::end_orders_on_sight` 8% (after every command, with the
vision grid it makes), unit modifiers (`compute_modifiers`) 9%, the battle AI's casts 5%, the queries of the
items a hero holds (`UnitView::carried`) 3%. Profile each before changing it; prove a step by equal saves of
the bench games and new games and time it with `scripts/perf_guard.py`.

**904. Flying and floating.** Asked for by the user, 5 December 2026 (task 866 found it: an open question of
`docs/f4x-battle-test-design.md`). Today one flag, `UnitFlag::Flies` (from `MovementType::Flying` and the
abilities), says how a unit moves, and a web or Black Sleep takes it away (`sync_flags` in
`crates/f4x-battle/src/unit/stats.rs`: `Grounds` removes `Flies`). A flier webbed over water is then a walker
standing on water, which the battle accepts. Split the two kinds: a **flying** unit keeps itself up with its
wings and comes down when it cannot move them, so over a square a walker cannot enter it crashes (what that
does: decide from the original, ReMoM `Combat.c`, and the wiki, and write it in `docs/combat.md`); a
**floating** unit (to be listed: the ones that hover without wings) stays up when it is held. Work: (1) the two
kinds in the content (`units.ron`, the abilities and spells that give flight) and in `UnitFlag`; (2) what
grounding does to each, over land and over water, in `f4x-battle`; (3) the AI's and the screen's reading of
the flag; (4) tests: class 2's checker (`may_stand` in `testutil/check.rs`) refuses a grounded flier on a
square it cannot enter, and class 13 shows the crash and the floater held aloft.

**905. Signs and bounds.** Asked for by the user, 5 December 2026 (task 866 found the cases: open questions of
`docs/f4x-battle-test-design.md`). A spell command's mana (`u32`) becomes `mana as i32` in `check_unit_cast` and in
core's check of a wizard's cast, so 2^31 or more wraps negative and is refused as too little instead of too
expensive; `pay_for_spell` subtracts from `BattleCaster::skill_left` (`i32`) without a check, safe only because
every caller asks `affordable()` first. Work, one crate at a time, `f4x-battle` first:
(1) amounts and counts the rules keep at 0 or above (a wizard's skill and reserve, ammunition, charges, figures)
become unsigned, spent with `checked_sub` (a failed spend is a refusal, never a wrap or a panic); differences
(modifiers, damage less blocks, pluses to hit) stay signed;
(2) `clippy::cast_sign_loss` and `clippy::cast_possible_wrap` on for the crate (135 casts in `f4x-battle`, about
1100 in the workspace, 5 December 2026), each cast that crosses a sign or a width made `try_from` with a stated
outcome, or kept with a comment saying why it cannot wrap;
(3) the save checks (`check_shape`) refuse a negative amount where one is still signed;
(4) tests: class 1 refuses the out-of-range spend with the right reason, class 5's fuzz keeps the extremes, and
the crate's normal run stays as fast. Behaviour must not move otherwise: equal drift pins and soak saves.

**906. The AI behind a seat.** Asked for by the user, 5 December 2026: the game may one day run as a server with
the computer players as clients, so the AI must use only a client's interface now, and regressions are shut off
by the types and a lint rather than tested for. The plan, the inventory of what the AI reaches today and the
guard are in `docs/f4x-ai-test-design.md`, "The boundary comes first". In short: a `Seat` in `f4x-master` (the
player's `PlayerView`, `send(Command)`, what the player's screen shows of the turn) that `Controller` hands the
AI instead of `&mut Game`; the queries the AI asks the game move into `PlayerView` and answer from what the
player knows; each AI keeps its own memory; `notice` gets only the player's events; the host keeps the vision cache and the refused-order log. Before the work (done): the AI
drift pins (class 10 of that plan, `tests/it/c10_drift.rs`), so that a rerouting step shows it moves nothing; a step that narrows what
the AI knows refreshes them and is measured by `soak-versus` against a reference forked before the work. Done: every
command of the AI goes through `gateway::send`, and `crates/f4x-ai/clippy.toml` refuses `Game::apply` elsewhere (the
drift pins did not move). Done: the AI's functions take `&mut Seat`, the seat keeps the vision and budget
caches (`kept_turn`, `kept_budget`), and the lint refuses `Seat::game_mut` too, with the exceptions listed in
`gateway.rs` (the pins did not move). Done: the tax and power-split probes are questions of the view
(`PlayerView::budget_at_tax`, `income_at_split`; the pins did not move). Done: one AI, one player: each AI keeps
its own memory and answers only for its own player, when the master asks it (`answer_proposals`, `settle` and
the shared `Diplomats` table are gone). Done: what a player knows of the others is defined, with the user
(`docs/player-knowledge.md`): the methods of `PlayerView` the Astrologer, History, Mirror, Diplomat list and Trade
lists of the client draw from. Done: the AI's opinions, trade, statecraft, stance, talk, bargains and calls to war read through its view (`crates/f4x-ai/src/known.rs`); judging another's answer, it judges by what it knows itself. Still to move: the war plans' counts of units out of sight and the paths, then `Seat`'s `Deref`. At the end the same file disallows `World` and `Game` too. The battle AI is task 907; until then
its module (`src/battle/`) and `assault.rs`'s battle loop are left out of the lint.

**907. The battle AI behind a side.** Asked for by the user, 5 December 2026, split out of task 906. Today
the AI plays battles for both sides: core calls `battle::cast::next_command(&World)` as the scripted player of
every side without a brain (`set_battle_ai`); `assault.rs` asks `Game::next_battle_command` (which takes the
game mutably to run the battle brains) and sends each command, and `Ai::send` sends a `Command::Battle` under
the name of whichever side's command it is (`command_actor`), the defender's too. Instead: the host drives a
battle and asks each side's controller (or the scripted player, for a side nobody plays) for that side's
commands; the battle AI takes the battle as its side sees it, and a seat sends battle commands only as its own
player. The battle drift pins (`f4x-battle` class 12) and the AI drift pins (`f4x-ai` class 10) show whether
a rerouting step moves the play.

**909. The console as the human's UI and a cheat sheet.** Asked for by the user, 5 December 2026. The console
(`crates/f4x-console`, `docs/console.md`) has two purposes, and nothing else:
- **The human player's UI.** Its player commands (`legal`) are the human's, sent as the client's own buttons send
  them: through the human's `Seat` (task 906), in the host's turn flow. `end` is the End Turn button.
- **Cheats.** They write the game directly; they are no player's action.

Today the console is a host of its own: `end` runs the rest of the round with `f4x_ai::play_round`, the other
wizards pass (although `end`'s help says they play), and the race players get AIs made for that one round, so they
forget their memory and plans every round. In the client, the backquote console's `end` bypasses the client's
master state, its AIs and the human's answers to attacks.

The work:
1. **One host.** What the client does around its game (the human's seat, an `Ai` for every other computer player
   kept across the rounds, the master and its saved state, the plans saved and recalled, the attacks held for the
   human) moves into a host that the client and `f4x-tools console` (headless) share. The console sends its player
   commands through it and never runs a round itself; `end` asks the host to end the human's turn. The headless
   console's games then play as the client's do, rival wizards included.
2. **Cheats.** A cheat that affects a player names it; without one, it is the game's human (`World::human`), not
   a setting of the console. `as <player>` moves the human's seat to that player (`World::set_human` and the
   host's seats): from then on the host's AI plays the player left behind. The override mode's bypass that lets
   player commands order another player's units goes (`bypassed`): playing another wizard is `as`, changing its
   things is a cheat.
3. **The console's tests** run their games through the shared host.

**910. Units are traded by kind and level.** Decided by the user, 5 December 2026 (found in task 906, while
settling what the AI may know of another's units). Today a trade names a unit by its creation number
(`Goods::unit`, a `Serial`): the Trade list shows each of the giver's units in its cities, and the unit
appears in the receiver's city closest to where it stood (`trade::delivery_square`, `docs/diplomacy.md` section 9).
The rule instead:
1. **What the partner sees:** each kind and level of unit once ("level 1 spearmen", however many the giver
   has), never where they stand. A deal names a kind and a level, not a unit.
2. **Who picks the unit:** when the trade goes through, the giver chooses which of its units of that kind and
   level goes. It may send the last defender of a city if it wants to. The human picks in a dialog; the AI picks
   by its own rules (`will_give` and the choice of the unit, `docs/diplomacy.md` section 9.2).
3. **Where it arrives:** the receiver's summoning circle, so the receiver does not learn where it came from.
Heroes are not covered by this decision and stay as they are. Update `docs/diplomacy.md`, `docs/player-knowledge.md`
(the Trade list) and the client's Trade screen; the AI asks for a kind and level, and guesses no
last-defender check of the other's units (already so since task 906).
