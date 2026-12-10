//! A unit seen as a spell of the battle leaves it (tasks 944 and 946): without all its lasting
//! spells and undead (Animate Dead), without all of them (Raise Dead), or without some of them (a
//! Dispel). The battle keeps the facts of such a unit so that it can bring a dead one back, or
//! take dispelled spells off a living one, by itself; the world makes the same change to the
//! overland unit only when the battle is over. The facts are gathered through the ordinary readers
//! of the unit, with this lens on, so that there is one way to work a unit out.
//!
//! Tests: `f4x-battle` `c9_facts.rs` (the units a battle is given).

use std::cell::RefCell;

use crate::rules::SpellId;

/// What the lens does to one unit.
#[derive(Clone)]
struct Lens {
    unit: hecs::Entity,
    undead: bool,
    /// The lasting spells it hides; `None`: all of them.
    hides: Option<Vec<SpellId>>,
}

thread_local! {
    static LENS: RefCell<Option<Lens>> = const { RefCell::new(None) };
}

/// The lens is on until this is dropped.
#[must_use]
pub(crate) struct Bare;

/// See `unit` without its lasting spells, and as undead when `undead`.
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

/// See `unit` without the lasting spells `spells`.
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

/// Whether the lens hides the lasting spell `spell` of `entity`.
pub(crate) fn spell_hidden(entity: hecs::Entity, spell: SpellId) -> bool {
    LENS.with(|l| {
        l.borrow().as_ref().is_some_and(|l| {
            l.unit == entity && l.hides.as_ref().is_none_or(|h| h.contains(&spell))
        })
    })
}

/// Whether the lens is on `entity` at all.
pub(crate) fn watching(entity: hecs::Entity) -> bool {
    LENS.with(|l| l.borrow().as_ref().is_some_and(|l| l.unit == entity))
}

/// Whether the lens makes `unit` undead.
pub(crate) fn made_undead(unit: hecs::Entity) -> bool {
    LENS.with(|l| {
        l.borrow()
            .as_ref()
            .is_some_and(|l| l.unit == unit && l.undead)
    })
}
