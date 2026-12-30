//! The client's help text (`crates/f4x-lang/content/text/en/help/help.ron` and `help_screens.ron`)
//! agrees with the rules: every building, race, retort, realm, wizard, ability and spell names a
//! topic that exists, and every topic is opened by an area or by a rules entry.

#[cfg(test)]
mod tests {
    use crate::test_app::shipped;
    use f4x_def::testdir::TestResult;

    #[test]
    fn every_building_has_a_help_topic_that_gives_its_effects_with_their_numbers() -> TestResult {
        use f4x_def::rules::effects::{Effect, Trigger};
        let help = shipped::help();
        let content = shipped::content();
        for (id, def) in content.rules.buildings.iter() {
            let topic = help
                .topic_of(def.help)
                .ok_or_else(|| format!("{} has no help topic", def.id))?;
            assert_eq!(
                topic.title,
                crate::test_app::shipped::names()
                    .building(def.num)
                    .to_string(),
                "{}",
                def.id
            );
            let said = crate::building_help::effects(
                &content.rules,
                shipped::names(),
                &crate::text::load_texts(
                    &[std::path::Path::new(crate::test_app::LANG_CONTENT)],
                    "en",
                )?,
                id,
            );
            for rule in &def.effects {
                if let (Trigger::Passive, Effect::Modify { value, .. }) = (&rule.when, &rule.effect)
                {
                    assert!(said.contains(&value.to_string()), "{}: {said}", def.id);
                }
            }
        }
        Ok(())
    }

    #[test]
    fn each_townsfolk_topic_names_the_buildings_its_race_cannot_build() -> TestResult {
        let help = shipped::help();
        let content = shipped::content();
        assert!(content.rules.races.iter().next().is_some());
        for (_, r) in content.rules.races.iter() {
            let index = r
                .help
                .ok_or_else(|| format!("{} has no help topic", r.id))?;
            let topic = help.topic(index).ok_or("the value is missing")?;
            for (_, b) in content.rules.buildings.iter() {
                if content
                    .rules
                    .building_refused_to_race_itself(b, f4x_def::rules::RaceId::new(r.num))
                {
                    assert!(
                        topic
                            .text
                            .contains(crate::test_app::shipped::names().building(b.num)),
                        "topic {index} ({}) does not name the {}",
                        r.id,
                        crate::test_app::shipped::names().building(b.num)
                    );
                }
            }
        }
        Ok(())
    }

    #[test]
    fn every_retort_race_and_realm_has_a_help_topic() -> TestResult {
        let help = shipped::help();
        let content = shipped::content();
        for r in content.rules.retorts.defs() {
            let topic = help
                .topic_of(r.help)
                .ok_or_else(|| format!("retort {} has no help topic", r.id))?;
            assert_eq!(
                topic.title,
                crate::test_app::shipped::names().retort(r.num).to_string(),
                "retort {}",
                r.id
            );
            assert!(!topic.text.trim().is_empty(), "retort {}", r.id);
        }
        for r in content.rules.races.defs() {
            assert!(help.topic_of(r.help).is_some(), "race {}", r.id);
        }
        for r in content.rules.realms.defs() {
            if r.realm != f4x_core::rules::Realm::Arcane {
                assert!(help.topic_of(r.help).is_some(), "realm {:?}", r.realm);
            }
        }
        Ok(())
    }

    #[test]
    fn the_shipped_help_is_consistent_and_every_topic_is_opened_by_an_area() -> TestResult {
        let help = shipped::help();
        assert_eq!(help.screens.len(), 41);
        assert!(!help.topics.is_empty());
        let mut opened: std::collections::HashSet<i32> = help
            .screens
            .iter()
            .flat_map(|s| s.fields.iter().map(|f| f.help))
            .collect();
        opened.extend(help.topics.iter().filter_map(|t| t.include.map(i32::from)));
        let content = f4x_def::testdir::shipped_base();
        opened.extend(
            content
                .rules
                .abilities
                .defs()
                .iter()
                .filter_map(|a| a.help.map(i32::from)),
        );
        opened.extend(
            content
                .rules
                .spells
                .defs()
                .iter()
                .filter_map(|s| s.help.map(i32::from)),
        );
        opened.extend(
            content
                .rules
                .wizards
                .defs()
                .iter()
                .map(|w| i32::from(w.help)),
        );
        opened.extend(
            content
                .rules
                .buildings
                .defs()
                .iter()
                .filter_map(|b| b.help.map(i32::from)),
        );
        opened.extend(
            content
                .rules
                .retorts
                .defs()
                .iter()
                .filter_map(|r| r.help.map(i32::from)),
        );
        opened.extend(
            content
                .rules
                .races
                .defs()
                .iter()
                .filter_map(|r| r.help.map(i32::from)),
        );
        opened.extend(
            content
                .rules
                .realms
                .defs()
                .iter()
                .filter_map(|r| r.help.map(i32::from)),
        );
        opened.extend(
            crate::preferences::PREFS
                .iter()
                .map(|&p| i32::from(crate::settings_screen::help_topic(p))),
        );
        let orphans: Vec<_> = help
            .topics
            .iter()
            .filter(|t| !opened.contains(&i32::from(t.index)))
            .map(|t| format!("{} ({})", t.index, t.title))
            .collect();
        assert!(orphans.is_empty(), "topics no area opens: {orphans:?}");
        for t in &help.topics {
            assert!(!t.text.trim().is_empty(), "topic {} is empty", t.index);
        }
        let (topic, _) = help.at(1, 250, 178).ok_or("the value is missing")?;
        assert_eq!(topic.index, 223);
        let (topic, _) = help
            .at_where(1, 250, 178, |t| t != 223)
            .ok_or("the value is missing")?;
        assert_eq!(topic.index, 229);
        Ok(())
    }

    #[test]
    fn every_ready_made_wizard_has_a_help_topic_by_number() -> TestResult {
        let help = shipped::help();
        let content = shipped::content();
        for w in content.rules.wizards.defs() {
            let topic = help
                .topics
                .iter()
                .find(|t| t.index == w.help)
                .ok_or_else(|| format!("no help topic {} for the wizard {}", w.help, w.num))?;
            assert_eq!(
                topic.title,
                crate::test_app::shipped::names().wizard(w.num).to_string(),
                "wizard {}",
                w.num
            );
            assert!(!topic.text.trim().is_empty(), "wizard {}", w.num);
        }
        Ok(())
    }

    #[test]
    fn every_ability_and_every_spell_has_a_help_topic() -> TestResult {
        let help = shipped::help();
        let content = shipped::content();
        let mut used = std::collections::HashSet::new();
        for ability in content.rules.abilities.defs() {
            let topic = help.topic_of(ability.help);
            assert!(
                topic.is_some_and(|t| !t.text.trim().is_empty()),
                "no help for the ability {}",
                ability.id
            );
            assert!(
                used.insert(ability.help),
                "ability {} shares its topic",
                ability.id
            );
        }
        for spell in content.rules.spells.defs() {
            let topic = help.topic_of(spell.help);
            assert!(
                topic.is_some_and(|t| !t.text.trim().is_empty()),
                "no help for the spell {}",
                spell.id
            );
            assert!(
                used.insert(spell.help),
                "spell {} shares its topic",
                spell.id
            );
        }
        Ok(())
    }

    #[test]
    fn warlords_buildings_spells_and_abilities_have_help_topics_of_their_names() -> TestResult {
        let base = shipped::content();
        let game = std::path::Path::new(crate::test_app::CONTENT);
        let warlord = std::path::Path::new(crate::test_app::MODS).join("warlord");
        let lang = std::path::Path::new(crate::test_app::LANG_CONTENT);
        let mods = f4x_def::modding::ModList::load(
            std::slice::from_ref(&warlord),
            f4x_def::modding::GAME_VERSION,
        )?;
        let layers = mods.layers(f4x_def::modding::Part::Content);
        let mut all: Vec<&std::path::Path> =
            layers.iter().map(std::path::PathBuf::as_path).collect();
        all.push(game);
        let content = f4x_def::load::load_content_layers(&all)?;
        let text = [warlord.as_path(), lang];
        let help = f4x_def::load::load_help(&text, "en")?;
        let names = crate::names::Names::load(&text, "en")?;
        let art = crate::icon_art::load_icon_art(&[
            std::path::Path::new(crate::test_app::CLIENT_CONTENT),
            &warlord.join("client"),
        ])?;
        let mut added = 0;
        for (_, def) in content.rules.buildings.iter() {
            let topic = help
                .topic_of(def.help)
                .ok_or_else(|| format!("{} has no help topic", def.id))?;
            assert_eq!(topic.title, names.building(def.num), "{}", def.id);
            if base.rules.buildings.iter().all(|(_, b)| b.id != def.id) {
                assert!(
                    def.id == "fortification" || art.buildings.contains_key(&def.num),
                    "no picture row for {}",
                    def.id
                );
                added += 1;
            }
        }
        assert!(added > 0);
        Ok(())
    }

    /// Whether the text names the number, in digits or in a word for it.
    fn says(text: &str, number: &str) -> bool {
        let digits = text
            .split(|c: char| !c.is_ascii_digit() && c != '.')
            .any(|n| n.trim_end_matches('.') == number);
        let words: &[&str] = match number {
            "0" => &["cannot", "no "],
            "1" => &["one ", "One "],
            "2" => &["two "],
            "3" => &["three "],
            "4" => &["four "],
            "25" => &["quarter"],
            "33" => &["third"],
            "50" => &["half", "Half"],
            "100" => &["ouble", "wice", " no ", "nothing"],
            _ => &[],
        };
        digits || words.iter().any(|w| text.contains(w))
    }

    #[test]
    fn help_with_numbers_behind_it_names_them() -> TestResult {
        use f4x_def::rules::stats::Stat;
        // Switches, multipliers and formulas: their number means nothing to a player.
        const SAID_IN_WORDS: &[Stat] = &[
            Stat::NodeImmunity,
            Stat::NodePowerDoublings,
            Stat::DispelMultiplier,
            Stat::DispelPower,
            Stat::SealsEnchantments,
            Stat::SharesMinerals,
            Stat::NoRacialUnrest,
            Stat::ReligiousPacifyPercent,
            Stat::CastingDistance,
            Stat::SaveRolls,
            Stat::ResolveDivisor,
            Stat::DrainByResistance,
        ];
        use f4x_def::rules::effects::{Effect, EffectRule};
        let lang = std::path::Path::new(crate::test_app::LANG_CONTENT);
        let game = std::path::Path::new(crate::test_app::CONTENT);
        let mut vague = Vec::new();
        let mut wrong = Vec::new();
        let mut names = vec![String::new()];
        for entry in std::fs::read_dir(crate::test_app::MODS)? {
            let entry = entry?;
            if entry.path().join("mod.ron").exists() {
                names.push(entry.file_name().to_string_lossy().into_owned());
            }
        }
        names.sort();
        for name in &names {
            let dir = std::path::Path::new(crate::test_app::MODS).join(name);
            let dirs = if name.is_empty() {
                Vec::new()
            } else {
                f4x_def::testdir::with_required(&dir)
            };
            let mods = f4x_def::modding::ModList::load(&dirs, f4x_def::modding::GAME_VERSION)?;
            let layers = mods.layers(f4x_def::modding::Part::Content);
            let mut all: Vec<&std::path::Path> =
                layers.iter().map(std::path::PathBuf::as_path).collect();
            all.push(game);
            let content = f4x_def::load::load_content_layers(&all)?;
            let mut text: Vec<&std::path::Path> = dirs.iter().rev().map(|d| d.as_path()).collect();
            text.push(lang);
            let help = f4x_def::load::load_help(&text, "en")?;
            let mut judge = |kind: &str, id: &str, topic: Option<u16>, effects: &[EffectRule]| {
                let Some(topic) = help.topic_of(topic) else {
                    vague.push(format!("[{name}] {kind} {id} has NO TOPIC"));
                    return;
                };
                let mut numbers: Vec<String> = effects
                    .iter()
                    .filter_map(|r| match &r.effect {
                        Effect::Modify { stat, .. } if SAID_IN_WORDS.contains(stat) => None,
                        // A whole plus is said as such.
                        Effect::Modify { stat, value, .. }
                            if crate::temp_effect_view::is_chance(*stat) =>
                        {
                            let percent = value.abs().floor();
                            let die = content.rules.battle.combat_die;
                            Some(die.whole_pluses(percent).unwrap_or(percent).to_string())
                        }
                        Effect::Modify { value, .. } => Some(value.abs().to_string()),
                        _ => None,
                    })
                    .collect();
                numbers.sort();
                numbers.dedup();
                let missing: Vec<_> = numbers
                    .iter()
                    .filter(|n| !says(&topic.text, n))
                    .cloned()
                    .collect();
                if !missing.is_empty() {
                    vague.push(format!(
                        "[{name}] {kind} {id} ({}) misses {missing:?}: {}",
                        topic.index, topic.text
                    ));
                }
            };
            let rules = &content.rules;
            let texts = crate::text::load_texts(&text, "en")?;
            let names_of = crate::names::Names::load(&text, "en")?;
            for (b, d) in rules.buildings.iter() {
                let Some(topic) = help.topic_of(d.help) else {
                    wrong.push(format!("[{name}] {} has no topic", d.id));
                    continue;
                };
                let flavor = topic.text.lines().next().unwrap_or_default();
                let numbers = flavor.contains(|c: char| c.is_ascii_digit());
                // The panel and the pop-up add what the rules in play require.
                if numbers || topic.text.contains("Requires ") || topic.text.contains("Needs ") {
                    wrong.push(format!("[{name}] {}: {}", d.id, topic.text));
                }
                let needs =
                    crate::building_help::text(rules, &names_of, &texts, b, &topic.text, true);
                for &need in &d.requires {
                    let need = names_of.building(rules.buildings.get(need).num);
                    if !needs.contains(need) {
                        wrong.push(format!("[{name}] {} leaves out {need}: {needs}", d.id));
                    }
                }
            }
            for d in rules.spells.defs() {
                judge("spell", &d.id, d.help, &d.effects);
            }
            for d in rules.abilities.defs() {
                judge("ability", &d.id, d.help, &d.effects);
            }
            for d in rules.retorts.defs() {
                judge("retort", &d.id, d.help, &d.effects);
            }
        }
        vague.extend(wrong);
        assert!(vague.is_empty(), "{}", vague.join("\n"));
        Ok(())
    }
}
