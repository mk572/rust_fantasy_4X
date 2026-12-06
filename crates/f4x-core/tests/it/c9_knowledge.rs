//! Class 9, what a player knows of the others (`player/view/knowledge.rs`,
//! `docs/player-knowledge.md`): the Astrologer, History, the Mirror, the Diplomat list and the
//! Trade lists, of the players it has met and of no other.

use crate::support::worlds;
use f4x_core::diplomacy::trade::Goods;
use f4x_core::diplomacy::ProposalKind;
use f4x_core::player::view::{GoodsKind, PlayerView};
use f4x_core::player::PlayerId;
use f4x_core::world::World;

/// The worlds with three wizards at least that have not met, and three of the wizards.
fn strangers() -> Vec<(String, f4x_core::world::testutil::Table, [PlayerId; 3])> {
    worlds()
        .into_iter()
        .filter_map(|(name, w)| {
            let ids = w.wizards();
            let three = [*ids.first()?, *ids.get(1)?, *ids.get(2)?];
            let unmet = three
                .iter()
                .all(|&a| three.iter().all(|&b| a == b || !w.have_met(a, b)));
            unmet.then_some((name, w, three))
        })
        .collect()
}

#[test]
fn a_player_knows_another_only_once_it_has_met_it_and_then_as_its_screens_show_it() {
    let found = strangers();
    assert!(
        !found.is_empty(),
        "a world with three wizards that have not met"
    );
    for (name, mut w, [me, other, third]) in found {
        {
            let view = PlayerView::new(&w, me);
            assert!(view.knows(me), "{name}: itself");
            assert!(!view.knows(other), "{name}");
            assert!(!view.contacts().contains(&other), "{name}");
            assert_eq!(view.strength_of(other), None, "{name}");
            assert_eq!(view.power_history(other), None, "{name}");
            assert!(view.mirror(other).is_none(), "{name}");
            assert_eq!(view.treaty_between(me, other), None, "{name}");
            assert!(view.mirror(me).is_some(), "{name}: its own sheet");
            assert!(
                view.astrology().iter().all(|(p, ..)| *p == me),
                "{name}: the Astrologer shows only itself"
            );
            assert!(!view.wizards_known().contains(&other), "{name}");
            assert!(view.globals_of(other).is_empty(), "{name}");
            assert_eq!(view.cities_found_of(other), 0, "{name}");
            assert_eq!(view.war_age(me, other), None, "{name}");
            assert_eq!(view.map_news(other), None, "{name}");
            assert_eq!(view.worth(other, Goods::gold(1)), 0, "{name}");
            assert!(
                !view.can_hand_over(me, other, Goods::gold(1)),
                "{name}: no trade with a stranger"
            );
            assert!(
                view.proposal_allowed(other, third, ProposalKind::Pact)
                    .is_err(),
                "{name}: not the viewer's proposal"
            );
        }
        w.make_contact(me, other);
        w.make_contact(other, third);
        let world: &World = &w;
        let view = PlayerView::new(world, me);
        assert!(
            view.knows(other) && view.contacts().contains(&other),
            "{name}"
        );
        assert_eq!(
            view.strength_of(other),
            Some(world.tally().strength(other)),
            "{name}"
        );
        assert_eq!(
            view.map_news(other),
            Some(f4x_core::player::view::MapNews {
                squares: world.explored_squares(other),
                new: world.map_news(other, me),
            }),
            "{name}: the swap of maps shows the other's map"
        );
        assert_eq!(view.map_news(me), None, "{name}: no swap with itself");
        assert_eq!(
            view.power_history(other),
            world.player(other).map(|p| p.history()),
            "{name}"
        );
        let mirror = view.mirror(other).expect("the sheet of a wizard met");
        let (player, wizard) = (
            world.player(other).expect("a player"),
            world.wizard(other).expect("a wizard"),
        );
        assert_eq!(mirror.treasury(), player.treasury(), "{name}");
        assert_eq!(mirror.books(), wizard.books(), "{name}");
        assert_eq!(mirror.treaty(), world.treaty(me, other), "{name}");
        assert_eq!(
            view.treaty_between(me, other),
            Some(world.treaty(me, other)),
            "{name}"
        );
        assert!(view.wizards_known().contains(&other), "{name}");
        assert_eq!(
            view.worth(other, Goods::gold(1)),
            f4x_core::diplomacy::trade::worth(world, other, Goods::gold(1)),
            "{name}"
        );
        assert_eq!(view.war_age(me, other), world.war_age(me, other), "{name}");
        // The third is met by the other, not by the viewer: still unknown.
        assert!(!view.knows(third), "{name}");
        assert_eq!(view.treaty_between(other, third), None, "{name}");
        assert!(
            view.astrology()
                .iter()
                .all(|(p, ..)| *p == me || *p == other),
            "{name}"
        );
    }
}

#[test]
fn the_trade_lists_hold_what_the_owner_could_hand_over_and_only_where_the_viewer_trades() {
    for (name, mut w, [me, other, third]) in strangers() {
        for kind in [
            GoodsKind::Spell,
            GoodsKind::Item,
            GoodsKind::Unit,
            GoodsKind::Hero,
        ] {
            assert!(
                PlayerView::new(&w, me)
                    .trade_goods(other, me, kind)
                    .is_empty(),
                "{name}: {kind:?} of a stranger"
            );
        }
        w.make_contact(me, other);
        w.make_contact(me, third);
        let world: &World = &w;
        let view = PlayerView::new(world, me);
        // The spells to ask for: those the other knows, the viewer lacks and its books allow.
        let (mine, theirs) = (
            world.wizard(me).expect("a wizard"),
            world.wizard(other).expect("a wizard"),
        );
        let asked: Vec<_> = view
            .trade_goods(other, me, GoodsKind::Spell)
            .into_iter()
            .map(|(g, _)| g.spell.expect("a spell"))
            .collect();
        for (id, def) in world.content().rules.spells.iter() {
            let could = theirs.knows(id) && !mine.knows(id) && mine.books_allow(def);
            assert_eq!(asked.contains(&id), could, "{name}: spell {}", def.num);
        }
        // A trade between two others is not the viewer's to see.
        for kind in [
            GoodsKind::Spell,
            GoodsKind::Item,
            GoodsKind::Unit,
            GoodsKind::Hero,
        ] {
            assert!(
                view.trade_goods(other, third, kind).is_empty(),
                "{name}: {kind:?}"
            );
        }
    }
}

/// What the player's turn shows of units (`player/view/turn.rs`): its own units answer, another's
/// that it does not see give nothing away, neither whose it is nor what it carries or where its
/// task sends it.
#[test]
fn the_turn_answers_for_the_players_own_units_and_hides_anothers_out_of_sight() {
    let mut checked = 0;
    for (name, w) in worlds() {
        let ids = w.wizards();
        let (Some(&me), Some(&other)) = (ids.first(), ids.get(1)) else {
            continue;
        };
        let view = PlayerView::new(&w, me);
        let units = w.units();
        let hidden: Vec<hecs::Entity> = units
            .player_units(other)
            .into_iter()
            .filter(|&u| units.unit_position(u).is_some_and(|at| !view.sees(at)))
            .collect();
        let Some(&theirs) = hidden.first() else {
            continue;
        };
        let Some(place) = units.unit_position(theirs) else {
            continue;
        };
        assert_eq!(view.owner_of(theirs), None, "{name}");
        assert_eq!(view.seen_position(theirs), None, "{name}: out of sight");
        assert_eq!(view.own_position(theirs), None, "{name}: not its own");
        for known in view.seen_units_of(other) {
            assert_eq!(
                view.seen_position(known),
                units.unit_position(known),
                "{name}: in sight"
            );
            assert_eq!(
                view.own_position(known),
                None,
                "{name}: in sight, not its own"
            );
        }
        assert!(view.attackers_reaching(&hidden, place).is_empty(), "{name}");
        assert!(!view.can_attack_onto(&hidden, place), "{name}");
        assert_eq!(view.task_destination(theirs), None, "{name}");
        assert_eq!(view.ship_room(theirs), 0, "{name}");
        assert!(view.carried(theirs).is_empty(), "{name}");
        assert_eq!(view.hero_mana(theirs), 0, "{name}");
        assert!(
            !view.known_army_at(place).contains(&theirs),
            "{name}: a unit out of sight takes no room it knows of"
        );
        for mine in units.player_units(me) {
            assert_eq!(view.owner_of(mine), Some(me), "{name}");
            assert_eq!(view.own_position(mine), units.unit_position(mine), "{name}");
            assert_eq!(
                view.seen_position(mine),
                units.unit_position(mine),
                "{name}"
            );
            if let Some(at) = units.unit_position(mine) {
                assert!(view.known_army_at(at).contains(&mine), "{name}");
            }
        }
        checked += 1;
    }
    assert!(
        checked > 0,
        "a world where a wizard has a unit the other does not see"
    );
}

/// The events a player is told of (`PlayerView::told`, task 951): the news of its own city, of the
/// city of a player it has met, never of a player it has not met, and never the game's refusals.
#[test]
fn a_player_is_told_the_affairs_of_its_own_and_of_the_players_it_has_met_only() {
    use f4x_core::city::production::ProductionItem;
    use f4x_core::world::{Event, Rejection};
    let found = strangers();
    assert!(
        !found.is_empty(),
        "a world with three wizards that have not met"
    );
    let mut checked = 0;
    for (name, mut w, [me, other, _]) in found {
        let city_of =
            |w: &World, p: PlayerId| w.economy().cities_of(p).into_iter().next().map(|(c, _)| c);
        let (Some(mine), Some(theirs)) = (city_of(&w, me), city_of(&w, other)) else {
            continue;
        };
        checked += 1;
        let done = |city| Event::ProductionCompleted {
            city,
            item: ProductionItem::Housing,
        };
        let told = |w: &World, e: &Event| PlayerView::new(w, me).told(e);
        assert!(told(&w, &done(mine)), "{name}: its own city");
        assert!(!told(&w, &done(theirs)), "{name}: a player never met");
        let refusal = Event::Rejected(Rejection::Move(f4x_core::unit::movement::MoveError::NoRoom));
        assert!(!told(&w, &refusal), "{name}: a refusal");
        w.make_contact(me, other);
        assert!(told(&w, &done(theirs)), "{name}: a player met");
    }
    assert!(checked > 0, "a world where both players hold a city");
}
