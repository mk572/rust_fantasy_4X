# A self-learning AI

Learned players that improve by self-play. The **battle AI** exists (`tools/f4x-learn/`, a workspace of its
own, Burn); it does not compile against the current crates (task 860) and is not part of the game. The
**strategic AI** is design only and waits for a review. The scripted AI (`ai-design.md`) is the game's AI.

## 1. Goals

- Strategic and battle players that start with no strategy and improve by self-play.
- No scripted opening or outside network. What they know comes from the rules, the reward and, as an input,
  the scripted AI. The core stays deterministic and free of ML; the AI sees only what a player sees.

## 2. The battle brief

The only contact between the two agents, written by the strategic side when a fight starts: `mana_budget`
(the most mana the battle may spend, enforced by masking), `stakes` (0 win at any cost, 1 preserve units)
and `may_flee`. The battle AI is trained on random briefs; it never sees the overland, the strategic AI
never sees battle squares. Auto-resolve remains an option.

## 3. Architecture

`f4x-core` supplies legal-action lists; `f4x-learn` holds the environment, networks, PPO, league and
evaluation; checkpoints go to `models-local/` (ignored by git); the game would take a learned battle player
through `f4x_master::BattleBrain`. Rust in one process; Burn (Candle as fallback). Long runs go through
`scripts/cool_run.sh` with at most 4 threads.

## 4. Legal actions

One definition, shared with the console (`console.md`): action families are console commands, masks use the
core's own checks (`Battle::legal_commands`, `World::legal_battle_casts`), and a test keeps every enumerated
action accepted. Training sends `Command`s; observations are the console's legal-mode view.

## 5. Strategic AI (design)

- **Observation:** map planes (terrain, fog, owners, stacks, sites), entity sets (cities, units, wizards,
  spells) with content as rule numbers not names, globals, and a recurrent memory.
- **Network:** map convolution plus a transformer over entities, value and policy heads.
- **Actions:** a turn is a sequence of factored decisions (family, actor, detail) ending in `EndTurn`; moves
  are destinations (`GoTo`). Families: move, attack or enter site (with the brief), production, settle,
  research, cast, money and power, diplomacy.

## 6. Strategic training

### 6.1 Algorithm
PPO with GAE and action masks over parallel games (V-trace if collection is distributed). Curriculum: found a
city, economy, defend, take a neutral city or lair, small two-wizard games, full games. A league of past
checkpoints, exploiters and the scripted AI.

### 6.2 Reward
Win +1, loss -1; a potential-based change of relative empire score (cities, unit worth, income, spells,
against rivals); a fading curiosity bonus. Battles count only through their effects.

## 7. Battle AI

### 7.1 Why first
Short episodes, clear reward, unlimited data.

### 7.2 Observation
Field image (terrain, walls, units, reach, ranged cover), unit and spell tokens (rule stats, not names),
globals (brief, mana spent, skill, turn). Dead units that can be raised get tokens.

### 7.3 Action
One `BattleCommand`: unit order (move, attack, shoot, walls, done) or the wizard's choice (nothing, flee, a
spell with aim and mana). All masked; casts respect skill, mana x range and budget, one spell a turn. The
scripted AI chooses which unit moves next.

### 7.4 Reward
Units are valued at `1 + 0.01 x cost`.

```
won:  1 - stakes x own lost / own sent
lost: -1 + (enemy destroyed + own saved by fleeing) / (enemy fielded + own sent)
both: - small x mana spent / budget, plus a small bonus per different spell cast
```
A win always beats a loss of the same battle. Units under half health count slightly; fleeing units may be
lost; a small step cost stops stalling; the 100-turn limit is a loss for both.

### 7.5 Scenarios
`BattleScenario` (RON, one seed): armies from the whole list (levels, heroes, enchantments, damage), sampled
odds (even, overwhelming, overwhelmed, lopsided), ground (terrain, city walls, sites, nodes, sea), wizards
(books, retorts, skill, mana, range, spells), budget and brief. The bank's odds are measured with the
scripted AI and a tenth is held out. A checkpoint carries a record of what it reads (`NAME.shape.ron`); one
that differs from the game is refused.

### 7.6 Later
AlphaZero-lite (tree search over snapshots, dice as chance nodes) after PPO.

### 7.7 Network
About a million parameters: a trunk over the field picture, unit and spell tokens and globals; heads for unit
orders (squares and target pointer), the wizard's choice, aim, mana, fleeing and value. The scripted AI's
order is offered as a learned bias in half the battles.

### 7.8 What the first runs showed
The agent beats the scripted battle AI but is not clearly better than random orders, so the yardstick is weak
and it is not the default. Advice and warm start did not help; fleeing is learnt poorly. Old checkpoints and
banks predate the current battlefield, spells and units and must be retrained.

### 7.9 Running it
In `tools/f4x-learn/`, through `../../scripts/cool_run.sh`, `RAYON_NUM_THREADS=4`:

| Step | Command |
|---|---|
| Speed | `cargo run --release --example bench` |
| Bank | `--example make_bank models-local/bank.ron [count] [seed]` |
| Train | `scripts/train_battle.sh --detach --name NAME` (or `--features train --example train_battle`) |
| Compare networks | `scripts/tournament.sh --name NAME (--checkpoints LIST \| --entries FILE)` |
| Variants, probe | `--example make_variants`, `--example probe` |

`--help` lists the options. A tournament plays pairs of battles with sides swapped (round robin to pick
parents, nudged and noisy variants, Swiss, knockout).

## 8. Training both

Battle AI alone until it beats the scripted one; strategic AI with it frozen; then alternate, retraining the
battle AI on fights the strategy makes. A small outcome model can stand in for most fights.

## 9. Starting from the scripted AI
Its choice as an input (dropped at random), a short behaviour-cloning warm start with a decaying penalty, and
a control run without either. It remains the sparring partner.

## 10. Evaluation
Elo and win rates against the scripted AI and past checkpoints on fixed setups; handpicked battle scenarios;
replay review for stalling and waste. Exploits are bug reports.

## 11. Weights and licence
Checkpoints are not committed; the weights are the project's own product (Burn is MIT/Apache; audit the
dependency tree before bundling). Difficulty would come from checkpoints and temperature, not bonuses.

## 12. Risks
Slow sim (measure, shorter scenarios, outcome model), long horizon (shaping, curriculum), large action space
(factored masked actions), self-play cycles (league), rule changes (content as stats, retrain).

## 13. Phases
0 to 2 (done): legal actions, environment, battle PPO, brief and casting. Then **review**. 3 strategic
environment and curriculum; 4 strategic self-play; 5 alternating retraining and diplomacy; 6 in the game.

## 14. Decisions
Rust trainer, local M4, warm start from the scripted AI, full ruleset, nothing a player cannot see, battle
AI first.
