//! Definition tables, ordered by number.

use super::ids::Id;

pub trait Def {
    fn id(&self) -> &str;

    fn num(&self) -> u16;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registry<T> {
    defs: Vec<T>,
    rows: Vec<u16>,
    off: Vec<T>,
}

const NO_ROW: u16 = u16::MAX;

impl<T> Default for Registry<T> {
    fn default() -> Self {
        Self {
            defs: Vec::new(),
            rows: Vec::new(),
            off: Vec::new(),
        }
    }
}

impl<T: Def> Registry<T> {
    /// # Panics
    ///
    /// Unless the definitions are in ascending number order; use [`Registry::try_new`] for file rows.
    #[expect(clippy::panic, reason = "rows written in code, not read from a file")]
    pub fn new(defs: Vec<T>) -> Self {
        Self::try_new(defs).unwrap_or_else(|problem| panic!("{problem}"))
    }

    pub fn try_new(defs: Vec<T>) -> Result<Self, String> {
        Self::try_new_with_off(defs, |_| false)
    }

    pub fn try_new_with_off(defs: Vec<T>, off: impl Fn(u16) -> bool) -> Result<Self, String> {
        let (parked, defs): (Vec<T>, Vec<T>) = defs.into_iter().partition(|d| off(d.num()));
        let mut all = Self::try_new_on(defs)?;
        all.off = parked;
        Ok(all)
    }

    fn try_new_on(defs: Vec<T>) -> Result<Self, String> {
        if defs.len() >= NO_ROW as usize {
            return Err(format!("too many definitions ({})", defs.len()));
        }
        #[cfg(test)]
        let mut aliases = std::collections::HashSet::new();
        let mut rows: Vec<u16> = Vec::new();
        let mut last: Option<u16> = None;
        for (i, d) in defs.iter().enumerate() {
            let num = d.num();
            if last.is_some_and(|l| num <= l) {
                return Err(format!(
                    "numbers out of order or repeated at {} (number {num})",
                    d.id()
                ));
            }
            last = Some(num);
            #[cfg(test)]
            assert!(
                aliases.insert(d.id().to_string()),
                "id repeated in a registry: {}",
                d.id()
            );
            if rows.len() <= num as usize {
                rows.resize(num as usize + 1, NO_ROW);
            }
            rows[num as usize] = i as u16;
        }
        Ok(Self {
            defs,
            rows,
            off: Vec::new(),
        })
    }

    pub fn len(&self) -> usize {
        self.defs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.defs.is_empty()
    }

    /// # Panics
    ///
    /// For a number the table does not hold, or one a mod switched off.
    #[expect(
        clippy::expect_used,
        reason = "the loader has checked every number the content names"
    )]
    pub fn get(&self, id: impl Into<Id<T>>) -> &T {
        let id = id.into();
        &self.defs[self.row(id).expect("a number this table holds")]
    }

    /// Also a row a mod switched off, for what is in play all the same.
    ///
    /// # Panics
    ///
    /// For a number no row has.
    #[expect(
        clippy::expect_used,
        reason = "the loader has checked every number the content names"
    )]
    pub fn get_even_off(&self, id: impl Into<Id<T>>) -> &T {
        self.try_get(id).expect("a number of this table")
    }

    pub fn try_get(&self, id: impl Into<Id<T>>) -> Option<&T> {
        let id = id.into();
        match self.row(id) {
            Some(row) => Some(&self.defs[row]),
            None => self.parked(id.num()),
        }
    }

    fn parked(&self, num: u16) -> Option<&T> {
        self.off
            .binary_search_by_key(&num, |d| d.num())
            .ok()
            .map(|i| &self.off[i])
    }

    pub fn is_on(&self, num: u16) -> bool {
        self.row(Id::new(num)).is_some()
    }

    /// A row a mod switched off: kept for what still names it, never given out.
    pub fn is_off(&self, num: u16) -> bool {
        self.parked(num).is_some()
    }

    pub fn off_nums(&self) -> impl Iterator<Item = u16> + '_ {
        self.off.iter().map(|d| d.num())
    }

    pub fn id_numbered(&self, num: u16) -> Option<Id<T>> {
        let id = Id::new(num);
        (self.row(id).is_some() || self.parked(num).is_some()).then_some(id)
    }

    pub fn by_num(&self, num: u16) -> Option<&T> {
        self.try_get(Id::new(num))
    }

    /// The numbers and ids must stay as they are.
    pub fn by_num_mut(&mut self, num: u16) -> Option<&mut T> {
        match self.row(Id::new(num)) {
            Some(row) => self.defs.get_mut(row),
            None => self
                .off
                .binary_search_by_key(&num, |d| d.num())
                .ok()
                .map(|i| &mut self.off[i]),
        }
    }

    fn row(&self, id: Id<T>) -> Option<usize> {
        match self.rows.get(id.num() as usize) {
            Some(&r) if r != NO_ROW => Some(r as usize),
            _ => None,
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = (Id<T>, &T)> {
        let mut nums = self.rows.iter().enumerate().filter(|(_, &r)| r != NO_ROW);
        std::iter::from_fn(move || {
            let (n, &r) = nums.next()?;
            Some((Id::new(n as u16), &self.defs[r as usize]))
        })
    }

    pub fn defs(&self) -> &[T] {
        &self.defs
    }

    pub fn first_where(&self, wanted: impl Fn(&T) -> bool) -> Option<Id<T>> {
        self.iter().find(|(_, d)| wanted(d)).map(|(id, _)| id)
    }
}
