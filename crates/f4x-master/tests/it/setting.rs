//! Class 6: a rule setting holds over the turns.

use crate::support::games;

#[test]
fn a_city_stops_growing_at_its_setting() {
    for setting in f4x_def::settings::GameSettings::range_of::<u8>("rules.max_city_size") {
        let (_, mut w) = games().remove(0);
        w.scenario_change_settings(|s| s.rules.max_city_size = setting);
        let cities: Vec<_> = w.economy().cities().into_iter().map(|c| c.0).collect();
        for &c in &cities {
            w.scenario_set_citizens(c, u32::from(setting) - 1);
        }
        for _ in 0..15 {
            crate::support::busy_round(&mut w, 0);
            for &c in &cities {
                let size = w.economy().city_economy(c).map(|e| e.figures);
                assert!(
                    size.is_none_or(|n| n <= u32::from(setting)),
                    "setting {setting}: a city of {size:?}"
                );
            }
        }
        let bad = f4x_core::check::world_problems(&w);
        assert!(bad.is_empty(), "setting {setting}: {bad:#?}");
    }
}
