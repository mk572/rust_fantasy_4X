//! One unit in a battle: numbers, status, abilities.

use f4x_def::half_int::HalfInt;
use f4x_def::id::Serial;
use f4x_def::rules::attack_nature::AttackNature;
use f4x_def::rules::damage_type::{DamageType, DamageTypes, RangedKind};
use f4x_def::rules::immunity::Immunities;
use f4x_def::rules::realm::Realm;
use f4x_def::rules::stats::Stat;
use f4x_def::rules::unit_effect::{UnitEffect, UnitEffects};
use f4x_def::rules::unit_flag::UnitFlag;
use f4x_def::rules::weapon::{thrown_slot, GAZE_SLOT};
use f4x_def::rules::{Ability, Rules, SpellId, UnitId};

use crate::attack::{self, Combatant, DefenderState, Mode};
use crate::map::{Mover, Pos};
use crate::side::Side;
use crate::special::SpecialAttacks;

pub mod field_bonus;
pub mod from_def;
pub mod lasting;
pub mod sheet;
pub mod stats;

pub use field_bonus::{FieldBonus, UnitNow};
pub use lasting::{Kept, Lasting, LastingCurse};
pub use sheet::{Headquarters, HeroSheet, Sheet, WizardSheet};
use stats::Memo;
pub use stats::{Ground, Stats};
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Status {
    Active,
    Dead,
    Fled,
    Recalled,
    Merged,
    Retreated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fate {
    Slain,
    Drained,
    Gone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confusion {
    Idle,
    Wandered,
    Seized,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WarpKind {
    Attack,
    Defense,
    Resistance,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BattleUnit {
    pub id: usize,
    pub side: Side,
    pub source: Option<usize>,
    #[serde(default)]
    pub heroism: Vec<f4x_def::rules::stats::Modifier>,
    /// What the battlefield enchantments take from the unit while they are up.
    #[serde(default)]
    pub lost_to_fields: f4x_def::rules::unit_flag::UnitFlags,
    /// What its wizard's tactics give it where it stands.
    #[serde(default)]
    pub given_by_ground: f4x_def::rules::unit_flag::UnitFlags,
    /// The ground of the battle, for the abilities that work on one kind of it (`AbilityDef::on_ground`); none before
    /// it is in one.
    #[serde(default)]
    ground: Option<Ground>,
    /// Turns of its side that frost still holds it.
    #[serde(default)]
    pub frozen: u32,
    /// A spell lets it teleport until its turn ends.
    #[serde(default)]
    pub teleports_now: bool,
    /// Casting skill and the mana it gets back each turn, from an aether surge.
    #[serde(default)]
    pub surge_mana: i32,
    #[serde(default)]
    pub surge_regain: i32,
    #[serde(default)]
    pub resurrected: Option<Resurrection>,
    #[serde(default)]
    pub surged: bool,
    #[serde(default)]
    pub mutation: Option<f4x_def::rules::mutation::Mutation>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keeps: Vec<Kept>,
    /// A spell of this battle made it Undead for good.
    pub made_undead: bool,
    /// A pact turned it to the other side.
    #[serde(default)]
    pub pacted: bool,
    /// Taken out of the battle, to come back whole.
    #[serde(default)]
    pub mends: bool,
    /// The spell that took the unit's fine weapons.
    pub rusted: Option<SpellId>,
    #[serde(default)]
    pub dispelled: Vec<(f4x_def::rules::SpellId, f4x_def::id::PlayerId)>,
    pub unit_id: Option<UnitId>,
    pub cell: Pos,
    sheet: Sheet,
    wizards: [WizardSheet; 2],
    lasting: Vec<Lasting>,
    extra_hits: i32,
    pub figures_start: u32,
    lost: i32,
    moves_spent: HalfInt,
    mana_used: i32,
    ammo_used: i32,
    #[serde(default)]
    march: i32,
    #[serde(default)]
    pub summon_spent: i32,
    pub hero_caster: bool,
    #[serde(default)]
    pub hero_name: String,
    pub casting: UnitCasting,
    pub sails: bool,
    pub swims: bool,
    pub weapon_quality: u8,
    /// Of a unit whose kind has no race: the one that trained it.
    #[serde(default)]
    pub trained_race: Option<f4x_def::rules::RaceId>,
    #[serde(default)]
    pub in_stasis: bool,
    #[serde(default)]
    pub stasis_for_good: bool,
    #[serde(default)]
    pub warp: Option<WarpKind>,
    pub realm: Option<Realm>,
    pub undead: bool,
    pub status: Status,
    pub damage_kinds: [i32; 3],
    pub attacked: bool,
    pub revealed: bool,
    #[serde(default)]
    pub merged_this_turn: bool,
    #[serde(default)]
    pub surfaced: bool,
    #[serde(default)]
    pub slipped: bool,
    #[serde(default)]
    pub recalled_to: Option<f4x_def::map::Position>,
    pub was_invisible: bool,
    pub seized: bool,
    pub turned_from: Option<Side>,
    #[serde(default)]
    pub warped: Vec<WarpKind>,
    #[serde(default)]
    pub animated_enemy: bool,
    #[serde(default)]
    pub unhealable: bool,
    pub bound_from: Option<Side>,
    /// Taken where a taken unit dies in the end: its wounds do not heal.
    #[serde(default)]
    pub loses_for_good: bool,
    #[serde(default)]
    pub web_hits: i32,
    #[serde(default)]
    pub trapped: u32,
    /// It cannot leave the woods it is in.
    #[serde(default)]
    pub lost_in_woods: bool,
    /// Under the earth of a fissure for the rest of the battle.
    #[serde(default)]
    pub buried: bool,
    #[serde(skip)]
    memo: Memo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Resurrection {
    Raised,
    Animated,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct UnitCasting {
    pub innate: Vec<SpellId>,
    pub item_charges: Vec<ItemCharge>,
    pub abilities: Vec<AbilityCast>,
    pub spell_save: i32,
    pub demons: u32,
}

impl UnitCasting {
    pub fn of_abilities(abilities: &[Ability], rules: &f4x_def::rules::Rules) -> Self {
        let defs = || abilities.iter().map(|&a| rules.abilities.get(a));
        Self {
            demons: defs().map(|d| d.summons_per_battle).max().unwrap_or(0),
            abilities: defs()
                .filter_map(|d| d.casts)
                .map(AbilityCast::once)
                .collect(),
            ..Self::default()
        }
    }

    /// Lends a spell to a unit that has no charge of any.
    pub(crate) fn lend(&mut self, cast: f4x_def::rules::UnitCast) {
        if self.abilities.is_empty() && self.item_charges.is_empty() {
            *self = std::mem::take(self).with_cast(Some(cast));
        }
    }

    pub fn with_cast(mut self, cast: Option<f4x_def::rules::UnitCast>) -> Self {
        if let Some(cast) = cast {
            self.abilities.retain(|a| a.spell != cast.spell);
            self.abilities.push(AbilityCast {
                spell: cast.spell,
                max: cast.charges,
                left: cast.charges,
                recharge: cast.recharge,
                counter: cast.recharge,
            });
        }
        self
    }

    /// Gives back a charge of the first spent spell that recharges in more than `turns`.
    pub fn refill_slower_than(&mut self, turns: u32) {
        if let Some(a) = self
            .abilities
            .iter_mut()
            .find(|a| a.recharge > turns && a.left < a.max)
        {
            a.counter = a.recharge;
            a.left += 1;
        }
    }

    pub fn recharge(&mut self) -> bool {
        let mut back = false;
        for a in &mut self.abilities {
            if a.recharge == 0 {
                continue;
            }
            if a.left >= a.max {
                a.counter = a.recharge;
            } else if a.counter > 0 {
                a.counter -= 1;
            } else {
                a.counter = a.recharge;
                a.left += 1;
                back = true;
            }
        }
        back
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct AbilityCast {
    pub spell: SpellId,
    pub max: u32,
    pub left: u32,
    pub recharge: u32,
    pub counter: u32,
}

impl AbilityCast {
    pub fn once(spell: SpellId) -> Self {
        Self {
            spell,
            max: 1,
            left: 1,
            recharge: 0,
            counter: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ItemCharge {
    #[serde(skip, default = "dangling")]
    pub item: hecs::Entity,
    pub serial: Serial,
    pub spell: SpellId,
    pub charges: u32,
}

fn dangling() -> hecs::Entity {
    hecs::Entity::DANGLING
}

impl BattleUnit {
    pub fn surge_casting(&mut self, bonus: i32, regain: i32) {
        if self.surge_mana == 0 {
            self.memo.clear();
        }
        self.surge_mana = bonus;
        self.surge_regain = regain;
    }

    pub fn regain_surge(&mut self) {
        if self.surge_regain > 0 {
            self.regain_mana(self.surge_regain);
        }
    }

    pub fn freeze(&mut self, turns: u32) {
        self.frozen = self.frozen.max(turns);
        self.end_moves();
        self.attacked = true;
    }

    /// The weapons lose what made them finer than plain ones.
    pub fn lose_fine_weapons(&mut self) {
        self.weapon_quality = 0;
    }

    /// Gives the unit an ability for the battle, with what it changes of its values.
    pub fn confer(&mut self, rules: &Rules, ability: Ability) {
        if rules.abilities.try_get(ability).is_some() && !self.has(ability) {
            let bearer = &self.sheet.abilities;
            let changes = f4x_def::rules::weapon::ability_modifiers(ability, bearer, rules);
            let sheet = self.sheet_mut();
            sheet.abilities.push(ability);
            sheet.modifiers.extend(changes);
        }
    }

    pub fn strip(&mut self, ability: Ability) {
        self.sheet_mut().abilities.retain(|a| *a != ability);
    }
}

#[cfg(any(test, feature = "testutil"))]
impl BattleUnit {
    pub fn put_enchantment(&mut self, spell: SpellId) {
        let rules = &f4x_def::testdir::shipped().rules;
        self.sheet_mut().enchantments.push(spell);
        let effects = f4x_def::rules::unit_effect::UnitEffects::of(rules.spells.get(spell));
        if effects.contains(f4x_def::rules::unit_effect::UnitEffect::Web) {
            self.web_closes(rules.battle.web_hits);
        }
    }
}

#[cfg(any(test, feature = "testutil"))]
impl BattleUnit {
    pub fn force(&mut self, stat: Stat, value: i32) {
        self.sheet_mut()
            .modifiers
            .push(f4x_def::rules::stats::Modifier::new(
                stat,
                f4x_def::rules::stats::ModOp::Set,
                value,
                f4x_def::rules::stats::Source::Other,
            ));
    }

    pub fn force_moves(&mut self, moves: HalfInt) {
        self.sheet_mut()
            .modifiers
            .push(f4x_def::rules::stats::Modifier::amount(
                Stat::Moves,
                f4x_def::rules::stats::ModOp::Set,
                moves,
                f4x_def::rules::stats::Source::Other,
            ));
    }

    pub fn grant(&mut self, ability: Ability) {
        self.sheet_mut().abilities.push(ability);
    }

    pub fn max_hit_points_without_lasting(&self) -> i32 {
        let mut bare = self.clone();
        bare.lasting_mut().clear();
        bare.max_hit_points()
    }

    pub fn set_front_damage(&mut self, damage: i32) {
        let lost = self.figures_start as i32 * self.per_figure()
            - (self.figures as i32 * self.per_figure() - damage);
        self.set_lost(lost);
    }
}

impl BattleUnit {
    pub fn put_ranged_kind(&mut self, kind: RangedKind) {
        self.sheet_mut().ranged_kind = kind;
    }

    pub fn put_flag(&mut self, flag: UnitFlag) {
        self.sheet_mut().flags.insert(flag);
    }

    fn is_rooted(&self, rules: &Rules) -> bool {
        let rooted = |&a: &Ability| rules.abilities.try_get(a).is_some_and(|d| d.rooted);
        self.abilities.iter().any(rooted) && !self.flag(UnitFlag::Flies)
    }

    pub fn is_held(&self, rules: &Rules) -> bool {
        use f4x_def::rules::unit_effect::UnitEffect;
        let effects = self.effects(rules);
        let webbed = effects.contains(UnitEffect::Web);
        self.trapped > 0
            || self.lost_in_woods
            || self.buried
            || self.is_rooted(rules)
            || (effects.contains(UnitEffect::Holds) && (!webbed || self.held_by_web(rules)))
    }

    pub(crate) fn stand_on(&mut self, ground: Ground) {
        self.ground = Some(ground);
        self.memo.clear();
    }

    pub fn from_sheet(side: Side, sheet: Sheet, figures: u32) -> Self {
        Self {
            id: 0,
            side,
            source: None,
            heroism: Vec::new(),
            lost_to_fields: Default::default(),
            given_by_ground: Default::default(),
            ground: None,
            frozen: 0,
            teleports_now: false,
            surge_mana: 0,
            surge_regain: 0,
            resurrected: None,
            surged: false,
            mutation: None,
            keeps: Vec::new(),
            made_undead: false,
            pacted: false,
            mends: false,
            rusted: None,
            dispelled: Vec::new(),
            unit_id: None,
            cell: (0, 0),
            sheet,
            wizards: Default::default(),
            lasting: Vec::new(),
            extra_hits: 0,
            figures_start: figures,
            lost: 0,
            moves_spent: HalfInt::ZERO,
            mana_used: 0,
            ammo_used: 0,
            march: 0,
            summon_spent: 0,
            hero_caster: false,
            hero_name: String::new(),
            casting: UnitCasting::default(),
            sails: false,
            swims: false,
            weapon_quality: 0,
            trained_race: None,
            in_stasis: false,
            stasis_for_good: false,
            warp: None,
            realm: None,
            undead: false,
            status: Status::Active,
            damage_kinds: [0; 3],
            attacked: false,
            revealed: false,
            merged_this_turn: false,
            surfaced: false,
            slipped: false,
            recalled_to: None,
            was_invisible: false,
            seized: false,
            turned_from: None,
            warped: Vec::new(),
            animated_enemy: false,
            unhealable: false,
            bound_from: None,
            loses_for_good: false,
            web_hits: 0,
            trapped: 0,
            lost_in_woods: false,
            buried: false,
            memo: Memo::default(),
        }
    }

    pub fn simple(side: Side, figures: u32, hits: i32, melee: i32, defense: i32) -> Self {
        let base = [
            (Stat::Melee, melee),
            (Stat::MaxHp, hits),
            (Stat::Defense, defense),
            (Stat::Resistance, 4),
        ]
        .into_iter()
        .map(|(s, v)| (s, HalfInt::from_int(v)))
        .chain([(Stat::Moves, HalfInt::from_int(2))])
        .collect();
        Self::from_sheet(side, Sheet::plain(side, base), figures)
    }

    pub fn sheet(&self) -> &Sheet {
        &self.sheet
    }

    pub fn sheet_mut(&mut self) -> &mut Sheet {
        self.memo.clear();
        &mut self.sheet
    }

    pub fn set_sheet(&mut self, sheet: Sheet) {
        self.memo.clear();
        self.sheet = sheet;
    }

    pub fn lasting(&self) -> &[Lasting] {
        &self.lasting
    }

    pub fn lasting_mut(&mut self) -> &mut Vec<Lasting> {
        self.memo.clear();
        &mut self.lasting
    }

    pub fn wizards(&self) -> &[WizardSheet; 2] {
        &self.wizards
    }

    pub fn set_wizards(&mut self, wizards: [WizardSheet; 2]) {
        self.memo.clear();
        self.wizards = wizards;
    }

    pub fn extra_hits(&self) -> i32 {
        self.extra_hits
    }

    pub fn lost(&self) -> i32 {
        self.lost
    }

    pub fn set_lost(&mut self, lost: i32) {
        self.memo.clear();
        self.lost = lost;
    }

    pub fn kill(&mut self) {
        let ceiling = self.figures_start as i32 * self.per_figure();
        self.set_lost(ceiling);
    }

    pub fn set_figures(&mut self, figures: u32) {
        let lost = (self.figures_start as i32 - figures as i32) * self.per_figure();
        self.set_lost(lost);
    }

    pub fn set_hit_points(&mut self, hit_points: i32) {
        let lost = self.figures_start as i32 * self.per_figure() - hit_points;
        self.set_lost(lost);
    }

    pub fn end_moves(&mut self) {
        let moves = self.moves;
        self.set_moves_spent(moves);
    }

    pub fn refill_moves(&mut self) {
        self.set_moves_spent(HalfInt::ZERO);
    }

    pub fn spend_moves(&mut self, cost: HalfInt) {
        let spent = self.moves_spent + cost.min(self.moves_left);
        self.set_moves_spent(spent);
    }

    pub fn set_moves_left(&mut self, left: HalfInt) {
        let spent = self.moves - left;
        self.set_moves_spent(spent);
    }

    fn set_moves_spent(&mut self, spent: HalfInt) {
        self.memo.clear();
        self.moves_spent = spent;
    }

    pub fn spend_mana(&mut self, mana: i32) {
        self.memo.clear();
        self.mana_used += mana;
    }

    pub fn set_march(&mut self, halves: i32) {
        self.memo.clear();
        self.march = halves;
    }

    pub fn set_mana(&mut self, mana: i32) {
        let used = self.mana + self.mana_used - mana;
        self.memo.clear();
        self.mana_used = used;
    }

    pub fn set_ammo(&mut self, ammo: i32) {
        let used = self.ammo + self.ammo_used - ammo;
        self.memo.clear();
        self.ammo_used = used;
    }

    pub fn record(&mut self, d: attack::Damage) {
        if self.loses_for_good {
            self.damage_kinds[2] += d.points;
            return;
        }
        self.damage_kinds[0] += d.points - d.drained - d.gone;
        self.damage_kinds[1] += d.drained;
        self.damage_kinds[2] += d.gone;
    }

    /// The unit is dead, and nothing brings it back. Says whether it was alive.
    pub fn lose_for_good(&mut self) -> bool {
        let lived = self.status != Status::Dead;
        self.kill();
        self.status = Status::Dead;
        self.damage_kinds = [0, 0, self.damage_kinds.iter().sum::<i32>().max(1)];
        lived
    }

    pub fn heal_kinds(&mut self, amount: i32) {
        self.damage_kinds[0] -= amount;
        if self.damage_kinds[0] < 0 {
            self.damage_kinds[1] = (self.damage_kinds[1] + self.damage_kinds[0]).max(0);
            self.damage_kinds[0] = 0;
        }
    }

    pub fn healable(&self) -> i32 {
        if self.unhealable {
            return 0;
        }
        (self.lost - self.damage_kinds[2]).max(0)
    }

    pub fn heal_points(&mut self, amount: i32, overheal: bool) -> i32 {
        if self.unhealable {
            return 0;
        }
        let amount = if overheal {
            amount
        } else {
            amount.min(self.healable())
        };
        if amount <= 0 {
            return 0;
        }
        let before = self.hit_points();
        let mut state = self.body_state(FieldBonus::default());
        if overheal {
            state.heal_overflow(amount);
        } else {
            state.heal(amount);
        }
        self.set_from(&state);
        self.heal_kinds(amount);
        self.hit_points() - before
    }

    pub fn fate(&self) -> Fate {
        let [normal, drained, gone] = self.damage_kinds;
        if gone > 0 && gone >= drained && gone >= normal {
            Fate::Gone
        } else if drained > gone && drained >= normal {
            Fate::Drained
        } else {
            Fate::Slain
        }
    }

    pub fn at(mut self, cell: Pos) -> Self {
        self.cell = cell;
        self
    }

    pub fn mover(&self) -> Mover {
        Mover {
            flying: self.flag(UnitFlag::Flies),
            sails: self.sails,
            swims: self.swims
                || self.flag(UnitFlag::WaterWalking)
                || self.flag(UnitFlag::NonCorporeal),
            through_walls: self.flag(UnitFlag::Flies)
                || self.moves_instantly()
                || self.flag(UnitFlag::NonCorporeal),
            ignores_mud: self.flag(UnitFlag::NonCorporeal),
            passes_rock: self.flag(UnitFlag::NonCorporeal),
            forester: self.flag(UnitFlag::Forester) || self.flag(UnitFlag::Pathfinding),
            mountaineer: self.flag(UnitFlag::Mountaineer) || self.flag(UnitFlag::Pathfinding),
        }
    }

    pub fn moves_instantly(&self) -> bool {
        self.teleports_now || self.flag(UnitFlag::Teleports)
    }

    pub fn on_the_ground(&self) -> bool {
        !self.flag(UnitFlag::Flies) && !self.flag(UnitFlag::NonCorporeal)
    }

    pub fn can_fall_in_fissure(&self) -> bool {
        self.on_the_ground() && !self.flag(UnitFlag::Merges)
    }

    pub fn crushes_walls(&self) -> bool {
        self.flag(UnitFlag::CrushesWalls)
    }

    pub fn can_merge(&self) -> bool {
        self.is_active()
            && self.flag(UnitFlag::Merges)
            && self.moves_left > HalfInt::ZERO
            && !self.surfaced
    }

    /// ReMoM `Combat.c`, `Battle_Unit_Attack`; wiki article "Melee Attack".
    pub fn can_attack(&self) -> bool {
        self.is_active() && !self.attacked && self.moves_left > 0
    }

    /// ReMoM `Combat.c`, `Battle_Unit_Attack`; wiki article "Ranged Attack".
    pub fn spend_ranged_moves(&mut self, shot_moves: HalfInt) {
        self.spend_moves(shot_moves);
    }

    pub fn spend_melee_moves(&mut self) {
        self.spend_moves(self.moves.half());
    }

    pub fn is_hasted(&self) -> bool {
        self.flag(UnitFlag::Hasted)
    }

    pub fn is_active(&self) -> bool {
        self.status == Status::Active
    }

    pub fn hit_points(&self) -> i32 {
        self.body_state(FieldBonus::default()).hit_points()
    }

    pub fn per_figure(&self) -> i32 {
        self.hits + self.extra_hits
    }

    pub fn health(&self) -> f32 {
        self.hit_points().max(0) as f32 / self.max_hit_points().max(1) as f32
    }

    pub fn max_hit_points(&self) -> i32 {
        self.figures_start as i32 * self.hits
    }

    pub fn defender_state(&self, rules: &Rules, bonus: FieldBonus) -> DefenderState {
        let body = self.body_state(bonus);
        DefenderState {
            immunities: Immunities::of(&self.abilities, &self.enchantments, rules),
            effects: self.effects(rules),
            to_block: body.to_block + self.holy_armor_block(rules),
            ..body
        }
    }

    pub fn body_state(&self, bonus: FieldBonus) -> DefenderState {
        let hits = self.per_figure() + bonus.hits.max(0);
        let (figures, front_damage) = if bonus.hits > 0 {
            let left = (self.figures_start as i32 * hits - self.lost).max(0);
            if left == 0 || hits == 0 {
                (0, 0)
            } else {
                let figures = (((left + hits - 1) / hits) as u32).min(self.figures_start);
                (figures, figures as i32 * hits - left)
            }
        } else {
            (self.figures, self.front_damage)
        };
        DefenderState {
            hits,
            extra_hits: self.extra_hits,
            defense: (self.own_defense + bonus.defense).max(0),
            immunities: Immunities::default(),
            resistance: (self.own_resistance + bonus.resistance).max(0),
            enchantments: self.enchantments.clone(),
            effects: Default::default(),
            realm: self.realm,
            undead: self.undead,
            figures_max: self.figures_start,
            to_block: self.own_to_block + bonus.to_block,
            figures,
            front_damage,
            lucky: self.flag(UnitFlag::Lucky),
        }
    }

    pub fn set_from(&mut self, state: &DefenderState) {
        self.memo.clear();
        self.extra_hits = state.extra_hits;
        self.lost = state.figures_max as i32 * state.hits - state.hit_points();
        if state.figures == 0 {
            self.status = Status::Dead;
        }
    }

    pub fn flag(&self, flag: UnitFlag) -> bool {
        // A frozen unit cannot fly.
        (self.flags.contains(flag) || self.given_by_ground.contains(flag))
            && !self.lost_to_fields.contains(flag)
            && !(flag == UnitFlag::Flies && self.frozen > 0)
    }

    pub fn has(&self, ability: Ability) -> bool {
        self.abilities.contains(&ability)
    }

    pub fn is_hero(&self, rules: &Rules) -> bool {
        self.unit_id
            .is_some_and(|id| rules.units.get(id).kind == f4x_def::rules::UnitKind::Hero)
    }

    pub fn is_settler(&self) -> bool {
        self.flag(UnitFlag::Settles)
    }

    pub fn effects(&self, rules: &Rules) -> f4x_def::rules::unit_effect::UnitEffects {
        let mut set = UnitEffects::NONE;
        for &spell in &self.enchantments {
            set.union(UnitEffects::of(rules.spells.get(spell)));
        }
        if self.in_stasis {
            set.insert(UnitEffect::BlackSleep);
            set.insert(UnitEffect::Holds);
        }
        set
    }

    pub fn held_by_web(&self, rules: &Rules) -> bool {
        self.web_hits > 0
            && self
                .effects(rules)
                .contains(f4x_def::rules::unit_effect::UnitEffect::Web)
    }

    pub fn web_strength(&self, rules: &Rules, bonus: FieldBonus) -> i32 {
        let (melee, ranged) = (
            (self.own_melee + bonus.melee).max(0),
            (self.own_ranged + bonus.ranged).max(0),
        );
        let mut strength = melee;
        if let Some(burn) = rules.battle.changes.web_burn {
            for slot in 0..2 {
                let tears = f4x_def::rules::weapon::thrown_slot(&self.abilities, rules, slot)
                    .iter()
                    .any(|(_, a)| {
                        a.types.contains(&DamageType::MundaneWeapon)
                            || a.types.contains(&DamageType::Fire)
                    });
                let own = if slot == 0 {
                    self.own_thrown
                } else {
                    self.own_thrown_second
                };
                if tears && own > 0 {
                    strength = strength.max(own + bonus.ranged + bonus.thrown);
                }
            }
            return strength
                + if self.flag(UnitFlag::Immolates) {
                    burn
                } else {
                    0
                };
        }
        if rules.battle.changes.web_melee_only {
            return strength;
        }
        let shoots = self.ammo > 0
            && (self.ranged_kind == RangedKind::Magic
                || self
                    .weapon_attack(rules)
                    .is_some_and(|a| a.kind == RangedKind::Missile && !a.bodily));
        if shoots {
            strength = strength.max(ranged);
        }
        for own in [self.own_thrown, self.own_thrown_second, self.own_gaze] {
            if own > 0 {
                strength += (own + bonus.ranged).max(0);
            }
        }
        if self.flag(UnitFlag::Immolates) {
            strength += rules.battle.immolation_strength;
        }
        strength
    }

    fn holy_armor_block(&self, rules: &Rules) -> i32 {
        let Some((low, _)) = rules.battle.changes.holy_armor else {
            return 0;
        };
        if self.effects(rules).contains(UnitEffect::HolyArmor) && self.own_base_defense() > low {
            rules.battle.combat_die.plus_percent
        } else {
            0
        }
    }

    pub fn own_base_defense(&self) -> i32 {
        self.sheet()
            .base
            .get(&Stat::Defense)
            .map_or(0, |v| v.floor())
    }

    pub fn regenerates(&self, rules: &Rules) -> bool {
        rules.regenerates(&self.abilities, self.undead)
    }

    pub fn quick_cast_moves(&self, rules: &Rules) -> Option<i32> {
        self.abilities
            .iter()
            .filter_map(|&a| rules.abilities.try_get(a))
            .map(|d| d.cast_moves)
            .find(|&m| m > 0)
    }

    pub fn shoots_without_range_penalty(&self, rules: &Rules) -> bool {
        if rules.battle.to_hit.heroes_ignore_distance && self.sheet().hero.is_some() {
            return true;
        }
        self.abilities
            .iter()
            .filter_map(|&a| rules.abilities.try_get(a))
            .any(|d| d.no_range_penalty)
    }

    pub fn weapons_beat_immunity(&self, rules: &Rules) -> bool {
        self.sheet().hero.is_some()
            && rules
                .abilities
                .by_num(71 /* weapon_immunity */)
                .is_some_and(|a| a.ignored_by_heroes)
    }

    pub fn shoots_with_mana(&self, rules: &Rules) -> bool {
        if f4x_def::rules::weapon::shoots_own_ammo(&self.abilities, rules) {
            return false;
        }
        self.ranged_kind == RangedKind::Magic && (self.hero_caster || self.is_caster(rules))
    }

    pub fn weapon_shot(&self, rules: &Rules) -> Option<RangedKind> {
        f4x_def::rules::weapon::weapon_shot_of(&self.abilities, rules)
    }

    pub fn weapon_attack<'a>(
        &self,
        rules: &'a Rules,
    ) -> Option<&'a f4x_def::rules::damage_type::AbilityAttack> {
        f4x_def::rules::weapon::weapon_attack_of(&self.abilities, rules)
    }

    pub fn is_caster(&self, rules: &Rules) -> bool {
        f4x_def::rules::weapon::caster_mana_of(&self.abilities, rules) > 0
    }

    pub fn regain_mana(&mut self, amount: i32) {
        self.mana_used -= amount.min(self.mana_used).max(0);
        self.memo.clear();
    }

    pub fn spend_shot(&mut self, shot_mana: i32, rules: &Rules) {
        let with_mana = self.shoots_with_mana(rules);
        let mana = self.mana;
        self.ammo_used += 1;
        if with_mana {
            self.mana_used += shot_mana.min(mana);
        }
        self.memo.clear();
    }

    pub fn drain_power(&mut self, amount: i32) -> i32 {
        let lost = amount.min(self.mana).max(0);
        self.spend_mana(lost);
        lost
    }

    pub fn leak_mana(&mut self, drain: i32, rules: &Rules) {
        self.spend_mana(drain.min(self.mana).max(0));
        if self.ranged_kind == RangedKind::Magic && !self.shoots_with_mana(rules) {
            self.memo.clear();
            self.ammo_used += 1;
        }
    }

    pub fn abilities_for(&self, mode: Mode) -> Vec<Ability> {
        self.abilities
            .iter()
            .copied()
            .filter(|&a| {
                self.weapon_bound
                    .iter()
                    .all(|b| b.ability != a || b.counts_for(mode))
            })
            .collect()
    }

    pub fn has_ranged_attack(&self) -> bool {
        [
            self.own_ranged,
            self.own_thrown,
            self.own_thrown_second,
            self.own_gaze,
        ]
        .iter()
        .any(|&n| n > 0)
    }

    pub fn special_attacks(&self) -> SpecialAttacks {
        SpecialAttacks::of_unit(
            &self.abilities,
            &self.granted,
            self.special_level,
            self.poison,
        )
    }

    pub fn rampage_breath(&self, rules: &Rules) -> Option<(Ability, Ability)> {
        self.hero_values.iter().find_map(|&(a, _)| {
            let breath = rules.abilities.try_get(a)?.rampage?.breath?;
            let (from, to) = (Ability::from(breath.from), Ability::from(breath.to));
            (self.abilities.contains(&from)
                && self.lost * 100 > breath.above_percent * self.max_hit_points())
            .then_some((from, to))
        })
    }

    pub fn combatant(
        &self,
        mode: Mode,
        strength: i32,
        to_hit: i32,
        rules: &Rules,
        magic_exceptions: bool,
        bonus: FieldBonus,
    ) -> Combatant {
        self.combatant_slot(mode, 0, strength, to_hit, rules, magic_exceptions, bonus)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn combatant_slot(
        &self,
        mode: Mode,
        slot: usize,
        strength: i32,
        to_hit: i32,
        rules: &Rules,
        magic_exceptions: bool,
        bonus: FieldBonus,
    ) -> Combatant {
        let mut abilities = self.abilities_for(mode);
        if mode == Mode::ThrownOrBreath {
            if let Some((from, to)) = self.rampage_breath(rules) {
                for a in &mut abilities {
                    if *a == from {
                        *a = to;
                    }
                }
            }
            let mine: Vec<Ability> = thrown_slot(&abilities, rules, slot)
                .into_iter()
                .map(|(a, _)| a)
                .collect();
            abilities
                .retain(|a| rules.abilities.get(*a).thrown_attack.is_none() || mine.contains(a));
        }
        let has = |n: u16| abilities.contains(&Ability::new(n));
        let mut special =
            SpecialAttacks::of_unit(&abilities, &self.granted, self.special_level, self.poison);
        special.dispel_more = abilities
            .iter()
            .filter_map(|&a| rules.abilities.try_get(a))
            .map(|d| d.dispel_penalty)
            .sum();
        if mode != Mode::Melee
            && rules.config.spell_effects.focus_magic.touches_in_melee_only
            && self
                .effects(rules)
                .contains(f4x_def::rules::unit_effect::UnitEffect::FocusMagic)
        {
            special.stoning_touch = false;
            special.death_touch = false;
        }
        if mode == Mode::Ranged {
            let per = abilities
                .iter()
                .find_map(|&a| rules.abilities.try_get(a)?.shots_destroy_per);
            if let Some(per) = per {
                let odds = rules.battle.combat_die.hit_odds(to_hit);
                special.destruction = true;
                special.destroy_penalty = (odds * 100.0).round() as i32 / per.max(1);
            }
        }
        special.wound = abilities
            .iter()
            .find_map(|&a| rules.abilities.try_get(a).and_then(|d| d.wound));
        let strength = if has(100 /* doom_damage */)
            && self.granted.contains(&Ability::new(100 /* doom_damage */))
        {
            strength * rules.battle.touches.given_doom_percent / 100
        } else {
            strength
        };
        Combatant {
            strength,
            to_hit,
            mode,
            miss_percent: 0,
            least_damage: abilities
                .iter()
                .find_map(|&a| rules.abilities.try_get(a).and_then(|d| d.least_damage)),
            parts: match mode {
                Mode::Melee => self.melee_parts.clone(),
                Mode::ThrownOrBreath => self.thrown_parts.clone(),
                Mode::Ranged => self.ranged_parts.clone(),
            },
            nature: AttackNature::of_unit_attack(
                mode,
                &abilities,
                self.flag(UnitFlag::MagicalWeapon)
                    || bonus.magical
                    || self.weapons_beat_immunity(rules),
                magic_exceptions,
                rules,
            ),
            special,
            eldritch: self.flag(UnitFlag::EldritchWeapon)
                && (mode == Mode::Melee || self.weapon_shot(rules).is_some()),
            block_penalty: if self.surged {
                rules.battle.spells.mystic_surge.to_block
            } else {
                0
            },
            immolation: self.flag(UnitFlag::Immolates),
            fear: has(7 /* cause_fear */),
        }
    }

    pub fn immune_type(&self, types: &[DamageType], rules: &Rules) -> Option<DamageType> {
        Immunities::of(&self.abilities, &self.enchantments, rules).met_by(DamageTypes::of(types))
    }

    pub fn is_immune_to(&self, types: &[DamageType], rules: &Rules) -> bool {
        Immunities::of(&self.abilities, &self.enchantments, rules).meets(DamageTypes::of(types))
    }

    pub fn is_immune_to_set(&self, types: DamageTypes, rules: &Rules) -> bool {
        Immunities::of(&self.abilities, &self.enchantments, rules).meets(types)
    }

    pub fn melee_combatant(
        &self,
        rules: &Rules,
        magic_exceptions: bool,
        bonus: FieldBonus,
    ) -> Combatant {
        self.combatant(
            Mode::Melee,
            (self.own_melee + bonus.melee).max(0),
            self.own_to_hit + bonus.to_hit + self.weapon_plus(rules) + self.melee_plus,
            rules,
            magic_exceptions,
            bonus,
        )
    }

    pub fn weapon_plus(&self, rules: &Rules) -> i32 {
        if self.weapon_quality > 0 || self.flag(UnitFlag::EldritchWeapon) {
            rules.battle.to_hit.magic_weapon_bonus
        } else {
            0
        }
    }

    pub fn thrown_combatant(
        &self,
        rules: &Rules,
        magic_exceptions: bool,
        bonus: FieldBonus,
    ) -> Option<Combatant> {
        self.thrown_combatant_slot(0, rules, magic_exceptions, bonus)
    }

    pub fn thrown_second_combatant(
        &self,
        rules: &Rules,
        magic_exceptions: bool,
        bonus: FieldBonus,
    ) -> Option<Combatant> {
        self.thrown_combatant_slot(1, rules, magic_exceptions, bonus)
    }

    /// Its gaze, apart from its thrown or breath attacks. A gaze that makes its foes resist needs no
    /// strength (1.50 note 153).
    pub fn gaze_combatant(
        &self,
        rules: &Rules,
        magic_exceptions: bool,
        bonus: FieldBonus,
    ) -> Option<Combatant> {
        self.thrown_combatant_slot(GAZE_SLOT, rules, magic_exceptions, bonus)
    }

    fn thrown_combatant_slot(
        &self,
        slot: usize,
        rules: &Rules,
        magic_exceptions: bool,
        bonus: FieldBonus,
    ) -> Option<Combatant> {
        let gazes = slot == GAZE_SLOT && self.special_attacks().has_gaze();
        let own = match slot {
            0 => self.own_thrown,
            GAZE_SLOT => self.own_gaze,
            _ => self.own_thrown_second,
        };
        let thrown = if own > 0 {
            (own + bonus.ranged).max(0)
        } else {
            0
        };
        let attacks = thrown_slot(&self.abilities, rules, slot);
        let has_attack = !attacks.is_empty();
        (has_attack && (thrown > 0 || gazes)).then(|| {
            let weapon = attacks
                .iter()
                .any(|(_, a)| a.types.contains(&DamageType::MundaneWeapon));
            let weather = if weapon {
                bonus.shot_to_hit
            } else {
                bonus.breath_to_hit
            };
            let plus = if weapon && self.rampage_breath(rules).is_none() {
                self.weapon_plus(rules)
            } else {
                0
            };
            self.combatant_slot(
                Mode::ThrownOrBreath,
                slot,
                thrown,
                self.own_to_hit
                    + bonus.to_hit
                    + weather
                    + plus
                    + self.ranged_plus
                    + self.thrown_plus,
                rules,
                magic_exceptions,
                bonus,
            )
        })
    }
}
