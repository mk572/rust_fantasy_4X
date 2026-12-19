//! Attack resolution: dice, blocks, figures, and the order of a melee exchange.
//!
//! These are pure functions over the numbers in [`Combatant`] and [`DefenderState`] and a
//! seeded random generator, so every rule can be tested without a game.
//!
//! The rules follow the original's `Battle_Unit_Process_Attack` and
//! `Battle_Unit_Attack_Target`:
//! - Each attacking figure rolls `strength` dice (`combat_die` of `battle.ron`): each plus to hit
//!   lowers the number needed by one, and the highest side always hits.
//! - The defender rolls `defense` dice against that figure's hits, each blocking on the same
//!   terms; only the hits left over damage the defender.
//! - Damage lands on the front figure first. A figure that dies passes the rest to the next
//!   one, which rolls its defense again against the overflow.
//! - In a melee exchange the attacker's thrown or breath attack comes first, then a first
//!   striker's blows, then the defender hits back with the figures it has left, and last the
//!   attacker's ordinary blows with the figures it has left.
//!
//! Tests: at the end of this file (the private steps), `tests/it/c7_dice.rs`, `c13_attack.rs`.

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
    /// The bonus to hit in sides of the die: the pluses, with `more` pluses of what the defender
    /// takes off, and the finer sides.
    pub fn hit_sides_total(&self, more: i32, rules: &BattleRules) -> i32 {
        (self.to_hit + more)
            .saturating_mul(rules.combat_die.plus_sides)
            .saturating_add(self.hit_sides)
    }
}

/// The numbers an attacker brings to one attack.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Combatant {
    /// Dice per attacking figure.
    pub strength: i32,
    /// Pluses to hit (each is ten percentage points); may be negative.
    pub to_hit: i32,
    /// Finer bonuses to hit, in sides of the die (a percent of Warlord); may be negative.
    pub hit_sides: i32,
    /// The chance in a hundred that a die that hit misses after all (an invisible defender).
    pub miss_percent: i32,
    /// Supernatural: the least damage of a blow with many hits.
    pub least_damage: Option<f4x_def::rules::LeastDamage>,
    /// How the attack is delivered and what it is made of: what immunities it meets.
    pub mode: Mode,
    pub nature: AttackNature,
    /// Of `strength`, the dice made of damage types (a Flame Blade's, a Flaming weapon's).
    pub parts: Vec<(i32, DamageTypes)>,
    /// Poison, touches, life steal and gazes (`special.rs`).
    pub special: SpecialAttacks,
    /// Eldritch Weapon: the defender blocks with one plus fewer.
    pub eldritch: bool,
    /// Faces by which the blocks against this attacker are harder still (Mystic Surge).
    pub block_penalty: i32,
    /// Immolation: every melee blow also burns the defender (strength 4, fire).
    pub immolation: bool,
    /// Cause fear (a Cloak of Fear too): figures of the defender that fail a death resistance
    /// check cannot strike back.
    pub fear: bool,
}

/// What a defending unit contributes to the rolls, and the damage it has taken.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DefenderState {
    /// Hit points of one figure, with the extra ones life steal has added in this battle.
    pub hits: i32,
    /// Of `hits`, what overhealing added during the battle (it goes when the battle ends).
    pub extra_hits: i32,
    pub defense: i32,
    /// What the defender is immune to, which changes the defence it rolls (`immunity.rs`).
    pub immunities: Immunities,
    /// Its resistance and the lasting spells that add to it, for the resistance checks of
    /// special attacks.
    pub resistance: i32,
    pub enchantments: Vec<SpellId>,
    pub effects: UnitEffects,
    /// The realm of the creature, for dispel evil (chaos and death creatures); the undead.
    pub realm: Option<Realm>,
    pub undead: bool,
    /// Figures it started with: healing can bring dead figures back up to this.
    pub figures_max: u32,
    /// Pluses to block (each is ten percentage points).
    pub to_block: i32,
    /// Finer bonuses to block, in sides of the die.
    pub block_sides: i32,
    /// Figures still alive.
    pub figures: u32,
    /// Damage already taken by the front figure.
    pub front_damage: i32,
    /// A Lucky hero: whoever attacks it has one plus less to hit.
    pub lucky: bool,
}

#[cfg(any(test, feature = "testutil"))]
impl DefenderState {
    /// For tests: put a lasting spell on the defender, with what the shipped rules say it does.
    pub fn put_enchantment(&mut self, spell: SpellId) {
        let rules = &f4x_def::testdir::shipped().rules;
        self.enchantments.push(spell);
        self.immunities.add_spell(spell, rules);
        self.effects.union(UnitEffects::of(rules.spells.get(spell)));
    }
}

impl DefenderState {
    /// Whether the blow is doom damage to this defender: from its source (a doom gaze, a Chaos
    /// weapon) or because the defender turns it into doom (Black Sleep). Every die hits and no
    /// defence is rolled.
    fn takes_doom(&self, attacker: &Combatant) -> bool {
        self.immunities
            .convert(attacker.types())
            .contains(DamageType::Doom)
    }

    /// The defence it rolls against one of `attacker`'s attacks: its own plus what its abilities
    /// and lasting spells add against the attack's types (a large shield against a ranged
    /// one, Elemental Armor against chaos and nature), then what its floors make of it. `None`
    /// if it is immune to the attack: nothing gets through.
    fn defense_versus(&self, attacker: &Combatant, rules: &BattleRules) -> Option<i32> {
        let types = self.immunities.convert(attacker.types());
        // Berserk: no defence at all, whatever else the unit has (immunities still count).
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

    /// The blows one roll of `defense` stops: Invulnerability stops more
    /// (`invulnerability_block`).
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

    /// The bonus to block against `attacker`, in sides of the die: the pluses with the eldritch
    /// and Mystic Surge penalties taken off, and the finer sides.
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

    /// Of `defense` dice, those that roll with the bonus to block and those past
    /// `block_bonus_dice` that roll at the base chance.
    fn block_dice(&self, defense: i32, rules: &BattleRules) -> (i32, i32) {
        match rules.changes.block_bonus_dice {
            Some(cap) => (defense.min(cap.max(0)), (defense - cap.max(0)).max(0)),
            None => (defense, 0),
        }
    }

    /// Hit points left over all figures.
    pub fn hit_points(&self) -> i32 {
        if self.figures == 0 {
            return 0;
        }
        self.figures as i32 * self.hits - self.front_damage
    }

    /// How far a resistance check against `realm` fails, with `modifier` added to the
    /// resistance: 0 means the unit resisted.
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

    /// What a Lucky defender takes off whoever attacks it.
    fn luck_against(&self, rules: &BattleRules) -> i32 {
        if self.lucky {
            rules.lucky.attacker_to_hit
        } else {
            0
        }
    }

    /// Heal `amount` hit points: the damaged figure first, then bring dead figures back.
    /// Nothing happens to a unit with no figures left.
    pub fn heal(&mut self, amount: i32) {
        self.heal_by(amount, false);
    }

    /// Heal as life steal does: what is left once every figure is back and whole is spread
    /// over the figures as extra hit points, one more for each figure's worth.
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
    /// What the attack is made of, with how it is delivered.
    pub fn types(&self) -> DamageTypes {
        self.nature.types.with(delivery(self.mode))
    }

    /// The dice that count against a defender with these immunities: the dice of a part whose
    /// types the defender is immune to do nothing to it.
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

/// Damage that no defence blocks, `points` of it, landing on the front figure and passing on
/// to the next as figures die.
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

/// A whole figure's worth of damage no defence blocks (a failed gaze or touch).
pub fn kill_figure(def: &mut DefenderState) -> Damage {
    unblockable(def, def.hits)
}

/// Dice that succeed (`CombatDie`).
pub fn roll_successes(die: CombatDie, dice: i32, pluses: i32, rng: &mut dyn Rng) -> i32 {
    roll_successes_by(die, dice, pluses.saturating_mul(die.plus_sides), rng)
}

/// Dice that succeed, with a bonus counted in sides of the die.
pub fn roll_successes_by(die: CombatDie, dice: i32, sides: i32, rng: &mut dyn Rng) -> i32 {
    let lowest = die.lowest_success_by(sides);
    (0..dice.max(0))
        .filter(|_| rng.random_range(1..=die.sides.max(1)) >= lowest)
        .count() as i32
}

/// What one attack did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Damage {
    /// Hit points of damage dealt, after blocks.
    pub points: i32,
    /// Figures killed.
    pub kills: u32,
    /// Hit points the attacker heals from what it stole (life steal).
    pub healed: i32,
    /// Of `points`, the damage of a life steal or a create-undead blow: a unit that dies of
    /// it can be raised as undead (`Fate`).
    pub drained: i32,
    /// Of `points`, the damage of a destruction or of a spell that severs or burns: a unit
    /// that dies of it is gone for good.
    pub gone: i32,
    /// Mana the target is to lose (Power Drain).
    pub mana_lost: i32,
}

impl Damage {
    /// All of this damage counted as `gone`.
    pub fn all_gone(self) -> Damage {
        Damage {
            gone: self.points,
            drained: 0,
            ..self
        }
    }

    /// All of this damage counted as `drained`.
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

/// The expected result of one attack.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AttackPreview {
    /// The hit points the dice that hit would take (an invisible target's misses counted).
    pub hits: f32,
    /// The hit points the target's defence is expected to block.
    pub blocked: f32,
    /// The hit points the attack is expected to deal: each figure's blows less its blocks, never
    /// below nothing (a blow that is all blocked deals none, but never takes one back), and what the
    /// touches, gazes and poison take; no more than the target has.
    pub damage: f32,
    /// The figures the attack is expected to kill, by its damage and by its touches and gazes;
    /// no more than the target has.
    pub kills: f32,
    /// The target has a rule against what the attack is made of (an immunity, a floor to its
    /// defence such as weapon immunity, an illusion it sees through): what a planner counts as a
    /// wasted attack, whatever the dice might still do.
    pub wasted: bool,
}

impl AttackPreview {
    /// The same attack made `times` over (Haste), against a target of `figures` figures and
    /// `hit_points`: the second volley is taken as the first's, and the totals are held to what the
    /// target has.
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

    /// This attack and then `other`, held to what the target has.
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

/// The chances of 0, 1, ... `dice` successes of dice that each succeed with `p`.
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

/// The chances of each total of two independent counts.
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

/// What the steps of an attack have taken so far, in expectation.
struct Tally {
    standing: f32,
    points: f32,
    kills: f32,
    hits_of: f32,
}

impl Tally {
    /// `times` checks that each kill a whole figure with the chance `p`, one after the other.
    fn kill(&mut self, times: f32, p: f32) {
        let removed = (times * p).min(self.standing);
        self.standing -= removed;
        self.kills += removed;
        self.points += removed * self.hits_of;
    }
}

/// What one figure's swing does, by the steps `process_attack` takes with their odds in place of
/// their dice: the chances of each number of hit points left after the blocks, the hits it makes and
/// the blocks it meets on average.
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
    // A die that hit and was not unseen: the hits are rolled, then each is lost with the miss chance.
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

/// What `process_attack` is expected to do, worked out from the same steps it takes
/// (`strength_against`, `defense_versus`, the bonus to hit and to block, the misses of an unseen
/// target, `block_dice`, the blocks Invulnerability adds, the resistance checks of the touches, gazes
/// and poison by `BattleRules::resistance_failure_chance`) with their odds in place of their dice,
/// and nothing applied. A figure the touches and gazes kill is counted whole and taken off the
/// figures the blows meet; the damage a dying figure passes on meets its own defence roll in the
/// attack, and here goes on with the damage that is left (the preview is the roll's mean within a
/// fifth). Power Drain takes mana, not hit points, and is not counted.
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
    // The figures still standing and the hit points still there, as the steps below take them.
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
            // Every figure is hit on its own; none loses more than one.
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
            t.kill(n, fails(Some(Realm::Life), modifier));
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
            let stolen =
                n * f4x_def::rules::resistance::mean_failure(rules, resistance, -sp.penalty);
            let taken = stolen.min(t.standing * hits_of);
            t.points += taken;
            t.kills += taken / hits_of;
            t.standing -= taken / hits_of;
        }
        if sp.destruction {
            t.kill(n, fails(Some(Realm::Chaos), 0));
        }
    }
    // The blows: the swings of every figure, on the figures the touches left.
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
    // Poison: every figure's poison points, each a resistance check, a point no defence blocks.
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

/// Resolve one attack by `figures` attacking figures against `def`, which is updated.
///
/// Order, as in the original: a gaze, once, against each of the target's figures; then for
/// each attacking figure the touches (dispel evil, stoning, death, life steal, destruction),
/// the blows themselves, and the poison.
pub fn process_attack(
    rules: &BattleRules,
    attacker: &Combatant,
    figures: u32,
    def: &mut DefenderState,
    rng: &mut dyn Rng,
) -> Damage {
    let mut total = Damage::default();
    let sp = &attacker.special;
    // Magic immunity switches off every melee touch and gaze, as in the original (task 711): the
    // exceptions are the thrown attack, the poison touch and doom damage, which never asked.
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
                let stolen = def.resistance_failure(rules, Some(Realm::Death), -sp.penalty, rng);
                total += unblockable(def, stolen).all_drained();
                total.healed += stolen;
            }
            if sp.destruction && def.resistance_failure(rules, Some(Realm::Chaos), 0, rng) > 0 {
                total += kill_figure(def).all_gone();
            }
        }
        if def.figures == 0 {
            break;
        }
        // An attack the defender is immune to does nothing, whatever else is true of it.
        // What the blow does at least, whatever is blocked.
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
        // Damage of this blow dealt so far.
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
                // The overflow meets the next figure's defense.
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
    // Power Drain, once for the attack that hurt: the target resists, or loses 2 to 20 mana.
    if sp.power_drain
        && touchable
        && total.points > 0
        && def.resistance_failure(rules, Some(Realm::Death), 0, rng) > 0
    {
        total.mana_lost = rng.random_range(rules.power_drain_min..=rules.power_drain_max);
    }
    // Bloodsucker, once for the attack that hurt.
    if let Some(wound) = sp.wound {
        if total.points > 0 {
            if def.figures > 0 {
                total += unblockable(def, wound.damage);
            }
            total.healed += wound.heals;
        }
    }
    // What a creator of undead deals, apart from what the touches destroy, can raise the dead.
    if sp.create_undead && !def.immunities.has(DamageType::Magic) {
        total.drained = total.points - total.gone;
    }
    total
}

/// Of `hits`, those that do not miss by `miss_percent`. No die is drawn when nothing can miss.
fn landed(hits: i32, miss_percent: i32, rng: &mut dyn Rng) -> i32 {
    if miss_percent <= 0 {
        return hits;
    }
    (0..hits)
        .filter(|_| rng.random_range(0..100) >= miss_percent)
        .count() as i32
}

/// How a damage spell lands on its target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Volley {
    /// One attack of `strength` dice, as from a single figure.
    Bolt,
    /// Every figure of the target is hit on its own (Fireball); none loses more than one figure
    /// and the damage short of a kill pools over the unit.
    Area,
    /// A chain of attacks, each with one die less than the last (Warp Lightning); the damage
    /// from all of them pools over the unit.
    Chain,
}

/// A damage spell against `def`: unlike a blow it ignores the target's resistance and
/// brings no special attacks. `attacker.strength` is the spell's strength.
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
        // A sleeper takes the full strength of every blow.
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

/// One side of a melee exchange.
#[derive(Debug, Clone)]
pub struct Fighter {
    /// Melee dice per figure.
    pub melee: Combatant,
    /// Thrown or breath attack used before melee, if any (or a gaze).
    pub thrown: Option<Combatant>,
    /// The second thrown or breath attack, made after the first (`Stat::ThrownSecond`).
    pub thrown_second: Option<Combatant>,
    pub first_strike: bool,
    pub negate_first_strike: bool,
    /// The most damage of the first strike that is felt before the counter-attack (0: all).
    pub first_strike_most: i32,
    /// Haste: the attacker's thrown and breath attacks and its melee blows are made twice in
    /// the one exchange, and a hasted defender strikes back twice. Gazes and fear are made once.
    pub hasted: bool,
    pub state: DefenderState,
}

/// The damage each side took.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Exchange {
    pub dealt: Damage,
    pub taken: Damage,
}

/// A melee attack and the defender's reply. Both fighters' states are updated. Life stolen heals
/// the thief at once. The order of the blows (thrown or breath, first strike, the defender's
/// counter-attack, the attacker's swing) and Haste's extra swing in the same exchange: see ReMoM
/// `Combat.c`, `Battle_Unit_Attack`.
pub fn melee_exchange(
    rules: &BattleRules,
    att: &mut Fighter,
    def: &mut Fighter,
    rng: &mut dyn Rng,
) -> Exchange {
    let mut out = Exchange::default();
    // Thrown weapons and breath go first, with every figure the attacker has. Haste does them
    // twice (and the touches that go with them); a gaze is only ever made once.
    for thrown in [&att.thrown, &att.thrown_second].into_iter().flatten() {
        let times = if att.hasted && !thrown.special.has_gaze() {
            2
        } else {
            1
        };
        for _ in 0..times {
            if def.state.figures == 0 {
                break;
            }
            let d = process_attack(rules, thrown, att.state.figures, &mut def.state, rng);
            att.state.heal_overflow(d.healed);
            out.dealt += d;
        }
    }
    // A defender with a gaze gazes back before the blows, with the figures it has left.
    if let Some(gaze) = def.thrown.as_ref().filter(|t| t.special.has_gaze()) {
        if def.state.figures > 0 && att.state.figures > 0 {
            let d = process_attack(rules, gaze, def.state.figures, &mut att.state, rng);
            def.state.heal_overflow(d.healed);
            out.taken += d;
        }
    }
    // Fear is rolled once for each side, and holds for both blows of a hasted unit.
    let mut att_feared = None;
    let mut def_feared = None;
    let first_strike = att.first_strike && !def.negate_first_strike;
    // Figures the defender still strikes back with, when the first blow's damage comes in part
    // only after the counter-attack.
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
    // The defender strikes back with the figures it has left, less those the attacker frightens;
    // a hasted defender strikes back twice. What the attacker has left before this is what a
    // hasted attacker with first strike swings with the second time: that blow is made while the
    // counter-attack is, so it does not lose figures to it.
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
    // An attacker without first strike now swings with the figures that survived; a hasted one
    // swings once more with the same figures. With first strike the first blow was struck
    // already and the hasted second one goes with the counter-attack.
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

/// [`feared_figures`], rolled the first time it is asked for and kept after.
fn feared_once(
    rules: &BattleRules,
    cache: &mut Option<u32>,
    attacker: &Combatant,
    def: &DefenderState,
    rng: &mut dyn Rng,
) -> u32 {
    *cache.get_or_insert_with(|| feared_figures(rules, attacker, def, rng))
}

/// How many of `def`'s figures `attacker` frightens: each rolls a death resistance check, and
/// the ones that fail cannot fight this round (attack or counter-attack, whoever began). Nothing for an attacker that causes no fear or a
/// defender immune to death.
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

/// A ranged attack: the target fires nothing back.
pub fn ranged_attack(
    rules: &BattleRules,
    attacker: &Combatant,
    figures: u32,
    def: &mut DefenderState,
    rng: &mut dyn Rng,
) -> Damage {
    process_attack(rules, attacker, figures, def, rng)
}

/// The private steps of an attack no public call shows alone (`docs/f4x-battle-test-design.md`, "The
/// suite"): the defence an attack meets, and fear rolled once for both blows. The rest:
/// `tests/it/c7_dice.rs` and `c13_attack.rs`.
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
        // Righteousness: a chaos bolt does nothing.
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
