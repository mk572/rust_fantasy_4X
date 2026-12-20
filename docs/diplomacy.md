# Diplomacy

The diplomacy system (tasks 63, 64 and 91). **Status:** the core is built (task 63, `crates/f4x-core/src/diplomacy/mod.rs`:
sections 2 to 7 and the hooks of 9.3), the AI answers proposals (`crates/f4x-ai/src/diplomacy.rs`) and the console can talk
(`crates/f4x-console/src/talk.rs`). Not built: the diplomacy screen (task 91), personalities and what the AI starts on its own
(tasks 64 and 65) and the leftovers of task 167. This document records the original's rules
(taken from the reverse-engineered `DIPLOMAC.c`, `INITGAME.c`, `Spells128.c`, `Combat.c`,
`CONQUEST.c` and `Explore.c` in `~/projects/ReMoM`, plus quotes of the official strategy guide
(OSG) kept in its notes), then how to build it. Numbers below were read from that code; where the
code is marked buggy or unfinished by its authors that is said.

**Since 23 November 2026 (tasks 775 to 784) the core keeps no relation table.** Sections 2, 5 and 7 describe the
original's table; in this game the core holds only the facts (`contacted`, the treaty, the war's start and its cities,
the stage of the talk, the turns of a truce `peace_duration`, the pending proposals) and tells what happened in events
(`DiplomacyEvent`: `WarDeclared`, `TreatyBroken`, `GoldGiven`, `BattleLosses`, `AssaultFailed`, `FortressTaken`,
`WizardDestroyed`, `EnchantmentCast`, `CitySpellCast`, `Subverted`, ...). Each AI wizard keeps its own opinion of every other
player (`f4x-ai/src/opinion.rs`: friendship, lasting regard, a broken-treaty flag; its numbers are the `opinion`
group of `ai_strategy.ron`), changes it by the table of section 5
from those events and by its own look at the game each turn (section 7, `Memory::look`), with no dice
(`divergences.md` section 52). The human sees the AI's friendliness for the human as the relation (`Ai::feeling`).
The patience counters, the hostility and the last action of the original are not kept (`docs/ai-diplomacy-b.md`).

## 1. Overview

Two or more wizards (human and AI) each hold, towards every other wizard they have met:

- a **relation** (visible, -100 to +100) shown as a word from *Hate* to *Harmony*,
- a **treaty state**: none, wizard pact, alliance, or war (the original also has a "final war"
  value that no code ever sets),
- hidden **core reaction** terms and three **patience** counters that decide how willing an AI is
  to agree to a proposal,
- a **peace duration**, a number of turns in which an AI will not declare war on the human.

Relations drift towards a per-pair default, are pushed by what wizards do (attack cities, cast
hated spells, break treaties, give gifts) and are tested whenever someone proposes something.
Each turn the AI wizards decide whether to talk to the human (greeting, warning, demand, war or
peace), and among themselves they make treaties, trade spells and declare wars.

### Independent players (a departure from the original)

The independent cities of a race are one player (task 522, `World::race_player`; the code and older text call it the "neutral player" of the race, but it is not neutral: only the monsters are). It takes part in diplomacy with the **full rules**, like a
wizard: `World::takes_part_in_diplomacy` (wizards and race players, not the monsters, which are always at war with everyone: `World::treaty` says `War` for any pair with the monsters, task 829) is the one
predicate the rules ask, and `PlayerView::is_diplomat` is the AI's. They meet by sight, hold
relations and treaties, declare war, make peace, and answer proposals with the same `rate`. They
trade gold, items, units and heroes by the same rules as a wizard (an item goes into the vault
every player has). The differences: they have no magic, so no spell swaps or gifts (the exchange
row is not on the diplomacy screen, the core refuses the proposal); they have no objective (`quarrel` picks fights
only on the strength rule) and the temper that a player without a wizard gets by default (`Personality::Chaotic`, as the human counts); a banished
wizard's early returns do not apply to them; and they greet the human by their race's picture
(`crates/f4x-client/assets/neutral/`), named "Independent {race}". The human opens the talk by clicking
an independent city of a race met. **An attack on an independent unit or city is a declaration of war on that player**, exactly as an attack on a wizard is (the human is asked first, `attack_war.rs`; the game refuses an attack on a pact or alliance partner until a player has declared war).

Every race has its player from the start of the game. **A race that loses its last city has no
relations left** (decided 27 November 2026): its wars, pacts, alliances and promises of peace with
everybody end, and open proposals from, to or about it lapse. The human is told that the race has
lost its independence, if they have met it (`DiplomacyEvent::IndependenceLost`). The race is not
defeated (only a wizard can be): it keeps its units, and if it has any, new relations may be made.
A raiding race that destroys a city it has only just taken loses nothing by it. One with no city and no unit is dormant (`World::is_dormant`): it has no treaty, it is not
listed and a command that deals with it is refused. That it has met the others, and what they and it
remember of each other, stays.

**Out of diplomacy** (decided by the user, 5 December 2026, task 912): a dormant race and a defeated wizard
are out of diplomacy (`World::out_of_diplomacy`). A diplomacy command that names one, as sender or as
receiver or third party, is refused; no player is asked what to do about one's trespass
(`trespass_choices`), even when its last warning came before it went; and a computer player weighs none of
them (`PlayerView::partners`). A race can go dormant during its own turn, losing its last unit in an attack:
from then on it deals with nobody that turn either. Every proposal from, to or about a wizard lapses when it is defeated, as
for a race that goes dormant, so none is left waiting for an answer the game would refuse (task 924).

### The diplomacy list (task 489)

`diplomacy_list_screen.rs` is the overview: one scrolling list of the contacts met (rival wizards, then
the independent races under a heading), keys F5 (the Diplomat) and R. Each row shows the relation as the word of `relation_key`
(red up to Restless, yellow up to Relaxed, green above; never the number) and the treaty with the
human, then the contact's place by army strength, magic power and spell research ("1st", "2nd"; the three scores of the original's Astrologer, whose F5 place this takes; the Astrologer itself is a subscreen of History and shows the AI's measures instead, task 881, counted among the wizards known and the player; a tie shares the better place; an independent race has no magic or research and shows "-"). A neutral race is listed by its people ("Barbarians"), the talk and the panel keep "Neutral Barbarians". The treaty is: War, Wizard Pact, Alliance, "Peace" when there is no treaty but the contact has promised not to
attack (`peace_duration` of the contact towards the human is above 0), else No Treaty. Only contacts
met are listed, so it tells no more than the map did; the last line counts the wizards not met. A click
opens the talk (`diplomacy_screen.rs`), which returns to the list on leaving (`DiploUi::back`; the talk
opened from the map or the Magic screen returns to Magic as before).

## 2. Data model (per ordered pair unless noted)

From `s_WIZ_DIPL`. `A -> B` means what wizard A holds about wizard B.

| Field | Meaning |
|---|---|
| `contacted` | The wizards have met. Symmetric. |
| `contact_stage` | Unmet, Greeted (AI greets the human next turn), Established. |
| `status` | `NoTreaty` 0, `WizardPact` 1, `Alliance` 2, `War` 3, (`Crusade` 4, unused). Symmetric. |
| `visible_rel` | The relation shown to the player, -100..100. Kept equal in both directions. |
| `hidden_rel` | Permanent core reaction: oath breaking, gifts. Not shown. |
| `default_rel` | The value `visible_rel` drifts back to; set at the start from the books, lowered by wars. |
| `treaty_modifier`, `exchange_modifier`, `peace_modifier` | "Patience": how receptive the AI is to treaty, spell-exchange and peace proposals. Clamped, recover over time. |
| `peace_duration` | Turns left in which this wizard will not attack the human (the "peace treaty"; it is not a status). |
| `hostility` (0-3) and `reevaluate_hostility_countdown` | How hostile the wizard feels; feeds the AI's war planning. |
| `da_action`, `da_strength`, `da_spell`, `da_city` | The last strongest thing the human did to this wizard; the AI reacts to it next turn. |
| `broken_treaty` | Which treaty the other side broke, for the oath-breaker remarks. |
| `warning_progress` | Counter for "get out of my territory" warnings (0, 1, 2). |
| `tribute_gold`, `tribute_spell` | What the human offered in the current talk. |

Per wizard: `personality` (Maniacal 0, Ruthless 1, Aggressive 2, Chaotic 3, Lawful 4,
Peaceful 5), `objective` (Expansionist, Militarist, Perfectionist, Pragmatist, Theurgist), and the
`Charismatic` retort (already in `wizard/magic.rs`).

### The relation scale

`level = (100 + visible_rel) / 20`, shown as: 0 Hate, 1 Troubled, 2 Tense, 3 Restless, 4 Unease,
5 Neutral, 6 Relaxed, 7 Calm, 8 Peaceful, 9 Friendly, 10 Harmony. (Red for 0-3, yellow for 4-6,
green for 7-10.) The original's help text calls these "diplomacy points"; a wizard's pact needs
a relation above +10 ("relaxed or better"), an alliance above +50.

### Where it starts (`INITGAME.c`)

For every pair of wizards: `max_death` = the higher Death books, `sum_life` = both Life books,
`max_chaos` = the higher Chaos books. If both `sum_life > 0` and `max_death > 0` the start score
is `-(sum_life + max_death) * 5`; otherwise `sum_life * 2 - max_death * 3`. Then `- max_chaos * 2`,
and `+ 2` for every book realm (Sorcery, Chaos, Nature, Life) the two share, counted as the
smaller of their books. The score is raised to at least -90 (`SETMIN(score, -90)`; ReMoM's
`SETMIN` is a maximum), becomes both the visible and the default relation, and the peace
duration starts at 0.

**Colour wheel (our own option, `color_wheel_relations`, off by default).** The realms sit on a
wheel, Chaos, Nature, Life, Sorcery, Death and back to Chaos. Each realm is allied with its two
neighbours and opposed to the other two: Chaos allies Nature and Death and opposes Life and
Sorcery; Nature allies Life and Chaos, opposes Sorcery and Death; Life allies Nature and Sorcery,
opposes Chaos and Death; Sorcery allies Life and Death, opposes Nature and Chaos; Death allies
Sorcery and Chaos, opposes Life and Nature. The start score adds, for every pair of books (one of
each wizard), the smaller count times +2 for the same realm, +1 for an ally and -3 for an opposed
realm, and is raised to at least -90 as above. The numbers are ours (`wheel_affinity`).

## 3. Contact

Wizards are *contacted* when one of them scouts a square holding the other's city or a visible
unit (invisible units by enchantment do not count), or when Nature Awareness is cast (all
wizards). It is checked as the map is explored (`Explore.c`) and once per turn over all units
(`NEXTTURN.c`). On contact the human's stage becomes `Greeted`; the next turn the AI opens a
greeting by personality (`do_Greeting + personality`), after which the stage is `Established`.
Until contact, the diplomacy screen shows an empty frame and nothing else applies.

## 4. What the player can do (the talk)

Reached from the magic screen by clicking a wizard's portrait; right click opens that wizard's
sheet (statistics, personality, objective). A talk starts with a greeting that depends on relation
(`Diplomacy_Greeting`): an AI that is too cold refuses an audience (the worst patience counter is
below -100: "cold shoulder"). Menu:

1. **Propose Treaty:** Wizard Pact, Alliance, Peace Treaty, Declaration of War on Another Wizard,
   Break Alliance With Another Wizard, Forget It. Entries not allowed in the present state are
   greyed: pact only with no treaty, alliance only below alliance, peace only at war. War on
   another needs a third wizard known to both and not already at war with the wizard; breaking
   an alliance needs a third wizard known to both. As read, the war entry is always greyed (the
   code greys it when the status is `>= NoTreaty`, which is every status) and the break-alliance
   list is of wizards the other is *not* allied with, which looks inverted; both are probably
   bugs, see §10.
2. **Threaten / Break Treaty:** Break Wizard Pact, Break Alliance, Threaten to Attack.
3. **Offer Tribute:** gold, or a spell the other wizard lacks (value-ordered).
4. **Exchange Spells:** swap one spell for another.
5. **Good-bye.**

### The test (`Diplomacy_Test`)

Every proposal is rated with
`final = relations + Random(100) - type_modifier + threat (+40 if allied)`, where
`relations = patience[type] + hidden_rel + visible_rel + personality_mod`,
`personality_mod = {0, 10, 20, 30, 40, 50}[personality]` (Maniacal 0 ... Peaceful 50; the array
is flagged "like" in the notes, unconfirmed), and `threat` compares the army strengths on the
other wizard's home continent (costs of both sides' units): if the human's is larger it is
`-50 + 100 * human / ai`, +50 if the AI has none; if smaller `-50 + 100 * ai / human`, -50 if the
human has none. Result: `final < -75` refused (0); `< -50` refused, a counter-offer would be due (1);
`< 0` maybe (2); otherwise accepted (3). Results 1 and 2 are turned into a yes with 50 percent
(the original's counter-offers are a TODO; a 1 that stays 1 shows no answer at all). After every
test the three patience counters drop by 10 and the tested one by a further `20 + Random(30)`
(treaty), `50 + Random(50)` (peace) or `20 + Random(50)` (exchange). Note that every proposal in
the table below, the peace treaty included, is tested with the **treaty** patience (type 0); the
peace and exchange types are never passed to the test for proposals.

| Proposal | Requires | `type_modifier` | On yes |
|---|---|---|---|
| Wizard Pact | relation > 10, else automatic no | 75 | status 1, hostility 0 |
| Alliance | relation > 50 | 125 | status 2 |
| Peace Treaty | (at war) | 60 | status 0, relation +40 (a typo adds it twice), peace duration `7 + Random(6)` turns for each of the two (the original: for the human only; ours: `peace_turns` of `rules.ron`), hostile city curses between the two cancelled, both re-evaluate hostility in `15 + Random(10)` turns; patience falls by 20 more |
| War on a third wizard | not the human themself | 150 + the AI's relation to the third (or, if the human is allied with both: yes half the time, `Random(8) < 5`) | the AI declares war on the third wizard |
| Break alliance with a third | relation to the human > 24 else "maybe" | 175 + the AI's relation to the third | the AI breaks its treaties with the third |

**Threaten to Attack:** `relations = hidden + visible + personality_mod + threat + Random(100) +
Random(100)` with a threat that is `±100` if one side has no army. The human loses `Random(15)`
relation, the treaty patience becomes -120, and the AI's reaction is: below 0 it declares war;
0-89 it refuses; 90-199 it pays `25 * (2..9)` gold (at most its reserve) and promises peace for
`Random(15) + 5` turns; 200 or more it gives a spell instead (and the same peace). Ten patience
decays are applied after any threat.

**Break treaty:** `Break_Treaties` (§6), no test.

**Tribute:** the list offers gold at 25, 50, 75 and 100 percent of the AI's reserve (rounded down
to 25; the code reads the AI's gold here, and greys amounts below the human's gold, which looks
inverted) or a spell. Gold: the relation rises by `4 * choice * Random(3) / 10` with choice 1 to 4
(`8 * Random(3) / 10` when the AI has no army); a branch adds it twice. A spell: the AI gets the
spell, the relation rises by `base * (Random(8) + Random(8)) / 10` with `base = (100 - rel) / 10`
(20 if the relation is negative), peace patience by the same up to 100, hidden relation by
`2 + Random(8)` up to 30.

**Exchange spells:** the AI builds a list of spells it could give; the player picks one, then one
of their own to give in return. The code computes a score (`-125 + hidden + visible / 2 +
personality_mod + Random(100)`) but does not use it; the only gate is that both sides must have
a spell the other lacks, else "nothing to trade". If the human's spell has the higher research
cost than the one received, relation +5 and the patience falls by two more steps. Afterwards
the patience drops three steps and exchange patience is capped at 50.

## 5. Changing relations (`Change_Relations`)

All events call `Change_Relations(value, attacker, defender, type, city, spell)`; the defender's
relation to the attacker moves, the pair is mirrored, and the human's strongest recent action per
wizard is remembered (`da_action`, `da_strength`) so the AI can comment next turn. Rules:

1. Both must be contacted; neither may be a monster, and nothing is done to the human defender
   (the human is never "changed").
2. **Diminishing returns:** a positive change on a defender whose relation is negative is doubled
   (capped so the result is at most +10); on a non-negative one it is divided by `rel / 25 + 1`.
   A negative change on a positive relation is doubled; on a non-positive one it is divided by
   `-rel / 25 + 1`.
3. **Personality of the defender:** Lawful doubles negatives; Maniacal makes negatives 1.5 times
   and positives 0.75 times.
4. **Charismatic attacker:** positives doubled, negatives halved.
5. If the pair are at war and the type is one of the first 14 (reaction events, not talks), a
   negative change is not applied; a quarter of it (only if the attacker is the human) moves the
   peace patience instead.
6. *(Not ported: the AI gets no special treatment, design.md section 8. This step and the difficulty-based war roll in section 8 are the original's AI safeguards and bonuses; the AI decides war, peace and proposals on its own logic instead.)* AI-to-AI changes are doubled when positive after turn 200, and divided by `difficulty / 2 + 1`
   when negative after turn 200 (an AI-only safeguard against late-game wars).
7. Applied: relation and the treaty and exchange patience move by the change; peace patience moves
   by a quarter of the pre-charisma change (negative) or the pre-charisma change (positive). The
   Earth Lore spell is mistakenly checked where Spell of Mastery was meant: an 11 percent chance
   of war *(this game: not in the rules; the AI wizard rolls it itself, `f4x-ai` `diplomacy::mastery_scare`, design.md section 8)*. Relation is clamped to -100..100, capped at +65 unless allied, and capped at -25 when
   at war or worse; at war hostility becomes 3, allied 0; the reevaluation timer restarts.

Special value `-10000` means "declare this on the record": no numbers change, the human's
`da_action` is set to the type.

### Who triggers what

| Event | Change | Type | Source |
|---|---|---|---|
| Wizard pact in force | `+Random(3)` per turn, half the turns | 0 | `Diplomacy_Growth` |
| Alliance in force | `+Random(6)` per turn, half the turns | 0 | `Diplomacy_Growth` |
| Army too strong (the original: the human's only) | **Dropped (4 December 2026):** the original's `-10` when `Random(100) >= strength * 50 / ai_strength` and a d20 = 1 (as written it never happens once the other has twice the AI's strength; the OSG text says it is certain then) worked against the AI's diplomacy, where a weaker wizard grovels to a stronger one (the fear, `ai-diplomacy-b.md`). | 7 | `Diplomacy_Growth` |
| Too many cities (on even turns; any wizard's, the original: the human's only) | negative, grows with the surplus over `(landsize + 1) * 3`; AI-to-AI changes halved; at least -15 | 14 | `Diplomacy_Growth` |
| Attacking a wizard you have a pact or alliance with (the original asks "You have a treaty with X. Do you still wish to attack?" and breaks the treaty on yes). **Here the attack is refused** (`MoveError::Treaty`, `BattleStartError::Treaty`) until a player has broken the treaty with `BreakTreaty`, which has its own penalty (§6); the game does not add the `-40` or break the treaty itself | none | `Combat.c` |
| Taking a city of another wizard (any city with population) | `-40`. The original also makes the attacker declare war; the game does not (a war is a player's decision, see "The game never changes a treaty" in 9.2) | 9 | `Combat.c` |
| Attacking a city of another wizard and failing (the defender wins) | `-60` if it is the defender's fortress city, else `-20` (only when the defender wins, as the code is written; the document had both added up) | 9 | `Combat.c` |
| Battle against an AI wizard's units ("defensive battle losses") | `-diplomatic_value`: for each of the defender's units that fell or fled, 20 for a hero, `Random(20)` for another unit, and `Random(10)` more for a settler (built 24 October 2026, `battle_loss_relations`), only when the defender is an AI | 8 | `Combat.c` |
| A wizard is destroyed / a fortress is taken | `-40` / `-20` from the winner to every other wizard (two code paths in `CONQUEST.c`; the first also erases contact with the loser) | 7 | `CONQUEST.c` |
| Bad city spell (Earthquake -9, Corruption -25, Raise Volcano -50, Chaos Rift -5, Call the Void -20, Evil Presence -5, Famine -5, Cursed Lands -5, Pestilence -8) | by spell | 13 | `Spells128.c` |
| Overland enchantment (Spell of Mastery -50, Eternal Night -12, Evil Omens -20 vs Life/Nature wizards, Zombie Mastery -14, Wind Mastery -4, Suppress Magic -25 (ReMoM's listing says -4; the program has -25, task 1092), Time Stop ...) | divided at cast-time divisor | 10, 12 | `Spells128.c` |
| Aura of Majesty | `+10 / divisor` to everyone | 0 | `Spells128.c` |
| AI-to-AI friendly gravitation | `+5 + Random(5)` one in 20 turns | 1 | `NPC_To_NPC_Treaty_Negotiations` |
| Units of another wizard within two squares of a city (not settlers or builders) | pact or alliance: `-Random(5)` and a warning, a turn of grace, then `-5` (the original also breaks both treaties; the game leaves that to the owner, see "Trespassing" in §6); no treaty: 6 percent a turn of `-Random(5)` | 73, 5, 0 | `DIPL_GetOffMyLawn` |
| Gift of gold or a spell | positive (§4) | direct | talk |

## 6. War, peace and breaking treaties

**`Declare_War(attacker, defender)`**: refused if either is the monsters' owner (the one truly neutral owner; the original's neutral owner has no player and covers the independent cities too, ours does not: the independent player of a race may declare war and be declared on, see above) or they are already at war.
Breaks treaties (below). `default_rel` of both drops by 5. The relation becomes `-75 - Random(25)`
(the code writes the war constant 3 into the second direction by mistake, which the mirror fixes
later). Treaty and exchange patience become -200, peace patience -130, hostility 3, and both
re-evaluate hostility in `15 + Random(10)` turns.

**`Break_Treaties(breaker, victim)`**: not done at war. The oath-breaker penalty is -10 for a
wizard pact and -20 for an alliance (doubled for a Lawful breaker). In the original it is
*subtracted* from a negative number, so the stored hidden relation *rises*; the intent (OSG:
"every treaty you break labels you as untrustworthy and permanently worsens your relations with
all wizards") is a fall. When a pact or alliance is really broken, every other wizard's hidden relation
to the *breaker* falls by 5 (the original lowers their record of the victim instead, and also when no
treaty existed, so each war declaration did; 1.50 notes 372, 389 and 390, decided 14 November 2026). In an alliance the penalty
also lowers `default_rel` (to at least -100). The breaker's relation to the victim falls by
`Random(20)` if a real treaty was broken. Both sides' status becomes `NoTreaty`, all three
patience counters -200, and the broken treaty is recorded.

**Peace** (§4) and AI-to-AI peace: two AIs at war sign peace when `x + peace_patience > 100`,
where the code uses a leftover message index for `x` (a bug; intended is probably a random roll).

**Alliances pull in friends:** the original's `G_DIPL_PickSides` breaks an alliance when one ally is at war with
the other's ally; the game does not (a treaty ends only by a player's decision). In `NPC_To_NPC_Treaty_Negotiations`, an AI allied with another declares war on
whoever that ally is at war with. `NPC_Required_Alliances`: with 10 percent a turn, an AI ally of
the human who is at war with another wizard the human is not at war with asks the human to join.

### Trespassing (as built)

At the start of a player's turn the core counts, for every partner of a wizard pact, whether it has units within
`diplomacy.trespass_distance` squares (`rules.ron`) of one of the player's cities, in sight of the player
(`diplomacy/trespass.rs`). Allies move through each other's land without warnings, so that they can fight together;
the setting `allied_trespass_penalty` ("Diplomatic penalty for trespassing while allied", the original's rule: on in v1.31, off
in v1.6 and the MK mod) counts them too. Settlers and units that can build (engineers) do not count. Each such turn in a row raises
`DiplomacyEvent::Trespassing { owner, intruder, warning }`; a turn without them starts the count again, as does any
change of the treaty. At warning `diplomacy.trespass_warnings` the owner has a choice (`World::trespass_choices`):
`BreakTreaty`, `DeclareWar` or `Overlook`. One left open lapses with the owner's turn. The core decides nothing. Human
and computer player are treated alike: the client asks the human in a box over the map, the console has `overlook`, and
the AI judges by its friendship (`diplo_b_talk::judge_trespass`; the levers `trespass_break_below` and
`trespass_war_below`). The computer player's feeling for the intruder falls at the first and at the last warning.
Without a treaty there are no warnings; the AI's feeling sours as before. Breaking a treaty over trespass is breaking
a treaty like any other.

### Counter-offers (as built)

A pact, an alliance, a peace and a trade may be answered with `DiplomacyCommand::Counter`. A counter to a treaty is
`ProposalKind::Priced { deal, give, get }`: the same treaty with goods (gold, a spell, an item, a unit, a hero) that
change hands when it is agreed. It names at least one thing, each side must be able to hand over its part, and it can
be countered again, within the same `diplomacy.max_rounds` as a trade.

### Call to arms (as built)

A request to declare war on a third wizard (`ProposalKind::WarOn`) is a call to arms when the two are allies and the
one asking is at war with the third (`World::is_call_to_arms`). The ally has three answers:

* **Join**: it declares war on the third.
* **Refuse**: the alliance ends, broken by the one that refuses, with the usual effect of a broken treaty on what
  others think of it. A proposal left open lapses with the turn and breaks nothing, as does a refusal of a call that
  no longer stands (peace made in the meantime).
* **Name a price** (`DiplomacyCommand::Counter` with `ProposalKind::WarPrice { third, price }`), once for each call.
  The caller pays, and the ally declares war, or does not: then the call is put again, in place of anything else the
  caller had waiting with the ally, and only joining and refusing are left.

The caller thinks a little less of an ally that names a price (`diplomacy_b.call_price_penalty`). Human and computer
player alike: the client asks the human in a box (Join, Break, Price) that no stray click or Esc answers, the console
uses `answer` and `counter <wizard> - <price>`. Without an alliance and a war of the asker, `WarOn` is a plain request
that is refused without harm. The original has no price, and its 1.50 patch lets the human refuse at a loss of 50
relation and keep the alliance (wiki article "Alliance"); both are our own rules here.

### Expanded diplomacy options

The setting `expanded_diplomacy` ("Expanded diplomacy options", Custom screen; off under v1.31, on under v1.6 and the
MK mod) turns on the offers the original does not have. Off, none of them can be made.

**Exchange of world maps** (`ProposalKind::MapExchange`). Partners of a wizard pact or an alliance may swap maps: when
it is agreed, each learns every square the other has explored, on both planes (`Fog::share`). It is exploration, not
sight: the land, cities, nodes, lairs, towers and roads there show, units on the map do not, and no one is met by it.
The city screen of a city learned this way lists its garrison, as for any explored city. The client offers it under
"Exchange", beside the spells; the console as `propose <wizard> maps`. The computer player's answer and offers:
`docs/ai-diplomacy-b.md`.

**Trade and research pacts** (`ProposalKind::TradePact`, `ResearchPact`). Both are agreed between partners of a wizard
pact or an alliance, once for each pair, and stand as long as that treaty does: breaking it, war and the defeat of a
side end them (`Pair` keeps them, saved with the game). The figures are in `rules.ron`, `diplomacy`.

* **Trade pact**, with a wizard or a neutral race. For each of the two, a town's road-connected trade counts
  `trade_pact_percent` (2%) for each citizen of a connected town of the partner, in place of 1% (another race) or ½%
  (the same race). Apart from that, every town of the owner may earn up to `trade_cap_percent` (3%) for each of its
  citizens, and `trade_pact_cap_percent` (1%) more for **each** trade pact the owner holds, whether or not a road leads
  to that partner. The cap covers all the trade of the site: shore, river, roads and the Nomads' bonus.
* **Research pact**, between wizards only. At each turn change both get the same extra research:
  `research_pact_percent` (3%) of what the two research together, and `research_pact_book_percent` (1%) more for each
  **shared book**: of every realm, the books both hold (the smaller of the two numbers). "What the two research" is
  each one's own research as the Magic screen gives it without any pact, so pacts do not compound. A wizard casting the
  Spell of Return gets nothing from a pact.

The client offers them under "Propose Treaty", "Trade and Research"; the console as `propose <wizard> tradepact` and
`researchpact` (`diplomacy <wizard>` shows what is in force).

## 7. The turn

In `Next_Turn_Calc` (`NEXTTURN.c`) the order is: `Decrease_Peace_Duration` (all peace durations
-1, at least 0) early in the turn, then

1. `Diplomacy_Growth_For_Enchantments`: relation effects of enchantments in force.
2. `Diplomacy_Growth`: pact/alliance gravitation; army-too-strong and too-many-cities reactions;
   then **gravitation to default**: for each AI wizard and other wizard with no recent action, if
   `Random(105) > |rel|` the relation moves `Random(2)` towards `default_rel`; (towards it from
   below every turn, from above only every tenth turn); finally relations are mirrored.
3. `Determine_First_Contacts`: a wizard met this turn becomes `Greeted` with no treaty.
4. `NPC_To_NPC_Treaty_Negotiations` (AI with AI). For each ordered pair of living AI wizards that
   have met, with chance `1 / (15 - 2 * difficulty)`: a score `hidden + visible + personality_mod +
   Random(100) + (3 + Random(5)) * difficulty` (+10 pact, +20 alliance); above 150 with the
   treaty patience they form an alliance, or else a pact; if exchange patience + 80 is below the score
   they swap one spell each. They then maybe gain relation, make peace if at war, lower patience
   three steps, and `G_DIPL_PickSides`, `G_DIPL_NeedForWar` and `DIPL_GetOffMyLawn` run.
5. `NPC_To_Human_Diplomacy` (§8) and `Resolve_Delayed_Diplomacy_Orders` (the human sees the result
   of every AI's decision as a message or a talk screen).
6. `End_Of_Turn_Diplomacy_Adjustments`: each patience counter +10 while below 100.
   `Modifier_Diplomacy_Adjustments`: patience that is negative or below 50 gains `Random(5)` twice;
   peace patience is clamped to -200..200; the last actions (`da_*`) and gifts are cleared.

## 8. How the AI decides

**Towards the human (`NPC_To_Human_Diplomacy`)**, once per turn per wizard (human is player 0 and
skipped; wizards without a fortress and "final war" wizards do nothing):
1. A newly met wizard greets (by personality).
2. Otherwise `score = hidden + visible + worst_patience + personality_mod`. If `score + visible >=
   -100` nothing happens. Otherwise, with `da = |da_strength| * 2` (how bad the recent action
   was): a negative recent action opens a *war-or-peace* decision with chance `da / 75`; else at
   war with a sufficiently positive peace patience (`30 + Random(100) < peace_patience`) the AI
   considers making peace; else with `Random(100) < da + 3` and 1 in 4 it opens a demand or a
   required-alliance request.
3. `G_DIPL_NeedForWar` and `DIPL_GetOffMyLawn` run as fallbacks if nothing else was decided.

**War or peace (`DIPL_HumanWarOrPeace`)**: with no war yet: relation <= -75 declares war; otherwise
`hidden + visible + personality_mod - Random(100) + treaty_patience <= -100` records a warning (a
counter); a second or third warning, or no treaty, rolls `Random(100) < -(da + mod/2)` to declare
war, else the AI breaks its treaty. At war: `score >= 50` (with `Random(100)` and the peace
patience) and a 1 in 8 chance makes the AI offer peace.

**Need for war (`G_DIPL_NeedForWar`)**: skipped before turn 100 (for the current player), in a
treaty, or without a fortress. A *Chaotic* wizard declares war on the human on `Random(300) <=
difficulty` (recorded as action 40 with strength 2000). A Militarist or Expansionist, not Lawful, rolls a d20
= 1 each turn; any wizard rolls a d20 = 1: if `relation + superiority + personality_mod + hidden
<= -150` it starts a *superiority war* (superiority = ±(army strength ratio) as in the test). An
AI whose allies are at war with the human may join with 1 in 10. At difficulty 2 or more, if the
human is at war with fewer than `difficulty` wizards and the relation is below -30, a
`Random(15) <= -rel / 10` roll declares war (the more they dislike each other, the likelier).
Superiority war against a treaty partner breaks the pact or alliance first (alliance only at
difficulty 2+, with chance 1/4 or 1/2 for an Expansionist; pact half the time or if Expansionist),
and caps the relation to 30.

**Get off my lawn (`DIPL_GetOffMyLawn`)**: non-settler units of a wizard inside two squares of
another's city (on its plane, or in a tower) trigger a warning sequence: first a mild relation
loss `-Random(5)` and a warning, a second step of nothing, and a third step `-5`; the treaty is not broken by the game. Wizards at war ignore it.

**System A is removed (23 November 2026, task 779).** What follows describes the original's AI and the first design of this game's (*system A*), kept as the record of where the numbers came from; the code is gone. The AI plays *system B* only (friendship, fear and strategy, one peace score, no dice): [`ai-diplomacy-b.md`](ai-diplomacy-b.md), `crates/f4x-ai/src/diplo_b*.rs`. Rating a proposal and talking to the human are `diplo_b_talk.rs`; the human is treated like any wizard.

**What the AI did (tasks 361, 384 and 385).** Towards the human, at the start of the human's turn
(today at the end of the AI's own turn, `ai-diplomacy-b.md`):
- *At war:* peace is offered one turn in eight when `hidden + visible + personality_mod + peace_patience` beats
  `30 + Random(100)`.
- *Hate:* relation -75 or worse with no treaty is war; -50 or worse breaks a pact or alliance.
- *Warnings (`DIPL_HumanWarOrPeace`):* when `hidden + visible + mood - Random(100) + treaty_patience <= -100`, a wizard
  with a treaty warns once (`DiplomacyCommand::Warn`, counted in `Stance::warnings`, forgotten when the relation is
  above -25); after that, or with no treaty, it declares war on `Random(100) < dislike - mood / 2` (dislike is the
  relation below zero; the original uses the strength of the last bad action, which is cleared before our turn
  starts), else it breaks the treaty, else it warns again.
- *Demands:* a stronger wizard that dislikes the human (relation below -20, no alliance) demands a quarter of the
  human's gold, at most `25 * (2..9)`, one turn in fourteen (`ProposalKind::Demand`); a refusal costs the demander's
  goodwill `1 + Random(10)`.
- *Need for war (`G_DIPL_NeedForWar`):* from turn 100, with no treaty: a Chaotic wizard on `Random(300) <= difficulty`;
  a d20 of 1 and `relation + mood + hidden - superiority <= -150` (superiority is the share by which the wizard's
  army is bigger); an ally at war with the human, one turn in ten; from difficulty 2, `Random(15) <= -relation / 10`
  while the human is at war with fewer wizards than the difficulty and the relation is below -30.
- *Friends:* a friendly wizard offers a pact (relation above 20) or an alliance (above 60) with a chance that grows
  with the relation; an ally at war with a wizard the human is not at war with asks the human to join, one turn in
  ten (`WarOn`); a close friend (relation 60 or more, with a treaty) gives a spell the human lacks or 25 to 100 gold
  one turn in thirty.
- *The human's threat (`Threaten to Attack`, `ProposalKind::Threat`):* the AI scores `hidden + relation + mood + threat
  + Random(100) + Random(100)`; below 0 it declares war, 0 to 89 it refuses, 90 to 199 it pays `25 * (2..9)` gold (at
  most it has) and yields, 200 or more it gives a spell and yields. A wizard that yields leaves the human alone
  `Random(15) + 5` turns (ReMoM `DIPLOMAC.c`; ours: `threat_peace_turns` of `rules.ron`); the human loses `Random(15)` relation and the patience falls to -120 either way.

Between AI wizards (`negotiate`, in `play_turn`): for each wizard met, with chance `1 / (15 - 2 * difficulty)`, the
score of section 7 step 4 decides an alliance (above 150 with relation above 50), a pact (above 110, relation above
10), a spell swap (cheapest spell each lacks, when `exchange_patience + 80` is below the score) or, at war, peace
(`peace_patience + Random(100) > 100`); the other wizard answers at once with `rate`; an ally joins the wars of its
friend one turn in ten.

What is left of the original's once-a-turn rules: trespass is "Trespassing" in section 6, and the AI's "too many
cities" reaction counts the allowance as `(landsize + 1) * 3` scaled by the map's area against 60 by 40
(`f4x-ai/src/opinion.rs`). In the client: the room fades in and out, an attack
on a pact or alliance partner asks "You have a treaty with X. Do you still wish to attack?" first, and menu rows that
cannot be chosen are greyed instead of dark.

**Statecraft (task 510, `f4x-ai/src/statecraft.rs`).** What the AI plans, for the wizards and the independent races alike
(`PlayerView::is_diplomat`; an independent race has no magic, so no trades or gifts of spells and no Mastery; everything else,
the trades of gold, items, units and heroes too, applies). Each part reads only what a human can see: the army scores of the Astrologer (`army_strength`), the cities it
has seen, the treaties and the proposals.
1. *Dominant war.* From turn 40, with no war on and no treaty, it declares war on the weakest neighbour it holds 160
   percent of the army and 150 percent of the known cities of (and at least three cities of its own), once one of its
   fighters can walk to one of that neighbour's cities, or it has a port and a coast is known beside one of them (the landing plan of `naval.rs` then takes it by ship). The chance in a hundred each turn is 12, plus 12 for a fighting
   temper and objective, plus 10 when the target leads the game, plus up to 20 for the size of the edge, less the
   `affinity` it feels for the target. No war on two fronts; the armies then go for that wizard's cities as for any
   quarrel (`Ai::quarrel`). The human is told why (`Remark::DominantWar`).
2. *Appeasing.* A neighbour with 150 percent of its army, or more, and a city within 16 squares is "appeased" until its
   army falls under 110 percent of its own: the AI starts no war on it (`quarrel`, the ally-joins-the-war rule). It offers
   a pact (when the relation allows one), else gives 25 to 75 gold (with 150 in the treasury) or a spell, at most once in 20
   turns, while the relation is under 60 (`Remark::Appeasing`).
3. *Coalition.* The leader, as one wizard sees it, is a rival casting the Spell of Mastery, or the one whose power (army
   plus 100 a city) is 130 percent of the next best's. The weaker wizards ask each other for a pact, then an alliance
   (one turn in six per wizard met; one it is not on good enough terms with for a pact gets a gift of gold first, no oftener
   than once in 20 turns), and two wizards that fear the same leader are 30 points more
   willing to say yes (`goodwill`). When the leader no longer leads, the asking stops; the switch `AIS_DIPLO_COALITION_END` broke the alliance instead (task 597, measured in `archive/ai-design.md` 12.2; gone with system A). Breaking a treaty costs the
   breaker standing with every wizard (`break_treaties`).
4. *War and peace.* A war that is lost (it lost more cities than it took and has under 80 percent of the other's army, or
   two cities more than it took, or under 60 percent of the other's power), or the more dangerous of two fronts, is offered
   peace one turn in three, at most once in 25 turns per wizard (`Remark::WarWeary`). `peace_ok` is the other side: a wizard
   far ahead (130 percent of the power) does not accept peace while the war has taken no city from the other and is
   under 80 turns old. (The stalled war is task 561.) The core keeps when a war began and the cities each side held
   (`Pair::war_age`, `Pair::war_cities`, `World::war_age`, `World::war_gain`).
5. *Trades* (tasks 504 and 597, `f4x-ai/src/trade.rs`, `f4x-core/src/diplomacy/trade.rs`). A proposal `ProposalKind::Trade { give, get }`
   is two bundles of `Goods`: gold, a spell, an item of the vault, a unit lot (a kind and level of unit that is not a
   hero, of which the giver has one in a city; task 910) and a hero in a city,
   each optional (a swap of two spells, a spell for gold and an item for a unit are all one kind). The core checks that each
   side can hand over its part (treasury; the receiver's books for a spell; a vault; for a unit lot one unit of it in a city
   and a summoning circle, fortress or city of the receiver to put it; for a hero a city and a square with room at the
   receiver's closest city) and moves it when the answer is yes.
   **Unit lots** (the user, 5 December 2026): the partner sees each kind and level once, never where the units stand;
   the giver chooses which of its units of the lot goes (`DiplomacyCommand::PickUnit`, sent by the proposer after it
   proposes and by the receiver before it accepts; with none, the least experienced goes), and may send the last
   defender of a city; the unit appears at the receiver's summoning circle (its fortress without one, a race player's
   first city), so the receiver does not learn where it came from. The human chooses on the diplomacy screen
   (`Which of your units goes?`), the AI by `trade::pick_unit` (not the last in its city, from the city with the most
   fighters to spare, the least experienced). **The baseline:** one gold =
   one research point = one production = one mana. A spell is worth its research cost (5 percent more for each book of its
   realm the holder has, at most 8), an item its value in gold (150 percent to a holder with a hero that has a free slot for it,
   100 with a hero whose slot for it is taken, 50 with no hero that could carry it), a unit lot its production cost (125 percent to
   a wizard at war; a quarter of its cost more for every level), a hero its hire cost, a quarter more for every level it has earned and the part of the next
   quarter its points towards the next level make up, and what it carries counts). The worth is for
   *whoever holds it*, so the same thing is worth different amounts to the two sides, and
   the human sees the same numbers on the trade menu (the label of each thing says what it is worth to the other). The AI accepts when what it
   gets is worth at least a *margin* of what it gives: 98 percent between strangers, 95 with a pact, 90 with an alliance, less
   one point for every ten of relation and of goodwill (`trade::margin`), so allies accept a trade that is a little short of fair and
   strangers a fair one. (Each side judges by what the thing is worth to itself, so two margins over 100 would leave almost
   no trade; a first soak with 110, 103 and 95 had 0.02 trades a game.) A swap is the pair of spells that leaves the less content side
   the most content. It never makes a trade that arms an enemy (`arms_enemy`), and gives no unit or hero while at war, no lot of which every unit is the last
   defender of its city, no hero that is, and not its last hero (`will_give`); of another's lot it asks without knowing. A bundle holds at most one of each category (so a spell, an item, a unit,
   a hero and gold may all be in one), a hero keeps its level, experience and items, units appear at the receiver's summoning circle and heroes in its closest city with room.
   **What a deal does to relations** (`Diplomacy::carry_out`): whoever gets the better deal by its own worth (what it gets minus what it gives, by `trade::worth` for that wizard) likes its partner more, +5 through `Change_Relations` (`Action::Friendship`, with its diminishing returns), on either side of the table; a fair deal pleases neither, and a computer wizard is the only one whose feelings are kept, as everywhere in `Change_Relations`. The original's rule is the one-sided case of its spell swap (the human gives the dearer spell: the AI likes the human +5). Afterwards both sides' treaty and peace patience fall by 20 and the exchange patience by 30, capped at 50.
   **Negotiation** (the trade negotiation task). A trade may be answered with a trade of the receiver's own: `DiplomacyCommand::Counter`
   replaces the pending proposal by one from the receiver to the proposer, one round later (`Proposal::round`, at most `MAX_ROUNDS` = 4 messages;
   the last one can only be accepted or refused). A side left empty is an open question: *what will you give for this?*
   (the proposer's own side is empty) or *what do you want for that?* (the other side is empty); an open trade cannot be accepted, only
   answered with a counter or refused. The AI answers by `trade::respond`: a full offer that clears its margin is accepted; a
   short one is countered by asking the proposer for one more category, the one that costs the proposer least and clears the gap,
   or by asking less of itself; an open question is answered by naming a price (gold, or a thing and the gold that makes it up) or by naming
   the thing it would give; anything else is refused. A counter is only made when the proposer could take it, by what the things are worth to it and the least margin
   anyone asks (`trade::asker_could_take`), whoever the proposer is. Two AIs run the
   rounds at the end of the proposer's turn, each answering when the master asks it (`Controller::react`), a human answers on the diplomacy screen, which lists what the wizard has put (`Their Offer`: agree, change it, no deal).
   The AI also opens with an open question for the thing of the other's that is worth the most more to it than to the other, when no
   full offer clears both margins (`trade::open_ask`). The human puts a trade together on the `Trade` menu by adding gold, a spell, an item,
   a unit or a hero to each side.
   **Gold to pay with.** The AI keeps a treasury of `AIS_GOLD_RESERVE_BASE` (40) plus `AIS_GOLD_RESERVE_INCOME` (3) turns of its net gold
   income (`economy::gold_reserve`), so a richer wizard saves more; it keeps that back when it buys production and when it
   buys from another wizard.
6. *Remarks and memory.* `DiplomacyCommand::Remark` (`DiplomacyEvent::Remarked`) tells the other wizard why: the human sees
   one line in the log (`diplomacy.remark_*`). `affinity` counts a treaty the other broke with it against the other
   (15), and the soak tally counts each remark (`wars on a weaker neighbour`, `appeasements`, `coalition requests`,
   `war-weary peace offers`).

*Factors and self-interest.* `affinity` is what eases a pact, an alliance, a peace and a trade: the other's fame (one point
for 25 fame, at most 8), a Charismatic retort (6), the same race (8), books in the same realms (3 each, at most 6), less 4
for Life against Death. `self_interest` is what it takes off: 25 toward a neighbour it is far ahead of (and so means to
attack), 15 toward the leader. Both go into the rating of every proposal (`rate`) and into the AI's own willingness
(`negotiate`, the dominant war). The numbers that are still read are the `diplomacy` group of `ai_strategy.ron`;
`AIS_DIPLO_<NAME>=value` sets one for a soak, and `AIS_DIPLO_ON_FACTORS`, `_ON_ARMS` and `_ON_TRADE` (0 or 1) switch a
part off to measure it alone. The switches `AIS_DIPLO_ON_DOMINANT`, `_APPEASE`, `_COALITION`, `_WARS` and
`_PEACE_GATE` went with system A (task 779).

Left (task 384): AI-to-AI demands and threats, the original's alliance and pact-breaking chances of a superiority war,
and the tuning of the numbers above by soak.

## 9. Implementation plan

New module `crates/f4x-core/src/diplomacy/mod.rs` (and `diplomacy/` submodules if it grows), data in
`World`, saved and loaded with the game (`world/save.rs`).

**9.1 State.** `Diplomacy` in `World`: a vector of `Relation` records indexed by ordered pair
(`PlayerId` is a `u8`; there can be more than four rivals, task P3, so it is sized by the number of
players, not a constant 6), plus per-player `Personality` and `Objective` (task 64). Content-
defined tables (personality mod, message tables) in `rules.ron` where the numbers are data.

**9.2 Commands and events.** `Command::Diplomacy(DiplomacyCommand)` with `Greet`, `Propose{to,
kind}`, `Threaten{to}`, `BreakTreaty{with}`, `OfferGold{to,amount}`, `OfferSpell{to,spell}`,
`ExchangeSpells{to,give,get}`, each answered by `Event::DiplomacyAnswer { from, kind, result }`
(accepted/refused/counter), `Event::TreatyChanged`, `Event::WarDeclared`, `Event::RelationChanged`
(for the log and the AI's memory). The talk itself is a **state machine in the core** (so it can
be replayed, saved and tested without a client), but the menus and dialogue text belong to the
client.

**AI decisions are not hard-wired in the game.** The core holds the state (relations, treaties,
patience), checks that a proposal is legal, and applies the result. It never decides whether an AI
wizard *accepts* a proposal, and it never makes an AI wizard open a talk, threaten, declare war or
offer peace. A proposal made to an AI wizard becomes a pending proposal (`Event::ProposalMade`
addressed to the receiver). The receiving AI evaluates it with its own logic in `f4x-ai` and
answers with a command (`Accept`, `Refuse` or `Counter`) like any other player. The same goes for
the AI's own initiatives (§8): the per-turn greeting, demand, war or peace decisions are commands
the AI issues from its turn, not code in `next_turn`. This way a different AI (a scripted one, an
MCP client, a language model, a remote player) can answer the same proposals through the same
hooks, a human receiver is asked instead of evaluated, and the AI can be changed or tuned without
touching the rules. What the core does offer is data and helpers the AI may use: the visible
relation, what a wizard may know about the other (never the hidden terms of another player), and
the original's rating of a proposal (`Diplomacy_Test`, §4) lives in `f4x-ai` (`diplomacy::rate`; moved out of the core in October 2026). The default AI
uses that function and the §8 rules as its starting logic, kept as AI code with its numbers in
data, not as rules of the game. **The game never changes a treaty or starts or ends a war by itself** (rule restated 23 November 2026, after copies of the original's code broke it: war on taking a city, `G_DIPL_PickSides`, the break after trespassing, removed). Treaties and war change only by a player's command (`DeclareWar`, `BreakTreaty`, an answered proposal) and by nothing else, except that those of a player who is gone end: a defeated wizard's, and a race's when it loses its last city ("Neutral players"). The game puts a limit where the original had none: a player cannot attack a pact or alliance partner until they have broken the treaty (the original lets them attack and breaks it for them). **Direction (23 November 2026, task 775):** the core only sends the event of what happened to a wizard; the AI (`f4x-ai`) keeps and adjusts its own ratings. The relation numbers the core still moves below are to move into the AI. Until that is done, the core's own automatic parts remain rules: relation changes from
events (§5), drift and growth (§7), and the effects of an accepted treaty or declared war (§6).
Pending proposals are saved with the game. The turn a proposal is made in does not end before its
receiver has been asked to answer (`turn-structure.md` 10.4); one still unanswered lapses as refused with
that turn.

**9.3 Hooks into existing code:**
- contact: in exploration and the per-turn unit sweep (the fog and visibility code);
- `Change_Relations` calls from battle results (task 42), city capture, city spells (task 25),
  global enchantments (task 24) and the Aura of Majesty (task 29);
- a battle between wizards whose treaty forbids it needs the treaty check in `AttackRequested`:
  **attacking a wizard you have a pact or alliance with first breaks the treaty** (original:
  `Break_Treaties` before the first blow);
- the overland AI (task 65) uses relation, treaties and `hostility` to choose targets and to
  stop attacking friends.

**9.4 Order of work:**
1. Data model, save format, relation scale and the words (tests: the scale, mirroring, clamps).
2. `Change_Relations` with every rule of §5 (table-driven tests per rule).
3. Treaties: `Start_Treaty`, `Declare_War`, `Break_Treaties`, `Declare_Peace`, and the oath-breaker
   rules (tests for both signs of the original bug, see §10).
4. Contact and the first-meeting greeting.
5. The talk: pending proposals, `Accept`/`Refuse`/`Counter` commands and the effects of each
   proposal of §4; `Diplomacy_Test` as an AI helper with a fixed seed (golden values).
6. Per-turn processing of §7, in the original's order, still without AI decisions.
7. Personalities and objectives (task 64): assignment at game start, the personality modifier,
   greeting tables.
8. AI decisions towards the human and among themselves (§8), written in `f4x-ai` together with
   the overland AI (65), not in the core.
9. Client (task 91): magic screen portrait click, the diplomacy screen with the original art
   (`diplomac.lbx` backgrounds, portraits `moodwiz`/`lilwiz`, gargoyle eyes, mirror
   `backgrnd` 18, treaty icons `magic.lbx` 60-74), message lists, the human-side menu with greyed
   options, the AI's messages, the wizard sheet on right click; plus the treaty icons next to the
   portraits on the magic screen and the status word.

**9.5 Messages.** The original's dialogue (`DIPLOMSG.LBX`) is original text; load it from
`content-local` only. The open-source game needs its own default lines per message kind
(greeting by personality, accept, refuse, counter, threat, war, peace offer, tribute thanks,
get-off-my-lawn warning, breaking a treaty) in `crates/f4x-def/content/`.

## 10. Original quirks and how this game treats them

The original contains several mistakes marked by its decompilers. The default here is to implement
the **intended** behaviour (the strategy guide says what it was) and keep the original's number in
a named constant so a rule set can restore it (task 788, rule sets):

| Original | Observed | This game |
|---|---|---|
| `Break_Treaties` subtracts a negative modifier | The hidden relation of the breaker rises | Falls (intended) |
| `Declare_Peace` adds +40 twice and clamps once | +80, clamp 100 | +40 |
| `Declare_War` stores the war constant into the other side's relation | Fixed by the mirror a moment later | Not reproduced |
| Spell of Mastery's 11 percent war is tested on Earth Lore | Cast Earth Lore: 11 percent war | On Spell of Mastery |
| `Diplomacy_Offer_Tribute` adds the gold gift's relation twice in one branch; amounts come from the AI's gold and are greyed by the human's | Odd | Gold offered from the human's reserve, gain applied once |
| The war-on-a-third-wizard entry is always greyed; the break-alliance list is of non-allies | Cannot be used | Enabled when a legal target exists; break-alliance lists allies |
| Proposals use the treaty patience for all types, peace included | Peace proposals wear out treaty patience | Same until play shows it is wrong |
| "Get off my lawn": only the computer wizards warn, and break the treaty themselves | Faithful | Every owner is warned alike and chooses; the game breaks nothing (§6) |
| Counter-offers (`IDK_Npc_Counteroffer`) | Not written; yes with 50 percent for results 1-2 | A treaty is countered with a price (§6); no dice |
| `Find_Worst_Modifier` is documented as the lowest of the patience counters but its comparisons are muddled (it also starts from 0) | The "cold shoulder" test is unreliable | Lowest of the three (intended) |
| "Final war" status | Never set | Left out |
| Attacking a treaty partner calls `Break_Treaties(defender, attacker)`: the victim is the breaker | The oath-breaker penalty is the victim's | The attacker breaks the treaty and takes the penalty |
| `Break_Treaties` lowers every other wizard's hidden relation to the victim by 5 even if no treaty existed (so each war declaration does) | Wars and broken treaties sour the others against the victim | Every other wizard's hidden relation to the breaker falls by 5, only when a pact or alliance is broken (tested) |
| A spell given to a wizard raises the giver's own slot of the hidden relation in one place and the receiver's in another | Gifts to an AI did not count when it rated a proposal | The receiver's reaction to the giver rises, where the rating reads it (tested) |
| Gravitation to the default runs for each AI toward each wizard, then the copies are mirrored in a way that depends on the order | Each AI pair drifts about twice a turn | Once per pair, by the AI's own record (the lower number's between two AIs) |
| `Change_Relations` after turn 200 doubles AI-to-AI friendships and softens AI-to-AI enmities by difficulty | Safeguards for the AI | Not ported (design.md section 8) |
| The Spell of Mastery's 11 percent war is tested on Earth Lore | Cast Earth Lore: 11 percent war | On the Spell of Mastery (as in the table above), tested |
| Gold tribute: amounts come from the AI's reserve and the human pays them | Odd | The giver chooses an amount; the share of the receiver's reserve it makes (a quarter to all) gives the choice 1 to 4, gain applied once |

Anything in the table must also be written down as a test so the choice is visible.

## 11. Open questions

- The values in OSG Table 25.2 (permanent relation modifiers) and the text of `DIPLOMSG` are not
  in the notes read; get them from the manual in `reference/` before fixing numbers in rule data.
- More than one human (hot seat, task 799) and asynchronous play (task 800) mean the human-only
  assumptions of §8 (player 0 is the human) must become "every human wizard".
- Should the AI explain its refusals (which patience was too low) for a better player experience
  than the original's single phrase?
- Victory interaction: Spell of Mastery and the conquest rules (task 67) feed relations; the
  victory screen does not need diplomacy.
