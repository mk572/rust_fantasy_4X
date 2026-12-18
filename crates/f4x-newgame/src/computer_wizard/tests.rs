use super::*;
use f4x_core::rules::Realm;
use f4x_core::rules::Rules;
use f4x_core::rules::WizardDef;
use f4x_core::wizard::MAX_BOOKS;
use f4x_core::world::setting::AiWizardSettings;
use f4x_core::world::testutil::Table;
use std::collections::BTreeSet;

fn shipped() -> f4x_def::content::Content {
    f4x_def::testdir::shipped().clone()
}

const SEEDS: std::ops::Range<u64> = 1..60;
const PICKS: u8 = 11;

fn build(books: &[(Realm, u8)], retorts: &[Retort]) -> WizardBuild {
    WizardBuild {
        name: "W".into(),
        gender: Default::default(),
        books: books.iter().copied().collect(),
        retorts: retorts.iter().copied().collect(),
        spells: Vec::new(),
        banner: None,
        portrait: None,
        preset: false,
    }
}

fn rules() -> Rules {
    shipped().rules
}

/// A game on the shipped content.
fn new_game(seed: u64) -> Table {
    let mut w = Table::empty(seed);
    w.set_content(shipped());
    w
}

fn myrran(b: &WizardBuild) -> bool {
    b.retorts.contains(&Retort::new(9) /* myrran */)
}

/// The rules every finished build keeps, whatever the rolls were.
fn assert_sound(b: &WizardBuild, picks: u8) {
    assert!(
        b.picks_spent(&rules()) <= picks,
        "{b:?} spends over {picks} picks"
    );
    assert!(
        b.retorts.len() <= rules().config.wizard.max_retorts,
        "{b:?} has too many retorts"
    );
    assert!(
        b.books.values().all(|&n| n <= MAX_BOOKS),
        "{b:?} has too many books in a realm"
    );
    assert!(book_total(b) <= 12, "{b:?} has too many books");
    for &r in &b.retorts {
        assert!(
            retort_available(&rules(), r, &b.books),
            "{b:?} holds {r:?} unlawfully"
        );
    }
}

fn wizard_def(num: u16, id: &str, books: &[(Realm, u8)], retorts: &[Retort]) -> WizardDef {
    WizardDef {
        num,
        id: id.into(),
        help: 0,
        gender: Default::default(),
        books: books.to_vec(),
        retorts: retorts.to_vec(),
        without_heroes: None,
    }
}

fn settings(opponents: u8, picks: u8) -> GameSettings {
    let mut s =
        GameSettings::for_difficulty(&f4x_def::testdir::shipped().settings, 2 /* Average */);
    s.basic.opponents = opponents;
    s.wizards.picks.ai = picks;
    // Each test switches on the one wizard rule it is about.
    s.ai.wizards = AiWizardSettings {
        way: Default::default(),
        randomise: false,
        consolidate_percent: 0,
        erasure_dice: (0, 0),
        myrran_rule: false,
        guaranteed_summoning_spell: false,
    };
    s
}

fn plain(_: usize) -> WizardBuild {
    build(&[(Realm::Life, 3), (Realm::Nature, 2)], &[])
}

#[test]
fn the_myrran_share_follows_the_planes_limits() {
    assert_eq!(myrran_range(1), (0, 1));
    assert_eq!(myrran_range(2), (0, 1));
    assert_eq!(myrran_range(4), (1, 2));
    assert_eq!(myrran_range(7), (3, 4));
    assert_eq!(myrran_range(8), (3, 4));
}

#[test]
fn too_few_myrran_wizards_are_made_by_giving_up_three_books() {
    for seed in SEEDS {
        let mut w = new_game(seed);
        let before = build(
            &[(Realm::Life, 2), (Realm::Nature, 2), (Realm::Sorcery, 2)],
            &[],
        );
        let mut builds = vec![before.clone(); 6];
        balance_planes(&mut w.world, &mut builds, false, 6, PICKS, true, &mut w.rng);
        let made: Vec<&WizardBuild> = builds.iter().filter(|b| myrran(b)).collect();
        let (least, most) = myrran_range(6);
        assert!(
            (least..=most).contains(&made.len()),
            "seed {seed}: {} Myrran of 6",
            made.len()
        );
        for b in made {
            assert_eq!(book_total(b), book_total(&before) - 3, "seed {seed}");
        }
    }
}

#[test]
fn a_wizard_with_one_book_left_gives_up_no_more() {
    for seed in SEEDS {
        let mut w = new_game(seed);
        let mut builds = vec![build(&[(Realm::Life, 2)], &[]); 2];
        balance_planes(&mut w.world, &mut builds, false, 4, PICKS, true, &mut w.rng);
        assert!(
            builds.iter().filter(|b| myrran(b)).count() >= 1,
            "seed {seed}"
        );
        assert!(builds.iter().all(|b| book_total(b) >= 1), "seed {seed}");
    }
}

#[test]
fn the_human_myrran_wizard_counts_toward_the_share() {
    for seed in SEEDS {
        let mut w = new_game(seed);
        let mut builds = vec![build(&[(Realm::Life, 5)], &[]); 3];
        balance_planes(&mut w.world, &mut builds, true, 4, PICKS, true, &mut w.rng);
        // One of four is already the human: nothing is lacking.
        assert!(builds.iter().all(|b| !myrran(b)), "seed {seed}");
        assert!(builds.iter().all(|b| book_total(b) == 5), "seed {seed}");
    }
}

#[test]
fn too_many_myrran_wizards_are_made_ordinary_and_refilled() {
    for seed in SEEDS {
        let mut w = new_game(seed);
        let mut builds = vec![build(&[(Realm::Nature, 1)], &[Retort::new(9) /* myrran */]); 4];
        balance_planes(&mut w.world, &mut builds, false, 4, PICKS, true, &mut w.rng);
        let (_, most) = myrran_range(4);
        assert_eq!(
            builds.iter().filter(|b| myrran(b)).count(),
            most,
            "seed {seed}"
        );
        for b in builds.iter().filter(|b| !myrran(b)) {
            assert_sound(b, PICKS);
            assert!(
                b.picks_spent(&rules()) > 1,
                "seed {seed}: not refilled: {b:?}"
            );
        }
    }
}

#[test]
fn the_refill_spends_the_picks_without_breaking_a_rule() {
    let mut spent = BTreeSet::new();
    for seed in SEEDS {
        let mut w = new_game(seed);
        let mut b = build(&[], &[]);
        refill(&mut w.world, &mut b, PICKS, true, &mut w.rng);
        assert_sound(&b, PICKS);
        assert!(!myrran(&b), "seed {seed}: the refill picked Myrran");
        assert!(
            b.books_in(Realm::Life) == 0 || b.books_in(Realm::Death) == 0,
            "seed {seed}: opposed realms in {b:?}"
        );
        spent.insert(b.picks_spent(&rules()));
    }
    // Most fill the budget; the odd wizard may be left a pick short when no roll fitted.
    assert!(
        spent.contains(&PICKS),
        "no seed filled the budget: {spent:?}"
    );
}

#[test]
fn the_refill_leaves_a_full_build_alone() {
    let mut w = new_game(3);
    let mut b = build(&[(Realm::Life, 5), (Realm::Nature, 6)], &[]);
    let before = b.clone();
    refill(&mut w.world, &mut b, PICKS, true, &mut w.rng);
    assert_eq!(b, before);
}

#[test]
fn the_same_seed_makes_the_same_wizard() {
    let make_one = |seed| {
        let mut w = new_game(seed);
        let mut b = build(&[], &[]);
        refill(&mut w.world, &mut b, PICKS, true, &mut w.rng);
        b
    };
    assert_eq!(make_one(7), make_one(7));
    let all: BTreeSet<String> = SEEDS.map(|s| format!("{:?}", make_one(s))).collect();
    assert!(
        all.len() > 10,
        "the seeds make hardly any different wizards"
    );
}

#[test]
fn without_the_ban_the_refill_gives_life_and_death_to_one_wizard() {
    let both = |ban: bool| {
        SEEDS.into_iter().any(|seed| {
            let mut w = new_game(seed);
            let mut b = build(&[], &[]);
            refill(&mut w.world, &mut b, PICKS, ban, &mut w.rng);
            b.books_in(Realm::Life) > 0 && b.books_in(Realm::Death) > 0
        })
    };
    assert!(!both(true), "the ban lets both realms through");
    assert!(both(false), "no seed drew both realms with the ban off");
}

#[test]
fn books_stop_at_the_limit_and_at_an_opposed_realm() {
    let mut b = build(&[(Realm::Life, 9)], &[]);
    add_books(&mut b, Realm::Life, 4, Some(Realm::Death), MAX_BOOKS);
    assert_eq!(b.books_in(Realm::Life), MAX_BOOKS);
    add_books(&mut b, Realm::Life, 1, Some(Realm::Death), MAX_BOOKS);
    assert_eq!(b.books_in(Realm::Life), MAX_BOOKS);

    let mut b = build(&[(Realm::Life, 2)], &[]);
    add_books(&mut b, Realm::Death, 3, Some(Realm::Life), MAX_BOOKS);
    assert_eq!(b.books_in(Realm::Death), 0);
    add_books(&mut b, Realm::Nature, 3, None, MAX_BOOKS);
    assert_eq!(b.books_in(Realm::Nature), 3);
}

#[test]
fn a_retort_needs_its_books_and_its_picks() {
    for seed in SEEDS {
        let mut w = new_game(seed);
        // No books: no mastery can come, and only picks for a one-pick retort remain.
        let mut b = build(&[(Realm::Life, 1)], &[]);
        for _ in 0..200 {
            add_retort(&mut w.world, &mut b, 3, &mut w.rng);
        }
        assert_sound(&b, 3);
        assert!(!myrran(&b), "seed {seed}");
        assert!(
            b.retorts
                .iter()
                .all(|&r| r != Retort::new(6) /* divine_power */ && r != Retort::new(3) /* nature_mastery */),
            "seed {seed}: {b:?}"
        );
    }
}

#[test]
fn a_mastery_comes_from_a_realm_of_four_books() {
    let mut got: BTreeSet<Retort> = BTreeSet::new();
    for seed in SEEDS {
        let mut w = new_game(seed);
        let mut b = build(&[(Realm::Nature, 4), (Realm::Chaos, 1)], &[]);
        for _ in 0..300 {
            add_retort(&mut w.world, &mut b, PICKS, &mut w.rng);
        }
        assert_sound(&b, PICKS);
        got.extend(
            b.retorts
                .iter()
                .copied()
                .filter(|&r| r == Retort::new(3) /* nature_mastery */ || r == Retort::new(2) /* chaos_mastery */),
        );
    }
    assert!(got.contains(&Retort::new(3) /* nature_mastery */));
    assert!(
        !got.contains(&Retort::new(2) /* chaos_mastery */),
        "chaos has one book"
    );
}

#[test]
fn the_ready_made_wizards_are_drawn_once_each() {
    let defs = vec![
        wizard_def(1, "a", &[(Realm::Life, 5)], &[]),
        wizard_def(2, "b", &[(Realm::Nature, 5)], &[]),
        wizard_def(3, "c", &[(Realm::Chaos, 5)], &[]),
    ];
    for seed in SEEDS {
        let mut w = new_game(seed);
        let mut taken = vec![1 /* a */];
        let builds = make(
            &mut w.world,
            &defs,
            &settings(2, 5),
            &mut taken,
            2,
            false,
            &plain,
            &mut w.rng,
        );
        assert_eq!(builds.len(), 2);
        assert!(builds.iter().all(|b| b.preset));
        let set: BTreeSet<&u16> = taken.iter().collect();
        assert_eq!(taken.len(), 3, "seed {seed}: {taken:?}");
        assert_eq!(set.len(), 3, "seed {seed}: a wizard was drawn twice");
        // Each is shown with the picture of its own number.
        let shown: BTreeSet<Option<u8>> = builds.iter().map(|b| b.portrait).collect();
        assert_eq!(shown, BTreeSet::from([Some(2), Some(3)]), "seed {seed}");
    }
}

#[test]
fn without_ready_made_wizards_the_fallback_builds_them() {
    let mut w = new_game(4);
    let defs: Vec<WizardDef> = Vec::new();
    let mut taken = Vec::new();
    // The human wizard is the Myrran one the planes lack, so nothing is changed.
    let builds = make(
        &mut w.world,
        &defs,
        &settings(2, 5),
        &mut taken,
        2,
        true,
        &plain,
        &mut w.rng,
    );
    assert_eq!(builds.len(), 2);
    assert!(taken.is_empty());
    for b in &builds {
        assert_eq!(b.books_in(Realm::Life), 3);
        assert_eq!(b.books_in(Realm::Nature), 2);
        assert!(b.preset, "they are marked as made by the same path");
    }
}

#[test]
fn the_same_seed_draws_the_same_wizards() {
    let defs: Vec<WizardDef> = (1..=6)
        .map(|n| {
            wizard_def(
                n,
                &format!("w{n}"),
                &[(Realm::Life, 2)],
                &[Retort::new(0) /* alchemy */],
            )
        })
        .collect();
    let run = |seed| {
        let mut w = new_game(seed);
        let mut s = settings(4, PICKS);
        s.ai.wizards.consolidate_percent = 50;
        s.ai.wizards.erasure_dice = (2, 3);
        make(
            &mut w.world,
            &defs,
            &s,
            &mut Vec::new(),
            4,
            false,
            &plain,
            &mut w.rng,
        )
    };
    assert_eq!(run(11), run(11));
    assert_ne!(run(11), run(12));
}

#[test]
fn opposed_realms_are_merged_into_one() {
    for seed in SEEDS {
        let mut w = new_game(seed);
        let defs = vec![wizard_def(
            1,
            "a",
            &[(Realm::Life, 3), (Realm::Chaos, 2)],
            &[],
        )];
        let mut s = settings(1, 5);
        s.ai.wizards.consolidate_percent = 100;
        let builds = make(
            &mut w.world,
            &defs,
            &s,
            &mut Vec::new(),
            1,
            false,
            &plain,
            &mut w.rng,
        );
        let b = &builds[0];
        // Five picks are spent, so the refill adds nothing.
        assert_eq!(b.books.len(), 1, "seed {seed}: {b:?}");
        assert_eq!(book_total(b), 5, "seed {seed}: {b:?}");
    }
}

#[test]
fn realms_the_content_does_not_pair_are_never_merged() {
    // Nature and chaos are not a pair in `mergeable_realms`.
    for seed in SEEDS {
        let mut w = new_game(seed);
        let defs = vec![wizard_def(
            1,
            "a",
            &[(Realm::Nature, 3), (Realm::Chaos, 2)],
            &[],
        )];
        let mut s = settings(1, 5);
        s.ai.wizards.consolidate_percent = 100;
        let builds = make(
            &mut w.world,
            &defs,
            &s,
            &mut Vec::new(),
            1,
            false,
            &plain,
            &mut w.rng,
        );
        let b = &builds[0];
        assert_eq!(b.books.len(), 2, "seed {seed}: {b:?}");
    }
}

#[test]
fn no_merge_happens_at_zero_percent() {
    for seed in SEEDS {
        let mut w = new_game(seed);
        let defs = vec![wizard_def(
            1,
            "a",
            &[(Realm::Life, 3), (Realm::Chaos, 2)],
            &[],
        )];
        let builds = make(
            &mut w.world,
            &defs,
            &settings(1, 5),
            &mut Vec::new(),
            1,
            false,
            &plain,
            &mut w.rng,
        );
        assert_eq!(builds[0].books.len(), 2, "seed {seed}");
    }
}

#[test]
fn the_erasure_dice_take_books_but_never_the_last_of_a_realm() {
    let def = wizard_def(
        1,
        "a",
        &[(Realm::Life, 4), (Realm::Nature, 4)],
        &[
            Retort::new(0), /* alchemy */
            Retort::new(1), /* warlord */
        ],
    );
    let mut lost_books = false;
    let mut lost_retorts = false;
    for seed in SEEDS {
        let mut w = new_game(seed);
        let defs = vec![def.clone()];
        // No picks to fill up, so the refill adds nothing back.
        let mut s = settings(1, 0);
        s.ai.wizards.erasure_dice = (3, 6);
        let builds = make(
            &mut w.world,
            &defs,
            &s,
            &mut Vec::new(),
            1,
            false,
            &plain,
            &mut w.rng,
        );
        let b = &builds[0];
        assert!(
            b.books_in(Realm::Life) >= 1 && b.books_in(Realm::Life) <= 4,
            "seed {seed}: {b:?}"
        );
        assert!(
            b.books_in(Realm::Nature) >= 1 && b.books_in(Realm::Nature) <= 4,
            "seed {seed}: {b:?}"
        );
        assert!(
            b.retorts.is_empty() || b.retorts.len() == 2,
            "seed {seed}: {b:?}"
        );
        lost_books |= book_total(b) < 8;
        lost_retorts |= b.retorts.is_empty();
    }
    assert!(lost_books, "no seed lost a book");
    assert!(lost_retorts, "no seed lost its retorts");
}

#[test]
fn the_myrran_rule_keeps_the_share_within_the_planes() {
    let mut defs = Vec::new();
    for n in 1..=3 {
        defs.push(wizard_def(
            n,
            &format!("m{n}"),
            &[(Realm::Life, 3)],
            &[Retort::new(9) /* myrran */],
        ));
    }
    for n in 4..=6 {
        defs.push(wizard_def(n, &format!("o{n}"), &[(Realm::Life, 3)], &[]));
    }
    for seed in SEEDS {
        let mut w = new_game(seed);
        let mut s = settings(3, PICKS);
        s.ai.wizards.myrran_rule = true;
        let builds = make(
            &mut w.world,
            &defs,
            &s,
            &mut Vec::new(),
            3,
            false,
            &plain,
            &mut w.rng,
        );
        let (least, most) = myrran_range(4);
        let n = builds.iter().filter(|b| myrran(b)).count();
        // The human is not Myrran, so only the three computer wizards count.
        assert!((least..=most).contains(&n), "seed {seed}: {n} Myrran");
        for b in &builds {
            assert_sound(b, PICKS);
        }
    }
}

#[test]
fn the_lottery_will_not_give_a_retort_its_veto_holds_against_and_gives_it_otherwise() {
    let w = new_game(1);
    let sw = &w.world.content().rules.config.scratch_wizards;
    let maker = scratch::Maker {
        world: &w.world,
        rules: sw,
        picks: PICKS,
        cap: 11,
        total: 12,
        ban: true,
        heroes: true,
    };
    let books_vetoes: Vec<_> = sw
        .vetoes
        .iter()
        .filter(|v| v.holding.is_empty() && v.fewer_realms_than == 0 && !v.books.is_empty())
        .collect();
    assert!(!books_vetoes.is_empty(), "the content has a veto on books");
    for v in books_vetoes {
        let enough: Vec<(Realm, u8)> = v.books.clone();
        assert!(maker.vetoed(&build(&enough, &[]), v.retort), "{v:?}");
        // One book short in a realm the veto asks for lifts it.
        let (realm, n) = v.books[0];
        let short: Vec<(Realm, u8)> = v
            .books
            .iter()
            .map(|&(r, k)| (r, if r == realm { n - 1 } else { k }))
            .filter(|&(_, k)| k > 0)
            .collect();
        assert!(!maker.vetoed(&build(&short, &[]), v.retort), "{v:?}");
        // Another retort is no concern of it.
        let other = sw.lottery.iter().copied().find(|&r| r != v.retort).unwrap();
        assert!(
            sw.vetoes.iter().filter(|x| x.retort == other).count() == 0
                || !maker.vetoed(&build(&[], &[]), other)
        );
    }
}
