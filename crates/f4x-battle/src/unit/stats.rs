//! The numbers a unit fights with, worked out from what it is, never stored. A unit holds its
//! sheet (what the game handed over), the lasting spells cast on it in the battle, what the
//! battlefield spells ask of it, the ids of the wizards' global enchantments and retorts, and what
//! it has lost, spent and used. Everything else (its level, melee, defence, hit points, figures,
//! moves left, mana) is a function of those and is worked out when asked: the unit keeps the
//! answer only until one of them changes, and the answer is never saved. A spell that goes, a
//! level that rises or a wizard that loses an enchantment changes the inputs; nothing is taken
//! off again.
//!
//! The order is: the definition's numbers with the unit's own modifiers, its level's, a hero's and
//! its wizard's global enchantments' in one sum; then the lasting spells of the battle one after
//! another; the life steal's extra hit points; the battlefield spells' request.
//!
//! Tests: `tests/it/c2_invariant.rs` over the matrix, `c13_fields.rs`; `f4x-core`'s `c9_battle.rs`.

use std::sync::{Arc, OnceLock};

use f4x_def::content::Content;
use f4x_def::half_int::HalfInt;
use f4x_def::rules::damage_type::{DamageTypes, RangedKind};
use f4x_def::rules::effects::{CombatRole, Effect, Trigger};
use f4x_def::rules::facts::{eval, Facts};
use f4x_def::rules::global_effect::{charm_of_life_hits, GlobalEffect};
use f4x_def::rules::hook_name::HEROISM;
use f4x_def::rules::retort_stat::stat_with;
use f4x_def::rules::stats::{
    compute, compute_half, passive_modifiers, thrown_modifiers, ModOp, Modifier, Source, Stat,
};
use f4x_def::rules::unit_flag::{UnitFlag, UnitFlags};
use f4x_def::rules::{Ability, MovementType, Rules, SpellId, UnitDef, UnitKind};

use super::sheet::WizardSheet;
use super::BattleUnit;
use crate::Side;
use f4x_def::rules::weapon::{caster_mana_of, caster_mana_with, ranged_kind_of, weapon_shot_of};

/// What a unit fights with now.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stats {
    /// Its own numbers: what the battlefield adds is not in them (`Battle::now`).
    pub own_melee: i32,
    pub own_ranged: i32,
    /// The thrown, breath or gaze attack (`Stat::Thrown`), made first in melee.
    pub own_thrown: i32,
    /// The second thrown or breath attack (`Stat::ThrownSecond`), made after the first.
    pub own_thrown_second: i32,
    pub own_defense: i32,
    pub own_resistance: i32,
    /// Pluses to hit (each ten percentage points).
    pub own_to_hit: i32,
    /// Pluses to hit that only the melee attack gets, and only the ranged or thrown attack.
    pub melee_plus: i32,
    pub ranged_plus: i32,
    /// Of the dice of the melee and of the ranged attack, the ones made of damage types.
    pub melee_parts: Vec<(i32, DamageTypes)>,
    pub ranged_parts: Vec<(i32, DamageTypes)>,
    /// The same for the thrown attack.
    pub thrown_parts: Vec<(i32, DamageTypes)>,
    pub own_to_block: i32,
    /// Percent more to block, on top of the pluses (`Stat::BlockPercent`).
    pub own_block_percent: i32,
    /// Hit points of one figure, with the extra ones life steal gave.
    pub hits: i32,
    pub moves: HalfInt,
    pub special_level: i32,
    pub poison: i32,
    pub ranged_kind: RangedKind,
    pub flags: UnitFlags,
    pub abilities: Vec<Ability>,
    /// Of those, the ones an item or a lasting spell gives.
    pub granted: Vec<Ability>,
    /// Of those, the ones a weapon alone gives ([`super::sheet::WeaponAbility`]).
    pub weapon_bound: Vec<super::sheet::WeaponAbility>,
    /// The ids of its lasting spells: overland and of this battle.
    pub enchantments: Vec<SpellId>,
    /// A hero's Leadership and Prayermaster at its level, 0 for anything else.
    pub leadership: i32,
    pub prayermaster: i32,
    /// A hero's army abilities at its level: ranged attack, defence, fantastic creatures' steps,
    /// half moves and shots.
    pub beacon: i32,
    pub barrier: i32,
    pub linker: i32,
    pub logistics: i32,
    pub supply: i32,
    /// A hero's Battlemage: the mana a melee attack gives back.
    pub battlemage: i32,
    /// A hero's Warlord abilities that act on others or on its own damage (auras, Rampage,
    /// Irresistible Charge), with their value at its level.
    pub hero_values: Vec<(Ability, i32)>,
    /// Figures alive and the damage on the front one, from what the unit has lost.
    pub figures: u32,
    pub front_damage: i32,
    pub moves_left: HalfInt,
    /// Shots left: a spell caster's shots follow its mana.
    pub ammo: i32,
    pub mana: i32,
}

impl Stats {
    /// One lasting spell's modifiers and abilities on the numbers worked out so far.
    pub fn apply(&mut self, mods: &[Modifier], grants: &[Ability]) {
        let comp = |stat: Stat, base: i32| compute(stat, base, mods);
        self.own_melee = comp(Stat::Melee, self.own_melee);
        self.own_ranged = comp(Stat::Ranged, self.own_ranged);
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
        self.own_defense = comp(Stat::Defense, self.own_defense);
        self.own_resistance = comp(Stat::Resistance, self.own_resistance);
        self.own_to_hit = comp(Stat::ToHit, self.own_to_hit);
        self.own_to_block = comp(Stat::ToBlock, self.own_to_block);
        self.own_block_percent = comp(Stat::BlockPercent, self.own_block_percent);
        self.hits = comp(Stat::MaxHp, self.hits).max(1);
        self.moves = compute_half(Stat::Moves, self.moves, mods).max(HalfInt::ZERO);
        for g in grants {
            // A spell gives it to every attack, whatever weapon also does.
            self.weapon_bound.retain(|b| b.ability != *g);
            if !self.abilities.contains(g) {
                self.abilities.push(*g);
            }
        }
    }
}

/// The unit's content handle and its answer, neither of which is saved or counts in its equality.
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
    /// Give the unit the content it reads definitions from.
    pub fn bind(&mut self, content: &Arc<Content>) {
        self.memo.rules = Some(Arc::clone(content));
        self.memo.clear();
    }

    /// The race of the unit's kind (Goblin Horde and Pox Host tell their own race by it).
    pub fn race(&self) -> Option<f4x_def::rules::RaceId> {
        self.rules().and_then(|r| self.def(r)).and_then(|d| d.race)
    }

    fn rules(&self) -> Option<&Rules> {
        self.memo.rules.as_deref().map(|c| &c.rules)
    }

    fn def<'a>(&self, rules: &'a Rules) -> Option<&'a UnitDef> {
        self.unit_id.map(|id| rules.units.get(id))
    }

    /// The unit's experience level: what its experience gives, lifted to Elite by Heroism, then by
    /// one each for its wizard's retorts (Warlord) and Crusade, which leave the undead and
    /// creatures alone, and held to the last level of its path. 0 for a unit without a path.
    pub fn level(&self) -> usize {
        self.rules().map_or(0, |rules| self.level_in(rules))
    }

    fn level_in(&self, rules: &Rules) -> usize {
        let Some(def) = self.def(rules) else {
            return 0;
        };
        let Some(path) = def.level_path.map(|p| rules.level_paths.get(p)) else {
            return 0;
        };
        let mut level = rules.xp_level(def, self.sheet.xp);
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

    /// The wizard the unit belongs to.
    fn owner(&self) -> &WizardSheet {
        &self.wizards[self.sheet.home.index()]
    }

    /// The modifiers of the unit's level path for these levels. A level's attack plus only counts
    /// for a unit that has the attack.
    fn level_modifiers(
        def: &UnitDef,
        rules: &Rules,
        levels: std::ops::Range<usize>,
    ) -> Vec<Modifier> {
        let Some(path) = def.level_path.map(|p| rules.level_paths.get(p)) else {
            return Vec::new();
        };
        let mut mods = Vec::new();
        for i in levels {
            if let Some(effects) = path.level(i) {
                mods.extend(
                    passive_modifiers(effects, Source::Level(i as u8))
                        .into_iter()
                        .filter(|m| {
                            !matches!(m.stat, Stat::Melee | Stat::Ranged) || def.has_attack(m.stat)
                        }),
                );
            }
        }
        mods
    }

    /// What the owner's global enchantments do to the unit: the passive rules whose condition it
    /// meets.
    fn global_modifiers(&self, rules: &Rules, def: Option<&UnitDef>) -> Vec<Modifier> {
        let owner = self.owner();
        let opponent = &self.wizards[self.sheet.home.other().index()];
        let reforms_of = |w: &WizardSheet| -> Vec<SpellId> {
            w.known
                .iter()
                .copied()
                .filter(|&s| rules.spells.try_get(s).is_some_and(|d| d.reform))
                .collect()
        };
        // The reforms the wizard knows act on its units through the rules aimed at them, and the
        // ones its opponent knows through the rules aimed at their enemies'.
        let reforms = reforms_of(owner);
        let enemy_reforms = reforms_of(opponent);
        if owner.globals.is_empty() && reforms.is_empty() && enemy_reforms.is_empty() {
            return Vec::new();
        }
        // The facts of a rule are about its own wizard: the side it fights, its home race, the
        // city of the fight against the races it holds.
        let facts_for = |w: &WizardSheet, side: Side| {
            let city = w.site_race;
            Facts {
                abilities: self.sheet.abilities.clone(),
                realm: self.realm,
                // The undead are not normal units: Holy Arms and Crusade pass them by.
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
                of_home_race: w.home_race.is_some() && def.is_some_and(|d| d.race == w.home_race),
                at_city_of_home_race: city.is_some() && city == w.home_race,
                at_city_of_held_race: city.is_some()
                    && (city == w.home_race || city.is_some_and(|c| w.races.contains(&c))),
                ..Facts::default()
            }
        };
        let own_facts = facts_for(owner, self.sheet.home);
        let enemy_facts = facts_for(opponent, self.sheet.home.other());
        let mut mods = Vec::new();
        let of_globals = owner.globals.iter().map(|&s| (s, false, false));
        let of_reforms = reforms.iter().map(|&s| (s, true, false));
        let of_enemy = enemy_reforms.iter().map(|&s| (s, true, true));
        for (spell, reform, enemy) in of_globals.chain(of_reforms).chain(of_enemy) {
            let spell_def = rules.spells.get(spell);
            let facts = if enemy { &enemy_facts } else { &own_facts };
            let aimed = if enemy {
                f4x_def::rules::effects::TargetSel::AllEnemyUnits
            } else {
                f4x_def::rules::effects::TargetSel::AllOwnUnits
            };
            for rule in &spell_def.effects {
                if rule.when != Trigger::Passive || !eval(&rule.condition, facts) {
                    continue;
                }
                if reform && rule.target != aimed {
                    continue;
                }
                if let Effect::Modify {
                    stat,
                    op,
                    value,
                    types,
                } = rule.effect
                {
                    mods.push(
                        Modifier::amount(stat, op, value, Source::Spell(spell)).of_types(types),
                    );
                }
            }
        }
        mods
    }

    /// Whether a global enchantment of the owner has the effect.
    fn owner_has(&self, rules: &Rules, effect: GlobalEffect) -> bool {
        self.owner()
            .globals
            .iter()
            .any(|&s| effect.is_in(rules.spells.get(s)))
    }

    /// Wind Mastery (our rule): ships and fliers of a wizard who keeps it go further; those of a
    /// wizard without it, while anyone else keeps it, less far (`wind_mastery_*_percent` of
    /// `rules.ron`).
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

    fn derive(&self) -> Stats {
        let sheet = &self.sheet;
        let rules = self.rules();
        let def = rules.and_then(|r| self.def(r));
        let mut mods = sheet.modifiers.clone();
        let mut level = 0;
        if let (Some(rules), Some(def)) = (rules, def) {
            level = self.level_in(rules);
            if let Some(hero) = &sheet.hero {
                let magic = ranged_kind_of(&sheet.abilities, rules);
                mods.extend(hero.abilities.modifiers(rules, level, magic));
            }
            mods.extend(Self::level_modifiers(def, rules, 0..level + 1));
        }
        if let Some(rules) = rules {
            mods.extend(self.global_modifiers(rules, def));
        }
        let stat = |s: Stat| compute(s, sheet.number(s), &mods);
        let typed = |s: Stat| {
            mods.iter()
                .filter(|m| m.stat == s && m.op == ModOp::Add && !m.types.is_empty())
                .map(|m| (m.value.floor(), m.types))
                .collect::<Vec<_>>()
        };
        let mut s = Stats::default();
        // What the weapons' metal adds to the attacks and the defence.
        let extra = rules.map_or(0, |r| r.battle.weapon_bonus(self.weapon_quality));
        let physical_shot = rules.is_some_and(|r| weapon_shot_of(&sheet.abilities, r).is_some());
        let lucky = rules
            .filter(|_| sheet.abilities.contains(&Ability::new(38 /* lucky */)))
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
        s.own_thrown = if thrown > 0 && thrown_weapon {
            thrown + extra
        } else {
            thrown
        };
        s.own_defense = stat(Stat::Defense) + extra;
        s.own_resistance = stat(Stat::Resistance) + lucky.resistance;
        s.own_to_hit = stat(Stat::ToHit) + lucky.to_hit;
        s.own_to_block = stat(Stat::ToBlock) + lucky.to_block;
        s.own_block_percent = stat(Stat::BlockPercent);
        s.melee_plus = stat(Stat::MeleeToHit);
        s.ranged_plus = stat(Stat::RangedToHit);
        s.melee_parts = typed(Stat::Melee);
        // Only the arrows and stones carry such dice, not a spell shot (it gets no bonus).
        s.ranged_parts = if physical_shot {
            typed(Stat::Ranged)
        } else {
            Vec::new()
        };
        // A thrown weapon carries the dice too; a breath does not.
        s.thrown_parts = if thrown_weapon {
            let mut parts = typed(Stat::Thrown);
            parts.extend(typed(Stat::Ranged));
            parts
        } else {
            Vec::new()
        };
        s.hits = stat(Stat::MaxHp).max(1);
        s.special_level = stat(Stat::SpecialLevel);
        s.poison = stat(Stat::Poison);
        s.ranged_kind = sheet.ranged_kind;
        s.abilities = sheet.abilities.clone();
        s.granted = sheet.granted.clone();
        s.weapon_bound = sheet.weapon_bound.clone();
        // Shadow: a throw at a share of the melee strength, for a unit with no thrown attack; it
        // takes the place of a thrown weapon.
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
        s.flags = sheet.flags;
        if let Some(rules) = rules {
            s.flags = sync_flags(s.flags, &s.abilities, rules);
            if !self.undead && self.owner_has(rules, GlobalEffect::HolyArms) {
                s.flags.insert(UnitFlag::MagicalWeapon);
            }
        }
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
        // What the pools can hold, before the battle's own spells change the unit.
        let mana_max = match (rules, &sheet.hero) {
            (Some(rules), Some(hero)) if hero.casting_skill > 0 => {
                rules.config.wizard.hero_mana(
                    i32::from(hero.casting_skill),
                    level as i32,
                    hero.mana_base,
                ) + hero.item_spell_skill
            }
            (Some(rules), _) => caster_mana_with(&sheet.abilities, stat(Stat::CasterMana), rules),
            _ => 0,
        };
        let shot_mana = rules.map_or(1, |r| r.battle.shot_mana).max(1);
        let mut ammo_max = stat(Stat::Ammo);
        // Capacity: more shots for a unit that has some.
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
        // The battle's lasting spells, one after another.
        for l in &self.lasting {
            s.enchantments.push(l.spell);
            match rules.map(|r| (r, r.spells.get(l.spell))) {
                Some((rules, def)) if def.arms_only => {
                    let mut mods = l.mods.clone();
                    mods.extend(def.level_modifiers(l.spell, level));
                    let shot = f4x_def::rules::weapon::drawn_shot_of(&s.abilities, rules);
                    def.fit_to_arms(&mut mods, s.own_melee > 0, shot);
                    s.apply(&mods, &l.grants);
                }
                Some((_, def)) => {
                    let mut mods = l.mods.clone();
                    mods.extend(def.level_modifiers(l.spell, level));
                    s.apply(&mods, &l.grants);
                }
                _ => s.apply(&l.mods, &l.grants),
            }
        }
        // Charm of Life comes last, on the hits with all the other bonuses in.
        if let Some(rules) = rules {
            if self.owner_has(rules, GlobalEffect::CharmOfLife) {
                s.hits =
                    charm_of_life_hits(s.hits, rules.config.spell_effects.charm_of_life_percent);
            }
        }
        if let Some(rules) = rules {
            s.flags = sync_flags(s.flags, &s.abilities, rules);
        }
        // What the unit has lost, spent and used, on what it can hold now.
        // Life steal's extra hits sit on top of each figure's own, for this battle only; they are
        // not among the unit's hits. What the damage taken leaves is what it can hold now.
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
        s.ammo = ammo_max - self.ammo_used;
        if shoots_with_mana {
            s.ammo = s.ammo.min(s.mana / shot_mana);
        }
        s.ammo = s.ammo.max(0);
        s
    }
}

/// The flags the battle reads, brought in line with the abilities. A web or sleep grounds a flyer.
fn sync_flags(mut flags: UnitFlags, abilities: &[Ability], rules: &Rules) -> UnitFlags {
    for &a in abilities {
        for &f in &rules.abilities.get(a).flags {
            flags.insert(f);
        }
    }
    if flags.contains(UnitFlag::Grounds) {
        flags = flags.without(UnitFlag::Flies);
    }
    flags
}
