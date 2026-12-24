//! A unit as a spell of the battle leaves it.

use std::cell::RefCell;

use crate::rules::SpellId;

#[derive(Clone)]
struct Lens {
    unit: hecs::Entity,
    undead: bool,
    hides: Option<Vec<SpellId>>,
}

thread_local! {
    static LENS: RefCell<Option<Lens>> = const { RefCell::new(None) };
}

#[must_use]
pub(crate) struct Bare;

pub(crate) fn see_bare(unit: hecs::Entity, undead: bool) -> Bare {
    LENS.with(|l| {
        *l.borrow_mut() = Some(Lens {
            unit,
            undead,
            hides: None,
        })
    });
    Bare
}

pub(crate) fn see_without(unit: hecs::Entity, spells: Vec<SpellId>) -> Bare {
    LENS.with(|l| {
        *l.borrow_mut() = Some(Lens {
            unit,
            undead: false,
            hides: Some(spells),
        })
    });
    Bare
}

impl Drop for Bare {
    fn drop(&mut self) {
        LENS.with(|l| *l.borrow_mut() = None);
    }
}

pub(crate) fn spell_hidden(entity: hecs::Entity, spell: SpellId) -> bool {
    LENS.with(|l| {
        l.borrow().as_ref().is_some_and(|l| {
            l.unit == entity && l.hides.as_ref().is_none_or(|h| h.contains(&spell))
        })
    })
}

pub(crate) fn watching(entity: hecs::Entity) -> bool {
    LENS.with(|l| l.borrow().as_ref().is_some_and(|l| l.unit == entity))
}

pub(crate) fn made_undead(unit: hecs::Entity) -> bool {
    LENS.with(|l| {
        l.borrow()
            .as_ref()
            .is_some_and(|l| l.unit == unit && l.undead)
    })
}
