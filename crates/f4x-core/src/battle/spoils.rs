//! Gives out the experience and fame a battle won.

use crate::world::rng::GameRng;
use crate::world::{Event, World};
use f4x_battle::battle::outcome::BattleOutcome;
pub use f4x_battle::battle::spoils::Spoils;
use f4x_battle::unit::Status;
use f4x_def::half_int::HalfInt;
use f4x_def::rules::{Booty, UnitKind};

impl World {
    pub(super) fn give_spoils(
        &mut self,
        outcome: &BattleOutcome,
        survivors: &[hecs::Entity],
        booty: i32,
    ) -> Vec<Event> {
        let Some(winner) = outcome.winner else {
            return Vec::new();
        };
        let spoils = &outcome.spoils;
        let (won, lost) = (outcome.player_of(winner), outcome.player_of(winner.other()));
        let loser_fame = spoils.loser_fame;
        if spoils.experience == 0 && spoils.winner_fame == 0 && loser_fame == 0 && booty == 0 {
            return Vec::new();
        }
        let hero_percent = crate::player::component::<crate::player::Bonus>(&self.ecs, won)
            .map_or(100, |b| b.hero_xp);
        for &unit in survivors {
            let hero = self
                .units()
                .unit_def(unit)
                .is_some_and(|d| d.kind == f4x_def::rules::UnitKind::Hero);
            let amount = if hero {
                u32::try_from(crate::player::Bonus::of(
                    hero_percent,
                    i32::try_from(spoils.experience).unwrap_or(i32::MAX),
                ))
                .unwrap_or(0)
            } else {
                spoils.experience
            };
            self.gain_xp(unit, amount);
        }
        self.add_fame(won, spoils.winner_fame);
        self.add_fame(lost, loser_fame);
        if let Some(t) = self.treasury_mut(won) {
            t.gold += HalfInt::from_int(booty);
        }
        vec![Event::BattleSpoils {
            player: won,
            gold: booty,
            experience: spoils.experience,
            fame: spoils.winner_fame,
            loser_fame,
        }]
    }

    /// The gold the winner's units are paid for what the loser lost (`AbilityDef::booty`).
    pub(super) fn booty(
        &self,
        outcome: &BattleOutcome,
        sources: &[hecs::Entity],
        rng: &mut GameRng,
    ) -> i32 {
        let Some(winner) = outcome.winner else {
            return 0;
        };
        let units = self.units();
        let (mut paid, mut lost): (Vec<Booty>, Vec<hecs::Entity>) = Default::default();
        for u in &outcome.units {
            let Some(&entity) = sources.get(u.source) else {
                continue;
            };
            let dead = u.status == Status::Dead && !u.revived;
            if u.side != winner && dead {
                lost.push(entity);
            } else if u.side == winner && !dead {
                let abilities = units.unit_abilities(entity);
                let defs = (abilities.iter())
                    .filter_map(|&a| self.content.rules.abilities.try_get(a)?.booty);
                paid.extend(defs.filter(|b| !paid.contains(b)).collect::<Vec<_>>());
            }
        }
        let of_kind = |kind| {
            (lost.iter()).filter(move |&&u| units.unit_def(u).is_some_and(|d| d.kind == kind))
        };
        let pay = |b: Booty, rng: &mut GameRng| match b {
            Booty::Ships(most) => {
                let ships = of_kind(UnitKind::Ship).count() as u32;
                if ships > 0 {
                    ships * (rng.roll(most + 1) - 1)
                } else {
                    0
                }
            }
            Booty::HeroLevels(gold) => {
                let levels = of_kind(UnitKind::Hero).map(|&h| units.unit_level(h) as u32 + 1);
                gold * levels.sum::<u32>()
            }
        };
        paid.into_iter().map(|b| pay(b, rng)).sum::<u32>() as i32
    }

    /// Who has held a city takes up its weapons (`CityRules::arms_victors`).
    pub(super) fn arm_victors(&mut self, outcome: &BattleOutcome, survivors: &[hecs::Entity]) {
        if !self.content.rules.config.city.arms_victors {
            return;
        }
        let city = outcome.site.and_then(|at| self.economy().city_at(at));
        let quality = city.map_or(0, |c| self.economy().city_weapon_quality(c));
        for &unit in survivors {
            let (kind, now) = {
                let units = self.units();
                let kind = units.unit_def(unit).map(|d| d.kind);
                (kind, units.unit_weapon_quality(unit))
            };
            let armed =
                matches!(kind, Some(k) if !matches!(k, UnitKind::Summoned | UnitKind::Undead));
            if armed && quality > now {
                self.arm_unit(unit, quality, &[]);
            }
        }
    }
}
