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

    /// What a cast does to the overland units, for the casts the battle left to the game: Dispel (task 946 takes it into the battle).
    fn apply_world_spell(&mut self, cast: &PendingCast, rng: &mut GameRng) -> Vec<BattleEvent> {
        let PendingCast {
            kind,
            player,
            aim,
            pool,
            ..
        } = cast;
        let (player, pool) = (*player, *pool);
        match (kind, aim) {
            (SpellType::Dispel(per_mana), SpellAim::Unit(target)) => {
                let strength = pool as u32 * per_mana * self.dispel_power(player);
                let mut events = self.dispel_battle_unit(*target, strength, player, rng);
                events.extend(self.dispel_battle_fields(strength, player, rng));
                events
            }
            _ => Vec::new(),
        }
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
}
