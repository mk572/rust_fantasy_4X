//! Attack resolution (dice, blocks, figures, melee order) as pure functions, after the original's
//! `Battle_Unit_Process_Attack` and `Battle_Unit_Attack_Target`.

pub use f4x_def::rules::attack_nature::Mode;
use f4x_def::rules::attack_nature::{delivery, AttackNature};
use f4x_def::rules::damage_type::{DamageType, DamageTypes};
use f4x_def::rules::immunity::{effective_defense, effective_resistance, Immunities};
use f4x_def::rules::realm::Realm;
use f4x_def::rules::unit_effect::{UnitEffect, UnitEffects};
use f4x_def::rules::SpellId;
use f4x_def::rules::{BattleRules, CombatDie};
use rand::{Rng, RngExt};

use crate::special::SpecialAttacks;
use f4x_def::rules::resistance::resistance_failure;

impl Combatant {
    /// The strikes of its gaze's strength: a doom gaze has one for the whole unit, any other one
    /// for each figure.
    pub fn gaze_figures(&self, figures: u32) -> u32 {
        if self.nature.types.contains(DamageType::Doom) {
            figures.min(1)
        } else {
            figures
        }
    }

    pub fn hit_sides_total(&self, more: i32, rules: &BattleRules) -> i32 {
        (self.to_hit + more)
            .saturating_mul(rules.combat_die.plus_sides)
            .saturating_add(self.hit_sides)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Combatant {
    pub strength: i32,
    pub to_hit: i32,
    pub hit_sides: i32,
    pub miss_percent: i32,
    pub least_damage: Option<f4x_def::rules::LeastDamage>,
    pub mode: Mode,
    pub nature: AttackNature,
    pub parts: Vec<(i32, DamageTypes)>,
    pub special: SpecialAttacks,
    pub eldritch: bool,
    pub block_penalty: i32,
    pub immolation: bool,
    pub fear: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DefenderState {
    pub hits: i32,
    pub extra_hits: i32,
    pub defense: i32,
    pub immunities: Immunities,
    pub resistance: i32,
    pub enchantments: Vec<SpellId>,
    pub effects: UnitEffects,
    pub realm: Option<Realm>,
    pub undead: bool,
    pub figures_max: u32,
    pub to_block: i32,
    pub block_sides: i32,
    pub figures: u32,
    pub front_damage: i32,
    pub lucky: bool,
}

#[cfg(any(test, feature = "testutil"))]
impl DefenderState {
    pub fn put_enchantment(&mut self, spell: SpellId) {
        let rules = &f4x_def::testdir::shipped().rules;
        self.enchantments.push(spell);
        self.immunities.add_spell(spell, rules);
        self.effects.union(UnitEffects::of(rules.spells.get(spell)));
    }
}

impl DefenderState {
    fn takes_doom(&self, attacker: &Combatant) -> bool {
        self.immunities
            .convert(attacker.types())
            .contains(DamageType::Doom)
    }

    fn defense_versus(&self, attacker: &Combatant, rules: &BattleRules) -> Option<i32> {
        let types = self.immunities.convert(attacker.types());
        let defense = if self.effects.contains(UnitEffect::Berserk) {
            0
        } else {
            self.defense + self.immunities.defence_bonus(types)
        };
        effective_defense(
            defense,
            &self.immunities,
            types,
            attacker.nature.armor_piercing,
            rules,
        )
    }

    fn blocks(
        &self,
        defense: i32,
        attacker: &Combatant,
        rules: &BattleRules,
        rng: &mut dyn Rng,
    ) -> i32 {
        let invulnerable = self.effects.contains(UnitEffect::Invulnerability);
        let (bonus_dice, base_dice) = self.block_dice(defense, rules);
        roll_successes_by(
            rules.combat_die,
            bonus_dice,
            self.block_sides_against(attacker, rules),
            rng,
        ) + roll_successes_by(rules.combat_die, base_dice, 0, rng)
            + if invulnerable {
                rules.invulnerability_block
            } else {
                0
            }
    }

    fn block_sides_against(&self, attacker: &Combatant, rules: &BattleRules) -> i32 {
        let eldritch = if attacker.eldritch {
            rules.to_hit.eldritch_block_penalty
        } else {
            0
        };
        (self.to_block - eldritch - attacker.block_penalty)
            .saturating_mul(rules.combat_die.plus_sides)
            + self.block_sides
    }

    fn block_dice(&self, defense: i32, rules: &BattleRules) -> (i32, i32) {
        match rules.changes.block_bonus_dice {
            Some(cap) => (defense.min(cap.max(0)), (defense - cap.max(0)).max(0)),
            None => (defense, 0),
        }
    }

    pub fn hit_points(&self) -> i32 {
        if self.figures == 0 {
            return 0;
        }
        self.figures as i32 * self.hits - self.front_damage
    }

    pub fn resistance_failure(
        &self,
        rules: &BattleRules,
        realm: Option<Realm>,
        modifier: i32,
        rng: &mut dyn Rng,
    ) -> i32 {
        let resistance = effective_resistance(self.resistance, &self.immunities, realm);
        resistance_failure(rules, resistance, modifier, rng)
    }

    fn luck_against(&self, rules: &BattleRules) -> i32 {
        if self.lucky {
            rules.lucky.attacker_to_hit
        } else {
            0
        }
    }

    pub fn heal(&mut self, amount: i32) {
        self.heal_by(amount, false);
    }

    pub fn heal_overflow(&mut self, amount: i32) {
        self.heal_by(amount, true);
    }

    fn heal_by(&mut self, amount: i32, overflow: bool) {
        if self.figures == 0 || amount <= 0 {
            return;
        }
        let front = self.front_damage - amount;
        if front >= 0 {
            self.front_damage = front;
            return;
        }
        self.front_damage = 0;
        let mut balance = front;
        while balance < 0 && self.figures < self.figures_max {
            self.figures += 1;
            balance += self.hits;
        }
        if balance > 0 {
            self.front_damage = balance;
        } else if overflow && self.figures_max > 0 {
            let extra = (-balance) / self.figures_max as i32;
            self.hits += extra;
            self.extra_hits += extra;
        }
    }
}

impl Combatant {
    pub fn types(&self) -> DamageTypes {
        self.nature.types.with(delivery(self.mode))
    }

    pub fn strength_against(&self, immunities: &Immunities) -> i32 {
        let lost: i32 = self
            .parts
            .iter()
            .filter(|(_, types)| immunities.stops(immunities.convert(*types)))
            .map(|(dice, _)| dice)
            .sum();
        self.strength - lost.clamp(0, self.strength.max(0))
    }
}

pub fn unblockable(def: &mut DefenderState, points: i32) -> Damage {
    let mut total = Damage::default();
    let mut left = points;
    while left > 0 && def.figures > 0 {
        let need = def.hits - def.front_damage;
        if left >= need {
            total.points += need;
            total.kills += 1;
            def.figures -= 1;
            def.front_damage = 0;
            left -= need;
        } else {
            def.front_damage += left;
            total.points += left;
            left = 0;
        }
    }
    total
}

pub fn kill_figure(def: &mut DefenderState) -> Damage {
    unblockable(def, def.hits)
}

pub fn roll_successes(die: CombatDie, dice: i32, pluses: i32, rng: &mut dyn Rng) -> i32 {
    roll_successes_by(die, dice, pluses.saturating_mul(die.plus_sides), rng)
}

pub fn roll_successes_by(die: CombatDie, dice: i32, sides: i32, rng: &mut dyn Rng) -> i32 {
    let lowest = die.lowest_success_by(sides);
    (0..dice.max(0))
        .filter(|_| rng.random_range(1..=die.sides.max(1)) >= lowest)
        .count() as i32
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Damage {
    pub points: i32,
    pub kills: u32,
    pub healed: i32,
    pub drained: i32,
    pub gone: i32,
    pub mana_lost: i32,
}

impl Damage {
    pub fn all_gone(self) -> Damage {
        Damage {
            gone: self.points,
            drained: 0,
            ..self
        }
    }

    pub fn all_drained(self) -> Damage {
        Damage {
            drained: self.points,
            gone: 0,
            ..self
        }
    }
}

impl std::ops::AddAssign for Damage {
    fn add_assign(&mut self, other: Damage) {
        self.points += other.points;
        self.kills += other.kills;
        self.healed += other.healed;
        self.drained += other.drained;
        self.gone += other.gone;
        self.mana_lost += other.mana_lost;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AttackPreview {
    pub hits: f32,
    pub blocked: f32,
    pub damage: f32,
    pub kills: f32,
    pub wasted: bool,
}

impl AttackPreview {
    pub fn times(self, times: u32, figures: u32, hit_points: i32) -> AttackPreview {
        let t = times as f32;
        AttackPreview {
            hits: self.hits * t,
            blocked: self.blocked * t,
            damage: (self.damage * t).min(hit_points.max(0) as f32),
            kills: (self.kills * t).min(figures as f32),
            wasted: self.wasted,
        }
    }

    pub fn plus(self, other: AttackPreview, figures: u32, hit_points: i32) -> AttackPreview {
        AttackPreview {
            hits: self.hits + other.hits,
            blocked: self.blocked + other.blocked,
            damage: (self.damage + other.damage).min(hit_points.max(0) as f32),
            kills: (self.kills + other.kills).min(figures as f32),
            wasted: self.wasted && other.wasted,
        }
    }
}

fn successes_pmf(dice: i32, p: f32) -> Vec<f32> {
    let mut pmf = vec![1.0];
    for _ in 0..dice.max(0) {
        let mut next = vec![0.0; pmf.len() + 1];
        for (k, &q) in pmf.iter().enumerate() {
            next[k] += q * (1.0 - p);
            next[k + 1] += q * p;
        }
        pmf = next;
    }
    pmf
}

fn convolve(a: &[f32], b: &[f32]) -> Vec<f32> {
    let mut out = vec![0.0; a.len() + b.len() - 1];
    for (i, &qa) in a.iter().enumerate() {
        for (j, &qb) in b.iter().enumerate() {
            out[i + j] += qa * qb;
        }
    }
    out
}

fn mean_of(pmf: &[f32]) -> f32 {
    pmf.iter().enumerate().map(|(k, &q)| k as f32 * q).sum()
}

struct Tally {
    standing: f32,
    points: f32,
    kills: f32,
    hits_of: f32,
}

impl Tally {
    fn kill(&mut self, times: f32, p: f32) {
        let removed = (times * p).min(self.standing);
        self.standing -= removed;
        self.kills += removed;
        self.points += removed * self.hits_of;
    }
}

struct Swing {
    net: Vec<f32>,
    hits: f32,
    blocks: f32,
}

fn swing(
    rules: &BattleRules,
    attacker: &Combatant,
    def: &DefenderState,
    defense: i32,
    strength: i32,
) -> Swing {
    if def.takes_doom(attacker) {
        let mut net = vec![0.0; strength.max(0) as usize + 1];
        net[strength.max(0) as usize] = 1.0;
        return Swing {
            net,
            hits: strength as f32,
            blocks: 0.0,
        };
    }
    let die = rules.combat_die;
    let p_hit = die.odds_by(attacker.hit_sides_total(def.luck_against(rules), rules))
        * (1.0 - attacker.miss_percent.clamp(0, 100) as f32 / 100.0);
    let (bonus_dice, base_dice) = def.block_dice(defense, rules);
    let (p_bonus, p_base) = (
        die.odds_by(def.block_sides_against(attacker, rules)),
        die.odds_by(0),
    );
    let free = if def.effects.contains(UnitEffect::Invulnerability) {
        rules.invulnerability_block
    } else {
        0
    };
    let hits_pmf = successes_pmf(strength, p_hit);
    let blocks_pmf = convolve(
        &successes_pmf(bonus_dice, p_bonus),
        &successes_pmf(base_dice, p_base),
    );
    let mut net = vec![0.0; hits_pmf.len()];
    for (h, &qh) in hits_pmf.iter().enumerate() {
        for (b, &qb) in blocks_pmf.iter().enumerate() {
            net[(h as i32 - b as i32 - free).max(0) as usize] += qh * qb;
        }
    }
    Swing {
        net,
        hits: mean_of(&hits_pmf),
        blocks: mean_of(&blocks_pmf) + free as f32,
    }
}

/// The preview is the roll's mean within a fifth; Power Drain is not counted.
pub fn preview_attack(
    rules: &BattleRules,
    attacker: &Combatant,
    figures: u32,
    def: &DefenderState,
) -> AttackPreview {
    let wasted = def.immunities.meets(attacker.types());
    let mut out = AttackPreview {
        wasted,
        ..Default::default()
    };
    if def.figures == 0 {
        return out;
    }
    let sp = &attacker.special;
    let hits_of = def.hits.max(1) as f32;
    let touchable = !def.immunities.has(DamageType::Magic);
    let n = figures as f32;
    let mut t = Tally {
        standing: def.figures as f32,
        points: 0.0,
        kills: 0.0,
        hits_of,
    };
    let fails = |realm: Option<Realm>, modifier: i32| {
        f4x_def::rules::resistance::failure_chance(
            rules,
            effective_resistance(def.resistance, &def.immunities, realm),
            modifier,
        )
    };
    if attacker.immolation && attacker.mode == Mode::Melee && touchable {
        let fire = Combatant {
            strength: rules.immolation_strength,
            mode: Mode::Ranged,
            nature: AttackNature::magical(Realm::Chaos, &[DamageType::Fire]),
            ..Combatant::default()
        };
        let strength = fire.strength_against(&def.immunities);
        if let Some(defense) = def.defense_versus(&fire, rules).filter(|_| strength > 0) {
            let one = swing(rules, &fire, def, defense, strength);
            let per_figure = |cap: f32| {
                one.net
                    .iter()
                    .enumerate()
                    .map(|(d, &q)| q * (d as f32).min(cap))
                    .sum::<f32>()
            };
            let dies: f32 = one
                .net
                .iter()
                .enumerate()
                .filter(|(d, _)| *d as f32 >= hits_of)
                .map(|(_, &q)| q)
                .sum();
            t.points += t.standing * per_figure(hits_of);
            t.kills += t.standing * dies;
            t.standing -= t.standing * dies;
        }
    }
    if attacker.mode == Mode::ThrownOrBreath && sp.has_gaze() && touchable {
        let gazed = def.figures as f32;
        if sp.stoning_gaze && !def.immunities.has(DamageType::Stoning) {
            t.kill(gazed, fails(Some(Realm::Nature), -sp.penalty));
        }
        if sp.death_gaze && !def.immunities.has(DamageType::Death) {
            t.kill(gazed, fails(Some(Realm::Death), -sp.penalty));
        }
    }
    if touchable {
        if sp.dispel_evil && matches!(def.realm, Some(Realm::Chaos | Realm::Death)) {
            let modifier = if def.undead {
                rules.touches.dispel_evil_undead_modifier
            } else {
                rules.touches.dispel_evil_modifier
            };
            t.kill(n, fails(Some(Realm::Life), modifier - sp.dispel_more));
        }
        if sp.exorcise && (def.realm.is_some() || def.undead) {
            let mut modifier = if rules.touches.exorcise_by_level && sp.penalty > 0 {
                -sp.penalty
            } else {
                rules.touches.exorcise_modifier
            };
            if def.undead {
                modifier += rules.touches.exorcise_undead_modifier;
            }
            t.kill(n, fails(Some(Realm::Life), modifier));
        }
        if sp.stoning_touch && !def.immunities.has(DamageType::Stoning) {
            let modifier = -sp.penalty - sp.stoning_extra(rules);
            t.kill(n, fails(Some(Realm::Nature), modifier));
        }
        if sp.death_touch && !def.immunities.has(DamageType::Death) {
            let modifier = -sp.penalty - sp.death_extra(rules);
            t.kill(n, fails(Some(Realm::Death), modifier));
        }
        if sp.life_steal && !def.immunities.has(DamageType::Death) {
            let resistance =
                effective_resistance(def.resistance, &def.immunities, Some(Realm::Death));
            let stolen = n * f4x_def::rules::resistance::mean_failure(
                rules,
                resistance,
                -sp.steal_penalty(rules),
            );
            let taken = stolen.min(t.standing * hits_of);
            t.points += taken;
            t.kills += taken / hits_of;
            t.standing -= taken / hits_of;
        }
        if sp.destruction {
            t.kill(n, fails(Some(Realm::Chaos), -sp.destroy_penalty));
        }
    }
    let strength = attacker.strength_against(&def.immunities);
    let defense = def.defense_versus(attacker, rules).filter(|_| strength > 0);
    if let (Some(defense), true) = (defense, t.standing > 0.0) {
        let one = swing(rules, attacker, def, defense, strength);
        let mut all = vec![1.0];
        for _ in 0..figures {
            all = convolve(&all, &one.net);
        }
        let left = (t.standing * hits_of - def.front_damage.max(0) as f32).max(0.0);
        let front = def.front_damage.max(0) as f32;
        let (mut dealt, mut killed) = (0.0, 0.0);
        for (d, &q) in all.iter().enumerate() {
            let d = d as f32;
            dealt += q * d.min(left);
            killed += q * ((front + d) / hits_of).floor().min(t.standing);
        }
        t.points += dealt;
        t.kills += killed;
        out.hits = n * one.hits;
        out.blocked = n.min(def.figures as f32) * one.blocks;
    }
    if sp.poison > 0 && !def.immunities.has(DamageType::Poison) {
        let each = fails(None, 0);
        let taken =
            (n * sp.poison as f32 * each).min((def.hit_points() as f32 - t.points).max(0.0));
        t.points += taken;
        t.kills += taken / hits_of;
    }
    out.damage = t.points.min(def.hit_points() as f32);
    out.kills = t.kills.min(def.figures as f32);
    out
}

/// Order as in the original: a gaze once, then per figure the touches, blows and poison.
pub fn process_attack(
    rules: &BattleRules,
    attacker: &Combatant,
    figures: u32,
    def: &mut DefenderState,
    rng: &mut dyn Rng,
) -> Damage {
    let mut total = Damage::default();
    let sp = &attacker.special;
    // As in the original, magic immunity stops melee touches and gazes, not thrown, poison touch or doom.
    let touchable = !def.immunities.has(DamageType::Magic);
    if attacker.immolation && attacker.mode == Mode::Melee && touchable && def.figures > 0 {
        let fire = Combatant {
            strength: rules.immolation_strength,
            mode: Mode::Ranged,
            nature: AttackNature::magical(Realm::Chaos, &[DamageType::Fire]),
            ..Combatant::default()
        };
        total += spell_attack(rules, &fire, Volley::Area, def, rng);
    }
    if attacker.mode == Mode::ThrownOrBreath && sp.has_gaze() && touchable {
        let gazed = def.figures;
        if sp.stoning_gaze && !def.immunities.has(DamageType::Stoning) {
            for _ in 0..gazed {
                if def.resistance_failure(rules, Some(Realm::Nature), -sp.penalty, rng) > 0 {
                    total += kill_figure(def).all_gone();
                }
            }
        }
        if sp.death_gaze && !def.immunities.has(DamageType::Death) {
            for _ in 0..gazed {
                if def.resistance_failure(rules, Some(Realm::Death), -sp.penalty, rng) > 0 {
                    total += kill_figure(def);
                }
            }
        }
    }
    let strength = attacker.strength_against(&def.immunities);
    if strength <= 0 || def.figures == 0 {
        return total;
    }
    let defense = def.defense_versus(attacker, rules);
    for _ in 0..figures {
        if def.figures == 0 {
            break;
        }
        if touchable {
            if sp.dispel_evil && matches!(def.realm, Some(Realm::Chaos | Realm::Death)) {
                let modifier = if def.undead {
                    rules.touches.dispel_evil_undead_modifier
                } else {
                    rules.touches.dispel_evil_modifier
                };
                if def.resistance_failure(rules, Some(Realm::Life), modifier, rng) > 0 {
                    total += kill_figure(def).all_gone();
                }
            }
            if sp.exorcise && (def.realm.is_some() || def.undead) {
                let mut modifier = if rules.touches.exorcise_by_level && sp.penalty > 0 {
                    -sp.penalty
                } else {
                    rules.touches.exorcise_modifier
                };
                if def.undead {
                    modifier += rules.touches.exorcise_undead_modifier;
                }
                if def.resistance_failure(rules, Some(Realm::Life), modifier, rng) > 0 {
                    total += kill_figure(def).all_gone();
                }
            }
            if sp.stoning_touch
                && !def.immunities.has(DamageType::Stoning)
                && def.resistance_failure(
                    rules,
                    Some(Realm::Nature),
                    -sp.penalty - sp.stoning_extra(rules),
                    rng,
                ) > 0
            {
                total += kill_figure(def).all_gone();
            }
            if sp.death_touch
                && !def.immunities.has(DamageType::Death)
                && def.resistance_failure(
                    rules,
                    Some(Realm::Death),
                    -sp.penalty - sp.death_extra(rules),
                    rng,
                ) > 0
            {
                total += kill_figure(def);
            }
            if sp.life_steal && !def.immunities.has(DamageType::Death) {
                let stolen = def.resistance_failure(
                    rules,
                    Some(Realm::Death),
                    -sp.steal_penalty(rules),
                    rng,
                );
                total += unblockable(def, stolen).all_drained();
                total.healed += stolen;
            }
            if sp.destruction
                && def.resistance_failure(rules, Some(Realm::Chaos), -sp.destroy_penalty, rng) > 0
            {
                total += kill_figure(def).all_gone();
            }
        }
        if def.figures == 0 {
            break;
        }
        let mut least = 0;
        let mut dmg = if let Some(defense) = defense {
            if def.takes_doom(attacker) {
                strength
            } else {
                let hits = roll_successes_by(
                    rules.combat_die,
                    strength,
                    attacker.hit_sides_total(def.luck_against(rules), rules),
                    rng,
                );
                let hits = landed(hits, attacker.miss_percent, rng);
                least = attacker.least_damage.map_or(0, |l| l.of(hits));
                (hits - def.blocks(defense, attacker, rules, rng)).max(least)
            }
        } else {
            0
        };
        let mut dealt = 0;
        while dmg > 0 && def.figures > 0 {
            let need = def.hits - def.front_damage;
            if dmg >= need {
                total.points += need;
                total.kills += 1;
                def.figures -= 1;
                def.front_damage = 0;
                dmg -= need;
                dealt += need;
                if dmg > 0 && !def.takes_doom(attacker) {
                    let blocked = def.blocks(defense.unwrap_or(0), attacker, rules, rng);
                    dmg = (dmg - blocked).max(dmg.min(least - dealt)).max(0);
                }
            } else {
                def.front_damage += dmg;
                total.points += dmg;
                dmg = 0;
            }
        }
        if sp.poison > 0 && !def.immunities.has(DamageType::Poison) {
            for _ in 0..sp.poison {
                if def.figures > 0 && def.resistance_failure(rules, None, 0, rng) > 0 {
                    total += unblockable(def, 1);
                }
            }
        }
    }
    if sp.power_drain
        && touchable
        && total.points > 0
        && def.resistance_failure(rules, Some(Realm::Death), 0, rng) > 0
    {
        total.mana_lost = rng.random_range(rules.power_drain_min..=rules.power_drain_max);
    }
    if let Some(wound) = sp.wound {
        if total.points > 0 {
            if def.figures > 0 {
                total += unblockable(def, wound.damage);
            }
            total.healed += wound.heals;
        }
    }
    if sp.create_undead && !def.immunities.has(DamageType::Magic) {
        total.drained = total.points - total.gone;
    }
    total
}

fn landed(hits: i32, miss_percent: i32, rng: &mut dyn Rng) -> i32 {
    if miss_percent <= 0 {
        return hits;
    }
    (0..hits)
        .filter(|_| rng.random_range(0..100) >= miss_percent)
        .count() as i32
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Volley {
    Bolt,
    Area,
    Chain,
}

pub fn spell_attack(
    rules: &BattleRules,
    attacker: &Combatant,
    volley: Volley,
    def: &mut DefenderState,
    rng: &mut dyn Rng,
) -> Damage {
    if attacker.strength <= 0 || def.figures == 0 {
        return Damage::default();
    }
    let Some(defense) = def.defense_versus(attacker, rules) else {
        return Damage::default();
    };
    let blow = |strength: i32, rng: &mut dyn Rng| {
        if def.takes_doom(attacker) {
            strength
        } else {
            let hits = roll_successes_by(
                rules.combat_die,
                strength,
                attacker.hit_sides_total(def.luck_against(rules), rules),
                rng,
            );
            let hits = landed(hits, attacker.miss_percent, rng);
            (hits - def.blocks(defense, attacker, rules, rng)).max(0)
        }
    };
    match volley {
        Volley::Bolt => process_attack(
            rules,
            &Combatant {
                special: SpecialAttacks::default(),
                ..attacker.clone()
            },
            1,
            def,
            rng,
        ),
        Volley::Area => {
            let hits = def.hits;
            let pooled: i32 = (0..def.figures)
                .map(|_| {
                    let d = blow(attacker.strength, rng);
                    if d > hits {
                        hits
                    } else {
                        d
                    }
                })
                .sum();
            unblockable(def, pooled)
        }
        Volley::Chain => {
            let pooled: i32 = (1..=attacker.strength)
                .rev()
                .map(|strength| blow(strength, rng))
                .sum();
            unblockable(def, pooled)
        }
    }
}

#[derive(Debug, Clone)]
pub struct Fighter {
    pub melee: Combatant,
    pub thrown: Option<Combatant>,
    pub thrown_second: Option<Combatant>,
    pub gaze: Option<Combatant>,
    pub first_strike: bool,
    pub negate_first_strike: bool,
    pub first_strike_most: i32,
    pub hasted: bool,
    pub state: DefenderState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Exchange {
    pub dealt: Damage,
    pub taken: Damage,
}

/// Order of blows: ReMoM `Combat.c`, `Battle_Unit_Attack`.
pub fn melee_exchange(
    rules: &BattleRules,
    att: &mut Fighter,
    def: &mut Fighter,
    rng: &mut dyn Rng,
) -> Exchange {
    let mut out = Exchange::default();
    // A gaze looks once, however hasted its figures are.
    if let Some(gaze) = att.gaze.as_ref() {
        if def.state.figures > 0 && att.state.figures > 0 {
            let figures = gaze.gaze_figures(att.state.figures);
            let d = process_attack(rules, gaze, figures, &mut def.state, rng);
            att.state.heal_overflow(d.healed);
            out.dealt += d;
        }
    }
    for thrown in [&att.thrown, &att.thrown_second].into_iter().flatten() {
        let times = if att.hasted { 2 } else { 1 };
        for _ in 0..times {
            if def.state.figures == 0 {
                break;
            }
            let d = process_attack(rules, thrown, att.state.figures, &mut def.state, rng);
            att.state.heal_overflow(d.healed);
            out.dealt += d;
        }
    }
    if let Some(gaze) = def.gaze.as_ref() {
        if def.state.figures > 0 && att.state.figures > 0 {
            let figures = gaze.gaze_figures(def.state.figures);
            let d = process_attack(rules, gaze, figures, &mut att.state, rng);
            def.state.heal_overflow(d.healed);
            out.taken += d;
        }
    }
    // Fear is rolled once for each side and holds for both blows of a hasted unit.
    let mut att_feared = None;
    let mut def_feared = None;
    let first_strike = att.first_strike && !def.negate_first_strike;
    let mut late = 0;
    if first_strike && def.state.figures > 0 {
        let figures = att.state.figures.saturating_sub(feared_once(
            rules,
            &mut att_feared,
            &def.melee,
            &att.state,
            rng,
        ));
        let before = (def.state.figures, def.state.front_damage);
        let d = process_attack(rules, &att.melee, figures, &mut def.state, rng);
        att.state.heal_overflow(d.healed);
        out.dealt += d;
        let most = att.first_strike_most;
        if most > 0 && d.points > most {
            let lost = ((before.1 + most) / def.state.hits.max(1)) as u32;
            late = before.0.saturating_sub(lost);
        }
    }
    // A hasted first striker's second blow is made during the counter-attack, so it loses no figures to it.
    let before_counter = att.state.figures;
    let counters = if def.hasted && !rules.changes.haste_counters_once {
        2
    } else {
        1
    };
    for _ in 0..counters {
        let standing = def.state.figures.max(late);
        if standing > 0 && att.state.figures > 0 {
            let figures = standing.saturating_sub(feared_once(
                rules,
                &mut def_feared,
                &att.melee,
                &def.state,
                rng,
            ));
            let d = process_attack(rules, &def.melee, figures, &mut att.state, rng);
            def.state.heal_overflow(d.healed);
            out.taken += d;
        }
    }
    if !first_strike && att.state.figures > 0 && def.state.figures > 0 {
        let figures = att.state.figures.saturating_sub(feared_once(
            rules,
            &mut att_feared,
            &def.melee,
            &att.state,
            rng,
        ));
        for _ in 0..if att.hasted { 2 } else { 1 } {
            let d = process_attack(rules, &att.melee, figures, &mut def.state, rng);
            att.state.heal_overflow(d.healed);
            out.dealt += d;
        }
    } else if first_strike && att.hasted && def.state.figures > 0 {
        let figures = before_counter.saturating_sub(feared_once(
            rules,
            &mut att_feared,
            &def.melee,
            &att.state,
            rng,
        ));
        let d = process_attack(rules, &att.melee, figures, &mut def.state, rng);
        att.state.heal_overflow(d.healed);
        out.dealt += d;
    }
    out
}

fn feared_once(
    rules: &BattleRules,
    cache: &mut Option<u32>,
    attacker: &Combatant,
    def: &DefenderState,
    rng: &mut dyn Rng,
) -> u32 {
    *cache.get_or_insert_with(|| feared_figures(rules, attacker, def, rng))
}

fn feared_figures(
    rules: &BattleRules,
    attacker: &Combatant,
    def: &DefenderState,
    rng: &mut dyn Rng,
) -> u32 {
    if !attacker.fear || def.immunities.has(DamageType::Death) {
        return 0;
    }
    (0..def.figures)
        .filter(|_| def.resistance_failure(rules, Some(Realm::Death), rules.fear_modifier, rng) > 0)
        .count() as u32
}

pub fn ranged_attack(
    rules: &BattleRules,
    attacker: &Combatant,
    figures: u32,
    def: &mut DefenderState,
    rng: &mut dyn Rng,
) -> Damage {
    process_attack(rules, attacker, figures, def, rng)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand_pcg::Pcg64Mcg;

    fn rules() -> BattleRules {
        f4x_def::testdir::shipped().rules.battle.clone()
    }

    fn rng(seed: u64) -> Pcg64Mcg {
        Pcg64Mcg::seed_from_u64(seed)
    }

    fn def(figures: u32, hits: i32, defense: i32) -> DefenderState {
        DefenderState {
            hits,
            defense,
            to_block: 0,
            block_sides: 0,
            figures,
            front_damage: 0,
            ..DefenderState::default()
        }
    }

    #[test]
    fn a_capped_first_strike_leaves_the_defender_figures_to_strike_back_with() {
        let taken = |first_strike_most: i32| {
            let side = |strength: i32, first_strike: bool| Fighter {
                melee: combatant(strength, 7),
                thrown: None,
                thrown_second: None,
                gaze: None,
                first_strike,
                negate_first_strike: false,
                first_strike_most,
                hasted: false,
                state: def(4, 2, 0),
            };
            let (mut att, mut def) = (side(20, true), side(20, false));
            melee_exchange(&rules(), &mut att, &mut def, &mut rng(1))
        };
        let (all, capped) = (taken(0), taken(1));
        assert_eq!(all.taken.points, 0, "wiped out before it can answer");
        assert!(capped.taken.points > 0);
        assert_eq!(capped.dealt, all.dealt, "the damage itself is not cut");
    }

    fn combatant(strength: i32, to_hit: i32) -> Combatant {
        Combatant {
            strength,
            to_hit,
            ..Combatant::default()
        }
    }

    #[test]
    fn a_defender_that_is_always_missed_takes_nothing_and_one_never_missed_the_same_dice() {
        let blow = |miss_percent: i32, seed: u64| {
            let attacker = Combatant {
                miss_percent,
                ..combatant(8, 0)
            };
            let mut target = def(8, 3, 0);
            process_attack(&rules(), &attacker, 8, &mut target, &mut rng(seed)).points
        };
        for seed in 0..20 {
            assert_eq!(blow(100, seed), 0);
            assert!(blow(0, seed) > 0);
            assert!(blow(50, seed) <= 8 * 3);
        }
        assert!((0..20).map(|s| blow(50, s)).sum::<i32>() < (0..20).map(|s| blow(0, s)).sum());
    }

    #[test]
    fn righteousness_and_bonuses_change_the_defense_a_bolt_meets() {
        let bolt = Combatant {
            nature: AttackNature::magical(Realm::Chaos, &[]),
            mode: Mode::Ranged,
            ..combatant(5, 0)
        };
        let mut d = def(1, 10, 2);
        assert_eq!(d.defense_versus(&bolt, &rules()), Some(2));
        d.put_enchantment(SpellId::new(20 /* elemental_armor */));
        assert_eq!(d.defense_versus(&bolt, &rules()), Some(12));
        d.put_enchantment(SpellId::new(143 /* righteousness */));
        assert_eq!(d.defense_versus(&bolt, &rules()), None);
    }

    #[test]
    fn berserk_leaves_no_defense_whatever_the_bonuses() {
        let bolt = Combatant {
            nature: AttackNature::magical(Realm::Chaos, &[]),
            mode: Mode::Ranged,
            ..combatant(5, 0)
        };
        let mut d = def(1, 10, 4);
        d.put_enchantment(SpellId::new(20 /* elemental_armor */));
        d.put_enchantment(SpellId::new(178 /* berserk */));
        assert_eq!(d.defense_versus(&bolt, &rules()), Some(0));
    }

    #[test]
    fn fear_is_rolled_once_and_kept_for_the_second_blow() {
        let mut scary = combatant(3, 0);
        scary.fear = true;
        let state = def(8, 3, 0);
        for seed in 0..50 {
            let mut r = rng(seed);
            let mut cache = None;
            let first = feared_once(&rules(), &mut cache, &scary, &state, &mut r);
            let second = feared_once(&rules(), &mut cache, &scary, &state, &mut r);
            assert_eq!(first, second);
        }
    }
}
