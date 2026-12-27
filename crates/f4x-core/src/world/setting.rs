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
        let mut content = loaded.copy_to_change();
        content.loaded = Some(loaded);
        let options = content.settings.option_rules(&self.settings);
        let rank = content.settings.rank(self.settings.basic.difficulty);
        super::option_effect::change_content(&mut content, &options, rank);
        let targets = content.rules.config.targets.clone();
        content.settings.spell_library.arcane_candidate_cap = rules.arcane_candidate_cap;
        content.settings.spell_library.heroes_off = !self.settings.world.heroes_enabled;
        content.settings.spell_library.banned = options.spells_banned;
        content.settings.spell_library.optional_open = options.optional_spells;
        for retort in [targets.alchemy_retort, targets.myrran_retort] {
            let def = content.rules.retorts.by_num_mut(retort.num());
            if let Some((def, price)) = def.zip(targets.set_price(&rules, retort)) {
                def.cost = price;
            }
        }
        if rules.two_pick_myrran {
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
        self.content = std::sync::Arc::new(content);
    }

    /// The rules of the score options this game is played with.
    pub fn option_rules(&self) -> score_option::OptionRules {
        self.content.settings.option_rules(&self.settings)
    }

    pub fn apply_wizard_settings(&mut self) {
        let (ai, human) = (self.settings.ai, self.settings.human);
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
                    city_food: i32::from(ai.city_food),
                    skill_more: i32::from(ai.skill_more_percent),
                    myrran_growth: i32::from(ai.myrran_growth),
                    arcanian_growth: i32::from(ai.arcanian_growth),
                    ..crate::player::Bonus::default()
                }
            } else if kind == Some(&crate::player::PlayerKind::Wizard { human: true }) {
                crate::player::Bonus {
                    city_production: i32::from(human.city_production),
                    fortress_power: i32::from(human.fortress_power),
                    unrest: i32::from(human.unrest_percent),
                    cuts: crate::player::Cuts {
                        production: i32::from(human.production_cut_percent),
                        gold: i32::from(human.gold_cut_percent),
                        food: i32::from(human.food_cut_percent),
                        research: i32::from(human.research_cut_percent),
                    },
                    ..crate::player::Bonus::default()
                }
            } else {
                crate::player::Bonus::default()
            };
        }
    }
}
