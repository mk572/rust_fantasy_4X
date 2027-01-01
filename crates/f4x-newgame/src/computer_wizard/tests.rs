use super::*;
use f4x_core::rules::Realm;
use f4x_core::rules::Rules;
use f4x_core::rules::WizardDef;
use f4x_core::world::setting::AiWizardSettings;
use f4x_core::world::testutil::Table;
use std::collections::BTreeSet;

fn shipped() -> std::sync::Arc<f4x_def::content::Content> {
    f4x_def::testdir::shipped().clone()
}

fn one(myrran: bool) -> Humans {
    Humans {
        count: 1,
        myrrans: usize::from(myrran),
    }
}

const SEEDS: std::ops::Range<u64> = 1..60;

fn wizard_settings() -> f4x_core::world::setting::WizardSettings {
    f4x_core::world::setting::GameSettings::default().wizards
}

fn picks() -> u8 {
    wizard_settings().picks.ai
}

fn most_books() -> u8 {
    wizard_settings().max_books_per_realm
}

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

fn rules() -> &'static Rules {
    &f4x_def::testdir::shipped().rules
}

fn new_game(seed: u64) -> Table {
    let mut w = Table::empty(seed);
    w.set_content(shipped());
    w
}

fn myrran(b: &WizardBuild) -> bool {
    b.retorts.contains(&Retort::new(9 /* myrran */))
}

fn assert_sound(b: &WizardBuild, picks: u8) {
    assert!(
        b.picks_spent(rules()) <= picks,
        "{b:?} spends over {picks} picks"
    );
    assert!(
        b.retorts.len() <= rules().config.wizard.max_retorts,
        "{b:?} has too many retorts"
    );
    assert!(
        b.books.values().all(|&n| n <= most_books()),
        "{b:?} has too many books in a realm"
    );
    assert!(
        book_total(b) <= wizard_settings().max_books_total,
        "{b:?} has too many books"
    );
    for &r in &b.retorts {
        assert!(
            retort_available(rules(), r, &b.books),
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
        balance_planes(
            &mut w.world,
            &mut builds,
            one(false),
            6,
            picks(),
            true,
            &mut w.rng,
        );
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
        balance_planes(
            &mut w.world,
            &mut builds,
            one(false),
            4,
            picks(),
            true,
            &mut w.rng,
        );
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
        balance_planes(
            &mut w.world,
            &mut builds,
            one(true),
            4,
            picks(),
            true,
            &mut w.rng,
        );
        assert!(builds.iter().all(|b| !myrran(b)), "seed {seed}");
        assert!(builds.iter().all(|b| book_total(b) == 5), "seed {seed}");
    }
}

#[test]
fn each_myrran_among_several_humans_counts_toward_the_share() {
    let (least, most) = myrran_range(6);
    for seed in SEEDS {
        for myrrans in 0..=3 {
            let mut w = new_game(seed);
            let mut builds = vec![build(&[(Realm::Life, 5)], &[]); 3];
            let humans = Humans { count: 3, myrrans };
            balance_planes(
                &mut w.world,
                &mut builds,
                humans,
                6,
                picks(),
                true,
                &mut w.rng,
            );
            let all = myrrans + builds.iter().filter(|b| myrran(b)).count();
            assert!(
                (least..=most).contains(&all),
                "seed {seed}: {all} Myrran of 6"
            );
        }
    }
}

#[test]
fn too_many_myrran_wizards_are_made_ordinary_and_refilled() {
    for seed in SEEDS {
        let mut w = new_game(seed);
        let mut builds = vec![build(&[(Realm::Nature, 1)], &[Retort::new(9 /* myrran */)]); 4];
        balance_planes(
            &mut w.world,
            &mut builds,
            one(false),
            4,
            picks(),
            true,
            &mut w.rng,
        );
        let (_, most) = myrran_range(4);
        assert_eq!(
            builds.iter().filter(|b| myrran(b)).count(),
            most,
            "seed {seed}"
        );
        for b in builds.iter().filter(|b| !myrran(b)) {
            assert_sound(b, picks());
            assert!(
                b.picks_spent(rules()) > 1,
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
        refill(&mut w.world, &mut b, picks(), true, &mut w.rng);
        assert_sound(&b, picks());
        assert!(!myrran(&b), "seed {seed}: the refill picked Myrran");
        assert!(
            b.books_in(Realm::Life) == 0 || b.books_in(Realm::Death) == 0,
            "seed {seed}: opposed realms in {b:?}"
        );
        spent.insert(b.picks_spent(rules()));
    }
    assert!(
        spent.contains(&picks()),
        "no seed filled the budget: {spent:?}"
    );
}

#[test]
fn the_refill_leaves_a_full_build_alone() {
    let mut w = new_game(3);
    let mut b = build(&[(Realm::Life, 5), (Realm::Nature, 6)], &[]);
    let before = b.clone();
    refill(&mut w.world, &mut b, picks(), true, &mut w.rng);
    assert_eq!(b, before);
}

#[test]
fn the_same_seed_makes_the_same_wizard() {
    let make_one = |seed| {
        let mut w = new_game(seed);
        let mut b = build(&[], &[]);
        refill(&mut w.world, &mut b, picks(), true, &mut w.rng);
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
            refill(&mut w.world, &mut b, picks(), ban, &mut w.rng);
            b.books_in(Realm::Life) > 0 && b.books_in(Realm::Death) > 0
        })
    };
    assert!(!both(true), "the ban lets both realms through");
    assert!(both(false), "no seed drew both realms with the ban off");
}

#[test]
fn books_stop_at_the_limit_and_at_an_opposed_realm() {
    let mut b = build(&[(Realm::Life, 9)], &[]);
    add_books(&mut b, Realm::Life, 4, Some(Realm::Death), most_books());
    assert_eq!(b.books_in(Realm::Life), most_books());
    add_books(&mut b, Realm::Life, 1, Some(Realm::Death), most_books());
    assert_eq!(b.books_in(Realm::Life), most_books());

    let mut b = build(&[(Realm::Life, 2)], &[]);
    add_books(&mut b, Realm::Death, 3, Some(Realm::Life), most_books());
    assert_eq!(b.books_in(Realm::Death), 0);
    add_books(&mut b, Realm::Nature, 3, None, most_books());
    assert_eq!(b.books_in(Realm::Nature), 3);
}

fn masteries(w: &Table, b: &WizardBuild) -> Vec<Realm> {
    let retorts = &w.world.content().rules.retorts;
    let held = b.retorts.iter();
    held.filter_map(|&r| retorts.get(r).mastery).collect()
}

#[test]
fn a_retort_needs_its_books_and_its_picks() {
    for seed in SEEDS {
        let mut w = new_game(seed);
        let mut b = build(&[(Realm::Life, 1)], &[]);
        for _ in 0..200 {
            add_retort(&mut w.world, &mut b, 3, &mut w.rng);
        }
        assert_sound(&b, 3);
        assert!(!myrran(&b), "seed {seed}");
        assert!(masteries(&w, &b).is_empty(), "seed {seed}: {b:?}");
    }
}

#[test]
fn a_mastery_comes_from_a_realm_of_four_books() {
    let mut got: BTreeSet<Realm> = BTreeSet::new();
    for seed in SEEDS {
        let mut w = new_game(seed);
        let mut b = build(&[(Realm::Nature, 4), (Realm::Chaos, 1)], &[]);
        for _ in 0..300 {
            add_retort(&mut w.world, &mut b, picks(), &mut w.rng);
        }
        assert_sound(&b, picks());
        got.extend(masteries(&w, &b));
    }
    assert_eq!(got, BTreeSet::from([Realm::Nature]));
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
        let mut taken = vec![1];
        let builds = make(
            &mut w.world,
            &defs,
            &settings(2, 5),
            &mut taken,
            2,
            one(false),
            &plain,
            &mut w.rng,
        );
        assert_eq!(builds.len(), 2);
        assert!(builds.iter().all(|b| b.preset));
        let set: BTreeSet<&u16> = taken.iter().collect();
        assert_eq!(taken.len(), 3, "seed {seed}: {taken:?}");
        assert_eq!(set.len(), 3, "seed {seed}: a wizard was drawn twice");
        let shown: BTreeSet<Option<u8>> = builds.iter().map(|b| b.portrait).collect();
        assert_eq!(shown, BTreeSet::from([Some(2), Some(3)]), "seed {seed}");
    }
}

#[test]
fn without_ready_made_wizards_the_fallback_builds_them() {
    let mut w = new_game(4);
    let defs: Vec<WizardDef> = Vec::new();
    let mut taken = Vec::new();
    let builds = make(
        &mut w.world,
        &defs,
        &settings(2, 5),
        &mut taken,
        2,
        one(true),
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
                &[Retort::new(0 /* alchemy */)],
            )
        })
        .collect();
    let run = |seed| {
        let mut w = new_game(seed);
        let mut s = settings(4, picks());
        s.ai.wizards.consolidate_percent = 50;
        s.ai.wizards.erasure_dice = (2, 3);
        make(
            &mut w.world,
            &defs,
            &s,
            &mut Vec::new(),
            4,
            one(false),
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
            one(false),
            &plain,
            &mut w.rng,
        );
        let b = &builds[0];
        assert_eq!(b.books.len(), 1, "seed {seed}: {b:?}");
        assert_eq!(book_total(b), 5, "seed {seed}: {b:?}");
    }
}

#[test]
fn realms_the_content_does_not_pair_are_never_merged() {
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
            one(false),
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
            one(false),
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
        &[Retort::new(0 /* alchemy */), Retort::new(1 /* warlord */)],
    );
    let mut lost_books = false;
    let mut lost_retorts = false;
    for seed in SEEDS {
        let mut w = new_game(seed);
        let defs = vec![def.clone()];
        let mut s = settings(1, 0);
        s.ai.wizards.erasure_dice = (3, 6);
        let builds = make(
            &mut w.world,
            &defs,
            &s,
            &mut Vec::new(),
            1,
            one(false),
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
            &[Retort::new(9 /* myrran */)],
        ));
    }
    for n in 4..=6 {
        defs.push(wizard_def(n, &format!("o{n}"), &[(Realm::Life, 3)], &[]));
    }
    for seed in SEEDS {
        let mut w = new_game(seed);
        let mut s = settings(3, picks());
        s.ai.wizards.myrran_rule = true;
        let builds = make(
            &mut w.world,
            &defs,
            &s,
            &mut Vec::new(),
            3,
            one(false),
            &plain,
            &mut w.rng,
        );
        let (least, most) = myrran_range(4);
        let n = builds.iter().filter(|b| myrran(b)).count();
        assert!((least..=most).contains(&n), "seed {seed}: {n} Myrran");
        for b in &builds {
            assert_sound(b, picks());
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
        picks: picks(),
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
        let (realm, n) = v.books[0];
        let short: Vec<(Realm, u8)> = v
            .books
            .iter()
            .map(|&(r, k)| (r, if r == realm { n - 1 } else { k }))
            .filter(|&(_, k)| k > 0)
            .collect();
        assert!(!maker.vetoed(&build(&short, &[]), v.retort), "{v:?}");
        let other = sw.lottery.iter().copied().find(|&r| r != v.retort).unwrap();
        assert!(
            sw.vetoes.iter().filter(|x| x.retort == other).count() == 0
                || !maker.vetoed(&build(&[], &[]), other)
        );
    }
}

#[test]
fn the_last_look_at_a_wizard_from_nothing_trades_books_for_retorts_and_refuses_some() {
    let mut w = Table::empty(1);
    w.set_content(f4x_def::testdir::modded("warlord"));
    let content = w.world.content().clone();
    let sw = &content.rules.config.scratch_wizards;
    let finish = sw.finish.as_ref().expect("Warlord takes a last look");
    let maker = scratch::Maker {
        world: &w.world,
        rules: sw,
        picks: picks(),
        cap: u8::MAX,
        total: u8::MAX,
        ban: false,
        heroes: true,
    };
    let rng = &mut w.rng;
    for &(retort, realm) in &finish.never_focused {
        let mut b = build(&[(realm, 4)], &[retort]);
        assert!(!maker.finished(&mut b, finish, &[realm], rng));
        let other = sw
            .focused
            .options
            .iter()
            .find(|o| !o.realms.contains(&realm));
        let other = other.expect("another realm").realms[0];
        let mut b = build(&[(other, 4)], &[retort]);
        assert!(maker.finished(&mut b, finish, &[other], rng));
    }
    let f = finish
        .focused_retort
        .as_ref()
        .expect("a retort of one realm");
    let realm = sw.focused.options[0].realms[0];
    let other = sw.focused.options[1].realms[0];
    for (books, gets) in [(f.books_over + 1, true), (f.books_over, false)] {
        let mut b = build(&[(realm, books)], &[]);
        assert!(maker.finished(&mut b, finish, &[realm], rng));
        assert_eq!(b.retorts.contains(&f.retort), gets, "{books} books");
        assert_eq!(b.books_in(realm), books - u8::from(gets));
    }
    let mut b = build(&[(realm, 4), (other, f.other_books + 1)], &[f.retort]);
    assert!(!maker.finished(&mut b, finish, &[realm], rng));
    let mut b = build(&[(realm, 4), (other, 4)], &[f.retort]);
    assert!(!maker.finished(&mut b, finish, &[realm, other], rng));

    let m = finish
        .many_realms
        .as_ref()
        .expect("a retort of many realms");
    let realms: Vec<Realm> = sw.focused.options.iter().map(|o| o.realms[0]).collect();
    let held = usize::from(m.realms);
    let (mut got, mut not) = (false, false);
    for _ in 0..200 {
        let mut books: Vec<(Realm, u8)> = realms[..held].iter().map(|&r| (r, 1)).collect();
        books[1].1 = 3;
        let mut b = build(&books, &[]);
        assert!(maker.finished(&mut b, finish, &realms[..2], rng));
        let has = b.retorts.contains(&m.retort);
        assert_eq!(b.books_in(realms[1]), 3 - u8::from(has));
        got |= has;
        not |= !has;
        let mut b = build(&books[..held - 1], &[]);
        assert!(maker.finished(&mut b, finish, &realms[..2], rng));
        assert!(!b.retorts.contains(&m.retort));
    }
    assert!(got && not);
}
