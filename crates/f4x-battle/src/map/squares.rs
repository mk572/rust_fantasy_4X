//! A value for some of the squares of the battlefield.

use super::{BattleMap, Pos, GRID_H, GRID_W};

/// Asked and filled like a map from square to value, and stored as the field lies: a search over the field looks
/// at every square many times.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Squares<T> {
    values: Vec<Option<T>>,
}

impl<T> Default for Squares<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Squares<T> {
    pub fn new() -> Self {
        Self {
            values: (0..GRID_W * GRID_H).map(|_| None).collect(),
        }
    }

    pub fn get(&self, at: &Pos) -> Option<&T> {
        if !BattleMap::in_bounds(*at) {
            return None;
        }
        self.values.get(BattleMap::index(*at))?.as_ref()
    }

    pub fn contains_key(&self, at: &Pos) -> bool {
        self.get(at).is_some()
    }

    /// A square past the edge keeps nothing.
    pub fn insert(&mut self, at: Pos, value: T) {
        if BattleMap::in_bounds(at) {
            if let Some(slot) = self.values.get_mut(BattleMap::index(at)) {
                *slot = Some(value);
            }
        }
    }

    pub fn len(&self) -> usize {
        self.values.iter().flatten().count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Row by row.
    pub fn iter(&self) -> impl Iterator<Item = (Pos, &T)> {
        let squares = (0..GRID_H).flat_map(|y| (0..GRID_W).map(move |x| (x, y)));
        squares
            .zip(&self.values)
            .filter_map(|(at, value)| Some((at, value.as_ref()?)))
    }

    pub fn keys(&self) -> impl Iterator<Item = Pos> + '_ {
        self.iter().map(|(at, _)| at)
    }
}

impl<T: Copy> Squares<T> {
    pub fn entries(&self) -> impl Iterator<Item = (Pos, T)> + '_ {
        self.iter().map(|(at, value)| (at, *value))
    }
}

impl<T> FromIterator<(Pos, T)> for Squares<T> {
    fn from_iter<I: IntoIterator<Item = (Pos, T)>>(items: I) -> Self {
        let mut out = Self::new();
        for (at, value) in items {
            out.insert(at, value);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_square_past_the_edge_keeps_and_gives_nothing() {
        let mut s = Squares::new();
        for at in [(-1, 0), (0, -1), (GRID_W, 0), (0, GRID_H)] {
            s.insert(at, 1);
            assert_eq!(s.get(&at), None, "{at:?}");
        }
        assert!(s.is_empty());
        s.insert((GRID_W - 1, 1), 5);
        assert_eq!(s.entries().collect::<Vec<_>>(), [((GRID_W - 1, 1), 5)]);
        assert!(s.contains_key(&(GRID_W - 1, 1)) && !s.contains_key(&(0, 2)));
    }
}
