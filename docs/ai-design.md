# The scripted AI

The hand-written strategic and battle AI (`crates/f4x-ai`). What the AI may know and do is `design.md`
section 8; diplomacy is `diplomacy.md`; tests are in `f4x-ai-test-design.md`; the learned AI is `learning-ai.md`.

## 1. Rules

1. **The AI plays like a human.** It reads only `PlayerView` (fog, remembered cities, known guards) and
   acts only through `Command`s. The one door is `gateway.rs`, which sends as the seat's own player:
   nothing in the AI calls `Game::apply` or `Seat::game_mut` (`clippy.toml` refuses them).
2. **Every computer player has an `Ai` and a seat** (`controller.rs`, `f4x-master`): wizards, the neutral race
   players (they play to win; only their magic differs) and the monsters (`monster.rs`, simple jobs).
3. **Deterministic.** No random numbers: every choice is a function of what the AI sees. Ties are broken by
   `rank.rs` (`total_cmp`).
4. **No tuning numbers in code.** Levers are in `crates/f4x-ai/content/`: `ai_strategy.ron` (override `AIS_<NAME>`)
   and `ai_battle.ron` (`AIK_<NAME>`). A rule of the game is not a lever; the AI reads it from the rules.
5. **Smarter means winning faster against other AIs.** Keep a change if the tests pass and the soak is no worse.
6. **One measure of strength**, the measured rating (`f4x_core::battle::power`, `combat.md`), used everywhere.
   Mobility (`f4x_core::unit::mobility`) is the second (scouts, strike parties).
7. **A party is nine.** A battle holds `max_battle_side` units a side and nobody joins later, so every plan to
   attack, gather, march or land counts the *party* (`view::party`, the strongest nine), not the stack.

## 2. The turn

`Ai::play_turn` (`lib.rs`, state in `turn.rs`; an attack can stop the turn for the battle and resume).

1. **Begin**: register units, drop stale plans, answer proposals and trespasses, statecraft (`statecraft.rs`,
   `diplo_b_*.rs`), hero and mercenary offers and equipping (`offer.rs`), taxes and farmers (`economy.rs`),
   spells and research (section 6).
2. **Units** (`dispatch::run`): first attacks (`attack.rs`), the jobs (section 3), attacks again for units that
   arrived with moves left, then the audit and crowding (`roles.rs`, `crowd.rs`).
3. **End**: city production (`economy.rs`, `builder.rs`, `forge.rs`, `garrison.rs`), what to give up when short
   (`shortfall.rs`), approaches to other wizards (`diplo_b_talk::approach`).

Plans are kept in `Ai` and saved with the game (`persist.rs`), so a save replays the same.

**Phase** (`phase.rs`): early, middle or win, read from what the wizard can see; it can go back. It sets the
power split, how many go raiding and how bold the armies are. From `planning.early_turn` to
`planning.late_turn` every player grows bolder.

**Objective and personality** (`objective.rs`) change emphasis, not ability: number of cities, army size, what
cities build, power split, research order.

**Plan clock** (`plan_clock.rs`): every plan is dropped after `plan_timeout_turns`. A safety net; a plan that
hits it is a bug.

## 3. Units, roles and jobs

Every unit has exactly one role in the player's army ledger (section 13). The **dispatcher** goes through the
open jobs once a turn in a fixed order and gives each the free units it needs:

0. a city in danger (`perimeter.rs`), under-defended cities (`reinforce.rs`);
1. settlers to sites, engineers to roads (`road.rs`), spirits to nodes (`meld.rs`);
2. escorts on unsafe ways (`escort.rs`);
3. scouts (`scout.rs`: the reachable square that shows the most unexplored ground);
4. the war (`war.rs`);
5. raiding parties for lairs, towers and nodes (`raid.rs`, `site.rs`);
6. transport: ships, landings, pickups, bridges (`naval.rs`, `pickup.rs`, `bridge.rs`).

A city is held as strongly as a share of the army of the strongest neighbour no treaty binds (`neighbour_guard`), and
builds or buys soldiers until it is; the shares are levers, 0 (off) except in Warlord. A city's base defenders hold
`Garrison` (`garrison.rs`); soldiers beyond that are in the pool. Wounded units rest (`recover.rs`). Idle units never
fill a square (`crowd.rs`).

## 4. War

Diplomacy decides **whether** to fight; the war plan **what** to attack; `assembly.rs` **how** a force gets
there; `attack.rs` **when**.

- **War plan** (`war_plan.rs`, `war.rs`): known cities of each enemy at war, with remembered defence and its
  age. The *war goal* is the prize (fortress or main city); the *next target* is the step toward it. Nothing
  unseen is guessed; an old picture counts against a target and first demands reconnaissance. A new target
  must beat the current one by a margin.
- **Attacks**: a stack beside a target attacks when the units that may attack are at least `attack_force`
  times as strong as the defence. The same lever sets the force gathered and what cities build toward. There
  are no thresholds by place, role or phase. A city of a player not at war is attacked only by the campaign
  force sent against it, which declares war first (`attack::may_declare`). A lost assault is remembered.
- **Gathering** (`assembly.rs`): travel time is the shorter of walking and going through a door (gates, a
  cleared tower, the campaign's crossing). All units of a target go to one square beside it, gathering first
  at a **rally point** on the way of the last unit to arrive, never in a city. Enough force marches; a march
  too long or with a changed target is called off.
- **Fronts** (`front.rs`): with `front_soldiers` idle soldiers a wizard opens another operation beside the campaign, a march
  or a landing with a target, port and time limit of its own, up to `most_fronts` in all and only on players it is at war
  with. Musters and marches belong to the operation of their target; one that ends frees only its own soldiers.
- **Sieges** (`siege.rs`): a tower no single stack can take is attacked by several, one after another in the same turn;
  guards that fall stay dead, their wounds heal. Waves add up by the square of their strength, so 16 stacks count as 4.
  The nearest soldiers that are enough gather on the squares beside the tower they get to, and strike when they are strong
  enough or nobody is still on the way. Only while no tower of the plane is open; with a rival's city in reach by land, only
  with idle soldiers for every front. A siege that kills nobody counts as a lost attack.
- **Special routes**: by sea (gather at the landing site; ships fetch walkers); raids (closest site first,
  wizard's spells counted); towers and Astral Gate in parties of at least `min_crossing`; Plane Shift when
  `min_shift` fighters stand together; gates cast near the rally point.
- **Ships**: a plan names a target, landing and port. The pickup planner fetches waiting units, groups for one
  landmass sharing a ship. A ship parked between two lands is a **bridge** walkers cross.
- **Razing** (`raze.rs`): a taken city is razed or kept by a score (temper, racial unrest, worth, how hard to
  hold, soldiers there). No dice; a city of the independents is never razed.
- **Monsters** scout, settle on unheld stands and attack cities.

## 5. Economy and growth

- **Production** (`builder.rs`): for a city with nothing, Housing or Trade Goods: garrison first, then settlers,
  the first building of the build order if it brings `first_gain` (more with each known technology that makes
  soldiers better, `arms_reform`), the way to the race's strongest unit in a
  military city, the rest of the build order.
  A city in danger (`Ai::threatened`) drops a building or settlers for soldiers at once and plans no settlers.
  Gold (`economy.rs::spend_gold`) buys settlers first, then soldiers for a city that is empty or in danger, at any
  price. Anything else waits for the lowest of the three prices (`buy_factor`); of those, what saves the most turns
  comes first. What would be ready next turn is not bought.
- **Build order** (`build_order.rs`): the economy itself says what the city would make with each building
  (`PlayerView::city_economy_with_building`), so a mod's building counts for all it does. A plan is worth what its
  buildings bring for the turns left of `horizon`; more production brings the rest sooner. The plan grows by the
  building (with what it needs first) that adds most for its cost, then neighbours swap while that helps. It is
  worked out again whenever a city is open, so no queue has to be kept up to date.
- **No idle soldiers**: with `most_idle` idle fighters, a city out of danger that has nothing left to build makes trade
  goods, not one more soldier.
- **Forge cities** (`forge.rs`) build a few strong units late in the game. The AI does not use the
  player's auto-builder; its plan per city is its own (`economy::plan_for`).
- **Settlers** (`city_site.rs`, `expand.rs`, `escort.rs`): one ranked list of sites on the explored map (land,
  growth, closeness, danger, crossing cost), rebuilt when cities change and every few turns.
  A city has the race of its settlers, so they come from the cities of the race that grows fastest
  (`economy.rs::leave_settling`), as long as such a city is out of danger, big enough and makes `settler_origin_share`
  of what the other makes.
- **Taxes and split** (`economy.rs`, `phase.rs`): the lowest tax with a small surplus; the smallest mana share
  covering upkeep, the rest research, a fifth skill; on the way to the Spell of Mastery see section 7.
- **Shortfall**: chooses what to give up (what costs most of the missing resource, then cheapest to replace);
  for gold, first sells buildings with an upkeep, in the order of `economy.sell_order`; one not
  in it is kept.
- **Heroes, items, mercenaries** (`offer.rs`, `craft.rs`): offers by the original's rules; an item is bought
  when worth its price; a hero takes the most useful item; Enchant Item and Create Artifact fill empty slots.
- **Neutral players** (`alchemy.rs`) turn all mana into gold.
- **Roads**: engineers link own cities, then lead toward the army's target.

## 6. Overland magic

- **Research** (`wizardry::research_value`): the spell worth most per research point (its worth now for one
  cast; a liked sort `like_share` cheaper). The Spell of Mastery comes first within `mastery_turns` or when racing,
  last before. The spells of `research.late` are worth nothing before `late_turn` and lose every tie.
- **Battle spells in research** (`spellhelper::BattleWorth`): the battle AI judges the spell's best cast in a sample
  fight of the wizard's strongest fighters against the strongest enemies it sees; that, times the casts the skill pays
  for (at most `battle_casts`), counts by what it is better than the best battle spell known, and at least by
  `more_battle_spells` of itself. A spell without a use in that fight is worth `least_battle_share` of a fighter. So a
  battle spell the battle AI cannot judge is never cast and hardly researched: teach it in `battle/cast.rs`.
- **Casting** (`wizardry.rs`, `spellhelper.rs`, `intent.rs`): one score for every spell (section 14). It saves
  up for summons, keeps a share of the reserve, and aims a finished spell (`resolve_paid`) or cancels it. While it saves
  for a creature it calls no lesser one. No size of army stops the summons, only a mana income that does not pay for the
  creature. A spirit that joins nodes is called when one has work, never as a fighter.
- **Intents are read from the effect**, not the spell number: the match over hooks has no catch-all, so a new
  effect needs a use before the code builds. Spells cast by other code are listed in `LEFT_ALONE`, checked by
  a test.
- **Narrow spells**, with levers in `magic`: Transmute, Dark Rituals, Spell Lock, Planar Seal (`niche.rs`);
  Move Fortress and Summoning Circle (`fortress.rs`); Enchant Road (`enchant_road.rs`: joins harbour, large
  and border cities and open towers to the fortress); Change Terrain (`change_terrain.rs`: first a rival's
  volcano, then desert or swamp that feeds a city, never leaving a city without forest, hills or mountains).
- **Mana for battles** (`budget.rs`): spare mana times the *stake* (city 1.0, lair 0.6, own ground 0.7, field
  0.3) times the *need* (1 for a close fight, down to 0.2 for one won anyway).

## 7. The Spell of Mastery

The AI takes it when offered, raises skill and mana while casting, sheds upkeep first and never abandons it.
From the day it is researched, `mastery.rs` works out the power split every turn: of all splits in steps of `split_step`
the one that ends the casting soonest, counting the research left, then a casting that pays each turn the lesser of the
casting skill (which grows with the points put into it) and the mana. Gold above `gold_kept` counts as the mana it
would buy, and so does the net gold income. So a rich wizard puts everything into skill, a skilled one into mana.

When a rival starts it (`Event::MasteryStarted`), `race.rs` compares turns needed: at least a quarter faster,
it races; else it declares war on the caster whatever the treaty and attacks that wizard's cities first.
`f4x-tools soak --grant-mastery TURN` tests the path. Not built: sabotage by spells, asking allies to join.

## 8. Diplomacy

The AI's part is in `diplomacy.md` section 8. Opinions (`opinion.rs`) and memories (`memory.rs`) belong to the
AI; the core only says what happened and never changes diplomacy by a rule of its own.

## 9. Battle AI

`battle/cast.rs` plays a side (`battle::play_side`; unseated battles use `f4x_ai::battle::brain()`): each
turn it casts if the wizard may, then orders units (`battle/order.rs`).

- **Spells**: every legal cast is scored by value removed or added per mana and the best affordable one is
  cast (section 15). Limits outside the score: casting skill, reserve less overland upkeep, the battle budget.
- **Units**: an attack is worth the share of the target it is expected to destroy less the share of itself the unit
  loses by it (`attack_preview`, both sides; `own_loss_share`), each times the worth of the unit as it stands, wounds
  included, with a bonus for shooters. A unit strikes or shoots what is worth most. A blow that costs more than it
  brings is struck only if waiting for the enemy's own blow costs more, or by an attacker whom nobody would strike: its
  turns are limited.
- **Ways** (`Ways`): one search over the whole field gives the moves to every enemy round mountains, water, holes and
  walls. The goal is the best exchange for the moves it takes, an enemy that can be reached before one that cannot.
  Units in the way are walked round if that costs no more than a turn, else the unit queues behind them.
- Wall crushers go for walls. A defender holds the walls unless `sally_strength_ratio` times as strong; a much weaker
  side (`flee_strength_ratio`) flees when enough of its worth gets away.
- `ai::baseline` is the fixed yardstick.

## 10. Levers

Both lever files are complete; a missing value is an error. `AIS_<NAME>`/`AIK_<NAME>` override for one run
(`overrides.rs`, `lever.rs`). Their types and loading are in `src/setting/`; their limits in `content/limits.ron`; a mod
of the game changes them in `crates/f4x-ai/mods/<mod id>/`, built into the crate too (`build.rs`; a mod made elsewhere
in its folder `ai/`). They are the AI's own: `f4x-def` and `f4x-core` know nothing of them. A loaded
`Content` carries them (`Content::attach`), put there by `f4x_ai::setting::load_game`, which every host that plays with
mods uses. The learned battle AI uses the scripted one as baseline and expert.

## 11. Measuring

- **Soak** (`f4x-tools soak`): deterministic games of AIs; reports winners, battles, cities, wars, refused
  orders, dropped plans, failed settlers, units adrift, spells cast. `--grant-mastery`, `--mastery off`,
  `--from SAVE`, `soak-diff`. Long runs go through `scripts/cool_run.sh`.
  The current numbers: `KNOWLEDGE.md`, "What 400 games of the AI look like"; all tables in `docs/soak-baseline.md` (local, not in git).
- **New against old** (`soak-versus`, `scripts/ai_battle.py`): `scripts/fork_ai.py` freezes the AI as
  `crates/f4x-ai-ref` (git-ignored) with all its settings, those of the mods too; a run with a mod whose AI settings
  only the live AI has is refused. The tool never forks it itself, so a run never
  compares the AI to itself. Each side fights its battles with its own battle AI. `AIS_`/`AIK_` change the live AI alone;
  the reference reads `AIRS_`/`AIRK_`.
- **Battle orders, new against old** (`python3 scripts/ai_battle.py duel orders`): the same fights twice, the two AIs
  changing sides, on open ground, hills, round a ridge or a chasm, and at a city with and without walls. About a minute
  with the build; a null test gives 0 on every line.
- **Battle strength**: the scripted AI against `baseline`, both sides of the same armies.
- **Refused orders** are logged (`--refused-log`, `scripts/refused_summary.py`).

## 12. Known gaps

Tracked as tasks: complex war (pincers, several groups, screens), armies across planes by ship, rally square
safety, retraining the learned AI. The economy limiting a war is balance, not AI.

The mods, still to be taught: overland spells and summons rated 0 or never picked, battle spells of the mods, and a large
sample of games by race and retort. The games against the reference of December 2026 used Warlord's old, too cheap Spell of
Mastery; play them again before reading anything into how Warlord is won.

## 13. The unit registry

Records: `f4x-core/src/unit/task.rs`; walking: `unit/task_walk.rs`, `unit/travel.rs`; rules that fill them:
`f4x-ai/src/roles.rs`.

### 13.1 Rule

Every owned unit has **exactly one role** in the registry at all times. Nothing is derived and no routine keeps
its own unit lists; routines ask the registry and claim through it. A released unit becomes `AwaitingOrders`.

The registry maps a unit's `Serial` to one `Assignment` in the player's army ledger (`ecs-structure.md` 3.12).
The AI keeps no copy: it reads the ledger and changes it by `Command::Task` (so saves and replays hold every
change). Base roles of all units are written by one `set_bases` command, only where they differ.

Assignment fields: `role`; `since`; `to` (target square); `objective` (what a raid, march or perimeter unit
goes against); `party` (group id); `with` (the one unit it is tied to: rescuing ship, escort's charge,
healer); `planned` (plan start, for the plan clock); `crossing`, `boarding` (how to reach `to` when it cannot
walk); `last_pos`, `stuck` (standstill count).

### 13.2 Roles, by priority

| Role | For | Module |
|---|---|---|
| `Rest` | wounded soldier mending (healer `with`, or city / safe square `to`) | `recover.rs` |
| `Settle` | settler walking to a site | `expand.rs` |
| `TransportReady` | ship full with planned passengers, not yet sailed | `pickup.rs` |
| `Transporting` | ship sailing with its load | core `unit/voyage_walk.rs` |
| `SeaParty` | fighters a sea scout carries ashore | `scout.rs` |
| `PlanarScout` | scout walking to a tower to change plane | `scout.rs` |
| `TransportSpace` | ship with a target and room left | `pickup.rs` |
| `Perimeter` | soldier against an enemy in a city's zone | `perimeter.rs` |
| `Reinforce` | soldier to an under-defended city | `reinforce.rs` |
| `Raid` | against a tower, node or lair | `raid.rs`, `naval.rs` |
| `March` | against a city | `war.rs` |
| `Muster` | walking to a rally point | `raid.rs`, `war.rs` |
| `Escort` | guarding a settler, engineer or spirit | `escort.rs` |
| `Meld` | spirit to an open node | `meld.rs` |
| `Road` | engineers building a road | `road.rs` |
| `Scout` | scouting by land or sea | `scout.rs` |

**Base roles** (`Role::is_base`), given by the audit where no routine has a task; any claim takes them over:
`MoveTo` (a plain walk), `Garrison` (soldier in an own city), `TransportFree` (idle ship),
`AwaitingOrders` (soldiers so are *adrift*, others *unassigned*).

- `claim(unit, role, turn, to)`: refused if the unit holds a role of equal or higher priority; so a unit never
  has two. `release` hands back only the named role. `assign` sets the exact holders of a role.
- **Groups** share a `party`: a pickup ship (`with` on the passengers, `boarding` tile), a sea scout's party,
  an escort (`with` the charge; released when the charge stops holding `Settle`, `Road` or `Meld`).
- A settler bound over the sea holds `Settle` tagged `Crossing::Sea`; ships fetch settlers first.
- Units that cannot walk to their target are tagged `Crossing::Sea` or `Crossing::Plane`, keep role and
  target, and wait for ships, a tower or a spell.

### 13.3 Dispatcher and audit

1. **Register** (`roles::register`): new units get a base role at once.
2. **Revalidate**: missions that are over (site gone, ground seen, node taken, city lost) are released; units
   that lost their walk are sent on.
3. **Jobs** in section 3's order, taking only free units.
4. **Audit** (`roles::audit`): tidy, sync, and report `Event::RolesAudited { adrift, unassigned,
   unregistered, reset }`. It sends nobody.

**Orders**: the AI records the task first, then has core walk the units (`Command::WalkTasks`); no way gives
the task back (a full square keeps a march for the next turn). Core's helper walks toward
`World::task_destination`; `Raid`, `March`, `Perimeter` and `Muster` use gates, towers and the crossing.
`Command::CheckTasks` and the ship checks (`Passengers`, `Boarding`, `Voyages`, `Bridges`) keep walks and
voyages going; failures are events (`PassengerLeft`, `BoardingBlocked`, `HelperOrderFailed`). Walks run at
once and at the end of each turn, and the end-of-turn walk never attacks (`game-flow.md` 3.2). Human tasks use
the same tags and helper. The AI itself orders only: a chosen bridge ship, a scout put ashore, a walk onto an
unguarded site, monsters, road work, plane shift and clearing orders.

Boarding and landing squares hold no guarded site and no hostile in sight. A free ship after the ship jobs
with new ground in reach scouts (`scout::spare_ships`) and is recalled when a unit waits for a ship.

### 13.4 Escort, road, perimeter, meld, rest

- **Escort**: a settler gets the strongest free soldier its city can spare above `garrison_wanted`; they walk
  as one stack. Spirits, healers, weak heroes alone and engineers near rival cities are escorted too. A settler
  or spirit without an escort does not set out while an enemy is within `escort_enemy_near`.
- **Road**: an idle engineer in an own city builds a road to one of the nearest three own cities within 12
  squares lacking one; else walks to an unchecked city; else extends up to 8 squares toward the campaign
  target or nearest tower. One city builds engineers while there is road work and none lives.
- **Perimeter**: the zone of a city is the 21 worked squares plus towers and nodes within 4. Free soldiers
  within 6 and holders gather beside an enemy stack if together `attack_force` times as strong (peaceful
  players only if open to war); if the city is stronger defending they join the garrison.
- **Meld**: a spirit takes the nearest open node (not warped, not own, no guards), gives it up after standing
  still four turns. A spirit without a node scouts.
- **Rest**: a soldier below `rest_percent` goes to a healer (`healer_range`), else a city (`rest_city_range`),
  else stays; with an enemy within `rest_enemy_near` only farther from it.

### 13.5 Musters

One record per muster (kind, rally square, objective, start turn); members hold `Muster` with its id.
**Raid** muster: enough soldiers are in range but no party together; ends at the rally or after `muster_turns`;
none starts while another gathers or the empire is being built. **Campaign** muster (one per
operation): ends when the march leaves, the target changes or the operation ends; a landing muster waits for its ships.

### 13.6 Production reads the registry

`economy::cities` counts roles once a turn (`Roster`): with 4 or more soldiers awaiting orders it builds no
more; a campaign with nobody marching builds attackers; no ship is built while free ships hold the waiting
units, else the port nearest them builds one; units tagged `Crossing::Sea` with no ship also ask the wizard
for a crossing spell; too few scouts and no spare soldier builds the fastest cheap fighter.

### 13.7 Adding a role

Add the `Role` variant and its place in `priority`; `claim` where the task starts and release where it ends;
make routines that must leave such units alone ask `has_role`; add it to the table and test the claim.

## 14. Rating overland spells

Each spell is a worth in spearmen over its lifetime mana at its best target (`spellhelper::worth_at`,
`lifetime_mana`), worked out once a turn (`wizardry::appraise`) and used by casting and research. A spell the
pool cannot pay is not aimed (summons are, for saving up). `f4x-tools spell-values [--rules NAME] --from SAVE` prints the
values. The cast score is worth ÷ lifetime mana, × `need_multiplier` if it answers a present need
(`wizardry::in_need`), × the objective's liking (1 + `boost_step` × boost).

**The measure.** An output of X resources a turn is worth
X × `upkeep_turns` × `output_time_value` ÷ `resources_per_rating` spearmen (`ai_strategy.ron`,
`spell_value`). Effects on the AI's own side count in full, on a rival at war at `harm_weight`, others not at
all.

| Family | Valued as |
|---|---|
| City defences (walls, wards) | the spell's share (table in `spell_value`) × (city + garrison worth), × `calm_defence` with no enemy near |
| Strikes (Ice Storm, Earthquake, Armageddon, ...) | core's loss preview (`World::strike_preview`): units killed at worth, wounds at `wound_share`, buildings at cost, citizens and land at output; own losses count in full; lasting strikes: one turn × `upkeep_turns` × `output_time_value` |
| Spells on every unit (Crusade, Eternal Night, ...) | the `army_spells` table: a share per unit group (may be negative), `rivals` share for units of wizards at war; Doom Mastery by future trained units, Zombie Mastery by `zombies_at_war` when at war |
| Global enchantments on units without a row in `army_spells` (most of the mods') | one more enchantment on each fighter it makes better (`World::global_sway`), less on each it makes worse; on rivals at war at `harm_weight`; a battlefield or battle spell of its own (`intent::fights_along`) as an enchantment against every enemy in sight |
| Spells that give the units a city trains something | the soldiers the city will train × the share that gets the gift (chance, building, ore) × one enchantment (`spellhelper::gifts_share`) |
| Nature's Eye, Detect Magic, Awareness, Aura of Majesty, Subversion, Planar Seal, Summoning Circle | levers (`standing_worth`), by personality for Aura of Majesty; Detect Magic only with Spell Blast, Awareness once |
| Ending a rival's spell (Disjunction, Disenchant, Spell Binding, Spell Blast) | what the spell costs us (`held_spell_cost`) × `World::dispel_odds`; Spell Binding adds its worth to us; Spell Blast needs to see the cast |
| Counter spells (Suppress Magic, Tranquility, ...) | `counter_spell` × the share of rival spellbooks in the realms acted on, less the caster's own if struck |
| Land (Change Terrain, Transmute, Raise Volcano, Corruption, Warp Node) | change of city output (`World::square_change`, `power_change`); a foe's figures are estimated |
| Move Fortress, Enchant Road, Earth Lore | economy with the fortress moved; `road_square` per enchanted road square; `explored_square` per square shown |
| Curses on a wizard (Drain Power, Cruel Unminding) | expected loss as cost or output (`wizard_curse_worth`) |
| Movement spells (Word of Recall, gates, Water/Wind Walking, Flight) | `move_share` × worth of the units carried, so the cheapest way ranks first |
| Cures, Stasis, Spell Lock, Chaos Channels, Dark Rituals, Resurrection | hit points healed; enemy units held (`stasis_share`); guarded enchantments (`spell_lock_share`); mean mutation gain; city preview; the hero raised |

## Outside the score

Rules, not values, for these spells: the Spell of Mastery (cast once the wizard goes for it), the Spell of
Return (when banished), Spell Blast on a rival's Spell of Mastery, Time Stop (cast when the pool pays it and
keeps it `time_stop_turns` turns, unless researching or casting the Spell of Mastery), Enchant Item and
Create Artifact (their own logic).

## 15. Valuing battle spells

`ai_battle.ron` holds the shares; they are tuned by duels.

| Effect | Value |
|---|---|
| Damage | the game's own odds (`preview_spell_damage`), kill first |
| Slay | odds the save fails × the creatures it can destroy |
| Curse with a save | odds it lands; Shatter's cap counts as a curse |
| Hold (Web, Confusion, Black Sleep) | `hold_share` of the unit |
| Takeover (Possession, Creature Binding) | `steal_share`: enemy loses, we gain |
| Lasting gift or stat change | share of the unit's worth |
| Summons | share of the creature's strength |
| Field spells, walls, dispels, recalls, ground spells, raising, Life Drain, own unit casts | own rules; unit casts keep `worth_floor` |

The wizard has no worth floor: the best cast affordable is made. The test
`every_battle_spell_has_a_value_or_waits_for_what_it_needs` lists the spells without worth in a plain duel
and why.
