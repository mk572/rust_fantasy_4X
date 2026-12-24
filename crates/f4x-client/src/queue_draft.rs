//! The build queue as the player edits it on the production screen (`production_screen.rs`): a list
//! with the current item first, changed by adding, removing and dragging, and sent as a whole when
//! the player says OK.

use f4x_core::city::economy::Economy;
use f4x_core::city::production::{ProductionError, ProductionItem};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Change {
    Apply(Vec<ProductionItem>),
    Ask(Question),
    Refuse(ProductionError),
    Nothing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Question {
    Remove {
        item: ProductionItem,
        also: Vec<ProductionItem>,
        current: bool,
        yes: Vec<ProductionItem>,
    },
    Current {
        item: ProductionItem,
        yes: Vec<ProductionItem>,
        no: Option<Vec<ProductionItem>>,
    },
}

impl Question {
    pub(crate) fn answer(self, yes: bool) -> Option<Vec<ProductionItem>> {
        match (self, yes) {
            (Question::Remove { yes, .. } | Question::Current { yes, .. }, true) => Some(yes),
            (Question::Current { no, .. }, false) => no,
            (Question::Remove { .. }, false) => None,
        }
    }
}

fn finishable(draft: &[ProductionItem]) -> &[ProductionItem] {
    match draft.split_last() {
        Some((last, rest)) if last.is_endless() => rest,
        _ => draft,
    }
}

pub(crate) fn offered(
    economy: &Economy,
    city: hecs::Entity,
    draft: &[ProductionItem],
    item: ProductionItem,
) -> bool {
    item.is_endless()
        || economy
            .can_build_after(city, item, finishable(draft))
            .is_ok()
}

pub(crate) fn added(draft: &[ProductionItem], item: ProductionItem) -> Vec<ProductionItem> {
    let mut list = finishable(draft).to_vec();
    list.push(item);
    if !item.is_endless() {
        list.extend(draft.last().filter(|last| last.is_endless()));
    }
    list
}

pub(crate) fn removed(
    economy: &Economy,
    city: hecs::Entity,
    draft: &[ProductionItem],
    index: usize,
) -> Change {
    let mut rest = draft.to_vec();
    if index >= rest.len() {
        return Change::Nothing;
    }
    let item = rest.remove(index);
    let kept = economy.valid_queue(city, &rest);
    let mut next = kept.iter().peekable();
    let also: Vec<_> = rest
        .into_iter()
        .filter(|i| next.next_if_eq(&i).is_none())
        .collect();
    let current = index == 0;
    if !current && also.is_empty() {
        return Change::Apply(kept);
    }
    Change::Ask(Question::Remove {
        item,
        also,
        current,
        yes: kept,
    })
}

pub(crate) fn dragged(
    economy: &Economy,
    city: hecs::Entity,
    draft: &[ProductionItem],
    from: usize,
    to: usize,
) -> Change {
    if from >= draft.len() {
        return Change::Nothing;
    }
    let moved = |to: usize| {
        let mut list = draft.to_vec();
        let item = list.remove(from);
        list.insert(to.min(list.len()), item);
        list
    };
    let list = moved(to);
    if list == draft {
        return Change::Nothing;
    }
    if let Err(why) = economy.can_queue(city, &list) {
        return Change::Refuse(why);
    }
    if list[0] == draft[0] {
        return Change::Apply(list);
    }
    let no = (to == 0)
        .then(|| moved(1))
        .filter(|no| no != draft && economy.can_queue(city, no).is_ok());
    Change::Ask(Question::Current {
        item: list[0],
        yes: list,
        no,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::{App, HUMAN};
    use f4x_def::rules::{BuildingId, UnitId};
    use f4x_def::testdir::TestResult;

    const END: ProductionItem = ProductionItem::TradeGoods;
    const HOUSING: ProductionItem = ProductionItem::Housing;

    struct Setup {
        app: App,
        city: hecs::Entity,
        one: ProductionItem,
        two: ProductionItem,
        base: ProductionItem,
        upper: ProductionItem,
    }

    fn setup() -> Result<Setup, &'static str> {
        let app = App::for_test();
        let economy = app.game.economy();
        let city = economy.cities_of(HUMAN).first().ok_or("no city")?.0;
        let rules = &app.game.content().rules;
        let mut units = rules
            .units
            .defs()
            .iter()
            .map(|d| ProductionItem::Unit(UnitId::new(d.num)))
            .filter(|&u| economy.can_build(city, u).is_ok());
        let one = units.next().ok_or("no unit")?;
        let two = units.next().ok_or("one unit only")?;
        let (base, upper) = rules
            .buildings
            .iter()
            .find_map(|(_, d)| {
                let upper = ProductionItem::Building(BuildingId::new(d.num));
                let base = ProductionItem::Building(*d.requires.first()?);
                (economy.can_build(city, base).is_ok()
                    && economy.can_build(city, upper) == Err(ProductionError::MissingBuilding)
                    && economy.can_build_after(city, upper, &[base]).is_ok())
                .then_some((base, upper))
            })
            .ok_or("no building that needs another")?;
        Ok(Setup {
            app,
            city,
            one,
            two,
            base,
            upper,
        })
    }

    #[test]
    fn a_new_item_goes_to_the_end_but_before_what_never_ends() -> TestResult {
        let s = setup()?;
        assert_eq!(added(&[], s.one), [s.one]);
        assert_eq!(added(&[s.one], s.one), [s.one, s.one]);
        assert_eq!(added(&[HOUSING], s.one), [s.one, HOUSING]);
        assert_eq!(added(&[s.one, END], s.two), [s.one, s.two, END]);
        assert_eq!(added(&[s.one, END], HOUSING), [s.one, HOUSING]);
        assert_eq!(added(&[s.one], END), [s.one, END]);
        Ok(())
    }

    #[test]
    fn the_list_offers_what_the_queue_opens_and_no_building_twice() -> TestResult {
        let s = setup()?;
        let economy = s.app.game.economy();
        let offers = |draft: &[ProductionItem], item| offered(&economy, s.city, draft, item);
        assert!(!offers(&[], s.upper));
        assert!(offers(&[s.base], s.upper));
        assert!(offers(&[s.base, END], s.upper));
        assert!(!offers(&[s.base], s.base));
        assert!(offers(&[s.one], s.one));
        assert!(offers(&[s.base, END], HOUSING));
        Ok(())
    }

    #[test]
    fn a_queued_entry_goes_at_a_click_and_the_current_one_is_asked_about() -> TestResult {
        let s = setup()?;
        let economy = s.app.game.economy();
        let click = |draft: &[ProductionItem], i| removed(&economy, s.city, draft, i);
        assert_eq!(click(&[s.one, s.two], 1), Change::Apply(vec![s.one]));
        let Change::Ask(question) = click(&[s.one, s.two], 0) else {
            return Err("the current item went without a question".into());
        };
        assert_eq!(question.clone().answer(false), None);
        assert_eq!(question.answer(true), Some(vec![s.two]));
        assert_eq!(click(&[s.one], 1), Change::Nothing);
        Ok(())
    }

    #[test]
    fn removing_a_building_takes_what_needs_it_and_says_so() -> TestResult {
        let s = setup()?;
        let economy = s.app.game.economy();
        let draft = [s.one, s.base, s.two, s.upper];
        assert_eq!(
            removed(&economy, s.city, &draft, 1),
            Change::Ask(Question::Remove {
                item: s.base,
                also: vec![s.upper],
                current: false,
                yes: vec![s.one, s.two],
            })
        );
        Ok(())
    }

    #[test]
    fn dragging_reorders_the_queue() -> TestResult {
        let s = setup()?;
        let economy = s.app.game.economy();
        let drag = |draft: &[ProductionItem], from, to| dragged(&economy, s.city, draft, from, to);
        let draft = [s.one, s.base, s.two];
        assert_eq!(
            drag(&draft, 2, 1),
            Change::Apply(vec![s.one, s.two, s.base])
        );
        assert_eq!(
            drag(&draft, 1, 9),
            Change::Apply(vec![s.one, s.two, s.base])
        );
        assert_eq!(drag(&draft, 1, 1), Change::Nothing);
        assert_eq!(drag(&draft, 7, 1), Change::Nothing);
        Ok(())
    }

    #[test]
    fn an_order_that_breaks_the_rules_is_refused() -> TestResult {
        let s = setup()?;
        let economy = s.app.game.economy();
        let drag = |draft: &[ProductionItem], from, to| dragged(&economy, s.city, draft, from, to);
        assert_eq!(
            drag(&[s.one, s.base, s.upper], 2, 1),
            Change::Refuse(ProductionError::MissingBuilding)
        );
        assert_eq!(
            drag(&[s.one, s.two, END], 2, 1),
            Change::Refuse(ProductionError::EndlessNotLast)
        );
        assert_eq!(
            drag(&[s.one, s.two, END], 1, 2),
            Change::Refuse(ProductionError::EndlessNotLast)
        );
        Ok(())
    }

    #[test]
    fn dragging_onto_the_current_item_asks_and_a_no_puts_it_first_in_the_queue() -> TestResult {
        let s = setup()?;
        let economy = s.app.game.economy();
        let draft = [s.one, s.base, s.two];
        let Change::Ask(question) = dragged(&economy, s.city, &draft, 2, 0) else {
            return Err("the current item changed without a question".into());
        };
        assert_eq!(
            question.clone().answer(true),
            Some(vec![s.two, s.one, s.base])
        );
        assert_eq!(question.answer(false), Some(vec![s.one, s.two, s.base]));
        let Change::Ask(question) = dragged(&economy, s.city, &draft, 1, 0) else {
            return Err("the current item changed without a question".into());
        };
        assert_eq!(question.answer(false), None);
        Ok(())
    }

    #[test]
    fn dragging_the_current_item_away_asks_about_the_one_that_takes_its_place() -> TestResult {
        let s = setup()?;
        let economy = s.app.game.economy();
        let change = dragged(&economy, s.city, &[s.one, s.two], 0, 1);
        assert_eq!(
            change,
            Change::Ask(Question::Current {
                item: s.two,
                yes: vec![s.two, s.one],
                no: None,
            })
        );
        Ok(())
    }
}
