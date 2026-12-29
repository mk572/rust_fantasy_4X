//! The odds of an attack, worked out in the order the dice of `attack` are rolled. A unit is a
//! spread over its hit points: the chance of each number it may have left.

use f4x_def::rules::resistance::{failure_chance, mean_failure};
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

    fn touch(&self, touch: &Touch, spread: &mut [f32]) -> f32 {
        let kept = self.dropped != Some(touch.ability);
        if !touch.steals {
            lose(spread, self.hits(), self.fails(touch), kept);
            return 0.0;
        }
        let die = self.rules.resistance_die.max(1);
        let against = self.resistance(touch).saturating_add(touch.modifier);
        let before = spread.to_vec();
        let alive = total(&before[1..]);
        spread[1..].fill(0.0);
        for roll in 1..=die {
            let stolen = roll.saturating_sub(against).max(0) as usize;
            if stolen > 0 && !kept {
                continue;
            }
            for h in 1..before.len() {
                spread[h.saturating_sub(stolen)] += before[h] / die as f32;
            }
        }
        alive * mean_failure(self.rules, self.resistance(touch), touch.modifier)
    }

    fn hits(&self) -> usize {
        self.on.hits.max(1) as usize
    }

    fn figure(&mut self, spread: &mut Vec<f32>) -> f32 {
        let mut healed = 0.0;
        for touch in std::mem::take(&mut self.touches) {
            healed += self.touch(&touch, spread);
            self.touches.push(touch);
        }
        let hits = self.hits();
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
        healed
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
                    self.touch(gaze, &mut some);
                }
            }
            add(&mut out, &some, 1.0);
        }
        out
    }

    /// The unit after an attack by each number of figures at the chance `crew` gives it, and the
    /// mean the attacker heals.
    fn pass(&mut self, crew: &[f32], spread: &[f32]) -> (Vec<f32>, f32) {
        let after = self.by.special.wound.is_some() || self.drain > 0.0;
        if !after || spread.iter().filter(|q| **q > 0.0).count() < 2 {
            return self.pass_from(crew, spread);
        }
        // What follows a wound asks whether this attack made one, so each start is taken alone.
        let (mut out, mut healed) = (vec![0.0; spread.len()], 0.0);
        for h in 0..spread.len() {
            if spread[h] > 0.0 {
                let mut one = vec![0.0; spread.len()];
                one[h] = spread[h];
                let (to, by) = self.pass_from(crew, &one);
                add(&mut out, &to, 1.0);
                healed += by;
            }
        }
        (out, healed)
    }

    fn pass_from(&mut self, crew: &[f32], spread: &[f32]) -> (Vec<f32>, f32) {
        let mut out: Vec<f32> = spread.iter().map(|q| q * absent(crew)).collect();
        let Some(last) = crew.iter().rposition(|q| *q > 0.0) else {
            return (out, 0.0);
        };
        let start = spread.iter().rposition(|q| *q > 0.0).unwrap_or(0);
        let mut now = match &self.fire {
            Some(each) => burnt(spread, each, self.hits()),
            None => spread.to_vec(),
        };
        if !self.gazes.is_empty() {
            now = self.gaze(&now);
        }
        let (mut own, mut healed) = (0.0, 0.0);
        for (figures, &share) in crew[..=last].iter().enumerate() {
            if figures > 0 && self.strikes && total(&now[1..]) > NEVER {
                own += self.figure(&mut now);
            }
            if share > 0.0 {
                let (done, more) = self.afterwards(&now, start);
                add(&mut out, &done, share);
                healed += share * (own + more);
            }
        }
        (out, healed)
    }

    fn afterwards(&self, spread: &[f32], start: usize) -> (Vec<f32>, f32) {
        let mut done = spread.to_vec();
        if !self.strikes {
            return (done, 0.0);
        }
        if self.dropped == Some(DRAIN) && self.drain > 0.0 {
            for q in &mut done[..start] {
                *q *= 1.0 - self.drain;
            }
        }
        let Some(wound) = self.by.special.wound else {
            return (done, 0.0);
        };
        let struck = total(&done[..start]);
        let more = wound.damage.max(0) as usize;
        for h in 1..start {
            let q = std::mem::take(&mut done[h]);
            done[h.saturating_sub(more)] += q;
        }
        (done, struck * wound.heals as f32)
    }
}

struct Body<'a> {
    state: &'a DefenderState,
    spread: Vec<f32>,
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
            spread,
            toll: Toll::default(),
        }
    }

    fn figures_at(&self, hit_points: usize) -> usize {
        hit_points.div_ceil(self.state.hits.max(1) as usize)
    }

    fn alive(&self) -> f32 {
        total(&self.spread[1..]) / total(&self.spread).max(NEVER)
    }

    fn figures(&self) -> f32 {
        let at = |(h, q): (usize, &f32)| self.figures_at(h) as f32 * q;
        self.spread.iter().enumerate().map(at).sum()
    }

    fn becomes(&mut self, spread: Vec<f32>) {
        let (points, figures) = (mean(&self.spread), self.figures());
        self.spread = spread;
        self.toll.damage += (points - mean(&self.spread)).max(0.0);
        self.toll.kills += (figures - self.figures()).max(0.0);
    }

    /// The chance of each number of figures, less those that `fear` holds.
    fn crew(&self, fear: f32) -> Vec<f32> {
        let whole = total(&self.spread).max(NEVER);
        let mut crew = Vec::new();
        for (h, &q) in self.spread.iter().enumerate() {
            let figures = self.figures_at(h);
            stand(&mut crew, figures, figures, fear, q / whole);
        }
        crew
    }

    fn heal(&mut self, amount: f32) {
        if amount <= 0.0 {
            return;
        }
        let whole = self.state.figures_max as usize * self.state.hits.max(1) as usize;
        let (least, part) = (amount.floor() as usize, amount.fract());
        let mut out = vec![0.0; self.spread.len()];
        out[0] = self.spread[0];
        for (h, &q) in self.spread.iter().enumerate().skip(1) {
            out[(h + least).min(whole).max(h)] += q * (1.0 - part);
            out[(h + least + 1).min(whole).max(h)] += q * part;
        }
        self.spread = out;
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
        .spread
        .iter()
        .enumerate()
        .map(|(h, q)| q * bold.powi(body.figures_at(h) as i32))
        .sum();
    1.0 - brave / total(&body.spread).max(NEVER)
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

    fn blow(&self, by: &Combatant, crew: &[f32], on: &mut Body, on_target: bool) -> f32 {
        let state = on.state;
        let mut attack = Attack::new(self.rules, by, state, self.dropped(on_target));
        on.toll.hits += attack.dice.as_ref().map_or(0.0, |d| d.mean_hits) * mean(crew);
        let (spread, healed) = attack.pass(crew, &on.spread);
        on.becomes(spread);
        healed
    }

    /// `times` blows by the same figures.
    fn blows(&self, by: &Combatant, crew: &[f32], times: u32, on: &mut Body, onto: bool) -> f32 {
        if times <= 1 {
            return self.blow(by, crew, on, onto);
        }
        let state = on.state;
        let mut attack = Attack::new(self.rules, by, state, self.dropped(onto));
        on.toll.hits +=
            attack.dice.as_ref().map_or(0.0, |d| d.mean_hits) * mean(crew) * times as f32;
        let mut out: Vec<f32> = on.spread.iter().map(|q| q * absent(crew)).collect();
        let mut healed = 0.0;
        for (figures, &q) in crew.iter().enumerate().filter(|(_, q)| **q > 0.0) {
            let mut spread = on.spread.clone();
            for _ in 0..times {
                let (next, more) = attack.pass(&alone(figures), &spread);
                spread = next;
                healed += q * more;
            }
            add(&mut out, &spread, q);
        }
        on.becomes(out);
        healed
    }

    /// `melee_exchange`, step by step. What a gaze or a throw did to one side counts for the
    /// reply only through the figures it leaves.
    fn melee(&mut self, a: &Fighter, d: &Fighter, wall: Option<&Combatant>) -> (Toll, Toll, f32) {
        let rules = self.rules;
        let (mut att, mut def) = (Body::new(&a.state), Body::new(&d.state));
        if let Some(each) = wall.and_then(|w| area_fire(rules, w, &a.state)) {
            let hits = a.state.hits.max(1) as usize;
            let after = burnt(&att.spread, &each, hits);
            att.becomes(after);
        }
        if let Some(gaze) = &a.gaze {
            let healed = self.blow(gaze, &gazing(gaze, &att.crew(0.0)), &mut def, true);
            att.heal(healed);
        }
        let twice = if a.hasted { 2 } else { 1 };
        for thrown in [&a.thrown, &a.thrown_second].into_iter().flatten() {
            for _ in 0..twice {
                let healed = self.blow(thrown, &att.crew(0.0), &mut def, true);
                att.heal(healed);
            }
        }
        if let Some(gaze) = &d.gaze {
            let healed = self.blow(gaze, &gazing(gaze, &def.crew(0.0)), &mut att, false);
            def.heal(healed);
        }
        let att_fear = fear_of(rules, &d.melee, &a.state);
        let def_fear = fear_of(rules, &a.melee, &d.state);
        let first = a.first_strike && !d.negate_first_strike;
        let mut reply = Vec::new();
        let mut begun: Vec<(usize, f32, Vec<f32>)> = Vec::new();
        if first {
            self.fears[0] = any_afraid(&att, att_fear) * def.alive();
            let crew = att.crew(att_fear);
            let mut strike = Attack::new(rules, &a.melee, &d.state, self.dropped(true));
            def.toll.hits += strike.dice.as_ref().map_or(0.0, |d| d.mean_hits) * mean(&crew);
            let mut healed = 0.0;
            for (figures, &q) in crew.iter().enumerate().filter(|(_, q)| **q > 0.0) {
                let mut left = vec![0.0; def.spread.len()];
                for (h, one) in starts(&def.spread, a.first_strike_most > 0) {
                    let (to, more) = strike.pass(&alone(figures), &one);
                    healed += q * more;
                    for (l, &chance) in to.iter().enumerate().filter(|(_, q)| **q > 0.0) {
                        let now = def.figures_at(l);
                        let most = a.first_strike_most.max(0) as usize;
                        let late = match h {
                            Some(h) if h - l > most => def.figures_at(h - most),
                            _ => 0,
                        };
                        stand(&mut reply, now.max(late), now, def_fear, q * chance);
                    }
                    add(&mut left, &to, 1.0);
                }
                begun.push((figures, q, left));
            }
            let mut after: Vec<f32> = def.spread.iter().map(|q| q * absent(&crew)).collect();
            let whole = total(&def.spread).max(NEVER);
            for (_, q, left) in &begun {
                add(&mut after, left, *q);
            }
            def.becomes(after);
            att.heal(healed);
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
        let healed = self.blows(&d.melee, &reply, counters, &mut att, false);
        if !first {
            def.heal(healed);
            self.fears[0] = any_afraid(&att, att_fear) * def.alive() * att.alive();
            let crew = att.crew(att_fear);
            self.blows(&a.melee, &crew, twice, &mut def, true);
        } else if a.hasted {
            let mut again = Attack::new(rules, &a.melee, &d.state, self.dropped(true));
            let shares: Vec<f32> = begun.iter().map(|(_, q, _)| *q).collect();
            let mut after: Vec<f32> = def.spread.iter().map(|q| q * absent(&shares)).collect();
            for (figures, q, left) in &begun {
                let (to, _) = again.pass(&alone(*figures), left);
                add(&mut after, &to, *q);
                def.toll.hits +=
                    q * *figures as f32 * again.dice.as_ref().map_or(0.0, |d| d.mean_hits);
            }
            def.becomes(after);
        }
        def.finish(rules, &a.melee);
        att.finish(rules, &d.melee);
        let kept = total(&def.spread) * total(&att.spread);
        (def.toll, att.toll, kept)
    }

    fn shots(&self, by: &Combatant, figures: u32, volleys: u32, on: &DefenderState) -> (Toll, f32) {
        let mut def = Body::new(on);
        self.blows(by, &alone(figures as usize), volleys, &mut def, true);
        def.finish(self.rules, by);
        (def.toll, total(&def.spread))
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
        self.toll.dies = self.spread[0] / total(&self.spread).max(NEVER);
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
