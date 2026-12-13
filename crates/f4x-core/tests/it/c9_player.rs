//! Class 9, the player: the treasury (alchemy, taxes) and the offers a wizard is made: the mercenaries
//! drawn for it and what they cost.

use crate::support::{content, state, text, worlds};
use f4x_core::map::Position;
use f4x_core::player::offer::{Offer, OfferError};
use f4x_core::player::PlayerId;
use f4x_core::wizard::magic::{MagicError, Retort};
use f4x_core::world::save::Snapshot;
use f4x_core::world::testutil::Table;
use f4x_core::world::{Command, Event, Rejection, World};
use f4x_def::half_int::HalfInt;
use f4x_def::testdir::sample;

fn wizards(w: &World) -> Vec<PlayerId> {
    w.player_ids()
        .into_iter()
        .filter(|&p| !w.is_neutral_player(p) && w.wizard(p).is_some())
        .collect()
}

fn treasury(w: &World, p: PlayerId) -> (HalfInt, HalfInt) {
    let t = w.player(p).expect("a player").treasury();
    (t.gold, t.mana)
}

fn refusal(events: &[Event]) -> Option<Rejection> {
    events.iter().find_map(|e| match e {
        Event::Rejected(r) => Some(*r),
        _ => None,
    })
}

#[test]
fn alchemy_turns_gold_into_mana_and_back_at_the_rate_of_the_wizard_and_refuses_what_is_not_there() {
    for (name, mut w) in worlds().into_iter().step_by(2) {
        for p in wizards(&w) {
            // Half for any wizard, all of it for one with the Alchemy retort (`retorts.ron`).
            let has = w.wizard(p).is_some_and(|wizard| {
                wizard.retorts().contains(&Retort::new(0 /* alchemy */))
            });
            let percent = if has { 100 } else { 50 };
            let t = w.treasury_mut(p).expect("a treasury");
            t.gold = HalfInt::from_int(1000);
            t.mana = HalfInt::from_int(1000);
            // Gold to mana.
            let events = w.apply(Command::Alchemy {
                player: p,
                amount: 100,
                gold_to_mana: true,
            });
            assert_eq!(refusal(&events), None, "{name}");
            assert_eq!(
                treasury(&w, p),
                (
                    HalfInt::from_int(900),
                    HalfInt::from_int(1000 + 100 * percent / 100)
                ),
                "{name}: {p:?}"
            );
            // And back.
            w.apply(Command::Alchemy {
                player: p,
                amount: 100,
                gold_to_mana: false,
            });
            let (gold, mana) = treasury(&w, p);
            assert_eq!(
                mana,
                HalfInt::from_int(1000 + 100 * percent / 100 - 100),
                "{name}"
            );
            assert_eq!(gold, HalfInt::from_int(900 + 100 * percent / 100), "{name}");
            // More than there is: refused, nothing changes. A negative amount changes nothing either.
            let before = treasury(&w, p);
            let (gold, mana) = before;
            for (amount, to_mana, why) in [
                (gold.floor() + 1, true, MagicError::NotEnoughGold),
                (mana.floor() + 1, false, MagicError::NotEnoughMana),
            ] {
                let events = w.apply(Command::Alchemy {
                    player: p,
                    amount,
                    gold_to_mana: to_mana,
                });
                assert_eq!(refusal(&events), Some(Rejection::Magic(why)), "{name}");
                assert_eq!(treasury(&w, p), before);
            }
            w.apply(Command::Alchemy {
                player: p,
                amount: -50,
                gold_to_mana: true,
            });
            assert_eq!(treasury(&w, p), before, "{name}: a negative amount");
        }
    }
}

#[test]
fn a_higher_tax_brings_more_gold_until_the_rebels_stop_paying_and_the_rate_is_held_to_the_table() {
    for (name, mut w) in worlds().into_iter().step_by(2) {
        let p = wizards(&w)[0];
        let top = (w.content().rules.config.tax_unrest_percent.len() - 1) as u8;
        let mut last: std::collections::BTreeMap<usize, (HalfInt, u32)> = Default::default();
        for rate in 0..=top {
            assert_eq!(
                refusal(&w.apply(Command::SetTaxRate { player: p, rate })),
                None
            );
            for (i, (city, _)) in w.economy().cities_of(p).into_iter().enumerate() {
                let eco = w.economy().city_economy(city).expect("an economy");
                if let Some(&(g0, r0)) = last.get(&i) {
                    assert!(eco.rebels >= r0, "{name}: rate {rate} calms city {i}");
                    // Rebels pay no taxes, so a rate that makes more of them can bring less; while it
                    // makes none more, a higher rate brings more.
                    if eco.rebels == r0 {
                        assert!(
                            eco.gold >= g0,
                            "{name}: rate {rate} brings less gold than {}",
                            rate - 1
                        );
                    }
                }
                last.insert(i, (eco.gold, eco.rebels));
            }
        }
        // A rate over the table is held to its top.
        w.apply(Command::SetTaxRate {
            player: p,
            rate: u8::MAX,
        });
        let held = w.player_component::<f4x_core::player::Tax>(p).map(|t| t.0);
        assert_eq!(held, Some(top), "{name}");
    }
}

/// A game in which `p` has been made the offers.
fn with_offers(w: &Table, p: PlayerId, offers: Vec<Offer>) -> Table {
    let mut s: Snapshot = Snapshot::from_text(&text(w)).expect("reads");
    let slot = s
        .players
        .iter_mut()
        .find(|x| x.id == p.0)
        .expect("the player");
    slot.offers = offers;
    Table::new(s.restore(content()).expect("restores"), w.rng.clone())
}

#[test]
fn mercenaries_offered_are_hired_for_their_price_or_turned_down_for_nothing() {
    let (_, w) = worlds().remove(0);
    let p = wizards(&w)[0];
    let unit = w
        .content()
        .rules
        .units
        .defs()
        .iter()
        .find(|d| d.hireable && d.kind == f4x_def::rules::UnitKind::Normal && !d.is_settler())
        .map(|d| f4x_core::rules::UnitId::new(d.num))
        .expect("a unit for hire");
    let offer = Offer::Mercenaries {
        unit,
        count: 2,
        level: 1,
        price: 90,
    };
    let mut w = with_offers(&w, p, vec![offer.clone()]);
    w.treasury_mut(p).expect("a treasury").gold = HalfInt::from_int(100);
    let units_before = w.units().player_units(p).len();
    // With too little gold the offer stands, the game as it was.
    w.treasury_mut(p).expect("a treasury").gold = HalfInt::from_int(89);
    let was = state(&w);
    assert_eq!(
        refusal(&w.apply(Command::AcceptOffer {
            player: p,
            index: 0,
            name: None,
            at: None
        })),
        Some(Rejection::Offer(OfferError::NoGold))
    );
    assert_eq!(state(&w), was);
    // With enough, two units of the kind join and the price is paid.
    w.treasury_mut(p).expect("a treasury").gold = HalfInt::from_int(100);
    let events = w.apply(Command::AcceptOffer {
        player: p,
        index: 0,
        name: None,
        at: None,
    });
    let hired = events
        .iter()
        .find_map(|e| match e {
            Event::MercenariesHired { units, .. } => Some(units.clone()),
            _ => None,
        })
        .expect("MercenariesHired");
    assert_eq!(hired.len(), 2);
    assert_eq!(w.units().player_units(p).len(), units_before + 2);
    for u in hired {
        assert_eq!(w.units().unit_owner(u), Some(p));
        assert_eq!(w.units().unit_def(u).map(|d| d.num), Some(unit.num()));
    }
    assert_eq!(treasury(&w, p).0, HalfInt::from_int(10));
    // The offer is answered: asking again finds nothing.
    assert_eq!(
        refusal(&w.apply(Command::AcceptOffer {
            player: p,
            index: 0,
            name: None,
            at: None
        })),
        Some(Rejection::Offer(OfferError::NoOffer))
    );
    // Turned down, it costs nothing and goes.
    let (_, g0) = worlds().remove(0);
    let mut w = with_offers(&g0, p, vec![offer]);
    let gold = treasury(&w, p).0;
    assert_eq!(
        refusal(&w.apply(Command::RejectOffer {
            player: p,
            index: 0
        })),
        None
    );
    assert_eq!(treasury(&w, p).0, gold);
    assert_eq!(
        refusal(&w.apply(Command::RejectOffer {
            player: p,
            index: 0
        })),
        Some(Rejection::Offer(OfferError::NoOffer))
    );
}

#[test]
fn an_offer_that_is_not_answered_lapses_at_the_turn_change() {
    let (_, g0) = worlds().remove(0);
    let p = wizards(&g0)[0];
    let unit = g0
        .content()
        .rules
        .units
        .defs()
        .iter()
        .find(|d| d.hireable)
        .map(|d| f4x_core::rules::UnitId::new(d.num))
        .expect("a unit");
    let w = with_offers(
        &g0,
        p,
        vec![Offer::Mercenaries {
            unit,
            count: 1,
            level: 1,
            price: 1,
        }],
    );
    let mut w = w;
    w.end_player_turn(p);
    w.start_player_turn(p, 2);
    // What is waiting now was rolled at this turn change, not kept from before.
    let kept = w
        .player_component::<f4x_core::player::Offers>(p)
        .map(|o| {
            o.0.iter().any(|x| {
                matches!(
                    x,
                    Offer::Mercenaries {
                        price: 1,
                        count: 1,
                        ..
                    }
                )
            })
        })
        .unwrap_or(false);
    assert!(!kept, "an offer from the last turn is still waiting");
}

#[test]
fn with_several_circles_a_hired_hero_and_mercenaries_come_to_the_circle_asked_for() {
    use crate::c9_spell::two_cities;
    use f4x_core::rules::UnitId;
    let (_, mut w) = worlds().remove(0);
    w.scenario_change_settings(|s| s.rules.multiple_summoning_circles = true);
    let (p, first, second, _) = two_cities(&mut w);
    w.move_summoning_circle(p, second).expect("moved");
    let circles = w.wizard(p).expect("a wizard").summon_circles();
    assert_eq!(circles.len(), 2);
    let (a, b) = (circles[0], circles[1]);
    let _ = first;
    let unit = w
        .content()
        .rules
        .units
        .defs()
        .iter()
        .find(|d| d.hireable && d.kind == f4x_def::rules::UnitKind::Normal && !d.is_settler())
        .map(|d| UnitId::new(d.num))
        .expect("a unit for hire");
    let kind = (0..w.content().rules.hero_templates.len())
        .find(|&k| {
            w.units()
                .hero_entity(k)
                .is_some_and(|h| w.units().hero_state(h) == Some(f4x_core::hero::HeroState::Free))
        })
        .expect("a free hero");
    for offer in [
        Offer::Mercenaries {
            unit,
            count: 2,
            level: 1,
            price: 1,
        },
        Offer::Hero { kind, price: 1 },
    ] {
        let mut w = with_offers(&w, p, vec![offer.clone()]);
        w.treasury_mut(p).expect("a treasury").gold = HalfInt::from_int(100_000);
        let accept = |w: &mut Table, at| {
            w.apply(Command::AcceptOffer {
                player: p,
                index: 0,
                name: None,
                at,
            })
        };
        let was = state(&w);
        // No circle named, or one that is none of the wizard's: refused, nothing changes.
        let elsewhere = Position {
            x: a.x.wrapping_add(1),
            ..a
        };
        for at in [None, Some(elsewhere)] {
            assert_eq!(
                refusal(&accept(&mut w, at)),
                Some(Rejection::Offer(OfferError::Circle)),
                "{offer:?} at {at:?}"
            );
            assert_eq!(state(&w), was);
        }
        // The second circle: whoever joins appears there, and not at the first.
        let (here_a, here_b) = (w.units().units_at(a).len(), w.units().units_at(b).len());
        let events = accept(&mut w, Some(b));
        assert_eq!(refusal(&events), None, "{events:?}");
        assert!(
            w.units().units_at(b).len() > here_b,
            "{offer:?}: nobody came to {b:?}"
        );
        assert_eq!(
            w.units().units_at(a).len(),
            here_a,
            "{offer:?}: someone came to {a:?}"
        );
    }
}

#[test]
fn with_several_circles_resurrection_asks_for_the_circle_the_hero_comes_back_to() {
    use crate::c9_spell::two_cities;
    use f4x_core::rules::exec::Target;
    use f4x_core::spell::hero::HeroSummon;
    let (_, mut w) = worlds().remove(0);
    w.scenario_change_settings(|s| s.rules.multiple_summoning_circles = true);
    let (p, _, second, _) = two_cities(&mut w);
    w.treasury_mut(p).expect("a treasury").gold = HalfInt::from_int(100_000);
    let kind = (0..w.content().rules.hero_templates.len())
        .find(|&k| w.hire_hero(p, k).is_ok())
        .expect("a hero can be hired");
    let hero = w.units().hero_entity(kind).expect("the hero");
    w.cheat_slay_unit(hero);
    let spell = HeroSummon::Resurrection
        .spell_in(&w.content().rules)
        .expect("a Resurrection spell");
    assert!(
        w.units().raisable_heroes().contains(&kind),
        "the hero is not dead"
    );
    // One circle: the dead hero is the target. Two: the circle is named too.
    assert_eq!(w.check_target(p, spell, Some(Target::Hero(kind))), Ok(()));
    w.move_summoning_circle(p, second).expect("moved");
    let circles = w.wizard(p).expect("a wizard").summon_circles();
    assert!(w.check_target(p, spell, Some(Target::Hero(kind))).is_err());
    let elsewhere = Position {
        x: circles[0].x.wrapping_add(1),
        ..circles[0]
    };
    assert!(w
        .check_target(p, spell, Some(Target::HeroAt(kind, elsewhere)))
        .is_err());
    for &at in &circles {
        assert_eq!(
            w.check_target(p, spell, Some(Target::HeroAt(kind, at))),
            Ok(())
        );
    }
    // And the hero comes back to the circle named.
    w.treasury_mut(p).expect("a treasury").mana = HalfInt::from_int(100_000);
    w.scenario_casting(p, spell, 0);
    let at = circles[1];
    let events = w.apply(Command::ResolveCast {
        player: p,
        target: Target::HeroAt(kind, at),
    });
    assert_eq!(refusal(&events), None, "{events:?}");
    let back = w.units().hero_entity(kind).expect("the hero");
    assert_eq!(w.units().unit_position(back), Some(at));
}

/// Without heroes and items the only offers are mercenaries.
#[test]
fn without_heroes_nobody_is_offered_a_hero_or_an_item() {
    for heroes in [true, false] {
        let (mut hired, mut items, mut mercenaries) = (0, 0, 0);
        for (name, mut w) in worlds() {
            w.scenario_change_settings(|g| g.world.heroes_enabled = heroes);
            let wizards = w.wizards();
            for &p in &wizards {
                w.set_fame(p, 200);
            }
            for round in 100..100 + sample(1500, 300) as u32 {
                for &p in &wizards {
                    w.treasury_mut(p).expect("a treasury").gold = HalfInt::from_int(100_000);
                    for event in w.start_player_turn(p, round) {
                        if let Event::OfferMade { offer, .. } = event {
                            match offer {
                                Offer::Hero { .. } => hired += 1,
                                Offer::Item { .. } => items += 1,
                                Offer::Mercenaries { .. } => mercenaries += 1,
                                _ => panic!("{name}: {offer:?}"),
                            }
                        }
                    }
                }
            }
        }
        let what = format!("heroes {heroes}: {hired} heroes, {items} items, {mercenaries}");
        assert!(mercenaries > 0, "{what}");
        if heroes {
            assert!(hired > 0 && items > 0, "{what}");
        } else {
            assert!(hired == 0 && items == 0, "{what}");
        }
    }
}

#[test]
fn an_item_offered_is_held_until_it_is_turned_down_and_then_is_gone() {
    use f4x_core::item::entity::HeldBy;
    use f4x_core::player::offer::OfferKind;
    let (_, mut w) = worlds().remove(0);
    let p = wizards(&w)[0];
    // Gold to spare: an item the wizard cannot pay for is not offered.
    w.treasury_mut(p).expect("a treasury").gold += 50_000;
    let round = w.round;
    w.cheat_offer(p, OfferKind::Item, round)
        .expect("an item is offered");
    let offered = |w: &World| w.items().count_held(|h| h == HeldBy::Offered(p));
    assert_eq!(offered(&w), 1);
    assert_eq!(w.items().offered_entities(p).len(), 1);
    assert_eq!(f4x_core::check::world_problems(&w), Vec::<String>::new());
    let at = w.offers(p).len() - 1;
    w.reject_offer(p, at).expect("turned down");
    assert_eq!(offered(&w), 0, "the item turned down is still held");
    assert!(w.items().offered_entities(p).is_empty());
    assert_eq!(f4x_core::check::world_problems(&w), Vec::<String>::new());
}

#[test]
fn the_budget_at_a_tax_rate_is_the_budget_once_that_rate_is_set_and_asking_changes_nothing() {
    // Task 906: the AI weighs the rates through `PlayerView::budget_at_tax` without setting them.
    let rates = content().rules.config.tax_unrest_percent.len() as u8;
    for (name, mut w) in worlds() {
        for p in w.player_ids() {
            let before = state(&w);
            // One rate past the highest: the game sets the highest.
            let asked: Vec<_> = (0..=rates).map(|r| w.budget_at_tax(p, r)).collect();
            assert_eq!(state(&w), before, "{name}: asking changed the game");
            for (rate, budget) in (0..=rates).zip(asked) {
                w.apply(Command::SetTaxRate { player: p, rate });
                assert_eq!(w.budget(p), budget, "{name}: player {p:?} at rate {rate}");
            }
        }
    }
}

#[test]
fn the_income_at_a_power_split_is_the_income_once_that_split_is_set_and_asking_changes_nothing() {
    // Task 906: the AI weighs splits through `PlayerView::income_at_split` without setting them.
    let splits = [
        (100, 0, 0),
        (0, 100, 0),
        (0, 0, 100),
        (50, 25, 25),
        (33, 33, 34),
        (35, 30, 30),
    ];
    for (name, mut w) in worlds() {
        for p in w.player_ids() {
            let before = state(&w);
            let asked: Vec<_> = splits
                .iter()
                .map(|&(m, r, s)| w.income_at_split(p, m, r, s))
                .collect();
            assert_eq!(state(&w), before, "{name}: asking changed the game");
            for (&(mana, research, skill), income) in splits.iter().zip(asked) {
                let refused = w
                    .apply(Command::SetPowerSplit {
                        player: p,
                        mana,
                        research,
                        skill,
                    })
                    .iter()
                    .any(|e| matches!(e, Event::Rejected(_)));
                if mana + research + skill != 100 {
                    assert_eq!(income, None, "{name}: a split that is not 100 in all");
                } else if !refused {
                    assert_eq!(
                        Some(w.income(p)),
                        income,
                        "{name}: {p:?} at {mana}/{research}/{skill}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_company_offered_is_drawn_from_the_races_of_the_wizards_planes_at_the_price_its_size_and_level_set(
) {
    use f4x_core::player::offer::{
        ai_accepts_mercenaries, mercenary_level, mercenary_pool, mercenary_price, OfferKind,
    };
    use f4x_core::rules::Stat;
    for (name, mut w) in worlds() {
        let p = wizards(&w)[0];
        let rules = w.content().rules.clone();
        let offer_rules = rules.config.offer.clone();
        let first = offer_rules.first_turn;
        w.treasury_mut(p).expect("a treasury").gold = HalfInt::from_int(1_000_000);
        // Too early, nothing is offered, whatever the gold.
        for _ in 0..20 {
            assert_eq!(
                w.cheat_offer(p, OfferKind::Mercenaries, first - 1),
                None,
                "{name}"
            );
        }
        let planes = {
            let units = w.units();
            let mut on = (false, false);
            let places = units
                .player_units(p)
                .into_iter()
                .filter_map(|u| units.unit_position(u))
                .chain(w.economy().cities_of(p).into_iter().map(|(_, at)| at));
            for at in places {
                match at.plane {
                    f4x_core::map::Plane::Arcanus => on.0 = true,
                    f4x_core::map::Plane::Myrror => on.1 = true,
                }
            }
            on
        };
        let pool: Vec<u16> = mercenary_pool(&rules, planes.0, planes.1)
            .iter()
            .map(|d| d.num)
            .collect();
        assert!(!pool.is_empty(), "{name}");
        let percent = w
            .wizard(p)
            .map(|m| m.stat(&rules, Stat::HireCostPercent, 100))
            .expect("a wizard");
        // A fame so high that the lowest roll gives the top level: every company is of it.
        let top = mercenary_level(&offer_rules, 100, 0);
        let fame = (0..1000)
            .find(|&f| mercenary_level(&offer_rules, 1, f) == top)
            .expect("a fame that gives the top level");
        for (fame, only_top) in [(0, false), (fame, true)] {
            w.set_fame(p, fame);
            let mut offered = 0;
            for _ in 0..40 {
                let Some(offer) = w.cheat_offer(p, OfferKind::Mercenaries, first) else {
                    continue;
                };
                let Offer::Mercenaries {
                    unit,
                    count,
                    level,
                    price,
                } = offer
                else {
                    panic!("{name}: {offer:?}");
                };
                assert!(
                    pool.contains(&unit.num()),
                    "{name}: {unit:?} is not for hire"
                );
                assert!(level >= 1 && level <= top, "{name}: level {level}");
                assert!(count >= 1, "{name}");
                if only_top {
                    assert_eq!(level, top, "{name}: fame {fame}");
                }
                // Its race lives on a plane the wizard stands on.
                let def = rules.units.get(unit);
                let myrror = def.race.map(|r| rules.races.get(r).myrror).expect("a race");
                assert!(if myrror { planes.1 } else { planes.0 }, "{name}: {unit:?}");
                let cost = def.cost;
                assert_eq!(
                    price,
                    mercenary_price(&offer_rules, cost, level, count, percent),
                    "{name}"
                );
                offered += 1;
            }
            assert!(offered > 0, "{name}: no company offered");
        }
        // Without the gold to pay, no company is offered.
        w.set_fame(p, 0);
        w.treasury_mut(p).expect("a treasury").gold = HalfInt::ZERO;
        for _ in 0..20 {
            assert_eq!(
                w.cheat_offer(p, OfferKind::Mercenaries, first),
                None,
                "{name}"
            );
        }
        // The computer hires from its own first turn, for at most half its gold.
        let ai_first = offer_rules.ai_first_turn;
        let gold = HalfInt::from_int(200);
        assert!(ai_accepts_mercenaries(&offer_rules, ai_first, 100, gold));
        assert!(!ai_accepts_mercenaries(&offer_rules, ai_first, 101, gold));
        assert!(!ai_accepts_mercenaries(
            &offer_rules,
            ai_first - 1,
            100,
            gold
        ));
    }
}

#[test]
fn a_player_tells_the_other_wizards_from_itself_the_races_and_the_monsters() {
    use f4x_core::player::view::PlayerView;
    for (name, w) in worlds() {
        let ids = wizards(&w);
        let mut rivals = 0;
        for &p in &ids {
            let view = PlayerView::new(&w, p);
            for q in w.player_ids() {
                let rival = view.is_rival_wizard(q);
                assert_eq!(rival, q != p && ids.contains(&q), "{name}: {p:?} on {q:?}");
                rivals += usize::from(rival);
            }
            assert!(!view.is_rival_wizard(f4x_core::player::MONSTERS), "{name}");
        }
        assert!(rivals > 0, "{name}: no wizard has a rival");
    }
}

#[test]
fn what_a_player_has_explored_is_a_share_of_each_plane_and_what_it_reads_of_a_rival_is_the_rivals()
{
    use f4x_core::map::Plane;
    use f4x_core::player::view::PlayerView;
    let mut some_retort = false;
    for (name, mut w) in worlds() {
        let ids = wizards(&w);
        for &p in &ids {
            let view = PlayerView::new(&w, p);
            let map = w.map().expect("a map");
            let mut seen_anywhere = false;
            for plane in Plane::all() {
                let share = view.explored_share(plane);
                assert!((0.0..=1.0).contains(&share), "{name}: {share}");
                let count = (0..map.height())
                    .flat_map(|y| (0..map.width()).map(move |x| Position { x, y, plane }))
                    .filter(|&at| view.explored(at))
                    .count();
                let all = (map.width() * map.height()) as f32;
                assert_eq!(share, count as f32 / all, "{name}: {plane:?}");
                seen_anywhere |= share > 0.0;
            }
            assert!(seen_anywhere, "{name}: {p:?} has seen nothing at the start");
        }
        // A rival met is read as it is: its retorts.
        let (a, b) = (ids[0], ids[1]);
        w.make_contact(a, b);
        let view = PlayerView::new(&w, a);
        let mirror = view.mirror(b).expect("a mirror of a wizard met");
        let own = w.wizard(b).expect("a wizard").retorts();
        some_retort |= !own.is_empty();
        assert_eq!(mirror.retorts(), own, "{name}");
    }
    assert!(some_retort, "no wizard of any world has a retort");
}
