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
        let percent = economy.outpost_growth_raw(city) + economy.outpost_bonus(city) - 100;
        // Only what spells and reforms give: race and buildings count for an outpost their own way.
        let mut mods = economy.city_modifiers(city);
        mods.retain(|m| matches!(m.source, f4x_def::rules::stats::Source::Spell(_)));
        let of = |stat| f4x_def::rules::stats::compute(stat, 0, &mods);
        let more = 100 + of(crate::rules::Stat::OutpostGrowthPercent);
        let people = (size + steady.extra_size) * steady.factor * (100 + percent).max(0) / 100
            * more.max(0)
            / 100
            + of(crate::rules::Stat::CityGrowth)
            + economy.rival_growth(city);
        let spells = self.spells().city_enchantments(city);
        let curses: i32 = self
            .content
            .rules
            .config
            .outpost
            .curse_shrink
            .iter()
            .filter(|(n, _)| spells.iter().any(|&(s, _)| s == *n))
            .map(|&(_, more)| more)
            .sum();
        let shrink = (steady.shrink_from - size).max(0) + curses;
        let city_tens = self.content.rules.config.outpost.city_tens;
        let mut pop = self
            .ecs
            .get::<&Population>(city)
            .map(|p| *p)
            .unwrap_or_default();
        pop.tens += u32::try_from((people + 5) / 10).unwrap_or(0);
        let less = of(crate::rules::Stat::CityShrinkPercent).max(-100);
        if rng.roll(100) as i32 <= shrink {
            let lost = steady.shrink_tens as i32 * (100 + less) / 100;
            pop.tens = pop.tens.saturating_sub(lost.max(0) as u32);
        }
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

    fn outpost_growth_raw(&self, city: hecs::Entity) -> i32 {
        let Some(at) = self.ecs.get::<&Position>(city).ok().map(|p| *p) else {
            return 0;
        };
        let race = self.ecs.get::<&CityRace>(city).ok().map(|r| r.0);
        let outpost = &self.content.rules.config.outpost;
        let mut grow = race.map_or(outpost.raceless_growth, |r| {
            self.content.rules.races.get(r).outpost_growth
        });
        if let Some(grid) = self.map.map(|m| m.plane(at.plane)) {
            if outpost.steady.is_none() {
                grow += self
                    .city_economy_with(city, 0)
                    .map_or(0, |e| e.max_size as i32);
            }
            for (p, _) in self.city_area(at) {
                if let Some(f) = grid
                    .mineral(p.x as i32, p.y as i32)
                    .and_then(|f| self.content.features.try_get(f))
                {
                    grow += f.city.outpost_growth;
                }
            }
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
