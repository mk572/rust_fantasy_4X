//! What global enchantments do to the rest of the game.

use crate::player::PlayerId;
use crate::rules::effects::{Effect, Trigger};
use crate::rules::exec::{eval, Facts};
use crate::rules::{Modifier, Source, SpellId};
use crate::spell::instance::SpellTarget;
use crate::unit::{Hurt, UnitView};
use crate::wizard::magic::MagicError;
use crate::world::World;

pub(crate) fn magic_has_global(wizard: &crate::wizard::entity::Wizard<'_>, id: SpellId) -> bool {
    wizard.any_global(|s| s == id)
}

pub use f4x_def::rules::global_effect::{GlobalEffect, GLOBAL_EFFECT};

pub(crate) fn magic_has_effect(
    wizard: &crate::wizard::entity::Wizard<'_>,
    rules: &crate::rules::Rules,
    effect: GlobalEffect,
) -> bool {
    wizard.any_global(|s| effect.is_in(rules.spells.get(s)))
}

impl World {
    pub(crate) fn add_global(&mut self, player: PlayerId, spell: SpellId) {
        self.add_enchantment(SpellTarget::Global, spell, player);
        let changes = &self.content.rules.config.spell_effects.changes;
        let holy_arms = self
            .content
            .rules
            .spells
            .get(spell)
            .hook_args(GLOBAL_EFFECT)
            .and_then(|a| GlobalEffect::named(a.first()?))
            == Some(GlobalEffect::HolyArms);
        if changes.holy_arms_ends_holy_weapons && holy_arms {
            self.end_holy_weapons(player);
        }
    }

    fn end_holy_weapons(&mut self, player: PlayerId) {
        let weapon = self.content.rules.spells.id_numbered(123) /* holy_weapon */;
        let Some(wizard) = self.wizard(player).map(|w| w.entity()) else {
            return;
        };
        let spells = self.spells();
        let held: Vec<hecs::Entity> = spells
            .of_caster(wizard)
            .into_iter()
            .filter(|&i| {
                spells.def(i) == weapon && matches!(spells.target(i), Some(SpellTarget::Unit(_)))
            })
            .collect();
        for instance in held {
            self.despawn_spell(instance);
        }
    }

    pub(crate) fn turn_off(&mut self, player: PlayerId, spell: SpellId) -> Result<(), MagicError> {
        if self.wizard(player).is_none() {
            return Err(MagicError::UnknownPlayer);
        }
        if self.turn_off_enchantment(SpellTarget::Global, player, spell) {
            Ok(())
        } else {
            Err(MagicError::NotAvailable)
        }
    }

    pub(crate) fn end_all_globals(&mut self) {
        for instance in self.spells().on(SpellTarget::Global) {
            self.despawn_spell(instance);
        }
    }

    pub fn has_global(&self, player: PlayerId, id: SpellId) -> bool {
        self.wizard(player)
            .is_some_and(|m| magic_has_global(&m, id))
    }

    pub fn has_global_effect(&self, player: PlayerId, effect: GlobalEffect) -> bool {
        self.wizard(player)
            .is_some_and(|m| magic_has_effect(&m, &self.content.rules, effect))
    }

    pub fn any_global_effect(&self, effect: GlobalEffect) -> bool {
        self.held_global_effect(effect).is_some()
    }

    pub fn held_global_effect(&self, effect: GlobalEffect) -> Option<SpellId> {
        let spells = self.spells();
        self.player_ids()
            .into_iter()
            .filter_map(|p| self.wizard(p).map(|w| w.entity()))
            .flat_map(|w| spells.globals_of(w))
            .filter_map(|i| spells.def(i))
            .find(|&s| effect.is_in(self.content.rules.spells.get(s)))
    }

    pub fn global_instance(&self, player: PlayerId, spell: SpellId) -> Option<hecs::Entity> {
        let wizard = self.wizard(player)?.entity();
        let spells = self.spells();
        let held = spells.globals_of(wizard);
        held.into_iter().find(|&i| spells.def(i) == Some(spell))
    }

    pub fn rival_globals(&self, player: PlayerId) -> Vec<hecs::Entity> {
        let spells = self.spells();
        self.player_ids()
            .into_iter()
            .filter(|&p| p != player)
            .filter_map(|p| self.wizard(p).map(|w| w.entity()))
            .flat_map(|w| spells.globals_of(w))
            .collect()
    }

    pub fn time_stopper(&self) -> Option<PlayerId> {
        self.player_ids()
            .into_iter()
            .find(|&p| self.has_global_effect(p, GlobalEffect::TimeStop))
    }

    pub fn any_global(&self, id: SpellId) -> bool {
        self.player_ids()
            .into_iter()
            .any(|p| self.has_global(p, id))
    }

    pub fn fame(&self, player: PlayerId) -> i32 {
        self.units().fame(player)
    }

    pub(crate) fn evil_omens_active(&self) -> bool {
        self.units().any_global_effect(GlobalEffect::EvilOmens)
    }

    pub(crate) fn evil_omens_against(&self, player: PlayerId) -> bool {
        if self
            .content
            .rules
            .config
            .spell_effects
            .changes
            .evil_omens_spares_keeper
        {
            self.units()
                .another_keeps_global(player, GlobalEffect::EvilOmens)
        } else {
            self.evil_omens_active()
        }
    }

    pub fn detect_magic_view(&self, viewer: PlayerId) -> Vec<(PlayerId, SpellId)> {
        if !self.has_global_effect(viewer, GlobalEffect::DetectMagic) {
            return Vec::new();
        }
        self.player_ids()
            .into_iter()
            .filter(|&p| p != viewer)
            .filter_map(|p| Some((p, self.wizard(p)?.casting()?.spell)))
            .collect()
    }

    pub(crate) fn reveal_for_globals(&mut self, player: PlayerId) {
        let Some(map) = self.map.as_ref() else {
            return;
        };
        let (w, h) = (map.width(), map.height());
        if self.sees_all(player) {
            for plane in crate::map::Plane::all() {
                let at = crate::map::Position {
                    plane,
                    x: w / 2,
                    y: h / 2,
                };
                self.fog.explore(
                    player,
                    at,
                    crate::map::fog::sight_for(w.max(h)),
                    self.settings.basic.diagonal_extra_cost,
                );
            }
        } else if self.has_global_effect(player, GlobalEffect::Awareness) {
            let cities: Vec<_> = self
                .economy()
                .cities()
                .into_iter()
                .map(|(_, _, p)| p)
                .collect();
            for at in cities {
                self.fog.explore(
                    player,
                    at,
                    crate::map::fog::sight_for(1),
                    self.settings.basic.diagonal_extra_cost,
                );
            }
        }
    }

    pub(crate) fn process_globals(&mut self) {
        let ids: Vec<PlayerId> = crate::player::ids(&self.ecs);
        for player in ids {
            if self.has_global_effect(player, GlobalEffect::HerbMastery) {
                for unit in self.units().player_units(player) {
                    if !self.units().unit_is_death(unit) {
                        self.put(unit, Hurt(0));
                    }
                }
            }
            self.reveal_for_globals(player);
        }
        let cities: Vec<_> = self.economy().cities().into_iter().collect();
        for (entity, city, at) in cities {
            let sight = self.economy().city_sight(entity);
            self.fog.explore(
                city.owner,
                at,
                sight,
                self.settings.basic.diagonal_extra_cost,
            );
        }
    }
}

impl UnitView<'_> {
    pub(crate) fn global_unit_modifiers(&self, unit: hecs::Entity) -> Vec<Modifier> {
        let (Some(owner), Some(def)) = (self.unit_owner(unit), self.unit_def(unit)) else {
            return Vec::new();
        };
        let Some(magic) = self.wizard(owner) else {
            return Vec::new();
        };
        let mut mods = Vec::new();
        if let Some((_, less)) = self
            .content
            .rules
            .config
            .spell_effects
            .changes
            .eternal_night
        {
            if !self.unit_is_death(unit)
                && self.another_keeps_global(owner, GlobalEffect::EternalNight)
            {
                mods.push(Modifier::new(
                    crate::rules::Stat::Resistance,
                    crate::rules::ModOp::Add,
                    -less,
                    Source::Other,
                ));
            }
        }
        let globals = magic.global();
        let reforms: Vec<_> = magic
            .known()
            .into_iter()
            .filter(|&s| {
                self.content
                    .rules
                    .spells
                    .try_get(s)
                    .is_some_and(|d| d.reform)
            })
            .collect();
        if globals.is_empty() && reforms.is_empty() {
            return mods;
        }
        let facts = Facts {
            abilities: self.unit_abilities(unit),
            realm: self.unit_realm(unit),
            kind: Some(if self.unit_is_undead(unit) {
                crate::rules::UnitKind::Undead
            } else {
                def.kind
            }),
            ..Facts::default()
        };
        let of_globals = globals.iter().map(|&s| (s, false));
        for (spell, reform) in of_globals.chain(reforms.iter().map(|&s| (s, true))) {
            let sdef = self.content.rules.spells.get(spell);
            for rule in &sdef.effects {
                if rule.when != Trigger::Passive || !eval(&rule.condition, &facts) {
                    continue;
                }
                use crate::rules::effects::TargetSel;
                // What is aimed at the other side acts on it in battle, never on the wizard's own units.
                if rule.target == TargetSel::AllEnemyUnits
                    || (reform && rule.target != TargetSel::AllOwnUnits)
                {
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
}
