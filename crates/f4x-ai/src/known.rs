//! What the AI knows of the others, asked of its view.

use f4x_core::diplomacy::Treaty;
use f4x_core::player::view::{GoodsKind, PlayerView};
use f4x_core::player::PlayerId;
use f4x_core::wizard::objective::Personality;

pub(crate) fn met(view: &PlayerView, a: PlayerId, b: PlayerId) -> bool {
    a != b && view.knows(a) && view.knows(b) && (a == view.me() || b == view.me())
}

pub(crate) fn treaty(view: &PlayerView, a: PlayerId, b: PlayerId) -> Treaty {
    view.treaty_between(a, b).unwrap_or(Treaty::None)
}

pub(crate) fn personality(view: &PlayerView, p: PlayerId) -> Personality {
    view.mirror(p)
        .map_or_else(Default::default, |m| m.personality())
}

pub(crate) fn players(view: &PlayerView) -> Vec<PlayerId> {
    std::iter::once(view.me()).chain(view.partners()).collect()
}

pub(crate) fn at_war(view: &PlayerView, p: PlayerId) -> bool {
    players(view)
        .into_iter()
        .any(|q| q != p && treaty(view, p, q) == Treaty::War)
}

pub(crate) fn gold(view: &PlayerView, p: PlayerId) -> i32 {
    view.mirror(p).map_or(0, |m| m.treasury().gold.floor())
}

pub(crate) fn military(view: &PlayerView, p: PlayerId) -> f32 {
    view.strength_of(p).map_or(0.0, |s| s.military())
}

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
