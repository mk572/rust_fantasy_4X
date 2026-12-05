//! What the computer player knows of the others, in the words its diplomacy is written in: each a
//! question to its view (`docs/player-knowledge.md`), which answers only for the players it knows.

use f4x_core::diplomacy::Treaty;
use f4x_core::player::view::PlayerView;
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
