//! A unit's numbers, derived from its sheet and never stored. Order: definition, level, hero and
//! global modifiers in one sum, lasting spells, life steal hits, battlefield spells.

use f4x_def::rules::standing::{aimed_at_units, holds, Whose};
use std::borrow::Cow;
use std::sync::{Arc, OnceLock};

use f4x_def::content::Content;
use f4x_def::half_int::HalfInt;
use f4x_def::rules::damage_type::{DamageTypes, RangedKind};
use f4x_def::rules::effects::{CombatRole, Effect};
use f4x_def::rules::facts::Facts;
use f4x_def::rules::global_effect::{charm_of_life_hits, GlobalEffect};
use f4x_def::rules::hook_name::HEROISM;
use f4x_def::rules::retort_stat::stat_with;
use f4x_def::rules::stats::{
    compute, compute_half, thrown_modifiers, ModOp, Modifier, Source, Stat,
};
use f4x_def::rules::unit_flag::{UnitFlag, UnitFlags};
use f4x_def::rules::{
    shared_hits, Ability, GroundGift, Id, LevelPathDef, MovementType, Rules, SpellId, UnitDef,
    UnitKind,
};

use super::sheet::{Sheet, WizardSheet};
use super::BattleUnit;
use crate::Side;
use f4x_def::rules::weapon::{caster_mana_of, caster_mana_with, ranged_kind_of, weapon_shot_of};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stats {
    pub own_melee: i32,
    pub own_ranged: i32,
    pub own_thrown: i32,
    pub own_thrown_second: i32,
    pub own_gaze: i32,
    pub own_defense: i32,
    pub own_resistance: i32,
    pub own_to_hit: i32,
    pub melee_plus: i32,
    pub ranged_plus: i32,
    pub melee_parts: Vec<(i32, DamageTypes)>,
    pub ranged_parts: Vec<(i32, DamageTypes)>,
    pub thrown_parts: Vec<(i32, DamageTypes)>,
    pub own_to_block: i32,
    pub shot_plus: i32,
    pub hits: i32,
    pub moves: HalfInt,
    pub special_level: i32,
    pub poison: i32,
    pub ranged_kind: RangedKind,
    /// The shots that spells laid in the battle add.
    pub ammo_laid: i32,
    pub flags: UnitFlags,
    pub abilities: Vec<Ability>,
    pub granted: Vec<Ability>,
    pub weapon_bound: Vec<super::sheet::WeaponAbility>,
    pub enchantments: Vec<SpellId>,
    pub leadership: i32,
    pub prayermaster: i32,
    pub beacon: i32,
    pub barrier: i32,
    pub linker: i32,
    pub logistics: i32,
    pub supply: i32,
    pub battlemage: i32,
    pub hero_values: Vec<(Ability, i32)>,
    pub figures: u32,
    pub front_damage: i32,
    pub moves_left: HalfInt,
    pub ammo: i32,
    pub mana: i32,
    /// Saving rolls a spell asks of the unit beyond the first, all of which must succeed.
    pub save_rolls: i32,
    pub thrown_plus: i32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Ground {
    pub sea: bool,
    pub node: Option<f4x_def::rules::Realm>,
}

/// The gifts of the ground a unit has where it stands, and the thrown attacks its shots are where it lacks them.
#[derive(Default)]
struct OfGround<'a> {
    gifts: Vec<(Ability, &'a GroundGift)>,
    throws: Vec<Ability>,
}

impl OfGround<'_> {
    fn lost(&self) -> impl Iterator<Item = Ability> + '_ {
        let effects = self.gifts.iter().flat_map(|(_, g)| &g.effects);
        effects.filter_map(|rule| match rule.effect {
            Effect::RevokeAbility(a) => Some(a),
            _ => None,
        })
    }

    fn on<'s>(&self, sheet: &'s Sheet, rules: &Rules) -> Cow<'s, Sheet> {
        if self.gifts.is_empty() && self.throws.is_empty() {
            return Cow::Borrowed(sheet);
        }
        let mut sheet = sheet.clone();
        for &thrown in &self.throws {
            throw_the_shots(&mut sheet, thrown, rules);
        }
        for (ability, gift) in &self.gifts {
            let given =
                f4x_def::rules::stats::passive_modifiers(&gift.effects, Source::Ability(*ability));
            sheet.modifiers.extend(given);
            for rule in &gift.effects {
                if let Effect::GrantAbility(granted) = rule.effect {
                    if !sheet.abilities.contains(&granted) {
                        sheet.abilities.push(granted);
                    }
                }
            }
        }
        for lost in self.lost() {
            sheet.abilities.retain(|&a| a != lost);
            for &flag in &rules.abilities.get(lost).flags {
                sheet.flags = sheet.flags.without(flag);
            }
        }
        Cow::Owned(sheet)
    }
}

fn throw_the_shots(sheet: &mut Sheet, thrown: Ability, rules: &Rules) {
    use f4x_def::rules::damage_type::Delivery;
    let Some(shot) = sheet.base.remove(&Stat::Ranged) else {
        return;
    };
    *sheet.base.entry(Stat::Thrown).or_insert(HalfInt::ZERO) += shot;
    sheet.base.remove(&Stat::Ammo);
    sheet.ranged_kind = RangedKind::None;
    sheet.abilities.retain(|&a| {
        let attack = rules.abilities.try_get(a).and_then(|d| d.attack.as_ref());
        attack.is_none_or(|attack| attack.delivery != Delivery::Ranged)
    });
    if !sheet.abilities.contains(&thrown) {
        sheet.abilities.push(thrown);
    }
}

/// What the global enchantments and reforms of both sides do to a unit.
#[derive(Default)]
struct OfGlobals {
    mods: Vec<Modifier>,
    gained: Vec<Ability>,
    lost: Vec<Ability>,
}

impl Stats {
    /// Takes the abilities the spell takes, and gives back the flags the unit has without them.
    fn revoke(
        &mut self,
        def: &f4x_def::rules::SpellDef,
        mut own_flags: UnitFlags,
        rules: &Rules,
    ) -> UnitFlags {
        for rule in &def.effects {
            if let f4x_def::rules::effects::Effect::RevokeAbility(a) = rule.effect {
                self.abilities.retain(|own| *own != a);
                self.weapon_bound.retain(|b| b.ability != a);
                for &flag in &rules.abilities.get(a).flags {
                    own_flags = own_flags.without(flag);
                }
            }
        }
        own_flags
    }

    /// A blaze of glory: the armor goes into the attack and the shot into a throw.
    fn blaze(&mut self, rules: &Rules) {
        use f4x_def::rules::unit_effect::{UnitEffect, UnitEffects};
        let lit = self
            .enchantments
            .iter()
            .any(|&s| UnitEffects::of(rules.spells.get(s)).contains(UnitEffect::BlazeOfGlory));
        if !lit {
            return;
        }
        if self.own_melee > 0 {
            self.own_melee += self.own_defense;
        }
        self.own_defense = 0;
        if self.own_ranged > 0 {
            self.own_thrown = self.own_thrown.max(self.own_ranged);
            self.own_ranged = 0;
            self.ammo = 0;
            let thrown = Ability::new(68 /* thrown */);
            if !self.abilities.contains(&thrown) {
                self.abilities.push(thrown);
            }
        }
    }

    pub fn apply(&mut self, mods: &[Modifier], grants: &[Ability], figures: i32) {
        let comp = |stat: Stat, base: i32| compute(stat, base, mods);
        self.own_melee = comp(Stat::Melee, self.own_melee);
        self.own_ranged = comp(Stat::Ranged, self.own_ranged);
        self.ammo_laid = comp(Stat::Ammo, self.ammo_laid);
        self.own_thrown = compute(
            Stat::Thrown,
            self.own_thrown,
            &thrown_modifiers(Stat::Thrown, self.own_thrown, mods),
        );
        self.own_thrown_second = compute(
            Stat::ThrownSecond,
            self.own_thrown_second,
            &thrown_modifiers(Stat::ThrownSecond, self.own_thrown_second, mods),
        );
        self.own_gaze = compute(
            Stat::Gaze,
            self.own_gaze,
            &thrown_modifiers(Stat::Gaze, self.own_gaze, mods),
        );
        self.own_defense = comp(Stat::Defense, self.own_defense);
        self.own_resistance = comp(Stat::Resistance, self.own_resistance);
        self.own_to_hit = comp(Stat::ToHit, self.own_to_hit);
        self.own_to_block = comp(Stat::ToBlock, self.own_to_block);
        self.shot_plus = comp(Stat::ShotToHit, self.shot_plus);
        self.hits = comp(Stat::MaxHp, self.hits).max(1) + shared_hits(mods, figures);
        self.moves = compute_half(Stat::Moves, self.moves, mods).max(HalfInt::ZERO);
        for g in grants {
            self.weapon_bound.retain(|b| b.ability != *g);
            if !self.abilities.contains(g) {
                self.abilities.push(*g);
            }
        }
    }

    /// What an enchantment gives only when it is cast in the battle. A breath takes the attack slot that is free beside
    /// a thrown attack or another breath, and strengthens what the unit has when none is.
    fn apply_of_battle(
        &mut self,
        spell: f4x_def::rules::SpellId,
        def: &f4x_def::rules::SpellDef,
        rules: &Rules,
        (level, figures): (usize, i32),
    ) {
        let mut grants = def.battle_grants(level);
        let mut mods = def.battle_modifiers(spell, level);
        let throws = |a: &Ability| rules.abilities.get(*a).thrown_attack.is_some();
        if let Some(breath) = grants.iter().copied().find(throws) {
            let mut all = self.abilities.clone();
            if !all.contains(&breath) {
                all.push(breath);
            }
            let sits = |slot| {
                f4x_def::rules::weapon::thrown_slot(&all, rules, slot)
                    .iter()
                    .any(|(a, _)| *a == breath)
            };
            if sits(1) {
                for m in mods.iter_mut().filter(|m| m.stat == Stat::Thrown) {
                    m.stat = Stat::ThrownSecond;
                }
            } else if !sits(0) {
                grants.retain(|a| !throws(a));
            }
        }
        if !mods.is_empty() || !grants.is_empty() {
            self.apply(&mods, &grants, figures);
        }
    }

    /// Who is too heavy to fly throws instead when something would lift it.
    fn throw_if_lifted(&mut self, rules: &Rules) {
        let defs = || self.abilities.iter().map(|&a| rules.abilities.get(a));
        let more = defs().map(|d| d.lifted_throw).max().unwrap_or(0);
        if more <= 0 || !defs().any(|d| d.flags.contains(&UnitFlag::Flies)) {
            return;
        }
        let thrown = Ability::new(68 /* thrown */);
        self.own_thrown = self.own_thrown.max(0) + more;
        if !self.abilities.contains(&thrown) {
            self.abilities.push(thrown);
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct Memo {
    pub(super) rules: Option<Arc<Content>>,
    stats: OnceLock<Stats>,
}

impl Memo {
    pub(super) fn clear(&mut self) {
        self.stats = OnceLock::new();
    }
}

impl std::fmt::Debug for Memo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Memo")
    }
}

impl PartialEq for Memo {
    fn eq(&self, _other: &Memo) -> bool {
        true
    }
}

impl Eq for Memo {}

impl std::ops::Deref for BattleUnit {
    type Target = Stats;

    fn deref(&self) -> &Stats {
        self.memo.stats.get_or_init(|| self.derive())
    }
}

impl BattleUnit {
    pub fn bind(&mut self, content: &Arc<Content>) {
        self.memo.rules = Some(Arc::clone(content));
        self.memo.clear();
    }

    pub fn race(&self) -> Option<f4x_def::rules::RaceId> {
        let of_kind = self.rules().and_then(|r| self.def(r)).and_then(|d| d.race);
        of_kind.or(self.trained_race)
    }

    fn rules(&self) -> Option<&Rules> {
        self.memo.rules.as_deref().map(|c| &c.rules)
    }

    fn def<'a>(&self, rules: &'a Rules) -> Option<&'a UnitDef> {
        self.unit_id.map(|id| rules.units.get(id))
    }

    /// The path an enchantment that makes it sentient gives.
    pub(crate) fn sentient_path(&self) -> Option<Id<LevelPathDef>> {
        let rules = self.rules()?;
        rules.sentient_path(self.sheet.enchantments.iter().copied())
    }

    pub fn level(&self) -> usize {
        self.rules().map_or(0, |rules| self.level_in(rules))
    }

    fn level_in(&self, rules: &Rules) -> usize {
        let Some(def) = self.def(rules) else {
            return 0;
        };
        let Some(path) = def
            .level_path
            .or_else(|| self.sentient_path())
            .map(|p| rules.level_paths.get(p))
        else {
            return 0;
        };
        let mut level = rules.xp_level_on(
            def.level_path.or_else(|| self.sentient_path()),
            self.sheet.xp,
        );
        let lifted = rules.config.renown.heroism_level;
        if level < lifted
            && self
                .sheet
                .enchantments
                .iter()
                .any(|&s| rules.spells.get(s).has_hook(HEROISM))
        {
            level = lifted;
        }
        let owner = self.owner();
        level += usize::try_from(stat_with(
            rules,
            owner.retorts.iter().copied(),
            owner.known.iter().copied(),
            Stat::UnitLevels,
            0,
            &Facts::default(),
        ))
        .unwrap_or(0);
        let normal = def.kind.is_normal() || def.kind == UnitKind::Hero;
        if normal
            && !self.undead
            && owner
                .globals
                .iter()
                .any(|&s| GlobalEffect::Crusade.is_in(rules.spells.get(s)))
        {
            level += rules.config.spell_effects.crusade_levels;
        }
        level.min(path.level_count().saturating_sub(1))
    }

    fn owner(&self) -> &WizardSheet {
        &self.wizards[self.sheet.home.index()]
    }

    fn global_modifiers(&self, rules: &Rules, def: Option<&UnitDef>) -> OfGlobals {
        let owner = self.owner();
        let opponent = &self.wizards[self.sheet.home.other().index()];
        let own = aimed_at_units(rules, Whose::Own, &owner.globals, &owner.known);
        let others = aimed_at_units(rules, Whose::Enemy, &opponent.globals, &opponent.known);
        // What the opponent keeps too counts once.
        let abroad: Vec<_> = (owner.globals_of_bystanders.iter().copied())
            .filter(|s| !opponent.globals.contains(s))
            .collect();
        let abroad = aimed_at_units(rules, Whose::Bystander, &abroad, &[]);
        if own.is_empty() && others.is_empty() && abroad.is_empty() {
            return OfGlobals::default();
        }
        let facts_for = |w: &WizardSheet, side: Side| {
            let city = w.site_race;
            Facts {
                abilities: self.sheet.abilities.clone(),
                realm: self.realm,
                kind: def.map(|d| {
                    if self.undead {
                        UnitKind::Undead
                    } else {
                        d.kind
                    }
                }),
                role: Some(match side {
                    Side::Attacker => CombatRole::Attacker,
                    Side::Defender => CombatRole::Defender,
                }),
                of_home_race: w.home_race.is_some() && self.race() == w.home_race,
                at_city_of_home_race: city.is_some() && city == w.home_race,
                at_city_of_held_race: city.is_some()
                    && (city == w.home_race || city.is_some_and(|c| w.races.contains(&c))),
                sails: def.is_some_and(|d| d.movement == MovementType::Sailing),
                swims: def.is_some_and(|d| d.movement == MovementType::Swimming),
                works: def.is_some_and(UnitDef::founds_or_paves),
                of_wizard: owner.is_wizard,
                owner_keeps: owner.globals.clone(),
                ..Facts::default()
            }
        };
        let own_facts = facts_for(owner, self.sheet.home);
        let enemy_facts = facts_for(opponent, self.sheet.home.other());
        let mut out = OfGlobals::default();
        let sentient = self.sentient_path().is_some();
        let own = own.into_iter().map(|r| (r, &own_facts));
        let bystander_facts = Facts {
            role: None,
            of_home_race: false,
            at_city_of_home_race: false,
            at_city_of_held_race: false,
            ..enemy_facts.clone()
        };
        let others = others.into_iter().map(|r| (r, &enemy_facts));
        let abroad = abroad.into_iter().map(|r| (r, &bystander_facts));
        for ((spell, rule), facts) in own.chain(others).chain(abroad) {
            if !holds(rule, facts, sentient) {
                continue;
            }
            match rule.effect {
                Effect::Modify {
                    stat,
                    op,
                    value,
                    types,
                } => out
                    .mods
                    .push(Modifier::amount(stat, op, value, Source::Spell(spell)).of_types(types)),
                Effect::GrantAbility(a) => out.gained.push(a),
                Effect::RevokeAbility(a) => out.lost.push(a),
                _ => {}
            }
        }
        out
    }

    fn owner_has(&self, rules: &Rules, effect: GlobalEffect) -> bool {
        self.owner()
            .globals
            .iter()
            .any(|&s| effect.is_in(rules.spells.get(s)))
    }

    /// Wind Mastery: our rule (`wind_mastery_*_percent`).
    fn wind_moves(&self, rules: &Rules, moves: HalfInt) -> HalfInt {
        if self.owner_has(rules, GlobalEffect::WindMastery) {
            return moves.percent(rules.config.spell_effects.wind_mastery_own_percent);
        }
        let anyone = self.wizards.iter().any(|w| {
            w.globals
                .iter()
                .any(|&s| GlobalEffect::WindMastery.is_in(rules.spells.get(s)))
        });
        if anyone {
            moves.percent(rules.config.spell_effects.wind_mastery_other_percent)
        } else {
            moves
        }
    }

    /// Worked out from what the unit is now: a spell of the battle can take it under and bring it up again.
    fn of_ground<'a>(&self, rules: &'a Rules) -> OfGround<'a> {
        let Some(ground) = self.ground else {
            return OfGround::default();
        };
        let bound: Vec<(Ability, &GroundGift)> = (self.sheet.abilities.iter())
            .filter_map(|&a| Some((a, rules.abilities.try_get(a)?.on_ground.as_ref()?)))
            .collect();
        if bound.is_empty() {
            return OfGround::default();
        }
        let mut has = self.sheet.abilities.clone();
        for l in &self.lasting {
            has.extend(l.grants.iter().copied());
            for rule in &rules.spells.get(l.spell).effects {
                if let Effect::RevokeAbility(lost) = rule.effect {
                    has.retain(|&a| a != lost);
                }
            }
        }
        let kept = &self.owner().globals;
        let (gifts, missed): (Vec<_>, Vec<_>) = bound.into_iter().partition(|(_, g)| {
            (g.sea && ground.sea)
                || (g.node.is_some() && g.node == ground.node)
                || g.with.iter().any(|a| has.contains(a))
                || g.under.is_some_and(|s| kept.contains(&s))
        });
        OfGround {
            gifts,
            throws: missed.iter().filter_map(|(_, g)| g.shots_need_it).collect(),
        }
    }

    /// The sheet with what the ground gives the unit and takes from it now.
    pub fn standing_sheet(&self) -> Cow<'_, Sheet> {
        match self.rules() {
            Some(rules) => self.of_ground(rules).on(&self.sheet, rules),
            None => Cow::Borrowed(&self.sheet),
        }
    }

    fn derive(&self) -> Stats {
        let rules = self.rules();
        let of_ground = rules.map_or_else(OfGround::default, |r| self.of_ground(r));
        let standing = rules.map_or(Cow::Borrowed(&self.sheet), |r| of_ground.on(&self.sheet, r));
        let sheet: &Sheet = &standing;
        let def = rules.and_then(|r| self.def(r));
        let mut mods = sheet.modifiers.clone();
        let mut level = 0;
        if let (Some(rules), Some(def)) = (rules, def) {
            level = self.level_in(rules);
            if let Some(hero) = &sheet.hero {
                let magic = ranged_kind_of(&sheet.abilities, rules);
                mods.extend(hero.abilities.modifiers(rules, level, magic));
            }
            if let Some(path) = def.level_path.or_else(|| self.sentient_path()) {
                mods.extend(rules.level_paths.get(path).modifiers(def, 0..level + 1));
            }
        }
        let of_globals = rules.map_or_else(OfGlobals::default, |r| self.global_modifiers(r, def));
        mods.extend(of_globals.mods.iter().cloned());
        let stat = |s: Stat| compute(s, sheet.number(s), &mods);
        let typed = |s: Stat| {
            mods.iter()
                .filter(|m| m.stat == s && m.op == ModOp::Add && !m.types.is_empty())
                .map(|m| (m.value.floor(), m.types))
                .collect::<Vec<_>>()
        };
        let mut s = Stats::default();
        let extra = rules.map_or(0, |r| r.battle.weapon_bonus(self.weapon_quality));
        let physical_shot = rules.is_some_and(|r| weapon_shot_of(&sheet.abilities, r).is_some());
        let lucky = rules
            .filter(|r| r.flags_of(&sheet.abilities).contains(UnitFlag::Lucky))
            .map(|r| r.battle.lucky)
            .unwrap_or_default();
        let (melee, ranged) = (stat(Stat::Melee), stat(Stat::Ranged));
        s.own_melee = if melee > 0 { melee + extra } else { melee };
        s.own_ranged = if ranged > 0 && physical_shot {
            ranged + extra
        } else {
            ranged
        };
        let thrown_weapon =
            rules.is_some_and(|r| f4x_def::rules::weapon::thrown_is_weapon(&sheet.abilities, r));
        let thrown = compute(
            Stat::Thrown,
            sheet.number(Stat::Thrown),
            &thrown_modifiers(Stat::Thrown, sheet.number(Stat::Thrown), &mods),
        );
        s.own_thrown_second = compute(
            Stat::ThrownSecond,
            sheet.number(Stat::ThrownSecond),
            &thrown_modifiers(Stat::ThrownSecond, sheet.number(Stat::ThrownSecond), &mods),
        );
        s.own_gaze = compute(
            Stat::Gaze,
            sheet.number(Stat::Gaze),
            &thrown_modifiers(Stat::Gaze, sheet.number(Stat::Gaze), &mods),
        );
        s.own_thrown = if thrown > 0 && thrown_weapon {
            thrown + extra
        } else {
            thrown
        };
        s.own_defense = stat(Stat::Defense) + extra;
        s.own_resistance = stat(Stat::Resistance) + lucky.resistance;
        s.own_to_hit = stat(Stat::ToHit) + lucky.to_hit;
        s.own_to_block = stat(Stat::ToBlock) + lucky.to_block;
        s.shot_plus = stat(Stat::ShotToHit);
        s.melee_plus = stat(Stat::MeleeToHit);
        s.ranged_plus = stat(Stat::RangedToHit);
        s.melee_parts = typed(Stat::Melee);
        s.ranged_parts = if physical_shot {
            typed(Stat::Ranged)
        } else {
            Vec::new()
        };
        s.thrown_parts = if thrown_weapon {
            let mut parts = typed(Stat::Thrown);
            parts.extend(typed(Stat::Ranged));
            parts
        } else {
            Vec::new()
        };
        let figures = self.figures_start as i32;
        s.hits = stat(Stat::MaxHp).max(1) + shared_hits(&mods, figures);
        s.special_level = stat(Stat::SpecialLevel);
        s.poison = stat(Stat::Poison);
        s.ranged_kind = sheet.ranged_kind;
        s.abilities = sheet.abilities.clone();
        s.granted = sheet.granted.clone();
        s.weapon_bound = sheet.weapon_bound.clone();
        if let Some(rules) = rules {
            let percent = s
                .abilities
                .iter()
                .filter_map(|&a| rules.abilities.try_get(a))
                .map(|d| d.thrown_percent)
                .max()
                .unwrap_or(0);
            let thrown = Ability::new(68 /* thrown */);
            if percent > 0 && (s.own_thrown <= 0 || s.abilities.contains(&thrown)) {
                s.own_thrown = s.own_melee * percent / 100;
                if !s.abilities.contains(&thrown) {
                    s.abilities.push(thrown);
                }
            }
        }
        s.enchantments = sheet.enchantments.clone();
        let mut own_flags = sheet.flags;
        if rules.is_some_and(|r| !self.undead && self.owner_has(r, GlobalEffect::HolyArms)) {
            own_flags.insert(UnitFlag::MagicalWeapon);
        }
        s.flags = rules.map_or(own_flags, |r| sync_flags(own_flags, &s.abilities, r));
        let mut moves = compute_half(
            Stat::Moves,
            sheet
                .base
                .get(&Stat::Moves)
                .copied()
                .unwrap_or(HalfInt::ZERO),
            &mods,
        )
        .max(HalfInt::ZERO);
        if let (Some(rules), Some(def)) = (rules, def) {
            let ship_or_flier =
                matches!(def.movement, MovementType::Sailing | MovementType::Flying)
                    || stat(Stat::Transport) > 0
                    || s.flags.contains(UnitFlag::Flies);
            if ship_or_flier {
                moves = self.wind_moves(rules, moves);
            }
        }
        s.moves = moves + HalfInt::from_raw(self.march);
        if let (Some(rules), Some(hero)) = (rules, &sheet.hero) {
            s.leadership = rules.hero_value("leadership", hero.abilities.leadership, level);
            s.prayermaster = rules.hero_value("prayermaster", hero.abilities.prayermaster, level);
            let value = |name: &str| {
                let tier = hero.abilities.tier(name).unwrap_or_default();
                rules.hero_value(name, tier, level)
            };
            s.beacon = value("guiding_beacon");
            s.barrier = value("divine_barrier");
            s.linker = value("soul_linker");
            s.logistics = value("logistics");
            s.battlemage = value("battlemage");
            s.hero_values = s
                .abilities
                .iter()
                .filter_map(|&a| Some((a, rules.abilities.try_get(a)?)))
                .filter(|(_, d)| d.hero_aura.is_some() || d.charge > 0 || d.rampage.is_some())
                .map(|(a, d)| (a, d.per_level.map_or(0, |f| f.at(level))))
                .collect();
            s.supply = s
                .abilities
                .iter()
                .filter_map(|&a| rules.abilities.try_get(a))
                .map(|d| d.army_ammo)
                .max()
                .unwrap_or(0);
        }
        let mana_max = match (rules, &sheet.hero) {
            (Some(rules), Some(hero)) if hero.casting_skill > 0 => {
                rules.config.wizard.hero_mana(
                    i32::from(hero.casting_skill),
                    level as i32,
                    hero.mana_base,
                ) + hero.item_spell_skill
                    + compute(Stat::CasterMana, 0, &mods)
            }
            (Some(rules), hero) => {
                let own = caster_mana_with(&sheet.abilities, stat(Stat::CasterMana), rules);
                let items = hero.as_ref().map_or(0, |h| h.item_spell_skill);
                own + if own > 0 { items } else { 0 }
            }
            _ => 0,
        } + self.surge_mana;
        let shot_mana = rules.map_or(1, |r| r.battle.shot_mana).max(1);
        let mut ammo_max = stat(Stat::Ammo);
        if let (Some(rules), Some(hero)) = (rules, &sheet.hero) {
            if ammo_max > 0 {
                ammo_max += rules.hero_value("capacity", hero.abilities.capacity, level);
            }
        }
        let own_ammo =
            rules.is_some_and(|r| f4x_def::rules::weapon::shoots_own_ammo(&sheet.abilities, r));
        if sheet.ranged_kind == RangedKind::Magic && mana_max > 0 && !own_ammo {
            ammo_max = mana_max / shot_mana;
        }
        let kind = def.map(|d| d.kind);
        for l in &self.lasting {
            s.enchantments.push(l.spell);
            let of_grants: Vec<Modifier> = rules.map_or_else(Vec::new, |r| {
                let new = l.grants.iter().filter(|a| !s.abilities.contains(a));
                new.flat_map(|&a| f4x_def::rules::weapon::ability_modifiers(a, &s.abilities, r))
                    .collect()
            });
            match rules.map(|r| (r, r.spells.get(l.spell))) {
                Some((rules, def)) if def.arms_only => {
                    let mut mods = l.mods.clone();
                    mods.extend(def.unit_modifiers(l.spell, level, kind));
                    let shot = f4x_def::rules::weapon::drawn_shot_of(&s.abilities, rules);
                    let throws = f4x_def::rules::weapon::only_throws(&s.abilities, rules);
                    def.fit_to_arms(&mut mods, s.own_melee > 0, shot, throws);
                    s.apply(&mods, &l.grants, figures);
                    s.apply_of_battle(l.spell, def, rules, (level, figures));
                    own_flags = s.revoke(def, own_flags, rules);
                }
                Some((rules, def)) => {
                    let mut mods = l.mods.clone();
                    mods.extend(def.unit_modifiers(l.spell, level, kind));
                    s.apply(&mods, &l.grants, figures);
                    s.apply_of_battle(l.spell, def, rules, (level, figures));
                    own_flags = s.revoke(def, own_flags, rules);
                }
                _ => s.apply(&l.mods, &l.grants, figures),
            }
            if !of_grants.is_empty() {
                s.apply(&of_grants, &[], figures);
            }
        }
        for &a in &of_globals.gained {
            if !s.abilities.contains(&a) {
                s.abilities.push(a);
            }
        }
        s.abilities.retain(|a| !of_globals.lost.contains(a));
        for lost in of_ground.lost() {
            s.abilities.retain(|&a| a != lost);
        }
        s.save_rolls = compute(Stat::SaveRolls, 0, &mods).max(0);
        s.thrown_plus = compute(Stat::ThrownToHit, 0, &mods);
        let by_figures = compute(Stat::ThrownByFigures, 0, &mods);
        if by_figures > 0 {
            let extra = (by_figures - self.figures_start as i32 / 2).max(0);
            if extra > 0 {
                let thrown = Ability::new(68 /* thrown */);
                s.own_thrown = s.own_thrown.max(0) + extra;
                if !s.abilities.contains(&thrown) {
                    s.abilities.push(thrown);
                }
            }
        }
        let divisor = compute(Stat::ResolveDivisor, 0, &mods);
        if divisor > 0 {
            let percent = s.own_resistance.max(0) * level as i32 / divisor;
            s.own_to_hit += percent;
            s.own_to_block += percent;
        }
        let drain = compute(Stat::DrainByResistance, 0, &mods);
        if drain > 0 {
            let steals = Ability::new(34 /* life_steal */);
            s.special_level = -(s.special_level.abs() + s.own_resistance.max(0) / drain);
            if !s.abilities.contains(&steals) {
                s.abilities.push(steals);
            }
        }
        if let Some(rules) = rules {
            s.blaze(rules);
        }
        if let Some(rules) = rules {
            if self.owner_has(rules, GlobalEffect::CharmOfLife) {
                s.hits =
                    charm_of_life_hits(s.hits, rules.config.spell_effects.charm_of_life_percent);
            }
        }
        if let Some(rules) = rules {
            s.flags = sync_flags(own_flags, &s.abilities, rules);
            s.throw_if_lifted(rules);
        }
        let per_figure = s.hits + self.extra_hits;
        let hit_points = (self.figures_start as i32 * per_figure - self.lost).max(0);
        if hit_points == 0 || per_figure == 0 {
            s.figures = 0;
            s.front_damage = 0;
        } else {
            s.figures =
                (((hit_points + per_figure - 1) / per_figure) as u32).min(self.figures_start);
            s.front_damage = s.figures as i32 * per_figure - hit_points;
        }
        s.moves_left = (s.moves - self.moves_spent).max(HalfInt::ZERO);
        s.mana = mana_max - self.mana_used;
        let shoots_with_mana = s.ranged_kind == RangedKind::Magic
            && !own_ammo
            && (sheet.hero.is_some_and(|h| h.casting_skill > 0)
                || rules.is_some_and(|r| caster_mana_of(&s.abilities, r) > 0));
        s.ammo = ammo_max + s.ammo_laid - self.ammo_used;
        if shoots_with_mana {
            s.ammo = s.ammo.min(s.mana / shot_mana);
        }
        s.ammo = s.ammo.max(0);
        s
    }
}

fn sync_flags(mut flags: UnitFlags, abilities: &[Ability], rules: &Rules) -> UnitFlags {
    for &a in abilities {
        for &f in &rules.abilities.get(a).flags {
            flags.insert(f);
        }
    }
    if flags.contains(UnitFlag::Grounds) {
        flags = flags.without(UnitFlag::Flies);
    }
    if abilities
        .iter()
        .any(|&a| rules.abilities.get(a).blunts_weapons)
    {
        flags = flags.without(UnitFlag::MagicalWeapon);
    }
    flags
}
