//! How cities grow, outposts included, and how a city is founded. The sums are plain
//! functions over the people and the random numbers ([`grow_population`], [`outpost_step`],
//! [`outpost_shrink_chance`]); the `World` side reads the city and applies the result.
//!
//! Tests: `tests/it/c9_city.rs`, `tests/it/c9_turn.rs`.

use crate::city::economy::{Buildings, CityRace, Economy, Farmers, Population};
use crate::city::production::{Production, ProductionItem};
use crate::city::City;
use crate::map::Position;
use crate::player::PlayerId;
use crate::world::rng::GameRng;
use crate::world::World;
use f4x_def::half_int::HalfInt;

/// Apply `delta_tens` to a city's people: tens of 100 make a citizen (up to `cap`); a city
/// that loses people drops a citizen but never below one, and never below zero tens.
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

/// The chance (percent) that an outpost loses people in a turn: `shrink_percent`, and more for
/// each curse of `curse_shrink` on it. `enchanted` says whether the outpost has that spell (by
/// number) on it.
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

/// What became of an outpost in a turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OutpostTurn {
    Stays,
    BecameCity,
    /// It had no people left and is destroyed.
    Lost,
}

// The tens of people a new outpost starts with and at which it becomes a city of one are `outpost` of
// `rules.ron`.

/// One turn of an outpost: by chance it gains up to `gain_die` tens of people, and by another
/// chance it loses up to `loss_die`; at `outpost.city_tens` it becomes a city of one. The draws are in this
/// order. An outpost left with no people is not changed here: see [`World::grow_outpost`].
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
    /// Divide a city's population into whole citizens and tens, applying `delta_tens`.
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

    /// Outposts grow a few tens of people at a time, by chance. One left with none is lost.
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

    /// [`Self::grow_outpost`] by the formula of `SteadyOutpost`.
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
        // A steady outpost's formula adds its percents to 100, so the difficulty bonus adds its
        // excess over 100 points to them instead of multiplying them (Caster of Magic: 90 to 150).
        let economy = self.economy();
        let percent = economy.outpost_growth_raw(city) + economy.outpost_bonus(city) - 100;
        let people = (size + steady.extra_size) * steady.factor * (100 + percent).max(0) / 100;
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
        if rng.roll(100) as i32 <= shrink {
            pop.tens = pop.tens.saturating_sub(steady.shrink_tens);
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

    /// Change a city's people: every change of them in a game goes through here. When the number
    /// of citizens moves, up or down, the farmers are readjusted with it: no more than the
    /// citizens and no fewer than it takes to feed them (`Economy::city_min_farmers`); a number
    /// within those stays. False when `city` has no people to change.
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

    /// Found a city (or outpost, with no population) with all its economic components: every
    /// city of every owner starts here. It starts with the buildings of `founding` and with its
    /// garrison, in order, as long as the owner's budget, with its farmers feeding everyone,
    /// pays for each soldier ([`World::fed_budget`]). Its farmers are the fewest that feed its
    /// people; the owner sets them, and its taxes, as any player does (design.md section 8).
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
        // A new outpost starts with what the rules give one.
        let mut buildings = buildings;
        if figures == 0 {
            for &b in &self.content.rules.config.outpost.buildings {
                if !buildings.contains(&b) {
                    buildings.push(b);
                }
            }
        }
        let serial = self.take_serial();
        let city = self.ecs.spawn((
            serial,
            City { name },
            crate::player::Owner(self.player_entity(owner).expect("a city has an owner")),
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
        let owner_entity = self.player_entity(owner).expect("a city has an owner");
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

/// What a new city starts with ([`World::found_city`]).
pub(crate) struct Founding {
    pub owner: PlayerId,
    pub pos: Position,
    pub name: String,
    pub race: Option<crate::rules::RaceId>,
    /// Its citizens; none for an outpost.
    pub population: u32,
    pub buildings: Vec<crate::rules::BuildingId>,
    /// The soldiers it is given, in order, as many as its owner can keep.
    pub garrison: Vec<crate::rules::UnitId>,
}

impl Founding {
    /// A city with its people and nothing else.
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
    /// The chance (percent) that an outpost gains people this turn: the land's food, the race, the
    /// minerals and wild game in reach, and Gaia's Blessing and Stream of Life. The computer
    /// wizards' bonus is applied at the end.
    pub(crate) fn outpost_growth_chance(&self, city: hecs::Entity) -> i32 {
        let grow = self.outpost_growth_raw(city);
        crate::player::Bonus::of(self.outpost_bonus(city), grow)
    }

    /// The computer wizard's difficulty bonus to its outposts' growth, as a percent (100: none).
    fn outpost_bonus(&self, city: hecs::Entity) -> i32 {
        self.city_owner(city)
            .and_then(|o| crate::player::component::<crate::player::Bonus>(self.ecs, o))
            .map_or(100, |b| b.outpost_growth)
    }

    /// [`Self::outpost_growth_chance`] before the difficulty bonus.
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
            // Food from the land, wild game included (it counts in the city's food). A steady
            // outpost has the size in its formula instead.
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
