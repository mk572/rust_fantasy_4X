//! Class 8: diplomacy answers.

use f4x_ai::Ai;
use f4x_core::diplomacy::{DiplomacyCommand, Goods, ProposalKind};
use f4x_core::player::view::PlayerView;
use f4x_core::player::PlayerId;
use f4x_core::world::save::ContentCheck;
use f4x_core::world::{Command, Event};
use f4x_def::testdir::shipped;
use f4x_master::{Game, Seat};

use crate::support::{end_text, played, Played};

fn at_end(game: &Played) -> (Game, Vec<Ai>) {
    let restored = f4x_master::SaveFile::from_text(&game.save)
        .unwrap_or_else(|e| panic!("{}: the save reads: {e:?}", game.name))
        .restore(shipped().clone(), ContentCheck::Strict)
        .unwrap_or_else(|e| panic!("{}: the save loads: {e:?}", game.name));
    let mut again = restored.game;
    again.set_battle_brain(Some(f4x_ai::battle::brain()));
    let mut wizards = again.player_ids();
    wizards.retain(|&p| again.is_wizard(p));
    again.make_contact(wizards[0], wizards[1]);
    let ais = game
        .plans
        .iter()
        .map(|(_, text)| Ai::from_text(text).expect("the plans read back"))
        .collect();
    (again, ais)
}

fn ai_of(ais: &[Ai], player: PlayerId) -> Ai {
    let ai = ais
        .iter()
        .find(|ai| ai.player == player)
        .expect("an AI for every computer player");
    Ai::from_text(&ai.to_text().expect("the plans write")).expect("the plans read back")
}

fn pairs(game: &Game) -> Vec<(PlayerId, PlayerId)> {
    game.player_ids()
        .into_iter()
        .filter(|&p| game.is_wizard(p))
        .flat_map(|me| {
            PlayerView::new(game, me)
                .partners()
                .into_iter()
                .filter(|&other| game.is_wizard(other))
                .map(move |other| (other, me))
        })
        .collect()
}

fn kinds(game: &Game, from: PlayerId, to: PlayerId) -> Vec<ProposalKind> {
    let gold = |p: PlayerId| (PlayerView::new(game, p).treasury().gold.floor() / 2).max(1);
    let mut kinds = vec![
        ProposalKind::Pact,
        ProposalKind::Alliance,
        ProposalKind::Peace,
        ProposalKind::Threat,
        ProposalKind::Demand { gold: gold(to) },
        ProposalKind::Trade {
            give: Goods::gold(gold(from)),
            get: Goods::NONE,
        },
        ProposalKind::Trade {
            give: Goods::NONE,
            get: Goods::gold(gold(to)),
        },
        ProposalKind::MapExchange,
        ProposalKind::TradePact,
        ProposalKind::ResearchPact,
    ];
    for third in game.player_ids() {
        if third != from && third != to && game.is_wizard(third) {
            kinds.push(ProposalKind::WarOn(third));
            kinds.push(ProposalKind::BreakAllianceWith(third));
        }
    }
    kinds
}

fn copy(game: &Game) -> Game {
    game.save_file(Vec::new())
        .restore(shipped().clone(), ContentCheck::Strict)
        .expect("the game loads again")
        .game
}

fn proposed(game: &Game, from: PlayerId, to: PlayerId, kind: ProposalKind) -> Option<Game> {
    let mut asked = copy(game);
    let events = asked.command(Command::Diplomacy(DiplomacyCommand::Propose {
        from,
        to,
        kind,
    }));
    let refused = events.iter().any(|e| matches!(e, Event::Rejected(_)));
    (!refused).then_some(asked)
}

fn answer(ai: &mut Ai, game: &mut Game) -> (Vec<Event>, Vec<String>) {
    ai.record_refusals(true);
    let player = ai.player;
    let events = ai.react(&mut Seat::new(game, player));
    let refused = ai
        .take_refusals()
        .into_iter()
        .map(|r| format!("{} at {}: {} | {}", r.command, r.source, r.reason, r.turn))
        .collect();
    (events, refused)
}

fn waiting(game: &Game, from: PlayerId, to: PlayerId) -> Vec<ProposalKind> {
    game.diplomacy
        .proposals()
        .iter()
        .filter(|p| p.from == from && p.to == to)
        .map(|p| p.kind)
        .collect()
}

/// Every pair of every game that `of` finds, each asked on its own thread with the game loaded anew.
fn each_pair(ask: impl Fn(&str, &Game, &[Ai], (PlayerId, PlayerId)) -> usize + Sync) -> usize {
    let cases: Vec<(usize, (PlayerId, PlayerId))> = (played().iter().enumerate())
        .flat_map(|(n, game)| {
            pairs(&at_end(game).0)
                .into_iter()
                .map(move |pair| (n, pair))
        })
        .collect();
    let asked = f4x_def::testdir::par_map(&cases, |&(n, pair)| {
        let game = &played()[n];
        let (end, ais) = at_end(game);
        ask(&game.name, &end, &ais, pair)
    });
    asked.into_iter().sum()
}

#[test]
fn every_proposal_is_answered_in_the_call_the_same_way_each_time() {
    let asked = each_pair(|name, end, ais, (from, to)| {
        let mut asked = 0;
        for kind in kinds(end, from, to) {
            let Some(mut first) = proposed(end, from, to, kind) else {
                continue;
            };
            asked += 1;
            let what = format!("{name}: {kind:?} from {from:?} to {to:?}");
            let mut again = copy(&first);
            let (events, refused) = answer(&mut ai_of(ais, to), &mut first);
            assert!(refused.is_empty(), "{what}: refused {refused:#?}");
            assert!(
                !events.iter().any(|e| matches!(e, Event::Rejected(_))),
                "{what}: {events:?}"
            );
            assert_eq!(waiting(&first, from, to), [], "{what}: not answered");
            let saved = ai_of(ais, to);
            let mut loaded = Ai::from_text(&saved.to_text().expect("the plans write"))
                .expect("the plans read back");
            answer(&mut loaded, &mut again);
            assert!(
                end_text(&first) == end_text(&again),
                "{what}: the same state answered another way"
            );
        }
        asked
    });
    assert!(asked > 0, "no wizards of the cut met: nothing was asked");
}

#[test]
fn the_memory_goes_through_a_save_unchanged() {
    for game in played() {
        for (player, text) in &game.plans {
            let back = Ai::from_text(text).expect("the plans read back");
            assert!(
                back.to_text().expect("the plans write") == *text,
                "{}: the plans of {player:?} change through a save",
                game.name
            );
        }
    }
}

#[test]
fn a_defeated_wizard_is_never_answered_nor_approached() {
    let why = "Diplomacy(NotWizards)";
    for game in played() {
        let refused: Vec<_> = game.refused.iter().filter(|r| r.why() == why).collect();
        assert!(refused.is_empty(), "{}: {refused:#?}", game.name);
    }
    let tried = f4x_def::testdir::par_map(played(), |game| {
        let (end, ais) = at_end(game);
        for (from, to) in pairs(&end) {
            let Some(mut asked) = proposed(&end, from, to, ProposalKind::Pact) else {
                continue;
            };
            {
                let (world, rng) = asked.world_and_rng();
                world.cheat_defeat_player(from, to, rng);
            }
            if asked.game_over().is_some() {
                continue;
            }
            let what = format!("{}: {from:?} defeated, asked {to:?}", game.name);
            let (_, refused) = answer(&mut ai_of(&ais, to), &mut asked);
            assert!(refused.is_empty(), "{what}: answered {refused:#?}");
            for player in asked.player_ids() {
                if player == from || !ais.iter().any(|ai| ai.player == player) {
                    continue;
                }
                let mut ai = ai_of(&ais, player);
                ai.record_refusals(true);
                ai.play_turn(&mut Seat::new(&mut asked, player));
                let approached: Vec<_> = ai
                    .take_refusals()
                    .into_iter()
                    .filter(|r| r.reason.starts_with(why))
                    .map(|r| format!("{} at {}", r.command, r.source))
                    .collect();
                assert!(approached.is_empty(), "{what}: {player:?} {approached:#?}");
            }
            return true;
        }
        false
    });
    assert!(
        tried.contains(&true),
        "no wizards of the cut met: nobody was defeated"
    );
}

#[test]
fn a_feeling_set_is_the_feeling_read_and_moves_no_other() {
    let mut checked = 0;
    for game in played() {
        let (end, ais) = at_end(game);
        for (other, me) in pairs(&end) {
            let ai = ai_of(&ais, me);
            let view = PlayerView::new(&end, me);
            let others: Vec<_> = end
                .player_ids()
                .into_iter()
                .filter(|&p| p != me && p != other && end.is_wizard(p))
                .collect();
            let before: Vec<_> = others.iter().map(|&p| ai.feeling(&view, p)).collect();
            for to in [-60, 0, 45] {
                ai.set_feeling(&view, other, to);
                assert_eq!(
                    ai.feeling(&view, other),
                    to,
                    "{}: {me:?} about {other:?}",
                    game.name
                );
            }
            let after: Vec<_> = others.iter().map(|&p| ai.feeling(&view, p)).collect();
            assert_eq!(before, after, "{}: {me:?}: the others moved", game.name);
            checked += 1;
        }
    }
    assert!(checked > 0, "no wizards of the cut met");
}

#[test]
fn the_last_order_sent_is_kept_for_the_report_of_a_panic() {
    assert_eq!(f4x_ai::last_order(), None, "a thread that sent nothing");
    for game in played() {
        let (end, ais) = at_end(game);
        for (from, to) in pairs(&end) {
            let Some(mut asked) = proposed(&end, from, to, ProposalKind::Pact) else {
                continue;
            };
            answer(&mut ai_of(&ais, to), &mut asked);
            let last = f4x_ai::last_order().expect("the answer sent a command");
            assert!(last.contains("Diplomacy"), "{last}");
            return;
        }
    }
    panic!("no proposal of the cut could be made");
}
