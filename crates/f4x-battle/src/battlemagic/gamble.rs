//! Apocalypse and Mystic Surge: the spells that draw what they do.

use f4x_def::id::PlayerId;
use f4x_def::rules::battle_number::SurgeGift;
use f4x_def::rules::damage_type::RangedKind;
use f4x_def::rules::effects::{Effect, EffectRule, Trigger};
use f4x_def::rules::mutation::Mutation;
use f4x_def::rules::stats::{ModOp, Modifier, Source, Stat};
use f4x_def::rules::unit_effect::UnitEffect;
use f4x_def::rules::weapon::{focus_turns_thrown, has_magic_or_breath, ranged_kind_of};
use f4x_def::rules::{Ability, Realm, SpellId, SpellSave, UnitKind};

use crate::battle::{Battle, BattleEvent, Side};
use crate::battlemagic::spell_type::SpellType;
use crate::unit::{BattleUnit, Kept, WarpKind};

const CHAOS_PICTURE: [u8; 8] = [1, 2, 3, 6, 5, 4, 0, 7];

impl Battle {
    pub fn lay_enchantment(&mut self, target: usize, spell: SpellId, caster: PlayerId) {
        if self.units[target].enchantments.contains(&spell) {
            return;
        }
        let def = self.content.rules.spells.get(spell).clone();
        let (mut mods, grants) = match SpellType::of(spell, &def) {
            Some(SpellType::Enchant { mods, grants, .. }) => (mods, grants),
            _ => {
                let mut mods = Vec::new();
                let mut grants = Vec::new();
                let facts = self.facts_of(&self.units[target]);
                let holds = |r: &&EffectRule| {
                    r.when == Trigger::Passive && f4x_def::rules::facts::eval(&r.condition, &facts)
                };
                for r in def.effects.iter().filter(holds) {
                    match &r.effect {
                        Effect::Modify {
                            stat, op, value, ..
                        } => mods.push(f4x_def::rules::stats::Modifier::amount(
                            *stat,
                            *op,
                            *value,
                            f4x_def::rules::stats::Source::Spell(spell),
                        )),
                        Effect::GrantAbility(a) => grants.push(*a),
                        _ => {}
                    }
                }
                (mods, grants)
            }
        };
        if UnitEffect::of(&def) == Some(UnitEffect::FocusMagic) {
            mods.extend(self.focus_mods(spell, target));
        }
        mods.extend(self.extra_mods(spell, target));
        let (mut mods, mut grants) = (mods, grants);
        self.draw_shot(spell, target, &mut mods, &mut grants);
        self.enchant_unit(target, spell, caster, &mods, &grants);
    }

    /// The ranged attack a spell draws for a unit that has none.
    pub(crate) fn draw_shot(
        &mut self,
        spell: SpellId,
        target: usize,
        mods: &mut Vec<Modifier>,
        grants: &mut Vec<Ability>,
    ) {
        let content = self.content.arc();
        let Some(shot) = &content.rules.spells.get(spell).random_shot else {
            return;
        };
        if self.units[target].own_ranged > 0 || shot.kinds.is_empty() {
            return;
        }
        let kind = shot.kinds[self.roll(shot.kinds.len() as u32) as usize - 1];
        let strength = self.roll(shot.most.max(1)) as i32;
        let from = Source::Spell(spell);
        mods.push(Modifier::new(Stat::Ranged, ModOp::Add, strength, from));
        grants.push(kind);
        let shoots = ranged_kind_of(&[kind], &content.rules);
        self.units[target].put_ranged_kind(shoots);
    }

    /// What the conditions of an enchantment are asked of.
    fn facts_of(&self, unit: &BattleUnit) -> f4x_def::rules::facts::Facts {
        let kind = match self.source_kind(unit) {
            _ if unit.undead => Some(UnitKind::Undead),
            Some((kind, _)) => Some(kind),
            None => unit.unit_id.map(|id| self.content.rules.units.get(id).kind),
        };
        f4x_def::rules::facts::Facts {
            abilities: unit.abilities.clone(),
            realm: unit.realm,
            kind,
            in_battle: true,
            level: Some(unit.level()),
            ..Default::default()
        }
    }

    fn focus_mods(&mut self, spell: SpellId, target: usize) -> Vec<Modifier> {
        let numbers = self.content.rules.config.spell_effects.focus_magic;
        let unit = &self.units[target];
        let magic = has_magic_or_breath(&unit.abilities, &self.content.rules);
        let (ranged, thrown, ammo, kind) = (
            unit.own_ranged,
            unit.own_thrown,
            unit.ammo,
            unit.ranged_kind,
        );
        let mut mods = Vec::new();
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
        if magic {
            add(Stat::Ranged, numbers.ranged);
        } else {
            let turned = focus_turns_thrown(&unit.abilities, &self.content.rules);
            let made = if turned {
                numbers.least.max(thrown)
            } else {
                numbers.least
            };
            add(Stat::Ranged, made - ranged);
            turned_thrown = turned;
            if ammo == 0 {
                add(Stat::Ammo, numbers.ammo);
            }
            if kind == RangedKind::None {
                self.units[target].put_ranged_kind(RangedKind::Magic);
            }
        }
        if turned_thrown {
            for stat in [Stat::Thrown, Stat::ThrownSecond] {
                mods.push(Modifier::new(stat, ModOp::Set, 0, Source::Spell(spell)));
            }
        }
        mods
    }

    pub(crate) fn surge(&mut self, target: usize, caster: PlayerId) {
        let numbers = self.content.rules.battle.spells.mystic_surge.clone();
        self.units[target].surged = true;
        self.units[target].unhealable |= !numbers.healable;
        for _ in 0..numbers.outcomes {
            let drawn = self.roll(numbers.outcomes) as usize - 1;
            let spells = &self.content.rules.spells;
            let spell = numbers.pool.get(drawn).copied();
            if let Some(spell) = spell.filter(|s| !spells.is_off(s.num())) {
                self.lay_enchantment(target, spell, caster);
            }
            let gift = drawn.checked_sub(numbers.pool.len());
            if let Some(&gift) = gift.and_then(|at| numbers.gifts.get(at)) {
                self.surge_gift(target, caster, gift);
            }
            if self.roll(100) > numbers.again_percent {
                break;
            }
        }
        if let Some(arms) = numbers.arms_become {
            let unit = &self.units[target];
            if unit.weapon_quality >= arms.weapons && unit.has(arms.armor) {
                self.enchant_for_good(target, arms.spell, caster);
            }
        }
        self.finish_changes(target);
    }

    fn surge_gift(&mut self, target: usize, caster: PlayerId, gift: SurgeGift) {
        let content = self.content.arc();
        match gift {
            SurgeGift::Weapons(quality) => {
                let unit = &mut self.units[target];
                if unit.weapon_quality < quality {
                    unit.weapon_quality = quality;
                    unit.keeps.push(Kept::Weapons(quality));
                }
            }
            SurgeGift::Armor(armor) => {
                let unit = &mut self.units[target];
                if !unit.has(armor) {
                    unit.confer(&content.rules, armor);
                    unit.keeps.push(Kept::Armor(armor));
                }
            }
            SurgeGift::Change(change) => self.change_for_good(target, change),
            SurgeGift::Enchant { spell, heroes } => {
                if heroes
                    || self.source_kind(&self.units[target]).map(|k| k.0) != Some(UnitKind::Hero)
                {
                    self.enchant_for_good(target, spell, caster);
                }
            }
            SurgeGift::WarpResistance { percent } => {
                let had = self.units[target].warped.contains(&WarpKind::Resistance);
                let warp = UnitEffect::WarpCreature.spell_in(&content.rules);
                if let Some(warp) = warp.filter(|_| !had) {
                    if self.roll(100) <= percent {
                        self.warp_in_one_way(target, warp, caster, WarpKind::Resistance);
                    }
                }
            }
            SurgeGift::Animated => {
                if let Some(bonus) = content.rules.battle.changes.animate_bonus {
                    self.animate_unit(target, bonus);
                    self.units[target].realm = Some(Realm::Death);
                }
            }
        }
    }

    /// Lays an enchantment that stays with the unit after the battle.
    fn enchant_for_good(&mut self, target: usize, spell: SpellId, caster: PlayerId) {
        let off = self.content.rules.spells.is_off(spell.num());
        if !off && !self.units[target].enchantments.contains(&spell) {
            self.lay_enchantment(target, spell, caster);
            self.units[target].keeps.push(Kept::Enchant(spell, caster));
        }
    }

    fn change_for_good(&mut self, target: usize, change: Mutation) {
        if self.change_unit(target, change) {
            self.units[target].keeps.push(Kept::Change(change));
        }
    }

    /// Doom Mastery makes one change of its wizard's unit all three.
    fn finish_changes(&mut self, target: usize) {
        let rules = self.content.rules.config.abilities.mutation.clone();
        let owner = self.player_of(self.units[target].side);
        let every = rules
            .every_change_under
            .is_some_and(|spell| self.caster_has_global(owner, spell));
        if every && self.units[target].has(rules.mutated) {
            for change in [Mutation::Armor, Mutation::Wings, Mutation::Breath] {
                self.change_for_good(target, change);
            }
        }
    }

    pub(crate) fn is_surge(&self, spell: SpellId) -> bool {
        UnitEffect::of(self.content.rules.spells.get(spell)) == Some(UnitEffect::MysticSurge)
    }

    pub(crate) fn apocalypse(&mut self, side: Side, player: PlayerId) -> Vec<BattleEvent> {
        let numbers = self.content.rules.battle.spells.apocalypse;
        let below = Some(
            self.content
                .rules
                .battle
                .spells
                .call_chaos
                .disintegrate_below,
        );
        let mut events = Vec::new();
        for t in self.enemies_of(side) {
            let roll = self.roll(8);
            events.push(BattleEvent::ChaosCalled {
                unit: t,
                outcome: CHAOS_PICTURE[(roll - 1) as usize],
            });
            match roll {
                1 => {
                    let healed = self.units[t].heal_points(numbers.exaltation, true);
                    events.push(BattleEvent::SpellHealed { unit: t, healed });
                }
                2 => {
                    if let Some(spell) = UnitEffect::ChaosChannels.spell_in(&self.content.rules) {
                        events.extend(self.channel_event(spell, t));
                    }
                }
                3 => {
                    let warped = self.units[t].warp.is_some();
                    let spell = self.content.rules.spells.id_numbered(numbers.warp.num());
                    if let Some(spell) = spell.filter(|_| !self.units[t].is_fantastic() && !warped)
                    {
                        let def = self.content.rules.spells.get(spell).clone();
                        let save = SpellSave {
                            undead_resist_percent: None,
                            resist_percent: None,
                            modifier: numbers.warp_modifier,
                            types: Vec::new(),
                        };
                        events.extend(self.warp_creature(spell, &def, t, player, Some(&save)));
                    }
                }
                4..=6 => {
                    let id = numbers.strikes[roll as usize - 4];
                    if let Some((strength, types, traits)) = self.damage_of(id) {
                        events.extend(self.strike(side, &[t], strength, types, &traits));
                    }
                }
                7 => {
                    if let Some(spell) = self
                        .content
                        .rules
                        .spells
                        .id_numbered(numbers.confusion.num())
                    {
                        self.lay_enchantment(t, spell, player);
                        events.push(BattleEvent::SpellEnchanted { unit: t, spell });
                    }
                }
                _ => {
                    let modifier = numbers.disintegrate_modifier;
                    if let Some(d) = self.spell_slay(t, Realm::Chaos, modifier, &[], below) {
                        events.push(BattleEvent::SpellSlew {
                            unit: t,
                            kills: d.kills,
                        });
                        if !self.units[t].is_active() {
                            events.push(BattleEvent::UnitDied { unit: t });
                        }
                    }
                }
            }
        }
        events
    }
}
