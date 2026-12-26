//! A city's worth in spearmen (`docs/ai-design.md` 14).

use crate::lever::Levered;
use f4x_core::city::economy::CityEconomy;
use f4x_core::player::view::PlayerView;
use f4x_def::content::Content;

pub(crate) fn made(e: &CityEconomy) -> f32 {
    e.food.as_f32()
        + e.production.as_f32()
        + (e.gold - e.gold_upkeep).as_f32()
        + e.research as f32
        + e.mana.as_f32()
}

pub(crate) fn per_output(content: &Content) -> f32 {
    let levers = &content.levers().spell_value;
    content.rules.config.upkeep_turns as f32 * levers.output_time_value
        / levers.resources_per_rating.max(f32::MIN_POSITIVE)
}

pub(crate) fn city_worth(view: &PlayerView, e: &CityEconomy, per_figure: f32) -> f32 {
    let turns = view.content().rules.config.upkeep_turns as f32;
    let tens = f4x_core::city::economy::TENS_PER_FIGURE as f32;
    let grown = per_figure * e.growth_tens as f32 * (turns + 1.0) / (2.0 * tens);
    (made(e) + grown) * per_output(view.content())
}
