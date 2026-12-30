//! The AI's settings: the levers, their overrides, and how a mod changes them.

use f4x_ai::setting::{self, AiSettings, Layer};
use f4x_def::issue::{ContentError, IssueKind};
use f4x_def::load::load_content;
use f4x_def::modding::{ModList, GAME_VERSION};
use f4x_def::rules::Id;
use f4x_def::testdir::{mods_dir, shipped_dir, with_required, TestDir, TestResult};

const NOWHERE: u16 = 60_000;

/// The game with this text as a mod's AI file.
fn with(file: &str, text: &str) -> Result<AiSettings, ContentError> {
    let dir = TestDir::new("ai-setting");
    std::fs::write(dir.join(file), text).expect("written");
    let content = setting::load_game(&[&shipped_dir()], &[Layer::folder(&*dir)])?;
    Ok(setting::of(&content).clone())
}

#[test]
fn the_games_own_files_fit_its_content() -> TestResult {
    let mut content = load_content(&shipped_dir())?;
    assert_eq!(
        setting::of(&content),
        setting::shipped(),
        "a content nothing was put on plays with the game's own"
    );
    setting::attach(&mut content, &[])?;
    assert_eq!(setting::of(&content), setting::shipped());
    Ok(())
}

#[test]
fn a_mods_file_changes_the_levers_it_names_and_leaves_the_rest() -> TestResult {
    let own = setting::shipped();
    let more = own.strategy.attack.attack_force + 1.0;
    let mixed = with(
        setting::STRATEGY,
        &format!("Patch(attack: (attack_force: {more:?}))"),
    )?;
    let mut want = own.clone();
    want.strategy.attack.attack_force = more;
    assert_eq!(mixed, want);
    Ok(())
}

#[test]
fn a_copy_of_a_content_keeps_the_settings_that_were_put_on_it() -> TestResult {
    let dir = TestDir::new("ai-setting-copy");
    let more = setting::shipped().battle.orders.shooter_threat + 1.0;
    let text = format!("Patch(orders: (shooter_threat: {more:?}))");
    std::fs::write(dir.join(setting::BATTLE), text)?;
    let content = setting::load_game(&[&shipped_dir()], &[Layer::folder(&*dir)])?;
    let copy = content.copy_to_change();
    assert_eq!(setting::of(&copy).battle.orders.shooter_threat, more);
    assert_eq!(copy, content);
    assert_ne!(copy, load_content(&shipped_dir())?, "they are a part of it");
    Ok(())
}

#[test]
fn a_file_that_is_broken_or_lacks_a_lever_is_refused_by_name() {
    let own = ron::to_string(&setting::shipped().battle).expect("written");
    let less = own.replacen("flee_strength_ratio:", "no_such_lever:", 1);
    assert_ne!(own, less, "the file names the lever");
    assert!(with(setting::BATTLE, &own).is_ok());
    for (file, text) in [
        (setting::BATTLE, less.as_str()),
        (setting::BATTLE, "(orders: ("),
        (setting::BATTLE, "Patch(orders: (no_such_lever: 1))"),
        (setting::STRATEGY, "Patch(attack: (attack_force: \"much\"))"),
        (setting::STRATEGY, ""),
    ] {
        let e = with(file, text).expect_err(text);
        assert!(e.mentions(file), "{text}: {e}");
    }
}

#[test]
fn a_file_of_the_ai_among_the_content_of_a_mod_is_refused_and_not_passed_over() -> TestResult {
    let dir = TestDir::new("ai-setting-misplaced");
    std::fs::write(dir.join(setting::STRATEGY), "Patch()")?;
    let e = setting::load_game(&[&dir, &shipped_dir()], &[]).expect_err("misplaced");
    assert!(e.mentions(setting::STRATEGY), "{e}");
    assert!(setting::load_game(&[&dir, &shipped_dir()], &[Layer::folder(&*dir)]).is_ok());
    Ok(())
}

/// The frozen reference is a copy of the crate: what the AI reads elsewhere, both would share.
#[test]
fn the_mods_of_the_game_have_their_ai_settings_in_this_crate_and_nowhere_else() -> TestResult {
    let mut mods = Vec::new();
    for m in std::fs::read_dir(mods_dir())? {
        let dir = m?.path();
        if !dir.is_dir() {
            continue;
        }
        let list = ModList::load(&with_required(&dir), GAME_VERSION)?;
        let ids: Vec<String> = list.mods().iter().map(|m| m.id().to_string()).collect();
        let id = ids.last().ok_or("a mod")?.clone();
        let layers = setting::layers(&list);
        assert!(
            layers.len() == ids.len()
                && ids.iter().all(|i| layers.contains(&Layer::Own(i.clone()))),
            "{}: its folder ai/ belongs in crates/f4x-ai/mods/{id}/",
            dir.display()
        );
        mods.push(id);
    }
    assert!(!setting::mods().is_empty());
    for id in setting::mods() {
        assert!(
            mods.iter().any(|m| m == id),
            "crates/f4x-ai/mods/{id}: no such mod"
        );
    }
    Ok(())
}

#[test]
fn a_mod_that_brings_ai_files_lays_them_over_those_the_crate_has_for_it() -> TestResult {
    let id = *setting::mods().first().ok_or("a mod with settings")?;
    let own = Layer::Own(id.to_string());
    let content = [mods_dir().join(id).join("content"), shipped_dir()];
    let content: Vec<_> = content.iter().map(|d| d.as_path()).collect();
    let alone = setting::load_game(&content, std::slice::from_ref(&own))?;
    assert_ne!(setting::of(&alone), setting::shipped());
    let dir = TestDir::new("ai-setting-over");
    let more = setting::of(&alone).strategy.attack.attack_force + 1.0;
    let text = format!("Patch(attack: (attack_force: {more:?}))");
    std::fs::write(dir.join(setting::STRATEGY), text)?;
    let both = setting::load_game(&content, &[Layer::folder(&*dir), own])?;
    let mut want = setting::of(&alone).clone();
    want.strategy.attack.attack_force = more;
    assert_eq!(setting::of(&both), &want);
    Ok(())
}

#[test]
fn a_lever_past_its_limits_is_refused_by_name() {
    let limit = setting::limits()
        .of(setting::STRATEGY, "attack.attack_force")
        .expect("a limit");
    for v in [limit.min - 1.0, limit.max + 1.0] {
        let text = format!("Patch(attack: (attack_force: {v:?}))");
        let e = with(setting::STRATEGY, &text).expect_err("outside");
        assert!(
            e.has(IssueKind::OutOfRange) && e.mentions("attack.attack_force"),
            "{e}"
        );
    }
}

#[test]
fn the_races_retorts_and_spells_a_lever_names_must_be_there() {
    let refuse = |target: &str, change: fn(&mut strategy_type::StrategyAiRules)| {
        let mut own = setting::shipped().strategy.clone();
        change(&mut own);
        let text = ron::to_string(&own).expect("written");
        let e = with(setting::STRATEGY, &text).expect_err(target);
        assert!(
            e.has(IssueKind::Dangling) && e.mentions(target),
            "{target}: {e}"
        );
    };
    refuse("race", |s| s.width.wide_races.push(Id::new(NOWHERE)));
    refuse("race", |s| s.width.tall_races.push(Id::new(NOWHERE)));
    refuse("retort", |s| s.width.wide_retorts.push(Id::new(NOWHERE)));
    refuse("retort", |s| s.width.tall_retorts.push(Id::new(NOWHERE)));
    refuse("building", |s| s.economy.sell_order.push(Id::new(NOWHERE)));
    refuse("spell", |s| {
        s.opinion.enchantments[0].spell = Id::new(NOWHERE)
    });
    refuse("spell", |s| s.opinion.city_spells[0].0 = Id::new(NOWHERE));
    refuse("spell", |s| {
        s.spell_value.army_spells[0].spell = Id::new(NOWHERE)
    });
    refuse("spell", |s| {
        s.spell_value.defence_spells[0].spell = Id::new(NOWHERE)
    });
}

#[test]
fn what_is_said_of_a_spell_a_mod_switches_off_is_left_out() -> TestResult {
    let spell = setting::shipped().strategy.opinion.city_spells[0].0;
    let mut content = load_content(&shipped_dir())?.copy_to_change();
    let kept = content.rules.spells.defs().to_vec();
    content.rules.spells = f4x_def::rules::Registry::try_new_with_off(kept, |n| n == spell.num())?;
    setting::attach(&mut content, &[])?;
    let left = &setting::of(&content).strategy.opinion.city_spells;
    assert_eq!(
        left.len() + 1,
        setting::shipped().strategy.opinion.city_spells.len()
    );
    assert!(left.iter().all(|(s, _)| *s != spell));
    Ok(())
}

use f4x_ai::setting::strategy as strategy_type;

mod lever {
    use f4x_ai::setting::lever::*;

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
        let at_most_one = |v| v <= 1.0;
        assert_eq!(
            Lever::from(&mut share).take("1.5", at_most_one),
            Err(OverrideError::BadValue)
        );
        assert_eq!(share, 0.5);
        assert_eq!(Lever::from(&mut share).take("1", at_most_one), Ok(()));
        assert_eq!(share, 1.0);
    }
}

mod battle {
    use f4x_ai::setting::battle::*;

    fn shipped() -> BattleAiRules {
        f4x_ai::setting::shipped().battle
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

mod strategy {
    use f4x_ai::setting::lever::OverrideError;
    use f4x_ai::setting::strategy::*;

    fn shipped() -> StrategyAiRules {
        f4x_ai::setting::shipped().strategy.clone()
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
