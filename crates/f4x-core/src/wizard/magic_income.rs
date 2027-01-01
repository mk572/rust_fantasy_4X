//! A wizard's power income and costs.

use crate::map::Plane;
use crate::player::PlayerId;
use crate::spell::global_enchantment::GlobalEffect;
use crate::wizard::entity::Wizard;
use crate::wizard::magic::PowerShares;
use crate::world::World;
use f4x_def::content::Content;
use f4x_def::half_int::HalfInt;

pub(crate) trait IncomeView {
    fn wizard(&self, player: PlayerId) -> Option<Wizard<'_>>;
    fn content(&self) -> &Content;
    fn casting_return(&self, player: PlayerId) -> bool;
    fn city_yield(&self, player: PlayerId) -> (HalfInt, i32);
    fn fortress_plane(&self, player: PlayerId) -> Option<Plane>;
    fn volcanoes(&self, player: PlayerId) -> i32;
    fn node_income(&self, player: PlayerId) -> i32;
    fn blight_power(&self, _player: PlayerId) -> i32 {
        0
    }
    fn unit_power(&self, _player: PlayerId) -> i32 {
        0
    }
    fn hero_skill_points(&self, _player: PlayerId) -> i32 {
        0
    }
    fn round_skill_points(&self, _player: PlayerId) -> i32 {
        0
    }
    fn mana_is_short(&self) -> bool {
        false
    }
    /// How many times over power becomes mana, research and skill.
    fn power_times(&self) -> (i32, i32, i32) {
        (1, 1, 1)
    }
    fn upkeep_total(&self, player: PlayerId) -> i32;
    fn research_partners(&self, _player: PlayerId) -> Vec<PlayerId> {
        Vec::new()
    }
    fn supposed_split(&self, _player: PlayerId) -> Option<crate::wizard::sheet::PowerSplit> {
        None
    }
    fn node_percent(&self, _player: PlayerId) -> i32 {
        100
    }
    /// What administrative skill adds to the power of the fortress.
    fn admin_power_percent(&self, _player: PlayerId) -> i32 {
        0
    }
    /// Power the difficulty gives to a fortress.
    fn fortress_gift(&self, _player: PlayerId) -> i32 {
        0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Income {
    pub power_base: HalfInt,
    pub city_research: i32,
    pub split: PowerShares,
    pub research: i32,
    pub mana_upkeep: HalfInt,
}

pub fn fortress_power(content: &f4x_def::content::Content, books: i32, on_myrror: bool) -> HalfInt {
    let w = &content.rules.config.wizard;
    let full = books.min(w.fortress_books_full);
    let extra = books - full;
    let myrror = if on_myrror {
        content.settings.myrror_fortress_power
    } else {
        0
    };
    let many = w
        .fortress_square
        .map_or(0, |(from, per)| (books - from).max(0).pow(2) / per.max(1));
    let own =
        HalfInt::from_raw(full * w.fortress_half_per_book + extra * w.fortress_half_per_extra_book)
            + HalfInt::from_int(w.fortress_flat + many);
    let own = match w.fortress_percent {
        Some(percent) => HalfInt::from_int(own.floor() * i32::from(percent) / 100),
        None => own,
    };
    own + HalfInt::from_int(myrror)
}

fn base_from(view: &impl IncomeView, player: PlayerId, city_mana: HalfInt) -> HalfInt {
    let fortress = match view.fortress_plane(player) {
        Some(plane) => {
            let least = view.content().rules.config.wizard.fortress_realm_least;
            let books = view.wizard(player).map_or(0, |m| {
                let counts = crate::rules::BOOK_REALMS.iter().map(|&r| m.books_in(r));
                counts.filter(|&n| n >= least).sum()
            });
            let own = fortress_power(view.content(), books, plane == Plane::Myrror);
            own + HalfInt::from_int(own.percent(view.admin_power_percent(player)).floor())
                + HalfInt::from_int(view.fortress_gift(player))
        }
        None => HalfInt::ZERO,
    };
    let nodes = crate::player::Bonus::of(view.node_percent(player), view.node_income(player));
    (city_mana
        + fortress
        + HalfInt::from_int(
            view.volcanoes(player)
                * view
                    .content()
                    .rules
                    .config
                    .spell_effects
                    .changes
                    .volcano_power
                    .max(1)
                + view.blight_power(player)
                + view.unit_power(player)
                + nodes,
        ))
    .max(HalfInt::ZERO)
}

fn mana_upkeep(view: &impl IncomeView, player: PlayerId) -> HalfInt {
    let percent = view
        .wizard(player)
        .map_or(100, |m| m.upkeep_percent(&view.content().rules));
    HalfInt::from_raw(view.upkeep_total(player).saturating_mul(2) * percent / 100)
}

fn earnings(view: &impl IncomeView, player: PlayerId) -> Income {
    let (city_mana, mut city_research) = view.city_yield(player);
    if let Some(m) = view.wizard(player) {
        let rules = &view.content().rules;
        city_research += m
            .retorts()
            .iter()
            .filter_map(|&r| rules.retorts.try_get(r))
            .map(|d| d.research_per_turn)
            .sum::<i32>();
    }
    let casting_return = view.casting_return(player);
    let power_base = if casting_return || view.mana_is_short() {
        HalfInt::ZERO
    } else {
        base_from(view, player, city_mana)
    };
    let split = match view.wizard(player) {
        Some(m) if !casting_return => {
            let split = view
                .supposed_split(player)
                .unwrap_or_else(|| m.power_split());
            let mut shares =
                m.split_power_by(&view.content().rules, power_base, city_research, split);
            let (mana, research, skill) = view.power_times();
            shares.mana = HalfInt::from_raw(shares.mana.raw() * mana);
            // What the cities find out themselves is in the share already.
            shares.research += (shares.research - city_research) * (research - 1);
            shares.skill *= skill;
            shares.skill += view.hero_skill_points(player) + view.round_skill_points(player);
            shares
        }
        None if !casting_return => PowerShares {
            mana: power_base,
            ..PowerShares::default()
        },
        _ => PowerShares::default(),
    };
    let research = view.wizard(player).map_or(split.research.max(0), |m| {
        m.research_income(view.content(), &split)
    });
    Income {
        power_base,
        city_research,
        split,
        research,
        mana_upkeep: HalfInt::ZERO,
    }
}

fn pact_research(view: &impl IncomeView, player: PlayerId, partner: PlayerId, own: i32) -> i32 {
    let (Some(a), Some(b)) = (view.wizard(player), view.wizard(partner)) else {
        return 0;
    };
    let shared: i32 = crate::rules::BOOK_REALMS
        .iter()
        .map(|&realm| a.books_in(realm).min(b.books_in(realm)))
        .sum();
    let rules = &view.content().rules.config.diplomacy;
    let percent = rules.research_pact_percent + rules.research_pact_book_percent * shared;
    (own + earnings(view, partner).research).max(0) * percent / 100
}

pub(crate) fn income(view: &impl IncomeView, player: PlayerId) -> Income {
    let mut income = earnings(view, player);
    if !view.casting_return(player) {
        let own = income.research;
        income.research += view
            .research_partners(player)
            .into_iter()
            .map(|partner| pact_research(view, player, partner, own))
            .sum::<i32>();
    }
    income.mana_upkeep = mana_upkeep(view, player);
    income
}

pub(crate) struct WorldIncome<'a>(
    pub &'a World,
    pub Option<(PlayerId, crate::wizard::sheet::PowerSplit)>,
);

impl IncomeView for WorldIncome<'_> {
    fn supposed_split(&self, player: PlayerId) -> Option<crate::wizard::sheet::PowerSplit> {
        self.1.filter(|(p, _)| *p == player).map(|(_, split)| split)
    }

    fn node_percent(&self, player: PlayerId) -> i32 {
        crate::player::component::<crate::player::Bonus>(&self.0.ecs, player)
            .map_or(100, |b| b.mana)
    }

    fn admin_power_percent(&self, player: PlayerId) -> i32 {
        self.0.economy().admin_power_percent(player)
    }

    fn fortress_gift(&self, player: PlayerId) -> i32 {
        crate::player::component::<crate::player::Bonus>(&self.0.ecs, player)
            .map_or(0, |b| b.fortress_power)
            + self
                .0
                .economy()
                .gifts_of(player)
                .map(|g| g.power)
                .sum::<i32>()
    }

    fn research_partners(&self, player: PlayerId) -> Vec<PlayerId> {
        if !self.0.settings.rules.expanded_diplomacy {
            return Vec::new();
        }
        self.0.diplomacy.research_partners(player).collect()
    }

    fn wizard(&self, player: PlayerId) -> Option<Wizard<'_>> {
        self.0.wizard(player)
    }

    fn content(&self) -> &Content {
        &self.0.content
    }

    fn casting_return(&self, player: PlayerId) -> bool {
        self.0.casting_return(player)
    }

    fn city_yield(&self, player: PlayerId) -> (HalfInt, i32) {
        let (mana, research) = self
            .0
            .economy()
            .cities()
            .into_iter()
            .filter(|(_, c, _)| c.owner == player)
            .filter_map(|(e, ..)| self.0.kept_city_economy(e))
            .fold((HalfInt::ZERO, 0), |(mana, research), eco| {
                (mana + eco.mana, research + eco.research)
            });
        let blessed = self.0.blessed_yield(player);
        (
            mana + HalfInt::from_int(blessed.power),
            research + self.0.units().sage_research(player) + blessed.research,
        )
    }

    fn fortress_plane(&self, player: PlayerId) -> Option<Plane> {
        let city = self.0.economy().fortress_city(player)?;
        self.0
            .ecs
            .get::<&crate::map::Position>(city)
            .ok()
            .map(|p| p.plane)
    }

    fn volcanoes(&self, player: PlayerId) -> i32 {
        self.0.volcano_count(player)
    }

    fn node_income(&self, player: PlayerId) -> i32 {
        self.0.node_income(player)
    }

    fn blight_power(&self, player: PlayerId) -> i32 {
        self.0.economy().blight_power(player)
            + self.0.economy().forest_power(player)
            + self.0.rune_power(player)
            + self.0.link_power(player)
    }

    fn mana_is_short(&self) -> bool {
        self.0.events.mana_is_short()
    }

    fn power_times(&self) -> (i32, i32, i32) {
        let rules = &self.0.content.rules.config.events;
        let mut times = (1, 1, 1);
        for running in self.0.events.running(rules) {
            times.0 *= running.mana_times.unwrap_or(1);
            times.1 *= running.research_times.unwrap_or(1);
            times.2 *= running.skill_times.unwrap_or(1);
        }
        times
    }

    fn unit_power(&self, player: PlayerId) -> i32 {
        self.0.units().units_power_income(player)
    }

    fn hero_skill_points(&self, player: PlayerId) -> i32 {
        self.0.units().hero_skill_points(player)
    }

    fn round_skill_points(&self, player: PlayerId) -> i32 {
        let bound = self
            .0
            .has_global_effect(player, GlobalEffect::AetherBinding);
        let grown = match bound {
            true => i32::try_from(self.0.turn_progress(self.0.tally().round)).unwrap_or(i32::MAX),
            false => 0,
        };
        grown.saturating_add(self.0.blessed_yield(player).skill)
    }

    fn upkeep_total(&self, player: PlayerId) -> i32 {
        self.0.upkeep_items(player).iter().map(|i| i.mana).sum()
    }
}

impl World {
    pub fn mana_upkeep(&self, player: PlayerId) -> HalfInt {
        mana_upkeep(&WorldIncome(self, None), player)
    }

    pub fn power_change(&self, player: PlayerId, supposed: crate::city::economy::Supposed) -> i32 {
        use crate::city::economy::Supposed;
        let view = WorldIncome(self, None);
        match supposed {
            Supposed::Square(change) => {
                let mut power = 0;
                if let Some(owner) = change.volcano {
                    let was = self.economy().volcano_at(change.at);
                    power += i32::from(owner == Some(player)) - i32::from(was == Some(player));
                }
                if change.warped {
                    if let Some(node) = self
                        .economy()
                        .node_at(change.at)
                        .filter(|n| n.owner == Some(player) && !n.warped)
                    {
                        let now = self.node_income(player);
                        let warped = crate::feature::entity::NodeInfo {
                            warped: true,
                            ..node.clone()
                        };
                        let then = now - self.node_power(&node) + self.node_power(&warped);
                        let percent = view.node_percent(player);
                        power += crate::player::Bonus::of(percent, then)
                            - crate::player::Bonus::of(percent, now);
                    }
                }
                let economy = self.economy();
                power += economy.with_supposed(supposed).blight_power(player)
                    - economy.blight_power(player);
                power
            }
            Supposed::Fortress {
                player: p, plane, ..
            } if p == player => {
                let myrror = self.content.settings.myrror_fortress_power;
                let on = |pl: Option<Plane>| if pl == Some(Plane::Myrror) { myrror } else { 0 };
                on(Some(plane)) - on(view.fortress_plane(player))
            }
            _ => 0,
        }
    }

    pub fn income(&self, player: PlayerId) -> Income {
        income(&WorldIncome(self, None), player)
    }

    pub fn income_at_split(
        &self,
        player: PlayerId,
        mana: u8,
        research: u8,
        skill: u8,
    ) -> Option<Income> {
        if u32::from(mana) + u32::from(research) + u32::from(skill) != 100 {
            return None;
        }
        let split = crate::wizard::sheet::PowerSplit {
            mana,
            research,
            skill,
        };
        Some(income(&WorldIncome(self, Some((player, split))), player))
    }
}
