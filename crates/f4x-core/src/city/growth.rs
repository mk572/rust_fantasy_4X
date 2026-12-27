//! How cities and outposts grow and are founded.

use crate::city::economy::{Buildings, CityRace, Economy, Farmers, Population};
use crate::city::production::{Production, ProductionItem};
use crate::city::City;
use crate::map::Position;
use crate::player::PlayerId;
use crate::world::rng::GameRng;
use crate::world::World;
use f4x_def::half_int::HalfInt;

pub(crate) fn grow_population(mut pop: Population, delta_tens: i32, cap: u32) -> Population {
    let mut tens = pop.tens as i32 + delta_tens;
    let mut figures = pop.figures as i32;
    while tens >= 100 && figures < cap as i32 {
        tens -= 100;
        figures += 1;
    }
    while tens < 0 {
        if figures > 1 {
            figures -= 1;
            tens += 100;
        } else {
            tens = 0;
        }
    }
    pop.figures = figures as u32;
    pop.tens = tens.clamp(0, 99) as u32;
    pop
}

pub(crate) fn outpost_shrink_chance(
    rules: &f4x_def::rules::OutpostRules,
    enchanted: impl Fn(f4x_def::rules::SpellId) -> bool,
) -> i32 {
    let mut shrink = rules.shrink_percent;
    for &(spell, extra) in &rules.curse_shrink {
        if enchanted(spell) {
            shrink += extra;
        }
    }
    shrink
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OutpostTurn {
    Stays,
    BecameCity,
    Lost,
}

/// The draws are in this order.
pub(crate) fn outpost_step(
    rules: &f4x_def::rules::OutpostRules,
    mut pop: Population,
    grow: i32,
    shrink: i32,
    rng: &mut GameRng,
) -> Population {
    if rng.roll(100) as i32 <= grow {
        pop.tens += rng.roll(rules.gain_die);
    }
    if rng.roll(100) as i32 <= shrink {
        pop.tens = pop.tens.saturating_sub(rng.roll(rules.loss_die));
    }
    if pop.tens >= rules.city_tens {
        pop.figures = 1;
    }
    pop
}

impl World {
    pub(crate) fn apply_growth(&mut self, city: hecs::Entity, delta_tens: i32) -> (u32, u32) {
        let pop = self
            .ecs
            .get::<&Population>(city)
            .map(|p| *p)
            .unwrap_or_default();
        let grown = grow_population(
            pop,
            delta_tens,
            u32::from(self.settings.rules.max_city_size),
        );
        self.change_population(city, |p| *p = grown);
        (pop.figures, grown.figures)
    }

    pub(crate) fn grow_outpost(&mut self, city: hecs::Entity, rng: &mut GameRng) -> OutpostTurn {
        if let Some(steady) = self.content.rules.config.outpost.steady {
            return self.grow_outpost_steadily(city, steady, rng);
        }
        if self.ecs.get::<&Position>(city).is_err() {
            return OutpostTurn::Stays;
        }
        let grow = self.economy().outpost_growth_chance(city);
        let spells = self.spells().city_enchantments(city);
        let shrink = outpost_shrink_chance(&self.content.rules.config.outpost, |n| {
            spells.iter().any(|&(s, _)| s == n)
        });
        let pop = self
            .ecs
            .get::<&Population>(city)
            .map(|p| *p)
            .unwrap_or_default();
        let pop = outpost_step(&self.content.rules.config.outpost, pop, grow, shrink, rng);
        self.change_population(city, |p| *p = pop);
        if pop.figures > 0 {
            OutpostTurn::BecameCity
        } else if pop.tens == 0 {
            OutpostTurn::Lost
        } else {
            OutpostTurn::Stays
        }
    }

    fn grow_outpost_steadily(
        &mut self,
        city: hecs::Entity,
        steady: f4x_def::rules::SteadyOutpost,
        rng: &mut GameRng,
    ) -> OutpostTurn {
        if self.ecs.get::<&Position>(city).is_err() {
            return OutpostTurn::Stays;
        }
        let size = self
            .economy()
            .city_economy_with(city, 0)
            .map_or(0, |e| e.max_size as i32);
        let economy = self.economy();
        let rules = &self.content.rules.config.outpost;
        let rate = economy.outpost_race_growth(city) + economy.outpost_bonus(city);
        // Only what spells and reforms give: race and buildings count for an outpost their own way.
        let mut mods = economy.city_modifiers(city);
        mods.retain(|m| matches!(m.source, f4x_def::rules::stats::Source::Spell(_)));
        let of = |stat| f4x_def::rules::stats::compute(stat, 0, &mods);
        let spells = self.spells().city_enchantments(city);
        let from_spells = |list: &[(crate::rules::SpellId, i32)]| -> i32 {
            list.iter()
                .filter(|(n, _)| spells.iter().any(|&(s, _)| s == *n))
                .map(|&(_, more)| more)
                .sum()
        };
        let owner = economy.city_owner(city);
        let people = (size + steady.extra_size) * steady.factor * rate.max(0) / 100
            + of(crate::rules::Stat::CityGrowth)
            + of(crate::rules::Stat::OutpostGrowth);
        let people = people * (100 + from_spells(&rules.spell_growth)).max(0) / 100
            + from_spells(&rules.spell_people);
        let people = if owner.is_some() && owner == self.human() {
            people
        } else {
            people.max(steady.least_people)
        } + economy.outpost_mineral_growth(city);
        let (below, around) = economy.outpost_land(city);
        let shrink = (steady.shrink_from - size).max(0) + from_spells(&rules.curse_shrink) + around;
        let people = people + below + (-shrink).max(0);
        let roll = rng.roll(100) as i32;
        let lost = match steady.shrink_tens as i32 * 10 {
            _ if roll > shrink => 0,
            lost if steady.shrink_by_roll => lost + rate.max(0) * shrink / roll.max(1),
            lost => lost,
        };
        let change = match people - lost {
            up if up > 0 => up * (100 + of(crate::rules::Stat::OutpostGrowthPercent)).max(0) / 100,
            down => down * (100 + of(crate::rules::Stat::CityShrinkPercent)).max(0) / 100,
        };
        let growth = self.content.rules.config.city.admin_skill.as_ref();
        let skilled = growth
            .zip(owner)
            .and_then(|(rule, o)| economy.admin_percent(o, rule.growth))
            .map_or(0, |(percent, _)| {
                (change.abs() * percent / 100).max(percent)
            });
        let change = change + skilled + economy.rival_growth(city);
        let city_tens = rules.city_tens;
        let mut pop = self
            .ecs
            .get::<&Population>(city)
            .map(|p| *p)
            .unwrap_or_default();
        pop.tens = pop.tens.saturating_add_signed((change + 5).div_euclid(10));
        if pop.tens >= city_tens {
            pop.figures = 1;
        }
        self.change_population(city, |p| *p = pop);
        if pop.figures > 0 {
            OutpostTurn::BecameCity
        } else if pop.tens == 0 {
            OutpostTurn::Lost
        } else {
            OutpostTurn::Stays
        }
    }

    pub(crate) fn change_population(
        &mut self,
        city: hecs::Entity,
        change: impl FnOnce(&mut Population),
    ) -> bool {
        let Ok(mut pop) = self.ecs.get::<&Population>(city).map(|p| *p) else {
            return false;
        };
        let before = pop.figures;
        change(&mut pop);
        self.put(city, pop);
        if pop.figures != before {
            let min = self.economy().city_min_farmers(city);
            let farmers = self.ecs.get::<&Farmers>(city).map_or(0, |f| f.0);
            self.put(city, Farmers(farmers.clamp(min, pop.figures)));
        }
        true
    }

    /// # Panics
    ///
    /// For a founder that is not in the game.
    #[expect(clippy::expect_used, reason = "whoever founds a city is a player")]
    pub(crate) fn found_city(&mut self, founding: Founding) -> hecs::Entity {
        let Founding {
            owner,
            pos,
            name,
            race,
            population: figures,
            buildings,
            garrison,
        } = founding;
        let mut buildings = buildings;
        if figures == 0 {
            for &b in &self.content.rules.config.outpost.buildings {
                if !buildings.contains(&b) {
                    buildings.push(b);
                }
            }
        }
        let serial = self.take_serial();
        let owner_entity = self.player_entity(owner).expect("a city has an owner");
        let city = self.ecs.spawn((
            serial,
            City { name },
            crate::player::Owner(owner_entity),
            pos,
            Population {
                figures,
                tens: if figures == 0 {
                    self.content.rules.config.outpost.start_tens
                } else {
                    0
                },
            },
            Farmers(0),
            Buildings(buildings),
            Production {
                item: Some(ProductionItem::Housing),
                progress: HalfInt::ZERO,
            },
        ));
        self.city_index.founded(&self.ecs, city, pos, owner_entity);
        if let Some(r) = race {
            self.put(city, CityRace(r));
            if self
                .wizard(owner)
                .is_some_and(|w| w.capital_race().is_none())
            {
                self.wizard_set(owner, crate::wizard::entity::CapitalRace(Some(r)));
            }
        }
        let farmers = self.economy().city_min_farmers(city);
        self.put(city, Farmers(farmers));
        if owner != crate::player::MONSTERS {
            let sight = self.economy().city_sight(city);
            self.explore(owner, pos, sight);
        }
        for unit in garrison {
            let soldier = self.spawn_unit(owner, pos, unit);
            if !self.fed_budget(owner).pays_its_way() {
                self.despawn_with_spells(soldier);
                break;
            }
        }
        city
    }
}

pub(crate) struct Founding {
    pub owner: PlayerId,
    pub pos: Position,
    pub name: String,
    pub race: Option<crate::rules::RaceId>,
    pub population: u32,
    pub buildings: Vec<crate::rules::BuildingId>,
    pub garrison: Vec<crate::rules::UnitId>,
}

impl Founding {
    pub(crate) fn bare(
        owner: PlayerId,
        pos: Position,
        name: String,
        race: Option<crate::rules::RaceId>,
        population: u32,
    ) -> Founding {
        Founding {
            owner,
            pos,
            name,
            race,
            population,
            buildings: Vec::new(),
            garrison: Vec::new(),
        }
    }
}

impl Economy<'_> {
    pub(crate) fn outpost_growth_chance(&self, city: hecs::Entity) -> i32 {
        let grow = self.outpost_growth_raw(city);
        crate::player::Bonus::of(self.outpost_bonus(city), grow)
    }

    fn outpost_bonus(&self, city: hecs::Entity) -> i32 {
        self.city_owner(city)
            .and_then(|o| crate::player::component::<crate::player::Bonus>(self.ecs, o))
            .map_or(100, |b| b.outpost_growth)
    }

    fn outpost_race_growth(&self, city: hecs::Entity) -> i32 {
        let race = self.ecs.get::<&CityRace>(city).ok().map(|r| r.0);
        race.map_or(self.content.rules.config.outpost.raceless_growth, |r| {
            self.content.rules.races.get(r).outpost_growth
        })
    }

    fn outpost_mineral_growth(&self, city: hecs::Entity) -> i32 {
        let (Ok(at), Some(map)) = (self.ecs.get::<&Position>(city).map(|p| *p), self.map) else {
            return 0;
        };
        let grid = map.plane(at.plane);
        self.city_area(at)
            .into_iter()
            .filter_map(|(p, _)| grid.mineral(p.x as i32, p.y as i32))
            .filter_map(|f| self.content.features.try_get(f))
            .map(|f| f.city.outpost_growth)
            .sum()
    }

    fn outpost_growth_raw(&self, city: hecs::Entity) -> i32 {
        if self.ecs.get::<&Position>(city).is_err() {
            return 0;
        }
        let outpost = &self.content.rules.config.outpost;
        let mut grow = self.outpost_race_growth(city) + self.outpost_mineral_growth(city);
        if self.map.is_some() && outpost.steady.is_none() {
            grow += self
                .city_economy_with(city, 0)
                .map_or(0, |e| e.max_size as i32);
        }
        let spells = self.city_spells(city);
        for &(spell, extra) in &outpost.spell_growth {
            if spells.iter().any(|&(s, _)| s == spell) {
                grow += extra;
            }
        }
        grow
    }
}
