# f4x-def: test design

`f4x-def` reads setting files from disk (`content/*.ron`, a mod's layer, the player's settings) and offers
static values to the rest of the game: typed tables, ids, fixed-point numbers (`HalfInt`, `QuarterInt`), stat
modifiers, ratings, bit sets. Every other crate stands on it. So its tests guard against the ways such a
module fails; they do not restate what the content says.

The tests are built from the five failure classes below; each test guards one of them.

## The five failure classes (objectives)

### 1. Bad content reaches the game unnoticed

The content is hand-edited and large. Mistakes: a reference to something that does not exist (a unit names a
missing ability, spell, building, race), a repeated or missing number, a value out of range (negative cost,
percent over 100), a contradiction inside the content (a building replaces nothing, a race cannot build what
its list needs, a level path that does not lead anywhere).

Guard: (a) the validator runs over the **shipped** content and finds nothing; (b) for each *rule class* of the
validator one negative test shows that the rule fires (a rule that never fires is a rule that is not there).
A negative test starts from the shipped content and breaks exactly one thing; it never builds a rule set by hand.

### 2. Loading itself fails, or fails badly

A missing or unreadable file, malformed RON, an unknown field, a wrong type, a truncated or empty file, a
file that is not UTF-8, a local override that silently wins or silently loses, an error that does not say
which file / row / field is at fault.

Guard: one test per kind of failure. Assertions are on what the error *identifies* (the file, the key, the
number), never on its exact wording. Loading never panics on any input: every failure is a returned error.

### 3. Content drifts without anyone intending it

The hash guard (`content.sha256`, `content_hash`) turns every change of a `.ron` file into a visible,
deliberate act (`scripts/ron_hashes.py --update`). Guard: the shipped files equal the record; and the guard
itself reports a changed, an added and a removed file (otherwise it could silently guard nothing).

### 4. The derived values are wrong

The computed values: `HalfInt` and `QuarterInt` arithmetic and rounding, stat modifiers (adds before percent,
floors, bounds), veteran stats, ratings, forecasts, bit sets, id and number tables.

Guard: properties rather than hand-picked cases: round trip (write then read gives the value back), exactness
(what is representable stays exact), monotonicity, order independence, no overflow or panic at the extremes of
the type (`i32::MIN`, `i32::MAX`), rounding direction for negatives. The expected values come from an
independent restatement of the *definition* in the doc (for example "halves are twice the integer"), never from
a copy of the implementation, and never from a tuning number of the content.

### 5. Code and content disagree

Rust enums, constants and ids that must match rows of the files: a variant with no row, a row with no
variant, a constant that points at the wrong row, a unit effect no spell gives.

Guard: one test per coupling point, written generically (every variant of the enum has its row, the row's
alias is the variant's name), so a new variant is covered without a new test.

## What a test here may not do

- Carry a game rule (a limit, a count, a price, a tuning default): it reads it from the shipped content or
  from the settings it is checking (`docs/rust_coding_rules.md`).
- Hand-build or edit a rule set (the memory note "tests use shipped rules"). A negative test copies the
  shipped content into a test folder of its own (`testdir`) and changes one file there.
- Restate the implementation: if the only way to say what is expected is to repeat the code, the test is
  deleted and the thing is covered by a property or by the validator.

## Attacks

Two kinds of attack stand in the suite, to find what it does not catch:

1. **Mutations of the code**: small wrong changes to the source (`+` to `-`, `<` to `<=`, a dropped check, a
   saturating op to a wrapping one), one at a time; the suite must fail on each. A mutant that survives is a hole:
   add a test, or show the code is dead or equivalent. Run with `scripts/test_deep.sh --mutants f4x-def FILE...`
   (`docs/testing.md`). Mutants in the Rust copies of game values (built-in default tables that the shipped
   files override) get no tests; they go with the defaults themselves (`docs/content-policy.md`).
2. **Attacks on the input** (class 2): every number of every file is made negative, too big, fractional, not a
   number; a key no type has is put in every struct of every file; every file is damaged in 30 ways (missing,
   truncated, empty, binary, non-UTF-8, a BOM, very long strings, deep nesting, duplicate keys, control
   characters, path separators, `..`, a symlink loop, an unreadable file). A normal run tries a few hundred
   numbers; `F4X_ATTACKS=5000 cargo test -p f4x-def --test it c2` tries thousands (a minute or two).

## The suite

`crates/f4x-def/tests/it/`, one test program, one module per class:

| Module | Guards |
|---|---|
| `c1_content` | the validator on the shipped content, one negative test per rule |
| `c2_loading` | missing, damaged, mistyped, unknown, layered, extreme input |
| `c3_drift` | the hash guard |
| `c4_values` | fixed-point numbers, stats, bit sets, settings arithmetic |
| `c5_coupling` | code against content |
| `c6_behaviour` | the small rules the definitions answer with |
| `c7_degrade` | the rows that may be dropped, and the help |
| `c8_setting` | setting sets: layers, the table of settings, the set files |
| `c9_modding`, `c10_patch`, `c12_shipped_mods` | mod layers and patches; every shipped mod loads and checks |
| `c11_alias`, `c13_unit` | aliases beside numbers; unit rows |

`support.rs` has the copy of the shipped content that a test breaks one file of
(`edit::<Vec<UnitDef>>(dir, "units.ron", |rows| ...)` changes the rows through their type and writes the file
again) and `dangling`, an independent walk over loaded content that finds every reference that leads to no row.

## Accepted on purpose (the tests say so)

- An emptied `rules.ron` (`()`) loads the built-in defaults; a missing one is an error.
- Operators on `HalfInt` and `QuarterInt` panic on overflow in a debug build and wrap in a release build, as
  integers do; the functions that can reach the largest value saturate.
- `Custom` hook names in the content are strings: a misspelled hook is not an error here (the code that runs
  the hook lives in `f4x-core`).
- Costs and similar `u32` values have no upper bound.
