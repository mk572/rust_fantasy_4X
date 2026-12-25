//! The unit tests, moved here so the library is not compiled twice.

mod testdir {
    use f4x_def::testdir::evenly;

    #[test]
    fn evenly_keeps_both_ends_and_spaces_the_rest() {
        let all: Vec<u32> = (5..=40).collect();
        assert_eq!(evenly(&all, 10), [5, 8, 12, 16, 20, 24, 28, 32, 36, 40]);
        assert_eq!(evenly(&all, 2), [5, 40]);
        assert_eq!(evenly(&all[..3], 10), [5, 6, 7]);
        assert_eq!(evenly(&all[..1], 2), [5]);
    }
}

mod lever {
    use f4x_def::rules::lever::*;

    #[test]
    fn a_lever_takes_a_value_of_its_kind_and_keeps_its_own_otherwise() {
        let any = |_| true;
        let mut count = 4u32;
        assert_eq!(Lever::from(&mut count).take("7", any), Ok(()));
        assert_eq!(count, 7);
        for wrong in ["-1", "1.5", "many", ""] {
            assert_eq!(
                Lever::from(&mut count).take(wrong, any),
                Err(OverrideError::BadValue),
                "{wrong}"
            );
        }
        assert_eq!(count, 7);
        let mut switch = true;
        assert_eq!(Lever::from(&mut switch).take("0", any), Ok(()));
        assert!(!switch);
        assert_eq!(
            Lever::from(&mut switch).take("2", any),
            Err(OverrideError::BadValue)
        );
    }

    #[test]
    fn a_value_that_is_not_allowed_is_not_taken() {
        let mut share = 0.5f32;
        let at_most_one = |v| allows("share", v, false, &["share"], &[]);
        assert_eq!(
            Lever::from(&mut share).take("1.5", at_most_one),
            Err(OverrideError::BadValue)
        );
        assert_eq!(share, 0.5);
        assert_eq!(Lever::from(&mut share).take("1", at_most_one), Ok(()));
        assert_eq!(share, 1.0);
    }
}

mod ai_battle {
    use f4x_def::rules::ai_battle::*;

    fn shipped() -> BattleAiRules {
        f4x_def::testdir::shipped().rules.ai_battle
    }

    fn names() -> Vec<(&'static str, &'static str)> {
        let mut found = Vec::new();
        shipped().each(&mut |group, name, _| found.push((group, name)));
        found
    }

    #[test]
    fn a_lever_has_a_name_of_its_own_across_the_groups() {
        let mut all: Vec<&str> = names().iter().map(|&(_, n)| n).collect();
        let count = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), count, "two groups share a lever's name");
    }

    #[test]
    fn the_checked_names_are_names_of_levers() {
        for checked in AT_MOST_ONE.iter().chain(ABOVE_ZERO) {
            assert!(
                names().iter().any(|(_, n)| n == checked),
                "{checked} is no lever"
            );
        }
    }

    #[test]
    fn an_override_sets_the_lever_it_names_and_no_other() {
        for (_, wanted_name) in names() {
            let before = shipped();
            let mut after = before;
            assert_eq!(
                after.set(&wanted_name.to_uppercase(), "1"),
                Ok(()),
                "{wanted_name}"
            );
            let values = |mut r: BattleAiRules| {
                let mut found = Vec::new();
                r.each(&mut |_, name, lever| found.push((name, lever.value() as f32)));
                found
            };
            for ((name, was), (_, is)) in values(before).into_iter().zip(values(after)) {
                if name == wanted_name {
                    assert_eq!(is, 1.0, "{name}");
                } else {
                    assert_eq!(is, was, "{name} moved with {wanted_name}");
                }
            }
        }
    }

    #[test]
    fn an_override_that_names_no_lever_or_gives_no_value_for_it_changes_nothing() {
        let mut levers = shipped();
        assert_eq!(
            levers.set("BUILD_GARRISON", "1"),
            Err(OverrideError::UnknownLever)
        );
        for (name, text) in [
            ("FLEE_STRENGTH_RATIO", "soon"),
            ("FLEE_STRENGTH_RATIO", "-1"),
            ("FLEE_STRENGTH_RATIO", "inf"),
            ("KILL_ODDS", "1.5"),
            ("MANA_SOFTENING", "0"),
            ("MUD_REACH", "2.5"),
            ("MUD_REACH", "-2"),
        ] {
            assert_eq!(
                levers.set(name, text),
                Err(OverrideError::BadValue),
                "{name}={text}"
            );
        }
        assert_eq!(levers, shipped());
    }
}

mod battle_number {
    fn shipped() -> f4x_def::rules::BattleRules {
        f4x_def::testdir::shipped().rules.battle.clone()
    }

    #[test]
    fn the_range_costs_a_point_to_hit_for_each_step_of_distance_up_to_a_long_range_cap() {
        let to_hit = shipped().to_hit;
        let step = to_hit.range_penalty_squares;
        assert_eq!(to_hit.range_penalty(0, false), 0);
        assert_eq!(to_hit.range_penalty(step - 1, false), 0);
        assert_eq!(to_hit.range_penalty(step - 1, true), 0);
        for steps in 1..=to_hit.long_range_most_penalty + 2 {
            let distance = steps as u32 * step;
            assert_eq!(to_hit.range_penalty(distance, false), steps);
            let capped = steps.min(to_hit.long_range_most_penalty);
            assert_eq!(to_hit.range_penalty(distance, true), capped);
        }
    }

    #[test]
    fn a_weapon_gets_the_bonus_of_its_quality_and_a_plain_one_none() {
        let rules = shipped();
        assert_eq!(rules.weapon_bonus(0), 0);
        for (i, &bonus) in rules.weapon_material_bonus.iter().enumerate() {
            assert_eq!(rules.weapon_bonus(i as u8 + 1), bonus);
        }
        assert_eq!(rules.weapon_bonus(u8::MAX), 0);
    }

    #[test]
    fn a_hero_flees_at_its_own_odds() {
        let flee = shipped().flee;
        assert_eq!(flee.percent(true), flee.hero_loss_percent);
        assert_eq!(flee.percent(false), flee.loss_percent);
    }
}

mod ai_strategy {
    use f4x_def::rules::ai_strategy::*;
    use f4x_def::rules::lever::OverrideError;

    fn shipped() -> StrategyAiRules {
        f4x_def::testdir::shipped().rules.ai_strategy.clone()
    }

    fn names() -> Vec<(&'static str, &'static str)> {
        let mut found = Vec::new();
        shipped().each(&mut |_, prefix, name, _| found.push((prefix, name)));
        found
    }

    fn values(mut r: StrategyAiRules) -> Vec<(String, f64)> {
        let mut found = Vec::new();
        r.each(&mut |_, prefix, name, lever| {
            found.push((format!("{prefix}{}", name.to_uppercase()), lever.value()))
        });
        found
    }

    #[test]
    fn a_lever_has_an_override_name_of_its_own() {
        let mut all: Vec<String> = values(shipped()).into_iter().map(|(n, _)| n).collect();
        let count = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), count, "two levers share an override's name");
    }

    #[test]
    fn the_checked_names_are_names_of_levers() {
        for checked in AT_MOST_ONE.iter().chain(ABOVE_ZERO).chain(SIGNED) {
            assert!(
                names().iter().any(|(_, n)| n == checked),
                "{checked} is no lever"
            );
        }
    }

    #[test]
    fn an_override_sets_the_lever_it_names_and_no_other() {
        let before = values(shipped());
        for (override_name, _) in &before {
            let mut after = shipped().clone();
            assert_eq!(after.set(override_name, "1"), Ok(()), "{override_name}");
            for ((name, was), (_, is)) in before.iter().zip(values(after)) {
                let expected = if name == override_name { 1.0 } else { *was };
                assert_eq!(is, expected, "{override_name} moved {name}");
            }
        }
    }

    #[test]
    fn the_short_names_set_a_number_of_every_objective() {
        for (short, lever) in [("CITIES", "CITIES_WANTED"), ("strike", "STRIKE_BASE")] {
            let mut after = shipped().clone();
            assert_eq!(after.set(short, "1"), Ok(()), "{short}");
            for ((name, was), (_, is)) in values(shipped()).iter().zip(values(after)) {
                let expected = if name.ends_with(lever) { 1.0 } else { *was };
                assert_eq!(is, expected, "{short}: {name}");
            }
        }
    }

    #[test]
    fn a_name_without_its_prefix_or_a_value_out_of_range_is_not_taken() {
        let mut levers = shipped().clone();
        assert_eq!(levers.set("OFFER", "1"), Err(OverrideError::UnknownLever));
        assert_eq!(
            levers.set("NO_SUCH_LEVER", "1"),
            Err(OverrideError::UnknownLever)
        );
        assert_eq!(
            levers.set("ATTACK_FORCE", "-1"),
            Err(OverrideError::BadValue)
        );
        assert_eq!(levers.set("CITIES", "-1"), Err(OverrideError::BadValue));
        assert_eq!(levers, shipped());
        assert_eq!(levers.set("diplo_b_war_below", "-90"), Ok(()));
        assert_eq!(levers.diplomacy_b.war_below, -90);
    }
}

mod side_bonus {
    use f4x_def::rules::side_bonus::*;

    fn percent() -> i32 {
        f4x_def::testdir::shipped()
            .rules
            .battle
            .fields
            .leadership_ranged_percent
    }

    const ALL: Receiver = Receiver {
        melee: true,
        ranged: true,
        magic_ranged: false,
        led: true,
    };

    #[test]
    fn holy_bonus_raises_melee_only_of_a_unit_with_a_melee_attack_and_always_defence_and_resistance(
    ) {
        let holy = SideBonus {
            holy: 2,
            ..SideBonus::default()
        };
        let with = holy.gain(ALL, percent(), 0);
        assert_eq!((with.melee, with.defense, with.resistance), (2, 2, 2));
        assert_eq!(with.ranged, 0);
        let without = holy.gain(
            Receiver {
                melee: false,
                ..ALL
            },
            percent(),
            0,
        );
        assert_eq!(
            (without.melee, without.defense, without.resistance),
            (0, 2, 2)
        );
    }

    #[test]
    fn leadership_leads_only_the_led_and_gives_a_ranged_attack_its_part_unless_it_is_magic() {
        let lead = SideBonus {
            leadership: 4,
            ..SideBonus::default()
        };
        let led = lead.gain(ALL, percent(), 0);
        assert_eq!(led.melee, 4);
        assert_eq!(led.ranged, 4 * percent() / 100);
        let magic = lead.gain(
            Receiver {
                magic_ranged: true,
                ..ALL
            },
            percent(),
            0,
        );
        assert_eq!((magic.melee, magic.ranged), (4, 0));
        let fantastic = lead.gain(Receiver { led: false, ..ALL }, percent(), 0);
        assert_eq!(fantastic, SideBonusGain::default());
    }

    #[test]
    fn resistance_to_all_adds_to_resistance_on_top_of_holy_bonus() {
        let both = SideBonus {
            holy: 1,
            resist_all: 3,
            leadership: 0,
        };
        assert_eq!(both.gain(ALL, percent(), 0).resistance, 4);
    }

    #[test]
    fn holy_bonus_raises_a_ranged_attack_by_the_part_its_row_gives() {
        let holy = SideBonus {
            holy: 2,
            ..SideBonus::default()
        };
        assert_eq!(holy.gain(ALL, percent(), 100).ranged, 2);
        assert_eq!(holy.gain(ALL, percent(), 50).ranged, 1);
        let none = Receiver {
            ranged: false,
            ..ALL
        };
        assert_eq!(holy.gain(none, percent(), 100).ranged, 0);
    }
}

mod unit_estimate {
    use f4x_def::rules::unit_estimate::*;
    use f4x_def::rules::UnitDef;
    use f4x_def::rules::*;

    fn rules() -> &'static Rules {
        &f4x_def::testdir::shipped().rules
    }

    fn rated(r: &Rules) -> UnitDef {
        r.units
            .iter()
            .map(|(_, u)| u)
            .find(|u| u.movement != MovementType::Sailing)
            .expect("a unit on land")
            .clone()
    }

    #[test]
    fn every_unit_on_land_is_worth_its_estimate_at_every_level_and_the_last_past_them() {
        let r = rules();
        for (_, unit) in r
            .units
            .iter()
            .filter(|(_, u)| u.movement != MovementType::Sailing)
        {
            let factor = if unit.kind == UnitKind::Hero {
                r.estimate.hero_factor
            } else {
                1.0
            };
            let count = unit
                .level_path
                .and_then(|p| r.level_paths.try_get(p))
                .map_or(1, |p| p.level_count().max(1));
            for level in 0..count {
                let est = r.estimated_rating(unit, level).expect("an estimate");
                assert!(est.is_finite() && est > 0.0, "{} {est}", unit.id);
                assert_eq!(
                    r.combat_rating(unit, level),
                    Some(est * factor),
                    "{}",
                    unit.id
                );
            }
            assert_eq!(
                r.combat_rating(unit, count),
                r.combat_rating(unit, count - 1),
                "{}",
                unit.id
            );
        }
    }

    #[test]
    fn a_changed_unit_is_worth_what_its_new_stats_say() {
        let mut r = rules().copy_to_change();
        let unit = rated(&r);
        let before = r.combat_rating(&unit, 0).expect("a rating");
        r.units
            .by_num_mut(unit.num)
            .expect("the unit")
            .stats
            .insert(Stat::Melee, f4x_def::half_int::HalfInt::from_int(40));
        r.resolve_worth();
        let after = r.combat_rating(&unit, 0).expect("a rating");
        assert!(after > before, "{before} -> {after}");
    }

    #[test]
    fn the_carried_factor_adds_the_shares_and_never_goes_below_zero() {
        let e = UnitEstimate {
            item_share: 0.5,
            spell_share: 0.25,
            curse_share: 0.5,
            ..UnitEstimate::default()
        };
        assert_eq!(e.carried_factor(0, 0, 0), 1.0);
        assert_eq!(e.carried_factor(2, 1, 0), 2.25);
        assert_eq!(e.carried_factor(0, 0, 9), 0.0);
    }

    #[test]
    fn there_is_no_estimate_without_weights_nor_for_a_ship() {
        let mut r = rules().copy_to_change();
        let unit = rated(&r);
        let ship = r
            .units
            .iter()
            .map(|(_, u)| u)
            .find(|u| u.movement == MovementType::Sailing)
            .expect("a ship")
            .clone();
        assert_eq!(r.estimated_rating(&ship, 0), None);
        r.estimate.weights.clear();
        assert_eq!(r.estimated_rating(&unit, 0), None);
    }

    #[test]
    fn the_bearer_of_holy_bonus_counts_its_own_share_in_defence() {
        let r = rules();
        let holy = Ability::new(27 /* holy_bonus */);
        let bearer = r
            .units
            .iter()
            .map(|(_, u)| u)
            .find(|u| u.abilities.contains(&holy) && u.stat(Stat::SpecialLevel) > 0.0)
            .expect("a unit with holy bonus");
        let mut plain = bearer.clone();
        plain.abilities.retain(|&a| a != holy);
        let defense = |u: &UnitDef| {
            r.estimate_inputs(u, 0)
                .0
                .iter()
                .find(|(t, _)| *t == Term::Base(Base::Defense))
                .map(|v| v.1)
        };
        let level = bearer.stat(Stat::SpecialLevel);
        assert_eq!(
            defense(bearer).zip(defense(&plain)).map(|(a, b)| a - b),
            Some(level)
        );
    }

    #[test]
    fn a_hero_counts_the_abilities_of_its_template_as_stats_that_grow_with_its_level() {
        let r = rules();
        let might = f4x_def::hero::HeroAbilities::from_ids(&[Ability::new(84 /* might */)]);
        let t = r
            .hero_templates
            .iter()
            .find(|t| f4x_def::hero::HeroAbilities::from_ids(&t.abilities).might == might.might)
            .expect("a hero with Might");
        let hero = r.units.get(t.unit).clone();
        let mut without = r.copy_to_change();
        without.hero_templates.clear();
        let melee = |rules: &Rules, level| {
            rules
                .estimate_inputs(&hero, level)
                .0
                .iter()
                .find(|(t, _)| *t == Term::Base(Base::LogMelee))
                .map_or(0.0, |v| v.1)
        };
        let top = r
            .level_paths
            .get(hero.level_path.expect("a hero has a level path"))
            .level_count()
            - 1;
        assert!(melee(r, top) > melee(&without, top));
    }
}

mod combat_die {
    fn shipped() -> f4x_def::rules::BattleRules {
        f4x_def::testdir::shipped().rules.battle.clone()
    }

    #[test]
    fn each_plus_makes_one_more_side_succeed_until_all_do_or_only_the_highest_does() {
        let die = shipped().combat_die;
        let one_side = 1.0 / die.sides as f32;
        assert_eq!(die.odds(i32::MIN), one_side);
        assert_eq!(die.odds(i32::MAX), 1.0);
        for pluses in -die.sides..die.sides {
            let lowest = die.lowest_success(pluses);
            let good = (1..=die.sides).filter(|&side| side >= lowest).count();
            let share = good as f32 / die.sides as f32;
            assert_eq!(die.odds(pluses), share, "{pluses} pluses");
            let expected = (die.success_from - pluses * die.plus_sides).clamp(1, die.sides);
            assert_eq!(lowest, expected, "{pluses} pluses");
        }
        assert_eq!(die.lowest_success(0), die.success_from);
    }

    #[test]
    fn armour_piercing_leaves_the_percent_of_the_defence_rounded_down() {
        let rules = shipped();
        for defense in 0..20 {
            let left = defense * rules.armor_piercing_defense_percent / 100;
            assert_eq!(rules.pierced(defense), left, "defence {defense}");
        }
    }
}

mod immunity {
    use f4x_def::rules::damage_type::DefenceEffect;
    use f4x_def::rules::immunity::*;
    use f4x_def::rules::realm::Realm;
    use f4x_def::rules::Ability;

    #[test]
    fn magic_immunity_adds_its_resistance_against_every_realm_once() {
        let rules = &f4x_def::testdir::shipped().rules;
        let bonus: i32 = rules
            .abilities
            .get(Ability::new(39 /* magic_immunity */))
            .defence
            .iter()
            .filter_map(|r| match r.effect {
                DefenceEffect::ResistanceBonus(n) => Some(n),
                _ => None,
            })
            .sum();
        assert!(bonus > 0, "the content gives magic immunity resistance");
        for held in [
            vec![Ability::new(39 /* magic_immunity */)],
            vec![
                Ability::new(39 /* magic_immunity */),
                Ability::new(39 /* magic_immunity */),
            ],
        ] {
            let unit = Immunities::of(&held, &[], rules);
            let realms: Vec<Realm> = (0..).map_while(Realm::from_num).collect();
            assert!(!realms.is_empty());
            for realm in realms {
                assert_eq!(effective_resistance(4, &unit, Some(realm)), 4 + bonus);
            }
            assert_eq!(effective_resistance(4, &unit, None), 4);
        }
    }
}

#[test]
fn the_primary_realm_has_the_most_books_and_is_the_first_on_a_tie() {
    use f4x_def::rules::{primary_realm, BOOK_REALMS};
    let of = |books: &[u32]| {
        primary_realm(|r| {
            let place = BOOK_REALMS.iter().position(|&b| b == r);
            place.and_then(|i| books.get(i).copied()).unwrap_or(0)
        })
    };
    assert_eq!(of(&[]), None);
    assert_eq!(of(&[1, 3, 3]), Some(BOOK_REALMS[1]));
    assert_eq!(of(&[2, 1, 2]), Some(BOOK_REALMS[0]));
}

#[test]
fn a_setting_gives_its_retort_its_price_and_no_other() {
    let rules = &f4x_def::testdir::shipped().rules;
    let targets = &rules.config.targets;
    let mut settings = f4x_def::settings::GameSettings::default().rules;
    for (alchemy, myrran) in [(false, false), (true, false), (false, true)] {
        settings.adamant_alchemy = alchemy;
        settings.two_pick_myrran = myrran;
        for (retort, _) in rules.retorts.iter() {
            let set = (alchemy && retort == targets.alchemy_retort)
                || (myrran && retort == targets.myrran_retort);
            assert_eq!(targets.set_price(&settings, retort).is_some(), set);
        }
    }
}
