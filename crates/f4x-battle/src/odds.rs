//! The odds of an attack, worked out in the order the dice of `attack` are rolled. A unit is a
//! spread over its hit points: the chance of each number it may have left.

use std::borrow::Cow;

use f4x_def::rules::resistance::failure_chance;
use f4x_def::rules::{Ability, BattleRules};

use crate::attack::{
    fear_modifier, gazes, immolation_fire, touches, Combatant, DefenderState, Fighter, Touch,
};
use f4x_def::rules::damage_type::DamageType;
use f4x_def::rules::immunity::effective_resistance;
use f4x_def::rules::unit_effect::UnitEffect;

const POISON: Ability = Ability::new(52 /* poison_touch */);
const DRAIN: Ability = Ability::new(101 /* power_drain */);
const FEAR: Ability = Ability::new(7 /* cause_fear */);
/// A chance this small is left out of the reckoning.
const NEVER: f32 = 1e-7;

/// What one side of an attack may expect to do to the other.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Toll {
    pub hits: f32,
    pub damage: f32,
    pub kills: f32,
    /// The chance that nothing of the unit is left.
    pub dies: f32,
    /// The chances of a die of the main blow to hit, and of a die of defence to block it.
    pub hit_chance: f32,
    pub block_chance: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AttackPreview {
    pub dealt: Toll,
    pub taken: Toll,
    pub wasted: bool,
}

/// The chance that an ability takes hold at least once in the attack.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EffectOdds {
    pub ability: Ability,
    pub on_target: bool,
    pub chance: f32,
}

fn successes(dice: i32, p: f32) -> Vec<f32> {
    let mut odds = vec![1.0];
    for _ in 0..dice.max(0) {
        let mut next = vec![0.0; odds.len() + 1];
        for (k, &q) in odds.iter().enumerate() {
            next[k] += q * (1.0 - p);
            next[k + 1] += q * p;
        }
        odds = next;
    }
    odds
}

fn both(a: &[f32], b: &[f32]) -> Vec<f32> {
    let mut out = vec![0.0; (a.len() + b.len()).saturating_sub(1)];
    for (i, &qa) in a.iter().enumerate() {
        for (j, &qb) in b.iter().enumerate() {
            out[i + j] += qa * qb;
        }
    }
    out
}

fn total(spread: &[f32]) -> f32 {
    spread.iter().sum()
}

fn mean(spread: &[f32]) -> f32 {
    spread.iter().enumerate().map(|(k, &q)| k as f32 * q).sum()
}

/// The spread of the unit struck for each number of hit points its attacker has healed by it.
type Rows = Vec<Vec<f32>>;

fn put_row(to: &mut Rows, healed: usize, spread: &[f32], share: f32) {
    if to.len() <= healed {
        to.resize(healed + 1, Vec::new());
    }
    put(&mut to[healed], spread, share);
}

/// The spread whatever was healed.
fn merged(rows: &[Vec<f32>], len: usize) -> Vec<f32> {
    let mut out = vec![0.0; len];
    rows.iter().for_each(|row| add(&mut out, row, 1.0));
    out
}

/// The odds of each amount healed.
fn amounts(rows: &[Vec<f32>]) -> Vec<f32> {
    let whole: f32 = rows.iter().map(|r| total(r)).sum();
    rows.iter().map(|r| total(r) / whole.max(NEVER)).collect()
}

/// As `add`, where the sum may be longer.
fn put(to: &mut Vec<f32>, what: &[f32], share: f32) {
    if to.len() < what.len() {
        to.resize(what.len(), 0.0);
    }
    add(to, what, share);
}

fn add(to: &mut [f32], what: &[f32], share: f32) {
    for (t, w) in to.iter_mut().zip(what) {
        *t += w * share;
    }
}

/// With chance `p` the unit loses `points`; `kept` is whether that share stays in the reckoning.
fn lose(spread: &mut [f32], points: usize, p: f32, kept: bool) {
    if p <= 0.0 || points == 0 {
        return;
    }
    for h in 1..spread.len() {
        let gone = spread[h] * p;
        spread[h] -= gone;
        if kept {
            spread[h.saturating_sub(points)] += gone;
        }
    }
}

/// The dice of one figure's blow.
struct Dice {
    /// The damage after the first defence, by the damage that defence cannot stop.
    first: Vec<(i32, Vec<f32>)>,
    /// What each further figure blocks; nothing blocks doom.
    blocks: Option<Vec<f32>>,
    mean_hits: f32,
    most: usize,
}

impl Dice {
    fn of(rules: &BattleRules, by: &Combatant, on: &DefenderState, strength: i32) -> Option<Dice> {
        let defense = on.defense_versus(by, rules)?;
        let most = strength.max(0) as usize;
        if on.takes_doom(by) {
            let mut sure = vec![0.0; most + 1];
            sure[most] = 1.0;
            return Some(Dice {
                first: vec![(0, sure)],
                blocks: None,
                mean_hits: strength as f32,
                most,
            });
        }
        let hits = successes(strength, hit_chance(rules, by, on));
        let (own, base) = on.block_dice(defense, rules);
        let mut blocks = both(
            &successes(own, block_chance(rules, by, on)),
            &successes(base, rules.combat_die.block_odds(0)),
        );
        if on.effects.contains(UnitEffect::Invulnerability) {
            let sure = rules.invulnerability_block.max(0) as usize;
            blocks.splice(0..0, std::iter::repeat_n(0.0, sure));
        }
        let mut first: Vec<(i32, Vec<f32>)> = Vec::new();
        for (h, &q) in hits.iter().enumerate() {
            let least = by.least_damage.map_or(0, |l| l.of(h as i32));
            let at = first
                .iter()
                .position(|(l, _)| *l == least)
                .unwrap_or_else(|| {
                    first.push((least, vec![0.0; most.max(least.max(0) as usize) + 1]));
                    first.len() - 1
                });
            for (b, &qb) in blocks.iter().enumerate() {
                let through = (h as i32 - b as i32).max(least).max(0) as usize;
                first[at].1[through] += q * qb;
            }
        }
        let most = first.iter().map(|(_, f)| f.len() - 1).max().unwrap_or(0);
        Some(Dice {
            first,
            blocks: Some(blocks),
            mean_hits: mean(&hits),
            most,
        })
    }

    /// The hit points one figure's blow takes from a unit whose front figure has `front` left.
    fn taken(&self, front: usize, hits: usize) -> Vec<f32> {
        let mut out = vec![0.0; self.most + 1];
        for (least, first) in &self.first {
            let (mut need, mut done) = (front, 0);
            let mut left = first.clone();
            loop {
                for (d, &q) in left.iter().enumerate().take(need) {
                    out[done + d] += q;
                }
                if left.len() <= need {
                    break;
                }
                done += need;
                let mut next = vec![0.0; left.len() - need];
                for (over, &q) in left[need..].iter().enumerate() {
                    if q <= 0.0 {
                        continue;
                    }
                    let Some(blocks) = self.blocks.as_ref().filter(|_| over > 0) else {
                        next[over] += q;
                        continue;
                    };
                    let floor = (over as i32).min(least - done as i32).max(0) as usize;
                    for (b, &qb) in blocks.iter().enumerate() {
                        next[over.saturating_sub(b).max(floor)] += q * qb;
                    }
                }
                left = next;
                need = hits;
            }
        }
        out
    }
}

fn hit_chance(rules: &BattleRules, by: &Combatant, on: &DefenderState) -> f32 {
    if on.takes_doom(by) {
        return 1.0;
    }
    rules
        .combat_die
        .hit_odds(by.hit_percent(on.luck_against(rules)))
        * (1.0 - by.miss_percent.clamp(0, 100) as f32 / 100.0)
}

fn block_chance(rules: &BattleRules, by: &Combatant, on: &DefenderState) -> f32 {
    if on.takes_doom(by) {
        return 0.0;
    }
    rules
        .combat_die
        .block_odds(on.block_percent_against(by, rules))
}

/// What one figure's share of a fire over the whole unit takes, from none to all its hits.
fn area_fire(rules: &BattleRules, fire: &Combatant, on: &DefenderState) -> Option<Vec<f32>> {
    if fire.strength <= 0 {
        return None;
    }
    let dice = Dice::of(rules, fire, on, fire.strength)?;
    let most = on.hits.max(1) as usize;
    let mut each = vec![0.0; most + 1];
    for (_, first) in &dice.first {
        for (d, &q) in first.iter().enumerate() {
            each[d.min(most)] += q;
        }
    }
    Some(each)
}

fn burnt(spread: &[f32], each: &[f32], hits: usize) -> Vec<f32> {
    let mut out = vec![0.0; spread.len()];
    out[0] = spread[0];
    let mut pooled = vec![1.0];
    for figures in 1..=spread.len().div_ceil(hits) {
        pooled = both(&pooled, each);
        let from = (figures - 1) * hits + 1;
        for h in from..(from + hits).min(spread.len()) {
            if spread[h] > 0.0 {
                for (d, &q) in pooled.iter().enumerate() {
                    out[h.saturating_sub(d)] += spread[h] * q;
                }
            }
        }
    }
    out
}

/// One attack of a unit against another, made ready once for any number of figures.
struct Attack<'a> {
    rules: &'a BattleRules,
    by: &'a Combatant,
    on: &'a DefenderState,
    fire: Option<Vec<f32>>,
    gazes: Vec<Touch>,
    touches: Vec<Touch>,
    dice: Option<Dice>,
    strikes: bool,
    poison: f32,
    drain: f32,
    by_front: Vec<Option<Vec<f32>>>,
    dropped: Option<Ability>,
}

impl<'a> Attack<'a> {
    fn new(
        rules: &'a BattleRules,
        by: &'a Combatant,
        on: &'a DefenderState,
        dropped: Option<Ability>,
    ) -> Attack<'a> {
        let strength = by.strength_against(&on.immunities);
        let strikes = strength > 0;
        let poisons = by.special.poison > 0 && !on.immunities.has(DamageType::Poison);
        let drains = by.special.power_drain && !on.immunities.has(DamageType::Magic);
        let odds = |realm, modifier| {
            let resistance = effective_resistance(on.resistance, &on.immunities, realm);
            failure_chance(rules, resistance, modifier)
        };
        Attack {
            rules,
            by,
            on,
            fire: immolation_fire(rules, by, on).and_then(|fire| area_fire(rules, &fire, on)),
            gazes: gazes(by, on),
            touches: touches(rules, by, on),
            dice: Dice::of(rules, by, on, strength).filter(|_| strikes),
            strikes,
            poison: if poisons {
                odds(None, rules.changes.poison_modifier)
            } else {
                0.0
            },
            drain: if drains {
                odds(Some(f4x_def::rules::realm::Realm::Death), 0)
            } else {
                0.0
            },
            by_front: vec![None; on.hits.max(1) as usize + 1],
            dropped,
        }
    }

    fn fails(&self, touch: &Touch) -> f32 {
        failure_chance(self.rules, self.resistance(touch), touch.modifier)
    }

    fn resistance(&self, touch: &Touch) -> i32 {
        effective_resistance(self.on.resistance, &self.on.immunities, Some(touch.realm))
    }

    /// What a touch leaves of the unit, by what the attacker heals: one that steals heals it.
    fn touch(&self, touch: &Touch, mut spread: Vec<f32>) -> Rows {
        let kept = self.dropped != Some(touch.ability);
        if !touch.steals {
            lose(&mut spread, self.hits(), self.fails(touch), kept);
            return vec![spread];
        }
        let die = self.rules.resistance_die.max(1);
        let against = self.resistance(touch).saturating_add(touch.modifier);
        let mut rows = Rows::new();
        for roll in 1..=die {
            let stolen = roll.saturating_sub(against).max(0) as usize;
            let mut left = vec![0.0; spread.len()];
            for h in (1..spread.len()).filter(|_| stolen == 0 || kept) {
                left[h.saturating_sub(stolen)] += spread[h];
            }
            put_row(&mut rows, stolen, &left, 1.0 / die as f32);
        }
        rows[0].resize(spread.len(), 0.0);
        rows[0][0] += spread[0];
        rows
    }

    fn hits(&self) -> usize {
        self.on.hits.max(1) as usize
    }

    fn mean_hits(&self) -> f32 {
        self.dice.as_ref().map_or(0.0, |d| d.mean_hits)
    }

    fn figure(&mut self, rows: &mut Rows) {
        for touch in &self.touches {
            let mut after = Rows::new();
            for (healed, row) in rows.drain(..).enumerate().filter(|(_, r)| !r.is_empty()) {
                for (more, left) in self.touch(touch, row).iter().enumerate() {
                    put_row(&mut after, healed + more, left, 1.0);
                }
            }
            *rows = after;
        }
        let hits = self.hits();
        for spread in rows.iter_mut().filter(|r| !r.is_empty()) {
            if let Some(dice) = &self.dice {
                let mut out = vec![0.0; spread.len()];
                out[0] = spread[0];
                for h in 1..spread.len() {
                    let share = spread[h];
                    if share <= 0.0 {
                        continue;
                    }
                    let front = (h - 1) % hits + 1;
                    let taken = self.by_front[front].get_or_insert_with(|| dice.taken(front, hits));
                    for (d, &q) in taken.iter().enumerate() {
                        out[h.saturating_sub(d)] += share * q;
                    }
                }
                *spread = out;
            }
            if self.poison > 0.0 {
                for _ in 0..self.by.special.poison {
                    lose(spread, 1, self.poison, self.dropped != Some(POISON));
                }
            }
        }
    }

    fn gaze(&self, spread: &[f32]) -> Vec<f32> {
        let mut out = vec![0.0; spread.len()];
        out[0] = spread[0];
        let hits = self.hits();
        for figures in 1..=(spread.len() - 1).div_ceil(hits) {
            let mut some = vec![0.0; spread.len()];
            let from = (figures - 1) * hits + 1;
            let to = (from + hits).min(spread.len());
            some[from..to].copy_from_slice(&spread[from..to]);
            if total(&some) <= 0.0 {
                continue;
            }
            for gaze in &self.gazes {
                for _ in 0..figures {
                    some = merged(&self.touch(gaze, some), spread.len());
                }
            }
            add(&mut out, &some, 1.0);
        }
        out
    }

    /// The unit after an attack by each number of figures at the chance `crew` gives it.
    fn pass(&mut self, crew: &[f32], spread: &[f32]) -> Rows {
        let after = self.by.special.wound.is_some() || self.drain > 0.0;
        if !after || spread.iter().filter(|q| **q > 0.0).count() < 2 {
            return self.pass_from(crew, spread);
        }
        // What follows a wound asks whether this attack made one, so each start is taken alone.
        let mut out = vec![vec![0.0; spread.len()]];
        for h in 0..spread.len() {
            if spread[h] > 0.0 {
                let mut one = vec![0.0; spread.len()];
                one[h] = spread[h];
                for (healed, row) in self.pass_from(crew, &one).iter().enumerate() {
                    put_row(&mut out, healed, row, 1.0);
                }
            }
        }
        out
    }

    fn pass_from(&mut self, crew: &[f32], spread: &[f32]) -> Rows {
        let mut out: Rows = vec![spread.iter().map(|q| q * absent(crew)).collect()];
        let Some(last) = crew.iter().rposition(|q| *q > 0.0) else {
            return out;
        };
        let start = spread.iter().rposition(|q| *q > 0.0).unwrap_or(0);
        let mut now = match &self.fire {
            Some(each) => burnt(spread, each, self.hits()),
            None => spread.to_vec(),
        };
        if !self.gazes.is_empty() {
            now = self.gaze(&now);
        }
        let mut now: Rows = vec![now];
        for (figures, &share) in crew[..=last].iter().enumerate() {
            let alive = |row: &Vec<f32>| row.iter().skip(1).sum::<f32>();
            if figures > 0 && self.strikes && now.iter().map(alive).sum::<f32>() > NEVER {
                self.figure(&mut now);
            }
            if share <= 0.0 {
                continue;
            }
            for (healed, row) in now.iter().enumerate().filter(|(_, r)| !r.is_empty()) {
                let (whole, hurt, more) = self.afterwards(row, start);
                put_row(&mut out, healed, &whole, share);
                if let Some(hurt) = hurt {
                    put_row(&mut out, healed + more, &hurt, share);
                }
            }
        }
        out
    }

    /// The unit after what follows a wound: unhurt, and hurt if its attacker then heals `.2`.
    fn afterwards(&self, spread: &[f32], start: usize) -> (Vec<f32>, Option<Vec<f32>>, usize) {
        let mut done = spread.to_vec();
        if !self.strikes {
            return (done, None, 0);
        }
        if self.dropped == Some(DRAIN) && self.drain > 0.0 {
            for q in &mut done[..start] {
                *q *= 1.0 - self.drain;
            }
        }
        let Some(wound) = self.by.special.wound else {
            return (done, None, 0);
        };
        let more = wound.damage.max(0) as usize;
        let mut hurt = vec![0.0; done.len()];
        for h in 0..start {
            hurt[h.saturating_sub(more)] += std::mem::take(&mut done[h]);
        }
        (done, Some(hurt), wound.heals.max(0) as usize)
    }
}

/// The share of the cases in which healing past full health gave each figure `extra` hit points.
struct Layer {
    extra: i32,
    spread: Vec<f32>,
}

struct Body<'a> {
    state: &'a DefenderState,
    layers: Vec<Layer>,
    toll: Toll,
}

impl<'a> Body<'a> {
    fn new(state: &'a DefenderState) -> Body<'a> {
        let now = state.hit_points().max(0) as usize;
        let whole = state.figures_max as usize * state.hits.max(1) as usize;
        let mut spread = vec![0.0; whole.max(now) + 1];
        spread[now] = 1.0;
        Body {
            state,
            layers: vec![Layer { extra: 0, spread }],
            toll: Toll::default(),
        }
    }

    fn state_of(&self, layer: usize) -> Cow<'a, DefenderState> {
        let extra = self.layers[layer].extra;
        if extra == 0 {
            return Cow::Borrowed(self.state);
        }
        let mut state = self.state.clone();
        state.hits += extra;
        Cow::Owned(state)
    }

    fn hits(&self, layer: &Layer) -> usize {
        (self.state.hits + layer.extra).max(1) as usize
    }

    /// Each number of figures with its chance.
    fn standing(&self) -> impl Iterator<Item = (usize, f32)> + '_ {
        self.layers.iter().flat_map(|l| {
            let hits = self.hits(l);
            let of = move |(h, &q): (usize, &f32)| (h.div_ceil(hits), q);
            l.spread.iter().enumerate().map(of)
        })
    }

    fn whole(&self) -> f32 {
        self.layers.iter().map(|l| total(&l.spread)).sum()
    }

    fn gone(&self) -> f32 {
        self.layers.iter().map(|l| l.spread[0]).sum::<f32>() / self.whole().max(NEVER)
    }

    fn alive(&self) -> f32 {
        let alive: f32 = self.layers.iter().map(|l| total(&l.spread[1..])).sum();
        alive / self.whole().max(NEVER)
    }

    fn becomes(&mut self, layer: usize, spread: Vec<f32>) {
        let hits = self.hits(&self.layers[layer]);
        let figures = |spread: &[f32]| -> f32 {
            let at = |(h, q): (usize, &f32)| h.div_ceil(hits) as f32 * q;
            spread.iter().enumerate().map(at).sum()
        };
        let before = std::mem::replace(&mut self.layers[layer].spread, spread);
        let now = &self.layers[layer].spread;
        self.toll.damage += (mean(&before) - mean(now)).max(0.0);
        self.toll.kills += (figures(&before) - figures(now)).max(0.0);
    }

    /// The chance of each number of figures, less those that `fear` holds.
    fn crew(&self, fear: f32) -> Vec<f32> {
        let whole = self.whole().max(NEVER);
        let mut crew = Vec::new();
        for (figures, q) in self.standing() {
            stand(&mut crew, figures, figures, fear, q / whole);
        }
        crew
    }

    /// As `heal_overflow`.
    fn heal(&mut self, amount: usize) {
        self.heal_by(&alone(amount));
    }

    /// By each amount at its chance.
    fn heal_by(&mut self, amounts: &[f32]) {
        let most = self.state.figures_max as usize;
        if amounts.len() < 2 || most == 0 {
            return;
        }
        let mut layers: Vec<Layer> = Vec::new();
        for old in &self.layers {
            let whole = most * self.hits(old);
            for (h, &q) in old.spread.iter().enumerate().filter(|(_, q)| **q > 0.0) {
                for (amount, &p) in amounts.iter().enumerate().filter(|(_, p)| **p > 0.0) {
                    let to = if h == 0 { 0 } else { h + amount };
                    let grown = to.saturating_sub(whole.max(h)) / most;
                    let extra = old.extra + grown as i32;
                    let to = to.min((whole + grown * most).max(h));
                    let at = layers.iter().position(|l| l.extra == extra);
                    let at = at.unwrap_or_else(|| {
                        let spread = vec![0.0; whole + grown * most + 1];
                        layers.push(Layer { extra, spread });
                        layers.len() - 1
                    });
                    let spread = &mut layers[at].spread;
                    if spread.len() <= to {
                        spread.resize(to + 1, 0.0);
                    }
                    spread[to] += q * p;
                }
            }
        }
        self.layers = layers;
    }

    fn heal_from(&mut self, struck: &[Rows]) {
        let mut all = Vec::new();
        for (rows, share) in struck.iter().map(|r| (r, r.iter().map(|r| total(r)).sum())) {
            put(&mut all, &amounts(rows), share);
        }
        let whole = total(&all).max(NEVER);
        all.iter_mut().for_each(|q| *q /= whole);
        self.heal_by(&all);
    }
}

/// The chance that there is no unit left to strike. A crew of no figures is another thing: its
/// unit is held by fear, and its fire burns all the same.
fn absent(crew: &[f32]) -> f32 {
    (1.0 - total(crew)).max(0.0)
}

/// `standing` figures would strike, and each of the `frightened` stays back with chance `fear`.
fn stand(crew: &mut Vec<f32>, standing: usize, frightened: usize, fear: f32, chance: f32) {
    if chance <= 0.0 || standing == 0 {
        return;
    }
    if crew.len() <= standing {
        crew.resize(standing + 1, 0.0);
    }
    if fear <= 0.0 {
        crew[standing] += chance;
        return;
    }
    for (held, q) in successes(frightened as i32, fear).into_iter().enumerate() {
        crew[standing.saturating_sub(held)] += chance * q;
    }
}

/// The chance that a figure of `on` is afraid of `of`.
fn fear_of(rules: &BattleRules, of: &Combatant, on: &DefenderState) -> f32 {
    fear_modifier(rules, of, on).map_or(0.0, |(realm, modifier)| {
        let resistance = effective_resistance(on.resistance, &on.immunities, Some(realm));
        failure_chance(rules, resistance, modifier)
    })
}

fn any_afraid(body: &Body, fear: f32) -> f32 {
    let bold = 1.0 - fear;
    let brave: f32 = body
        .standing()
        .map(|(figures, q)| q * bold.powi(figures as i32))
        .sum();
    1.0 - brave / body.whole().max(NEVER)
}

fn alone(figures: usize) -> Vec<f32> {
    let mut crew = vec![0.0; figures + 1];
    crew[figures] = 1.0;
    crew
}

fn gazing(gaze: &Combatant, crew: &[f32]) -> Vec<f32> {
    let mut out = Vec::new();
    for (figures, &q) in crew.iter().enumerate() {
        let looks = gaze.gaze_figures(figures as u32) as usize;
        stand(&mut out, looks, 0, 0.0, q);
    }
    out
}

/// What is asked of the reckoning besides the damage: the share of cases in which `ability` of
/// one side (the attacker's, if `on_target`) never took hold.
#[derive(Clone, Copy)]
struct Watch {
    ability: Ability,
    on_target: bool,
}

pub(crate) struct Reckoning<'a> {
    rules: &'a BattleRules,
    watch: Option<Watch>,
    pub(crate) fears: [f32; 2],
}

impl<'a> Reckoning<'a> {
    fn dropped(&self, on_target: bool) -> Option<Ability> {
        self.watch
            .filter(|w| w.on_target == on_target)
            .map(|w| w.ability)
    }

    /// Strikes each layer, and gives what is left of each by what the striker heals.
    fn blow(&self, by: &Combatant, crew: &[f32], on: &mut Body, onto: bool) -> Vec<Rows> {
        self.blows(by, crew, 1, on, onto)
    }

    /// `times` blows by the same figures.
    fn blows(
        &self,
        by: &Combatant,
        crew: &[f32],
        times: u32,
        on: &mut Body,
        onto: bool,
    ) -> Vec<Rows> {
        let whole = on.whole().max(NEVER);
        let mut after = Vec::new();
        for l in 0..on.layers.len() {
            let state = on.state_of(l);
            let mut attack = Attack::new(self.rules, by, &state, self.dropped(onto));
            let before = on.layers[l].spread.clone();
            let share = total(&before) / whole;
            on.toll.hits += share * attack.mean_hits() * mean(crew) * times as f32;
            let out = if times <= 1 {
                attack.pass(crew, &before)
            } else {
                let mut out: Rows = vec![before.iter().map(|q| q * absent(crew)).collect()];
                for (figures, &q) in crew.iter().enumerate().filter(|(_, q)| **q > 0.0) {
                    let mut rows: Rows = vec![before.clone()];
                    for _ in 0..times {
                        let mut next = Rows::new();
                        for (healed, row) in rows.iter().enumerate().filter(|(_, r)| !r.is_empty())
                        {
                            for (more, left) in attack.pass(&alone(figures), row).iter().enumerate()
                            {
                                put_row(&mut next, healed + more, left, 1.0);
                            }
                        }
                        rows = next;
                    }
                    for (healed, row) in rows.iter().enumerate() {
                        put_row(&mut out, healed, row, q);
                    }
                }
                out
            };
            on.becomes(l, merged(&out, before.len()));
            after.push(out);
        }
        after
    }

    /// The defender heals by what its reply took and is struck by what that left of the attacker:
    /// the more it stole, the fewer strike it. `replied` is the attacker by what was healed.
    fn strike_healed(
        &self,
        by: (&Combatant, f32, u32),
        att: &Body,
        replied: Vec<Rows>,
        def: &mut Body,
    ) {
        let (melee, fear, times) = by;
        let whole = att.whole().max(NEVER);
        let most = replied.iter().map(Vec::len).max().unwrap_or(0);
        let mut after = Vec::new();
        for healed in 0..most {
            let of = |(l, rows): (&Layer, &Rows)| Layer {
                extra: l.extra,
                spread: rows.get(healed).cloned().unwrap_or_default(),
            };
            let left = Body {
                state: att.state,
                layers: (att.layers.iter().zip(&replied))
                    .map(of)
                    .filter(|l| !l.spread.is_empty())
                    .collect(),
                toll: Toll::default(),
            };
            let chance = left.whole() / whole;
            if chance <= NEVER {
                continue;
            }
            let layers = def.layers.iter().map(|l| Layer {
                extra: l.extra,
                spread: l.spread.iter().map(|q| q * chance).collect(),
            });
            let mut body = Body {
                state: def.state,
                layers: layers.collect(),
                toll: Toll::default(),
            };
            body.heal(healed);
            self.blows(melee, &left.crew(fear), times, &mut body, true);
            def.toll.hits += chance * body.toll.hits;
            def.toll.damage += body.toll.damage;
            def.toll.kills += body.toll.kills;
            for layer in body.layers {
                match after
                    .iter_mut()
                    .find(|l: &&mut Layer| l.extra == layer.extra)
                {
                    Some(same) => put(&mut same.spread, &layer.spread, 1.0),
                    None => after.push(layer),
                }
            }
        }
        if !after.is_empty() {
            def.layers = after;
        }
    }

    /// `melee_exchange`, step by step. What a gaze or a throw did to one side counts for the
    /// reply only through the figures it leaves.
    fn melee(&mut self, a: &Fighter, d: &Fighter, wall: Option<&Combatant>) -> (Toll, Toll, f32) {
        let rules = self.rules;
        let (mut att, mut def) = (Body::new(&a.state), Body::new(&d.state));
        if let Some(each) = wall.and_then(|w| area_fire(rules, w, &a.state)) {
            let hits = a.state.hits.max(1) as usize;
            let after = burnt(&att.layers[0].spread, &each, hits);
            att.becomes(0, after);
        }
        if let Some(gaze) = &a.gaze {
            let struck = self.blow(gaze, &gazing(gaze, &att.crew(0.0)), &mut def, true);
            att.heal_from(&struck);
        }
        let twice = if a.hasted { 2 } else { 1 };
        for thrown in [&a.thrown, &a.thrown_second].into_iter().flatten() {
            for _ in 0..twice {
                let struck = self.blow(thrown, &att.crew(0.0), &mut def, true);
                att.heal_from(&struck);
            }
        }
        if let Some(gaze) = &d.gaze {
            let struck = self.blow(gaze, &gazing(gaze, &def.crew(0.0)), &mut att, false);
            def.heal_from(&struck);
        }
        let att_fear = fear_of(rules, &d.melee, &a.state);
        let def_fear = fear_of(rules, &a.melee, &d.state);
        let first = a.first_strike && !d.negate_first_strike;
        let mut reply = Vec::new();
        let mut begun: Vec<Vec<(usize, f32, Vec<f32>)>> = Vec::new();
        if first {
            self.fears[0] = any_afraid(&att, att_fear) * def.alive();
            let crew = att.crew(att_fear);
            let whole = def.whole().max(NEVER);
            let mut healed = vec![absent(&crew)];
            for layer in 0..def.layers.len() {
                let state = def.state_of(layer);
                let hits = def.hits(&def.layers[layer]);
                let before = def.layers[layer].spread.clone();
                let mut strike = Attack::new(rules, &a.melee, &state, self.dropped(true));
                def.toll.hits += total(&before) / whole * strike.mean_hits() * mean(&crew);
                let mut after: Vec<f32> = before.iter().map(|q| q * absent(&crew)).collect();
                let mut of_layer = Vec::new();
                for (figures, &q) in crew.iter().enumerate().filter(|(_, q)| **q > 0.0) {
                    let mut left = vec![0.0; before.len()];
                    for (h, one) in starts(&before, a.first_strike_most > 0) {
                        let rows = strike.pass(&alone(figures), &one);
                        put(&mut healed, &amounts(&rows), q * total(&one) / whole);
                        let to = merged(&rows, one.len());
                        for (l, &chance) in to.iter().enumerate().filter(|(_, q)| **q > 0.0) {
                            let now = l.div_ceil(hits);
                            let most = a.first_strike_most.max(0) as usize;
                            let late = match h {
                                Some(h) if h - l > most => (h - most).div_ceil(hits),
                                _ => 0,
                            };
                            stand(&mut reply, now.max(late), now, def_fear, q * chance);
                        }
                        add(&mut left, &to, 1.0);
                    }
                    add(&mut after, &left, q);
                    of_layer.push((figures, q, left));
                }
                def.becomes(layer, after);
                begun.push(of_layer);
            }
            att.heal_by(&healed);
            reply.iter_mut().for_each(|q| *q /= whole);
        } else {
            reply = def.crew(def_fear);
        }
        self.fears[1] = any_afraid(&def, def_fear) * att.alive();
        let counters = if d.hasted && !rules.changes.haste_counters_once {
            2
        } else {
            1
        };
        let replied = self.blows(&d.melee, &reply, counters, &mut att, false);
        if !first {
            self.fears[0] = any_afraid(&att, att_fear) * def.alive() * att.alive();
            self.strike_healed((&a.melee, att_fear, twice), &att, replied, &mut def);
        } else if a.hasted {
            let whole = def.whole().max(NEVER);
            for (layer, begun) in begun.iter().enumerate() {
                let state = def.state_of(layer);
                let mut again = Attack::new(rules, &a.melee, &state, self.dropped(true));
                let shares: Vec<f32> = begun.iter().map(|(_, q, _)| *q).collect();
                let before = &def.layers[layer].spread;
                let share = total(before) / whole;
                let mut after: Vec<f32> = before.iter().map(|q| q * absent(&shares)).collect();
                for (figures, q, left) in begun {
                    let to = merged(&again.pass(&alone(*figures), left), left.len());
                    add(&mut after, &to, *q);
                    def.toll.hits += share * q * *figures as f32 * again.mean_hits();
                }
                def.becomes(layer, after);
            }
        }
        def.finish(rules, &a.melee);
        att.finish(rules, &d.melee);
        let kept = def.whole() * att.whole();
        (def.toll, att.toll, kept)
    }

    fn shots(&self, by: &Combatant, figures: u32, volleys: u32, on: &DefenderState) -> (Toll, f32) {
        let mut def = Body::new(on);
        self.blows(by, &alone(figures as usize), volleys, &mut def, true);
        def.finish(self.rules, by);
        (def.toll, def.whole())
    }
}

/// The spread as it is, or each number of hit points it may start from alone.
fn starts(spread: &[f32], apart: bool) -> Vec<(Option<usize>, Vec<f32>)> {
    if !apart {
        return vec![(None, spread.to_vec())];
    }
    let some = spread.iter().enumerate().filter(|(_, q)| **q > 0.0);
    some.map(|(h, &q)| {
        let mut one = vec![0.0; spread.len()];
        one[h] = q;
        (Some(h), one)
    })
    .collect()
}

impl Body<'_> {
    fn finish(&mut self, rules: &BattleRules, by: &Combatant) {
        self.toll.dies = self.gone();
        self.toll.hit_chance = hit_chance(rules, by, self.state);
        self.toll.block_chance = block_chance(rules, by, self.state);
    }
}

/// The two sides of an attack as `melee_fighters` and `shot_of` set them up.
pub(crate) enum Sides {
    Melee(Box<(Fighter, Fighter)>, Option<Combatant>),
    Shot {
        by: Box<Combatant>,
        figures: u32,
        volleys: u32,
        on: Box<DefenderState>,
    },
}

impl Sides {
    fn reckon(&self, rules: &BattleRules, watch: Option<Watch>) -> (Toll, Toll, f32, [f32; 2]) {
        let mut r = Reckoning {
            rules,
            watch,
            fears: [0.0; 2],
        };
        match self {
            Sides::Melee(both, wall) => {
                let (dealt, taken, kept) = r.melee(&both.0, &both.1, wall.as_ref());
                (dealt, taken, kept, r.fears)
            }
            Sides::Shot {
                by,
                figures,
                volleys,
                on,
            } => {
                let (dealt, kept) = r.shots(by, *figures, *volleys, on);
                (dealt, Toll::default(), kept, r.fears)
            }
        }
    }

    pub(crate) fn preview(&self, rules: &BattleRules) -> AttackPreview {
        let (dealt, taken, _, _) = self.reckon(rules, None);
        let meets = |by: &Combatant, on: &DefenderState| on.immunities.meets(by.types());
        let wasted = match self {
            Sides::Melee(both, _) => {
                let (a, d) = &**both;
                a.gaze
                    .iter()
                    .chain(&a.thrown)
                    .chain(&a.thrown_second)
                    .chain([&a.melee])
                    .all(|by| meets(by, &d.state))
            }
            Sides::Shot { by, on, .. } => meets(by, on),
        };
        AttackPreview {
            dealt,
            taken,
            wasted,
        }
    }

    pub(crate) fn effects(&self, rules: &BattleRules) -> Vec<EffectOdds> {
        let mut out: Vec<EffectOdds> = Vec::new();
        let mut watch = |by: &Combatant, on: &DefenderState, on_target: bool| {
            let mut found: Vec<Ability> = gazes(by, on).iter().map(|t| t.ability).collect();
            if by.strength_against(&on.immunities) > 0 {
                found.extend(touches(rules, by, on).iter().map(|t| t.ability));
                if by.special.poison > 0 && !on.immunities.has(DamageType::Poison) {
                    found.push(POISON);
                }
                if by.special.power_drain && !on.immunities.has(DamageType::Magic) {
                    found.push(DRAIN);
                }
            }
            for ability in found {
                let known = |e: &EffectOdds| e.ability == ability && e.on_target == on_target;
                if !out.iter().any(known) {
                    let (_, _, never, _) = self.reckon(rules, Some(Watch { ability, on_target }));
                    out.push(EffectOdds {
                        ability,
                        on_target,
                        chance: (1.0 - never).clamp(0.0, 1.0),
                    });
                }
            }
        };
        match self {
            Sides::Shot { by, on, .. } => watch(by, on, true),
            Sides::Melee(both, _) => {
                let (a, d) = &**both;
                for (by, on, on_target) in [(a, &d.state, true), (d, &a.state, false)] {
                    if let Some(gaze) = &by.gaze {
                        watch(gaze, on, on_target);
                    }
                    if on_target {
                        for thrown in [&by.thrown, &by.thrown_second].into_iter().flatten() {
                            watch(thrown, on, on_target);
                        }
                    }
                    watch(&by.melee, on, on_target);
                }
                let (_, _, _, fears) = self.reckon(rules, None);
                for (by, on, on_target, chance) in [
                    (&a.melee, &d.state, true, fears[1]),
                    (&d.melee, &a.state, false, fears[0]),
                ] {
                    if fear_modifier(rules, by, on).is_some() {
                        out.push(EffectOdds {
                            ability: FEAR,
                            on_target,
                            chance,
                        });
                    }
                }
            }
        }
        out
    }
}
