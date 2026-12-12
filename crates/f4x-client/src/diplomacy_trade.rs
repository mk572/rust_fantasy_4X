//! The human side of a trade (tasks 504, 597 and the negotiation): the goods in words, a draft
//! of what the human gives and asks, and the things and amounts to add to it, one category at a
//! time. The worth is the core's
//! (`f4x_core::diplomacy::trade`), the same as the AI's, so a price near the worth is one that is
//! likely to be taken.

use crate::text::Args;
use f4x_core::diplomacy::trade::{self, Goods, UnitLot};
use f4x_core::diplomacy::{Deal, Proposal, ProposalKind};
use f4x_core::player::PlayerId;
use f4x_core::world::serial::Serial;

use crate::view::{App, HUMAN};

/// A side of the draft: what the human gives or what it asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Give,
    Ask,
}

/// A category of goods to add.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cat {
    Gold,
    Spell,
    Item,
    Unit,
    Hero,
}

impl Cat {
    pub(crate) const ALL: [Cat; 5] = [Cat::Gold, Cat::Spell, Cat::Item, Cat::Unit, Cat::Hero];

    /// The key of the row that opens the category.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Cat::Gold => "diplomacy.trade_cat_gold",
            Cat::Spell => "diplomacy.trade_cat_spell",
            Cat::Item => "diplomacy.trade_cat_item",
            Cat::Unit => "diplomacy.trade_cat_unit",
            Cat::Hero => "diplomacy.trade_cat_hero",
        }
    }
}

/// The trade the human is putting together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Draft {
    pub give: Goods,
    pub ask: Goods,
    /// The draft answers what the wizard has proposed (a counter) and is no new offer.
    pub counter: bool,
    /// The treaty the draft sets a price on; none for a trade.
    pub deal: Option<Deal>,
    /// The war the draft names a price for joining; its `ask` is the price.
    pub war: Option<PlayerId>,
    /// The unit of the lot the human gives that goes (task 910); none: not chosen yet.
    pub pick: Option<Serial>,
}

impl Draft {
    /// The counter to `proposal`, to start from: it turned round (what the wizard gives the human
    /// gets; what it asks, the human gives).
    pub(crate) fn answering(proposal: Proposal) -> Draft {
        let (give, ask) = match proposal.kind {
            ProposalKind::Trade { give, get } | ProposalKind::Priced { give, get, .. } => {
                (get, give)
            }
            _ => (Goods::NONE, Goods::NONE),
        };
        Draft {
            give,
            ask,
            counter: true,
            deal: Deal::of(proposal.kind),
            war: match proposal.kind {
                ProposalKind::WarOn(third) => Some(third),
                _ => None,
            },
            pick: None,
        }
    }

    /// What the draft proposes.
    pub(crate) fn kind(&self) -> ProposalKind {
        let (give, get) = (self.give, self.ask);
        match (self.war, self.deal) {
            (Some(third), _) => ProposalKind::WarPrice { third, price: get },
            (None, Some(deal)) => ProposalKind::Priced { deal, give, get },
            (None, None) => ProposalKind::Trade { give, get },
        }
    }

    pub(crate) fn side(&self, side: Side) -> Goods {
        match side {
            Side::Give => self.give,
            Side::Ask => self.ask,
        }
    }

    /// `add` goes into the side: its category replaces what the side had of it.
    pub(crate) fn add(&mut self, side: Side, add: Goods) {
        let mut base = self.side(side);
        if add.gold > 0 {
            base.gold = add.gold;
        }
        base.spell = add.spell.or(base.spell);
        base.item = add.item.or(base.item);
        if add.lot.is_some() && side == Side::Give {
            self.pick = None;
        }
        base.lot = add.lot.or(base.lot);
        base.hero = add.hero.or(base.hero);
        match side {
            Side::Give => self.give = base,
            Side::Ask => self.ask = base,
        }
    }
}

/// The gold amounts a side can be given.
const GOLD_STEPS: [i32; 7] = [25, 50, 100, 200, 400, 800, 1600];
/// The most things a list shows.
const SHOWN: usize = 6;

impl App {
    /// A bundle of goods in words.
    pub(crate) fn goods_text(&self, goods: Goods) -> String {
        let mut parts = Vec::new();
        if goods.gold > 0 {
            parts.push(self.text_with(
                "diplomacy.goods_gold",
                &Args::new().count("gold", goods.gold),
            ));
        }
        if let Some(spell) = goods.spell {
            let name = self
                .names
                .spell_term(self.game.content().rules.spells.get(spell).num);
            parts.push(self.text_with("diplomacy.goods_spell", &Args::new().term("name", name)));
        }
        if let Some(serial) = goods.item {
            let found = self
                .game
                .items()
                .held(|_| true)
                .into_iter()
                .find(|(e, _)| self.game.units().serial_of(*e) == serial);
            if let Some((_, item)) = found {
                let name = self.names.item_term(&item, &self.texts);
                parts.push(self.text_with("diplomacy.goods_item", &Args::new().term("name", name)));
            }
        }
        if let Some(lot) = goods.lot {
            let def = self.game.content().rules.units.get(lot.unit);
            let name = self.names.unit_term(def.num);
            parts.push(
                self.text_with(
                    "diplomacy.goods_unit",
                    &Args::new()
                        .term("name", name)
                        .count("level", i32::from(lot.level) + 1),
                ),
            );
        }
        if let Some(serial) = goods.hero {
            if let Some(hero) = self.game.units().entity_of_serial(serial) {
                let name = self.game.units().hero_name(hero).unwrap_or_default();
                let level = self.game.units().unit_level(hero) as i32;
                parts.push(self.text_with(
                    "diplomacy.goods_hero",
                    &Args::new().text("name", name).count("level", level + 1),
                ));
            }
        }
        if parts.is_empty() {
            return self.text("diplomacy.goods_nothing");
        }
        parts.join(&self.text("diplomacy.goods_join"))
    }

    /// What `owner` could hand `to` of this category: a label with its worth to the one who
    /// would get it, and the thing, the dearest first.
    pub(crate) fn pick_things(
        &self,
        owner: PlayerId,
        to: PlayerId,
        cat: Cat,
    ) -> Vec<(String, Goods)> {
        use f4x_core::player::view::GoodsKind;
        let kind = match cat {
            Cat::Gold => return Vec::new(),
            Cat::Spell => GoodsKind::Spell,
            Cat::Item => GoodsKind::Item,
            Cat::Unit => GoodsKind::Unit,
            Cat::Hero => GoodsKind::Hero,
        };
        // What the human knows it could trade (`docs/player-knowledge.md`).
        let listed =
            f4x_core::player::view::PlayerView::new(&self.game, HUMAN).trade_goods(owner, to, kind);
        let rules = &self.game.content().rules;
        let units = self.game.units();
        let mut out: Vec<(i32, String, Goods)> = Vec::new();
        let mut put = |goods: Goods, worth: i32, label: String| {
            let label = self.text_with(
                "diplomacy.pick_label",
                &Args::new().text("name", &label).count("worth", worth),
            );
            out.push((worth, label, goods));
        };
        for (goods, worth) in listed {
            if let Some(id) = goods.spell {
                put(
                    goods,
                    worth,
                    self.names.spell(rules.spells.get(id).num).to_string(),
                );
            } else if let Some(serial) = goods.item {
                if let Some((_, item)) = trade::armory_item(&self.game, owner, serial) {
                    put(goods, worth, self.names.item_name(&item, &self.texts));
                }
            } else if let Some(lot) = goods.lot {
                // Each kind and level once (task 910).
                let def = rules.units.get(lot.unit);
                let level = lot.level + 1;
                put(
                    goods,
                    worth,
                    format!("{} {level}", self.names.unit(def.num)),
                );
            } else if let Some(serial) = goods.hero {
                if let Some(hero) = trade::giveable_hero(&self.game, owner, serial) {
                    let name = units.hero_name(hero).unwrap_or_default();
                    let level = units.unit_level(hero) + 1;
                    put(goods, worth, format!("{name} {level}"));
                }
            }
        }
        out.sort_by_key(|(worth, label, _)| (std::cmp::Reverse(*worth), label.clone()));
        out.into_iter()
            .take(SHOWN)
            .map(|(_, label, goods)| (label, goods))
            .collect()
    }

    /// The human's units of `lot` it could give, to choose the one that goes (task 910): a label
    /// (the unit, its city, its experience) and the unit, the one that goes unchosen first.
    pub(crate) fn lot_choices(&self, lot: UnitLot) -> Vec<(String, Serial)> {
        let view = f4x_core::player::view::PlayerView::new(&self.game, HUMAN);
        let units = self.game.units();
        view.my_lot_units(lot)
            .into_iter()
            .map(|u| {
                let def = self.game.content().rules.units.get(lot.unit);
                let city = units
                    .unit_position(u)
                    .and_then(|at| self.game.economy().city_at(at))
                    .map(|c| self.city_name(c))
                    .unwrap_or_default();
                let label = self.text_with(
                    "diplomacy.pick_unit_label",
                    &Args::new()
                        .term("name", self.names.unit_term(def.num))
                        .text("city", city)
                        .count("xp", units.unit_experience(u) as i32),
                );
                (label, units.serial_of(u))
            })
            .collect()
    }

    /// Whether the human must choose which unit goes when it hands over `goods`: a lot it has more
    /// than one unit of.
    pub(crate) fn must_pick(&self, goods: Goods) -> bool {
        goods.lot.is_some_and(|lot| self.lot_choices(lot).len() > 1)
    }

    /// Tell the core which unit of the lot the human hands `to` (task 910).
    pub(crate) fn pick_unit(&mut self, to: PlayerId, unit: Serial) {
        let events = self.game.apply(
            HUMAN,
            f4x_core::world::Command::Diplomacy(f4x_core::diplomacy::DiplomacyCommand::PickUnit {
                player: HUMAN,
                to,
                unit,
            }),
        );
        self.note(events);
    }

    /// The gold amounts to pick from.
    pub(crate) fn gold_steps(&self) -> [i32; 7] {
        GOLD_STEPS
    }

    /// Whether `owner` has any of the category to hand over.
    pub(crate) fn can_pick(&self, owner: PlayerId, to: PlayerId, cat: Cat) -> bool {
        match cat {
            Cat::Gold => true,
            _ => !self.pick_things(owner, to, cat).is_empty(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gold(n: i32) -> Goods {
        Goods {
            gold: n,
            ..Goods::NONE
        }
    }

    #[test]
    fn a_counter_turns_the_offer_round() {
        let offer = Proposal {
            from: PlayerId(1),
            to: HUMAN,
            kind: ProposalKind::Trade {
                give: gold(100),
                get: gold(30),
            },
            round: 0,
        };
        let draft = Draft::answering(offer);
        assert_eq!((draft.give, draft.ask), (gold(30), gold(100)));
        assert!(draft.counter);
        assert_eq!(
            draft.kind(),
            ProposalKind::Trade {
                give: gold(30),
                get: gold(100)
            }
        );
        let other = Proposal {
            kind: ProposalKind::Peace,
            ..offer
        };
        let draft = Draft::answering(other);
        assert_eq!((draft.give, draft.ask), (Goods::NONE, Goods::NONE));
        assert_eq!(draft.deal, Some(Deal::Peace));
    }

    #[test]
    fn a_priced_deal_and_a_war_price_keep_what_they_are_about() {
        let mut draft = Draft::default();
        draft.add(Side::Ask, gold(50));
        draft.deal = Some(Deal::Alliance);
        assert!(matches!(
            draft.kind(),
            ProposalKind::Priced {
                deal: Deal::Alliance,
                ..
            }
        ));
        draft.war = Some(PlayerId(3));
        assert_eq!(
            draft.kind(),
            ProposalKind::WarPrice {
                third: PlayerId(3),
                price: gold(50)
            }
        );
    }

    #[test]
    fn adding_replaces_the_category_and_keeps_the_rest() {
        let mut draft = Draft::default();
        draft.add(Side::Give, gold(25));
        draft.add(Side::Give, gold(100));
        assert_eq!(
            draft.side(Side::Give).gold,
            100,
            "the same category is replaced"
        );
        draft.add(
            Side::Give,
            Goods {
                spell: None,
                ..Goods::NONE
            },
        );
        assert_eq!(
            draft.side(Side::Give).gold,
            100,
            "an empty add changes nothing"
        );
        assert_eq!(draft.side(Side::Ask), Goods::NONE);
    }

    #[test]
    fn the_gold_steps_rise_and_every_category_has_a_row_text() {
        let app = App::for_test();
        let steps = app.gold_steps();
        assert!(steps.windows(2).all(|w| w[0] < w[1]) && steps[0] > 0);
        for cat in Cat::ALL {
            let line = app.text(cat.key());
            assert!(!line.is_empty() && line != cat.key(), "{cat:?}");
        }
        assert!(app.can_pick(HUMAN, PlayerId(1), Cat::Gold));
    }

    #[test]
    fn goods_are_told_in_words_with_nothing_left_over() {
        let app = App::for_test();
        let said = app.goods_text(gold(125));
        assert!(said.contains("125") && !said.contains('{'), "{said:?}");
        assert!(!app.goods_text(Goods::NONE).contains('{'));
    }
}
