//! Unit components and the read handle [`UnitView`], which computes the stats.

pub(crate) mod bare;
pub mod bridge_walk;
pub mod experience;
pub(crate) mod healing;
mod hovering;
pub(crate) mod kept;
pub mod ledger;
pub mod mobility;
pub mod movement;
pub mod mutation;
pub mod occupancy;
pub mod order;
pub mod pathing;
pub mod sanity;
pub mod stasis;
pub mod task;
pub mod task_walk;
pub mod transport;
pub mod travel;
pub mod undead;
pub mod voyage;
pub mod voyage_walk;

use crate::rules::unit_flag::{UnitFlag, UnitFlags};
use crate::rules::Ability;
use f4x_def::half_int::HalfInt;

use crate::map::Position;
use crate::player::{Owner, PlayerId};
use crate::world::serial::Serial;
use f4x_def::content::Content;

use crate::rules::stats::{
    compute, compute_half, passive_modifiers, thrown_modifiers, ModOp, Modifier, Source,
};
use crate::rules::SpellId;
use crate::rules::{LevelPathDef, Stat, UnitDef, UnitId, UnitKind};
use crate::world::{Event, World};
use f4x_def::rules::effects::{Condition, Effect};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unit(pub UnitId);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Hurt(pub u32);

/// The race of the city that trained a unit whose kind has none (`generic_units_take_race`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrainedRace(pub crate::rules::RaceId);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unpaid;

/// What battles left on the unit for good.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cursed(pub Vec<f4x_battle::unit::LastingCurse>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hiding;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Experience(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WeaponQuality(pub u8);

pub(crate) use f4x_def::rules::hook_name::HEROISM;

pub const WEAPON_MAGIC: u8 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MovesLeft(pub HalfInt);

pub use order::{Order, OrderEnd};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Standby {
    Done,
    Patrol,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct PatrolSeen(pub Vec<crate::world::serial::Serial>);

impl UnitView<'_> {
    /// The race of the unit's kind, or for a kind of none the one it was trained by, if the version keeps it.
    pub fn unit_race(&self, unit: hecs::Entity) -> Option<crate::rules::RaceId> {
        let of_kind = self.unit_def(unit).and_then(|d| d.race);
        of_kind.or_else(|| self.ecs.get::<&TrainedRace>(unit).ok().map(|r| r.0))
    }

    pub fn unit_standby(&self, unit: hecs::Entity) -> Option<Standby> {
        self.ecs.get::<&Standby>(unit).ok().map(|s| *s)
    }
}

pub use f4x_def::settings::{MAX_STACK, TILE_SANITY_LIMIT};

#[derive(Clone, Copy)]
pub struct UnitView<'a> {
    pub(crate) ecs: &'a hecs::World,
    pub(crate) content: &'a Content,
    pub(crate) occupancy: Option<&'a occupancy::Occupancy>,
}

impl<'a> UnitView<'a> {
    pub fn new(ecs: &'a hecs::World, content: &'a Content) -> Self {
        UnitView {
            ecs,
            content,
            occupancy: None,
        }
    }

    pub(crate) fn with_occupancy(mut self, occupancy: &'a occupancy::Occupancy) -> Self {
        self.occupancy = Some(occupancy);
        self
    }

    pub(crate) fn wizard(&self, player: PlayerId) -> Option<crate::wizard::entity::Wizard<'a>> {
        crate::wizard::entity::find(self.ecs, player)
    }

    pub(crate) fn has_global_effect(
        &self,
        player: PlayerId,
        effect: crate::spell::global_enchantment::GlobalEffect,
    ) -> bool {
        self.wizard(player).is_some_and(|m| {
            crate::spell::global_enchantment::magic_has_effect(&m, &self.content.rules, effect)
        })
    }

    pub fn fame(&self, player: PlayerId) -> i32 {
        if let Some(average) = self.average_wizard_fame(player) {
            return average;
        }
        let earned = self.wizard(player).map_or(0, |w| w.fame());
        let legendary: i32 = self
            .hero_units(player)
            .into_iter()
            .filter_map(|h| {
                let tier = self
                    .ecs
                    .get::<&crate::hero::Hero>(h)
                    .ok()?
                    .abilities
                    .legendary;
                Some(
                    self.content
                        .rules
                        .hero_value("legendary", tier, self.unit_level(h)),
                )
            })
            .sum();
        let built = crate::city::economy::Economy::new(self.ecs, None, self.content)
            .building_total(player, crate::rules::Stat::Fame);
        earned
            + built
            + legendary
            + if self.has_global_effect(
                player,
                crate::spell::global_enchantment::GlobalEffect::JustCause,
            ) {
                self.content.rules.config.renown.just_cause_fame
            } else {
                0
            }
    }

    fn average_wizard_fame(&self, player: PlayerId) -> Option<i32> {
        let race_player = crate::player::find_entity(self.ecs, player).is_some_and(|e| {
            matches!(
                self.ecs.get::<&crate::player::PlayerKind>(e).as_deref(),
                Ok(crate::player::PlayerKind::Race(_))
            )
        });
        if !race_player || self.wizard(player).is_some() {
            return None;
        }
        let wizards: Vec<PlayerId> = crate::player::ids(self.ecs)
            .into_iter()
            .filter(|&p| self.wizard(p).is_some())
            .filter(|&p| {
                crate::player::find_entity(self.ecs, p)
                    .is_some_and(|e| self.ecs.get::<&crate::player::Defeat>(e).is_err())
            })
            .collect();
        let count = i32::try_from(wizards.len()).ok().filter(|&n| n > 0)?;
        Some(
            wizards
                .iter()
                .map(|&w| self.fame(w))
                .sum::<i32>()
                .div_euclid(count),
        )
    }

    pub fn sage_research(&self, player: PlayerId) -> i32 {
        self.hero_total(player, "sage", |a| a.sage)
    }

    pub fn units_power_income(&self, player: PlayerId) -> i32 {
        let rules = &self.content.rules;
        let ritual: i32 = self.hero_total(player, "ritual_master", |a| a.ritual_master);
        let primal: i32 = self
            .player_units(player)
            .into_iter()
            .filter_map(|u| self.unit_def(u))
            .flat_map(|d| &d.abilities)
            .filter_map(|&a| rules.abilities.try_get(a))
            .map(|a| a.power)
            .sum();
        let sanctified = self
            .player_units(player)
            .into_iter()
            .filter(|&u| self.unit_is_sanctified(u))
            .count() as i32;
        ritual + primal + sanctified * rules.config.spell_effects.sanctify_power
    }

    pub fn unit_is_sanctified(&self, unit: hecs::Entity) -> bool {
        self.unit_effects(unit)
            .contains(crate::spell::unit_effect::UnitEffect::Sanctify)
    }

    pub fn hero_skill_points(&self, player: PlayerId) -> i32 {
        self.hero_total(player, "aether_master", |a| a.aether_master)
    }

    fn hero_total(
        &self,
        player: PlayerId,
        name: &str,
        tier: fn(&crate::hero::HeroAbilities) -> crate::hero::Tier,
    ) -> i32 {
        self.hero_units(player)
            .into_iter()
            .filter_map(|h| {
                let tier = tier(&self.ecs.get::<&crate::hero::Hero>(h).ok()?.abilities);
                Some(
                    self.content
                        .rules
                        .hero_value(name, tier, self.unit_level(h)),
                )
            })
            .sum()
    }

    pub fn entity_of_serial(&self, serial: Serial) -> Option<hecs::Entity> {
        self.ecs
            .query::<(hecs::Entity, &Serial)>()
            .iter()
            .find(|(_, s)| **s == serial)
            .map(|(e, _)| e)
    }

    pub(crate) fn any_global_effect(
        &self,
        effect: crate::spell::global_enchantment::GlobalEffect,
    ) -> bool {
        let spells = crate::spell::instance::Spells::new(self.ecs);
        self.content.rules.spells.iter().any(|(id, def)| {
            effect.is_in(def) && spells.has(crate::spell::instance::SpellTarget::Global, id)
        })
    }

    pub(crate) fn another_keeps_global(
        &self,
        owner: PlayerId,
        effect: crate::spell::global_enchantment::GlobalEffect,
    ) -> bool {
        crate::player::ids(self.ecs).into_iter().any(|id| {
            id != owner
                && self.wizard(id).is_some_and(|m| {
                    m.global()
                        .into_iter()
                        .any(|s| effect.is_in(self.content.rules.spells.get(s)))
                })
        })
    }

    pub fn planar_seal_active(&self) -> bool {
        self.any_global_effect(crate::spell::global_enchantment::GlobalEffect::PlanarSeal)
    }

    pub fn serial_of(&self, entity: hecs::Entity) -> Serial {
        self.ecs.get::<&Serial>(entity).map_or(Serial(0), |s| *s)
    }

    pub fn sort_by_serial(&self, entities: &mut [hecs::Entity]) {
        entities.sort_by_cached_key(|&e| (self.serial_of(e), e.id()));
    }

    pub fn unit_kind_id(&self, unit: hecs::Entity) -> Option<UnitId> {
        self.ecs.get::<&Unit>(unit).ok().map(|u| u.0)
    }

    pub fn unit_def(&self, unit: hecs::Entity) -> Option<&'a UnitDef> {
        let id = self.ecs.get::<&Unit>(unit).ok()?.0;
        Some(self.content.rules.units.get(id))
    }

    pub fn unit_weapon_quality(&self, unit: hecs::Entity) -> u8 {
        self.ecs.get::<&WeaponQuality>(unit).map_or(0, |w| w.0)
    }

    pub fn unit_owner(&self, unit: hecs::Entity) -> Option<PlayerId> {
        crate::player::id_of(self.ecs, self.unit_owner_entity(unit)?)
    }

    pub fn unit_owner_entity(&self, unit: hecs::Entity) -> Option<hecs::Entity> {
        self.ecs.get::<&Owner>(unit).ok().map(|o| o.0)
    }

    pub fn unit_position(&self, unit: hecs::Entity) -> Option<Position> {
        self.ecs.get::<&Position>(unit).ok().map(|p| *p)
    }

    pub fn unit_has_ability(&self, unit: hecs::Entity, ability: Ability) -> bool {
        self.unit_def(unit).is_some() && self.abilities_shared(unit).contains(&ability)
    }

    /// What an option of the game gives a creature without a wizard that does not regenerate anyway.
    pub(crate) fn neutral_healing(&self, unit: hecs::Entity) -> &'a [Ability] {
        let rules = &self.content.rules;
        let gift = &rules.battle.options.neutral_creatures_heal;
        let creature = !gift.is_empty()
            && (self.unit_def(unit))
                .is_some_and(|d| matches!(d.kind, UnitKind::Summoned | UnitKind::Undead));
        let owner = self.unit_owner_entity(unit);
        let neutral = owner
            .and_then(|o| self.ecs.get::<&crate::player::PlayerKind>(o).ok())
            .is_some_and(|k| k.is_neutral());
        let undead = self.unit_is_undead(unit);
        if creature && neutral && !rules.regenerates(&self.unit_abilities(unit), undead) {
            gift
        } else {
            &[]
        }
    }

    /// What an option of the game gives units of this kind.
    pub(crate) fn option_gifts(&self, unit: hecs::Entity) -> impl Iterator<Item = Ability> + 'a {
        let id = self.unit_def(unit).map(|d| d.num);
        (self.content.rules.battle.options.unit_gifts.iter())
            .filter(move |(u, _)| Some(u.num()) == id)
            .map(|&(_, a)| a)
    }

    pub fn unit_is_stealthy(&self, unit: hecs::Entity) -> bool {
        self.hidden_by_carrier(unit) || self.stealthy_by_itself(unit)
    }

    fn hidden_by_carrier(&self, unit: hecs::Entity) -> bool {
        let Ok(serial) = self
            .ecs
            .get::<&crate::unit::transport::Aboard>(unit)
            .map(|a| a.0)
        else {
            return false;
        };
        let (Some(ship), Some(owner)) = (self.entity_of_serial(serial), self.unit_owner(unit))
        else {
            return false;
        };
        self.wizard(owner).is_some_and(|w| {
            w.known().into_iter().any(|s| {
                self.content
                    .rules
                    .spells
                    .get(s)
                    .hides_passengers
                    .is_some_and(|a| self.unit_has_ability(ship, a))
            })
        })
    }

    fn stealthy_by_itself(&self, unit: hecs::Entity) -> bool {
        self.unit_def(unit).is_some()
            && self
                .abilities_shared(unit)
                .iter()
                .filter_map(|&a| self.content.rules.abilities.try_get(a))
                .any(|a| a.unseen_overland)
    }

    pub fn unit_ignores_pact(&self, unit: hecs::Entity) -> bool {
        self.unit_def(unit).is_some()
            && self
                .abilities_shared(unit)
                .iter()
                .filter_map(|&a| self.content.rules.abilities.try_get(a))
                .any(|a| a.ignores_pact)
    }

    pub fn unit_can_meld(&self, unit: hecs::Entity) -> bool {
        self.unit_has_flag(unit, UnitFlag::Melds)
    }

    pub fn unit_is_healer(&self, unit: hecs::Entity) -> bool {
        self.unit_has_flag(unit, UnitFlag::Heals)
    }

    pub fn flags_of(&self, abilities: &[Ability]) -> UnitFlags {
        self.content.rules.flags_of(abilities)
    }

    pub fn unit_has_flag(&self, unit: hecs::Entity, flag: UnitFlag) -> bool {
        self.unit_def(unit).is_some() && self.flags_of(&self.abilities_shared(unit)).contains(flag)
    }

    pub fn unit_is_settler(&self, unit: hecs::Entity) -> bool {
        self.unit_has_flag(unit, UnitFlag::Settles)
    }

    pub(crate) fn unit_level_path(&self, unit: hecs::Entity) -> Option<&'a LevelPathDef> {
        self.unit_def(unit)?
            .level_path
            .or_else(|| self.sentient_path(unit))
            .map(|p| self.content.rules.level_paths.get(p))
    }

    /// The path an enchantment that makes the unit sentient gives.
    pub(crate) fn sentient_path(
        &self,
        unit: hecs::Entity,
    ) -> Option<f4x_def::rules::Id<f4x_def::rules::LevelPathDef>> {
        let enchantments = self.unit_enchantments(unit);
        let spells = enchantments.iter().map(|&(s, _)| s);
        self.content.rules.sentient_path(spells)
    }

    /// The kind spells that aim at one kind of unit take it for.
    pub(crate) fn aimed_kind(&self, unit: hecs::Entity) -> Option<UnitKind> {
        let kind = self.unit_def(unit)?.kind;
        Some(match kind {
            UnitKind::Summoned if self.sentient_path(unit).is_some() => UnitKind::Normal,
            _ => kind,
        })
    }

    pub fn unit_experience_ended(&self, unit: hecs::Entity) -> bool {
        self.unit_enchantments(unit)
            .iter()
            .any(|&(s, _)| self.content.rules.spells.get(s).ends_experience)
    }

    pub fn unit_xp_level(&self, unit: hecs::Entity) -> usize {
        let Some(def) = self.unit_def(unit) else {
            return 0;
        };
        let xp = self.ecs.get::<&Experience>(unit).map_or(0, |x| x.0);
        let path = def.level_path.or_else(|| self.sentient_path(unit));
        self.content.rules.xp_level_on(path, xp)
    }

    /// The curses battles left on the unit for good, with who cast them.
    pub fn unit_curses(&self, unit: hecs::Entity) -> Vec<(crate::rules::SpellId, PlayerId)> {
        self.ecs
            .get::<&Cursed>(unit)
            .map(|c| {
                c.0.iter()
                    .map(|c| (c.curse.spell, c.curse.caster))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn unit_enchantments(&self, unit: hecs::Entity) -> Vec<(crate::rules::SpellId, PlayerId)> {
        crate::spell::instance::Spells::new(self.ecs).unit_enchantments(unit)
    }

    pub fn unit_has_heroism(&self, unit: hecs::Entity) -> bool {
        self.unit_enchantments(unit)
            .iter()
            .any(|&(spell, _)| self.content.rules.spells.get(spell).has_hook(HEROISM))
    }

    /// The original's battle ignores Warlord, Crusade and xp under Heroism (B9); we use one level.
    pub fn unit_level(&self, unit: hecs::Entity) -> usize {
        if self.unit_level_path(unit).is_none() || self.unit_experience_ended(unit) {
            return 0;
        }
        self.level_with(unit, self.unit_has_heroism(unit))
    }

    fn level_with(&self, unit: hecs::Entity, heroism: bool) -> usize {
        let Some(path) = self.unit_level_path(unit) else {
            return 0;
        };
        let mut level = self.unit_xp_level(unit);
        let lifted = self.content.rules.config.renown.heroism_level;
        if level < lifted && heroism {
            level = lifted;
        }
        if let Some(owner) = self.unit_owner(unit) {
            if let Some(m) = self.wizard(owner) {
                level +=
                    usize::try_from(m.stat(&self.content.rules, crate::rules::Stat::UnitLevels, 0))
                        .unwrap_or(0);
            } else {
                let rules = &self.content.rules;
                let retorts = rules
                    .battle
                    .options
                    .neutral_retorts
                    .iter()
                    .copied()
                    .collect();
                let stat = crate::rules::Stat::UnitLevels;
                let facts = Default::default();
                let more = crate::wizard::retort::stat_with(
                    rules,
                    &retorts,
                    &Default::default(),
                    stat,
                    0,
                    &facts,
                );
                level += usize::try_from(more).unwrap_or(0);
            }
            let normal = self
                .unit_def(unit)
                .is_some_and(|d| d.kind.is_normal() || d.kind == crate::rules::UnitKind::Hero);
            if normal
                && self.has_global_effect(
                    owner,
                    crate::spell::global_enchantment::GlobalEffect::Crusade,
                )
                && !self.unit_is_undead(unit)
            {
                level += self.content.rules.config.spell_effects.crusade_levels;
            }
        }
        level.min(path.level_count().saturating_sub(1))
    }

    pub fn heroism_modifiers(&self, unit: hecs::Entity) -> Vec<Modifier> {
        let (from, to) = (self.level_with(unit, false), self.level_with(unit, true));
        let mut mods = self.level_modifiers(unit, from + 1..to + 1);
        if let Ok(hero) = self.ecs.get::<&crate::hero::Hero>(unit) {
            let magic = crate::battle::world::ranged_kind_of(
                &self.abilities_shared(unit),
                &self.content.rules,
            );
            let formulas = &self.content.rules;
            let before = hero.abilities.modifiers(formulas, from, magic);
            for m in hero.abilities.modifiers(formulas, to, magic) {
                let had = before
                    .iter()
                    .find(|b| b.stat == m.stat)
                    .map_or(HalfInt::ZERO, |b| b.value);
                if m.value != had {
                    mods.push(Modifier::amount(m.stat, m.op, m.value - had, m.source));
                }
            }
        }
        mods
    }

    fn level_modifiers(&self, unit: hecs::Entity, levels: std::ops::Range<usize>) -> Vec<Modifier> {
        self.unit_def(unit)
            .zip(self.unit_level_path(unit))
            .map(|(def, path)| path.modifiers(def, levels))
            .unwrap_or_default()
    }

    pub(crate) fn modifiers_shared(&self, unit: hecs::Entity) -> std::rc::Rc<Vec<Modifier>> {
        if let Some(kept) = kept::modifiers(self.ecs, unit) {
            if kept::checking() {
                assert_eq!(
                    *kept,
                    self.compute_modifiers(unit),
                    "kept modifiers of {unit:?}"
                );
            }
            return kept;
        }
        let mods = std::rc::Rc::new(self.compute_modifiers(unit));
        kept::keep_modifiers(self.ecs, unit, &mods);
        mods
    }

    pub fn own_modifiers(&self, unit: hecs::Entity) -> Vec<Modifier> {
        if self.unit_def(unit).is_none() {
            return Vec::new();
        }
        let mut mods = self.ability_modifiers(&self.abilities_shared(unit));
        mods.extend(self.spell_modifiers(unit));
        mods.extend(self.items().modifiers(unit));
        mods.extend(self.temp_modifiers(unit));
        mods.extend(self.shape_modifiers(unit));
        mods
    }

    /// What a hero has from its wizard's skill and powers.
    fn shape_modifiers(&self, unit: hecs::Entity) -> Vec<Modifier> {
        self.ecs.get::<&crate::hero::Hero>(unit).map_or_else(
            |_| Vec::new(),
            |h| {
                h.shape
                    .stats
                    .iter()
                    .map(|&(stat, n)| {
                        Modifier::amount(stat, ModOp::Add, HalfInt::from_int(n), Source::Hero)
                    })
                    .collect()
            },
        )
    }

    fn spell_modifiers(&self, unit: hecs::Entity) -> Vec<Modifier> {
        let rules = &self.content.rules;
        let lasting = crate::spell::instance::Spells::new(self.ecs)
            .unit_enchantments(unit)
            .into_iter()
            .map(|(spell, _)| spell);
        let mut mods = Vec::new();
        for spell in lasting.chain(self.items().spells(unit)) {
            if self.unit_spell_superseded(unit, spell) {
                continue;
            }
            let def = rules.spells.get(spell);
            let mut found = passive_modifiers(&def.effects, Source::Spell(spell));
            let kind = self.unit_def(unit).map(|d| d.kind);
            found.extend(def.unit_modifiers(spell, self.unit_level(unit), kind));
            found.extend(def.map_modifiers(spell, self.unit_level(unit)));
            if def.thrown_to_melee_percent != 0 {
                for stat in [Stat::Thrown, Stat::ThrownSecond] {
                    let had = self
                        .unit_def(unit)
                        .and_then(|d| d.stats.get(&stat))
                        .map_or(0, |v| v.floor());
                    if had > 0 {
                        let moved = had * def.thrown_to_melee_percent / 100;
                        for (to, op, n) in [(Stat::Melee, ModOp::Add, moved), (stat, ModOp::Set, 1)]
                        {
                            let n = HalfInt::from_int(n);
                            found.push(Modifier::amount(to, op, n, Source::Spell(spell)));
                        }
                    }
                }
            }
            if def.arms_only {
                let melee = self
                    .unit_def(unit)
                    .and_then(|d| d.stats.get(&Stat::Melee))
                    .is_some_and(|v| v.floor() > 0);
                let abilities = self.abilities_shared(unit);
                let shot = f4x_def::rules::weapon::drawn_shot_of(&abilities, rules);
                let throws = f4x_def::rules::weapon::only_throws(&abilities, rules);
                def.fit_to_arms(&mut found, melee, shot, throws);
            }
            match f4x_def::rules::unit_effect::UnitEffect::of(def) {
                Some(f4x_def::rules::unit_effect::UnitEffect::LandLinking) => {
                    self.creature_bonuses(unit, spell, &mut found);
                }
                Some(f4x_def::rules::unit_effect::UnitEffect::FocusMagic) => {
                    self.focus_bonuses(unit, spell, &mut found);
                }
                Some(f4x_def::rules::unit_effect::UnitEffect::HolyArmor) => {
                    let defense = self
                        .unit_def(unit)
                        .and_then(|d| d.stats.get(&Stat::Defense))
                        .map_or(0, |v| v.floor());
                    found.extend(holy_armor_bonus(&self.content.rules, spell, defense));
                }
                Some(f4x_def::rules::unit_effect::UnitEffect::ShadowStrike) => {
                    let melee = self
                        .unit_def(unit)
                        .and_then(|d| d.stats.get(&Stat::Melee))
                        .map_or(0, |v| v.floor());
                    found.push(Modifier::new(
                        Stat::Thrown,
                        ModOp::Add,
                        1 + melee / 3,
                        Source::Spell(spell),
                    ));
                }
                _ => {}
            }
            mods.extend(found);
        }
        mods
    }

    fn creature_bonuses(&self, unit: hecs::Entity, spell: SpellId, mods: &mut Vec<Modifier>) {
        let rules = &self.content.rules;
        let creature = self
            .unit_def(unit)
            .is_some_and(|d| d.kind == UnitKind::Summoned)
            || self.unit_counts_as_undead(unit)
            || self.unit_is_mutated(unit);
        if !creature {
            return;
        }
        let breath = f4x_def::rules::weapon::has_breath(&self.abilities_shared(unit), rules);
        for r in &rules.spells.get(spell).effects {
            if let (
                Condition::KindIs(_),
                Effect::Modify {
                    stat, op, value, ..
                },
            ) = (&r.condition, &r.effect)
            {
                if *stat != Stat::Ranged || breath {
                    mods.push(Modifier::amount(*stat, *op, *value, Source::Spell(spell)));
                }
            }
        }
    }

    fn focus_bonuses(&self, unit: hecs::Entity, spell: SpellId, mods: &mut Vec<Modifier>) {
        let rules = &self.content.rules;
        let numbers = rules.config.spell_effects.focus_magic;
        let Some(def) = self.unit_def(unit) else {
            return;
        };
        let value = |stat| def.stats.get(&stat).map_or(0, |v| v.floor());
        let mut add = |stat, amount: i32| {
            if amount > 0 {
                mods.push(Modifier::new(
                    stat,
                    ModOp::Add,
                    amount,
                    Source::Spell(spell),
                ));
            }
        };
        let mut turned_thrown = false;
        if f4x_def::rules::weapon::has_magic_or_breath(&def.abilities, rules) {
            add(Stat::Ranged, numbers.ranged);
        } else {
            let turned = f4x_def::rules::weapon::focus_turns_thrown(&def.abilities, rules);
            let made = if turned {
                numbers.least.max(value(Stat::Thrown))
            } else {
                numbers.least
            };
            add(Stat::Ranged, made - value(Stat::Ranged));
            turned_thrown = turned;
            if value(Stat::Ammo) == 0 {
                add(Stat::Ammo, numbers.ammo);
            }
        }
        if turned_thrown {
            for stat in [Stat::Thrown, Stat::ThrownSecond] {
                mods.push(Modifier::new(stat, ModOp::Set, 0, Source::Spell(spell)));
            }
        }
    }

    fn compute_modifiers(&self, unit: hecs::Entity) -> Vec<Modifier> {
        if self.unit_def(unit).is_none() {
            return Vec::new();
        }
        let nature = self.nature(unit);
        let mut mods = self.ability_modifiers(&nature.abilities);
        let level = self.unit_level(unit);
        if let Ok(hero) = self.ecs.get::<&crate::hero::Hero>(unit) {
            let magic =
                crate::battle::world::ranged_kind_of(&nature.abilities, &self.content.rules);
            mods.extend(hero.abilities.modifiers(&self.content.rules, level, magic));
        }
        mods.extend(self.level_modifiers(unit, 0..level + 1));
        mods.extend(self.spell_modifiers(unit));
        mods.extend(self.items().modifiers(unit));
        mods.extend(self.temp_modifiers(unit));
        mods.extend(nature.global.iter().cloned());
        mods.extend(self.shape_modifiers(unit));
        mods
    }

    pub fn unit_cast(&self, unit: hecs::Entity) -> Option<f4x_def::rules::UnitCast> {
        let shaped = self
            .ecs
            .get::<&crate::hero::Hero>(unit)
            .ok()
            .and_then(|h| h.shape.cast)
            .map(|(spell, charges)| f4x_def::rules::UnitCast {
                spell,
                charges,
                recharge: 0,
            });
        let mut cast = match self.unit_def(unit)?.cast.or(shaped) {
            Some(own) => own,
            None => f4x_def::rules::UnitCast {
                spell: self.temp_cast(unit)?,
                charges: 0,
                recharge: 0,
            },
        };
        let charges = compute(
            Stat::Charges,
            cast.charges as i32,
            &self.modifiers_shared(unit),
        );
        cast.charges = charges.max(0) as u32;
        if self.unit_counts_as_undead(unit) {
            let other = self.content.rules.spells.try_get(cast.spell);
            cast.spell = other.and_then(|d| d.undead_cast).unwrap_or(cast.spell);
        }
        Some(cast)
    }

    pub fn unit_stat(&self, unit: hecs::Entity, stat: Stat) -> i32 {
        if stat == Stat::Moves {
            return self.unit_moves(unit).floor();
        }
        let base = self
            .unit_def(unit)
            .and_then(|d| d.stats.get(&stat).map(|v| v.floor()))
            .unwrap_or(0);
        let mods = self.modifiers_shared(unit);
        let value = if matches!(stat, Stat::Thrown | Stat::ThrownSecond | Stat::Gaze) {
            compute(stat, base, &thrown_modifiers(stat, base, &mods))
        } else {
            compute(stat, base, &mods)
        };
        let value = if stat == Stat::MaxHp {
            let figures = self.unit_stat(unit, Stat::Figures);
            value + crate::rules::shared_hits(&mods, figures)
        } else {
            value
        };
        if stat == Stat::MaxHp
            && self.unit_owner(unit).is_some_and(|o| {
                self.has_global_effect(
                    o,
                    crate::spell::global_enchantment::GlobalEffect::CharmOfLife,
                )
            })
        {
            return f4x_def::rules::global_effect::charm_of_life_hits(
                value,
                self.content
                    .rules
                    .config
                    .spell_effects
                    .charm_of_life_percent,
            );
        }
        value
    }

    pub fn unit_moves(&self, unit: hecs::Entity) -> HalfInt {
        let base = self
            .unit_def(unit)
            .and_then(|d| d.stats.get(&Stat::Moves).copied())
            .unwrap_or(HalfInt::ZERO);
        compute_half(Stat::Moves, base, &self.modifiers_shared(unit))
    }

    pub fn unit_max_moves(&self, unit: hecs::Entity) -> HalfInt {
        let on_map = (self.abilities_shared(unit).iter())
            .filter_map(|a| {
                self.content
                    .rules
                    .abilities
                    .try_get(f4x_def::rules::Id::new(a.num()))
            })
            .fold(HalfInt::ZERO, |sum, def| sum + def.map_moves);
        let moves = self.unit_moves(unit).max(HalfInt::ZERO) + on_map;
        // Wind Mastery: our rule.
        if self.is_ship_or_flier(unit) {
            if let Some(owner) = self.unit_owner(unit) {
                if self.has_global_effect(
                    owner,
                    crate::spell::global_enchantment::GlobalEffect::WindMastery,
                ) {
                    return moves.percent(
                        self.content
                            .rules
                            .config
                            .spell_effects
                            .wind_mastery_own_percent,
                    );
                }
                if self
                    .any_global_effect(crate::spell::global_enchantment::GlobalEffect::WindMastery)
                {
                    return moves.percent(
                        self.content
                            .rules
                            .config
                            .spell_effects
                            .wind_mastery_other_percent,
                    );
                }
            }
        }
        moves
    }

    pub fn is_ship_or_flier(&self, unit: hecs::Entity) -> bool {
        use crate::rules::MovementType;
        self.unit_def(unit)
            .is_some_and(|d| matches!(d.movement, MovementType::Sailing | MovementType::Flying))
            || self.unit_stat(unit, Stat::Transport) > 0
            || self.unit_has_flag(unit, UnitFlag::Flies)
    }

    pub fn unit_moves_left(&self, unit: hecs::Entity) -> HalfInt {
        self.ecs
            .get::<&MovesLeft>(unit)
            .map_or(HalfInt::ZERO, |m| m.0)
    }

    /// `Update_Scouted_And_Contacted`.
    pub fn unit_sight(&self, unit: hecs::Entity) -> HalfInt {
        let base = self
            .unit_def(unit)
            .and_then(|d| d.stats.get(&Stat::Sight).copied())
            .unwrap_or(HalfInt::ZERO);
        let mods = if self.content.rules.sight_unmodified {
            std::rc::Rc::new(Vec::new())
        } else {
            self.modifiers_shared(unit)
        };
        let sight = compute_half(Stat::Sight, base, &mods).max(crate::map::fog::sight_for(1));
        if kept::checking() && self.content.rules.sight_unmodified {
            let full = compute_half(Stat::Sight, base, &self.modifiers_shared(unit))
                .max(crate::map::fog::sight_for(1));
            assert_eq!(
                sight, full,
                "a sight no row of the content changes was changed"
            );
        }
        let flier_sight = crate::map::fog::sight_for(2);
        if sight >= flier_sight {
            return sight;
        }
        let flies = self
            .unit_def(unit)
            .is_some_and(|d| d.movement == crate::rules::MovementType::Flying)
            || (self.unit_def(unit).is_some() && {
                let flags = self.flags_of(&self.abilities_shared(unit));
                flags.contains(UnitFlag::Flies) || flags.contains(UnitFlag::WindWalking)
            });
        if flies {
            sight.max(flier_sight)
        } else {
            sight
        }
    }

    pub fn unit_experience(&self, unit: hecs::Entity) -> u32 {
        self.ecs.get::<&Experience>(unit).map_or(0, |x| x.0)
    }

    pub fn unit_hits(&self, unit: hecs::Entity) -> (u32, u32) {
        let max = (self.unit_stat(unit, Stat::MaxHp).max(0)
            * self.unit_stat(unit, Stat::Figures).max(0)) as u32;
        let hurt = self.ecs.get::<&Hurt>(unit).map_or(0, |h| h.0);
        (max.saturating_sub(hurt), max)
    }

    pub fn unit_mobility(&self, unit: hecs::Entity) -> f32 {
        let Some(def) = self.unit_def(unit) else {
            return 0.0;
        };
        mobility::unit_mobility(
            self.unit_stat(unit, Stat::Moves),
            def.movement,
            |a| self.unit_has_ability(unit, a),
            &self.content.rules.config.abilities,
        )
    }

    pub fn party_mobility(&self, units: &[hecs::Entity]) -> f32 {
        let members: Vec<(f32, i32)> = units
            .iter()
            .map(|&u| (self.unit_mobility(u), self.unit_stat(u, Stat::Moves)))
            .collect();
        let carried = units.iter().any(|&u| {
            mobility::carries_stack(
                |a| self.unit_has_ability(u, a),
                &self.content.rules.config.abilities,
            )
        });
        let flying = self.content.rules.config.abilities.flying_movement_pct as f32 / 100.0;
        mobility::party_mobility(&members, carried, flying)
    }

    pub fn unit_power(&self, unit: hecs::Entity) -> f32 {
        if let Some(kept) = kept::power(self.ecs, unit) {
            if kept::checking() {
                assert_eq!(kept, self.compute_power(unit), "kept power of {unit:?}");
            }
            return kept;
        }
        let power = self.compute_power(unit);
        kept::keep_power(self.ecs, unit, power);
        power
    }

    fn compute_power(&self, unit: hecs::Entity) -> f32 {
        let Some(def) = self.unit_def(unit) else {
            return 0.0;
        };
        let rules = &self.content.rules;
        let (items, spells, curses) = self.carried(unit);
        rules.unit_worth(def, self.unit_level(unit))
            * rules.estimate.carried_factor(items, spells, curses)
    }

    fn carried(&self, unit: hecs::Entity) -> (usize, usize, usize) {
        let items = crate::item::ItemView::new(self.ecs, self.content)
            .hero_items(unit)
            .iter()
            .count();
        let owner = self.unit_owner(unit);
        let (mut spells, mut curses) = (0, 0);
        for (spell, caster) in self.unit_enchantments(unit) {
            if self.content.rules.spells.get(spell).has_hook(HEROISM) {
                continue;
            }
            if Some(caster) == owner {
                spells += 1;
            } else {
                curses += 1;
            }
        }
        (items, spells, curses)
    }

    pub fn unit_power_with_spell(&self, unit: hecs::Entity, spell: crate::rules::SpellId) -> f32 {
        let now = self.unit_power(unit);
        let Some(def) = self.unit_def(unit) else {
            return now;
        };
        let rules = &self.content.rules;
        let spell_def = rules.spells.get(spell);
        if spell_def.has_hook(HEROISM) {
            let level = self.unit_level(unit);
            let lifted = self.level_with(unit, true);
            return match (
                rules.combat_rating(def, level),
                rules.combat_rating(def, lifted),
            ) {
                (Some(now_rated), Some(lifted_rated)) if lifted > level && now_rated > 0.0 => {
                    now * lifted_rated / now_rated
                }
                _ => now,
            };
        }
        if self
            .unit_enchantments(unit)
            .iter()
            .any(|&(on, _)| on == spell)
        {
            return now;
        }
        let grants_only_what_it_has = spell_def.effects.iter().all(|r| {
            matches!(r.effect, f4x_def::rules::effects::Effect::GrantAbility(a)
                if self.unit_has_ability(unit, a))
        });
        if !spell_def.effects.is_empty() && grants_only_what_it_has {
            return now;
        }
        let (items, spells, curses) = self.carried(unit);
        let before = rules.estimate.carried_factor(items, spells, curses);
        if before <= 0.0 {
            return now;
        }
        now * rules.estimate.carried_factor(items, spells + 1, curses) / before
    }

    pub fn square_counts(&self) -> crate::fast::FastMap<Position, usize> {
        match self.occupancy {
            Some(index) => index.counts(self.ecs),
            None => occupancy::scan_counts(self.ecs),
        }
    }

    pub fn units_at(&self, pos: Position) -> Vec<hecs::Entity> {
        match self.occupancy {
            Some(index) => index.units_on(self.ecs, pos),
            None => {
                let mut out: Vec<_> = self
                    .ecs
                    .query::<(hecs::Entity, (&Unit, &Position))>()
                    .iter()
                    .filter(|(_, (_, p))| **p == pos)
                    .map(|(e, _)| e)
                    .collect();
                self.sort_by_serial(&mut out);
                out
            }
        }
    }

    pub fn unsorted_units(&self) -> Vec<hecs::Entity> {
        self.ecs
            .query::<(hecs::Entity, &Unit)>()
            .iter()
            .map(|(e, _)| e)
            .collect()
    }

    pub fn all_units(&self) -> Vec<hecs::Entity> {
        let mut out: Vec<_> = self
            .ecs
            .query::<(hecs::Entity, &Unit)>()
            .iter()
            .map(|(e, _)| e)
            .collect();
        self.sort_by_serial(&mut out);
        out
    }

    fn pays_upkeep(&self, unit: hecs::Entity) -> bool {
        self.unit_owner(unit) != Some(crate::player::MONSTERS)
    }

    pub fn unit_food(&self, unit: hecs::Entity) -> HalfInt {
        if self.unit_is_undead(unit) || self.unit_is_unpaid(unit) || !self.pays_upkeep(unit) {
            return HalfInt::ZERO;
        }
        self.unit_def(unit).map_or(HalfInt::ZERO, |d| d.upkeep.food)
    }

    pub fn food_of(&self, units: &[hecs::Entity]) -> HalfInt {
        units.iter().map(|&u| self.unit_food(u)).sum()
    }

    pub fn unit_is_hiding(&self, unit: hecs::Entity) -> bool {
        self.ecs.get::<&Hiding>(unit).is_ok()
    }

    pub fn unit_is_unpaid(&self, unit: hecs::Entity) -> bool {
        self.ecs.get::<&Unpaid>(unit).is_ok()
    }

    pub fn unit_gold_upkeep(&self, unit: hecs::Entity) -> HalfInt {
        let Some(def) = self.unit_def(unit) else {
            return HalfInt::ZERO;
        };
        if self.unit_is_undead(unit)
            || self.unit_is_unpaid(unit)
            || !self.pays_upkeep(unit)
            || self.unit_is_sanctified(unit)
        {
            return HalfInt::ZERO;
        }
        let gold = match def.kind {
            UnitKind::Normal | UnitKind::Construct | UnitKind::Ship => def.upkeep.gold,
            UnitKind::Hero if !self.unit_has_flag(unit, UnitFlag::Noble) => def.upkeep.gold,
            _ => HalfInt::ZERO,
        };
        let cut = self
            .unit_owner(unit)
            .and_then(|o| crate::player::component::<crate::player::Bonus>(self.ecs, o))
            .map_or(100, |b| b.unit_upkeep);
        crate::player::Bonus::of_half(cut, gold)
    }

    fn army(&self, player: PlayerId) -> Option<hecs::Ref<'a, ledger::ArmyLedger>> {
        let entity = crate::player::find_entity(self.ecs, player)?;
        self.ecs.get::<&ledger::ArmyLedger>(entity).ok()
    }

    pub fn player_units(&self, player: PlayerId) -> Vec<hecs::Entity> {
        self.army(player)
            .map_or_else(Vec::new, |army| army.living().collect())
    }

    pub fn player_unit(&self, player: PlayerId, serial: Serial) -> Option<hecs::Entity> {
        self.army(player)?.unit(serial)
    }

    pub fn departed_units(&self, player: PlayerId) -> Vec<ledger::DepartedUnit> {
        self.army(player)
            .map_or_else(Vec::new, |army| army.departed().to_vec())
    }

    pub fn player_unit_count(&self, player: PlayerId) -> usize {
        self.army(player).map_or(0, |army| army.len())
    }

    pub fn is_garrison(&self, unit: hecs::Entity) -> bool {
        self.unit_def(unit)
            .is_some_and(|d| d.kind.is_normal() || d.kind == UnitKind::Hero)
    }
}

pub(crate) fn spawn(
    ecs: &mut hecs::World,
    content: &Content,
    serial: Serial,
    owner: hecs::Entity,
    pos: Position,
    unit: UnitId,
) -> hecs::Entity {
    let e = ecs.spawn((
        serial,
        Unit(unit),
        Owner(owner),
        pos,
        Hurt(0),
        Experience(0),
    ));
    let moves = UnitView::new(ecs, content).unit_max_moves(e);
    crate::world::put_in(ecs, e, MovesLeft(moves));
    ledger::enlist(ecs, e);
    e
}

pub(crate) fn strip_body(ecs: &mut hecs::World, entity: hecs::Entity) {
    use crate::world::strip_in;
    strip_in::<Unit>(ecs, entity);
    strip_in::<Owner>(ecs, entity);
    strip_in::<Position>(ecs, entity);
    strip_in::<Hurt>(ecs, entity);
    strip_in::<crate::item::entity::ItemSlots>(ecs, entity);
    strip_in::<MovesLeft>(ecs, entity);
    strip_in::<Unpaid>(ecs, entity);
    strip_in::<Hiding>(ecs, entity);
    strip_in::<WeaponQuality>(ecs, entity);
    strip_in::<TrainedRace>(ecs, entity);
    strip_in::<Standby>(ecs, entity);
    strip_in::<PatrolSeen>(ecs, entity);
    strip_in::<crate::spell::temp_effect::TempEffects>(ecs, entity);
    strip_in::<undead::Undead>(ecs, entity);
    strip_in::<stasis::Stasis>(ecs, entity);
    strip_in::<Cursed>(ecs, entity);
    strip_in::<transport::Aboard>(ecs, entity);
    strip_in::<transport::Marooned>(ecs, entity);
    strip_in::<transport::Bridge>(ecs, entity);
}

impl World {
    pub fn units(&self) -> UnitView<'_> {
        UnitView::new(&self.ecs, &self.content).with_occupancy(&self.occupancy)
    }

    /// # Panics
    ///
    /// For a player that is not in the game.
    #[expect(clippy::expect_used, reason = "whoever makes a unit has its player")]
    pub fn spawn_unit(&mut self, owner: PlayerId, pos: Position, unit: UnitId) -> hecs::Entity {
        let serial = self.take_serial();
        let player = self
            .player_entity(owner)
            .expect("a unit is spawned for a player that exists");
        let e = spawn(&mut self.ecs, &self.content, serial, player, pos, unit);
        self.occupancy.moved(e, None, pos, &self.ecs);
        self.watch_tile(pos);
        let sight = self.units().unit_sight(e);
        if owner != crate::player::MONSTERS {
            self.explore(owner, pos, sight);
        }
        e
    }

    pub(crate) fn spawn_guard(&mut self, at: Position, kind: UnitId) -> hecs::Entity {
        let guard = self.spawn_unit(crate::player::MONSTERS, at, kind);
        self.put(guard, Hiding);
        guard
    }

    pub fn dismiss_unit(&mut self, unit: hecs::Entity) -> Vec<Event> {
        let Some(owner) = self.units().unit_owner(unit) else {
            return Vec::new();
        };
        let Some(def) = self.units().unit_def(unit) else {
            return Vec::new();
        };
        if def.kind == crate::rules::UnitKind::Hero {
            self.pass_items(unit, owner);
        }
        self.remove_unit(unit, crate::hero::Fate::Released);
        vec![Event::UnitsDisbanded {
            player: owner,
            units: 1,
        }]
    }
}

fn holy_armor_bonus(rules: &crate::rules::Rules, spell: SpellId, defense: i32) -> Option<Modifier> {
    let (low, bonus) = rules.battle.changes.holy_armor?;
    (defense <= low).then(|| Modifier::new(Stat::Defense, ModOp::Add, bonus, Source::Spell(spell)))
}
