# Combat

Rules of the tactical battle: `crates/f4x-battle` (the fight itself) and `f4x-core/src/battle/` (the link to
the overland world). The numbers are content: `battle.ron` (dice, weapon metals, field and battle spells,
walls, deployment, movement), `abilities.ron`, `spells.ron`, `rules.ron`. Shipped values are quoted here for
orientation. Original behaviour was taken from the help text and ReMoM (`Combat.c`); deliberate differences
are in `divergences.md`.

## 1. The model

A **battle is a separate record** with its own small world, built from facts the overland gathers
(`BattleFacts`: units, ground, city and its spells, wizards). Its units copy overland units; numbers are
worked out on demand, never stored.

- `Command::BeginBattle { attackers, defenders }` starts it: wounds carry over, the defender's square gives
  the field, sides deploy on opposite edges.
- `Command::Battle(BattleCommand)` carries out orders and returns `Event::Battle(..)`.
- When a side has no active unit, the overland reads the `BattleOutcome` and writes it back (wounds, deaths,
  items, spoils, relations, fleeing, the winner moving in, raised undead, conquest).
- A battle in progress is saved with its world (random stream as seed and draws); a load refuses a battle that
  disagrees with its world.
- At most `max_battle_side` units (9) a side.

### After the battle

Each surviving normal unit and hero of the winner gains 2 xp per enemy unit that died (fled ones give
nothing). Fame: the winner gains 1 for four or more kills and 1 for a very rare foe (a dead fantastic unit
costing 600 or more); the loser loses the same, and `(level + 1) / 2` for each hero lost. A neutral race
player counts as the average fame of the living wizards. The loser's hero items are loot.

## 2. Attack resolution

- **A die** has 100 sides and hits on 71 to 100. Everything that adds to hit or to block is stored in percent points
  and lowers that number by as much. A blow never hits less than 10% of the time (`least_hit_percent`); a block has
  no least chance (ReMoM `Combat_Roll_Damage_Dealt`, `Combat_Roll_Damage_Blocked`; the Windows program's rolls agree).
- **Shown** as in the originals: ten percent are "+1 To Hit" (`plus_percent`); what is no whole plus is shown in
  percent ("+15% To Hit"), and so are totals. The numbers in this document that have no % sign are such pluses.
- A figure rolls its strength in dice; the defender rolls defence dice on the same terms; hits left over are
  damage.
- **Damage** fills the front figure first; overflow passes to the next, which rolls defence afresh. The front
  figure's damage is carried.
- **Melee order:** the attacker's gaze; its thrown or breath attack; the defender's gaze; the attacker's blows if it has first strike (and the defender
  does not negate it); the defender's reply; else the attacker's blows with the figures it has left.
- **Ranged attacks:** `Stat::Ranged` is a shot (`Missile` or `Magic`, uses ammunition); `Stat::Thrown`
  (and `ThrownSecond`) is a thrown weapon or breath made first in melee without ammunition; `Stat::Gaze` is
  the strength of a gaze (an ability whose `thrown_attack` says `gaze: true`), apart from the others. A unit
  may have all of them. Modifiers to ranged apply to thrown and gaze too.
- **Gaze:** looks once, hasted or not. Its stoning and death parts make each enemy figure resist and need no
  strength. A doom gaze's strength strikes once for the whole unit; other gaze strength once per figure.
- **Shots** draw no reply. Arrows, slings and boulders lose 1 to hit per three squares (at most 1 with long
  range); spell shots do not.
- **Ammunition** refills each battle. A spell caster with a magical ranged attack shoots from mana
  (3 a shot).
- **Ground against flyers:** setting `melee_vs_fliers` = `zero` (default), `half` or `full`.
- **Doom damage** rolls no to-hit and no defence: every die hits. Only an immunity to its other types stops it.
- **Large shield** +2 defence against anything but melee. **Lucky** +1 to hit, block and resistance.
  **Regeneration** heals 1 hit per own turn, restores after the fight and revives a slain unit of the winner.

### 2.1 Immunities and resistance

Every attack carries **damage types**: form (`MundaneWeapon`, `Missile`, `Magic`), element (`Fire`, `Cold`,
`Lightning`, `Poison`, `Stoning`, `Death`, `Illusion`), realm, delivery (`Melee`, `Ranged`)
(`f4x-def/src/rules/damage_type.rs`). Units defend with **defence rules** on their abilities and lasting
spells (`defence` in `abilities.ron` and `spells.ron`): a rule matches any of its `against` and all of its
`with` types and gives immunity, seeing through illusion, a defence floor, or a defence or resistance bonus.
The data is the list; which spell is refused by which immunity is in `spells.ron` too.

- An illusion rolls no defence unless the defender sees through it.
- Immunity against a non-melee attack makes defence 50. Weapon immunity against a normal weapon gives a floor
  of 10 and replaces that (weapon plus missile immunity gives 10 against arrows, the original's order).
- Magic immunity gives 50 against non-melee attacks with a realm, adds 30 to resistance against realms.
- **Magical weapons** ignore weapon immunity: heroes, fantastic and summoned units, the `magical_weapon`
  ability, and magic, mithril or adamantium training. A fantastic ship or wall crusher does not.
- **Weapon quality** is set where trained: mithril +1, adamantium +2 to melee, thrown, missile and defence; all
  qualities above normal give +1 to hit and magical weapons.
- **Resistance:** a ten-sided die above the unit's resistance fails, by the difference. The spell's
  `resist_modifier` applies first.
- **City walls** are positional, not a type rule.

### 2.2 Special attacks

`Stat::Poison` is poison touch strength; `Stat::SpecialLevel` the resistance penalty of gaze, touch and life
steal. Every attack carries the unit's specials; a gaze counts only in the thrown and breath step. In order:

1. **Gaze** (stoning, death): once against each target figure, resist or die; a defender gazes back.
2. Per attacking figure, unless the target is magic immune: dispel evil (chaos and death creatures, resist at
   -4, undead -9), stoning touch, death touch, life steal (damage past resistance, attacker heals),
   destruction.
3. The blows.
4. **Poison:** one resistance check per point, each failure 1 damage (magic immunity does not stop it).

A failed "kill" deals a figure's full hit points, unblockable, spilling on. **Armour piercing** halves
defence before the immunity floor (lightning breath too). Healing mends the front figure then revives.

**Fates.** A unit dying mostly of life steal or a creator of undead's blows is `Drained`: after the battle the
winner gets it as undead (not Death creatures or heroes), even past the stack limit; guards' victims stay on
the site as neutral units. Destruction and slaying spells make it `Gone`. Animate Dead raises one of the
caster's own dead.

### 2.3 What an attack is expected to do

`Battle::attack_preview` gives, for a melee attack or a shot, what each side may expect: the chances of a die to
hit and to be blocked, the mean damage and figures lost, and the chance to be destroyed; `attack_effects` gives the
chance that each special attack (a touch, a gaze, poison, power drain, fear) takes hold at least once. They are
worked out exactly, not sampled, in the order of section 2 (`f4x-battle/src/odds.rs`): the wall of fire, gazes,
throws, first strike, the reply, fear, haste. Only healing from life steal goes in as its mean, and what a throw or
gaze did counts for the reply through the figures it leaves. The saves against touches, gazes and fear are listed
once, in `attack.rs`, for the attack and the odds alike; `tests/it/c13_preview.rs` plays attacks of every game and
mod many times and compares.

The battle AI chooses its attacks by these numbers, and the battle screen shows the same ones, so the player and
the AI know the same.

## 3. Field and turn

- **Grid** 24 by 24; the inner 21 by 22 is generated as in the original, the rest mirrored from it with more
  scenery. The field is seeded from the square, so one square always gives the same ground.
- **Lands with a field of their own** (`scenery.lands` in `battle.ron`; Caster of Magic II and Warlord): woods, rocks, swamp
  and mountains are laid by rows of `Squares` and `Blocks` in place of the original's scenery (`lay_land` in `layout.rs`).
- **Steep ground** (`BattleMap::is_steep`: a mountain, a cliff, an iceberg) can be crossed by non-corporeal units only, not by
  fliers. No mountain shuts the squares where the armies start, a city or the row between the armies. On such a field the AI
  walks the shortest way round (`way_round` in `order.rs`).
- **Movement** in 8 directions, costs in half moves: open 1, rough 2, road half, blocked closed to walkers;
  flyers pay 1. A diagonal step costs half a move more. A unit with any move left may take one more step.
- **Teleporting** units jump to any free unblocked square for 1 move. **Merging** units may sink (half a
  move), be untargetable and come up anywhere next turn; a side with only merged units loses but they escape.
- **Turns:** attacker plays all units, then defender. A melee attack costs half the move allowance, a shot
  ten moves (or all left), a spell all left. A unit may attack with any move left.
- A side with no active unit loses; `Flee` concedes. After **100 turns** the defender wins.
- **Terrain:** built from the overland square (roads, city, walls, structure squares closed to all). A river
  on plains crosses the field (walker 2 moves, ship 1, road over it a bridge).
- **Sea battles:** the field is ocean. Ships with a `deck` size (`units.ron`) become decks facing each other;
  their passengers fight on them and walkers may jump one square of water between decks (2 moves). Flyers,
  swimmers and ships without a deck get their own square. A ship in a land or city fight sits out unless it
  flies or has Wraith Form; land units not aboard sit out a sea fight and share their side's fate.
- **Attacking:** only a stack that can go onto the defender's square as a whole may attack it
  (`World::can_attack_onto`); passengers attack sea only with their ship. A lost ship drops passengers beside
  free land on fleeing odds (half of troops, three in four heroes), else they drown.
- **Node aura:** its realm's creatures get +2 melee, ranged, defence and resistance; on the node itself other
  realms' spells face a strength-50 dispel (not with Node Mastery).
- **Deployment:** melee in front, shooters behind (with more than five shooters the strongest in melee move
  forward until the front has four).

## 4. Orders

| `BattleCommand` | Rule |
|---|---|
| `Move { unit, to }` | walk to a reachable square |
| `Attack { unit, target }` | melee with an adjacent enemy |
| `Shoot { unit, target }` | ranged attack at any distance, one ammunition |
| `Cast { spell, aim, mana }` | the wizard casts (section 8) |
| `UnitCast` / `SummonDemon` | a unit casts (section 8) |
| `Merge` | sink into the ground |
| `AttackWall` / `ShootWall` | wall crushers (section 7) |
| `Done { unit }`, `EndTurn`, `Flee` | end a unit's turn, the side's turn, the battle |

Refusals are errors that change nothing; results are events.

## 5. Battles against sites

`Command::EnterSite` turns a lair's guards into neutral units for the fight. If the attacker wins, the lair is
cleared, the treasure given and the survivors move in (`game-flow.md`, lairs); else the lair is unchanged.

## 6. The battle screen

`f4x-client/src/battle_screen.rs`, shown whenever `World::in_battle()`. It draws the original's isometric
field and figures (`battle_ground.rs`), plays the events as animations (`battle_anim.rs`) while input waits,
and keeps the original's draw order (by row, column, then offset). Click a unit, then a blue square or enemy;
Space or D done, Tab next, Enter or E end turn, R / Shift+R turn the view (four views; only a view, the field
keeps its coordinates). With a unit selected that can attack now, pointing at an enemy shows what the attack is expected to do to either side (section 2.3, `battle_screen/preview.rs`). The information window lists what the rules name (`f4x-battle/src/battle/info.rs`) and the `battle_lines` of
`icon_art.ron`, by which a mod shows its enchantments, reforms, retorts and buildings; a click turns the page. Below the list stand the switches of the enemy box, the attack preview and the ability box (`BATTLE_PREFS`), kept as preferences. Game menu saves and loads. The other side is the battle AI (`ai-design.md` section 9).
Screenshot options: `--battle --shot FILE`, `--battle-field KIND@N` (`land-N` fights on the terrain of that number, `raise-A+B` raises the battle enchantments A and B, `meet-N` puts an enemy of unit number N beside our first unit, `fx-SPELL` plays
a spell's effect, `strike-SPELL` one that no one cast, such as a meteor, `info-all` opens the information window with every line),
`--battle-building A,B` (the city has these buildings), `--shot-after S`, `--mouse X,Y` (where the mouse is, in
the pixels of the original's screen; with `--mouse-down` its button is held).

## 7. City sieges

- A fight at a city or outpost has the 4 by 4 city area; City Walls put a wall around it (`city_wall.ring`
  moves it out). Outposts have no walls. Defenders start inside or on the walls, never on a tower.
- **Walls:** walkers enter only by the gate, may leave the area only by the gate, never enter a tower
  (flyers pass over it, `flyers_over_towers`); flyers, teleporters and non-corporeal units cross sections. A broken section is open ground.
- **A wall raised in battle** (Wall of Stone) moves whoever may not stand where it rises to the nearest free
  square, its own side of the wall first, at no cost in moves (`Battle::clear_squares`). The same happens to a
  flyer that loses its flight over a tower, water or rock (`Battle::settle`).
- **Wall crushers** strike or shoot a section (chance `crush_melee_percent` / `crush_ranged_percent`), and may
  break one by hitting a unit on it.
- **Defence:** a unit in a walled city hit from outside gets `wall_defence` on a wall, `city_defence` inside.
- **City damage:** each attacker inside the area at a turn's start adds 1.
- **Capture** (`World::conquer_city`): an outpost is destroyed; a city changes hands. The loser loses fame
  equal to its size, the winner gains size - 2 and loots gold by the city's share of citizens. Citizens die
  (10% + 2 x damage, max 50) and buildings nothing else needs burn (damage + 10%, max 75); spells end,
  production becomes Trade Goods, a fortress banishes its wizard.
- **Razing** is possible until the turn ends: fame lost equals size, a tenth of building costs looted.
- **City spells:** Wall of Fire burns walkers crossing in; Wall of Darkness stops shots from outside (unless
  the shooter sees through illusions); Flying Fortress closes the area to walkers; Cloud of Shadow is
  Darkness for the defender; Spell Ward bars a realm to attackers; Wall of Stone is the City Walls building.

## 8. Casting in battle

Each side with a wizard has a caster; neutral races and monsters have none.

- The whole casting skill is available over the battle (none while returning from banishment). A spell costs
  its in-battle price in skill and that times the **range multiplier** in mana: 0.5 at the fortress, 1 up to 5
  squares, +0.5 for each further 5, max 3 (also other plane or no fortress). Channeler counts as 2 away
  except at the fortress.
- **One spell per side turn.** Extra mana strengthens bolts, Psionic Blast, Fireball, dispels and Counter
  Magic.
- **Damage spells** roll strength dice against defence, not resisted. Fireball hits each figure; Lightning
  halves defence; Doom Bolt ignores it; Warp Lightning chains weaker bolts.
- **Counter Magic** tries to dispel each enemy spell, draining 5 from its reserve each attempt.
- **Lasting spells** change the battle unit only, are recorded as entries (never subtracted) and can be
  dispelled; a unit left without hit points when one goes dies.
- **Haste** doubles moves and attacks within one exchange. **Confusion:** each turn a quarter each to idle,
  wander, serve the enemy, or act; losing all units at once loses. **Possession / Creature Binding:** the
  unit fights for the taker; at the end it dies if the taker won, else returns. With the setting
  `taken_units_die` (on in the three Caster of Magic mods) it dies for good whoever wins, and what it loses
  while taken does not heal. A unit confused at the end dies for good in those mods too.
- **Web** (12 hit points): holds the unit, grounds flyers until dispelled; the unit spends its turns hitting
  the web.
- **Summons** appear on the caster's half, ready, and leave with the battle.
- **Units casting** (no wizard skill or cast): heroes cast their spells from their own mana and item spells by
  charges (written back); creature casters cast their realm's spells; `casts_*` units cast once; a Demon Lord
  summons a demon three times. A cast ends the unit's turn.

## 9. Battlefield enchantments

Once per side, last the battle; computed on demand per unit (`battle/field.rs`), never stored. Each is
dispellable by Dispel Magic (not Counter Magic).

| Spell | Effect |
|---|---|
| True Light / Darkness | life (death) creatures +1, the other -1; they cancel |
| Warp Reality | -2 to hit except chaos creatures |
| Black Prayer | enemies -1 melee, ranged, defence, -2 resistance |
| Prayer / High Prayer | own +1 to hit, block, resistance / also +2 melee, defence, +3 resistance |
| Holy Bonus, Resistance to All (unit abilities) | highest level among standing units, never added up |
| Metal Fires | own non-fantastic without Flame Blade: +1 melee, missile, thrown; magical |
| Mass Invisibility / Blur | enemies -1 to hit / 1 in 10 hits miss, unless they see illusions |
| Terror | enemies resist at +1 or lose their turn (death immune not) |
| Entangle | enemy walkers lose 1 move per turn |
| Mana Leak | enemy wizard -5 mana a turn, shooters lose a shot |
| Call Lightning | 3 to 5 strength-8 armour-piercing bolts a turn |
| Wrack | each enemy figure without death immunity resists at +1 or loses a hit point |

Turn order: Mana Leak, Call Lightning (attacker then defender), Wrack, then Terror and Entangle on each side's
turn. **Whole-field instants:** Flame Strike, Mass Healing (+5 to non-death), Death Spell (-2), Holy Word
(fantastic only, undead -5), Call Chaos (a random effect per enemy). **Single-target slays and curses:** Word of
Death (-5), Petrify, Dispel Evil, Banish, Disintegrate (resistance under 10), Weakness, Vertigo, Mind Storm;
Spell Lock guards against mass destruction.

## 10. Unit combat rating

A unit's worth in **spearmen** (a recruit High Men spearman is 1; two units of 100 are about one of 200). The
AI, lairs, diplomacy, the builder and the client weigh units by it. It says nothing about mobility or cost.

- **The game rates every unit by an estimate** from stats and abilities (`Rules::estimated_rating`,
  `unit_estimate.ron`), computed once at content load (`Rules::unit_worth`, per level); ships have none.
  A mod unit is rated like any other.
- The estimate is a ridge regression of log rating on attack (ln of damage x (figures+1)/2), toughness,
  their squares and products, hero terms, and ability parts (immunities, damage types, armour piercing,
  figure killers). `ignored` abilities the ladder cannot see and `fixed` factors are hand-kept.
- A unit's strength (`unit_power`) is its level's rating x `carried_factor` for items (+0.15), friendly
  spells and curses (±0.10).
- A group is the sum of its strongest `max_battle_side` ratings; the larger sum wins about 93% of fights.
- **Immunity warning**: the game asks before a battle spell is cast on a unit immune to it.
- **Combat forecast** (setting `combat_forecast`): before an attack, seven bands of the two sums
  (`forecast.bands_pct` in `rules.ron`).
- **Refit** after unit, ability, spell or battle changes: run the ladder (`scripts/ladder_run.py`), then
  `duel ladder --combine 1-9 --ratings crates/f4x-tools/reference/unit_ratings.ron`, then
  `duel ladder --estimate crates/f4x-def/content/unit_estimate.ron`, then `scripts/ron_hashes.py --update`.
  The measured ratings are the tool's reference only. No test enforces ratings or their order.

## 11. The duel harness

`f4x-tools duel` (`duel.rs`, `ladder.rs`) fights battles between shipped units with the real engine and the
battle AI on open ground, checking the battle invariants after every command.

| Mode | Does |
|---|---|
| `pairs` | every unit of the set against every other (`--units`, `--all`, `--csv`) |
| `teams` | random groups; reports how often the larger rating sum wins |
| `ladder` | exchange rates: 4 vs 4, then the loser gains and the winner loses units until it flips (1:9+ = wipeout); `--levels`, `--cross`, `--combine`, `--prior`, `--report` |
| `heroes` | hero against hero, rolled per seed, best of three |
| `abilities` | what an ability the ladder never saw multiplies a unit's exchange rate by: its carriers against units of like worth, with and without it (`--ability`, `--mod`); the factors go into `fixed` of `unit_estimate.ron` |
| `spells` | a reference unit against every other with and without a spell (`--level`, `--balance`, `--hurt`, `--count`, `--trace`) |
| `orders` | the live AI's orders against the frozen reference's, sides swapped, on fields with and without obstacles (run through `scripts/ai_battle.py`) |
| `speed` | how long an order takes as the sides grow (9 to 60 units a side; open, walls, wizards with every battle spell); its result number changes when a battle goes another way |

Fights without winner after 100 turns are stalemates. It exits 1 on a fight that never ends, a refused AI
order or a broken invariant. Long runs go through `scripts/cool_run.sh`; archives are kept locally in
`duel-out/`. A one-against-one result says little about units that need a group.
