//! Temporary modifiers and abilities; they last as long as the bearer.

use crate::rules::effects::{Condition, Effect, Trigger};
use crate::rules::exec::Target;
use crate::rules::weapon::ability_modifiers;
use crate::rules::SpellId;
use crate::rules::{Ability, ModOp, Modifier, Source, Stat};
use crate::unit::UnitView;
use crate::world::World;
use f4x_battle::unit::sheet::WeaponAbility;
use f4x_def::rules::immunity::effective_resistance;
use f4x_def::rules::immunity::Immunities;
use f4x_def::rules::realm::Realm;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TempKind {
    Modifier {
        stat: Stat,
        op: ModOp,
        value: f4x_def::half_int::HalfInt,
        #[serde(default)]
        from: Option<Source>,
    },
    Grant(Ability),
    Remove(Ability),
    Cast(f4x_def::rules::SpellId),
    /// An ability that ends when the unit reaches land.
    Hover(Ability),
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TempEffect {
    pub kind: TempKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TempEffects(pub Vec<TempEffect>);

fn push_temp(ecs: &mut hecs::World, who: Target, kind: TempKind) {
    let e = match who {
        Target::Unit(e) | Target::City(e) if ecs.contains(e) => e,
        _ => return,
    };
    if matches!(who, Target::City(_)) && !matches!(kind, TempKind::Modifier { .. }) {
        return;
    }
    let effect = TempEffect { kind };
    if let Ok(mut list) = ecs.get::<&mut TempEffects>(e) {
        list.0.push(effect);
        return;
    }
    crate::world::put_in(ecs, e, TempEffects(vec![effect]));
}

pub(crate) fn add_modifier(ecs: &mut hecs::World, who: Target, m: Modifier) {
    let kind = TempKind::Modifier {
        stat: m.stat,
        op: m.op,
        value: m.value,
        from: match m.source {
            Source::Building(_) | Source::Spell(_) => Some(m.source),
            _ => None,
        },
    };
    push_temp(ecs, who, kind);
}

impl<'a> UnitView<'a> {
    pub fn temp_effects(&self, e: hecs::Entity) -> Vec<TempEffect> {
        self.ecs
            .get::<&TempEffects>(e)
            .map(|t| t.0.clone())
            .unwrap_or_default()
    }

    pub(crate) fn temp_modifiers(&self, e: hecs::Entity) -> Vec<Modifier> {
        let Ok(list) = self.ecs.get::<&TempEffects>(e) else {
            return Vec::new();
        };
        list.0
            .iter()
            .filter_map(|t| match t.kind {
                TempKind::Modifier {
                    stat,
                    op,
                    value,
                    from,
                } => Some(Modifier::amount(
                    stat,
                    op,
                    value,
                    from.unwrap_or(Source::Other),
                )),
                _ => None,
            })
            .collect()
    }

    /// The original counts these special attacks as not innate (`Combat.c` 12573).
    pub(crate) fn temp_cast(&self, unit: hecs::Entity) -> Option<f4x_def::rules::SpellId> {
        let list = self.ecs.get::<&TempEffects>(unit).ok()?;
        list.0.iter().find_map(|t| match t.kind {
            TempKind::Cast(s) => Some(s),
            _ => None,
        })
    }

    pub fn unit_granted_abilities(&self, unit: hecs::Entity) -> Vec<Ability> {
        let own = self
            .unit_def(unit)
            .map(|d| d.abilities.clone())
            .unwrap_or_default();
        let hero = self.ecs.get::<&crate::hero::Hero>(unit).ok();
        let mut out: Vec<Ability> = Vec::new();
        let mut take = |a: Ability| {
            let innate = own.contains(&a)
                || hero
                    .as_ref()
                    .is_some_and(|h| h.abilities.ids().contains(&a));
            if !innate && !out.contains(&a) {
                out.push(a);
            }
        };
        let spells = crate::spell::instance::Spells::new(self.ecs)
            .unit_enchantments(unit)
            .into_iter()
            .map(|(s, _)| s)
            .chain(self.items().spells(unit));
        for spell in spells {
            for rule in &self.content.rules.spells.get(spell).effects {
                if let (Trigger::Passive, Condition::Always, Effect::GrantAbility(a)) =
                    (rule.when, &rule.condition, &rule.effect)
                {
                    take(*a);
                }
            }
        }
        for a in self.items().abilities(unit) {
            take(a);
        }
        out
    }

    pub fn unit_weapon_abilities(&self, unit: hecs::Entity) -> Vec<WeaponAbility> {
        let carried = self.items().carried(unit);
        let mut out: Vec<WeaponAbility> = Vec::new();
        let mut elsewhere: Vec<Ability> = Vec::new();
        for (_, item) in &carried {
            let abilities = item.granted_abilities(&self.content.rules);
            let Some((melee, thrown, ranged)) = item.weapon_attacks() else {
                elsewhere.extend(abilities);
                continue;
            };
            let carried = item.carried_abilities(&self.content.rules);
            elsewhere.extend(carried.iter().copied());
            for ability in abilities.into_iter().filter(|a| !carried.contains(a)) {
                match out.iter_mut().find(|b| b.ability == ability) {
                    Some(b) => {
                        b.melee |= melee;
                        b.thrown |= thrown;
                        b.ranged |= ranged;
                    }
                    None => out.push(WeaponAbility {
                        ability,
                        melee,
                        thrown,
                        ranged,
                    }),
                }
            }
        }
        if out.is_empty() {
            return out;
        }
        if let Some(def) = self.unit_def(unit) {
            elsewhere.extend(def.abilities.iter().copied());
        }
        if let Ok(hero) = self.ecs.get::<&crate::hero::Hero>(unit) {
            elsewhere.extend(hero.abilities.ids());
        }
        let spells = crate::spell::instance::Spells::new(self.ecs)
            .unit_enchantments(unit)
            .into_iter()
            .map(|(s, _)| s)
            .chain(self.items().spells(unit));
        for spell in spells {
            for rule in &self.content.rules.spells.get(spell).effects {
                if let (Trigger::Passive, Condition::Always, Effect::GrantAbility(a)) =
                    (rule.when, &rule.condition, &rule.effect)
                {
                    elsewhere.push(*a);
                }
            }
        }
        out.retain(|b| !elsewhere.contains(&b.ability));
        out
    }

    pub fn unit_abilities(&self, unit: hecs::Entity) -> Vec<Ability> {
        self.abilities_shared(unit).as_ref().clone()
    }

    pub(crate) fn abilities_shared(&self, unit: hecs::Entity) -> std::rc::Rc<Vec<Ability>> {
        self.nature(unit).abilities
    }

    /// The abilities of a unit and what the global rules add to its stats: the same rules give both.
    pub(crate) fn nature(&self, unit: hecs::Entity) -> crate::unit::kept::Nature {
        if let Some(kept) = crate::unit::kept::nature(self.ecs, unit) {
            if crate::unit::kept::checking() {
                assert_eq!(kept, self.compute_nature(unit), "kept nature of {unit:?}");
            }
            return kept;
        }
        let nature = self.compute_nature(unit);
        crate::unit::kept::keep_nature(self.ecs, unit, &nature);
        nature
    }

    fn compute_nature(&self, unit: hecs::Entity) -> crate::unit::kept::Nature {
        let mut abilities = self.own_abilities(unit);
        let global = self.apply_global_rules(unit, &mut abilities);
        crate::unit::kept::Nature {
            abilities: std::rc::Rc::new(abilities),
            global: std::rc::Rc::new(global),
        }
    }

    /// What the unit has apart from global enchantments and reforms; a battle adds those itself.
    pub(crate) fn own_abilities(&self, unit: hecs::Entity) -> Vec<Ability> {
        let mut out = self
            .unit_def(unit)
            .map(|d| d.abilities.clone())
            .unwrap_or_default();
        if let Ok(hero) = self.ecs.get::<&crate::hero::Hero>(unit) {
            for a in hero
                .abilities
                .ids()
                .into_iter()
                .chain(hero.shape.abilities.clone())
            {
                if !out.contains(&a) {
                    out.push(a);
                }
            }
        }
        for (spell, _) in crate::spell::instance::Spells::new(self.ecs).unit_enchantments(unit) {
            for rule in &self.content.rules.spells.get(spell).effects {
                if let (Trigger::Passive, Condition::Always, Effect::GrantAbility(a)) =
                    (rule.when, &rule.condition, &rule.effect)
                {
                    if !out.contains(a) {
                        out.push(*a);
                    }
                }
            }
        }
        for a in self.items().abilities(unit) {
            if !out.contains(&a) {
                out.push(a);
            }
        }
        for spell in self.items().spells(unit) {
            for rule in &self.content.rules.spells.get(spell).effects {
                if let (Trigger::Passive, Condition::Always, Effect::GrantAbility(a)) =
                    (rule.when, &rule.condition, &rule.effect)
                {
                    if !out.contains(a) {
                        out.push(*a);
                    }
                }
            }
        }
        if self
            .unit_effects(unit)
            .contains(crate::spell::unit_effect::UnitEffect::FocusMagic)
        {
            f4x_def::rules::weapon::focus_abilities(&mut out, &self.content.rules);
        }
        if self.unit_counts_as_undead(unit) {
            for &n in &self.content.rules.config.abilities.undead_immunities {
                let a = n;
                if !out.contains(&a) {
                    out.push(a);
                }
            }
        }
        if let Ok(list) = self.ecs.get::<&TempEffects>(unit) {
            for t in &list.0 {
                match &t.kind {
                    TempKind::Grant(a) | TempKind::Hover(a) if !out.contains(a) => out.push(*a),
                    TempKind::Remove(a) => out.retain(|x| x != a),
                    _ => {}
                }
            }
        }
        out
    }

    pub fn unit_has_magical_weapon(&self, unit: hecs::Entity) -> bool {
        self.unit_has_innate_magical_weapon(unit)
            || (self.unit_owner(unit).is_some_and(|o| {
                self.has_global_effect(o, crate::spell::global_enchantment::GlobalEffect::HolyArms)
            }) && !self.unit_is_undead(unit))
    }

    pub fn unit_has_innate_magical_weapon(&self, unit: hecs::Entity) -> bool {
        self.unit_def(unit)
            .is_some_and(|d| d.innate_magical_weapon())
            || self.unit_weapon_quality(unit) > 0
            || self
                .flags_of(&self.abilities_shared(unit))
                .contains(crate::rules::unit_flag::UnitFlag::MagicalWeapon)
    }

    pub(crate) fn unit_enchantment_ids(&self, unit: hecs::Entity) -> Vec<SpellId> {
        let mut ids: Vec<SpellId> = self
            .unit_enchantments(unit)
            .iter()
            .filter(|&&(spell, _)| !self.unit_spell_superseded(unit, spell))
            .map(|&(spell, _)| spell)
            .collect();
        for spell in self.items().spells(unit) {
            if self.unit_spell_superseded(unit, spell) {
                continue;
            }
            if !ids.contains(&spell) {
                ids.push(spell);
            }
        }
        ids
    }

    pub fn unit_resistance_against(&self, unit: hecs::Entity, realm: Option<Realm>) -> i32 {
        effective_resistance(
            self.unit_stat(unit, Stat::Resistance),
            &Immunities::of(
                &self.abilities_shared(unit),
                &self.unit_enchantment_ids(unit),
                &self.content.rules,
            ),
            realm,
        )
    }

    pub fn unit_protected_from(&self, unit: hecs::Entity, realm: Option<Realm>) -> bool {
        realm.is_some_and(|realm| {
            Immunities::of(
                &self.abilities_shared(unit),
                &self.unit_enchantment_ids(unit),
                &self.content.rules,
            )
            .stops(crate::rules::damage_type::DamageTypes::of(&[
                realm.damage_type()
            ]))
        })
    }

    pub fn unit_effects(&self, unit: hecs::Entity) -> crate::spell::unit_effect::UnitEffects {
        let mut set = crate::spell::unit_effect::UnitEffects::NONE;
        for spell in self.unit_enchantment_ids(unit) {
            set.union(crate::spell::unit_effect::UnitEffects::of(
                self.content.rules.spells.get(spell),
            ));
        }
        set
    }

    pub(crate) fn ability_modifiers(&self, abilities: &[Ability]) -> Vec<Modifier> {
        let rules = &self.content.rules;
        let mut mods = Vec::new();
        for &id in abilities {
            let def = rules.abilities.get(id);
            mods.extend(ability_modifiers(id, abilities, rules));
            if def.magic_ranged_bonus != 0
                && crate::battle::world::ranged_kind_of(abilities, rules)
                    == crate::battle::RangedKind::Magic
            {
                mods.push(Modifier::new(
                    Stat::Ranged,
                    ModOp::Add,
                    def.magic_ranged_bonus,
                    Source::Ability(id),
                ));
            }
        }
        mods
    }
}

impl World {
    pub fn add_temp_modifier(&mut self, who: Target, m: Modifier) {
        add_modifier(&mut self.ecs, who, m);
    }

    /// Takes away the modifiers that come from what `gone` names.
    pub(crate) fn end_temp_modifiers(
        &mut self,
        e: hecs::Entity,
        gone: impl Fn(Option<Source>) -> bool,
    ) {
        let empty = match self.ecs.get::<&mut TempEffects>(e) {
            Ok(mut list) => {
                list.0
                    .retain(|t| !matches!(t.kind, TempKind::Modifier { from, .. } if gone(from)));
                list.0.is_empty()
            }
            Err(_) => return,
        };
        if empty {
            self.strip::<TempEffects>(e);
        }
    }

    pub fn grant_temp_cast(&mut self, who: Target, spell: f4x_def::rules::SpellId) {
        push_temp(&mut self.ecs, who, TempKind::Cast(spell));
    }

    pub fn revoke_temp_ability(&mut self, who: Target, ability: Ability) {
        push_temp(&mut self.ecs, who, TempKind::Remove(ability));
    }

    pub fn grant_temp_ability(&mut self, who: Target, ability: Ability) {
        push_temp(&mut self.ecs, who, TempKind::Grant(ability));
    }
}
