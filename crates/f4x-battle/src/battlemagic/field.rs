//! The battlefield enchantments.

use f4x_def::half_int::HalfInt;
use f4x_def::rules::attack_nature::AttackNature;
use f4x_def::rules::battle_number::{LightningRules, TwoHurricanes};
use f4x_def::rules::damage_type::{DamageType, DamageTypes, RangedKind};
use f4x_def::rules::effects::DamageTraits;
use f4x_def::rules::global_effect::GlobalEffect;
use f4x_def::rules::realm::Realm;
use f4x_def::rules::unit_effect::UnitEffect;
use f4x_def::rules::unit_flag::{UnitFlag, UnitFlags};
use f4x_def::rules::{MovementType, SpellDef, SpellId, UnitKind};
use rand::{Rng, RngExt};

use crate::attack::{unblockable, Damage};
use crate::battle::{Battle, BattleEvent};
use crate::map::{self, Pos};
use crate::side::Side;
use crate::unit::UnitNow;
use crate::unit::{BattleUnit, Confusion, FieldBonus};

pub use f4x_def::rules::hook_name::BATTLEFIELD;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize, strum::EnumIter,
)]
pub enum Field {
    TrueLight,
    Darkness,
    WarpReality,
    BlackPrayer,
    Wrack,
    MetalFires,
    BlazingMarch,
    Prayer,
    HighPrayer,
    Terror,
    CallLightning,
    MassInvisibility,
    Entangle,
    ManaLeak,
    Blur,
    GateOfHades,
    SupremeLight,
    LightningStorm,
    Rally,
    Breakthrough,
    BeatOfSwiftness,
    TemporalTwist,
    Hurricane,
    FreezingRain,
    TabulaRasa,
    DeathReckoning,
    /// Sickness among the side that has it.
    Plague,
    /// Shadow in the eyes of the other side.
    Gloom,
    Snowstorm,
}

impl Field {
    pub const NAMES: &[&'static str] = &[
        "true_light",
        "darkness",
        "warp_reality",
        "black_prayer",
        "wrack",
        "metal_fires",
        "blazing_march",
        "prayer",
        "high_prayer",
        "terror",
        "call_lightning",
        "mass_invisibility",
        "entangle",
        "mana_leak",
        "blur",
        "gate_of_hades",
        "supreme_light",
        "lightning_storm",
        "rally",
        "breakthrough",
        "beat_of_swiftness",
        "temporal_twist",
        "hurricane",
        "freezing_rain",
        "snowstorm",
        "tabula_rasa",
        "death_reckoning",
        "plague",
        "gloom",
    ];

    pub fn name(self) -> &'static str {
        match self {
            Field::TrueLight => "true_light",
            Field::Darkness => "darkness",
            Field::WarpReality => "warp_reality",
            Field::BlackPrayer => "black_prayer",
            Field::Wrack => "wrack",
            Field::MetalFires => "metal_fires",
            Field::BlazingMarch => "blazing_march",
            Field::Prayer => "prayer",
            Field::HighPrayer => "high_prayer",
            Field::Terror => "terror",
            Field::CallLightning => "call_lightning",
            Field::MassInvisibility => "mass_invisibility",
            Field::Entangle => "entangle",
            Field::ManaLeak => "mana_leak",
            Field::Blur => "blur",
            Field::GateOfHades => "gate_of_hades",
            Field::SupremeLight => "supreme_light",
            Field::LightningStorm => "lightning_storm",
            Field::Rally => "rally",
            Field::Breakthrough => "breakthrough",
            Field::BeatOfSwiftness => "beat_of_swiftness",
            Field::TemporalTwist => "temporal_twist",
            Field::Hurricane => "hurricane",
            Field::FreezingRain => "freezing_rain",
            Field::Snowstorm => "snowstorm",
            Field::TabulaRasa => "tabula_rasa",
            Field::DeathReckoning => "death_reckoning",
            Field::Plague => "plague",
            Field::Gloom => "gloom",
        }
    }

    pub fn named(name: &str) -> Option<Field> {
        match name {
            "true_light" => Some(Field::TrueLight),
            "darkness" => Some(Field::Darkness),
            "warp_reality" => Some(Field::WarpReality),
            "black_prayer" => Some(Field::BlackPrayer),
            "wrack" => Some(Field::Wrack),
            "metal_fires" => Some(Field::MetalFires),
            "blazing_march" => Some(Field::BlazingMarch),
            "prayer" => Some(Field::Prayer),
            "high_prayer" => Some(Field::HighPrayer),
            "terror" => Some(Field::Terror),
            "call_lightning" => Some(Field::CallLightning),
            "mass_invisibility" => Some(Field::MassInvisibility),
            "entangle" => Some(Field::Entangle),
            "mana_leak" => Some(Field::ManaLeak),
            "blur" => Some(Field::Blur),
            "gate_of_hades" => Some(Field::GateOfHades),
            "supreme_light" => Some(Field::SupremeLight),
            "lightning_storm" => Some(Field::LightningStorm),
            "rally" => Some(Field::Rally),
            "breakthrough" => Some(Field::Breakthrough),
            "beat_of_swiftness" => Some(Field::BeatOfSwiftness),
            "temporal_twist" => Some(Field::TemporalTwist),
            "hurricane" => Some(Field::Hurricane),
            "freezing_rain" => Some(Field::FreezingRain),
            "snowstorm" => Some(Field::Snowstorm),
            "tabula_rasa" => Some(Field::TabulaRasa),
            "death_reckoning" => Some(Field::DeathReckoning),
            "plague" => Some(Field::Plague),
            "gloom" => Some(Field::Gloom),
            _ => None,
        }
    }

    pub fn of(def: &SpellDef) -> Option<Field> {
        Field::named(def.hook_args(BATTLEFIELD)?.first()?)
    }
}

impl Battle {
    pub fn has_field(&self, side: Side, field: Field) -> bool {
        self.fields[side.index()].iter().any(|&(f, _)| f == field)
    }

    pub fn spares(&self, u: &BattleUnit, spell: SpellId) -> bool {
        let types = self.content.rules.spells.get(spell).harmful_types(
            self.death_immunity_exceptions,
            self.magic_immunity_exceptions,
        );
        u.is_immune_to_set(types, &self.content.rules)
    }

    pub fn field_spares(&self, u: &BattleUnit, field: Field) -> bool {
        let spells = &self.content.rules.spells;
        spells
            .iter()
            .map(|(id, _)| id)
            .chain(spells.off_nums().map(f4x_def::rules::SpellId::new))
            .filter(|&id| {
                spells
                    .try_get(id)
                    .is_some_and(|d| Field::of(d) == Some(field))
            })
            .any(|id| self.spares(u, id))
    }

    /// By its own ability, or as a regular unit under its side's Breakthrough.
    pub fn crushes_walls(&self, u: &BattleUnit) -> bool {
        u.crushes_walls()
            || self.has_field(u.side, Field::Breakthrough)
                && u.unit_id.is_some_and(|id| {
                    self.content.rules.units.get(id).kind == f4x_def::rules::UnitKind::Normal
                })
    }

    /// Whether a unit of the side has an ability that `of` holds for.
    pub(crate) fn side_has(
        &self,
        side: Side,
        of: impl Fn(&f4x_def::rules::AbilityDef) -> bool,
    ) -> bool {
        self.units
            .iter()
            .filter(|u| u.side == side && u.is_active())
            .any(|u| {
                u.abilities
                    .iter()
                    .any(|&a| self.content.rules.abilities.try_get(a).is_some_and(&of))
            })
    }

    /// What a side's units have as the battle begins: the grants of one to all, and a whole bearer.
    pub fn ready_side(&mut self, side: Side) {
        let rules = self.content.clone();
        let abilities = &rules.rules.abilities;
        let of_side: Vec<usize> = self
            .units
            .iter()
            .filter(|u| u.side == side)
            .map(|u| u.id)
            .collect();
        let brought: Vec<_> = of_side
            .iter()
            .flat_map(|&i| self.units[i].abilities.clone())
            .filter_map(|a| abilities.try_get(a))
            .collect();
        let shared: Vec<_> = brought.iter().flat_map(|d| d.side_grants.clone()).collect();
        let cursed: Vec<_> = brought
            .iter()
            .flat_map(|d| d.enemy_grants.clone())
            .collect();
        for i in 0..self.units.len() {
            if self.units[i].side != side {
                for &a in &cursed {
                    self.units[i].confer(&rules.rules, a);
                }
            }
        }
        for i in of_side {
            let rotting = self.units[i]
                .abilities
                .iter()
                .any(|&a| abilities.try_get(a).is_some_and(|d| d.no_healing));
            if rotting {
                self.units[i].unhealable = true;
            }
            let whole = self.units[i]
                .abilities
                .iter()
                .any(|&a| abilities.try_get(a).is_some_and(|d| d.starts_whole));
            if whole {
                self.units[i].set_lost(0);
            }
            for &a in &shared {
                self.units[i].confer(&rules.rules, a);
            }
        }
    }

    /// The hit points a unit's own dark power takes as its turn begins.
    fn turn_wound(&mut self, id: usize) {
        let wounds: Vec<(u32, Option<u32>, bool)> = self.units[id]
            .abilities
            .iter()
            .filter_map(|&a| self.content.rules.abilities.try_get(a))
            .filter(|d| d.turn_wound > 0)
            .map(|d| (d.turn_wound, d.turn_wound_percent, d.turn_wound_drains))
            .collect();
        let (mut wound, mut drained) = (0, 0);
        for (points, percent, drains) in wounds {
            if percent.is_none_or(|p| self.roll(100) <= p) {
                wound += points;
                drained += if drains { points } else { 0 };
            }
        }
        if wound == 0 {
            return;
        }
        let u = &mut self.units[id];
        let mut state = u.defender_state(&self.content.rules, Default::default());
        crate::attack::unblockable(&mut state, wound as i32);
        u.set_from(&state);
        if drained > 0 {
            u.record(crate::attack::Damage {
                points: wound as i32,
                drained: drained as i32,
                ..Default::default()
            });
        }
    }

    pub fn has_field_either(&self, field: Field) -> bool {
        self.has_field(Side::Attacker, field) || self.has_field(Side::Defender, field)
    }

    pub fn fields(&self) -> impl Iterator<Item = (Side, Field, SpellId)> + '_ {
        [Side::Attacker, Side::Defender]
            .into_iter()
            .flat_map(|side| {
                self.fields[side.index()]
                    .iter()
                    .map(move |&(f, s)| (side, f, s))
            })
    }

    pub fn raise_field(&mut self, side: Side, field: Field, spell: SpellId) -> bool {
        if self.has_field(side, field) {
            return false;
        }
        self.fields[side.index()].push((field, spell));
        self.note_invisibility();
        true
    }

    pub fn take_down_field(&mut self, side: Side, field: Field) -> Option<SpellId> {
        let list = &mut self.fields[side.index()];
        let at = list.iter().position(|&(f, _)| f == field)?;
        let (_, spell) = list.remove(at);
        self.note_invisibility();
        Some(spell)
    }

    pub(crate) fn work_out_field_bonus(&self, u: &BattleUnit) -> FieldBonus {
        let mine = u.side;
        let auras = self.auras(mine);
        let fields = &self.rules().fields;
        let own = |f| self.has_field(mine, f);
        let theirs = |f| self.has_field(mine.other(), f);
        let mut b = FieldBonus::default();
        let human = |side: Side| self.wizards[side.index()].is_human;
        if let Some(harder) = self.rules().options.against_human {
            if human(mine.other()) && !human(mine) {
                b.add(harder, u.own_melee > 0, u.has_ranged_attack());
            }
        }
        if auras.lucky_star {
            b.add(fields.lucky_star, u.own_melee > 0, u.has_ranged_attack());
        }
        if !u.is_fantastic() && auras.jinx {
            b.add(fields.jinx, u.own_melee > 0, u.has_ranged_attack());
        }
        let kept = |side: Side, effect: GlobalEffect| {
            let spells = &self.content.rules.spells;
            (self.wizards[side.index()].globals.iter()).any(|&s| effect.is_in(spells.get(s)))
        };
        if auras.hero
            && !u.is_fantastic()
            && !u.is_hero(&self.content.rules)
            && kept(mine, GlobalEffect::JustCause)
        {
            b.add(fields.just_cause, u.own_melee > 0, u.has_ranged_attack());
        }
        if theirs(Field::Terror) && !self.field_spares(u, Field::Terror) {
            b.to_hit += fields.terror_to_hit;
        }
        let light = i32::from(
            self.has_field_either(Field::TrueLight) && !self.field_spares(u, Field::TrueLight),
        );
        let dark = i32::from(
            self.has_field_either(Field::Darkness) && !self.field_spares(u, Field::Darkness),
        );
        let born_of_death = u.realm == Some(Realm::Death)
            || (fields.darkness_knows_its_own
                && u.unit_id
                    .is_some_and(|d| self.content.rules.units.get(d).realm == Some(Realm::Death)));
        let swing = match u.realm {
            Some(Realm::Life) => light - dark,
            Some(Realm::Death) => dark - light,
            _ if born_of_death => dark,
            _ => 0,
        };
        let eternal_night = [Side::Attacker, Side::Defender]
            .into_iter()
            .any(|side| kept(side, GlobalEffect::EternalNight));
        if born_of_death && dark > 0 && eternal_night {
            b.add(
                fields.eternal_darkness,
                u.own_melee > 0,
                u.has_ranged_attack(),
            );
        }
        for _ in 0..swing.abs() {
            let step = swing.signum() * fields.light_and_darkness;
            b.melee += if step > 0 && u.own_melee <= 0 {
                0
            } else {
                step
            };
            b.ranged += if step > 0 && !u.has_ranged_attack() {
                0
            } else {
                step
            };
            b.defense += step;
            b.resistance += step;
        }
        if self.has_field_either(Field::WarpReality)
            && u.realm != Some(Realm::Chaos)
            && !self.field_spares(u, Field::WarpReality)
        {
            b.add(fields.warp_reality, true, true);
        }
        if theirs(Field::BlackPrayer) && !self.field_spares(u, Field::BlackPrayer) {
            b.add(fields.black_prayer, true, true);
        }
        if own(Field::HighPrayer) {
            b.add(fields.high_prayer, u.own_melee > 0, u.has_ranged_attack());
            if own(Field::Prayer) {
                b.add(
                    fields.prayer_with_high_prayer,
                    u.own_melee > 0,
                    u.has_ranged_attack(),
                );
            }
        } else if own(Field::Prayer) {
            b.add(fields.prayer, u.own_melee > 0, u.has_ranged_attack());
        }
        if own(Field::MetalFires)
            && !u.is_fantastic()
            && !u.enchantments.contains(&SpellId::new(93 /* flame_blade */))
        {
            let shoots = f4x_def::rules::weapon::drawn_shot_of(&u.abilities, &self.content.rules);
            b.add(fields.metal_fires, u.own_melee > 0, shoots);
            b.magical = true;
        }
        if own(Field::BlazingMarch) {
            let shoots = f4x_def::rules::weapon::drawn_shot_of(&u.abilities, &self.content.rules);
            b.add(fields.blazing_march, u.own_melee > 0, shoots);
            if f4x_def::rules::weapon::only_throws(&u.abilities, &self.content.rules) {
                b.thrown += fields.blazing_march.thrown;
            }
            b.magical = true;
        }
        // Highest level among standing units, never added up (`Update_Battlefield_Bonuses`, `COMBINIT.c`).
        let side = f4x_def::rules::side_bonus::SideBonus {
            holy: auras.holy,
            resist_all: auras.resist_all,
            leadership: auras.leadership,
        };
        let gain = side.gain(
            f4x_def::rules::side_bonus::Receiver {
                melee: u.own_melee > 0,
                ranged: u.has_ranged_attack(),
                magic_ranged: u.ranged_kind == RangedKind::Magic,
                led: !u.is_fantastic() && !u.undead,
            },
            fields.leadership_ranged_percent,
            self.content
                .rules
                .abilities
                .by_num(27 /* holy_bonus */)
                .map_or(0, |a| a.ranged_percent),
        );
        b.melee += gain.melee;
        b.ranged += gain.ranged;
        b.defense += gain.defense;
        b.resistance += gain.resistance;
        if self.lit_by_supreme_light(u) {
            let light = self.rules().fields.supreme_light;
            b.melee += if u.own_melee > 0 { light.melee } else { 0 };
            b.ranged += if u.has_ranged_attack() {
                light.ranged
            } else {
                0
            };
            b.defense +=
                (u.own_resistance + b.resistance).max(0) / light.resistance_per_defense.max(1);
        }
        if u.has_ranged_attack() {
            b.ranged += auras.beacon;
        }
        b.defense += auras.barrier;
        if u.is_fantastic() {
            let steps = auras.linker;
            let plus = self.rules().combat_die.plus_percent;
            b.to_hit += (steps + 1) / 2 * plus;
            b.to_block += steps / 2 * plus;
        }
        b.resistance -= self.sky.resistance_loss;
        if u.is_fantastic() && u.realm != Some(Realm::Death) {
            b.defense += self.sky.creature_bonus;
            b.resistance += self.sky.creature_bonus;
        }
        let (to_hit, to_block) = auras
            .side_skills
            .iter()
            .filter(|skill| u.has(skill.mark))
            .fold((0, 0), |(hit, block), s| {
                (hit.max(s.to_hit), block.max(s.to_block))
            });
        b.to_hit += to_hit;
        b.to_block += to_block;
        {
            let rules = &self.content.rules;
            let race = u.race();
            let horde = auras.hordes.iter().find(|h| Some(h.0) == race);
            let horde = horde.map_or(0, |h| h.1);
            b.to_hit += horde;
            b.to_block += horde;
            for (bearer, pox) in auras.poxes.iter().chain(&self.auras(mine.other()).poxes) {
                let loss = if bearer.is_some() && *bearer == race {
                    pox.own
                } else {
                    pox.others
                };
                b.melee -= loss.attack;
                if u.has_ranged_attack() {
                    b.ranged -= loss.attack;
                }
                b.defense -= loss.defense;
                b.resistance -= loss.resistance;
            }
            let night = self.has_field_either(Field::Darkness) || eternal_night;
            let vision = u
                .abilities
                .iter()
                .filter_map(|&a| rules.abilities.try_get(a))
                .map(|d| d.night_vision)
                .max()
                .unwrap_or(0);
            if night && vision > 0 {
                b.to_hit += vision;
                b.to_block += vision;
            }
            if u.abilities
                .iter()
                .any(|&a| rules.abilities.try_get(a).is_some_and(|d| d.rage))
            {
                let lost = u.figures_start as i32 - u.figures as i32;
                if lost > 0 {
                    b.melee += lost;
                    if u.has_ranged_attack() {
                        b.ranged += lost;
                    }
                }
            }
            let wounded = u.figures < u.figures_start || u.front_damage > 0;
            let fury = |a| {
                (rules.abilities.try_get(a))
                    .is_some_and(|d: &f4x_def::rules::AbilityDef| d.wounded_fury)
            };
            if wounded && u.abilities.iter().any(|&a| fury(a)) {
                b.melee += u.own_melee;
                if u.has_ranged_attack() {
                    b.ranged += u.own_ranged;
                }
            }
        }
        for &(a, v) in &auras.hero_values {
            let Some(def) = self.content.rules.abilities.try_get(a) else {
                continue;
            };
            if let Some(aura) = def.hero_aura {
                let helped = aura.mark.is_some_and(|m| u.has(m))
                    || aura.realm.is_some_and(|r| u.realm == Some(r));
                if helped {
                    b.to_hit += v * aura.to_hit;
                    b.to_block += v * aura.to_block;
                    if aura.resistance_div > 0 {
                        b.resistance += v / aura.resistance_div;
                    }
                    if aura.hits_div > 0 {
                        b.hits += v / aura.hits_div;
                    }
                }
            }
            if def.charge > 0 && !u.is_fantastic() {
                let spent = (u.moves.raw() - u.moves_left.raw()).max(0);
                b.melee += def.charge * spent / 20;
            }
        }
        for &(a, v) in &u.hero_values {
            let Some(rampage) = self
                .content
                .rules
                .abilities
                .try_get(a)
                .and_then(|d| d.rampage)
            else {
                continue;
            };
            let level = u.level() as i32 + 1;
            let factor = (rampage.base - v / level).max(rampage.least).max(1);
            let rage = u.front_damage / factor;
            if rage > 0 {
                b.melee += rage;
                if u.has_ranged_attack() {
                    b.ranged += rage;
                }
                b.resistance += rage;
                if factor == rampage.least {
                    b.defense += rage / 2;
                }
            }
        }
        if u.realm.is_some() && u.realm == self.node_aura {
            b.melee += self.rules().node_aura_bonus;
            if u.has_ranged_attack() {
                b.ranged += self.rules().node_aura_bonus;
            }
            b.defense += self.rules().node_aura_bonus;
            b.resistance += self.rules().node_aura_bonus;
        }
        if let Some(home) = self.home_bonus(u) {
            b.to_hit += home.hit_percent;
            b.to_block += home.block_percent;
            b.defense += home.defense;
        }
        let vantage = self.vantage(u);
        b.shot_to_hit += vantage;
        b.breath_to_hit += vantage;
        if own(Field::Plague) {
            b.add(fields.plague, u.own_melee > 0, u.has_ranged_attack());
        }
        if own(Field::Rally) {
            b.resistance += fields.rally_resistance;
        }
        if own(Field::Breakthrough) {
            let summoned = u.is_reinforcement();
            let bodiless = u.flag(UnitFlag::NonCorporeal);
            let normal = !summoned && !u.is_fantastic();
            let times = i32::from(summoned) + i32::from(bodiless);
            if u.own_melee > 0 {
                b.melee += fields.breakthrough_melee * (times + i32::from(normal));
            }
            b.defense += fields.breakthrough_melee * times;
        }
        if self.has_field_either(Field::BeatOfSwiftness) {
            b.defense -= u.own_defense * fields.swiftness.defense_percent / 100;
        }
        if self.has_field_either(Field::Hurricane) && !auras.weathers_hurricane {
            b.shot_to_hit += fields.hurricane.shot_to_hit;
            b.breath_to_hit += fields.hurricane.breath_to_hit;
            if let Some(two) = self.two_hurricanes() {
                b.shot_to_hit += two.shot_percent;
                b.breath_to_hit += two.breath_percent;
            }
        }
        if self.has_field_either(Field::Snowstorm) {
            b.shot_to_hit += fields.snowstorm.shot_to_hit;
            b.breath_to_hit += fields.snowstorm.breath_to_hit;
        }
        if u.side == Side::Defender && !self.map.is_city() {
            b.defense += auras.defense_afield;
        }
        if self.has_field(u.side.other(), Field::Gloom) {
            b.to_block += fields.gloom_block_percent;
        }
        if let Some(burial) = self.rules().changes.burial.filter(|_| u.buried) {
            b.to_block += burial.block_percent;
        }
        let abilities = &self.content.rules.abilities;
        if u.abilities
            .iter()
            .any(|&a| abilities.try_get(a).is_some_and(|d| d.blunts_weapons))
        {
            b.magical = false;
        }
        b.invisible = own(Field::MassInvisibility);
        b.blur = own(Field::Blur);
        b
    }

    pub fn now(&self, id: usize) -> Option<UnitNow<'_>> {
        Some(self.now_of(self.unit(id)?))
    }

    pub fn now_of<'a>(&'a self, unit: &'a BattleUnit) -> UnitNow<'a> {
        UnitNow::new(unit, self.field_bonus_for(unit))
    }

    fn side_weathers_hurricane(&self, side: Side) -> bool {
        let abilities = &self.content.rules.abilities;
        self.active_units(side).any(|u| {
            let mut own = u.abilities.iter().filter_map(|&a| abilities.try_get(a));
            own.any(|d| d.weathers_hurricane)
        })
    }

    fn two_hurricanes(&self) -> Option<TwoHurricanes> {
        let both = [Side::Attacker, Side::Defender]
            .iter()
            .all(|&s| self.has_field(s, Field::Hurricane));
        self.rules().fields.hurricane.both.filter(|_| both)
    }

    /// The abilities the enchantments take from a unit while they are up.
    fn lost_to_fields(&self, unit: &BattleUnit) -> UnitFlags {
        let side = unit.side;
        let mut lost = UnitFlags::NONE;
        if self.has_field_either(Field::Snowstorm) && self.snow_touches(unit) {
            lost.insert(UnitFlag::Flies);
        }
        if self.has_field_either(Field::Hurricane) && !self.side_weathers_hurricane(side) {
            lost.insert(UnitFlag::Flies);
        }
        if self.has_field(side.other(), Field::TemporalTwist) {
            lost.union(UnitFlags::of(&[
                UnitFlag::FirstStrike,
                UnitFlag::NegatesFirstStrike,
                UnitFlag::Teleports,
            ]));
        }
        lost
    }

    /// Brings what each unit shows up to date with the enchantments: what it loses and whether it is seen.
    pub fn note_invisibility(&mut self) {
        for i in 0..self.units.len() {
            let lost = self.lost_to_fields(&self.units[i]);
            self.units[i].lost_to_fields = lost;
            self.units[i].given_by_ground = self.given_by_ground(&self.units[i]);
        }
        let unseen: Vec<bool> = {
            let _held = self.hold();
            let units = self.units.iter();
            units.map(|u| self.now_of(u).is_invisible()).collect()
        };
        for (u, invisible) in self.units.iter_mut().zip(unseen) {
            if invisible && !u.was_invisible {
                u.revealed = false;
            }
            u.was_invisible = invisible;
        }
    }

    pub fn turn_effects(&mut self) -> Vec<BattleEvent> {
        let mut events = Vec::new();
        for caster in [Side::Attacker, Side::Defender] {
            if self.has_field(caster, Field::ManaLeak) {
                events.extend(self.mana_leak(caster.other()));
            }
        }
        for caster in [Side::Attacker, Side::Defender] {
            if self.has_field(caster, Field::CallLightning) {
                events.extend(self.call_lightning(caster));
            }
            if self.has_field(caster, Field::LightningStorm) {
                events.extend(self.lightning_storm(caster));
            }
        }
        events.extend(self.fortress_lightning());
        for caster in [Side::Attacker, Side::Defender] {
            if self.has_field(caster, Field::Wrack) {
                events.extend(self.wrack(caster));
            }
            if self.has_field(caster, Field::GateOfHades) {
                events.extend(self.gate_of_hades(caster));
            }
            if self.has_field(caster, Field::DeathReckoning) {
                events.extend(self.death_reckoning(caster));
            }
        }
        events.extend(self.vortex_round());
        for caster in [Side::Attacker, Side::Defender] {
            events.extend(self.meteor_fall(caster));
        }
        events
    }

    /// Every turn of the range is as likely as any other to be one of the strikes' turns.
    fn meteor_fall(&mut self, caster: Side) -> Vec<BattleEvent> {
        let rules = &self.content.rules;
        let Some(meteors) = self.wizards[caster.index()]
            .globals
            .iter()
            .find_map(|&s| rules.spells.get(s).meteors)
        else {
            return Vec::new();
        };
        let left = meteors
            .count
            .saturating_sub(self.meteors_fallen[caster.index()]);
        if left == 0 || self.turn < meteors.first_turn || self.turn > meteors.last_turn {
            return Vec::new();
        }
        if self.roll(meteors.last_turn - self.turn + 1) > left {
            return Vec::new();
        }
        self.meteors_fallen[caster.index()] += 1;
        let rules = &self.content.rules;
        let bolt = rules.spells.get(meteors.bolt);
        let Some((strength, kinds, traits)) = bolt.effects.iter().find_map(|e| match &e.effect {
            f4x_def::rules::effects::Effect::Damage {
                amount,
                types,
                traits,
                ..
            } => Some((*amount, types.to_vec(), *traits)),
            _ => None,
        }) else {
            return Vec::new();
        };
        let nature = AttackNature::magical(bolt.realm, &kinds);
        let targets: Vec<usize> = (0..self.units.len())
            .filter(|&id| {
                let u = &self.units[id];
                u.side != caster
                    && u.is_active()
                    && !u.is_immune_to(&[DamageType::Fire], &self.content.rules)
                    && !u.is_immune_to(&[DamageType::Magic], &self.content.rules)
            })
            .collect();
        if targets.is_empty() {
            return Vec::new();
        }
        let id = targets[self.roll(targets.len() as u32) as usize - 1];
        let dmg = self.spell_damage(id, strength, &traits, nature);
        let mut events = vec![BattleEvent::MeteorStruck {
            unit: id,
            spell: meteors.bolt,
        }];
        events.extend(self.spell_events_for_damage(id, dmg, nature.types));
        events
    }

    /// What the enchantments add to or take from the moves of a unit whose side's turn begins.
    fn field_moves(&mut self, id: usize) {
        let content = self.content.clone();
        let fields = &content.rules.battle.fields;
        let side = self.units[id].side;
        if self.has_field(side, Field::BeatOfSwiftness) {
            let u = &self.units[id];
            let more = if u.has_ranged_attack() {
                fields.swiftness.moves
            } else {
                fields.swiftness.melee_moves
            };
            let left = u.moves_left + more;
            self.units[id].set_moves_left(left);
        }
        if self.has_field(side.other(), Field::TemporalTwist) {
            let u = &self.units[id];
            let loss = if u.is_fantastic() {
                fields.temporal_twist.creature_moves
            } else {
                fields.temporal_twist.moves
            };
            let spare = (u.moves_left - fields.temporal_twist.least_moves).max(HalfInt::ZERO);
            self.units[id].spend_moves(loss.min(spare));
        }
        let sails = self.units[id]
            .unit_id
            .is_some_and(|k| self.content.rules.units.get(k).movement == MovementType::Sailing);
        if sails
            && self.has_field_either(Field::Hurricane)
            && !self.side_weathers_hurricane(self.units[id].side)
        {
            let kept = self
                .two_hurricanes()
                .map_or(fields.hurricane.sailing_moves_percent, |two| {
                    two.sailing_moves_percent
                });
            let left = self.units[id].moves_left.percent(kept);
            self.units[id].set_moves_left(left);
        }
    }

    /// Whether a snowstorm brings the unit down and can freeze it.
    fn snow_touches(&self, unit: &BattleUnit) -> bool {
        let spares = &self.rules().fields.snowstorm.spares;
        !unit.flag(UnitFlag::NonCorporeal) && !unit.unit_id.is_some_and(|id| spares.contains(&id))
    }

    /// As its storm begins, the other side of `caster` freezes.
    pub(crate) fn freeze_in_snow(&mut self, caster: Side) {
        let turns = self.rules().fields.snowstorm.freeze_turns;
        let caught: Vec<usize> = self
            .active_units(caster.other())
            .filter(|u| {
                self.snow_touches(u) && !u.is_immune_to(&[DamageType::Cold], &self.content.rules)
            })
            .map(|u| u.id)
            .collect();
        for id in caught {
            self.units[id].freeze(turns);
        }
    }

    /// A unit that walks and stands in water it cannot leave loses hit points.
    fn drown(&mut self, id: usize) -> Vec<BattleEvent> {
        let wound = self.rules().flooded_wound;
        let u = &self.units[id];
        if wound == 0 || !self.map.is_flooded(u.cell) || self.is_well_placed(u) {
            return Vec::new();
        }
        self.wound_unblocked(id, wound as i32)
    }

    /// The rain of `caster` on one unit of the other side: a cold blow, and a chance to be frozen for the turn.
    pub fn freezing_rain(&mut self, caster: Side, id: usize) -> Vec<BattleEvent> {
        let rain = self.rules().fields.freezing_rain;
        let u = &self.units[id];
        if !u.is_active() || self.field_spares(u, Field::FreezingRain) {
            return Vec::new();
        }
        let proof = u.is_immune_to(&[DamageType::Cold], &self.content.rules)
            || u.flag(UnitFlag::NonCorporeal);
        let traits = DamageTraits {
            to_hit: rain.to_hit,
            ..Default::default()
        };
        let events = self.strike(
            caster,
            &[id],
            rain.strength,
            DamageTypes::of(&[DamageType::Cold, DamageType::Magic, DamageType::NatureRealm]),
            &traits,
        );
        if !proof && self.units[id].is_active() && self.roll(100) <= rain.freeze_percent {
            let u = &mut self.units[id];
            u.end_moves();
            u.attacked = true;
        }
        events
    }

    pub fn mana_leak(&mut self, victim: Side) -> Vec<BattleEvent> {
        let drain = self.rules().mana_leak_drain;
        if let Some(c) = self.casters[victim.index()].as_mut() {
            c.mana = (c.mana - drain).max(HalfInt::default());
        }
        for u in self
            .units
            .iter_mut()
            .filter(|u| u.side == victim && u.is_active())
        {
            u.leak_mana(drain, &self.content.rules);
        }
        vec![BattleEvent::ManaLeaked { side: victim }]
    }

    pub fn call_lightning(&mut self, caster: Side) -> Vec<BattleEvent> {
        let rules = self.rules().fields.call_lightning;
        let strength = self.rules().call_lightning_strength;
        self.bolts(caster, Field::CallLightning, rules, strength)
    }

    pub fn lightning_storm(&mut self, caster: Side) -> Vec<BattleEvent> {
        let rules = self.rules().fields.lightning_storm;
        let strength = self.rules().fields.lightning_storm_strength;
        self.bolts(caster, Field::LightningStorm, rules, strength)
    }

    /// The bolts a storm of `caster` throws at the other side in one turn.
    fn bolts(
        &mut self,
        caster: Side,
        field: Field,
        rules: LightningRules,
        strength: i32,
    ) -> Vec<BattleEvent> {
        let mut events = Vec::new();
        let mut bolts = self
            .rng
            .random_range(rules.least_bolts as i32..=rules.most_bolts as i32);
        let mut tries = 0;
        let traits = DamageTraits {
            armor_piercing: true,
            ..Default::default()
        };
        let nature = AttackNature::magical(Realm::Nature, &[DamageType::Lightning]);
        while bolts > 0 && tries < rules.tries && !self.units.is_empty() {
            tries += 1;
            let id = self.rng.random_range(0..self.units.len());
            let u = &self.units[id];
            if u.side == caster
                || !u.is_active()
                || self.field_spares(u, field)
                || self.rng.random_range(1..=rules.one_in.max(1) as i32) != 1
            {
                continue;
            }
            let dmg = self.spell_damage(id, strength, &traits, nature);
            events.push(BattleEvent::LightningStruck { unit: id });
            events.extend(self.spell_events_for_damage(id, dmg, nature.types));
            bolts -= 1;
            tries = 0;
        }
        events
    }

    pub fn fortress_lightning(&mut self) -> Vec<BattleEvent> {
        let content = self.content.clone();
        let Some(rules) = &content.rules.battle.fields.fortress_lightning else {
            return Vec::new();
        };
        let Some(skill) = self.casters[Side::Defender.index()]
            .as_ref()
            .map(|c| c.skill)
            .filter(|_| self.fortress)
        else {
            return Vec::new();
        };
        if self.turn > rules.turns_for(skill, self.computer_turns_percent) {
            return Vec::new();
        }
        let targets: Vec<usize> = self
            .units
            .iter()
            .filter(|u| u.side != Side::Defender && u.is_active())
            .map(|u| u.id)
            .collect();
        if targets.is_empty() {
            return Vec::new();
        }
        let id = targets[self.rng.random_range(0..targets.len())];
        let traits = DamageTraits {
            armor_piercing: true,
            ..Default::default()
        };
        let nature = AttackNature::magical(Realm::Nature, &[DamageType::Lightning]);
        let dmg = self.spell_damage(
            id,
            rules.strength(skill, self.computer_difficulty),
            &traits,
            nature,
        );
        let mut events = vec![BattleEvent::LightningStruck { unit: id }];
        events.extend(self.spell_events_for_damage(id, dmg, nature.types));
        events
    }

    pub fn lit_by_supreme_light(&self, u: &BattleUnit) -> bool {
        self.has_field(u.side, Field::SupremeLight)
            && (u.realm == Some(Realm::Life)
                || u.ranged_kind == RangedKind::Magic
                || f4x_def::rules::weapon::caster_mana_of(&u.abilities, &self.content.rules) > 0)
    }

    pub fn regenerates_at_end(&self, u: &BattleUnit) -> bool {
        u.regenerates(&self.content.rules) || self.lit_by_supreme_light(u)
    }

    /// Wraith Form is no shelter: the original's skip is a bug.
    pub fn wrack(&mut self, caster: Side) -> Vec<BattleEvent> {
        let fields = &self.content.rules.battle.fields;
        let (modifier, damage) = (fields.wrack_modifier, fields.wrack_damage);
        self.wither(caster, Field::Wrack, modifier, damage, false)
    }

    /// No `harm_types`, so death immunity does not stop it.
    pub fn gate_of_hades(&mut self, caster: Side) -> Vec<BattleEvent> {
        let fields = &self.content.rules.battle.fields;
        let (modifier, damage) = (fields.gate_of_hades_modifier, fields.gate_of_hades_damage);
        self.wither(caster, Field::GateOfHades, modifier, damage, true)
    }

    pub fn death_reckoning(&mut self, caster: Side) -> Vec<BattleEvent> {
        let Some(rules) = self.rules().fields.death_reckoning else {
            return Vec::new();
        };
        let player = self.player_of(caster);
        let mut events = Vec::new();
        for id in 0..self.units.len() {
            let u = &self.units[id];
            if u.side == caster || !u.is_active() {
                continue;
            }
            if !u.is_immune_to(&[DamageType::Death], &self.content.rules) {
                let spread = (rules.most_damage - rules.least_damage + 1).max(1);
                let amount = self.roll(spread as u32) as i32;
                let u = &self.units[id];
                let mut state = u.defender_state(&self.content.rules, self.field_bonus_for(u));
                let amount = rules.least_damage + amount - 1;
                let lost = unblockable(&mut state, amount).all_drained();
                self.units[id].set_from(&state);
                self.units[id].record(lost);
                events.push(BattleEvent::FieldStruck {
                    unit: id,
                    dealt: lost.points,
                    kills: lost.kills,
                });
                if !self.units[id].is_active() {
                    events.push(BattleEvent::UnitDied { unit: id });
                    continue;
                }
            }
            if self.roll(100) <= rules.curse_percent.max(0) as u32
                && !self.units[id].is_immune_to(&[DamageType::Magic], &self.content.rules)
            {
                let creature = self.units[id].is_fantastic()
                    && self.units[id]
                        .unit_id
                        .is_none_or(|k| self.content.rules.units.get(k).kind != UnitKind::Hero);
                let curse = if creature {
                    rules.creature_curse
                } else {
                    rules.unit_curse
                };
                self.lay_enchantment(id, curse, player);
            }
        }
        events
    }

    fn wither(
        &mut self,
        caster: Side,
        field: Field,
        modifier: i32,
        damage: i32,
        for_good: bool,
    ) -> Vec<BattleEvent> {
        let mut events = Vec::new();
        for id in 0..self.units.len() {
            let u = &self.units[id];
            if u.side == caster || !u.is_active() || self.field_spares(u, field) {
                continue;
            }
            let mut state = u.defender_state(&self.content.rules, self.field_bonus_for(u));
            let rng: &mut dyn Rng = &mut self.rng;
            let battle = &self.content.rules.battle;
            let mut lost = Damage::default();
            for _ in 0..state.figures {
                if state.resistance_failure(battle, Some(Realm::Death), modifier, rng) > 0 {
                    lost += unblockable(&mut state, damage);
                }
            }
            if for_good {
                lost = lost.all_gone();
            }
            if lost.points > 0 {
                self.units[id].set_from(&state);
                self.units[id].record(lost);
                events.push(BattleEvent::FieldStruck {
                    unit: id,
                    dealt: lost.points,
                    kills: lost.kills,
                });
                if !self.units[id].is_active() {
                    events.push(BattleEvent::UnitDied { unit: id });
                }
            }
        }
        events
    }

    /// Tabula Rasa: each enchantment of the other side may be wiped away.
    fn wipe_the_slate(&mut self, side: Side) {
        if !self.has_field(side, Field::TabulaRasa) {
            return;
        }
        let percent = self.rules().fields.tabula_rasa_percent;
        let theirs: Vec<Field> = self.fields[side.other().index()]
            .iter()
            .map(|&(f, _)| f)
            .collect();
        for field in theirs {
            if self.roll(100) <= percent {
                self.take_down_field(side.other(), field);
            }
        }
        if self.has_field(side, Field::Plague) && self.roll(100) <= percent {
            self.take_down_field(side, Field::Plague);
        }
    }

    pub fn side_turn_effects(&mut self, side: Side) -> Vec<BattleEvent> {
        let mut events = Vec::new();
        self.wipe_the_slate(side);
        let terror = self.has_field(side.other(), Field::Terror);
        let entangle = self.has_field(side.other(), Field::Entangle);
        for id in 0..self.units.len() {
            if self.units[id].side != side || !self.units[id].is_active() {
                continue;
            }
            // Death immunity stops fear (the help); `death_immunity_exceptions` restores the original.
            if terror && !self.field_spares(&self.units[id], Field::Terror) {
                let state = self.units[id]
                    .defender_state(&self.content.rules, self.field_bonus_for(&self.units[id]));
                let rng: &mut dyn Rng = &mut self.rng;
                let battle = &self.content.rules.battle;
                let modifier = battle.fields.terror_modifier;
                if state.resistance_failure(battle, Some(Realm::Death), modifier, rng) > 0 {
                    let u = &mut self.units[id];
                    u.end_moves();
                    u.attacked = true;
                    events.push(BattleEvent::Terrified { unit: id });
                }
            }
            // Entangle holds only walkers with a body (the help).
            if entangle
                && !self.field_spares(&self.units[id], Field::Entangle)
                && (self.content.rules.battle.fields.entangle_fliers
                    || !self.units[id].flag(UnitFlag::Flies))
                && !self.units[id].flag(UnitFlag::NonCorporeal)
            {
                let moves = self.content.rules.battle.fields.entangle_moves;
                self.units[id].spend_moves(moves);
            }
            if self.units[id].held_by_web(&self.content.rules) {
                let strength = self
                    .now(id)
                    .map_or(0, |u| u.web_strength(&self.content.rules));
                let u = &mut self.units[id];
                let dealt = strength.min(u.web_hits);
                u.web_hits -= dealt;
                u.end_moves();
                u.attacked = true;
                events.push(BattleEvent::WebStruck {
                    unit: id,
                    dealt,
                    broken: u.web_hits == 0,
                });
            }
            self.field_moves(id);
            if self.has_field(side.other(), Field::FreezingRain) {
                events.extend(self.freezing_rain(side.other(), id));
            }
            self.turn_wound(id);
            events.extend(self.drown(id));
            events.extend(self.regenerate(id));
            events.extend(self.herbal_healing(id));
            if self.units[id]
                .effects(&self.content.rules)
                .contains(f4x_def::rules::unit_effect::UnitEffect::BlackSleep)
            {
                let u = &mut self.units[id];
                u.end_moves();
                u.attacked = true;
            }
            if self.units[id].in_stasis
                || self.units[id].trapped > 0
                || self.units[id].lost_in_woods
                || self.units[id].buried
            {
                let u = &mut self.units[id];
                u.end_moves();
                u.attacked = true;
            }
            self.units[id].regain_surge();
            if self.units[id].frozen > 0 {
                let u = &mut self.units[id];
                u.frozen -= 1;
                u.end_moves();
                u.attacked = true;
            }
            events.extend(self.confusion(id));
        }
        for u in &mut self.units {
            if u.seized && u.side == side.other() && u.is_active() {
                u.seized = false;
                u.turned_from = Some(u.side);
                u.side = side;
                u.refill_moves();
                u.attacked = false;
            }
        }
        events
    }

    pub fn confusion(&mut self, id: usize) -> Option<BattleEvent> {
        if !self.units[id]
            .effects(&self.content.rules)
            .contains(UnitEffect::Confusion)
        {
            return None;
        }
        let act = match self.rng.random_range(0..4) {
            0 => Confusion::Idle,
            1 => Confusion::Wandered,
            2 => Confusion::Seized,
            _ => return None,
        };
        if act == Confusion::Wandered {
            let free: Vec<Pos> = (0..map::GRID_H)
                .flat_map(|y| (0..map::GRID_W).map(move |x| (x, y)))
                .filter(|&p| {
                    self.map.enter_cost(p, false).is_some()
                        && !self.map.is_shut_tower(p)
                        && self.unit_at(p).is_none()
                })
                .collect();
            if !free.is_empty() {
                let to = free[self.rng.random_range(0..free.len())];
                self.units[id].cell = to;
            }
        }
        let u = &mut self.units[id];
        u.end_moves();
        u.attacked = true;
        u.seized = act == Confusion::Seized;
        Some(BattleEvent::Confused { unit: id, act })
    }

    fn keeps_herb_mastery(&self, side: Side) -> bool {
        self.wizards[side.index()].globals.iter().any(|&s| {
            f4x_def::rules::global_effect::GlobalEffect::HerbMastery
                .is_in(self.content.rules.spells.get(s))
        })
    }

    pub fn herbal_healing(&mut self, id: usize) -> Option<BattleEvent> {
        let heals = self.content.rules.battle.changes.herb_mastery_heals;
        if heals == 0 || !self.keeps_herb_mastery(self.units[id].side) {
            return None;
        }
        let healed = self.units[id].heal_points(heals, false);
        (healed > 0).then_some(BattleEvent::SpellHealed { unit: id, healed })
    }

    pub fn regenerate(&mut self, id: usize) -> Option<BattleEvent> {
        let kept = self.keeps_herb_mastery(self.units[id].side);
        let rules = &self.content.rules;
        let u = &mut self.units[id];
        if !u.regenerates(rules) {
            return None;
        }
        let common = rules.battle.regeneration_heals;
        let own = u
            .abilities
            .iter()
            .filter_map(|&a| rules.abilities.try_get(a))
            .filter_map(|d| d.regeneration_heals)
            .max();
        let herbs = if kept {
            rules.battle.changes.herb_mastery_heals
        } else {
            0
        };
        let heals = (own.unwrap_or(common) - herbs).max(0);
        let healed = u.heal_points(heals, false);
        (healed > 0).then_some(BattleEvent::SpellHealed { unit: id, healed })
    }
}
