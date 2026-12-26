//! The lines that add up to the figures on the city screen.

use super::*;
use crate::rules::{BuildingId, RaceId, SpellId};
pub use f4x_def::rules::Resource;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    Farmers,
    Workers,
    Taxes,
    Dwarves,
    Mines,
    Trade,
    Terrain,
    WildGame,
    Citizens,
    TradeGoods,
    BeyondLand,
    Race(RaceId),
    Building(BuildingId),
    Spell(SpellId),
    Other,
    Remote,
    Adjustment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Line {
    pub item: Item,
    pub amount: HalfInt,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Breakdown {
    pub resource: Resource,
    pub lines: Vec<Line>,
    pub total: HalfInt,
    pub upkeep: HalfInt,
}

fn item_of(source: Source) -> Item {
    match source {
        Source::Race(r) => Item::Race(r),
        Source::Building(b) => Item::Building(b),
        Source::Spell(s) => Item::Spell(s),
        _ => Item::Other,
    }
}

fn tagged(stat: Stat, mods: &[Modifier]) -> Vec<(Item, Modifier)> {
    mods.iter()
        .filter(|m| m.stat == stat)
        .map(|m| (item_of(m.source), *m))
        .collect()
}

fn stepped(
    lines: &mut Vec<Line>,
    mods: &[(Item, Modifier)],
    eval: &dyn Fn(&[Modifier]) -> HalfInt,
) -> HalfInt {
    use crate::rules::ModOp;
    let mut applied: Vec<Modifier> = Vec::new();
    let mut before = eval(&applied);
    for op in [
        ModOp::Add,
        ModOp::Percent,
        ModOp::Min,
        ModOp::Max,
        ModOp::Set,
    ] {
        for (item, m) in mods.iter().filter(|(_, m)| m.op == op) {
            applied.push(*m);
            let now = eval(&applied);
            put(lines, *item, now - before);
            before = now;
        }
    }
    before
}

fn put(lines: &mut Vec<Line>, item: Item, amount: HalfInt) {
    if amount == HalfInt::ZERO {
        return;
    }
    match lines.iter_mut().find(|l| l.item == item) {
        Some(l) => l.amount += amount,
        None => lines.push(Line { item, amount }),
    }
}

impl Economy<'_> {
    pub fn city_breakdown(&self, city: hecs::Entity, resource: Resource) -> Option<Breakdown> {
        if matches!(resource, Resource::Mana | Resource::Skill) {
            return None;
        }
        let farmers = self.ecs.get::<&Farmers>(city).map_or(0, |f| f.0);
        let eco = self.city_economy_with(city, farmers)?;
        let at = *self.ecs.get::<&Position>(city).ok()?;
        let owner = self.city_owner(city)?;
        let race_id = self.ecs.get::<&CityRace>(city).ok().map(|r| r.0);
        let rules = &self.content.rules;
        let race: Option<&RaceDef> = race_id.map(|r| rules.races.get(r));
        let figures = eco.figures;
        let mods = {
            let mods = self.city_modifiers(city);
            let built = self.built(city).map(|b| b.to_vec()).unwrap_or_default();
            self.staffed_modifiers(
                &mods,
                &built,
                figures,
                eco.farmers,
                eco.workers,
                eco.max_size,
            )
            .into_owned()
        };
        let ctx = self.square_ctx(city)?;
        let land = self.land_of(city, at, ctx)?;
        let terrain_food = land.terrain_food.floor_half();
        let (farmers, workers, rebels) = (eco.farmers, eco.workers, eco.rebels);

        let per_worker = self.worker_production(race);
        let mut lines: Vec<Line> = Vec::new();
        let mut upkeep = HalfInt::ZERO;
        match resource {
            Resource::Food => {
                let rate = self.farmer_food(race);
                put(&mut lines, Item::Farmers, rate * farmers as i32);
                let mut rate_lines = Vec::new();
                stepped(&mut rate_lines, &tagged(Stat::FarmerFood, &mods), &|m| {
                    compute_half(Stat::FarmerFood, rate, m)
                });
                for l in rate_lines {
                    put(&mut lines, l.item, l.amount * farmers as i32);
                }
                let farmer_rate = compute_half(Stat::FarmerFood, rate, &mods);
                let base = farmer_rate * farmers as i32;
                let food = stepped(&mut lines, &tagged(Stat::CityFood, &mods), &|m| {
                    compute_half(Stat::CityFood, base, m)
                });
                let limit = self.farm_limit(terrain_food, eco.max_size);
                let mut made = food;
                if food > limit {
                    let lost = food - (limit + (food - limit) / 2);
                    put(&mut lines, Item::BeyondLand, HalfInt::ZERO - lost);
                    made = stepped(
                        &mut lines,
                        &tagged(Stat::OverfarmingReturnPercent, &mods),
                        &|m| {
                            let back = compute(Stat::OverfarmingReturnPercent, 0, m).max(0);
                            food - lost + lost.percent(back)
                        },
                    );
                }
                let after = |lines: &mut Vec<Line>, made: HalfInt, stat| {
                    stepped(lines, &tagged(stat, &mods), &|m| {
                        made + made.percent(compute(stat, 0, m).max(-100))
                    })
                };
                made = after(&mut lines, made, Stat::CityFoodAfterPercent);
                put(&mut lines, Item::WildGame, land.wild_food);
                made = after(&mut lines, made + land.wild_food, Stat::CityFoodLandPercent);
                made += stepped(&mut lines, &tagged(Stat::CityFoodFlat, &mods), &|m| {
                    compute_half(Stat::CityFoodFlat, HalfInt::ZERO, m)
                });
                after(&mut lines, made, Stat::CityFoodTotalPercent);
                stepped(&mut lines, &tagged(Stat::CityFoodEaten, &mods), &|m| {
                    HalfInt::ZERO - compute_half(Stat::CityFoodEaten, HalfInt::ZERO, m)
                });
                upkeep = HalfInt::from_int(figures as i32);
            }
            Resource::Production => {
                let worked = per_worker * workers as i32;
                let farmed = HalfInt::HALF * farmers as i32;
                put(&mut lines, Item::Workers, worked);
                put(&mut lines, Item::Farmers, farmed);
                let base = worked + farmed;
                let mut tagged_mods = tagged(Stat::CityProduction, &mods);
                tagged_mods.push((
                    Item::Terrain,
                    Modifier::new(
                        Stat::CityProduction,
                        crate::rules::ModOp::Percent,
                        land.production_percent,
                        Source::Other,
                    ),
                ));
                stepped(&mut lines, &tagged_mods, &|m| {
                    compute_half(Stat::CityProduction, base, m)
                });
            }
            Resource::Gold => {
                let tax_rate = crate::player::component::<crate::player::Tax>(self.ecs, owner)
                    .map_or(1, |t| t.0) as usize;
                let taxes = self.taxes(tax_rate, figures - rebels.min(figures));
                let collected = Self::race_taxes(taxes, race, self.capital_race(owner) == race_id);
                put(&mut lines, Item::Taxes, taxes);
                put(&mut lines, Item::Dwarves, collected - taxes);
                put(&mut lines, Item::Mines, land.mine_gold);
                let base = collected + land.mine_gold;
                let mut tagged_mods = tagged(Stat::CityGold, &mods);
                tagged_mods.push((
                    Item::Trade,
                    Modifier::new(
                        Stat::CityGold,
                        crate::rules::ModOp::Percent,
                        self.site_trade_percent(city, at, race_id, figures),
                        Source::Other,
                    ),
                ));
                stepped(&mut lines, &tagged_mods, &|m| {
                    compute_half(Stat::CityGold, base, m)
                });
                if let Ok(p) = self.ecs.get::<&crate::city::production::Production>(city) {
                    if p.item == Some(crate::city::production::ProductionItem::TradeGoods) {
                        let base = per_worker * workers as i32 + HalfInt::HALF * farmers as i32;
                        let mut production_mods = mods;
                        production_mods.push(Modifier::new(
                            Stat::CityProduction,
                            crate::rules::ModOp::Percent,
                            land.production_percent,
                            Source::Other,
                        ));
                        let made = compute_half(Stat::CityProduction, base, &production_mods);
                        put(&mut lines, Item::TradeGoods, made);
                    }
                }
                upkeep = eco.gold_upkeep;
            }
            Resource::Power => {
                let per = race.map_or(HalfInt::ZERO, |r| r.mana_per_citizen) * figures as i32;
                put(&mut lines, Item::Citizens, per);
                put(&mut lines, Item::Mines, land.mine_mana);
                let base = per + land.mine_mana;
                stepped(&mut lines, &tagged(Stat::CityMana, &mods), &|m| {
                    compute_half(Stat::CityMana, base, m).max(HalfInt::ZERO)
                });
            }
            Resource::Research => {
                let citizens = Self::citizen_research(race, figures);
                put(&mut lines, Item::Citizens, HalfInt::from_int(citizens));
                stepped(&mut lines, &tagged(Stat::CityResearch, &mods), &|m| {
                    HalfInt::from_int(compute(Stat::CityResearch, citizens, m))
                });
            }
            Resource::Mana | Resource::Skill => return None,
        }
        let remote = self.remote_penalty_on(city, resource);
        let before: HalfInt = lines.iter().map(|l| l.amount).sum();
        let lost = match resource {
            Resource::Food => before - food_after_remote(before, figures, remote),
            Resource::Research => HalfInt::from_int(remote_loss(before, remote).floor()),
            _ => remote_loss(before, remote),
        };
        if lost != HalfInt::ZERO {
            put(&mut lines, Item::Remote, HalfInt::ZERO - lost);
        }
        let total = match resource {
            Resource::Food => eco.food,
            Resource::Production => eco.production,
            Resource::Gold => eco.gold,
            Resource::Power => eco.mana,
            Resource::Mana | Resource::Skill => return None,
            Resource::Research => HalfInt::from_int(eco.research),
        };
        let sum: HalfInt = lines.iter().map(|l| l.amount).sum();
        put(&mut lines, Item::Adjustment, total - sum);
        Some(Breakdown {
            resource,
            lines,
            total,
            upkeep,
        })
    }
}
