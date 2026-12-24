//! The forecast of a fight from unit combat ratings (`docs/combat.md` 10).

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Forecast {
    CompletelyOutmatched,
    MuchWeaker,
    SlightlyWeaker,
    Even,
    SlightlyStronger,
    MuchStronger,
    OtherOutmatched,
}

impl Forecast {
    pub fn text_key(self) -> &'static str {
        match self {
            Forecast::CompletelyOutmatched => "attack.forecast_outmatched",
            Forecast::MuchWeaker => "attack.forecast_much_weaker",
            Forecast::SlightlyWeaker => "attack.forecast_slightly_weaker",
            Forecast::Even => "attack.forecast_even",
            Forecast::SlightlyStronger => "attack.forecast_slightly_stronger",
            Forecast::MuchStronger => "attack.forecast_much_stronger",
            Forecast::OtherOutmatched => "attack.forecast_other_outmatched",
        }
    }

    pub fn of_worths(own: f32, enemy: f32, bands_pct: [u32; 3]) -> Option<Self> {
        if own <= 0.0 && enemy <= 0.0 {
            return None;
        }
        let share = |share: u32| share as f32 / 100.0;
        let below = |share: f32| own < enemy * share;
        let above = |share: f32| own * share > enemy;
        let [outmatched, much, slightly] = bands_pct.map(share);
        Some(if below(outmatched) {
            Forecast::CompletelyOutmatched
        } else if below(much) {
            Forecast::MuchWeaker
        } else if below(slightly) {
            Forecast::SlightlyWeaker
        } else if above(outmatched) {
            Forecast::OtherOutmatched
        } else if above(much) {
            Forecast::MuchStronger
        } else if above(slightly) {
            Forecast::SlightlyStronger
        } else {
            Forecast::Even
        })
    }
}
