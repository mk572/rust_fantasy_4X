//! What global enchantments do to the rest of the game.

use crate::player::PlayerId;
use crate::rules::effects::{Effect, EffectRule};
use crate::rules::exec::Facts;
use crate::rules::{Ability, Modifier, Source, SpellId};
use crate::spell::instance::SpellTarget;
use crate::unit::{Hurt, UnitView};
use crate::wizard::magic::MagicError;
use crate::world::World;
use f4x_def::rules::standing::{aimed_at_units, holds, Whose};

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
        let weapon = self.content.rules.spells.id_numbered(123 /* holy_weapon */);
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

    pub fn climate(&self, plane: crate::map::Plane) -> crate::rules::Climate {
        self.content
            .rules
            .config
            .climate(self.settings.climate_of(plane))
    }

    /// Whether the climate or an enchantment of any wizard has the lands under ice.
    pub fn is_land_frozen(&self, plane: crate::map::Plane) -> bool {
        self.climate(plane).frozen || self.held_global(|def| def.freezes_land).is_some()
    }

    pub fn freezes_land(&self, player: PlayerId) -> bool {
        let rules = &self.content.rules;
        self.wizard(player).is_some_and(|w| {
            let spells = self.spells();
            let held = spells.globals_of(w.entity());
            held.into_iter()
                .filter_map(|i| spells.def(i))
                .any(|s| rules.spells.get(s).freezes_land)
        })
    }

    pub fn held_global_effect(&self, effect: GlobalEffect) -> Option<SpellId> {
        self.held_global(|def| effect.is_in(def))
    }

    fn held_global(&self, wanted: impl Fn(&crate::rules::SpellDef) -> bool) -> Option<SpellId> {
        let spells = self.spells();
        self.player_ids()
            .into_iter()
            .filter_map(|p| self.wizard(p).map(|w| w.entity()))
            .flat_map(|w| spells.globals_of(w))
            .filter_map(|i| spells.def(i))
            .find(|&s| wanted(self.content.rules.spells.get(s)))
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

impl<'a> UnitView<'a> {
    /// The standing rules of global enchantments and reforms that act on the unit: its wizard's own,
    /// and what the other wizards' aim at their enemies. A battle asks the same rules
    /// (`f4x_def::rules::standing`) for its units, so it takes only what the unit has without them.
    ///
    /// `own` is `own_abilities` of the unit, never the full list: these rules give some of that.
    fn global_unit_rules(
        &self,
        unit: hecs::Entity,
        own: &[Ability],
    ) -> Vec<(SpellId, &'a EffectRule)> {
        let (Some(owner), Some(def)) = (self.unit_owner(unit), self.unit_def(unit)) else {
            return Vec::new();
        };
        let rules = &self.content.rules;
        let mut standing = Vec::new();
        for (player, magic) in crate::wizard::entity::by_player(self.ecs) {
            let whose = if player == owner {
                Whose::Own
            } else {
                Whose::Enemy
            };
            let reforms = magic.known_unit_reforms(rules);
            let globals = magic.global();
            if reforms.is_empty() && globals.is_empty() {
                continue;
            }
            let aimed = aimed_at_units(rules, whose, &globals, &reforms);
            if aimed.is_empty() {
                continue;
            }
            let home = magic.capital_race();
            let of_home_race = home.is_some() && self.unit_race(unit) == home;
            standing.extend(aimed.into_iter().map(|(s, r)| (s, r, of_home_race)));
        }
        if standing.is_empty() {
            return Vec::new();
        }
        let mut facts = self.standing_facts(unit, def, owner, own.to_vec());
        let sentient = self.sentient_path(unit).is_some();
        standing.retain(|&(_, rule, of_home_race)| {
            facts.of_home_race = of_home_race;
            holds(rule, &facts, sentient)
        });
        // A rule that two of the others keep counts once.
        let mut counted: Vec<&EffectRule> = Vec::new();
        standing.retain(|&(_, rule, _)| {
            let is_new = !counted.iter().any(|&c| std::ptr::eq(c, rule));
            counted.push(rule);
            is_new
        });
        standing.into_iter().map(|(s, r, _)| (s, r)).collect()
    }

    fn standing_facts(
        &self,
        unit: hecs::Entity,
        def: &crate::rules::UnitDef,
        owner: PlayerId,
        abilities: Vec<Ability>,
    ) -> Facts {
        let mutated = abilities.contains(&self.content.rules.config.abilities.mutation.mutated);
        Facts {
            realm: self.unit_realm_with(unit, mutated),
            kind: Some(if self.unit_is_undead(unit) {
                crate::rules::UnitKind::Undead
            } else {
                def.kind
            }),
            abilities,
            sails: def.movement == crate::rules::MovementType::Sailing,
            swims: def.movement == crate::rules::MovementType::Swimming,
            works: def.founds_or_paves(),
            of_wizard: self.wizard(owner).is_some(),
            owner_keeps: self.wizard(owner).map(|w| w.global()).unwrap_or_default(),
            ..Facts::default()
        }
    }

    /// Whether the global enchantment, kept by the caster, makes the unit better (above 0) or worse
    /// (below 0). What is aimed at the units of others is meant to harm them.
    pub fn global_sway(&self, unit: hecs::Entity, spell: SpellId, caster: PlayerId) -> i32 {
        let (Some(owner), Some(def)) = (self.unit_owner(unit), self.unit_def(unit)) else {
            return 0;
        };
        let whose = if caster == owner {
            Whose::Own
        } else {
            Whose::Enemy
        };
        let aimed = aimed_at_units(&self.content.rules, whose, &[spell], &[]);
        if aimed.is_empty() {
            return 0;
        }
        let abilities = self.unit_abilities(unit);
        let mut facts = self.standing_facts(unit, def, owner, abilities.clone());
        let home = self.wizard(caster).and_then(|w| w.capital_race());
        facts.of_home_race = home.is_some() && self.unit_race(unit) == home;
        let sentient = self.sentient_path(unit).is_some();
        let sway: i32 = aimed
            .into_iter()
            .filter(|&(_, rule)| holds(rule, &facts, sentient))
            .map(|(_, rule)| match &rule.effect {
                _ if caster != owner => -1,
                Effect::GrantAbility(a) => i32::from(!abilities.contains(a)),
                Effect::RevokeAbility(a) => -i32::from(abilities.contains(a)),
                Effect::Modify { value, .. } => value.raw().signum(),
                _ => 0,
            })
            .sum();
        sway.signum()
    }

    /// Gives and takes the abilities the standing global rules say, and tells the modifiers they give.
    pub(crate) fn apply_global_rules(
        &self,
        unit: hecs::Entity,
        list: &mut Vec<Ability>,
    ) -> Vec<Modifier> {
        let standing = self.global_unit_rules(unit, list);
        for (_, rule) in &standing {
            if let Effect::GrantAbility(a) = rule.effect {
                if !list.contains(&a) {
                    list.push(a);
                }
            }
        }
        for (_, rule) in &standing {
            if let Effect::RevokeAbility(a) = rule.effect {
                list.retain(|&x| x != a);
            }
        }
        let mut mods = Vec::new();
        for (spell, rule) in standing {
            if let Effect::Modify {
                stat,
                op,
                value,
                types,
            } = rule.effect
            {
                mods.push(Modifier::amount(stat, op, value, Source::Spell(spell)).of_types(types));
            }
        }
        mods
    }
}
