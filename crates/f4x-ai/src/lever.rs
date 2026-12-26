//! The strategic AI's levers, with `AIS_<NAME>` overrides.

use std::sync::{Mutex, OnceLock, PoisonError};

use crate::setting::strategy::StrategyAiRules;
use f4x_core::player::view::PlayerView;
use f4x_def::content::Content;

use crate::overrides::{self, Override, STRATEGIC};

pub(crate) trait Levered {
    fn levers(&self) -> &StrategyAiRules;
}

impl Levered for Content {
    fn levers(&self) -> &StrategyAiRules {
        static FROM_ENVIRONMENT: OnceLock<Vec<Override>> = OnceLock::new();
        let own = &crate::setting::of(self).strategy;
        let found = FROM_ENVIRONMENT
            .get_or_init(|| overrides::from_environment(&STRATEGIC, own, StrategyAiRules::set));
        if found.is_empty() {
            own
        } else {
            overridden(own, found)
        }
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
impl Levered for f4x_core::world::World {
    fn levers(&self) -> &StrategyAiRules {
        self.content().levers()
    }
}

impl Levered for f4x_master::Seat<'_> {
    fn levers(&self) -> &StrategyAiRules {
        self.content().levers()
    }
}

impl Levered for PlayerView<'_> {
    fn levers(&self) -> &StrategyAiRules {
        self.content().levers()
    }
}

fn overridden(content: &StrategyAiRules, found: &[Override]) -> &'static StrategyAiRules {
    type Made = Vec<(StrategyAiRules, &'static StrategyAiRules)>;
    static MADE: Mutex<Made> = Mutex::new(Vec::new());
    let mut made = MADE.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(&(_, levers)) = made.iter().find(|(of, _)| of == content) {
        return levers;
    }
    let levers = overrides::overridden(content.clone(), StrategyAiRules::set, found);
    let levers: &'static StrategyAiRules = Box::leak(Box::new(levers));
    made.push((content.clone(), levers));
    levers
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;
    use crate::testworld::shipped;

    fn vars(of: &[(&str, &str)]) -> impl Iterator<Item = (String, String)> {
        of.iter()
            .map(|&(k, v)| (k.to_string(), v.to_string()))
            .collect::<Vec<_>>()
            .into_iter()
    }

    #[test]
    fn a_variable_overrides_the_strategic_lever_it_names() {
        let content = f4x_ai::setting::of(shipped()).strategy.clone();
        let more = content.attack.attack_force + 1.0;
        let sorted = overrides::sort_out(
            &STRATEGIC,
            &content,
            StrategyAiRules::set,
            vars(&[("AIS_ATTACK_FORCE", &more.to_string())]),
        );
        assert!(sorted.warnings(&STRATEGIC).is_empty(), "{sorted:?}");
        let played = overrides::overridden(content.clone(), StrategyAiRules::set, &sorted.taken);
        assert_eq!(played.attack.attack_force, more);
        let mut rest = played;
        rest.attack.attack_force = content.attack.attack_force;
        assert_eq!(rest, content, "the other levers are the content's");
    }

    #[test]
    fn a_bad_value_and_an_unknown_name_are_each_reported_and_the_battle_ones_passed_over() {
        let content = f4x_ai::setting::of(shipped()).strategy.clone();
        let sorted = overrides::sort_out(
            &STRATEGIC,
            &content,
            StrategyAiRules::set,
            vars(&[
                ("AIS_ATTACK_FORCE", "never"),
                ("AIS_NO_SUCH_LEVER", "1"),
                ("AIK_ATTACK", "1"),
                ("ATTACK_FORCE", "1"),
            ]),
        );
        assert!(sorted.taken.is_empty(), "{sorted:?}");
        assert_eq!(
            sorted.refused,
            [("ATTACK_FORCE".to_string(), "never".to_string())]
        );
        assert_eq!(sorted.unknown, ["NO_SUCH_LEVER"]);
        let warnings = sorted.warnings(&STRATEGIC);
        assert_eq!(warnings.len(), 2, "{warnings:?}");
        assert!(warnings[0].starts_with("AIS_ATTACK_FORCE=never "));
        assert!(warnings[1].starts_with("AIS_NO_SUCH_LEVER "));
        assert!(warnings[1].contains("AIK_<NAME>"));
    }
}
