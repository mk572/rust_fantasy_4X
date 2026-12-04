//! What a city is worth, in spearmen (task 873): what it makes over the horizon
//! (`upkeep_turns`), every resource alike, by the output measure of the spells
//! (`docs/overland-spell-ai.md`, "The measure", task 884): `resources_per_rating` resources a
//! spearman, at `output_time_value`. An own city is read from its economy.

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

/// Spearmen for each resource made a turn over the horizon (the output measure): the turns, one
/// `resources_per_rating`th of a spearman each, at `output_time_value`.
pub(crate) fn per_output(rules: &Rules) -> f32 {
    let levers = &rules.levers().spell_value;
    rules.config.upkeep_turns as f32 * levers.output_time_value
        / levers.resources_per_rating.max(f32::MIN_POSITIVE)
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
