# Diplomacy

Core: `f4x-core/src/diplomacy/` (facts, commands, events). AI: `f4x-ai` (`opinion.rs`, `diplo_b*.rs`, `trade.rs`,
`bargain.rs`, `war_call.rs`, `econ_pact.rs`, `map_swap.rs`). Client: the diplomacy list and talk screens. Console:
`talk.rs`. Numbers: the `diplomacy` rules of `rules.ron` and the `diplomacy_b` and `opinion` groups of
`ai_strategy.ron` (`AIS_DIPLO_B_<NAME>`, `AIS_OPINION_<NAME>`). The original's behaviour is the source for
numbers (ReMoM `DIPLOMAC.c`); departures are in `divergences.md`.

## 1. Who takes part

- **Wizards** and the **neutral player of each race** (`World::takes_part_in_diplomacy`), with the full rules.
  The monsters are always at war with everyone. An attack on an independent unit or city declares war.
- Race players have no magic: no spell swaps, gifts or Mastery, and no objective.
- A race that loses its last city loses all treaties, promises and open proposals (`IndependenceLost`) but may
  make new ones while it has units; without units or city it is **dormant**. Dormant races and defeated wizards
  are **out of diplomacy**: commands naming them are refused and their proposals lapse.

## 2. What the core holds

Per pair: `contacted`, the treaty (no treaty, wizard pact, alliance, war), when a war began and the cities each
side held (`war_age`, `war_cities`), peace duration (turns in which no war will be declared), talk stage,
pending proposals, trade and research pacts. Per player: personality (Maniacal, Ruthless, Aggressive, Chaotic,
Lawful, Peaceful) and objective (Expansionist, Militarist, Perfectionist, Pragmatist, Theurgist).

The core keeps **no relation table**. It reports what happened (`DiplomacyEvent`: war declared, treaty broken,
gold given, battle losses, assault failed, fortress taken, wizard destroyed, enchantment and city spell cast,
subverted, ...). Each AI keeps its own opinion; the human sees the AI's friendliness for them (`Ai::feeling`) as
a word from *Hate* to *Harmony* (`(100 + rel) / 20`). At -90 or less, not at war, a wizard will not receive you.

The list screen (F5, R) shows contacts met: relation word, treaty ("Peace" while a promise holds), and rank by
army, magic and research.

## 3. Contact

Wizards meet by seeing another's city or visible unit, or by Nature Awareness. The first meeting brings a
greeting by personality.

## 4. What a player can do

Propose a wizard pact (relation above 10), alliance (above 50), peace, war on a third wizard or breaking an
alliance with one; threaten; break a treaty; give gold or a spell; trade; say good-bye.

- **Trade** (`ProposalKind::Trade { give, get }`): each side may give gold, a spell, a vault item, a unit of a
  kind and level (the giver picks which; `PickUnit`) and a hero. One gold = one research = one production = one
  mana. Worth is by the holder: a spell its research cost (+5% per book of the realm), an item its gold value
  (more to a wizard with a hero for it), a unit its production cost (+25% per level, more at war), a hero its hire
  cost plus level. The menu shows what each is worth to the other.
- **Counter-offers:** a pact, alliance, peace or trade may be answered with a price (`Counter`, up to
  `max_rounds`); a trade side left empty asks what the other would give or want.
- **Call to arms** (war on a third wizard, asked of an ally by one at war): join, refuse (breaks the alliance) or
  name a price once.
- **Expanded options** (setting `expanded_diplomacy`): **world map exchange** between partners (exploration
  only, no units, no meetings); **trade pact** (road trade with the partner's towns 2% per citizen; cap per town
  raised 1% per pact); **research pact** (wizards: each turn both get 3% of the two's research, +1% per shared
  book). Both pacts end with the treaty.

## 5. Opinion (the AI's)

Feeling and a lasting *hidden* regard, plus a broken-treaty flag, in the AI's memory (`Memory`), saved with the
plans. The first value comes from the two wizards' books (Life against Death bad, shared books good; setting
`color_wheel_relations` uses a realm wheel instead). Changed by events with no dice (random terms become their
average, fractions carried):

| Event | Effect |
|---|---|
| Pact or alliance in force | grows |
| Enchantments in force, city spells | by spell |
| Too many cities, units near its cities | falls (warning, grace, fine) |
| City taken, assault failed, battle losses | falls |
| Fortress taken, wizard destroyed | by whom it likes |
| Gifts, fair or good trades | grows |

Positive changes on a good relation and negative ones on a bad relation shrink; Lawful doubles negatives,
Maniacal exaggerates them; a Charismatic actor doubles the good and halves the bad. It drifts back to the default.

**Caster of Magic and Warlord** keep these rules and change numbers only (their `content/rules.ron`, and `ai_strategy.ron` in `crates/f4x-ai/mods/`): a pact from 0 and an
alliance from 40; a good deed counts the same whatever the feeling, and a bad one by a wizard liked no longer
counts double; the first feeling is 2 for each shared book less 3 for each point the alignments (Nature + Life -
Chaos - Death) are more than 4 apart; an agreed trade is worth 7; breaking a treaty costs nothing with the
bystanders. Lawful, Maniacal and Charismatic stay (both programs keep them). In Warlord a bad deed by one disliked fades in
steps of 20 points of feeling, not 25; enchantments and curses count as `Diplomacy.pas` and `Spells.pas` have them, not at all for a wizard who
keeps the same enchantment; and the great enchantments frighten everybody each turn (`threats`): the sum of their weights, less half
of one's books in a realm one of them helps, takes half of itself off the feeling for the keeper and adds a tenth to that for
every other wizard. Not taken, because they do not fit
these rules: scaling what computer wizards feel for each other after turn 150 (treats the human differently), a
rolled penalty for a human who breaks a treaty, the answer to an offer as one rolled score, patience, giving a
spell the receiver knows, and a hostility state of its own for the Spell of Mastery. Tribute rising by the turn is
not decoded; demands stay sized by fear.

## 6. War, peace, treaties

- **Only players end or begin treaties and wars** (9.2). The only automatic ends are those of a player who is
  gone.
- **Attacking a pact or alliance partner is refused** until the treaty is broken (`BreakTreaty`); the client asks
  "You have a treaty with X" first.
- **Breaking** a pact or alliance costs the breaker standing with every wizard (more for an alliance, doubled if
  Lawful) and with the victim.
- **War** sets relations very low. **Peace** grants a promise of `peace_turns` for both and lifts hostile city
  curses between them.
- **Trespassing:** a pact partner's fighting units within `trespass_distance` of your city, in sight, warn each
  turn (allies only with `allied_trespass_penalty`; settlers and engineers never). At warning
  `trespass_warnings` the owner chooses: break, declare war or overlook. Same for human and AI.

## 7. The turn

At each AI's turn its look (`Memory::look`) applies pacts, enchantments, city count, border units and drift.
Proposals are answered by the receiver when the master asks (`Controller::react`); a turn does not end before the
receiver was asked, and an unanswered one lapses as refused.

## 8. How the AI decides

No dice; every answer and offer follows from three values for each other player, the same for human and AI:

- **Friendship:** its opinion, plus fame, Charismatic, race and shared books. Makes it forgive, trade, ally.
- **Fear:** nearness times the other's military, plus remembered ruthlessness (razed cities, wars, broken
  treaties), which fades. A far weaker wizard grovels; an equal or weaker one strikes first.
- **Strategy:** weak reachable neighbours are prey; a shared enemy makes friends; weaker wizards unite against
  the leader or the Spell of Mastery caster.

**Strength** is tallied by the core for every player alike, once a round, whatever was explored (`world/tally.rs`):
**military** (army plus `war_turns` of city output at `gold_per_rating`) and **turns to Mastery**. The human sees
the same figures on the Astrologer.

- **Enemy and friend** values are reviewed every few turns: at most one **main enemy** (kept for `HOLD` turns);
  war is declared on it at `DECLARE`, never in a peace period or against a partner. Others are courted (pact,
  alliance, gift).
- **Peace score** = war weariness (battles and cities lost, idle turns) + strength gap + fear + friendship +
  strategy + personality - a young war. Offers at `OFFER`, accepts at `ACCEPT`, with a cool-down.
- **Answers:** pact and alliance by friend value; war on a third by liking the asker and disliking the third;
  threats and demands by fear and strength; calls to arms by support (may name a price); trades by worth and a
  margin that shrinks with friendship; never arming an enemy.
- **Initiatives** at its turn end: peace, war on a hated player, breaking or warning, then one of courting, a
  demand, a gift or a trade; calls on allies when at war.

Each AI remembers only what it saw; no AI reads another's memory.

## 9. Boundaries

### 9.1 Core and AI
The core checks legality and applies results. It never decides whether an AI accepts or starts a talk. Any
controller (scripted, remote, learned, human) answers the same proposals.

### 9.2 The game never changes a treaty
No war, peace or broken treaty by a game rule: not on taking a city, not by trespass, not by alliances pulling
in friends. Treaties change only by a player's command.
