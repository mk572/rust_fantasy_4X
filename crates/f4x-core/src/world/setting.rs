//! The settings a game is played with (`docs/game-settings.md`).

pub use f4x_def::settings::*;

use crate::player::PlayerId;
use f4x_def::half_int::HalfInt;

impl crate::world::World {
    pub(crate) fn apply_content_settings(&mut self) {
        let rules = self.settings.rules;
        let loaded = self
            .content
            .loaded
            .clone()
            .unwrap_or_else(|| std::sync::Arc::clone(&self.content));
        self.content = std::sync::Arc::new((*loaded).clone());
        let content = std::sync::Arc::make_mut(&mut self.content);
        content.loaded = Some(loaded);
        let targets = content.rules.config.targets.clone();
        content.settings.spell_library.arcane_candidate_cap = rules.arcane_candidate_cap;
        content.settings.spell_library.heroes_off = !self.settings.world.heroes_enabled;
        if rules.adamant_alchemy {
            if let Some(alchemy) = content
                .rules
                .retorts
                .by_num_mut(targets.alchemy_retort.num())
            {
                alchemy.cost = 2;
            }
        }
        if rules.two_pick_myrran {
            if let Some(myrran) = content
                .rules
                .retorts
                .by_num_mut(targets.myrran_retort.num())
            {
                myrran.cost = 2;
            }
            content.settings.myrror_fortress_power = 0;
        }
        for (num, capacity) in [
            (targets.trireme_unit, rules.trireme_capacity),
            (targets.galley_unit, rules.galley_capacity),
        ] {
            if let Some(unit) = content.rules.units.by_num_mut(num.num()) {
                unit.stats.insert(
                    crate::rules::Stat::Transport,
                    HalfInt::from_int(i32::from(capacity)),
                );
            }
        }
    }

    pub fn apply_wizard_settings(&mut self) {
        let ai = self.settings.ai;
        for (_, bonus, kind) in self.ecs.query_mut::<(
            &PlayerId,
            &mut crate::player::Bonus,
            Option<&crate::player::PlayerKind>,
        )>() {
            let computer = kind == Some(&crate::player::PlayerKind::Wizard { human: false });
            *bonus = if computer {
                crate::player::Bonus {
                    growth: i32::from(ai.growth_percent),
                    outpost_growth: i32::from(ai.outpost_growth_percent),
                    production: i32::from(ai.production_percent),
                    gold: i32::from(ai.gold_percent),
                    mana: i32::from(ai.mana_percent),
                    food: i32::from(ai.food_percent),
                    research: i32::from(ai.research_percent),
                    maintenance: i32::from(ai.maintenance_percent),
                    unit_upkeep: i32::from(ai.unit_upkeep_percent),
                    spell_cost: i32::from(ai.spell_cost_percent),
                    hero_xp: i32::from(ai.hero_xp_percent),
                    unit_cost_cut: i32::from(ai.unit_cost_cut_percent),
                }
            } else {
                crate::player::Bonus::default()
            };
        }
    }
}
