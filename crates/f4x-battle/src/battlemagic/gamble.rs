//! Apocalypse and Mystic Surge: the spells that draw what they do.

use f4x_def::id::PlayerId;
use f4x_def::rules::damage_type::RangedKind;
use f4x_def::rules::effects::Effect;
use f4x_def::rules::effects::Trigger;
use f4x_def::rules::stats::{ModOp, Modifier, Source, Stat};
use f4x_def::rules::unit_effect::UnitEffect;
use f4x_def::rules::weapon::{focus_turns_thrown, has_magic_or_breath};
use f4x_def::rules::{Realm, SpellId, SpellSave};

use crate::battle::{Battle, BattleEvent, Side};
use crate::battlemagic::spell_type::SpellType;

/// The outcome of Call Chaos that looks like each of Apocalypse's eight (`ChaosCalled` carries
/// Call Chaos's numbers): Confusion shows no picture.
const CHAOS_PICTURE: [u8; 8] = [1, 2, 3, 6, 5, 4, 0, 7];

impl Battle {
    /// Put the lasting spell `spell` on a unit as a spell of the battle does, with no save: what
    /// Mystic Surge draws and the Confusion of Apocalypse. A spell the unit carries already does
    /// nothing. A bonus that is for creatures (Land Linking) is given too: the units it is used
    /// on here are creatures or become ones.
    pub(crate) fn lay_enchantment(&mut self, target: usize, spell: SpellId, caster: PlayerId) {
        if self.units[target].enchantments.contains(&spell) {
            return;
        }
        let def = self.content.rules.spells.get(spell).clone();
        let (mut mods, grants) = match SpellType::of(spell, &def) {
            Some(SpellType::Enchant { mods, grants, .. }) => (mods, grants),
            _ => {
                let mut mods = Vec::new();
                let mut grants = Vec::new();
                for r in def.effects.iter().filter(|r| r.when == Trigger::Passive) {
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
        self.enchant_unit(target, spell, caster, &mods, &grants);
    }

    /// Focus Magic drawn in battle: what it gives overland (`World::focus_bonuses`), on the
    /// unit as it stands.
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
            // A thrown weapon becomes the bolt, of the strength it had.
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
            mods.push(Modifier::new(
                Stat::Thrown,
                ModOp::Set,
                0,
                Source::Spell(spell),
            ));
        }
        mods
    }

    /// Mystic Surge takes hold of a unit: it is a creature from now on, and draws enchantments.
    pub(crate) fn surge(&mut self, target: usize, caster: PlayerId) {
        self.units[target].surged = true;
        let numbers = self.content.rules.battle.spells.mystic_surge.clone();
        let spells = &self.content.rules.spells;
        let pool: Vec<Option<SpellId>> = numbers
            .pool
            .iter()
            .map(|id| spells.iter().find(|(_, d)| d.id == *id).map(|(s, _)| s))
            .collect();
        // At most one draw for each outcome: the draws end by chance long before.
        for _ in 0..numbers.outcomes {
            let drawn = self.roll(numbers.outcomes) as usize - 1;
            if let Some(Some(spell)) = pool.get(drawn) {
                self.lay_enchantment(target, *spell, caster);
            }
            if self.roll(100) > numbers.again_percent {
                break;
            }
        }
    }

    /// Whether the spell is Mystic Surge: it cannot be dispelled.
    pub(crate) fn is_surge(&self, spell: SpellId) -> bool {
        UnitEffect::of(self.content.rules.spells.get(spell)) == Some(UnitEffect::MysticSurge)
    }

    /// Apocalypse: each enemy unit gets one of eight things at random: Exaltation, Chaos
    /// Channels, a strong Warp Creature, a Doom Bolt, Warp Lightning, a Flame Strike, a
    /// Confusion it cannot resist, or Disintegrate (the numbers are `spells.apocalypse` of
    /// `battle.ron`).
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
                    let spell = self.content.rules.spells.id_numbered(88) /* warp_creature */;
                    if let Some(spell) = spell.filter(|_| !self.units[t].is_fantastic() && !warped)
                    {
                        let def = self.content.rules.spells.get(spell).clone();
                        let save = SpellSave {
                            modifier: numbers.warp_modifier,
                            types: Vec::new(),
                        };
                        events.extend(self.warp_creature(spell, &def, t, player, Some(&save)));
                    }
                }
                4..=6 => {
                    let id = match roll {
                        4 => SpellId::new(103), /* doom_bolt */
                        5 => SpellId::new(100), /* warp_lightning */
                        _ => SpellId::new(108), /* flame_strike */
                    };
                    if let Some((strength, types, traits)) = self.damage_of(id) {
                        events.extend(self.strike(&[t], strength, types, &traits));
                    }
                }
                7 => {
                    if let Some(spell) = self.content.rules.spells.id_numbered(45)
                    /* confusion */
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
