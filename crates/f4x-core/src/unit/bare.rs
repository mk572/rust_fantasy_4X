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

/// Holds the look; what was looked at before comes back when it ends.
#[must_use]
pub(crate) struct Bare {
    before: Option<Lens>,
}

fn look(lens: Lens) -> Bare {
    Bare {
        before: LENS.with(|l| l.borrow_mut().replace(lens)),
    }
}

pub(crate) fn see_bare(unit: hecs::Entity, undead: bool) -> Bare {
    look(Lens {
        unit,
        undead,
        hides: None,
    })
}

pub(crate) fn see_without(unit: hecs::Entity, spells: Vec<SpellId>) -> Bare {
    look(Lens {
        unit,
        undead: false,
        hides: Some(spells),
    })
}

impl Drop for Bare {
    fn drop(&mut self) {
        LENS.with(|l| *l.borrow_mut() = self.before.take());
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_within_a_look_gives_the_first_one_back() {
        let mut ecs = hecs::World::new();
        let (one, other) = (ecs.spawn(()), ecs.spawn(()));
        let outer = see_bare(one, true);
        let inner = see_without(other, Vec::new());
        assert!(watching(other) && !watching(one));
        drop(inner);
        assert!(made_undead(one) && !watching(other));
        drop(outer);
        assert!(!watching(one));
    }
}
