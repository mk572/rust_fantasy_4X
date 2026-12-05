//! What the computer player knows of the others, in the words its diplomacy is written in: each a
//! question to its view (`docs/player-knowledge.md`), which answers only for the players it knows.

use f4x_core::diplomacy::Treaty;
use f4x_core::player::view::{GoodsKind, PlayerView};
use f4x_core::player::PlayerId;
use f4x_core::wizard::objective::Personality;

/// Whether `a` and `b` have met, as far as the viewer knows: one of them is the viewer, or both are
/// players it knows (the Diplomat list shows the treaties among its contacts, not whom they met).
pub(crate) fn met(view: &PlayerView, a: PlayerId, b: PlayerId) -> bool {
    a != b && view.knows(a) && view.knows(b) && (a == view.me() || b == view.me())
}

/// The treaty between `a` and `b` as the viewer knows it; none between players it does not know.
pub(crate) fn treaty(view: &PlayerView, a: PlayerId, b: PlayerId) -> Treaty {
    view.treaty_between(a, b).unwrap_or(Treaty::None)
}

/// The temper of a known wizard (the Mirror); the start for any other player.
pub(crate) fn personality(view: &PlayerView, p: PlayerId) -> Personality {
    view.mirror(p)
        .map_or_else(Default::default, |m| m.personality())
}

/// The players the viewer knows and can deal with (`PlayerView::partners`), itself first.
pub(crate) fn players(view: &PlayerView) -> Vec<PlayerId> {
    std::iter::once(view.me()).chain(view.partners()).collect()
}

/// Whether `p` is at war with anyone, as far as the viewer knows.
pub(crate) fn at_war(view: &PlayerView, p: PlayerId) -> bool {
    players(view)
        .into_iter()
        .any(|q| q != p && treaty(view, p, q) == Treaty::War)
}

/// The gold of a known wizard (the Mirror), its own for the viewer.
pub(crate) fn gold(view: &PlayerView, p: PlayerId) -> i32 {
    view.mirror(p).map_or(0, |m| m.treasury().gold.floor())
}

/// The military strength of a known player this round (the Astrologer's); none of a stranger.
pub(crate) fn military(view: &PlayerView, p: PlayerId) -> f32 {
    view.strength_of(p).map_or(0.0, |s| s.military())
}

/// The spells `owner` could hand to `to`, in the order of the rules (the Trade screen's list).
pub(crate) fn spells_to_hand(
    view: &PlayerView,
    owner: PlayerId,
    to: PlayerId,
) -> Vec<f4x_core::rules::SpellId> {
    view.trade_goods(owner, to, GoodsKind::Spell)
        .into_iter()
        .filter_map(|(g, _)| g.spell)
        .collect()
}

/// The race of a player: a race player's own, a wizard's the race of the first of its cities the
/// viewer has found.
pub(crate) fn race(view: &PlayerView, p: PlayerId) -> Option<f4x_core::rules::RaceId> {
    if p == view.me() {
        return view.my_race();
    }
    view.race_of_player(p).or_else(|| {
        view.known_cities()
            .into_iter()
            .find(|&(_, owner, _)| owner == p)
            .and_then(|(city, _, _)| view.city_race(city))
    })
}
