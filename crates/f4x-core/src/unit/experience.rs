//! Experience at the turn change.

use crate::map::Position;
use crate::player::PlayerId;
use f4x_def::content::Content;

use crate::rules::UnitKind;
use crate::unit::{Experience, UnitView, HEROISM};
use crate::world::World;

impl UnitView<'_> {
    pub fn armsmaster_xp(&self, hero: hecs::Entity) -> u32 {
        let abilities = &self.content.rules.config.abilities;
        let tier = if self.unit_has_ability(hero, abilities.super_armsmaster) {
            f4x_def::hero::Tier::Super
        } else if self.unit_has_ability(hero, abilities.armsmaster) {
            f4x_def::hero::Tier::Normal
        } else {
            return 0;
        };
        self.content
            .rules
            .hero_value("armsmaster", tier, self.unit_level(hero)) as u32
    }

    pub fn armsmaster_hero_most(&self, hero: hecs::Entity) -> u32 {
        let abilities = &self.content.rules.config.abilities;
        [abilities.super_armsmaster, abilities.armsmaster]
            .into_iter()
            .find(|&a| self.unit_has_ability(hero, a))
            .map_or(0, |a| self.content.rules.abilities.get(a).hero_xp_most)
    }

    pub(crate) fn xp_after(&self, unit: hecs::Entity, amount: u32) -> Option<u32> {
        let def = self.unit_def(unit)?;
        if !(def.kind.is_normal() || def.kind == UnitKind::Hero) || self.unit_is_undead(unit) {
            return None;
        }
        let cap = def
            .level_path
            .map(|p| self.content.rules.level_paths.get(p))
            .and_then(|p| p.levels.last())
            .map(|l| l.xp)?;
        let xp = self.ecs.get::<&Experience>(unit).map_or(0, |x| x.0);
        let more: u32 = self
            .unit_abilities(unit)
            .into_iter()
            .filter_map(|a| self.content.rules.abilities.try_get(a))
            .map(|d| d.xp_percent)
            .sum();
        let amount = amount + amount * more / 100;
        (xp < cap).then(|| (xp + amount).min(cap))
    }
}

pub(crate) fn gain_xp(ecs: &mut hecs::World, content: &Content, unit: hecs::Entity, amount: u32) {
    if let Some(xp) = UnitView::new(ecs, content).xp_after(unit, amount) {
        crate::world::put_in(ecs, unit, Experience(xp));
    }
}

pub(crate) fn process(
    ecs: &mut hecs::World,
    content: &Content,
    only: Option<PlayerId>,
    enlightened: &[PlayerId],
) {
    let mut units = UnitView::new(ecs, content).all_units();
    if let Some(keeper) = only {
        let view = UnitView::new(ecs, content);
        units.retain(|&u| view.unit_owner(u) == Some(keeper));
    }
    for &unit in &units {
        let amount = {
            let view = UnitView::new(ecs, content);
            let hero = view
                .unit_def(unit)
                .is_some_and(|d| d.kind == UnitKind::Hero);
            if hero
                && view
                    .unit_owner(unit)
                    .is_some_and(|o| enlightened.contains(&o))
            {
                content.rules.config.spell_effects.enlightenment_hero_xp
            } else {
                content.rules.config.renown.xp_per_turn
            }
        };
        gain_xp(ecs, content, unit, amount);
    }
    for &unit in &units {
        let done = {
            let view = UnitView::new(ecs, content);
            view.unit_has_heroism(unit)
                && view.unit_xp_level(unit) >= content.rules.config.renown.heroism_level
        };
        if done {
            crate::spell::instance::remove_on(
                ecs,
                crate::spell::instance::SpellTarget::Unit(unit),
                |s, _| content.rules.spells.get(s).has_hook(HEROISM),
            );
        }
    }
    let view = UnitView::new(ecs, content);
    let mut best: Vec<(Position, PlayerId, u32, u32)> = Vec::new();
    for &unit in &units {
        let gain = view.armsmaster_xp(unit);
        let (Some(at), Some(owner)) = (view.unit_position(unit), view.unit_owner(unit)) else {
            continue;
        };
        if gain == 0
            || !view
                .unit_def(unit)
                .is_some_and(|d| d.kind == UnitKind::Hero)
        {
            continue;
        }
        match best.iter_mut().find(|b| b.0 == at && b.1 == owner) {
            Some(b) => {
                b.2 = b.2.max(gain);
                b.3 = b.3.max(view.armsmaster_hero_most(unit));
            }
            None => best.push((at, owner, gain, view.armsmaster_hero_most(unit))),
        }
    }
    let mut trained = Vec::new();
    for (at, owner, gain, hero_most) in best {
        for unit in view.units_at(at) {
            if view.unit_owner(unit) != Some(owner) {
                continue;
            }
            let Some(def) = view.unit_def(unit).filter(|d| d.level_path.is_some()) else {
                continue;
            };
            let share = match def.kind {
                UnitKind::Hero if view.armsmaster_xp(unit) == 0 => gain.min(hero_most),
                UnitKind::Hero => 0,
                _ => gain,
            };
            if share > 0 {
                let xp = view.ecs.get::<&Experience>(unit).map_or(0, |x| x.0);
                trained.push((unit, xp + share));
            }
        }
    }
    for (unit, xp) in trained {
        crate::world::put_in(ecs, unit, Experience(xp));
    }
}

impl World {
    pub(crate) fn gain_xp(&mut self, unit: hecs::Entity, amount: u32) {
        gain_xp(&mut self.ecs, &self.content, unit, amount);
    }

    pub(crate) fn process_experience(&mut self, player: crate::player::PlayerId) {
        if self.time_stopper().is_some_and(|keeper| keeper != player) {
            return;
        }
        let enlightened: Vec<PlayerId> = crate::player::ids(&self.ecs)
            .into_iter()
            .filter(|&p| {
                self.has_global_effect(
                    p,
                    crate::spell::global_enchantment::GlobalEffect::Enlightenment,
                )
            })
            .collect();
        process(&mut self.ecs, &self.content, Some(player), &enlightened);
        self.drill_garrisons(player);
    }

    fn drill_garrisons(&mut self, player: crate::player::PlayerId) {
        for city in self.player_cities(player) {
            let drill: u32 = self
                .city_buildings(city)
                .into_iter()
                .map(|b| self.content.rules.buildings.get(b).garrison_xp)
                .sum();
            let Some(at) = self.city_position(city).filter(|_| drill > 0) else {
                continue;
            };
            for unit in self.units().units_at(at) {
                if self.units().unit_owner(unit) == Some(player) {
                    self.gain_xp(unit, drill);
                }
            }
        }
    }
}
