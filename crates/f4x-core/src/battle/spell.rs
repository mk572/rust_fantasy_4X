//! Casting in a battle: which spells a wizard can cast there, what they cost, and what they do.
//!
//! The rules follow the original's `Combat_Cast_Spell` and `Combat_Cast_Apply_Spell_Effect`:
//! - The wizard casts one spell on each of their turns, from the spells they know that can be
//!   cast in battle. A spell costs its price (before the overland five-fold), less the usual
//!   reductions, out of the casting skill they have for the whole battle, and the reserve pays
//!   that times the range multiplier (`f4x_battle::battlemagic::caster::range_percent`).
//! - A bolt, a dispel, Counter Magic and Banish take extra mana: the more put in, the stronger the
//!   spell (one more strength per `mana_per_point` mana for a bolt; a dispel's strength is the
//!   mana; Counter Magic's reserve is the mana).
//! - The enemy's Counter Magic reserve then tries to stop the spell: a dispel of the reserve's
//!   strength against the mana put in. The attempt drains the reserve either way, and a stopped
//!   spell still costs its mana and the wizard's turn.
//! - Lasting spells on units last until the battle ends; a dispel can take them off. A curse
//!   (`SpellDef::save`) first gives its target a resistance check.
//! - Battlefield enchantments (`field.rs`) stay up for the battle.
//!
//! Not here: the effect of a cast that needs nothing outside the battle (`f4x_battle`'s
//! `battlemagic/spell.rs`, `Battle::apply_spell`; here the effects that reach the overland units:
//! Animate and Raise Dead, Chaos Channels, Call Chaos, Dispel), the spells whose effects are not in
//! the game, the node counter and the heroes' own casting.
//!
//! Tests: in battle/tests.rs, on whole battles.

use crate::world::rng::GameRng;
use rand::RngCore as _;
use rand::SeedableRng;
use rand_pcg::Pcg64Mcg;

use super::field::Field;
use super::{BattleError, BattleEvent, Side};
use crate::player::PlayerId;
use crate::rules::SpellId;
use crate::spell::unit_effect::UnitEffect;
use crate::world::{DispelSite, Event, World};
use f4x_battle::battlemagic::caster::SpellAim;
use f4x_battle::battlemagic::spell_type::warp_mods;
pub use f4x_battle::battlemagic::spell_type::{
    slay_allows, BattleEffect, BattleSpell, CityWall, DamageOdds, LegalCast, SpellType,
    BATTLE_EFFECT,
};
use f4x_battle::battlemagic::wizard_cast::PendingCast;
use f4x_def::rules::realm::Realm;

mod unit_cast;
pub use unit_cast::{SpellSource, UnitSpell};

impl World {
    /// The spells `player` knows that can be cast in a battle, in the order of the spell list. While
    /// the player is in a battle, `castable` says whether the wizard can cast each now (the battle
    /// says: `Battle::battle_spells`).
    pub fn battle_spells(&self, player: PlayerId) -> Vec<BattleSpell> {
        if let Some(battle) = self.battle() {
            if let Some(side) = battle.side_of(player) {
                return battle.battle_spells(side);
            }
        }
        let Some(magic) = self.wizard(player) else {
            return Vec::new();
        };
        magic
            .known()
            .iter()
            .filter_map(|&spell| {
                let def = self.content.rules.spells.get(spell);
                let kind = SpellType::of(spell, def)?;
                Some(BattleSpell {
                    spell,
                    cost: self.casting_cost(player, spell, true),
                    takes_extra_mana: kind.takes_extra_mana(),
                    target: def.target,
                    castable: false,
                })
            })
            .collect()
    }

    /// The most mana the wizard can put into the spell now (its cost, if it takes no extra).
    pub fn battle_spell_most_mana(&self, player: PlayerId, spell: SpellId) -> i32 {
        let Some(battle) = self.battle() else {
            return 0;
        };
        battle
            .side_of(player)
            .map_or(0, |side| battle.spell_most_mana(side, spell))
    }

    /// The casts the wizard of the side to play may make now (`Battle::legal_casts`).
    pub fn legal_battle_casts(&self) -> Vec<LegalCast> {
        self.battle().map_or_else(Vec::new, |b| b.legal_casts())
    }

    /// The wizard whose turn it is casts a spell.
    pub(super) fn battle_cast(
        &mut self,
        spell: SpellId,
        aim: SpellAim,
        mana: u32,
        rng: &mut GameRng,
    ) -> Result<Vec<Event>, BattleError> {
        let battle = &mut self.battle.as_mut().ok_or(BattleError::Over)?.battle;
        let casting = battle.cast(spell, aim, mana)?;
        Ok(self.finish_battle_cast(casting, rng))
    }

    /// What a cast gives the world: the effects on the overland units that the battle left to
    /// it, the events with the notices of what was dispelled, and the end of the battle.
    pub(super) fn finish_battle_cast(
        &mut self,
        casting: f4x_battle::battlemagic::wizard_cast::Casting,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let f4x_battle::battlemagic::wizard_cast::Casting {
            mut events,
            mut ended,
            pending,
        } = casting;
        if let Some(p) = pending {
            events.extend(self.apply_world_spell(&p, rng));
            ended = self
                .battle
                .as_mut()
                .map(|a| a.battle.settle_cast())
                .unwrap_or_default();
        }
        let mut out = self.battle_event_list(events);
        out.extend(ended.into_iter().map(Event::Battle));
        self.finish_if_over(&mut out, rng);
        out
    }

    /// Raise Dead: the dead unit returns on a free square of its side's half of the field,
    /// ready to act, with half its figures (rounded up) and none of its enchantments.
    fn raise_dead(&mut self, side: Side, id: usize) -> Vec<BattleEvent> {
        let Some(active) = self.battle.as_ref() else {
            return Vec::new();
        };
        let Some(cell) = active.battle.first_summon_square(side) else {
            return Vec::new();
        };
        let Some(source) = active.battle.unit(id).and_then(|u| u.source) else {
            return Vec::new();
        };
        let Some(entity) = self.battle_source(source) else {
            return Vec::new();
        };
        self.ecs.remove_one::<crate::unit::Hurt>(entity).ok();
        crate::spell::instance::remove_on(
            &mut self.ecs,
            crate::spell::instance::SpellTarget::Unit(entity),
            |_, _| true,
        );
        let Some(mut unit) = self.battle_unit_from(entity, side, source) else {
            return Vec::new();
        };
        let Some(active) = self.battle.as_mut() else {
            return Vec::new();
        };
        unit.id = id;
        unit.cell = cell;
        active.battle.put_unit(id, unit);
        let percent = self.content.rules.battle.spells.raise_dead_figures_percent;
        let figures = (active.battle.units[id].figures_start * percent)
            .div_ceil(100)
            .max(1);
        active.battle.units[id].set_figures(figures);
        vec![BattleEvent::Raised { unit: id }]
    }

    /// The overland unit the battle unit `id` was copied from.
    fn battle_source_of(&self, id: usize) -> Option<hecs::Entity> {
        let index = self.battle.as_ref()?.battle.units.get(id)?.source?;
        self.battle_source(index)
    }

    /// The overland unit a battle unit was copied from, by its index in the battle's list.
    pub(super) fn battle_source(&self, index: usize) -> Option<hecs::Entity> {
        self.battle.as_ref()?.sources.get(index).copied()
    }

    /// Animate Dead: the dead unit rises as an undead unit of full strength on a free square
    /// of its side's half of the field, ready to act. Overland it is undead for good (its
    /// lasting spells fall away).
    fn animate_dead(&mut self, side: Side, id: usize) -> Vec<BattleEvent> {
        let Some(active) = self.battle.as_ref() else {
            return Vec::new();
        };
        let Some(cell) = active.battle.first_summon_square(side) else {
            return Vec::new();
        };
        let Some(source) = active.battle.unit(id).and_then(|u| u.source) else {
            return Vec::new();
        };
        let Some(entity) = self.battle_source(source) else {
            return Vec::new();
        };
        self.make_undead(entity);
        self.ecs.remove_one::<crate::unit::Hurt>(entity).ok();
        let Some(mut unit) = self.battle_unit_from(entity, side, source) else {
            return Vec::new();
        };
        let Some(active) = self.battle.as_mut() else {
            return Vec::new();
        };
        unit.id = id;
        unit.cell = cell;
        active.battle.put_unit(id, unit);
        vec![BattleEvent::Raised { unit: id }]
    }

    /// The active enemy units of a side, by id.
    fn enemies_of(&self, side: Side) -> Vec<usize> {
        self.battle().map_or_else(Vec::new, |b| {
            b.active_units(side.other()).map(|u| u.id).collect()
        })
    }

    /// What a damage spell would do to a unit of the running battle (`Battle::preview_spell_damage`).
    pub fn preview_spell_damage(
        &self,
        spell: SpellId,
        target: usize,
        extra_mana: u32,
    ) -> Option<DamageOdds> {
        self.battle()?
            .preview_spell_damage(spell, target, extra_mana)
    }

    /// What a cast does to the overland units, for the casts the battle left to the game: Animate
    /// and Raise Dead, Chaos Channels, Call Chaos, Dispel (tasks 944 to 946 take them into the
    /// battle).
    fn apply_world_spell(&mut self, cast: &PendingCast, rng: &mut GameRng) -> Vec<BattleEvent> {
        let PendingCast {
            spell,
            kind,
            side,
            player,
            aim,
            pool,
            ..
        } = cast;
        let (spell, side, player, pool) = (*spell, *side, *player, *pool);
        match (kind, aim) {
            (SpellType::CallChaos, _) => self.call_chaos(side, player, rng),
            (SpellType::Channel, SpellAim::Unit(target)) => {
                if self.channel_battle_unit(*target, rng) {
                    vec![BattleEvent::SpellEnchanted {
                        unit: *target,
                        spell,
                    }]
                } else {
                    Vec::new()
                }
            }
            (SpellType::Animate, SpellAim::Unit(target)) => self.animate_dead(side, *target),
            (SpellType::Raise, SpellAim::Unit(target)) => self.raise_dead(side, *target),
            (SpellType::Dispel(per_mana), SpellAim::Unit(target)) => {
                let strength = pool as u32 * per_mana * self.dispel_power(player);
                let mut events = self.dispel_battle_unit(*target, strength, player, rng);
                events.extend(self.dispel_battle_fields(strength, player, rng));
                events
            }
            _ => Vec::new(),
        }
    }

    /// Call Chaos: every enemy unit gets one of eight effects at random: nothing, healing (not
    /// the dead), Chaos Channels, Warp Creature, a Fire Bolt, Warp Lightning, a Doom Bolt, or
    /// Disintegrate (the numbers are `spells.call_chaos` of `battle.ron`). Chaos Channels and Warp Creature work
    /// as the spells do, on a normal unit that has not got the change already.
    fn call_chaos(&mut self, side: Side, player: PlayerId, rng: &mut GameRng) -> Vec<BattleEvent> {
        let numbers = self.content.rules.battle.spells.call_chaos;
        let mut events = Vec::new();
        for t in self.enemies_of(side) {
            let Some(active) = self.battle.as_mut() else {
                break;
            };
            let roll = active.battle.roll(8);
            events.push(BattleEvent::ChaosCalled {
                unit: t,
                outcome: (roll - 1) as u8,
            });
            if roll == 3 {
                // Chaos Channels, on a normal unit that is not mutated or undead.
                let channelable = self
                    .battle_source_of(t)
                    .is_some_and(|e| self.check_mutate(e).is_ok());
                if channelable && self.channel_battle_unit(t, rng) {
                    events.push(BattleEvent::SpellEnchanted {
                        unit: t,
                        spell: UnitEffect::ChaosChannels
                            .spell_in(&self.content.rules)
                            .unwrap_or(SpellId::new(0)),
                    });
                }
                continue;
            }
            match roll {
                4 => {
                    let u = &active.battle.units[t];
                    let warped = u.warp.is_some();
                    if let Some(spell) = self.content.rules.spells.id_numbered(89)
                    /* warp_creature */
                    {
                        if !u.is_fantastic() && !warped {
                            let def = self.content.rules.spells.get(spell).clone();
                            events.extend(active.battle.warp_creature(
                                spell,
                                &def,
                                t,
                                player,
                                def.save.as_ref(),
                            ));
                        }
                    }
                }
                2 => {
                    let b = &mut active.battle;
                    if b.units[t].realm != Some(Realm::Death) {
                        events.push(BattleEvent::SpellHealed {
                            unit: t,
                            healed: b.spell_heal(t, numbers.healing),
                        });
                    }
                }
                5..=7 => {
                    let (id, strength) = match roll {
                        5 => (
                            SpellId::new(83), /* fire_bolt */
                            Some(numbers.fire_bolt_strength),
                        ),
                        6 => (SpellId::new(101) /* warp_lightning */, None),
                        _ => (SpellId::new(104) /* doom_bolt */, None),
                    };
                    if let Some(active) = self.battle.as_mut() {
                        let b = &mut active.battle;
                        if let Some((base, types, traits)) = b.damage_of(id) {
                            events.extend(b.strike(&[t], strength.unwrap_or(base), types, &traits));
                        }
                    }
                }
                8 => {
                    let b = &mut active.battle;
                    let below = Some(numbers.disintegrate_below);
                    if let Some(d) = b.spell_slay(t, Realm::Chaos, 0, &[], below) {
                        events.push(BattleEvent::SpellSlew {
                            unit: t,
                            kills: d.kills,
                        });
                        if !b.units[t].is_active() {
                            events.push(BattleEvent::UnitDied { unit: t });
                        }
                    }
                }
                _ => {}
            }
        }
        events
    }

    /// The events of a cast in a battle, and after each dispel of lasting spells or of a
    /// battlefield spell the world's `EnchantmentDispelled` for the wizard who lost it.
    pub(super) fn battle_event_list(&self, events: Vec<BattleEvent>) -> Vec<Event> {
        let mut out = Vec::new();
        for event in events {
            let notices: Vec<Event> = match &event {
                BattleEvent::SpellDispelled { spells, .. } => spells
                    .iter()
                    .map(|&(spell, victim)| Event::EnchantmentDispelled {
                        victim,
                        spell,
                        site: DispelSite::BattleUnit,
                    })
                    .collect(),
                BattleEvent::FieldDispelled { side, spell } => {
                    let victim = self.battle.as_ref().map(|a| a.battle.player_of(*side));
                    victim
                        .map(|victim| Event::EnchantmentDispelled {
                            victim,
                            spell: *spell,
                            site: DispelSite::Field,
                        })
                        .into_iter()
                        .collect()
                }
                _ => Vec::new(),
            };
            out.push(Event::Battle(event));
            out.extend(notices);
        }
        out
    }

    /// A dispel of `strength` by `by` on the battlefield enchantments the other side has up
    /// (`Combat_Cast_Dispel`): each is tried at its spell's difficulty, with the retorts of the
    /// wizard that cast it, and a success takes it down.
    fn dispel_battle_fields(
        &mut self,
        strength: u32,
        by: PlayerId,
        rng: &mut GameRng,
    ) -> Vec<BattleEvent> {
        let Some(active) = self.battle.as_ref() else {
            return Vec::new();
        };
        let Some(mine) = active.battle.side_of(by) else {
            return Vec::new();
        };
        let theirs = mine.other();
        let victim = active.battle.player_of(theirs);
        let up: Vec<(Field, SpellId)> = active.battle.fields[theirs.index()].clone();
        let mut rng = Pcg64Mcg::seed_from_u64(rng.next_u64());
        let mut events = Vec::new();
        for (field, spell) in up {
            let difficulty = self.dispel_difficulty(spell, Some(victim));
            if !crate::spell::dispel::dispel_roll(
                &self.content.rules.battle,
                strength,
                difficulty,
                &mut rng,
            ) {
                continue;
            }
            if let Some(active) = self.battle.as_mut() {
                if let Some(spell) = active.battle.take_down_field(theirs, field) {
                    events.push(BattleEvent::FieldDispelled {
                        side: theirs,
                        spell,
                    });
                }
            }
        }
        // The defender's Wall of Fire and Wall of Darkness, cast in the battle or on the city
        // before it, are battlefield spells too, as hard to dispel as the spells themselves (1.50
        // note 742).
        if theirs == Side::Defender {
            for (number, wall) in [
                (87 /* wall_of_fire */, true),
                (178 /* wall_of_darkness */, false),
            ] {
                let up = self.battle.as_ref().is_some_and(|a| {
                    if wall {
                        a.battle.wall_of_fire
                    } else {
                        a.battle.wall_of_darkness
                    }
                });
                let Some(spell) = self.content.rules.spells.id_numbered(number) else {
                    continue;
                };
                if !up {
                    continue;
                }
                let difficulty = self.dispel_difficulty(spell, Some(victim));
                if !crate::spell::dispel::dispel_roll(
                    &self.content.rules.battle,
                    strength,
                    difficulty,
                    &mut rng,
                ) {
                    continue;
                }
                if let Some(active) = self.battle.as_mut() {
                    if wall {
                        active.battle.wall_of_fire = false;
                    } else {
                        active.battle.wall_of_darkness = false;
                    }
                    events.push(BattleEvent::FieldDispelled {
                        side: theirs,
                        spell,
                    });
                }
            }
        }
        events
    }

    /// A dispel of `strength` by `by` on a unit of the battle: the spells cast on it in the
    /// battle, and the lasting spells on the overland unit it was copied from, if another
    /// wizard cast them.
    pub(super) fn dispel_battle_unit(
        &mut self,
        target: usize,
        strength: u32,
        by: PlayerId,
        rng: &mut GameRng,
    ) -> Vec<BattleEvent> {
        let Some(active) = self.battle.as_ref() else {
            return Vec::new();
        };
        let unit = active.battle.units[target].clone();
        let entity = unit.source.and_then(|i| active.sources.get(i).copied());
        let mut rng = Pcg64Mcg::seed_from_u64(rng.next_u64());

        let (kept, gone) = self.dispel_list(unit.combat_spells(), strength, by, true, &mut rng);
        let mut removed = gone.len() as u32;
        let mut overland_changed = false;
        let mut overland_gone = Vec::new();
        if let Some(e) = entity {
            let list = self.spells().unit_enchantments(e);
            let (_, gone) = self.dispel_list(list, strength, by, true, &mut rng);
            if !gone.is_empty() {
                for &(spell, victim) in &gone {
                    self.remove_unit_enchantment(e, spell, victim);
                }
                overland_changed = true;
                removed += gone.len() as u32;
                overland_gone = gone;
            }
        }
        let mut spells: Vec<(SpellId, PlayerId)> = gone.clone();
        spells.extend(overland_gone);
        let event = BattleEvent::SpellDispelled {
            unit: target,
            removed,
            spells,
        };
        if removed == 0 {
            return vec![event];
        }
        // Rebuild the unit: from the overland unit as it is now, or from its saved numbers.
        let base = match entity {
            Some(e) if overland_changed => self
                .battle_unit_from(e, unit.side, unit.source.unwrap_or(0))
                .map(|made| made.sheet().clone()),
            _ => Some(unit.sheet().clone()),
        };
        let Some(base) = base else {
            return vec![event];
        };
        let lasting = self.lasting_spells(&unit, &kept, &base, target);
        if let Some(active) = self.battle.as_mut() {
            let warped = kept
                .iter()
                .any(|&(s, _)| UnitEffect::WarpCreature.is_in(self.content.rules.spells.get(s)));
            let bound = lasting
                .iter()
                .any(|l| UnitEffect::CreatureBinding.is_in(self.content.rules.spells.get(l.spell)));
            active.battle.rebuild_unit(target, base, lasting);
            active.battle.units[target].warp = unit.warp.filter(|_| warped);
            if unit
                .effects(&self.content.rules)
                .contains(UnitEffect::CreatureBinding)
                && !bound
            {
                active.battle.return_unit(target);
            }
            active.battle.note_invisibility();
        }
        let mut events = vec![event];
        // Taking off hit points can leave a unit with none.
        if self
            .battle
            .as_ref()
            .is_some_and(|a| !a.battle.units[target].is_active())
        {
            events.push(BattleEvent::UnitDied { unit: target });
        }
        events
    }

    /// The lasting spells a battle unit keeps on top of `base`, for `rebuild_unit`, from the spells
    /// `kept` on it, with what each does to the numbers. `unit` is the unit as it was before.
    fn lasting_spells(
        &self,
        unit: &super::BattleUnit,
        kept: &[(SpellId, PlayerId)],
        base: &super::Sheet,
        target: usize,
    ) -> Vec<super::Lasting> {
        let mut lasting: Vec<super::Lasting> = kept
            .iter()
            .filter_map(|&(spell, caster)| {
                let def = self.content.rules.spells.get(spell);
                let (mods, grants) = match SpellType::of(spell, def)? {
                    SpellType::Enchant { mods, grants, .. } => (mods, grants),
                    SpellType::Turn { bind: true, .. } => (Vec::new(), Vec::new()),
                    // The warp it got is kept among the unit's enchantment ids.
                    SpellType::Warp { .. } => (
                        warp_mods(unit.warp?, spell, &self.content.rules.battle),
                        Vec::new(),
                    ),
                    _ => return None,
                };
                Some(super::Lasting {
                    spell,
                    caster,
                    mods,
                    grants,
                })
            })
            .collect();
        // A spell that gives way to another on the unit stays out of the numbers, as in the cast.
        let mut present = base.enchantments.clone();
        present.extend(lasting.iter().map(|l| l.spell));
        for l in &mut lasting {
            if let Some(active) = self.battle.as_ref() {
                l.mods
                    .extend(active.battle.extra_mods_over(l.spell, &present, target));
            }
        }
        lasting
    }

    /// Chaos Channels on a unit of the battle: its overland unit is mutated for good, and the
    /// battle unit is rebuilt from it with the spells it keeps. Whether it was mutated.
    pub(super) fn channel_battle_unit(&mut self, target: usize, rng: &mut GameRng) -> bool {
        let Some(active) = self.battle.as_ref() else {
            return false;
        };
        let unit = active.battle.units[target].clone();
        let Some(index) = unit.source else {
            return false;
        };
        let Some(entity) = active.sources.get(index).copied() else {
            return false;
        };
        let done = self.mutate(entity, rng).is_some();
        if !done {
            return false;
        }
        let Some(made) = self.battle_unit_from(entity, unit.side, index) else {
            return false;
        };
        let base = made.sheet().clone();
        let lasting = self.lasting_spells(&unit, &unit.combat_spells(), &base, target);
        let realm = made.realm;
        if let Some(active) = self.battle.as_mut() {
            active.battle.rebuild_unit(target, base, lasting);
            active.battle.units[target].realm = realm;
            active.battle.note_invisibility();
        }
        true
    }
}
