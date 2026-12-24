//! A table of definitions sorted by number (terrains, features).

use std::marker::PhantomData;

pub trait Numbered {
    fn number(&self) -> u16;
}

pub trait TableId: Copy {
    fn from_number(num: u16) -> Self;
    fn number(self) -> u16;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table<D, I> {
    defs: Vec<D>,
    ids: PhantomData<fn() -> I>,
}

impl<D, I> Default for Table<D, I> {
    fn default() -> Self {
        Self {
            defs: Vec::new(),
            ids: PhantomData,
        }
    }
}

impl<D: Numbered, I: TableId> Table<D, I> {
    pub fn new(mut defs: Vec<D>) -> Self {
        defs.sort_by_key(|d| d.number());
        Self {
            defs,
            ids: PhantomData,
        }
    }

    pub fn defs(&self) -> &[D] {
        &self.defs
    }

    pub fn get(&self, id: I) -> Option<&D> {
        let num = id.number();
        if let Some(d) = self
            .defs
            .get(usize::from(num))
            .filter(|d| d.number() == num)
        {
            return Some(d);
        }
        self.defs
            .binary_search_by_key(&num, |d| d.number())
            .ok()
            .map(|i| &self.defs[i])
    }

    pub fn id_numbered(&self, num: u16) -> Option<I> {
        let id = I::from_number(num);
        self.get(id).map(|_| id)
    }

    pub fn first_where(&self, wanted: impl Fn(&D) -> bool) -> Option<I> {
        self.defs
            .iter()
            .find(|d| wanted(d))
            .map(|d| I::from_number(d.number()))
    }
}
