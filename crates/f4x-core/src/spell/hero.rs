//! Hiring and summoning heroes.

use crate::hero::kind::{self, Class, Standing};
use crate::hero::{HeroError, HeroState};
use crate::map::Position;
use crate::player::offer::Offer;
use crate::player::PlayerId;
use crate::rules::SpellId;
use crate::unit::UnitView;
use crate::world::rng::GameRng;
use crate::world::{Event, World};
use f4x_def::half_int::HalfInt;

pub const SUMMON_HERO: &str = "summon_hero";

crate::hook::effect_enum! {
    pub enum HeroSummon in SUMMON_HERO;
    Hero = "hero",
    Champion = "champion",
    Torin = "torin",
    Resurrection = "resurrection",
}

impl HeroSummon {
    pub fn of(def: &crate::rules::SpellDef) -> Option<HeroSummon> {
        HeroSummon::named(def.hook_args(SUMMON_HERO)?.first()?)
    }
}

pub fn torin(rules: &crate::rules::Rules) -> Option<usize> {
    rules
        .hero_templates
        .iter()
        .position(|t| t.class == crate::rules::HeroClass::Unique)
}

impl UnitView<'_> {
    pub fn hero_summonable(&self, player: PlayerId, class: Class) -> bool {
        let states = if class == Class::Champion {
            self.summon_states(player)
        } else {
            self.hero_states()
        };
        let standing = Standing {
            fame: i32::MAX,
            ..self.hero_standing(player)
        };
        let rules = &self.content.rules;
        let class = if class == Class::Champion {
            Class::Any
        } else {
            class
        };
        kind::kinds_of(rules, class)
            .into_iter()
            .any(|k| kind::can_offer(rules, &states, k, &standing))
    }

    /// The fallen heroes a player can raise: their own hero of a type each player has one of
    /// (`OLSpell.CAS` counts a resurrected Wanderer as the wizard's Marionette), then those
    /// that are one in the whole game.
    pub fn raisable_heroes(&self, player: PlayerId) -> Vec<usize> {
        let unique = torin(&self.content.rules);
        let own = (0..self.content.rules.hero_templates.len()).filter(|&k| {
            self.own_hero(player, k)
                .is_some_and(|h| self.hero_state(h) == Some(HeroState::Dead))
        });
        let shared = self
            .hero_states()
            .into_iter()
            .enumerate()
            .filter(|&(k, state)| state == HeroState::Dead && Some(k) != unique)
            .map(|(k, _)| k);
        own.chain(shared).collect()
    }

    pub fn ai_resurrection_pick(&self, player: PlayerId) -> Option<usize> {
        self.raisable_heroes(player).last().copied()
    }

    pub fn hero_spell_blocked(&self, player: PlayerId, spell: SpellId) -> Option<HeroError> {
        if crate::wizard::entity::find(self.ecs, player).is_none_or(|w| w.summon_point().is_none())
        {
            return Some(HeroError::NoCircle);
        }
        (!self.hero_to_summon(player, spell)).then_some(HeroError::NotAvailable)
    }

    pub fn hero_to_summon(&self, player: PlayerId, spell: SpellId) -> bool {
        let states = self.hero_states();
        let record = |k: usize| states.get(k).copied();
        match HeroSummon::of(self.content.rules.spells.get(spell)) {
            Some(HeroSummon::Hero) => self.hero_summonable(player, Class::Hero),
            Some(HeroSummon::Champion) => self.hero_summonable(player, Class::Champion),
            Some(HeroSummon::Torin) => matches!(
                torin(&self.content.rules).and_then(record),
                Some(HeroState::Free | HeroState::Dead)
            ),
            Some(HeroSummon::Resurrection) | None => true,
        }
    }
}

impl World {
    pub fn hire_hero(&mut self, player: PlayerId, kind: usize) -> Result<hecs::Entity, HeroError> {
        self.hire_hero_at(player, kind, None)
    }

    pub fn hire_hero_at(
        &mut self,
        player: PlayerId,
        kind: usize,
        at: Option<Position>,
    ) -> Result<hecs::Entity, HeroError> {
        let hero = self
            .units()
            .hero_for(player, kind)
            .ok_or(HeroError::Unknown)?;
        if self.units().hero_state(hero) != Some(HeroState::Free) {
            return Err(HeroError::NotAvailable);
        }
        let price = self
            .units()
            .hero_hire_price(player, kind)
            .ok_or(HeroError::Unknown)?;
        if self
            .player(player)
            .map_or(HalfInt::ZERO, |p| p.treasury().gold)
            < price
        {
            return Err(HeroError::NoGold);
        }
        let unit = self.arrive_at(player, kind, at)?;
        if let Some(t) = self.treasury_mut(player) {
            t.gold -= price;
        }
        Ok(unit)
    }

    pub(crate) fn arrive_at(
        &mut self,
        player: PlayerId,
        kind: usize,
        at: Option<Position>,
    ) -> Result<hecs::Entity, HeroError> {
        let at = at
            .filter(|a| self.summon_circles(player).contains(a))
            .or_else(|| self.summon_point(player))
            .ok_or(HeroError::NoCircle)?;
        self.spawn_hero(player, at, kind)
    }

    pub(crate) fn hero_hook(
        &mut self,
        spell: SpellId,
        player: PlayerId,
        who: crate::rules::exec::Target,
        rng: &mut GameRng,
    ) -> Option<Vec<Event>> {
        let at = match who {
            crate::rules::exec::Target::City(c) => self.circle_in(player, c),
            crate::rules::exec::Target::HeroAt(_, at) => Some(at),
            _ => None,
        };
        let standing = self.units().hero_standing(player);
        let summon = HeroSummon::of(self.content.rules.spells.get(spell));
        let states = if summon == Some(HeroSummon::Champion) {
            self.units().summon_states(player)
        } else {
            self.units().hero_states()
        };
        let mut pick =
            |class| kind::pick(rng, &self.content.rules, &states, &standing, true, class);
        let kind = match summon {
            Some(HeroSummon::Hero) => pick(Class::Hero),
            Some(HeroSummon::Champion) => pick(Class::Champion),
            Some(HeroSummon::Torin) => torin(&self.content.rules),
            Some(HeroSummon::Resurrection) => {
                let dead = self.units().raisable_heroes(player);
                match who {
                    crate::rules::exec::Target::Hero(k)
                    | crate::rules::exec::Target::HeroAt(k, _)
                        if dead.contains(&k) =>
                    {
                        Some(k)
                    }
                    _ => None,
                }
            }
            None => return None,
        };
        // A hero that strays is the player's own from the moment the summoning finds it.
        if let Some(k) = kind {
            let strays = self
                .content
                .rules
                .hero_templates
                .get(k)
                .is_some_and(|t| t.maker.as_ref().is_some_and(|m| m.strayed.is_some()));
            if strays && self.meet_own_hero(player, k, rng).is_err() {
                return None;
            }
        }
        if matches!(summon, Some(HeroSummon::Hero | HeroSummon::Champion))
            && self.human() == Some(player)
        {
            if let Some(kind) = kind {
                let champion = summon == Some(HeroSummon::Champion);
                if let Some(o) = self.player_component_mut::<crate::player::Offers>(player) {
                    o.0.push(Offer::Summoned { kind, champion, at });
                    return Some(vec![Event::HeroSummoned { player, kind }]);
                }
            }
        }
        let joined = kind.and_then(|k| self.arrive_at(player, k, at).ok().map(|u| (u, k)));
        Some(match joined {
            Some((unit, kind)) => vec![Event::HeroJoined { player, unit, kind }],
            None => vec![Event::HeroSpellFailed { player, spell }],
        })
    }
}
