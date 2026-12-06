//! A unit seen as Raise Dead and Animate Dead leave it (task 944): none of its lasting spells,
//! and for Animate Dead undead. The battle keeps the facts of such a unit so that it can bring
//! a dead one back by itself, and the world makes the same change to the overland unit only
//! when the battle is over. The facts are gathered through the ordinary readers of the unit,
//! with this lens on, so that there is one way to work a unit out.

use std::cell::Cell;

thread_local! {
    static LENS: Cell<Option<(hecs::Entity, bool)>> = const { Cell::new(None) };
}

/// The lens is on until this is dropped.
#[must_use]
pub(crate) struct Bare;

/// See `unit` without its lasting spells, and as undead when `undead`.
pub(crate) fn see_bare(unit: hecs::Entity, undead: bool) -> Bare {
    LENS.with(|l| l.set(Some((unit, undead))));
    Bare
}

impl Drop for Bare {
    fn drop(&mut self) {
        LENS.with(|l| l.set(None));
    }
}

/// Whether the lens hides the lasting spells of `entity`.
pub(crate) fn spells_hidden(entity: hecs::Entity) -> bool {
    LENS.with(|l| l.get()).is_some_and(|(e, _)| e == entity)
}

/// Whether the lens makes `unit` undead.
pub(crate) fn made_undead(unit: hecs::Entity) -> bool {
    LENS.with(|l| l.get()).is_some_and(|(e, u)| e == unit && u)
}
