# f4x-battle: test design

`f4x-battle` is the tactical battle: a self-contained record (`Battle`) built from the units that meet, played
through `Battle::apply(BattleCommand)` (13 commands, refusals as `BattleError`) and, for spells, through
`Battle::apply_spell(&Cast, &CastWorld)` after `check_aim` (refusals as `SpellError`, the world's facts handed in
through the `AimWorld` trait and the `CastWorld` struct). Around it: the dice and the attack resolution (`attack`,
`resistance`, `special`, `weapon`), the unit's numbers (`unit`, `unit/stats`, `field_bonus`, `lasting`), the
field (`map`, `map/layout`: the original's generator, the walls, the ships, the deployment), the battle magic
(`battlemagic`: aims, fields, vortices, unit casts, the demon), the end of a fight (`check_winner`, `spoils`,
`undead`), the save checks (`load`), the list of legal commands (`legal_command`). It reads `f4x-def` and nothing else; `f4x-core` builds battles from the world and writes them
back (`docs/design.md` section 2). Its tests also read `ron` (the save's format) and `hecs` (the entity an
item charge names), as dev-dependencies.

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
- **What the game tells a battle (task 940).** `AimWorld` and `CastWorld` are gone: the battle holds the summoning
  circles, Evil Omens, the illusion rule, the wizards' globals and spell books itself (handed over with the facts of
  task 938). The tests set these through one helper in `testutil`, `StubWorld`, which only installs fields into the
  battle (`StubWorld::install`: the units' sources, circles, globals, a confirmation); it holds no rule. The write-back of what a spell did to an overland unit (undead, mutated, a spell taken off) is tested in core
  and the console (tasks 944 to 946); here the battle's own side of it, the outcome.
- **No AI.** The players of the tests are two drivers in `testutil`: `random_play(battle, seed)`, which picks a
  command from `legal_commands` (and, with a wizard, a spell from the stub's list of legal casts) with its own
  seeded generator, and `scripted(battle, commands)`. The battle AI (`f4x-ai`) is not a dependency.
- **Shipped content only**, read through `f4x_def::testdir`; units and spells by number with the alias as a comment;
  no hand-built rule set; no number of the rules (a die, a limit, a cost) typed into a test (`docs/testing.md`).
  A test that needs a damaged content (a missing spell for `check_spells`) copies the shipped content into a test
  folder and changes one row through its type, as `f4x-newgame` does.
- **What belongs elsewhere.** Building a battle from the world, the write-back (wounds, deaths, items, conquest),
  the wizard's mana and the save that ties a battle to the world's entities: core (class 9, battle). Win rates and
  whether the ratings rank units well: the duel harness (`docs/duel.md`), never a test. The battle screen: the client.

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
decision (`reachable` returns a `HashMap`), a float in a decision (`strength`, `failure_chance` are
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

`attack.rs`, `special.rs` and `f4x-def`'s `rules/resistance.rs` (the dice of resistance and dispelling, which the overland spells roll too) are the rules of the fight as numbers (`docs/combat.md` section 2). The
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
`46`, `UnitId::new(169)` (demon), the help topics of the battle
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
- Test a unit's rating or the battle AI's choices against expected numbers (`docs/testing.md`, memory "no tests on unit
  ratings").
- Assert the wording of a message: a refusal is matched by its variant and its key.

## The suite

`crates/f4x-battle/tests/it/`, one test program:

| Module | Class | Holds |
|---|---|---|
| `support.rs` | | the matrix's cut and the played battles (the matrix itself is `f4x_battle::testutil::matrix`, shared with `f4x-ai`'s class 5), the case loader, `StubWorld`, the damaged-content copy |
| `c1_refusal.rs` | 1 | a situation per `BattleError` and `SpellError`, before and after compared |
| `c2_invariant.rs` | 2 | the checker's negative tests; the checker over the random plays |
| `c3_event.rs` | 3 | events against the change of state |
| `c4_legal.rs` | 4 | `legal_commands` against `apply` |
| `c5_input.rs` | 5 | termination, the command fuzz, extreme units |
| `c6_persist.rs` | 6 | determinism, round trips at every step, the load checks, the generator's resume |
| `c7_dice.rs` | 7 | thresholds with scripted rolls, distribution, conservation, monotonicity, the exchange |
| `c8_coupling.rs` | 8 | the numbers and keys the crate names |
| `c9_field.rs` | 9 | field properties, paths |
| `c9_facts.rs` | 9 | a battle built from handmade `BattleFacts` (task 938): squares, ground, city enchantments, wizards, who stays out at sea |
| `c10_magic.rs` | 10 | every battle spell, Counter Magic, ward, vortices, unit casts |
| `c11_end.rs` | 11 | winner, spoils, revival, the end of merged, lent and bound units |
| `c12_drift.rs` | 12 | the pinned digests |
| `c14_cast.rs` | 14 | the wizard's casts inside the battle: the spell list and prices, payment from the battle's reserve, Counter Magic, Chaos Channels, a Dispel with the overland spells of the facts (tasks 940, 945, 946) |
| `c13_battle.rs`, `c13_attack.rs`, `c13_casting.rs`, `c13_fields.rs`, `c13_map.rs`, `c13_wall.rs` | 13 | the old suite's examples of one rule each, less those classes 1 to 12 replace (the table below), on the helpers of `testutil` (the old helpers are gone; its battles have rich wizards, and a test that needs another sets its own) |

In `src`, inline tests stay only for private helpers no public call reaches (the layout's internals, the mud and
the diagonal cost of one step), each a property. The checker, the drivers and the stub are in `src/testutil.rs`
behind the `testutil` feature, so core and the duel harness use them: the duel's own checks (`docs/duel.md`, "What
it checks") become part of the checker.

The pinned digests use the pin check of `f4x_def::testdir::pin` (moved there from `f4x-core`'s testutil, unchanged,
so that this crate, core and master share it); `scripts/refresh_records.sh` refreshes the battle's pins with the
others.

### The old tests and their successors

The old suite (182 tests, kept in `reference/f4x-battle-before-test-rebuild/`) was removed first; what no class
replaces came back as class 13 or inline, by the same names:

| Old test | Successor |
|---|---|
| the 37 kept of `tests/it/battle.rs` | `tests/it/c13_battle.rs`, same names |
| the 8 kept of `tests/it/casting.rs` | `tests/it/c13_casting.rs`, same names |
| the 21 kept of `tests/it/fields.rs` | `tests/it/c13_fields.rs`, same names |
| the 13 kept of `tests/it/wall.rs` | `tests/it/c13_wall.rs`, same names |
| the 25 kept of `src/attack/tests.rs` | `tests/it/c13_attack.rs`, same names |
| the 15 kept of `src/map/tests.rs` | `tests/it/c13_map.rs`, same names |
| the 2 of `src/battle/content_ref.rs` | kept inline, same names (private internals) |
| the 1 of `src/battlemagic/spell.rs` | kept inline, same names (private internals) |
| the 21 of `src/map/layout.rs` | kept inline, same names (private internals) |
| `tests/it/battle.rs` `the_start_of_the_first_turn_tells_what_it_did` | c3, same name |
| `tests/it/battle.rs` `units_walk_within_their_moves_and_not_through_others` | c9 `every_unit_reaches_the_squares_its_moves_pay_for_...` |
| `tests/it/battle.rs` `bad_orders_are_refused` | c1 (every refusal, before and after compared) |
| `tests/it/battle.rs` `killing_the_last_enemy_wins_and_ends_the_battle` | c2 (winner) and c3 (ended) over the matrix |
| `tests/it/battle.rs` `a_battle_replays_exactly_from_the_same_seed` | c6 (determinism) |
| `tests/it/battle.rs` `obstacles_shape_where_units_can_go` | c9 `every_unit_reaches_the_squares_its_moves_pay_for_...` |
| `tests/it/battle.rs` `a_side_with_only_merged_units_loses_and_they_get_away_whole` | c11 `merged_and_lent_units_at_an_end_made_by_hand_are_settled_too` |
| `tests/it/battle.rs` `merged_units_of_the_winner_come_up_when_the_battle_is_won` | c11 `merged_and_lent_units_at_an_end_made_by_hand_are_settled_too` |
| `tests/it/battle.rs` `teleporting_units_go_anywhere_free_for_one_move` | c9 (a teleporter's squares are every free one) |
| `tests/it/battle.rs` `a_node_stops_spells_of_other_realms_but_not_its_own` | c10 `a_node_stops_the_spells_of_other_realms_...` |
| `tests/it/battle.rs` `the_legal_commands_are_exactly_what_apply_accepts` | c4 |
| `tests/it/battle.rs` `a_stalemate_ends_at_the_turn_limit_in_the_defenders_favour` | c3 (the turn limit: `Exhausted`, `Ended`) |
| `tests/it/battle.rs` `scripted_battles_always_finish` | c5 `every_random_play_of_the_matrix_ends_by_the_turn_limit` |
| `tests/it/battle.rs` `the_stronger_side_usually_wins` | none: an outcome of balance, not a rule (the duels report it, `docs/duel.md`) |
| `tests/it/battle.rs` `counter_magic_resists_by_its_strength_and_loses_some_per_attempt` | c10 `counter_magic_stops_spells_as_often_as_its_dispel_says_and_drains_by_the_rule` |
| `tests/it/battle.rs` `a_large_shield_turns_missiles_but_not_blows` | c7 `a_large_shield_counts_against_shots_and_not_against_blows` |
| `tests/it/fields.rs` `a_bound_unit_fights_for_the_caster_and_goes_home_when_the_battle_ends` | c10 (a turned unit is on the caster's side) and c11 (lent units go home) |
| `tests/it/fields.rs` `a_creature_still_bound_when_the_battle_ends_is_destroyed` | c3 (creature binding at the end) and c11 |
| `tests/it/wall.rs` `the_legal_commands_cover_walls_crushers_and_darkness` | c4 (the matrix has walled, fortress, flying and darkened cities) |
| `src/resistance.rs` `the_failure_is_the_margin_by_which_the_roll_beat_the_resistance` | c7 `a_resistance_check_fails_by_what_the_roll_beats_the_resistance` |
| `src/rng.rs` `a_roll_stays_in_range_and_a_bad_n_rolls_one` | c5 and c7 (every roll of the random plays; the dice thresholds) |
| `src/rng.rs` `the_same_seed_gives_the_same_stream` | c6 `the_generator_resumes_its_stream_from_its_seed_and_draws` |
| `src/rng.rs` `draws_are_counted_and_a_resumed_stream_continues_where_it_stopped` | c6 `the_generator_resumes_...` and `bytes_drawn_...` (finding 6) |
| `src/rng.rs` `a_roll_stays_in_range_and_a_clone_replays_the_same_values` | c6 (determinism, a save at any point) |
| `src/side.rs` `the_other_side_is_the_opposite_and_the_indexes_differ` | none: every class plays both sides |
| `src/attack/tests.rs` `the_dice_succeed_as_often_as_the_die_of_the_rules_says` | c7 `over_many_rolls_the_battle_dice_hit_at_the_rate_of_the_rule` |
| `src/attack/tests.rs` `defense_blocks_hits` | c7 `a_shield_blocks_from_the_face_the_rule_names_for_every_plus` |
| `src/attack/tests.rs` `damage_goes_to_the_front_figure_and_overflows_to_the_next` | c7 `every_blow_of_every_shipped_unit_spends_its_damage_front_figure_first_...` |
| `src/attack/tests.rs` `damage_never_exceeds_what_the_defender_has` | c7 (conservation; the extremes) |
| `src/attack/tests.rs` `the_same_seed_gives_the_same_battle` | c6 (determinism) |
| `src/attack/tests.rs` `the_defender_strikes_back_before_an_ordinary_attacker_swings` | c7 `a_first_strike_that_kills_takes_no_reply_and_one_without_it_is_answered` |
| `src/attack/tests.rs` `first_strike_lets_the_attacker_hit_before_the_reply` | c7 `a_first_strike_that_kills_takes_no_reply_...` |
| `src/attack/tests.rs` `righteousness_and_bonuses_change_the_defense_a_bolt_meets` | inline in `src/attack.rs`, same name (a private step) |
| `src/attack/tests.rs` `doom_damage_hits_with_every_die_and_meets_no_defence` | c7 `doom_damage_rolls_no_die_and_lands_in_full` |
| `src/attack/tests.rs` `berserk_leaves_no_defense_whatever_the_bonuses` | inline in `src/attack.rs`, same name (a private step) |
| `src/attack/tests.rs` `fear_is_rolled_once_and_kept_for_the_second_blow` | inline in `src/attack.rs`, same name (a private step) |
| `src/map/tests.rs` `reach_follows_move_points_diagonals_and_obstacles` | c9 `every_unit_reaches_the_squares_its_moves_pay_for_...` |
| `src/map/tests.rs` `rough_ground_costs_more_and_a_last_move_may_overrun` | c9 `every_unit_reaches_the_squares_its_moves_pay_for_...` |
| `src/map/tests.rs` `the_original_battlefield_shuts_every_square_outside_the_original_band_and_nothing_else` | c9 `the_playable_squares_are_the_original_band_or_the_whole_field_...` |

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
| 1 | `apply`, `Attack` into a city behind a Wall of Fire: when the burn killed the attacker, the command returned before `check_winner`; if it was the side's last unit, the battle had no winner until the next command | 2, 3 | `c13_wall::a_last_attacker_burned_to_death_at_a_wall_of_fire_ends_the_battle_at_once` | fixed: the command goes on to the winner check |
| 2 | `Battle::new` began the first turn and dropped its events (`let _ =`): a wounded regenerating attacker healed at the start with nothing told; and it began the turn before the game had set up the wizards, settings and fields | 3 | `c3_event::the_start_of_the_first_turn_tells_what_it_did` | fixed: `Battle::new` only builds; `Battle::start` begins the first turn and returns its events; core calls it once the battle is set up and tells them after `BattleStarted` |
| 3 | Found with 2: a battle won as it begins (a side with no one to fight, such as a lone ship on land) was never written back after `BeginBattle`, so it stayed open and blocked every later fight | 11 | `f4x-core` `c9_battle::a_side_with_no_one_to_fight_loses_as_the_battle_begins_and_nothing_is_left_open` | fixed: `start_battle` writes back a battle that is over at the start |

Found while building the suite (5 December 2026):

| # | Hole | Class | Test | Outcome |
|---|------|-------|------|---------|
| 4 | `check_winner` destroys the units of a side that has only units lent by Confusion left, and creatures still bound at the end, without telling: no `UnitDied` for them | 3 | `c3_event::a_side_left_with_only_units_lent_to_the_enemy_loses_them_with_a_death_for_each`, `a_creature_still_bound_at_the_end_is_destroyed_with_a_death` | fixed: `check_winner` tells a `UnitDied` for each, before `Exhausted` and `Ended` |
| 5 | The towers of a Flying Fortress could be entered: `shut_by_walls` asked about the fortress before the towers | 2, 9 | `c9_field::the_towers_of_a_wall_are_shut_to_every_unit_at_a_flying_fortress_too` | fixed: the towers are shut first, at every city |
| 6 | `GameRng::fill_bytes` counted one draw however many values it used: a generator that had filled more than 8 bytes resumed elsewhere (nothing fills bytes today) | 6 | `c6_persist::bytes_drawn_from_the_generator_count_as_the_values_they_used` | fixed: the bytes are made of the generator's own counted values (the same bytes as before) |
| 7 | `Combatant::strength_against` panicked on a negative strength (`clamp` with its upper end below the lower); play never gives one, as strengths floor at 0 | 7 | `c7_dice::blows_at_the_ends_of_their_numbers_keep_the_damage_in_bounds` | fixed: the dice lost are clamped to the strength, or to nothing |
| 8 | A unit still taken by Possession when its taker won went home standing to the loser; the original (ReMoM `End_Of_Combat`) destroys a unit taken by Possession or Creature Binding when its taker wins, and sends it home when its taker loses | 11 | `c11_end::merged_and_lent_units_at_an_end_made_by_hand_are_settled_too` | aligned with the original, as the user decided |
| 9 | `BattleError::OutOfRange` was never raised (no command has a range) | 1 | `c1_refusal` (every variant reached or named) | removed with its sentence, as the user decided |

Class 6's round trip also saves a battle with every setting changed: `#[serde(default)]` only fills in a value
missing from the file, so the values are kept today, and the test keeps it so.

### The mutation pass (5 December 2026)

cargo-mutants 27.1.0 on the files of step 7 of the order of work (`attack.rs`, `resistance.rs`, `special.rs`,
`battle.rs` `apply` and `check_winner`, `map.rs` `reachable_as`, `battle/spoils.rs`, `battlemagic/aim.rs`), with
the normal run: 643 mutants in two hours. 450 were caught, 30 timed out (a battle that no longer ends, which the
test run stops, so they count as caught), 37 did not build, and **126 were missed**. Each missed one was read and
put in one of three groups below. The missed ones were then run again against the new tests, twice, until only
those of the last group were left (22, then 21 once one more case was added).

**Holes, closed by new tests:**

| Where | What no test held | Test |
|---|---|---|
| `aim.rs` `check_aim`, `can_animate`, `can_raise`; `f4x-def` `unit_only_refusal` | 23 of the 25 reasons an aim is refused for were reached by no test (only `NotEnemyUnit` and `NotYourUnit`), and nothing checked that the aims beside a refusal are taken | `c1_refusal`: a case for each reason (side full for Raise and Animate Dead, Warp Wood with no arrows, a blessing on an undead raised overland or in the battle, ...); `every_reason_an_aim_is_refused_for_is_reached` (reads the reasons `aim.rs` and `stacking.rs` name); `the_aims_beside_the_refusals_are_taken`; `a_web_on_a_unit_held_by_one_is_refused_and_one_broken_may_be_cast_again` |
| `attack.rs` `process_attack`, `Damage` sums | Power Drain (the range, a touchable target, a hurt one, a failed resistance, and over an exchange); the healing of life stolen over an exchange | `c7_dice::power_drain_takes_mana_in_the_rules_range_only_from_a_touchable_hurt_target_that_fails`, `the_mana_a_power_drain_takes_over_an_exchange_is_what_its_blows_took`, `life_stolen_over_a_hasted_exchange_heals_the_thief_by_what_the_exchange_reports` |
| `attack.rs` immolation | that it is chaos fire (a fire-immune defender takes none) and a shot (a large shield counts) | `c7_dice::immolation_is_chaos_fire_that_a_fire_immune_defender_shrugs_off`, `a_large_shield_counts_against_immolation_as_against_any_shot` |
| `attack.rs` gazes, fear | that a gaze's penalty lowers the resistance; that a figure no face frightens still strikes back | `c7_dice::a_gaze_penalty_makes_a_resistance_that_would_hold_fail`, `a_defender_no_face_can_frighten_strikes_back_with_every_figure` |
| `attack.rs` Create Undead, `heal_by` | that what is drained is no more than what is dealt beside what the touches destroy; that healing stops at the figures the unit began with and only overflow adds hit points | `c7_dice::a_creator_of_undead_drains_...`, `healing_brings_figures_back_up_to_full_and_only_overflow_adds_hit_points` |
| `attack.rs` `luck_against`, `spell_attack` | Lucky against spells; a bolt carrying the caster's touches; a spell of no strength rolling dice | `c7_dice::a_lucky_defender_makes_a_spell_need_the_face_its_rule_names`, `a_bolt_carries_no_touch_and_a_spell_of_no_strength_rolls_nothing` |
| `attack.rs` `melee_exchange` | a defender killed by the thrown attack gazing back, or frightening the attacker, with or without first strike and haste | `c7_dice::a_defender_killed_by_the_thrown_attack_gazes_back_no_more_and_nothing_more_is_rolled` |
| `spoils.rs` | the fame a fallen hero costs by its level; the revival of a slain regenerating unit | `c11_end::a_fallen_hero_costs_its_owner_fame_by_its_level_and_another_fallen_unit_nothing_more`, `a_slain_regenerating_unit_of_the_winner_comes_back_and_a_drained_or_lost_one_does_not` |
| `battle.rs` `check_winner` | a side with only some units lent keeps them | `c11_end::a_side_with_only_some_units_lent_keeps_them_and_fights_on` |
| `battle.rs` `apply`, `burn` | a walker that lives through a Wall of Fire walks on; one that dies is told walking up to it, and one that dies on its first step is told no walk; the wall burns every figure; a thrower has no shot at a wall | `c13_wall::a_walker_that_lives_through_a_wall_of_fire_walks_on_and_one_that_dies_stops_before_it`, `a_wall_of_fire_burns_every_figure_of_a_walker_not_one`; `c1_refusal` "a thrower's shot at a wall" |
| `map.rs` | the jump between decks in any direction but one, and no jump where the square between is a deck | `c13_map::a_walker_jumps_to_a_deck_two_squares_off_in_every_direction_and_back` |
| `resistance.rs` `failure_chance` | the function itself (the test asked the rules' own) | `c7_dice::a_resistance_check_fails_by_what_the_roll_beats_the_resistance` asks it |

**Dead code, removed:** `SpecialAttacks::is_none` (nothing called it); `AimWorld::summon_point` and the default of
`summon_circles` (both worlds give their own circles); `BattleMap::reachable` (only tests called it; they call
`reachable_as`, as the battle does).

**Missed and left: they change nothing a battle can show** (21):

- guards on a side with no figures left (`figures > 0` made `>= 0`, `&&` made `||`) where what follows does
  nothing to no figures and rolls no die (`process_attack` 339 and 454, `spell_attack` 535, `melee_exchange` 606,
  635 three times, 651);
- `heal_by`'s `balance > 0` and `figures_max > 0` made `>=` (the branch taken adds nothing either way);
- `Damage::all_gone` and `all_drained` clearing a field that `kill_figure` and `unblockable` leave clear;
- in `reachable_as`: a stale queue entry skipped or not (568), the neighbours walked in mirrored order (576),
  and the jump's guard against fliers and non-decks (607: a flier crosses the water for the same moves; a walker
  stands on no water square to jump from);
- `aim.rs` line 98: a `Damage { all: true }` spell limited to some realms, refused when it has nothing to hit.
  No shipped spell is one, so it is reachable only with a changed content.

**Also fixed on the way:** core's restore of a saved battle checked the spells after binding the units; it now
checks the spells and the save's shape first. Binding never failed on an unknown spell, so no test failed before.
`f4x-core` `c9_battle::a_saved_battle_that_names_a_spell_the_content_lacks_is_refused_as_such` holds the refusal.

## Open questions

- Which invariants of class 2 the rules really demand: the list is a start, to be checked against
  `docs/combat.md` as the checker is written; a rule the docs do not state is asked, not made up. Decided: a
  square is open or closed as the battle answers (class 2); a merged unit's square blocks nobody.
- A flier webbed over water is grounded where it hovers and stands on water: task 904 (flying split from
  floating). The checker accepts it until then.
- A cast with mana of 2^31 or more (`mana as i32`, in `check_unit_cast` and in core's check of a wizard's cast)
  wraps to a negative pool and is refused with `TooLittle` instead of `TooExpensive` (the fuzz of class 5 found
  it). The stub driver checks a wizard's cast as core does, wrap included. Task 905.
- `pay_for_spell` accepts a caster whose skill went negative; nothing gives one today. Task 905.
- `power` and `strength` (the stat formula) are leaving the code (tasks 868, 871): no test is written for them
  here.
