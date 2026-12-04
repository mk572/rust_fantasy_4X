# f4x-battle: test design

`f4x-battle` is the tactical battle: a self-contained record (`Battle`) built from the units that meet, played
through `Battle::apply(BattleCommand)` (13 commands, refusals as `BattleError`) and, for spells, through
`Battle::apply_spell(&Cast, &CastWorld)` after `check_aim` (refusals as `SpellError`, the world's facts handed in
through the `AimWorld` and `CastWorld` traits). Around it: the dice and the attack resolution (`attack`,
`resistance`, `special`, `weapon`), the unit's numbers (`unit`, `unit/stats`, `field_bonus`, `lasting`), the
field (`map`, `map/layout`: the original's generator, the walls, the ships, the deployment), the battle magic
(`battlemagic`: aims, fields, vortices, unit casts, the demon), the end of a fight (`check_winner`, `spoils`,
`undead`), the save checks (`load`), the list of legal commands (`legal_command`) and the measure of a unit's
strength (`power`). It reads `f4x-def` and nothing else; `f4x-core` builds battles from the world and writes them
back (`docs/design.md` section 2).

This document says what the crate's tests must guard, from the ways a battle can go wrong. It is written from the
code and the rules (`docs/combat.md`), not from the tests there are today. The way of working is the one of
`docs/f4x-core-test-design.md`: a test comes only for a need this document names.

## Why a battle needs its own kind of testing

A battle is where most of the game's randomness and most of its rules meet: every unit, ability, spell, wall and
field spell can be in one fight with any other. A mistake is seldom a panic. It is a unit that takes one hit too
many, a defence that blocks on a 7 instead of an 8, a Wall of Fire that burns a flier, a battle that ends a command
late, a field spell that stacks twice, a saved battle that resumes with another die. Played by the AI a thousand
times, such a battle still ends and still looks right. So the tests guard four things above the examples:

- **properties over every unit and every situation**, not one fight on one seed;
- **an independent checker** of a battle's state, run after every command of many played battles;
- **the dice as a rule**: the to-hit and the block thresholds, exactly, with chosen rolls;
- **the contracts other crates lean on**: `legal_commands` agrees with `apply`, the events tell what happened,
  a refused command changes nothing, a saved battle goes on the same.

## What the crate's tests can and cannot use

- **No world.** The crate sits below core; its tests have no `World`, no `new_game`, no overland units. A battle is
  built from the shipped content: `testutil::unit_as(number, side)` (the unit from its definition, as
  `BattleUnit::from_def` makes it), `open_map()`, the generated fields of `map/layout`, `Battle::new` and `Battle::start`. Core
  already checks that a unit and a battle it builds equal the ones built here; that test stays in core.
- **A stub world for spells.** `apply_spell` and `check_aim` ask the world through `AimWorld` and `CastWorld`. The
  tests use one stub in `testutil` (`StubWorld`) whose answers are fields a test sets (a unit's source kind, a
  summoning circle, a global the caster keeps, the illusion rule, a confirmation). It holds no rule of its own: it
  answers questions, the battle decides. What the real world answers is core's test. Whatever a spell does
  overland (Animate Dead, Raise Dead, Chaos Channels, Call Chaos, the overland part of Dispel) is tested in core
  or in the integration tests, never here; here only what the battle decides about them (decided 4 December
  2026).
- **No AI.** The players of the tests are two drivers in `testutil`: `random_play(battle, seed)`, which picks a
  command from `legal_commands` (and, with a wizard, a spell from the stub's list of legal casts) with its own
  seeded generator, and `scripted(battle, commands)`. The battle AI (`f4x-ai`) is not a dependency.
- **Shipped content only**, read through `f4x_def::testdir`; units and spells by number with the alias as a comment;
  no hand-built rule set; no number of the rules (a die, a limit, a cost) typed into a test (`docs/testing.md`).
  A test that needs a damaged content (a missing spell for `check_spells`) copies the shipped content into a test
  folder and changes one row through its type, as `f4x-newgame` does.
- **What belongs elsewhere.** Building a battle from the world, the write-back (wounds, deaths, items, conquest),
  the wizard's mana and the save that ties a battle to the world's entities: core (class 9, battle). Win rates and
  whether `power` ranks units well: the duel harness (`docs/duel.md`), never a test. The battle screen: the client.

## The battle matrix

A *case* is `(units, field, magic, settings, seed)`:

- **units**: every shipped unit at least once on each side, in a stack of one and a full stack (the side limit
  read from the battle, `max_side`); a set of chosen mixes by need (fliers against walkers, ranged against melee,
  wall crushers, casters, heroes, undead, units with gaze and touch attacks, teleporters, merging units,
  regenerators, the demon summoner); wounded units (front damage, lost figures) and units at full strength;
- **field**: open ground; the field the generator makes for each overland terrain (`layout::generate` over every
  `Set`); a city without walls, with walls, with each wall spell (Stone, Fire, Darkness), breached; a node of each
  realm (aura and site); a sea fight on ships and on island decks; the flying fortress;
- **magic**: no wizard; a wizard on one side; on both; the field spells and global enchantments of the content one
  at a time; Counter Magic and a Spell Ward up;
- **settings**: the default, and each battle setting at each of its values one at a time (`melee_vs_fliers`,
  `walls_cover_city`, `death_immunity_exceptions`, `magic_immunity_exceptions`, `max_battle_side`, the turn
  limit), never the full product;
- **seed**: a spread of seeds, `0` and `u64::MAX` among them.

The normal run takes a cut (`f4x_def::testdir::spread` and `sample`): every unit once, every field and magic
variant with two seeds, the settings at their ends and default. The deep run (`F4X_DEEP=1`) takes every unit
against every unit class, every field, every seed of the spread. `F4X_BATTLES=N` plays N more random cases and
prints the case of a failure as the arguments to repeat it.

## The failure classes (objectives)

### 1. A refused command changes the battle

`apply` returns `Err(BattleError)` and the battle must be exactly as before: no move spent, no unit moved, no
die drawn (`rng.draws()` the same), no flag set (`attacked`, `cast_this_turn`, `merged_this_turn`). The ways it
fails: a check that comes after a side effect (a Wall of Fire burns before a refusal; the moves are spent before
the target is found), a `?` after a change, a refusal reached in the middle of a loop over units.

Guard: for every command and every `BattleError` it can give, a situation that gives it (stale id, a unit of the
other side, a dead or fled or merged unit, no moves, out of reach, not adjacent, already attacked, no ranged
attack, no ammunition, a friend or a dead target, an unseen invisible enemy, no wall, not a wall crusher, the
Wall of Darkness, cannot merge, not merged, the battle over), and the whole `Battle` (`PartialEq`, the draws
included) compared before and after. The same for every `SpellError` of `check_aim` and of the unit casts, with
the stub world. Every variant of `BattleError` and `SpellError` is reached by at least one test or named here as
unreachable, and its `key()` is a key of the shipped text (`f4x-client/content/text`, read as data).

### 2. An accepted command breaks what must always hold

An **independent checker** `battle_problems(&Battle) -> Vec<Problem>` (in `testutil`, public behind the feature so
core and the duel harness call the same one), written from the rules and not from the code under test:

- units are numbered by their place; every unit's side is `Attacker` or `Defender` and its `turned_from` /
  `bound_from` names the other side;
- an active unit stands on a square that the battle says it may enter, asked from the battle and its map, which
  read the settings and the content; the checker knows nothing of what makes a square closed (today the towers
  of a city wall; that is to change), so it holds whatever the rule becomes; no two active units share a
  square; a merged, fled, dead or recalled unit holds no square that blocks another;
- figures between 0 and the definition's (with the lasting spells that change it); front damage below a figure's
  hit points; a dead unit has no figures and an active unit has at least one; hit points, moves, ammunition and
  mana are not negative and not above their maximum (haste counted);
- `winner` is set exactly when a side has no active unit (lent units counted for their owner, merged ones for
  nobody) or the turn is past the limit; once set, no unit of the loser is active and nobody is still lent or
  bound;
- the turn and the active side move only forward; `city_damage` only grows; a wall section that is down stays
  down; the vortices are on the field and as many as were made; each field spell is in `fields` once per side and
  is a field spell of the content; Counter Magic reserves are not negative;
- every spell id the battle holds (fields, enchantments, item charges) is a spell of the rules (as
  `check_spells`), and `check_shape` passes.

It has a **negative test per rule**: a played battle broken on purpose through the public setters (two units put
on one square, a dead unit with figures, a winner set with both sides standing) is found. Guard: the checker runs
after every command of `random_play` over the matrix, and after each step of the scripted tests.

### 3. The events do not tell what happened

The client animates the events, the game writes the overland results from them and the AI learns from them. The
ways it fails: an event missing (a death without `UnitDied`), an event too many, a number in it that is not the
change of the state, events in an order the client cannot play.

Guard: for every accepted command of the random plays, the events are compared with the change of state:

- `Moved`: the path is a chain of neighbouring squares from where the unit stood to where it stands, each one it
  may enter, and the moves it spent are the cost of the path (or all it had left, by the last-step rule);
- `Attacked`, `Shot`, `SpellDamaged`, `FieldStruck`, `WebStruck`, `LifeDrained`: `dealt` and the kills equal the
  hit points and figures the unit lost; `SpellHealed` the hit points it gained;
- `UnitDied` once for each unit that turned dead, and only for those; `Summoned` and `Raised` for each unit that
  joined; `Fled` with every unit of the side gone;
- `TurnStarted` exactly on `EndTurn`, with the new side and turn; `Ended` once, last, with the winner the battle
  holds, and `Exhausted` right before it exactly when the turn limit ended the fight;
- the events after `Ended` are none, and every command after it is `Err(Over)`.

### 4. The list of legal commands disagrees with `apply`

The battle AI and the client both offer what `legal_commands` lists. The ways it fails: a listed command that
`apply` refuses (the AI loops on it), a command `apply` accepts that is not listed (the AI never plays it), a
list that depends on the order of a hash map.

Guard: at every step of the random plays, each listed command is applied to a clone and is accepted; a sample of
the commands *not* listed (every square for `Move` and `Surface`, every enemy for `Attack` and `Shoot`, every wall
cell, every unit id one past the end) is refused; the list is the same on two clones (order included). The list
always holds `EndTurn` and `Flee` while the battle is on, and is empty when it is over.

### 5. A battle does not end, or panics

`apply` takes what an AI, a client or a replay sends. Every battle must end; no command may panic.

Guard:
- **Termination**: every random play over the matrix ends by the turn limit at the latest (the test counts
  `EndTurn`s, not wall-clock time); a side that only ever plays `EndTurn` loses or is given the field; `EndTurn`
  always moves the turn on, whatever is on the field.
- **No panic**: a fuzz of commands built from the whole range of their fields (unit ids to `usize::MAX`, squares off
  the field at every edge and at `i32` ends, vortex indices, a spell of every id with every aim and with mana 0 and
  `u32::MAX`), applied to battles of the matrix at random points: an `Err` or an `Ok`, never a panic
  (`catch_unwind`), and class 1 and 2 hold after each.
- **Extreme units**: a stack at the side limit, a unit with every ability the content has, hit points and
  strengths at the top of what content allows, zero moves, zero ammunition, zero mana.

### 6. The same inputs give another battle, or a saved one goes on differently

The battle has its own `GameRng` (seed and count of draws). The ways it fails: a hash-ordered container walked in a
decision (`reachable` returns a `HashMap`), a float in a decision (`power`, `strength`, `failure_chance` are
`f32`: for display and the AI only, never for the outcome), a draw taken in one branch and not another, a field
the save forgets (`#[serde(skip)]` content, `#[serde(default)]` settings that load as the default instead of the
battle's value), the content not bound again after a load.

Guard:
- the same case and commands give the same events and the same final battle, twice, interleaved with another
  battle, on another thread;
- **round trip at every step**: at random points of the random plays the battle is serialised, read back, bound to
  the content (`bind_units`, the item charges), and both copies are played on with the same commands: same events,
  equal battles. A test shows the comparison can fail (a battle resumed with another seed differs);
- a battle saved with each setting at a non-default value loads with that value;
- the load checks: a battle with one player on both sides, units out of order, an unknown spell number in a field,
  an enchantment or an item charge, a truncated or edited text: a `BattleLoadError` or a parse error, never a panic;
- `GameRng::resume(seed, draws)` continues the stream of a generator that drew `draws` values, for draws at 0,
  small and large.

### 7. The dice and the arithmetic

`attack.rs`, `resistance.rs`, `special.rs` are the rules of the fight as numbers (`docs/combat.md` section 2). The
ways they fail: an off-by-one in a threshold, a bonus applied twice or on the wrong roll, damage that overflows a
figure and is lost instead of passed on, a fresh defence roll missing for the next figure, a rounding of halves,
an overflow at the ends, the exchange order wrong (thrown and breath, first strike, the reply).

Guard, as properties with the numbers read from `battle.ron`:
- **Exact thresholds**: the functions that take `impl Rng` / `&mut dyn RngCore` are fed a scripted generator that
  returns chosen faces; for every to-hit modifier the content can give, the lowest face that hits is the one the
  rule says, and the "a top face always hits" floor holds; the same for blocking and for the resistance die.
- **Distribution**: over a large seeded sample of `GameRng`, the hit rate of a die is within a binomial bound of
  the rule's rate (a check of the generator's use, not of the rule).
- **Conservation**: the damage of an attack is spent on figures front first; the hit points lost equal the damage
  that got through, carried figure to figure; kills equal the figures lost; nothing is lost or made between
  `process_attack` and the unit.
- **Monotonicity**: with the same rolls, more attack never does less damage, more defence never lets more
  through, more resistance never fails more, a bonus to hit never hits less.
- **Special cases as rules**: Doom damage skips both rolls; a unit immune to every damage type of an attack takes
  nothing and the event says `Unharmed` with that type; armour piercing and illusion halve or zero the defence as
  the content says; large shield only against what is not a melee blow; the exchange order with and without first
  strike and negate first strike; a walker against a flier under each value of `melee_vs_fliers`; gaze, touch,
  poison, stoning, death, life drain each with the resistance roll they call for.
- **Extremes**: strengths of 0, negative after penalties, and the highest the content and the lasting spells can
  reach; a figure of 1 hit point; a full stack against one figure.

### 8. The code and the content disagree

The crate names rows of the content by number: `SpellId::new(104)` (doom bolt), `96`, `125`, `5`, `94`, `165`,
`46`, `UnitId::new(169)` (demon), the ability numbers of `power::ABILITY_BONUS`, the help topics of the battle
info lines (`info.rs`), the text keys of `BattleError`, `SpellError` and the info lines, and the eight outcomes of
`ChaosCalled`.

Guard: one coupling test, as `f4x-newgame`'s `c6_coupling`: every number the crate names resolves to the row
whose alias is the one in its comment, every key is in the shipped text, every help topic exists. Where a number can
be replaced by a field of the content (memory "game rules live in f4x-def"), that is the better fix, and the test
then checks the content's own reference. Every battle spell of the content is cast at least once in class 10, and
every unit of the content fights in the matrix (a report lists what no test reaches).

### 9. The field

`map/layout.rs` repeats the original's generator draw for draw; `map.rs` holds the walls, the city, the
deployment and the paths.

Guard:
- **Field properties**, for every overland terrain and city variant over the seeds: the deployment squares of
  each side are free, open and as many as the side limit; every deployment square of a side can reach the
  other side's for a walker (no side shut in), with what may be entered asked from the map and never from the
  shape of the walls or towers; ships and island decks hold their side; the new rows and columns mirror the
  nearest original cell, as `docs/combat.md` section 3 says.
- **Same draws as the original**: the original part of a field is pinned per terrain and seed (class 12). The
  pins come from the generator today; if a field of the original is ever extracted, it replaces them.
- **Paths**: for every unit kind on fields of the matrix, `reachable` is checked against its definition rather
  than a second search: every square listed costs at most the moves the unit has (the last-step rule allowed);
  a path rebuilt from it is a chain of neighbours whose cost is the sum of the entry costs (a diagonal step its
  extra, mud all that is left); no path enters an occupied or blocked square; a square next to a listed one
  that is cheaper to enter is listed too; fliers pay one everywhere; a teleporter's squares are every free one.

### 10. Battle magic

`apply_spell`, `check_aim`, `check_stacking`, the fields, the vortices, the unit casts and the demon. The ways
it fails: a spell accepted on a target it cannot touch (an immune, a merged, an unseen unit, a friend for a
curse), an effect applied twice (stacking), a field spell that does not act at the start of a turn or acts
twice, a dispel that takes the wrong spells, a unit cast that does not pay or does not end the unit's turn, a
summon past the side limit.

Guard: for **every battle spell of the content**, cast by a wizard (and by a unit where the content lets one)
in the situations of the matrix, with the stub world: refused with a `SpellError` (class 1 holding) or accepted,
classes 2 and 3 holding, and its effect as the player sees it, stated from the spell's own `SpellType` in the
content (a damage spell lowers hit points or says immune or resisted; an enchantment is on the target once; a
field spell is in `fields` and acts on the next turn's start; a dispel removes only spells whose roll it wins; a
summon adds a unit on a free square of the caster's side and stops at `max_side`). Counter Magic and a node's
dispel are tested at each strength the content allows, the Spell Ward against every realm. The vortices: made
on a free square, moved once a turn by their owner, never off the field.

### 11. The end of a battle

`check_winner`, `spoils`, `revived`, the undead rules, fleeing, the turn limit, merged and lent units at the end.

Guard, as properties: experience goes only to the winner's survivors that can gain it, and equals the rule's
count of fallen enemies (summoned counted, fled not); the loser's fame change is not above 0 and the winner's
not below; a monster winner gets nothing; a unit regenerates or rises only under the rules for it; a merged unit
of the winner comes up and the loser's slips away; a creature still bound is destroyed; a lent unit returns to its
owner; the turn limit gives the field to the defender with `Exhausted`.

### 12. A change moves the battle without being seen

Guard: seeded random plays of a fixed set of cases, digested (units, map, fields, draws) at checkpoints and
pinned in `crates/f4x-battle/tests/pins/battle_drift.txt`, refreshed with `F4X_REFRESH_PINS=1` as core's pins are.
A change of rules moves them on purpose and the diff names the cases that moved; a test shows a changed seed
fails the comparison. The pins record what the battle does today; they are not a rule.

### 13. Behaviour

What a player sees of one rule, for the cases the content allows and refuses: a walker crossing a Wall of Fire
burns and a flier does not; a wall crusher brings a wall down; a merged unit cannot be hit and comes up with its
turn; Confusion lends a unit; a web holds; haste gives two attacks; a hero's item charge is spent. One action and
its outcome, numbers from the content. Most of what the old suite tested as examples is covered by classes 2, 3, 7
and 10 for every unit and spell; a test here is for an order or an interaction those cannot state.

## What a test here may not do

- Carry a rule of the game: a die, a threshold, a cost, a limit, a strength. It reads it from `battle.ron`, the
  rules or the battle (`max_side`, `rules().turn_limit`).
- Restate the implementation: a checker that recomputes `process_attack` the same way proves nothing. Where the
  only statement of the expected value is the code, a property of the result stays (conservation, monotonicity,
  thresholds at chosen rolls) and the example goes.
- Test `power` or the battle AI's choices against expected numbers (`docs/testing.md`, memory "no tests on unit
  ratings").
- Assert the wording of a message: a refusal is matched by its variant and its key.

## The suite

`crates/f4x-battle/tests/it/`, one test program:

| Module | Class | Holds |
|---|---|---|
| `support.rs` | | the matrix and its cut, the case loader, `StubWorld`, the damaged-content copy |
| `c1_refusal.rs` | 1 | a situation per `BattleError` and `SpellError`, before and after compared |
| `c2_invariant.rs` | 2 | the checker's negative tests; the checker over the random plays |
| `c3_event.rs` | 3 | events against the change of state |
| `c4_legal.rs` | 4 | `legal_commands` against `apply` |
| `c5_input.rs` | 5 | termination, the command fuzz, extreme units |
| `c6_persist.rs` | 6 | determinism, round trips at every step, the load checks, the generator's resume |
| `c7_dice.rs` | 7 | thresholds with scripted rolls, distribution, conservation, monotonicity, the exchange |
| `c8_coupling.rs` | 8 | the numbers and keys the crate names |
| `c9_field.rs` | 9 | field properties, paths |
| `c10_magic.rs` | 10 | every battle spell, Counter Magic, ward, vortices, unit casts |
| `c11_end.rs` | 11 | winner, spoils, revival, the end of merged, lent and bound units |
| `c12_drift.rs` | 12 | the pinned digests |
| `c13_*.rs` | 13 | one module per rule group (walls, merging, confusion, ...) as the need shows |

In `src`, inline tests stay only for private helpers no public call reaches (the layout's internals, the mud and
the diagonal cost of one step), each a property. The checker, the drivers and the stub are in `src/testutil.rs`
behind the `testutil` feature, so core and the duel harness use them: the duel's own checks (`docs/duel.md`, "What
it checks") become part of the checker.

## Order of work

1. `testutil`: the stub world, the two drivers, `battle_problems` with its negative tests.
2. Classes 1, 2, 3 and 4 over the random plays: the contracts everything else relies on.
3. Classes 5 and 6.
4. Class 7 (the dice), then 8 and 9.
5. Class 10, spell by spell from the content; then 11; then 12.
6. Class 13 for what is left; the old tests mapped to their successors (a table here), then removed.
7. A mutation pass on `attack.rs`, `resistance.rs`, `special.rs`, `battle.rs` (`apply`, `check_winner`),
   `map.rs` (`reachable_as`), `spoils.rs` and `battlemagic/aim.rs` (`scripts/test_deep.sh --mutants`), its
   findings below.

The normal run of the whole suite stays under a few seconds with nextest; the deep run and the extra random
battles are for a failure, a release, or the night.

## Findings

Seen while writing this design, each confirmed by a test that failed and fixed with it (4 December 2026):

| # | Hole | Class | Test | Outcome |
|---|------|-------|------|---------|
| 1 | `apply`, `Attack` into a city behind a Wall of Fire: when the burn killed the attacker, the command returned before `check_winner`; if it was the side's last unit, the battle had no winner until the next command | 2, 3 | `wall::a_last_attacker_burned_to_death_at_a_wall_of_fire_ends_the_battle_at_once` | fixed: the command goes on to the winner check |
| 2 | `Battle::new` began the first turn and dropped its events (`let _ =`): a wounded regenerating attacker healed at the start with nothing told; and it began the turn before the game had set up the wizards, settings and fields | 3 | `battle::the_start_of_the_first_turn_tells_what_it_did` | fixed: `Battle::new` only builds; `Battle::start` begins the first turn and returns its events; core calls it once the battle is set up and tells them after `BattleStarted` |
| 3 | Found with 2: a battle won as it begins (a side with no one to fight, such as a lone ship on land) was never written back after `BeginBattle`, so it stayed open and blocked every later fight | 11 | `f4x-core` `c9_battle::a_side_with_no_one_to_fight_loses_as_the_battle_begins_and_nothing_is_left_open` | fixed: `start_battle` writes back a battle that is over at the start |

Class 6's round trip also saves a battle with every setting changed: `#[serde(default)]` only fills in a value
missing from the file, so the values are kept today, and the test keeps it so.

## Open questions

- Which invariants of class 2 the rules really demand: the list is a start, to be checked against
  `docs/combat.md` as the checker is written; a rule the docs do not state is asked, not made up. Decided: a
  square is open or closed as the battle answers (class 2); a merged unit's square blocks nobody.
- Whether `power` and `strength` should move out of the crate (they are the AI's measure, not a rule of the
  fight); until then they are covered only by class 5 (no panic) and class 6 (no float in a decision).
