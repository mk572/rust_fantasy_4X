//! What a city is worth, in spearmen (task 873): what it makes over the horizon
//! (`upkeep_turns`), every resource alike and `gold_per_rating` of them a spearman, at
//! `output_weight` (a unit that fights today is worth more than one ready in ten turns). An own
//! city is read from its economy; a city of another from what a human sees of it (`design.md`
//! section 8): its citizens (`city_report`), each making what a citizen makes in the observer's
//! own cities.

use crate::lever::Levered;
use f4x_core::city::economy::CityEconomy;
use f4x_core::player::view::PlayerView;

/// What a city makes in a turn, every resource alike (food, production, gold less its upkeep,
/// research, power), as the costs count them.
pub(crate) fn made(e: &CityEconomy) -> f32 {
    e.food.as_f32()
        + e.production.as_f32()
        + (e.gold - e.gold_upkeep).as_f32()
        + e.research as f32
        + e.mana.as_f32()
}

/// Spearmen for each resource made over the horizon: the turns, one `gold_per_rating`th of a
/// spearman each, at `output_weight`.
fn per_output(view: &PlayerView) -> f32 {
    let rules = &view.content().rules;
    rules.config.upkeep_turns as f32 * view.levers().shared.output_weight
        / rules.config.trade.gold_per_rating.max(1) as f32
}

/// What a city is worth over the horizon, in spearmen: what it makes each turn, and the people it
/// grows, each of whom makes `per_figure` a turn from the time it is a citizen.
pub(crate) fn city_worth(view: &PlayerView, e: &CityEconomy, per_figure: f32) -> f32 {
    let turns = view.content().rules.config.upkeep_turns as f32;
    // The citizens grown by turn t make per_figure * growth * t / TENS each: summed over the
    // turns, and divided by the turns, which `per_output` counts again.
    let tens = f4x_core::city::economy::TENS_PER_FIGURE as f32;
    let grown = per_figure * e.growth_tens as f32 * (turns + 1.0) / (2.0 * tens);
    (made(e) + grown) * per_output(view)
}

/// What a citizen of the observer's makes in a turn, over all its cities; nothing for a wizard
/// with no citizen.
pub(crate) fn made_per_citizen(view: &PlayerView) -> f32 {
    let (mut made_all, mut citizens) = (0.0, 0u32);
    for (city, _) in view.my_cities() {
        if let Some(e) = view.city_economy(city) {
            made_all += made(&e);
            citizens += e.figures;
        }
    }
    if citizens == 0 {
        0.0
    } else {
        made_all / citizens as f32
    }
}

/// What a city of `citizens` is worth as the observer sees it, in spearmen, at `per_citizen` (from
/// [`made_per_citizen`]): the same measure for every wizard's city, the observer's own included,
/// as its growth and buildings are not seen.
pub(crate) fn seen_worth(view: &PlayerView, citizens: u32, per_citizen: f32) -> f32 {
    citizens as f32 * per_citizen * per_output(view)
}
