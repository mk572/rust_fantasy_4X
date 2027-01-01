//! Class 9: content hooks.

use crate::support::content;
use f4x_core::hook::{problems, spell_with_hook, CUSTOM_HOOKS};
use f4x_core::rules::effects::{Effect, EffectRule};
use f4x_def::rules::Rules;
use std::collections::BTreeSet;

fn effects(rules: &Rules) -> Vec<&EffectRule> {
    let mut all: Vec<&EffectRule> = Vec::new();
    all.extend(rules.races.defs().iter().flat_map(|d| &d.effects));
    all.extend(rules.abilities.defs().iter().flat_map(|d| &d.effects));
    all.extend(rules.buildings.defs().iter().flat_map(|d| &d.effects));
    all.extend(rules.spells.defs().iter().flat_map(|d| &d.effects));
    all.extend(rules.items.defs().iter().flat_map(|d| &d.effects));
    all.extend(
        rules
            .level_paths
            .defs()
            .iter()
            .flat_map(|d| &d.levels)
            .flat_map(|l| &l.effects),
    );
    all
}

#[test]
fn the_shipped_content_and_the_code_agree() {
    let found = problems(&content().rules);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn every_hook_the_code_has_and_every_name_it_takes_is_used_by_the_content() {
    let content = content();
    let mut used: BTreeSet<(&str, &str)> = BTreeSet::new();
    for rule in effects(&content.rules) {
        if let Effect::Custom { name, args } = &rule.effect {
            used.insert((name, ""));
            used.extend(args.iter().map(|a| (name.as_str(), a.as_str())));
        }
    }
    let mut idle = Vec::new();
    for hook in CUSTOM_HOOKS {
        if ["unimplemented", "disintegrate"].contains(&hook.name) {
            continue;
        }
        if !used.contains(&(hook.name, "")) {
            idle.push(hook.name.to_string());
        }
        for arg in hook.args {
            let modded = [
                ("battlefield", "blazing_march"),
                ("battlefield", "gate_of_hades"),
                ("battle_effect", "wave_of_despair"),
                ("global_effect", "aether_binding"),
                ("global_effect", "seismic_mastery"),
                ("global_effect", "fairy_ring"),
                ("global_effect", "power_link"),
                ("global_effect", "divine_order"),
                ("global_effect", "building_tree"),
                ("city_effect", "altar_of_peace"),
                ("unit_effect", "land_linking"),
                ("unit_effect", "focus_magic"),
                ("unit_effect", "blood_lust"),
                ("unit_effect", "frenzy"),
                ("unit_effect", "mystic_surge"),
                ("unit_effect", "shadow_strike"),
                ("unit_effect", "blaze_of_glory"),
                ("unit_effect", "lucky_star"),
                ("unit_effect", "jinx"),
                ("battle_effect", "rust"),
                ("battle_effect", "ice_comet"),
                ("battle_effect", "aether_surge"),
                ("battle_effect", "whispering_echo"),
                ("battle_effect", "conjuring_pact"),
                ("city_strike", "divine_judgement"),
                ("city_strike", "disillusion"),
                ("battlefield", "snowstorm"),
                ("battle_effect", "rocks"),
                ("battle_effect", "puddle"),
                ("battle_effect", "shrapnel"),
                ("battle_effect", "teleport"),
                ("battlefield", "supreme_light"),
                ("battlefield", "lightning_storm"),
                ("battlefield", "rally"),
                ("battlefield", "breakthrough"),
                ("battlefield", "beat_of_swiftness"),
                ("battlefield", "temporal_twist"),
                ("battlefield", "hurricane"),
                ("battlefield", "freezing_rain"),
                ("battlefield", "tabula_rasa"),
                ("battlefield", "death_reckoning"),
                ("battlefield", "plague"),
                ("battlefield", "gloom"),
                ("battle_effect", "apocalypse"),
                ("battle_effect", "install_trap"),
                ("battle_effect", "bud"),
                ("battle_effect", "sapping_wall"),
                ("battle_effect", "big_red_button"),
                ("battle_effect", "tactical_retreat"),
                ("battle_effect", "tactical_recall"),
                ("city_effect", "uranus_blessing"),
                ("city_effect", "drought"),
                ("city_effect", "dark_ritual"),
                ("global_effect", "enlightenment"),
                ("global_effect", "doomsday"),
                ("global_effect", "roots_of_genesis"),
                ("global_effect", "rune_array"),
                ("global_effect", "clairvoyance"),
                ("unit_effect", "sanctify"),
                ("recall", "refreshed"),
            ];
            if modded.contains(&(hook.name, *arg)) {
                continue;
            }
            if !used.contains(&(hook.name, *arg)) {
                idle.push(format!("{} {arg}", hook.name));
            }
        }
    }
    assert!(idle.is_empty(), "code no content asks for: {idle:?}");
}

#[test]
fn a_spell_is_found_by_the_hook_it_runs() {
    let content = content();
    let rules = &content.rules;
    let mut found = 0;
    for hook in CUSTOM_HOOKS {
        let carriers = rules
            .spells
            .defs()
            .iter()
            .filter(|d| d.has_hook(hook.name))
            .count();
        let spell = spell_with_hook(rules, hook.name);
        assert_eq!(spell.is_some(), carriers > 0, "{}", hook.name);
        if let Some(spell) = spell {
            assert!(rules.spells.get(spell).has_hook(hook.name), "{}", hook.name);
            found += 1;
        }
    }
    assert!(found > 0);
    assert_eq!(spell_with_hook(rules, "no_such_hook"), None);
}
