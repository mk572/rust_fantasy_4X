//! Class 4: what the score options of a mod do while the game runs (`docs/game-settings.md` section 5.4).

use f4x_core::diplomacy::{DiplomacyCommand, Goods, ProposalKind, Treaty};
use f4x_core::player::view::{GoodsKind, PlayerView};
use f4x_core::player::PlayerId;
use f4x_core::world::rng::GameRng;
use f4x_core::world::{Command, Event, World};
use f4x_def::half_int::HalfInt;

use crate::c4_score_option::{computers, games, HUMAN};

fn send(w: &mut World, command: DiplomacyCommand) -> bool {
    let round = w.tally().round;
    let events = w.apply(Command::Diplomacy(command), round, &mut GameRng::new(1));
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
                let events = w.start_round(round, &mut GameRng::new(round.into()));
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
            assert_eq!(w.turn_progress(later), 0, "{of}");
            assert_eq!(w.turn_progress(later + 7), 7, "{of}");
            assert_eq!(w.turn_progress(1), 0, "{of}");
        },
    );
}
