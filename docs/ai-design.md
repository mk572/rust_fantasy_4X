# The scripted AI

How the hand-written AI players work: the strategic AI and the battle AI (`crates/f4x-ai`). This is a
summary of the current design. The history, the early soak tables and the plans of finished tasks are in
[`archive/ai-design.md`](archive/ai-design.md) (the state of December 2026). Open work is in `TASKS.md`.

Other designs the AI is built on:

| Doc | Subject |
|---|---|
| [`ai-unit-registry.md`](ai-unit-registry.md) | The roles of units, the army ledger, orders |
| [`ai-diplomacy-b.md`](ai-diplomacy-b.md), [`diplomacy.md`](diplomacy.md) | Diplomacy: regard, stance, talk, treaties, trade |
| [`overland-spell-ai.md`](overland-spell-ai.md) | How the overland spells are rated (one score) |
| [`battle-spell-ai.md`](battle-spell-ai.md) | How each battle spell is valued |
| [`player-knowledge.md`](player-knowledge.md) | What a player may know (the view) |
| [`f4x-ai-test-design.md`](f4x-ai-test-design.md) | How the AI is tested |
| [`soak-baseline.md`](soak-baseline.md) | The current soak numbers |
| [`learning-ai.md`](learning-ai.md) | The learned AI (separate; stale) |

## 1. Rules

1. **The AI plays like a human** (`design.md` section 8). It reads the game only through `PlayerView`, which
   holds what the player may know (fog, remembered cities, known guards), and acts only through
   `Command`s. The one door is `gateway.rs`: nothing else calls `Game::apply` or `Seat::game_mut`, and
   `clippy.toml` refuses them. Where the original's AI knows more (the whole map), ours does not.
2. **Every player a computer plays has an `Ai` and a seat** (`controller.rs`, `f4x-master`): wizards, the
   neutral race players (they play to win like wizards; only their magic differs) and the monsters
   (`monster.rs`, their own simple jobs).
3. **Deterministic.** The AI draws no random numbers; every choice is a function of what it sees, so a game
   replays exactly. Ties are broken by `rank.rs` (`total_cmp`, finite scores asserted in debug builds).
4. **No numbers in code.** Every tuning number is a lever in `f4x-def` content: `ai_strategy.ron` for the
   strategic AI (override: environment `AIS_<NAME>`), `ai_battle.ron` for the battle AI (`AIK_<NAME>`). A
   rule of the game is not a lever; the AI reads it from the rules as the game does.
5. **Smarter means winning faster against other AIs.** A change is kept if the tests pass and the soak does
   not get worse (section 9).
6. **One measure of a unit's strength**, the measured rating (`f4x_core::battle::power`, `combat-rating.md`),
   used by the strategic AI, the spell helper, the builder and the battle AI. Mobility
   (`f4x_core::unit::mobility`) is the second measure (scouts, strike parties).
7. **A party is nine.** A battle holds `max_battle_side` units a side and nobody joins once it begins, so every
   plan that attacks, gathers, marches or lands counts and moves the *party* (`view::party`: the strongest
   nine), not the whole stack.

## 2. The turn

`Ai::play_turn` (`lib.rs`; the state of the turn is in `turn.rs`, so an attack can stop the turn for the master to
fight the battle and go on afterwards). Three stages:

1. **Begin** (`begin_turn`): register the units, drop stale plans, answer proposals and trespasses, the
   statecraft (`statecraft.rs`, `diplo_b_*.rs`), hero and mercenary offers and equipping heroes
   (`offer.rs`), taxes and farmers (`economy.rs`), then the spells and research (`wizardry.rs`,
   `spellhelper.rs`, `intent.rs`, section 6).
2. **The units** (`dispatch::run`): the first round of attacks (`attack.rs`), the jobs of the dispatcher
   (section 3), the second round of attacks for units that arrived with moves left, then the audit and the
   crowd (`roles.rs`, `crowd.rs`).
3. **End** (`end_turn`): what the cities build (`economy::cities`, `builder.rs`, `forge.rs`, `garrison.rs`),
   what to give up when short (`shortfall.rs`), and the approach to the other wizards
   (`diplo_b_talk::approach`). Items are made in the spell step (`craft.rs`) and settlers are placed by the
   jobs (`city_site.rs`, `expand.rs`).

Plans are kept in the `Ai` and saved with the game (`persist.rs`, `Ai::remember` and `recall`), so a save
replays the same.

**Phase** (`phase.rs`): where the wizard stands (early, middle, the win phase), read from what it can see, never
from a counter; it can go back. It sets the power split, how many go raiding and how bold the armies are.
From `planning.early_turn` to `planning.late_turn` every player grows bolder (attacks want less force, garrisons
less, war is declared at a lower enemy value).

**Objective and personality** (`objective.rs`, `archive/ai-objectives.md`) change emphasis, not capability: how
many cities, how big an army, what the cities build, the power split and the research order.

**Plan clock** (`plan_clock.rs`): every plan has a time limit (`plan_timeout_turns`) and is dropped when it is
not resolved. It is a safety net, not a fix: a plan that hits it is a bug to find.

## 3. Units, roles and jobs

Every unit has exactly one role, kept in the army ledger of the player (`ai-unit-registry.md`; `roles.rs`).
A claim is refused for a unit that holds a role of equal or higher priority. A unit with nothing to do
awaits orders where it stands.

The **job board** (`dispatch.rs`): once at the end of the turn the dispatcher goes through the open jobs in a
fixed order and gives each the free units it needs; what no job takes stays waiting:

0. a city in danger (`perimeter.rs`: the soldiers a city can spare deal with what stands in its zone);
   under-defended cities get soldiers (`reinforce.rs`);
1. settlers to their sites, engineers to roads (`road.rs`), spirits to nodes (`meld.rs`);
2. escorts for settlers and engineers on an unsafe way (`escort.rs`);
3. scouts (`scout.rs`: the reachable square that shows the most unexplored ground, nearer first);
4. the war (`war.rs`);
5. raiding parties for lairs, towers and nodes (`raid.rs`, `site.rs`);
6. transport: ships, landings, pickups, bridges (`naval.rs`, `pickup.rs`, `bridge.rs`).

A city's base defenders hold the role Garrison and are not in the pool; the soldiers beyond what the city
needs are (`garrison.rs`). Wounded units rest (`recover.rs`). Idle units never fill a square
(`crowd.rs`). The end-of-turn audit finds soldiers with no role and counts them (the soak shows
`units adrift`).

## 4. War

**Whether** to fight is diplomacy's (section 8). **What** to attack is the war plan; **how** a force gets there is
`assembly.rs`; **when** to attack is `attack.rs`.

- **War plan** (`war_plan.rs`, `war.rs`): lists the known cities of each enemy at war, with the remembered
  defence and the age of that picture, and rates each on two scales. The *war goal* is the prize (a fortress
  or a main production city, weighed by closeness and reach); the *next target* is the step toward it (on
  the route, a foothold, weakly held, near our units). Anything unseen is unknown, not guessed; an old
  picture counts against a target, and a target not seen recently is first a recon demand for a fast scout.
  A better target must beat the one in hand by a margin, so the plan does not swing. Not built: pincers,
  several groups at once, screens (task 651).
- **Attacks** (`attack.rs`): the one place an AI player decides to attack on the map. A stack beside a target
  attacks when the units that may attack it are at least `attack_force` times as strong as the defence (the
  best nine fight). The same number sets the size of the force the campaign gathers and what the cities
  build towards. There is no threshold by place, role or phase. A city of a player not at war is attacked
  only by the campaign force sent against it, which declares war first; war is the AI's own decision
  (`attack::may_declare`, `diplo_b_stance::open_to_war`), the game declares none. A lost assault is
  remembered with the party's strength (`site_losses`).
- **Gathering a force** (`assembly.rs`): travel time to a square is the shorter of the walk and the way through
  a door (Earth Gate, Astral Gate, a cleared tower, the campaign's crossing). Every unit sent against a
  target goes to **one square beside it**; before that the force gathers on a **rally point** on the way of the
  unit that arrives last, so gathering does not slow the army. When the force is enough, the units on the
  rally point march (`Role::March`). A march that takes too long or whose target changes is called off.
- **Special routes:** across the sea (the landing site is where the force gathers; walkers with no way are
  tagged `Crossing::Sea` and the ships fetch them); raids (the sites one by one, closest first, with the
  wizard's spells counted in the party's strength); a tower or an Astral Gate (cross in parties of at least
  `min_crossing`); Plane Shift (gather on a square that is no city and cast when `min_shift` fighters
  stand there); Earth Gate and Astral Gate cast near the rally point.
- **Ships** (`naval.rs`, `pickup.rs`, `bridge.rs`): a plan names a target, a landing and a port. Units that
  cannot walk to their target wait for a ship and the pickup planner fetches them, groups bound for one
  landmass sharing a ship. A ship parked between two lands can be a **bridge** the walkers cross as
  over land. Idle ships scout. Settlers cross by sea too (`city_site.rs` ranks overseas sites below home
  ones). Open: a second ship at once, armies across planes by ship.
- **Razing** (`raze.rs`): after an attack, a city just taken is razed or kept by a score (temper, racial
  unrest, worth of the land and buildings, how hard it is to hold, the soldiers there). No dice; a city
  of the independents is never razed.
- **The monsters** (`monster.rs`) scout, settle on a stand nobody holds and attack cities.

## 5. Economy and growth

- **Production** (`builder.rs`): at the start of its turn the AI looks at a city with nothing, Housing or
  Trade Goods and picks: the garrison first, then the basics (gold, production, food), settlers, the way to
  the race's strongest unit in a military city, then the city's specialty. **Forge cities** (`forge.rs`)
  build a few strong units in the second half of the game. The army wanted and the number of cities are
  levers moved by the objective.
- **Settlers** (`city_site.rs`, `expand.rs`, `escort.rs`): one ranked list of the places on the explored map
  where a city can go (land worked, growth, closeness, danger, crossing cost), rebuilt when a city is
  founded or lost and every few turns; settlers are assigned to it and walk with an escort when the way is
  not safe.
- **Taxes and the split** (`economy.rs`, `phase.rs`): the lowest tax that leaves a small surplus; the power
  split is the smallest mana share that covers the upkeep, the rest research, a fifth skill (half mana and
  half skill while the Spell of Mastery is cast).
- **Shortfall** (`shortfall.rs`): when it runs short of mana, gold or food, the AI chooses what to give up
  itself (what costs the most of the missing resource, then what is cheapest to replace); gold first by
  selling buildings that do it no good.
- **Heroes, items, mercenaries** (`offer.rs`, `craft.rs`): hero and mercenary offers are taken by the
  original's rules; a merchant's item is bought when worth its price; a hero takes the item of most use to
  it; Enchant Item and Create Artifact fill a hero's empty slot.
- **Neutral players** (`alchemy.rs`): no wizard and no use for mana, so a neutral player turns all of it into
  gold.
- **Roads** (`road.rs`): engineers join the own cities, then lead toward the army's target.

## 6. Overland magic

- **Research** (`wizardry.rs`): the cheapest in turns, adjusted by the objective (a liked sort of spell costs
  less) and by what the wizard lacks (a first summon or combat spell is cheaper). The split follows from
  research and upkeep.
- **Casting** (`wizardry.rs`, `spellhelper.rs`, `intent.rs`): the AI decides what it wants to spend mana on, an
  *intent*, and the spell helper rates the spells it knows for that intent and returns them best first. It
  never names a spell. **One score:** every spell is a worth in spearmen over its mana over its life
  (`overland-spell-ai.md`): a summon by its creatures, a spell on a city by what it changes in the city's
  figures (`city_economy_with_spell`, every resource alike), a global enchantment by what it does to the
  wizard's cities and units and, weighted, what it takes from enemies. A spell is paid over as many turns as
  the casting skill needs, with a share of the reserve left over; one waiting for its aim is aimed when done
  (`resolve_paid`) or given up (`CancelCast`).
- **Intents are read from the effect**, not from a spell's number (`intent.rs`): the match over a hook's enum has
  no catch-all, so a new effect has to be given a use before the code builds. The spells cast by other code
  are listed in `LEFT_ALONE` (`wizardry.rs`), and a test keeps the list true.
- **Spells for narrow situations**, each with levers in the `magic` group:
  Transmute, Dark Rituals, Spell Lock, Planar Seal (`niche.rs`); Move Fortress and Summoning Circle
  (`fortress.rs`); Enchant Road (`enchant_road.rs`: joins harbour, large and border cities and open towers to
  the fortress's network, a cast for every five squares); Change Terrain (`change_terrain.rs`: first another
  wizard's volcano, then desert or swamp to feed a city, then forest, hills or mountains in a city at its
  largest size, never leaving a city without its forest, hills or mountains). Details of these are in
  `archive/ai-design.md` sections 16 to 18.
- **Mana for battles** (`budget.rs`): the strategic AI sets what a battle it starts may take from the reserve:
  the spare mana times the *stake* (city 1.0, lair 0.6, own ground 0.7, open field 0.3) times the *need* (full
  for a close fight, falling to 0.2 for one won anyway).

## 7. The Spell of Mastery

The win spell can be researched (a per-wizard cost that falls as other spells are learned), and cast
(paid over turns by the casting skill, winning at once when paid). The AI takes it in research when offered, raises
skill and mana while casting, sheds upkeep first and never abandons the cast (`wizardry.rs`). When a rival
starts casting it (`Event::MasteryStarted`), `race.rs` compares the turns each side needs: if the AI is at
least a quarter faster it races (cancels other casting, takes the spell first); if not, it declares war on
the caster whatever the treaty and its campaigns go for that wizard's cities first. `f4x-tools soak
--grant-mastery TURN` tests the whole path. Not done: sabotage by spells, asking allies to join.

## 8. Diplomacy

Diplomacy system B is the only one (`ai-diplomacy-b.md`). Every other wizard gets three values (`diplo_b.rs`:
friendship, enmity and a regard), a weariness of each war and one peace score. Every few turns `diplo_b_stance.rs`
gives each an enemy value and a friend value: at most one **main enemy** (kept for a while) gets a war; the
rest are courted by a pact, an alliance or a gift. `diplo_b_talk.rs` rates what the AI is asked and what it
says at the end of its turn, with no dice; the same rules answer the human. `bargain.rs`, `trade.rs`,
`econ_pact.rs`, `map_swap.rs` and `war_call.rs` price treaties, trades, map swaps and calls to arms.
Opinions (`opinion.rs`) and memories (`memory.rs`) belong to the AI; the core only says what happened. The
core never changes diplomacy by a rule of its own (only players and AIs do).

## 9. Battle AI

`battle/cast.rs` is the brain a seat plays its side with (`battle::play_side`); for battles no seat plays, the host
names `f4x_ai::battle::brain()`. Each turn it (1) casts, if the wizard may, then (2) gives unit orders
(`battle/order.rs`).

- **Spells** (`battle/cast.rs`, `battle-spell-ai.md`): every legal cast is scored by the value it removes or adds
  per mana, and the best affordable one is cast. A blow is valued by the game's own odds
  (`Battle::attack_preview` and `preview_spell_damage`, so the AI never works out odds itself); a curse by its
  share times the chance of a failed save; a lasting gift by a share of the unit's worth; a field spell, a
  wall, a dispel, a recall, the ground spells and a unit's own casts by their own shares. The limits are
  outside the score: the casting skill, the reserve less the overland upkeep, and the budget of section 6.
- **Unit orders** (`order.rs`): a target value (damage dealt less damage taken, a threat bonus for shooters,
  sticking to the target), focus fire by shooters, melee on the most valuable, no stepping where it is hit by
  more than it hits, shooters keep their distance, fliers go round walls, wall crushers go for the wall.
  A defender holds the walls unless it is `sally_strength_ratio` times as strong; a side much weaker
  (`flee_strength_ratio`) flees when enough of its worth gets away.
- **Measured:** spells made the difference in mirrored fights, the unit tactics are not shown to win. `ai::baseline`
  is kept as the yardstick.

## 10. Levers

Both groups are complete files in `f4x-def/content`; a value left out is an error. `AIS_<NAME>` and `AIK_<NAME>`
override one for a run (read once; an unknown name is reported on stderr); `overrides.rs` and `lever.rs` hold
them. The learned battle AI uses the scripted one as its baseline and expert, so a change to it moves their
numbers.

## 11. Measuring

- **Soak** (`f4x-tools soak`): games of AIs against each other, deterministic. It prints per game who won and
  how, battles, cities taken, wars, refused orders, plans dropped, settlers that failed, units adrift and the
  spells cast and never cast. `--grant-mastery`, `--mastery off`, `--from SAVE` and snapshots with
  `soak-diff` help. The current numbers are in [`soak-baseline.md`](soak-baseline.md). Long runs go through
  `scripts/cool_run.sh` (`CLAUDE.md`).
- **New against old** (`soak-versus`, `scripts/ai_battle.py`): `scripts/fork_ai.py` freezes the AI as
  `crates/f4x-ai-ref` (ignored by git, outside the workspace); `soak-versus` plays reference only, new in each
  half of the seats, and new only. The reference is never forked by the tool itself, so a run never compares
  the AI with itself.
- **Battle strength:** a test fights the scripted AI against `baseline` on both sides of the same armies.
- **Refused orders** are logged (`--refused-log`, `scripts/refused_summary.py`); a refusal the AI expects is
  not counted. A panic names the seed, the turn, the player and the last order.
- **Tests** (`f4x-ai-test-design.md`): on the shipped content, any seed.

## 12. Known gaps

The tasks in `TASKS.md` track them; the main ones: complex war (pincers, several groups, screens), armies
across planes by ship, the safety of rally squares, the learned AI (retraining, `learning-ai.md`), and the
economy as the limit of a war (balance, not AI).
