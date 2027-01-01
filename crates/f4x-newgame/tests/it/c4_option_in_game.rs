//! Class 4: what the score options of a mod do while the game runs (`docs/game-settings.md` section 5.4).

use f4x_core::diplomacy::{DiplomacyCommand, Goods, ProposalKind, Treaty};
use f4x_core::map::Position;
use f4x_core::player::view::{GoodsKind, PlayerView};
use f4x_core::player::{PlayerId, MONSTERS};
use f4x_core::rules::{Ability, UnitId, UnitKind};
use f4x_core::world::rng::GameRng;
use f4x_core::world::{Command, Event, World};
use f4x_def::half_int::HalfInt;
use f4x_def::settings::score_option::StartRelations;

use crate::c4_score_option::{computers, games, HUMAN};

fn send(w: &mut World, command: DiplomacyCommand) -> bool {
    let events = w.apply(Command::Diplomacy(command), &mut GameRng::new(1));
    !events.iter().any(|e| matches!(e, Event::Rejected(_)))
}

fn all_are_against_the_human(w: &World, of: &str) {
    let others = computers(w);
    for (i, &a) in others.iter().enumerate() {
        assert_eq!(w.diplomacy.treaty(HUMAN, a), Treaty::War, "{of}");
        for &b in &others[i + 1..] {
            assert_eq!(w.diplomacy.treaty(a, b), Treaty::Alliance, "{of}");
        }
    }
    assert!(w.diplomacy_is_over(), "{of}");
}

fn peace_offer(from: PlayerId, to: PlayerId) -> DiplomacyCommand {
    let kind = ProposalKind::Peace;
    DiplomacyCommand::Propose { from, to, kind }
}

#[test]
fn against_all_the_wizards_are_allied_and_at_war_with_the_human_and_nobody_talks() {
    games(
        |r| r.all_against_human,
        &[2, 5],
        |w, _, of| {
            all_are_against_the_human(w, of);
            for p in computers(w) {
                assert!(!send(w, peace_offer(HUMAN, p)), "{of}");
                assert!(!send(w, peace_offer(p, HUMAN)), "{of}");
            }
        },
    );
}

#[test]
fn the_final_war_waits_for_its_turn_and_for_a_human_far_above_the_others() {
    games(
        |r| r.final_war.is_some(),
        &[3],
        |w, option, of| {
            let from = option.rules.final_war.expect("asked for").from_turn;
            let started = |w: &mut World, round: u32| {
                w.set_round(round);
                let events = w.start_round(&mut GameRng::new(round.into()));
                events.iter().any(|e| matches!(e, Event::FinalWarStarted))
            };
            // The human knows all but the Spell of Mastery.
            let spells: Vec<_> = w.content().rules.spells.iter().map(|(id, _)| id).collect();
            for spell in spells {
                if !w.spell_has_hook(spell, f4x_core::spell::special::SPELL_OF_MASTERY) {
                    w.scenario_learn(HUMAN, spell);
                }
            }
            assert!(!started(w, from - 1), "{of}");
            assert!(!w.diplomacy_is_over(), "{of}");
            assert!(started(w, from), "{of}");
            all_are_against_the_human(w, of);
            assert!(!started(w, from + 1), "{of}: it starts once");
        },
    );
}

#[test]
fn the_final_war_is_the_computers_against_the_humans_who_still_talk_to_each_other() {
    games(
        |r| r.final_war.is_some(),
        &[4],
        |w, option, of| {
            let rivals = computers(w);
            let (friend, rest) = rivals.split_first().expect("rivals");
            w.set_humans(&[HUMAN, *friend]);
            w.make_contact(HUMAN, *friend);
            let spells: Vec<_> = w.content().rules.spells.iter().map(|(id, _)| id).collect();
            for spell in spells {
                if !w.spell_has_hook(spell, f4x_core::spell::special::SPELL_OF_MASTERY) {
                    w.scenario_learn(HUMAN, spell);
                }
            }
            let before = w.diplomacy.treaty(HUMAN, *friend);
            w.set_round(option.rules.final_war.expect("asked for").from_turn);
            w.start_round(&mut GameRng::new(1));
            assert!(w.diplomacy_is_over(), "{of}");
            assert_eq!(w.diplomacy.treaty(HUMAN, *friend), before, "{of}");
            for (i, &a) in rest.iter().enumerate() {
                for human in [HUMAN, *friend] {
                    assert_eq!(w.diplomacy.treaty(human, a), Treaty::War, "{of}");
                    assert!(!send(w, peace_offer(human, a)), "{of}");
                }
                for &b in &rest[i + 1..] {
                    assert_eq!(w.diplomacy.treaty(a, b), Treaty::Alliance, "{of}");
                }
            }
            let (from, to) = (HUMAN, *friend);
            let kind = if before == Treaty::War {
                ProposalKind::Peace
            } else {
                ProposalKind::Alliance
            };
            assert!(
                send(w, DiplomacyCommand::Propose { from, to, kind }),
                "{of}"
            );
        },
    );
}

#[test]
fn spells_are_given_but_not_traded() {
    games(
        |r| r.no_spell_trade,
        &[2],
        |w, _, of| {
            let other = computers(w)[0];
            w.make_contact(HUMAN, other);
            let spells = w.content().rules.spells.iter();
            let common: Vec<_> = spells.map(|(id, _)| id).collect();
            let known = |w: &World, p, s| w.wizard(p).is_some_and(|w| w.knows(s));
            let able = |w: &World, s| {
                let def = w.content().rules.spells.get(s);
                w.wizard(other).is_some_and(|o| o.books_allow(def))
            };
            let Some(spell) = (common.into_iter())
                .find(|&s| known(w, HUMAN, s) && !known(w, other, s) && able(w, s))
            else {
                return;
            };
            let goods = PlayerView::new(w, HUMAN).trade_goods(HUMAN, other, GoodsKind::Spell);
            assert!(goods.is_empty(), "{of}");
            let kind = ProposalKind::Trade {
                give: Goods::spell(spell),
                get: Goods::gold(1),
            };
            assert!(w.check_proposal(HUMAN, other, kind).is_err(), "{of}");
            let gift = DiplomacyCommand::GiveSpell {
                from: HUMAN,
                to: other,
                spell,
            };
            assert!(send(w, gift), "{of}");
        },
    );
}

#[test]
fn a_gift_binds_a_computer_wizard_to_peace_the_longer_the_more_it_is() {
    games(
        |r| r.tribute_peace.is_some(),
        &[2],
        |w, option, of| {
            let rules = option.rules.tribute_peace.expect("asked for");
            let other = computers(w)[0];
            w.make_contact(HUMAN, other);
            w.set_round(10);
            let bound = |w: &World| {
                let stance = w.diplomacy.stance(other, HUMAN);
                stance.map_or(0, |s| s.peace_duration)
            };
            let mut last = 0;
            for gold in [200, 600] {
                w.treasury_mut(HUMAN).expect("a treasury").gold = HalfInt::from_int(gold);
                w.treasury_mut(other).expect("a treasury").gold = HalfInt::ZERO;
                let before = bound(w);
                let gift = DiplomacyCommand::GiveGold {
                    from: HUMAN,
                    to: other,
                    amount: gold,
                };
                assert!(send(w, gift), "{of}");
                let won = bound(w) - before;
                assert!(won > last && won % rules.turns_per_step == 0, "{of}: {won}");
                last = won;
            }
            let back = DiplomacyCommand::GiveGold {
                from: other,
                to: HUMAN,
                amount: 200,
            };
            let before = w.diplomacy.stance(HUMAN, other).map(|s| s.peace_duration);
            assert!(send(w, back), "{of}");
            let after = w.diplomacy.stance(HUMAN, other).map(|s| s.peace_duration);
            assert_eq!(before.unwrap_or(0), after.unwrap_or(0), "{of}: the human");
        },
    );
}

#[test]
fn computer_wizards_are_told_whom_to_spare_and_where_not_to_build() {
    games(
        |r| r.ai_spares_human || r.ai_keeps_off_human > 0,
        &[3],
        |w, option, of| {
            let others = computers(w);
            let view = PlayerView::new(w, others[0]);
            assert_eq!(
                view.may_start_war_on(HUMAN),
                !option.rules.ai_spares_human,
                "{of}"
            );
            assert!(view.may_start_war_on(others[1]), "{of}");
            let (far, cities) = view.cities_to_keep_off();
            assert_eq!(far, option.rules.ai_keeps_off_human, "{of}");
            let known = w.economy().cities_of(HUMAN).len();
            assert_eq!(cities.len(), if far > 0 { known } else { 0 }, "{of}");
            let (_, own) = PlayerView::new(w, HUMAN).cities_to_keep_off();
            assert!(own.is_empty(), "{of}: the human");
        },
    );
}

#[test]
fn what_comes_with_the_turns_comes_later() {
    games(
        |r| r.turns_later > 0,
        &[2],
        |w, option, of| {
            let later = option.rules.turns_later;
            for (round, progress) in [(later, 0), (later + 7, 7), (0, 0)] {
                w.set_round(round);
                assert_eq!(w.turn_progress(), progress, "{of}");
            }
        },
    );
}

/// A unit without a wizard beside the human's first, of the kind wanted.
fn meet(w: &mut World, wanted: impl Fn(&World, UnitId) -> bool) -> [hecs::Entity; 2] {
    let units = w.content().rules.units.iter().map(|(id, _)| id);
    let kind = units
        .collect::<Vec<_>>()
        .into_iter()
        .find(|&u| wanted(w, u));
    let ours = w.units().player_units(HUMAN)[0];
    let at = w.units().unit_position(ours).expect("a place");
    let there = Position { x: at.x + 1, ..at };
    let theirs = w.spawn_unit(MONSTERS, there, kind.expect("such a unit"));
    [ours, theirs]
}

#[test]
fn units_without_a_wizard_fight_with_the_retorts_of_the_option() {
    games(
        |r| !r.battle.neutral_retorts.is_empty(),
        &[2],
        |w, option, of| {
            let [ours, theirs] = meet(w, |w, u| {
                let def = w.content().rules.units.get(u);
                def.kind == UnitKind::Normal && def.level_path.is_some()
            });
            let facts = w.battle_facts(&[theirs], &[ours]).expect("facts");
            let wanted = &option.rules.battle.neutral_retorts;
            assert_eq!(&facts.attackers.wizard.retorts, wanted, "{of}");
            assert_ne!(&facts.defenders.wizard.retorts, wanted, "{of}");
            // A new unit is at the first level, and a retort lifts it.
            assert!(w.units().unit_level(theirs) > 0, "{of}");
        },
    );
}

#[test]
fn creatures_without_a_wizard_heal_after_a_battle() {
    games(
        |r| !r.battle.neutral_creatures_heal.is_empty(),
        &[2],
        |w, option, of| {
            let heals = &option.rules.battle.neutral_creatures_heal;
            let regenerates = |w: &World, a: &[Ability]| w.content().rules.regenerates(a, false);
            let [ours, theirs] = meet(w, |w, u| {
                let def = w.content().rules.units.get(u);
                def.kind == UnitKind::Summoned && !regenerates(w, &def.abilities)
            });
            let facts = w.battle_facts(&[theirs], &[ours]).expect("facts");
            let [creature, own] = [&facts.attackers, &facts.defenders].map(|s| &s.units[0].sheet);
            assert!(regenerates(w, &creature.granted), "{of}");
            assert!(heals.iter().all(|a| creature.granted.contains(a)), "{of}");
            assert!(!heals.iter().any(|a| own.granted.contains(a)), "{of}");
        },
    );
}

#[test]
fn all_wizards_start_as_allies_or_at_war_and_still_talk() {
    games(
        |r| r.start_relations.is_some(),
        &[2, 5],
        |w, option, of| {
            let wanted = match option.rules.start_relations.expect("asked for") {
                StartRelations::Allied => Treaty::Alliance,
                StartRelations::AtWar => Treaty::War,
            };
            let all = w.wizards();
            for (i, &a) in all.iter().enumerate() {
                for &b in &all[i + 1..] {
                    assert!(w.diplomacy.have_met(a, b), "{of}: {a:?} and {b:?}");
                    assert_eq!(w.diplomacy.treaty(a, b), wanted, "{of}: {a:?} and {b:?}");
                }
            }
            assert!(!w.diplomacy_is_over(), "{of}");
        },
    );
}

#[test]
fn the_units_an_option_names_have_its_ability_whoever_leads_them() {
    games(
        |r| !r.battle.unit_gifts.is_empty(),
        &[2],
        |w, option, of| {
            for &(unit, ability) in &option.rules.battle.unit_gifts {
                let [_, theirs] = meet(w, |_, u| u == unit);
                let ours = w.units().player_units(HUMAN)[0];
                let at = w.units().unit_position(ours).expect("a place");
                let ours = w.spawn_unit(HUMAN, at, unit);
                let facts = w.battle_facts(&[theirs], &[ours]).expect("facts");
                for side in [&facts.attackers, &facts.defenders] {
                    assert!(
                        side.units[0].sheet.granted.contains(&ability),
                        "{of}: {unit:?}"
                    );
                }
            }
        },
    );
}

#[test]
fn offers_come_as_much_later_as_the_option_says() {
    games(
        |r| r.turns_later > 0,
        &[2],
        |w, option, of| {
            let later = option.rules.turns_later;
            let rules = w.content().rules.config.offer.clone();
            let firsts = [
                rules.first_turn,
                rules.hero_first_turn,
                rules.item_first_turn,
            ];
            let (first, all) = (firsts.into_iter().min(), firsts.into_iter().max());
            let (first, all) = (first.expect("a turn"), all.expect("a turn"));
            assert!(first > 0, "{of}");
            w.set_fame(HUMAN, 100);
            w.treasury_mut(HUMAN).expect("a treasury").gold = HalfInt::from_int(10_000);
            let mut rng = GameRng::new(1);
            let mut offered = |w: &mut World, round: u32| {
                w.set_round(round);
                let events = w.start_player_turn(HUMAN, &mut rng);
                events.iter().any(|e| matches!(e, Event::OfferMade { .. }))
            };
            for _ in 0..20 {
                assert!(!offered(w, later + first - 1), "{of}: too early");
            }
            assert!((0..300).any(|_| offered(w, later + all)), "{of}: none");
        },
    );
}

#[test]
fn events_come_as_much_later_as_the_option_says_and_no_more() {
    games(
        |r| r.turns_later > 0,
        &[2],
        |w, option, of| {
            let later = option.rules.turns_later;
            let first = w.content().rules.config.events.first_turn;
            assert!(first > 0, "{of}");
            w.scenario_change_settings(|g| {
                g.events.random_events = true;
                g.world.raiders_enabled = false;
                g.world.monsters_enabled = false;
            });
            let mut rng = GameRng::new(1);
            let quiet = w.events().last_event();
            let mut drawn = |w: &mut World, round: u32| {
                w.set_round(round);
                let _ = w.start_round(&mut rng);
                w.events().last_event() != quiet
            };
            for _ in 0..20 {
                assert!(!drawn(w, later + first - 1), "{of}: too early");
            }
            assert!((0..1000).any(|_| drawn(w, later + first)), "{of}: none");
        },
    );
}
