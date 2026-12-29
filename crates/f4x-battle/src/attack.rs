//! Attack resolution (dice, blocks, figures, melee order) as pure functions, after the original's
//! `Battle_Unit_Process_Attack` and `Battle_Unit_Attack_Target`.

pub use f4x_def::rules::attack_nature::Mode;
use f4x_def::rules::attack_nature::{delivery, AttackNature};
use f4x_def::rules::damage_type::{DamageType, DamageTypes};
use f4x_def::rules::immunity::{effective_defense, effective_resistance, Immunities};
use f4x_def::rules::realm::Realm;
use f4x_def::rules::unit_effect::{UnitEffect, UnitEffects};
use f4x_def::rules::{Ability, BattleRules, CombatDie, SpellId};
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

    pub fn hit_percent(&self, more: i32) -> i32 {
        self.to_hit.saturating_add(more)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Combatant {
    pub strength: i32,
    pub to_hit: i32,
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
    pub(crate) fn takes_doom(&self, attacker: &Combatant) -> bool {
        self.immunities
            .convert(attacker.types())
            .contains(DamageType::Doom)
    }

    pub(crate) fn defense_versus(&self, attacker: &Combatant, rules: &BattleRules) -> Option<i32> {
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
        roll_successes(
            rules.combat_die,
            bonus_dice,
            rules
                .combat_die
                .lowest_block(self.block_percent_against(attacker, rules)),
            rng,
        ) + roll_successes(
            rules.combat_die,
            base_dice,
            rules.combat_die.lowest_block(0),
            rng,
        ) + if invulnerable {
            rules.invulnerability_block
        } else {
            0
        }
    }

    pub(crate) fn block_percent_against(&self, attacker: &Combatant, rules: &BattleRules) -> i32 {
        let eldritch = if attacker.eldritch {
            rules.to_hit.eldritch_block_penalty
        } else {
            0
        };
        self.to_block - eldritch - attacker.block_penalty
    }

    pub(crate) fn block_dice(&self, defense: i32, rules: &BattleRules) -> (i32, i32) {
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

    pub(crate) fn luck_against(&self, rules: &BattleRules) -> i32 {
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

/// How many of the dice show `lowest` or more.
pub fn roll_successes(die: CombatDie, dice: i32, lowest: i32, rng: &mut dyn Rng) -> i32 {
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

/// A save against an attacker's touch or gaze. One that fails kills a figure, or gives up the
/// hit points it fails by to one that `steals`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Touch {
    pub ability: Ability,
    pub realm: Realm,
    pub modifier: i32,
    pub steals: bool,
    /// Leaves nothing to raise.
    pub gone: bool,
}

impl Touch {
    fn new(ability: u16, realm: Realm, modifier: i32) -> Touch {
        Touch {
            ability: Ability::new(ability),
            realm,
            modifier,
            steals: false,
            gone: true,
        }
    }
}

/// The parts of its gaze that each figure of the target must resist once.
pub(crate) fn gazes(attacker: &Combatant, def: &DefenderState) -> Vec<Touch> {
    let sp = &attacker.special;
    let mut out = Vec::new();
    if attacker.mode != Mode::ThrownOrBreath || def.immunities.has(DamageType::Magic) {
        return out;
    }
    if sp.stoning_gaze && !def.immunities.has(DamageType::Stoning) {
        out.push(Touch::new(
            63, /* stoning_gaze */
            Realm::Nature,
            -sp.penalty,
        ));
    }
    if sp.death_gaze && !def.immunities.has(DamageType::Death) {
        out.push(Touch {
            gone: false,
            ..Touch::new(14 /* death_gaze */, Realm::Death, -sp.penalty)
        });
    }
    out
}

/// What each striking figure brings upon the target before its blow, in the order it is rolled.
/// Magic immunity stops them all.
pub(crate) fn touches(
    rules: &BattleRules,
    attacker: &Combatant,
    def: &DefenderState,
) -> Vec<Touch> {
    let sp = &attacker.special;
    let mut out = Vec::new();
    if def.immunities.has(DamageType::Magic) {
        return out;
    }
    if sp.dispel_evil && matches!(def.realm, Some(Realm::Chaos | Realm::Death)) {
        let modifier = if def.undead {
            rules.touches.dispel_evil_undead_modifier
        } else {
            rules.touches.dispel_evil_modifier
        };
        out.push(Touch::new(
            16, /* dispel_evil */
            Realm::Life,
            modifier - sp.dispel_more,
        ));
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
        out.push(Touch::new(120 /* exorcise */, Realm::Life, modifier));
    }
    if sp.stoning_touch && !def.immunities.has(DamageType::Stoning) {
        let modifier = -sp.penalty - sp.stoning_extra(rules);
        out.push(Touch::new(
            65, /* stoning_touch */
            Realm::Nature,
            modifier,
        ));
    }
    if sp.death_touch && !def.immunities.has(DamageType::Death) {
        let modifier = -sp.penalty - sp.death_extra(rules);
        out.push(Touch {
            gone: false,
            ..Touch::new(98 /* death_touch */, Realm::Death, modifier)
        });
    }
    if sp.life_steal && !def.immunities.has(DamageType::Death) {
        out.push(Touch {
            steals: true,
            gone: false,
            ..Touch::new(
                34, /* life_steal */
                Realm::Death,
                -sp.steal_penalty(rules),
            )
        });
    }
    if sp.destruction {
        out.push(Touch::new(
            99, /* destruction */
            Realm::Chaos,
            -sp.destroy_penalty,
        ));
    }
    out
}

pub(crate) fn immolation_fire(
    rules: &BattleRules,
    attacker: &Combatant,
    def: &DefenderState,
) -> Option<Combatant> {
    let burns = attacker.immolation
        && attacker.mode == Mode::Melee
        && !def.immunities.has(DamageType::Magic);
    burns.then(|| Combatant {
        strength: rules.immolation_strength,
        mode: Mode::Ranged,
        nature: AttackNature::magical(Realm::Chaos, &[DamageType::Fire]),
        ..Combatant::default()
    })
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
    if let Some(fire) = immolation_fire(rules, attacker, def).filter(|_| def.figures > 0) {
        total += spell_attack(rules, &fire, Volley::Area, def, rng);
    }
    let gazed = def.figures;
    for gaze in gazes(attacker, def) {
        for _ in 0..gazed {
            total += touched(rules, &gaze, def, rng);
        }
    }
    let strength = attacker.strength_against(&def.immunities);
    if strength <= 0 || def.figures == 0 {
        return total;
    }
    let defense = def.defense_versus(attacker, rules);
    let touches = touches(rules, attacker, def);
    for _ in 0..figures {
        if def.figures == 0 {
            break;
        }
        for touch in &touches {
            total += touched(rules, touch, def, rng);
        }
        if def.figures == 0 {
            break;
        }
        let mut least = 0;
        let mut dmg = if let Some(defense) = defense {
            if def.takes_doom(attacker) {
                strength
            } else {
                let hits = roll_successes(
                    rules.combat_die,
                    strength,
                    rules
                        .combat_die
                        .lowest_hit(attacker.hit_percent(def.luck_against(rules))),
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
                if def.figures > 0
                    && def.resistance_failure(rules, None, rules.changes.poison_modifier, rng) > 0
                {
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

fn touched(
    rules: &BattleRules,
    touch: &Touch,
    def: &mut DefenderState,
    rng: &mut dyn Rng,
) -> Damage {
    let failed = def.resistance_failure(rules, Some(touch.realm), touch.modifier, rng);
    if touch.steals {
        return Damage {
            healed: failed,
            ..unblockable(def, failed).all_drained()
        };
    }
    if failed <= 0 {
        return Damage::default();
    }
    let killed = kill_figure(def);
    if touch.gone {
        killed.all_gone()
    } else {
        killed
    }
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
            let hits = roll_successes(
                rules.combat_die,
                strength,
                rules
                    .combat_die
                    .lowest_hit(attacker.hit_percent(def.luck_against(rules))),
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
    if first_strike && att.state.figures > 0 && def.state.figures > 0 {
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
    } else if first_strike && att.hasted && before_counter > 0 && def.state.figures > 0 {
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
    let Some((realm, modifier)) = fear_modifier(rules, attacker, def) else {
        return 0;
    };
    (0..def.figures)
        .filter(|_| def.resistance_failure(rules, Some(realm), modifier, rng) > 0)
        .count() as u32
}

/// The save each figure must make to strike at a unit that frightens it.
pub(crate) fn fear_modifier(
    rules: &BattleRules,
    attacker: &Combatant,
    def: &DefenderState,
) -> Option<(Realm, i32)> {
    let afraid = attacker.fear && !def.immunities.has(DamageType::Death);
    afraid.then_some((Realm::Death, rules.fear_modifier))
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
