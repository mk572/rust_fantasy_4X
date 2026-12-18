//! What a wizard earns and owes each turn, worked out over a small read-only view of the world
//! ([`IncomeView`]): the power base (cities, fortress, volcanoes, blighted squares, nodes), the research the cities
//! make, the split of the power, the research income and the mana upkeep. `World`
//! gives the view through [`WorldIncome`]; tests give a fake one, so none of this needs a world.
//!
//! Tests: `tests/it/c9_magic.rs`, `tests/it/c9_wizard.rs` (the retorts' shares), `tests/it/c9_spell.rs` (upkeep).

use crate::map::Plane;
use crate::player::PlayerId;
use crate::spell::global_enchantment::GlobalEffect;
use crate::wizard::entity::Wizard;
use crate::wizard::magic::PowerShares;
use crate::world::World;
use f4x_def::content::Content;
use f4x_def::half_int::HalfInt;

/// What the income rules ask of the world, for one wizard at a time.
pub(crate) trait IncomeView {
    fn wizard(&self, player: PlayerId) -> Option<Wizard<'_>>;
    fn content(&self) -> &Content;
    /// Whether the wizard is casting the Spell of Return (then there is no income of any kind).
    fn casting_return(&self, player: PlayerId) -> bool;
    /// The mana and the research points the wizard's cities make (and its Sage heroes).
    fn city_yield(&self, player: PlayerId) -> (HalfInt, i32);
    /// The plane of the wizard's fortress city, if it has one.
    fn fortress_plane(&self, player: PlayerId) -> Option<Plane>;
    /// Power from the volcanoes the wizard owns.
    fn volcanoes(&self, player: PlayerId) -> i32;
    /// Power from the nodes the wizard owns.
    fn node_income(&self, player: PlayerId) -> i32;
    /// Power from the corrupted squares round the cities of a wizard who keeps Great Wasting.
    fn blight_power(&self, _player: PlayerId) -> i32 {
        0
    }
    /// Power the wizard's units make (Ritual Master, Primal Force).
    fn unit_power(&self, _player: PlayerId) -> i32 {
        0
    }
    /// Casting skill points the wizard's heroes add (AEther Master).
    fn hero_skill_points(&self, _player: PlayerId) -> i32 {
        0
    }
    /// Casting skill points from the wizard's spells (AEther Binding: the number of the round;
    /// Uranus' Blessing: its cities' towers).
    fn round_skill_points(&self, _player: PlayerId) -> i32 {
        0
    }
    /// Whether a Mana Short has dried up every source of power.
    fn mana_is_short(&self) -> bool {
        false
    }
    /// Mana the lasting spells and summoned creatures cost per turn, before a Channeler's half.
    fn upkeep_total(&self, player: PlayerId) -> i32;
    /// The wizards this one has a research pact with.
    fn research_partners(&self, _player: PlayerId) -> Vec<PlayerId> {
        Vec::new()
    }
    /// A computer wizard's difficulty bonus on the power of its nodes, in percent.
    /// A split of the power counted for `player` in place of its own (a preview, task 906).
    fn supposed_split(&self, _player: PlayerId) -> Option<crate::wizard::sheet::PowerSplit> {
        None
    }
    fn node_percent(&self, _player: PlayerId) -> i32 {
        100
    }
}

/// A wizard's income and upkeep, as the screens and the AI read them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Income {
    /// Power before the split.
    pub power_base: HalfInt,
    /// Research points the cities produce.
    pub city_research: i32,
    /// The power base split by the wizard's percentages.
    pub split: PowerShares,
    /// Research points paid at the next turn change, with bonuses and what research pacts add.
    pub research: i32,
    /// Mana per turn to keep lasting spells and summoned creatures going.
    pub mana_upkeep: HalfInt,
}

/// The power a fortress gives a wizard with `books` spellbooks: `fortress_half_per_book` a book up to
/// `fortress_books_full` books and `fortress_half_per_extra_book` for each one beyond, and
/// `myrror_fortress_power` more when it stands on Myrror.
pub fn fortress_power(content: &f4x_def::content::Content, books: i32, on_myrror: bool) -> HalfInt {
    let w = &content.rules.config.wizard;
    let full = books.min(w.fortress_books_full);
    let extra = books - full;
    let myrror = if on_myrror {
        content.settings.myrror_fortress_power
    } else {
        0
    };
    HalfInt::from_raw(full * w.fortress_half_per_book + extra * w.fortress_half_per_extra_book)
        + HalfInt::from_int(myrror)
}

/// Mana from the wizard's cities, plus the fortress (its power per book, `fortress_half_per_book` and beyond
/// `fortress_books_full` books `fortress_half_per_extra_book`, and `myrror_fortress_power` more on Myrror),
/// the volcanoes and the nodes.
fn base_from(view: &impl IncomeView, player: PlayerId, city_mana: HalfInt) -> HalfInt {
    let fortress = match view.fortress_plane(player) {
        Some(plane) => {
            let books = view.wizard(player).map_or(0, |m| m.total_books());
            fortress_power(view.content(), books, plane == Plane::Myrror)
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

/// What the wizard pays in mana each turn, without the rest of the income.
fn mana_upkeep(view: &impl IncomeView, player: PlayerId) -> HalfInt {
    let percent = view
        .wizard(player)
        .map_or(100, |m| m.upkeep_percent(&view.content().rules));
    HalfInt::from_raw(view.upkeep_total(player).saturating_mul(2) * percent / 100)
}

/// What the wizard's power comes to, split, and what it researches by itself.
fn earnings(view: &impl IncomeView, player: PlayerId) -> Income {
    let (city_mana, mut city_research) = view.city_yield(player);
    // Sage Master's research of its own, on top of what the cities make.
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
            shares.skill += view.hero_skill_points(player) + view.round_skill_points(player);
            shares
        }
        // A player without a wizard (a neutral race, task 522) has no research and no skill:
        // all its power is mana.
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

/// What the research pact with `partner` adds to the research of `player`, who researches `own`
/// by itself: a percent of what the two research together, more for each book of a realm both hold.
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

/// Everything the wizard earns (zero power while the Spell of Return is cast or mana is short) and owes, with the cities asked once.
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

/// [`IncomeView`] over a whole game, with a split of the power supposed for one player, or none.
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
        // Sage heroes add to the research share, as the cities' points do (`CITYCALC.c`).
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
    }

    fn mana_is_short(&self) -> bool {
        self.0.events.mana_is_short()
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
            true => i32::try_from(self.0.tally().round).unwrap_or(i32::MAX),
            false => 0,
        };
        grown.saturating_add(self.0.blessed_yield(player).skill)
    }

    fn upkeep_total(&self, player: PlayerId) -> i32 {
        self.0.upkeep_items(player).iter().map(|i| i.mana).sum()
    }
}

impl World {
    /// What a wizard owes in mana each turn: `income(player).mana_upkeep`, without working out
    /// the income (the battle AI asks at every command).
    pub fn mana_upkeep(&self, player: PlayerId) -> HalfInt {
        mana_upkeep(&WorldIncome(self, None), player)
    }

    /// What a supposed change (`economy::Supposed`, task 888) adds to `player`'s power each turn
    /// outside the cities' own mana (which the city previews give): a volcano raised or put out,
    /// a node warped, a corrupted square under Great Wasting, the fortress moved to or from
    /// Myrror.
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

    /// What a wizard earns and owes (see [`Income`]).
    pub fn income(&self, player: PlayerId) -> Income {
        income(&WorldIncome(self, None), player)
    }

    /// [`World::income`] as it would be with the power split as given (percent to mana,
    /// research and skill); `None` for a split the game refuses (not 100 in all). Nothing in the
    /// game changes.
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
