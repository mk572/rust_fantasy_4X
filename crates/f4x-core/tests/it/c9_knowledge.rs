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
