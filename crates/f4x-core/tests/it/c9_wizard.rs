//! Class 9, the wizard: the making of a wizard, what is researched and learned, the split of the power base, what
//! the retorts do.

use std::collections::{BTreeMap, BTreeSet};

use crate::support::{content, state, worlds};
use f4x_core::item::crafting::CRAFT_ITEM;
use f4x_core::player::view::PlayerView;
use f4x_core::player::PlayerId;
use f4x_core::rules::effects::{Condition, Effect, SpellTag};
use f4x_core::rules::{Rarity, Realm, SpellDef, SpellId, Stat, BOOK_REALMS};
use f4x_core::wizard::magic::{spells_of, MagicError, Retort};
use f4x_core::wizard::{BuildError, WizardBuild, PICKS};
use f4x_core::world::rng::GameRng;
use f4x_core::world::setting::SpellLibraryDef;
use f4x_core::world::testutil::Table;
use f4x_core::world::{Command, Event, Rejection, World};
use f4x_def::half_int::HalfInt;

fn wizards(w: &World) -> Vec<PlayerId> {
    w.player_ids()
        .into_iter()
        .filter(|&p| !w.is_neutral_player(p) && w.wizard(p).is_some())
        .collect()
}

fn magic_refusal(events: &[Event]) -> Option<MagicError> {
    events.iter().find_map(|e| match e {
        Event::Rejected(Rejection::Magic(m)) => Some(*m),
        _ => None,
    })
}

fn split(w: &World, p: PlayerId) -> (u8, u8, u8) {
    let s = w.wizard(p).expect("a wizard").power_split();
    (s.mana, s.research, s.skill)
}

#[test]
fn the_power_split_must_add_up_to_a_hundred_and_a_refusal_keeps_the_old_split() {
    for (name, mut w) in worlds().into_iter().step_by(2) {
        for p in wizards(&w) {
            let set = |w: &mut Table, m, r, s| {
                magic_refusal(&w.apply(Command::SetPowerSplit {
                    player: p,
                    mana: m,
                    research: r,
                    skill: s,
                }))
            };
            assert_eq!(set(&mut w, 10, 20, 70), None, "{name}");
            assert_eq!(split(&w, p), (10, 20, 70), "{name}");
            for (m, r, s) in [
                (0, 0, 0),
                (50, 50, 50),
                (99, 0, 0),
                (100, 1, 0),
                (255, 255, 255),
            ] {
                assert_eq!(
                    set(&mut w, m, r, s),
                    Some(MagicError::BadSplit),
                    "{name}: {m}+{r}+{s}"
                );
                assert_eq!(split(&w, p), (10, 20, 70), "{name}: {m}+{r}+{s} changed it");
            }
            assert_eq!(set(&mut w, 0, 100, 0), None, "{name}: all in one");
            assert_eq!(split(&w, p), (0, 100, 0), "{name}");
        }
    }
}

#[test]
fn research_takes_a_spell_on_offer_once_and_costs_what_the_rules_list() {
    for (name, mut w) in worlds().into_iter().step_by(2) {
        for p in wizards(&w) {
            let wizard = w.wizard(p).expect("a wizard");
            assert!(
                wizard.researching().is_none(),
                "{name}: a new wizard researches nothing"
            );
            let offer = wizard.candidates();
            assert!(!offer.is_empty(), "{name}: nothing on offer");
            let known = wizard.known();
            for s in &offer {
                assert!(!known.contains(s), "{name}: a known spell is on offer");
                assert!(
                    wizard.can_research(*s),
                    "{name}: not researchable but on offer"
                );
            }
            // A spell that is not on offer is refused, one that is on offer is taken.
            let off = (0..w.content().rules.spells.defs().len())
                .map(|i| f4x_core::rules::SpellId::new(w.content().rules.spells.defs()[i].num))
                .find(|s| !offer.contains(s))
                .expect("a spell off the offer");
            let events = w.apply(Command::SetResearch {
                player: p,
                spell: off,
            });
            assert_eq!(
                magic_refusal(&events),
                Some(MagicError::NotAvailable),
                "{name}"
            );
            assert!(w.wizard(p).expect("a wizard").researching().is_none());
            let pick = offer[0];
            let events = w.apply(Command::SetResearch {
                player: p,
                spell: pick,
            });
            assert_eq!(magic_refusal(&events), None, "{name}");
            let wizard = w.wizard(p).expect("a wizard");
            assert_eq!(wizard.researching(), Some(pick), "{name}");
            assert_eq!(
                wizard.research_remaining(),
                wizard.research_cost(&content(), pick),
                "{name}"
            );
            // One at a time, until it is learned.
            let other = offer.get(1).copied().unwrap_or(pick);
            let events = w.apply(Command::SetResearch {
                player: p,
                spell: other,
            });
            assert_eq!(
                magic_refusal(&events),
                Some(MagicError::AlreadyResearching),
                "{name}"
            );
            assert_eq!(w.wizard(p).expect("a wizard").researching(), Some(pick));
        }
    }
}

#[test]
fn research_with_the_cost_nearly_paid_learns_the_spell_in_the_turn_and_frees_the_choice() {
    for (name, mut w) in worlds().into_iter().step_by(2) {
        let p = wizards(&w)[0];
        w.apply(Command::SetPowerSplit {
            player: p,
            mana: 0,
            research: 100,
            skill: 0,
        });
        let pick = w.wizard(p).expect("a wizard").candidates()[0];
        w.apply(Command::SetResearch {
            player: p,
            spell: pick,
        });
        // Nearly done: one point is left.
        let mut snap = w.snapshot();
        let save = snap
            .wizards
            .iter_mut()
            .find(|s| s.player == p.0)
            .expect("a save");
        save.research_remaining = 1;
        let dice = GameRng::resume(w.seed(), w.draws());
        w = Table::new(snap.restore(content()).expect("restores"), dice);
        assert!(!w.wizard(p).expect("a wizard").knows(pick));
        // The points come in at the turn's end, the spell is learned at the next one's start.
        w.end_player_turn(p);
        w.start_player_turn(p, 2);
        let wizard = w.wizard(p).expect("a wizard");
        assert!(wizard.knows(pick), "{name}: not learned after a turn");
        assert!(
            wizard.researching().is_none(),
            "{name}: still researching it"
        );
        assert!(
            !wizard.candidates().contains(&pick),
            "{name}: a known spell is still on offer"
        );
        assert!(
            !wizard.candidates().is_empty(),
            "{name}: the offer was not refilled"
        );
    }
}

#[test]
fn a_known_spell_cannot_be_researched_and_the_neutral_player_researches_nothing() {
    for (name, mut w) in worlds().into_iter().step_by(2) {
        let p = wizards(&w)[0];
        let known = w.wizard(p).expect("a wizard").known();
        let spell = *known.iter().next().expect("a known spell");
        let events = w.apply(Command::SetResearch { player: p, spell });
        assert_eq!(
            magic_refusal(&events),
            Some(MagicError::NotAvailable),
            "{name}: a known spell"
        );
        // The neutral player is no wizard.
        let neutral = w.player_ids().into_iter().find(|&q| w.is_neutral_player(q));
        if let Some(n) = neutral {
            let events = w.apply(Command::SetResearch { player: n, spell });
            assert!(
                events.iter().any(|e| matches!(e, Event::Rejected(_))),
                "{name}"
            );
        }
    }
}

/// A banished wizard is always casting the Spell of Return: when it is ended (a Spell Blast takes
/// it off the wizard), the turn's end begins it again, whoever the wizard is.
#[test]
fn a_banished_wizard_whose_return_was_ended_begins_it_again_at_the_turns_end() {
    for (name, mut w) in worlds().into_iter().step_by(2) {
        let p = wizards(&w)[0];
        let mut snap = w.snapshot();
        let save = snap
            .wizards
            .iter_mut()
            .find(|s| s.player == p.0)
            .expect("a save");
        save.banished = true;
        save.fortress = None;
        save.summon_at = None;
        save.more_circles.clear();
        let dice = GameRng::resume(w.seed(), w.draws());
        w = Table::new(snap.restore(content()).expect("restores"), dice);
        assert!(w.wizard(p).expect("a wizard").is_banished(), "{name}");
        assert!(w.wizard(p).expect("a wizard").casting().is_none(), "{name}");
        w.end_player_turn(p);
        let casting = w.wizard(p).expect("a wizard").casting();
        assert!(
            casting.is_some_and(|c| w.spell_has_hook(c.spell, "spell_of_return")),
            "{name}: not casting the Spell of Return: {casting:?}"
        );
    }
}

// ---- the making of a wizard ---------------------------------------------------------------------

/// The retort whose row gives fame at the start, with that fame.
fn famous(w: &World) -> (Retort, i32) {
    w.content()
        .rules
        .retorts
        .iter()
        .find_map(|(r, def)| {
            def.effects.iter().find_map(|e| match e.effect {
                Effect::Modify {
                    stat: Stat::StartingFame,
                    value,
                    ..
                } if def.requires.is_empty() => Some((r, value.floor())),
                _ => None,
            })
        })
        .expect("a retort that gives fame")
}

/// A build of `books` and `retorts` (not ready-made, no chosen spells).
fn build(books: &[(Realm, u8)], retorts: &[Retort]) -> WizardBuild {
    WizardBuild {
        books: books.iter().copied().filter(|&(_, n)| n > 0).collect(),
        retorts: retorts.iter().copied().collect(),
        ..WizardBuild::default()
    }
}

fn books_of(w: &World, p: PlayerId) -> BTreeMap<Realm, u8> {
    w.wizard(p).expect("a wizard").books()
}

#[test]
fn a_wizard_is_made_of_a_build_that_spends_every_pick_and_has_what_it_picked() {
    let (name, mut w) = worlds().remove(0);
    let p = wizards(&w)[0];
    let rules = w.content().rules.clone();
    let (fame_retort, fame) = famous(&w);
    let cost = rules.retorts.get(fame_retort).cost;
    let (r1, r2, r3) = (BOOK_REALMS[0], BOOK_REALMS[1], BOOK_REALMS[2]);
    let books = PICKS - cost;
    let (b1, b2) = (books.div_ceil(2), books / 2);
    let with_fame = build(&[(r1, b1), (r2, b2)], &[fame_retort]);
    let plain = build(&[(r1, b1), (r2, b2 + cost)], &[]);
    for b in [&with_fame, &plain] {
        assert_eq!(w.check_wizard_build(b), Ok(()), "{name}: {b:?}");
    }
    assert_eq!(w.create_wizard(p, &plain), Ok(()), "{name}");
    assert_eq!(books_of(&w, p), plain.books, "{name}");
    assert_eq!(w.wizard(p).expect("a wizard").fame(), 0, "{name}: no fame");
    let plain_skill = w.wizard(p).expect("a wizard").skill_points();
    assert!(plain_skill > 0, "{name}: books give casting skill");
    assert_eq!(w.create_wizard(p, &with_fame), Ok(()), "{name}");
    let made = w.wizard(p).expect("a wizard");
    assert_eq!(made.books(), with_fame.books, "{name}");
    assert_eq!(made.retorts(), with_fame.retorts, "{name}");
    assert_eq!(made.fame(), fame, "{name}: the retort's fame");
    // Fewer books, less skill.
    assert!(made.skill_points() < plain_skill, "{name}");
    // What it knows: the start of each realm it has books in, what every wizard and its retorts
    // know, and nothing else; as many of each rarity as the library's row for its books says.
    let library = &w.content().settings.spell_library;
    let given: Vec<_> = library
        .always_known
        .iter()
        .chain(library.retort_known.get(&fame_retort).into_iter().flatten())
        .copied()
        .collect();
    let known = made.known();
    for &s in &known {
        let def = rules.spells.get(s);
        assert!(
            given.contains(&s) || made.books().contains_key(&def.realm),
            "{name}: {} known",
            def.id
        );
    }
    for (&realm, &n) in &made.books() {
        let row = SpellLibraryDef::row(&library.known, n);
        let common = known
            .iter()
            .filter(|&&s| {
                let def = rules.spells.get(s);
                def.realm == realm && def.rarity == Rarity::Common && !given.contains(&s)
            })
            .count();
        let pool = spells_of(w.content(), realm, Rarity::Common).len();
        assert_eq!(
            common,
            usize::from(row.common).min(pool),
            "{name}: {realm:?}"
        );
    }
    // A chosen common spell is known; the books leave room for so many and of their realms only.
    let unchosen = spells_of(w.content(), r1, Rarity::Common)
        .into_iter()
        .find(|s| !known.contains(s))
        .expect("a common spell left to choose");
    let room = with_fame.spell_choices_of(library, r1, Rarity::Common);
    assert!(room > 0, "{name}: {b1} books choose nothing");
    let chosen = WizardBuild {
        spells: vec![unchosen],
        ..with_fame.clone()
    };
    assert_eq!(w.create_wizard(p, &chosen), Ok(()), "{name}");
    assert!(w.wizard(p).expect("a wizard").knows(unchosen), "{name}");
    let foreign = spells_of(w.content(), r3, Rarity::Common)[0];
    let too_many: Vec<SpellId> = spells_of(w.content(), r1, Rarity::Common)
        .into_iter()
        .take(room + 1)
        .collect();
    let bad = *too_many.last().expect("spells");
    for (spells, wrong) in [
        (vec![foreign], foreign),
        (vec![unchosen, unchosen], unchosen),
        (too_many, bad),
    ] {
        let b = WizardBuild {
            spells,
            ..with_fame.clone()
        };
        let before = state(&w);
        assert_eq!(
            w.create_wizard(p, &b),
            Err(BuildError::BadSpell(wrong)),
            "{name}"
        );
        assert_eq!(state(&w), before, "{name}: a refused build changes nothing");
    }
}

#[test]
fn a_build_that_breaks_the_pick_rules_is_refused_and_a_ready_made_one_is_not() {
    let (name, mut w) = worlds().remove(0);
    let p = wizards(&w)[0];
    let rules = w.content().rules.clone();
    let settings = w.settings().wizards;
    let (r1, r2) = (BOOK_REALMS[0], BOOK_REALMS[1]);
    let free: Vec<Retort> = rules
        .retorts
        .iter()
        .filter(|(_, d)| d.requires.is_empty() && !d.needs_heroes)
        .map(|(r, _)| r)
        .collect();
    let needy = rules
        .retorts
        .iter()
        .find(|(_, d)| !d.requires.is_empty())
        .map(|(r, _)| r)
        .expect("a retort that needs books");
    let first = free[0];
    let first_cost = rules.retorts.get(first).cost;
    let split = |total: u8| [(r1, total.div_ceil(2)), (r2, total / 2)];
    let over = rules.config.wizard.max_retorts + 1;
    let all: Vec<Retort> = rules.retorts.iter().map(|(r, _)| r).take(over).collect();
    assert_eq!(all.len(), over, "{name}: too few retorts in the rules");
    let per_realm = settings.max_books_per_realm;
    let total = settings.max_books_total;
    for (b, why) in [
        (
            build(&split(PICKS - 1), &[]),
            BuildError::UnspentPicks { left: 1 },
        ),
        (
            build(&split(PICKS), &[first]),
            BuildError::TooManyPicks {
                spent: PICKS + first_cost,
            },
        ),
        (build(&split(PICKS), &all), BuildError::TooManyRetorts),
        (
            build(&[(r1, 1)], &[needy]),
            BuildError::RetortNotAvailable(needy),
        ),
        (
            build(&[(r1, per_realm + 1)], &[]),
            BuildError::TooManyBooks(r1),
        ),
        (
            build(
                &[
                    (r1, per_realm.min(total)),
                    (r2, total + 1 - per_realm.min(total)),
                ],
                &[],
            ),
            BuildError::TooManyBooksInAll,
        ),
    ] {
        assert_eq!(w.check_wizard_build(&b), Err(why.clone()), "{name}: {b:?}");
        let before = state(&w);
        assert_eq!(w.create_wizard(p, &b), Err(why), "{name}");
        assert_eq!(state(&w), before, "{name}");
    }
    // Every ready-made wizard of the rules may be made, whatever it spends; one with its books cut
    // to fewer than it had must spend its picks again.
    for def in rules.wizards.defs() {
        let made = w.preset_build(def.num).expect("a ready-made wizard");
        assert!(made.preset, "{name}: {}", def.num);
        assert_eq!(w.check_wizard_build(&made), Ok(()), "{name}: {}", def.num);
        let most = made.books.values().copied().max().unwrap_or(0);
        let mut cut = made.clone();
        assert!(!cut.trim_books(most), "{name}: nothing above its most");
        assert!(cut.preset, "{name}");
        if most > 1 {
            assert!(cut.trim_books(most - 1), "{name}");
            assert!(!cut.preset, "{name}: {}", def.num);
            assert_eq!(cut.books.values().copied().max(), Some(most - 1), "{name}");
        }
    }
}

// ---- what the retorts do ------------------------------------------------------------------------

/// Whether `condition` of a retort's row holds for the spell `def`.
fn holds(condition: &Condition, def: &SpellDef) -> bool {
    match condition {
        Condition::Always => true,
        Condition::RealmIs(realm) => def.realm == *realm,
        Condition::SpellIs(SpellTag::Summoning) => def
            .effects
            .iter()
            .any(|r| matches!(r.effect, Effect::Summon { .. })),
        Condition::SpellIs(SpellTag::Crafting) => def.has_hook(CRAFT_ITEM),
        Condition::SpellIs(SpellTag::Enchantment) => {
            def.duration == f4x_def::rules::Duration::Permanent
        }
        other => panic!("a retort condition the test does not know: {other:?}"),
    }
}

/// For each retort and stat its row changes by spell: the condition and the percent.
fn by_spell(w: &World, stat: Stat) -> Vec<(Retort, Condition, i32)> {
    w.content()
        .rules
        .retorts
        .iter()
        .flat_map(|(r, def)| {
            def.effects.iter().filter_map(move |e| match e.effect {
                Effect::Modify { stat: s, value, .. } if s == stat => {
                    Some((r, e.condition.clone(), value.floor()))
                }
                _ => None,
            })
        })
        .collect()
}

#[test]
fn each_retort_cuts_the_cost_and_speeds_the_research_of_the_spells_its_row_names_and_no_other() {
    let (name, mut w) = worlds().remove(0);
    let p = wizards(&w)[0];
    for r in w.wizard(p).expect("a wizard").retorts() {
        w.cheat_set_retort(p, r, false);
    }
    let rules = w.content().rules.clone();
    let cost_rows = by_spell(&w, Stat::SpellCostPercent);
    let research_rows = by_spell(&w, Stat::ResearchIncome);
    assert!(!cost_rows.is_empty() && !research_rows.is_empty(), "{name}");
    let read = |w: &World| -> Vec<(i32, i32)> {
        let sheet = w.wizard(p).expect("a wizard");
        rules
            .spells
            .defs()
            .iter()
            .map(|d| {
                let s = SpellId::new(d.num);
                (
                    w.casting_cost_with_extra(p, s, 0),
                    sheet.research_bonus(&rules, d),
                )
            })
            .collect()
    };
    let before = read(&w);
    let retorts: BTreeSet<Retort> = cost_rows
        .iter()
        .chain(&research_rows)
        .map(|&(r, _, _)| r)
        .collect();
    for retort in retorts {
        w.cheat_set_retort(p, retort, true);
        let after = read(&w);
        for (i, def) in rules.spells.defs().iter().enumerate() {
            let ((cost, bonus), (new_cost, new_bonus)) = (before[i], after[i]);
            let cut = cost_rows
                .iter()
                .find(|(r, c, _)| *r == retort && holds(c, def));
            match cut {
                // A cut of less than one mana is none.
                Some(&(_, _, percent)) if cost * percent.abs() >= 100 => {
                    assert!(new_cost < cost, "{name}: {retort:?} on {}", def.id)
                }
                Some(_) => assert!(new_cost <= cost, "{name}: {retort:?} on {}", def.id),
                None => assert_eq!(new_cost, cost, "{name}: {retort:?} on {}", def.id),
            }
            let faster = research_rows
                .iter()
                .any(|(r, c, _)| *r == retort && holds(c, def));
            if faster {
                assert!(new_bonus > bonus, "{name}: {retort:?} on {}", def.id);
            } else {
                assert_eq!(new_bonus, bonus, "{name}: {retort:?} on {}", def.id);
            }
        }
        w.cheat_set_retort(p, retort, false);
    }
}

#[test]
fn a_retort_that_adds_to_the_mana_income_adds_to_the_mana_share_and_nothing_else() {
    let (name, mut w) = worlds().remove(0);
    let p = wizards(&w)[0];
    for r in w.wizard(p).expect("a wizard").retorts() {
        w.cheat_set_retort(p, r, false);
    }
    let focus = w
        .content()
        .rules
        .retorts
        .iter()
        .find(|(_, d)| {
            d.effects.iter().any(|e| {
                matches!(
                    e.effect,
                    Effect::Modify {
                        stat: Stat::ManaIncome,
                        ..
                    }
                )
            })
        })
        .map(|(r, _)| r)
        .expect("a retort that adds mana");
    w.apply(Command::SetPowerSplit {
        player: p,
        mana: 100,
        research: 0,
        skill: 0,
    });
    let income = |w: &World| PlayerView::new(w, p).income();
    let plain = income(&w);
    assert!(
        plain.split.mana > HalfInt::ZERO,
        "{name}: no power to share"
    );
    w.cheat_set_retort(p, focus, true);
    let focused = income(&w);
    assert!(focused.split.mana > plain.split.mana, "{name}");
    assert_eq!(
        (focused.power_base, focused.split.skill, focused.research),
        (plain.power_base, plain.split.skill, plain.research),
        "{name}"
    );
}
