//! What a city is worth, in spearmen (task 873): what it makes over the horizon
//! (`upkeep_turns`), every resource alike and `gold_per_rating` of them a spearman, at
//! `output_weight` (a unit that fights today is worth more than one ready in ten turns). An own
//! city is read from its economy; the cities of a player as the diplomacy weighs them from what
//! they all make, the all-seeing aggregate the core tallies once a round
//! (`f4x_core::world::tally`).

use crate::lever::Levered;
use f4x_core::city::economy::CityEconomy;
use f4x_core::player::view::PlayerView;
use f4x_core::rules::Rules;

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
fn per_output(rules: &Rules) -> f32 {
    rules.config.upkeep_turns as f32 * rules.levers().shared.output_weight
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
    (made(e) + grown) * per_output(&view.content().rules)
}

/// What `made` a turn (every resource alike) is worth over the horizon, in spearmen: a
/// player's cities as the diplomacy weighs them (`Strength::made`, the round's tally).
pub(crate) fn output_worth(rules: &Rules, made: f32) -> f32 {
    made * per_output(rules)
}
