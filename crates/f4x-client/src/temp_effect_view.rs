//! What the unit sheet and the city screen say about temporary effects (`temp_effect.rs` in the
//! core holds them): each line names the change and how long it lasts.

use crate::text::Args;
use f4x_core::spell::temp_effect::{TempEffect, TempKind};
use f4x_def::rules::{ModOp, Stat};

use crate::view::App;

pub(crate) fn stat_key(stat: Stat) -> &'static str {
    match stat {
        Stat::Melee => "temp.stat_melee",
        Stat::Ranged => "temp.stat_ranged",
        Stat::Defense => "temp.stat_defense",
        Stat::Resistance => "temp.stat_resistance",
        Stat::MaxHp => "temp.stat_max_hp",
        Stat::Figures => "temp.stat_figures",
        Stat::Moves => "temp.stat_moves",
        Stat::Sight => "temp.stat_sight",
        Stat::ToHit => "temp.stat_to_hit",
        Stat::ToBlock => "temp.stat_to_block",
        Stat::MeleeToHit => "temp.stat_melee_to_hit",
        Stat::RangedToHit => "temp.stat_ranged_to_hit",
        Stat::Ammo => "temp.stat_ammo",
        Stat::SpecialLevel => "temp.stat_special_level",
        Stat::Poison => "temp.stat_poison",
        Stat::CasterMana => "temp.stat_caster_mana",
        Stat::Charges => "temp.stat_charges",
        Stat::Thrown => "temp.stat_thrown",
        Stat::ThrownSecond => "temp.stat_thrown_second",
        Stat::Gaze => "temp.stat_gaze",
        Stat::ShotToHit => "temp.stat_shot_to_hit",
        Stat::Construction => "temp.stat_construction",
        Stat::Transport => "temp.stat_transport",
        Stat::ManaIncome => "temp.stat_mana_income",
        Stat::ResearchIncome => "temp.stat_research_income",
        Stat::CastingSkill => "temp.stat_casting_skill",
        Stat::SpellCostPercent => "temp.stat_spell_cost_percent",
        Stat::SpellUpkeepPercent => "temp.stat_spell_upkeep_percent",
        Stat::UnitManaUpkeepPercent => "temp.stat_unit_mana_upkeep_percent",
        Stat::StartingSkill => "temp.stat_starting_skill",
        Stat::SkillGainPercent => "temp.stat_skill_gain_percent",
        Stat::DispelMultiplier => "temp.stat_dispel_multiplier",
        Stat::DispelPower => "temp.stat_dispel_power",
        Stat::NodeImmunity => "temp.stat_node_immunity",
        Stat::CastingDistance => "temp.stat_casting_distance",
        Stat::UnitLevels => "temp.stat_unit_levels",
        Stat::AlchemyPercent => "temp.stat_alchemy_percent",
        Stat::StartingWeapons => "temp.stat_starting_weapons",
        Stat::StartingFame => "temp.stat_starting_fame",
        Stat::DiplomacyGainPercent => "temp.stat_diplomacy_gain_percent",
        Stat::DiplomacyLossPercent => "temp.stat_diplomacy_loss_percent",
        Stat::HireCostPercent => "temp.stat_hire_cost_percent",
        Stat::OfferChancePercent => "temp.stat_offer_chance_percent",
        Stat::OfferLevels => "temp.stat_offer_levels",
        Stat::NodePowerDoublings => "temp.stat_node_power_doublings",
        Stat::ReligiousPercent => "temp.stat_religious_percent",
        Stat::RemotePenaltyPercent => "temp.stat_remote_penalty_percent",
        Stat::DispelResistPercent => "temp.stat_dispel_resist_percent",
        Stat::SealsEnchantments => "temp.stat_seals_enchantments",
        Stat::ReligiousPacifyPercent => "temp.stat_religious_pacify_percent",
        Stat::CityFood => "temp.stat_city_food",
        Stat::CityFoodFlat => "temp.stat_city_food_flat",
        Stat::FarmerFood => "temp.stat_farmer_food",
        Stat::CityUnrestPercent => "temp.stat_city_unrest_percent",
        Stat::StartingXp => "temp.stat_starting_xp",
        Stat::CityProduction => "temp.stat_city_production",
        Stat::CityGold => "temp.stat_city_gold",
        Stat::CityMana => "temp.stat_city_mana",
        Stat::CityResearch => "temp.stat_city_research",
        Stat::CityGrowthPercent => "temp.stat_city_growth_percent",
        Stat::CityGrowth => "temp.stat_city_growth",
        Stat::CityUnrest => "temp.stat_city_unrest",
        Stat::UnitCostPercent => "temp.stat_unit_cost_percent",
        Stat::CitySight => "temp.stat_city_sight",
        Stat::CityMaxSize => "temp.stat_city_max_size",
        Stat::OverlandSkill => "temp.stat_overland_skill",
        Stat::Fame => "temp.stat_fame",
        Stat::CombatSkillPool => "temp.stat_combat_skill_pool",
        Stat::CityFoodEaten => "temp.stat_city_food_eaten",
        Stat::CityLandSizePercent => "temp.stat_city_land_size_percent",
        Stat::CityShrinkPercent => "temp.stat_city_shrink_percent",
        Stat::BuildingDiscountPercent => "temp.stat_building_discount_percent",
        Stat::OverfarmingReturnPercent => "temp.stat_overfarming_return_percent",
        Stat::CityFoodAfterPercent => "temp.stat_city_food_after_percent",
        Stat::CityFoodLandPercent => "temp.stat_city_food_land_percent",
        Stat::CityFoodTotalPercent => "temp.stat_city_food_total_percent",
        Stat::OutpostGrowth => "temp.stat_outpost_growth",
        Stat::SaveRolls => "temp.stat_save_rolls",
        Stat::NoRacialUnrest => "temp.stat_no_racial_unrest",
        Stat::GrowthPerSurplusFood => "temp.stat_growth_per_surplus_food",
        Stat::TradeGoldPercent => "temp.stat_trade_gold_percent",
        Stat::RemotePenaltyCap => "temp.stat_remote_penalty_cap",
        Stat::OutpostGrowthPercent => "temp.stat_outpost_growth_percent",
        Stat::PowerDrainPercent => "temp.stat_power_drain_percent",
        Stat::PowerDrainLeast => "temp.stat_power_drain_least",
        Stat::ReligiousPowerPercent => "temp.stat_religious_power_percent",
        Stat::BuildingResearchPercent => "temp.stat_building_research_percent",
        Stat::PoliceAtLeast => "temp.stat_police_at_least",
        Stat::FixedGrowth => "temp.stat_fixed_growth",
        Stat::CityCounterMagic => "temp.stat_city_counter_magic",
        Stat::ThrownToHit => "temp.stat_thrown_to_hit",
        Stat::ThrownByFigures => "temp.stat_thrown_by_figures",
        Stat::ResolveDivisor => "temp.stat_resolve_divisor",
        Stat::DrainByResistance => "temp.stat_drain_by_resistance",
        Stat::MineralBonusPercent => "temp.stat_mineral_bonus_percent",
        Stat::MineralPowerPercent => "temp.stat_mineral_power_percent",
        Stat::MinersGuildPercent => "temp.stat_miners_guild_percent",
        Stat::SharesMinerals => "temp.stat_shares_minerals",
        Stat::ProductionToPowerPercent => "temp.stat_production_to_power_percent",
        Stat::ProductionPerPower => "temp.stat_production_per_power",
        Stat::UnitHits => "temp.stat_unit_hits",
    }
}

/// Whether the stat is a chance to hit or to block, counted in percent points.
pub(crate) fn is_chance(stat: Stat) -> bool {
    matches!(
        stat,
        Stat::ToHit
            | Stat::ToBlock
            | Stat::MeleeToHit
            | Stat::RangedToHit
            | Stat::ShotToHit
            | Stat::ThrownToHit
    )
}

/// How the player reads what is added to such a chance: "+1" for a whole plus, else "+15%".
pub(crate) fn chance(die: f4x_def::rules::CombatDie, percent: i32) -> String {
    match die.whole_pluses(percent) {
        Some(pluses) => format!("{pluses:+}"),
        None => format!("{percent:+}%"),
    }
}

impl App {
    pub(crate) fn temp_effect_lines(&self, e: hecs::Entity) -> Vec<String> {
        self.game
            .units()
            .temp_effects(e)
            .iter()
            .map(|t| self.temp_effect_line(t))
            .collect()
    }

    fn temp_effect_line(&self, t: &TempEffect) -> String {
        let abilities = &self.game.content().rules.abilities;
        let ability = |id: f4x_def::rules::Ability| self.names.ability_term(abilities.get(id).num);
        let effect = match &t.kind {
            TempKind::Modifier {
                stat, op, value, ..
            } => {
                let name = self.text(stat_key(*stat));
                let key = match op {
                    ModOp::Add => "temp.modifier_add",
                    ModOp::Percent => "temp.modifier_percent",
                    ModOp::Min => "temp.modifier_min",
                    ModOp::Max => "temp.modifier_max",
                    ModOp::Set => "temp.modifier_set",
                };
                let die = self.game.content().rules.battle.combat_die;
                let shown = match op {
                    ModOp::Add if is_chance(*stat) => chance(die, value.floor()),
                    ModOp::Add | ModOp::Percent => format!("{value:+}"),
                    _ => value.to_string(),
                };
                self.text_with(key, &Args::new().text("stat", name).text("value", shown))
            }
            TempKind::Grant(id) => {
                self.text_with("temp.grant", &Args::new().term("ability", ability(*id)))
            }
            TempKind::Hover(id) => {
                self.text_with("temp.hover", &Args::new().term("ability", ability(*id)))
            }
            TempKind::Remove(id) => {
                self.text_with("temp.remove", &Args::new().term("ability", ability(*id)))
            }
            TempKind::Cast(spell) => self.text_with(
                "temp.cast",
                &Args::new().term("spell", self.names.spell_term(spell.num())),
            ),
        };
        effect
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::HUMAN;
    use f4x_core::rules::exec::Target;

    #[test]
    fn a_whole_plus_is_shown_as_one_and_anything_else_in_percent() {
        let app = App::for_test();
        let die = app.game.content().rules.battle.combat_die;
        let plus = die.plus_percent;
        assert_eq!(chance(die, plus), "+1");
        assert_eq!(chance(die, -2 * plus), "-2");
        let odd = plus + 1;
        assert_eq!(chance(die, odd), format!("+{odd}%"));
        assert_eq!(chance(die, -odd), format!("-{odd}%"));
    }

    #[test]
    fn a_mutated_unit_lists_the_effects_the_mutation_gave_it() {
        let mut app = App::for_test();
        let unit = app.game.units().player_units(HUMAN)[0];
        let spell = app
            .game
            .content()
            .rules
            .spells
            .id_numbered(92 /* chaos_channels */)
            .expect("chaos_channels is a spell");
        app.game.cheat_learn_spell(HUMAN, spell);
        app.game.treasury_mut(HUMAN).expect("a treasury").mana =
            f4x_def::half_int::HalfInt::from_int(1000);
        app.game
            .wizard_mut(HUMAN)
            .expect("a wizard")
            .get_mut::<f4x_core::wizard::sheet::Skill>()
            .left = 99_999;
        let events = app.game.apply(
            HUMAN,
            f4x_core::world::Command::CastSpell {
                extra: 0,
                player: HUMAN,
                spell,
                target: Some(Target::Unit(unit)),
            },
        );
        assert!(app.game.units().unit_is_mutated(unit), "{events:?}");
        let effects = app.game.units().temp_effects(unit);
        let lines = app.temp_effect_lines(unit);
        assert!(!effects.is_empty());
        assert_eq!(lines.len(), effects.len());
        let granted = effects
            .iter()
            .find_map(|t| match t.kind {
                TempKind::Grant(a) => Some(a),
                _ => None,
            })
            .expect("a mutation grants an ability");
        let name = app
            .names
            .ability_term(app.game.content().rules.abilities.get(granted).num);
        assert!(lines.contains(&app.text_with("temp.grant", &Args::new().term("ability", name))));
    }

    #[test]
    fn every_stat_a_modifier_can_name_has_its_text() {
        let texts = crate::test_app::shipped::texts();
        for stat in <Stat as strum::IntoEnumIterator>::iter() {
            let key = stat_key(stat);
            assert!(texts.has(key), "{stat:?} has no text {key}");
        }
    }
}
