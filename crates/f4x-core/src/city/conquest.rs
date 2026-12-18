//! What happens to a city that falls: the fame and gold it changes, the citizens and buildings
//! the fighting costs, and the choice to raze it.
//!
//! The rules follow the original's `End_Of_Combat` and `Combat_Results_Scroll`:
//!
//! - **An outpost** (no citizens) is destroyed when taken.
//! - **Any other city is kept** at first. The loser loses fame equal to the city's size (1 for a
//!   hamlet to 5), the winner gains the size less two (not below nothing), and the winner
//!   loots a share of the loser's gold: the loser's treasury times this city's citizens over all
//!   the loser's citizens (an independent city has its own treasury, which is all of it).
//! - **The fighting hurts the city.** Every citizen but one dies with a chance of 10 percent
//!   plus twice the *city damage*, at most 50 percent, and every building that nothing else needs
//!   is destroyed with a chance of the city damage plus 10 percent, at most 75 percent. City
//!   damage is one for each of the winner's units standing inside the city at the start of each
//!   turn of the battle (`Battle::city_damage`), so a long siege inside the walls costs more.
//! - **The winner may then raze it** ([`Command::RazeCity`]) until their turn ends: another
//!   fame penalty of the size, a tenth of the cost of each building as gold, and the
//!   city is gone. The wizard whose fortress it was is banished either way.
//!
//! [`Command::RazeCity`]: crate::world::Command::RazeCity
//!
//! Tests: `tests/it/c9_conquest.rs`.

use crate::city::economy::{Buildings, Economy, Population};
use crate::city::production::{Production, ProductionItem};
use crate::city::City;
use crate::player::PlayerId;
use crate::rules::BuildingId;
use crate::world::rng::GameRng;
use crate::world::{Event, World};
use f4x_def::half_int::HalfInt;
use f4x_def::rules::DamageChance;

/// Marks a city taken this turn by the player it holds, who may still raze it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Conquered(pub hecs::Entity);

/// A city's size class: 0 for an outpost, then one more for each entry of `city_size_from`
/// (`rules.ron`) its citizens have reached.
pub fn city_size_class(rules: &crate::rules::Rules, citizens: u32) -> u32 {
    rules
        .config
        .city_size_from
        .iter()
        .filter(|&&from| citizens >= from)
        .count() as u32
}

/// The fame the loser loses and the winner gains when a city of size class `size` is kept:
/// the size, and the size less `kept_fame_less` (not below nothing).
pub(crate) fn fame_change(rules: &f4x_def::rules::CityRules, size: i32) -> (i32, i32) {
    (size, (size - rules.kept_fame_less).max(0))
}

/// The share of the loser's gold that a city loots: the treasury (not below nothing) times this
/// city's citizens over all the loser's citizens.
pub(crate) fn loot_share(gold: HalfInt, citizens: u32, all_citizens: u32) -> HalfInt {
    if all_citizens == 0 {
        return HalfInt::ZERO;
    }
    gold.max(HalfInt::ZERO)
        .scaled(i64::from(citizens), i64::from(all_citizens))
}

/// What the fighting cost a city.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Toll {
    pub citizens_lost: u32,
    pub buildings_lost: u32,
}

/// The fighting kills citizens and wrecks buildings: every citizen but one dies with the chance
/// `citizen_toll` gives the city damage, and every building with the chance `building_toll` gives
/// it (`city` of `rules.ron`) unless `destroy` says another building needs it. One draw per
/// citizen but one, then one per building, in that order.
pub(crate) fn fighting_toll(
    (citizen_toll, building_toll): (DamageChance, DamageChance),
    citizens: u32,
    city_damage: u32,
    built: &[BuildingId],
    rng: &mut GameRng,
    mut destroy: impl FnMut(BuildingId) -> bool,
) -> Toll {
    let damage = city_damage as i32;
    let percent = citizen_toll.percent(damage);
    let mut citizens_lost = 0;
    for _ in 0..citizens.saturating_sub(1) {
        if rng.roll(100) as i32 <= percent {
            citizens_lost += 1;
        }
    }
    let chance = building_toll.percent(damage);
    let mut buildings_lost = 0;
    for &b in built {
        if rng.roll(100) as i32 <= chance && destroy(b) {
            buildings_lost += 1;
        }
    }
    Toll {
        citizens_lost,
        buildings_lost,
    }
}

/// The gold razing a city brings: `razing_loot_percent` of the cost of each building.
pub(crate) fn razing_loot(
    rules: &f4x_def::rules::CityRules,
    costs: impl IntoIterator<Item = u32>,
) -> i32 {
    costs
        .into_iter()
        .map(|c| (c * rules.razing_loot_percent / 100) as i32)
        .sum()
}

/// The fame razing a city costs: `razing_fame_percent` of its size class, negated (all of it,
/// as losing it to an enemy does, by the wiki's article on Fame; a mod may make it a gain).
pub(crate) fn razing_fame_loss(rules: &f4x_def::rules::CityRules, size: i32) -> i32 {
    -(size * rules.razing_fame_percent / 100)
}

/// Why a building was not destroyed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DestroyError {
    /// A building that is built needs this one, directly or down a chain of requirements; it
    /// is the first such. The normal reason: a tremor or a fight spares what holds up another.
    NeededBy(BuildingId),
    /// The city does not have this building.
    NotBuilt,
    /// The entity has no buildings: it is not a city.
    NotACity,
}

/// Destroy a building, unless another that is built needs it (also down a chain), or it is not
/// there.
pub(crate) fn destroy_building(
    ecs: &mut hecs::World,
    map: Option<&crate::map::Map>,
    content: &f4x_def::content::Content,
    city: hecs::Entity,
    building: BuildingId,
) -> Result<(), DestroyError> {
    match ecs.get::<&Buildings>(city) {
        Err(_) => return Err(DestroyError::NotACity),
        Ok(b) if !b.0.contains(&building) => return Err(DestroyError::NotBuilt),
        Ok(_) => {}
    }
    if let Some(by) = Economy::new(ecs, map, content).first_dependant(city, building) {
        return Err(DestroyError::NeededBy(by));
    }
    let mut b = ecs
        .get::<&mut Buildings>(city)
        .map_err(|_| DestroyError::NotACity)?;
    b.0.retain(|&x| x != building);
    Ok(())
}

impl Economy<'_> {
    pub fn citizens(&self, city: hecs::Entity) -> u32 {
        self.ecs.get::<&Population>(city).map_or(0, |p| p.figures)
    }

    /// How much gold taking `city` loots from its owner: the owner's gold in proportion to the
    /// city's share of their citizens.
    pub fn conquest_loot(&self, city: hecs::Entity) -> HalfInt {
        let Some(owner) = self.city_owner(city) else {
            return HalfInt::ZERO;
        };
        let all: u32 = self
            .cities()
            .into_iter()
            .filter(|(_, c, _)| c.owner == owner)
            .map(|(e, ..)| self.citizens(e))
            .sum();
        let gold = crate::player::component::<crate::player::Treasury>(self.ecs, owner)
            .map_or(HalfInt::ZERO, |t| t.gold);
        loot_share(gold, self.citizens(city), all)
    }
}

impl World {
    /// `winner` takes `city` after the fighting, which did `city_damage` to it.
    pub fn conquer_city(
        &mut self,
        city: hecs::Entity,
        winner: PlayerId,
        city_damage: u32,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let Some(loser) = self.economy().city_owner(city) else {
            return Vec::new();
        };
        if loser == winner {
            return Vec::new();
        }
        if winner == crate::player::MONSTERS {
            return self.rampage_city(city, city_damage, &[], rng);
        }
        let citizens = self.economy().citizens(city);
        if citizens == 0 {
            // An outpost is destroyed, not held.
            let mut events = self.capture_city(city, winner, rng);
            if let Some(taker) = self.player_entity(winner) {
                self.put(city, Conquered(taker));
            }
            events.extend(self.remove_city(city, rng));
            return events;
        }
        self.city_taken_relations(winner, loser);
        let size = city_size_class(&self.content.rules, citizens) as i32;
        let (fame_lost, fame_gained) = fame_change(&self.content.rules.config.city, size);
        let mut loot = self.economy().conquest_loot(city);
        if let Some((_, a_conquest)) = self
            .content
            .rules
            .config
            .spell_effects
            .changes
            .time_stop_growth
        {
            // A town taken stirs history: nothing is looted while time stands still.
            if self.time_stopper() == Some(winner) {
                self.extras.time_stop_upkeep += a_conquest;
                loot = f4x_def::half_int::HalfInt::ZERO;
            }
        }
        let loser_is_wizard = self.is_wizard(loser);
        if loser_is_wizard {
            self.add_fame(loser, -fame_lost);
        }
        self.add_fame(winner, fame_gained);
        if let Some(t) = self.treasury_mut(winner) {
            t.gold += loot;
        }
        if let Some(t) = self.treasury_mut(loser) {
            t.gold = (t.gold - loot).max(HalfInt::ZERO);
        }

        // The fighting kills citizens and wrecks buildings.
        let built: Vec<_> = self
            .ecs
            .get::<&Buildings>(city)
            .map(|b| b.0.clone())
            .unwrap_or_default();
        let mut lost = Vec::new();
        let city_rules = &self.content.rules.config.city;
        // The ruin a wizard's conquest adds to the damage is the level's (`conquest_toll_percent`).
        let building_toll = f4x_def::rules::DamageChance {
            base: i32::from(self.settings.world.conquest_toll_percent),
            ..city_rules.building_toll
        };
        let chances = (city_rules.citizen_toll, building_toll);
        let toll = fighting_toll(chances, citizens, city_damage, &built, rng, |b| {
            // The fight spares a building that holds up another, and skips one that is gone.
            let gone =
                destroy_building(&mut self.ecs, self.map.as_ref(), &self.content, city, b).is_ok();
            if gone {
                lost.push(b);
            }
            gone
        });
        self.change_population(city, |p| p.figures -= toll.citizens_lost);

        let mut events = vec![Event::CityLooted {
            city,
            gold: loot.floor(),
            citizens_lost: toll.citizens_lost,
            buildings_lost: lost,
            fame_lost: if loser_is_wizard { fame_lost } else { 0 },
            fame_gained,
        }];
        events.extend(self.capture_city(city, winner, rng));
        // The new owner starts afresh (the old owner's spells ended in `capture_city`).
        self.put(
            city,
            Production {
                item: Some(ProductionItem::TradeGoods),
                progress: HalfInt::ZERO,
            },
        );
        let farmers = self.economy().city_min_farmers(city);
        self.put(city, crate::city::economy::Farmers(farmers));
        if let Some(by) = self.player_entity(winner) {
            self.put(city, Conquered(by));
        }
        events
    }

    /// Destroy a building, unless another that is built needs it (also down a chain).
    pub(crate) fn destroy_building(
        &mut self,
        city: hecs::Entity,
        building: BuildingId,
    ) -> Result<(), DestroyError> {
        destroy_building(
            &mut self.ecs,
            self.map.as_ref(),
            &self.content,
            city,
            building,
        )
    }

    /// The winner razes the city they have just taken: more fame lost, a tenth of the
    /// buildings' cost looted, and the city is gone.
    pub fn raze_city(
        &mut self,
        player: PlayerId,
        city: hecs::Entity,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let Some(Conquered(by)) = self.ecs.get::<&Conquered>(city).ok().map(|c| *c) else {
            return vec![Event::Rejected(crate::world::Rejection::Raze(
                RazeError::NotJustTaken,
            ))];
        };
        if self.player_entity(player) != Some(by) || self.economy().city_owner(city) != Some(player)
        {
            return vec![Event::Rejected(crate::world::Rejection::Raze(
                RazeError::NotJustTaken,
            ))];
        }
        let size = city_size_class(&self.content.rules, self.economy().citizens(city)) as i32;
        let rules = &self.content.rules;
        let loot = self
            .ecs
            .get::<&Buildings>(city)
            .map(|b| {
                razing_loot(
                    &rules.config.city,
                    b.0.iter().map(|&b| rules.buildings.get(b).cost),
                )
            })
            .unwrap_or(0);
        let fame_lost = razing_fame_loss(&rules.config.city, size);
        self.add_fame(player, -fame_lost);
        if let Some(t) = self.treasury_mut(player) {
            t.gold += loot;
        }
        let mut events = Vec::new();
        events.extend(self.remove_city(city, rng));
        events.push(Event::CityRazed {
            player,
            gold: loot,
            fame_lost,
        });
        events
    }

    /// The window to raze a city `player` took closes when their turn ends.
    pub(crate) fn close_raze_windows(&mut self, player: crate::player::PlayerId) {
        let Some(taker) = self.player_entity(player) else {
            return;
        };
        let marked: Vec<hecs::Entity> = self
            .ecs
            .query::<(hecs::Entity, (&City, &Conquered))>()
            .iter()
            .filter(|(_, (_, c))| c.0 == taker)
            .map(|(e, _)| e)
            .collect();
        for e in marked {
            self.strip::<Conquered>(e);
        }
    }
}

/// Why a raze was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RazeError {
    /// The city was not taken by this player this turn.
    NotJustTaken,
}

impl RazeError {
    /// The key of its sentence in `content/text`.
    pub fn key(self) -> &'static str {
        match self {
            Self::NotJustTaken => "refuse_map.raze_error_not_just_taken",
        }
    }
}
