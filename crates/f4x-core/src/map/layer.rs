//! One value for each square of a plane, kept with the size of the plane.
//!
//! The one place that knows how the squares lie in memory. A bare `Vec` with a width from elsewhere reads the
//! wrong square without a word when the two do not belong together.

use crate::map::Position;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Size {
    pub width: u32,
    pub height: u32,
}

impl Size {
    pub fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }

    pub fn squares(self) -> usize {
        self.width as usize * self.height as usize
    }

    /// The place of a square in a list row by row; none off the plane.
    pub fn slot(self, x: u32, y: u32) -> Option<usize> {
        (x < self.width && y < self.height).then(|| self.place(x, y))
    }

    /// As `slot` for a square known to be on the plane; another column panics.
    pub fn place(self, x: u32, y: u32) -> usize {
        assert!(x < self.width, "column {x} is off the plane");
        y as usize * self.width as usize + x as usize
    }

    /// The square with its column brought round the world; none north or south of it.
    pub fn wrap(self, x: i32, y: i32) -> Option<(u32, u32)> {
        let y = u32::try_from(y).ok().filter(|&y| y < self.height)?;
        let width = i32::try_from(self.width).ok().filter(|&w| w > 0)?;
        Some((x.rem_euclid(width) as u32, y))
    }

    /// Every square, row by row.
    pub fn all(self) -> impl Iterator<Item = (u32, u32)> {
        (0..self.height).flat_map(move |y| (0..self.width).map(move |x| (x, y)))
    }
}

/// The default has no squares: it stands for a layer nobody worked out.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Layer<T> {
    size: Size,
    squares: Vec<T>,
}

impl<T> Layer<T> {
    pub fn new(size: Size, fill: T) -> Self
    where
        T: Clone,
    {
        Self {
            size,
            squares: vec![fill; size.squares()],
        }
    }

    /// A list row by row; none when it has another number of squares than the plane.
    pub fn from_rows(size: Size, squares: Vec<T>) -> Option<Self> {
        (squares.len() == size.squares()).then_some(Self { size, squares })
    }

    pub fn size(&self) -> Size {
        self.size
    }

    pub fn is_empty(&self) -> bool {
        self.squares.is_empty()
    }

    pub fn get(&self, x: u32, y: u32) -> Option<&T> {
        self.squares.get(self.size.slot(x, y)?)
    }

    pub fn get_mut(&mut self, x: u32, y: u32) -> Option<&mut T> {
        let slot = self.size.slot(x, y)?;
        self.squares.get_mut(slot)
    }

    pub fn at(&self, p: Position) -> Option<&T> {
        self.get(p.x, p.y)
    }

    /// The square as `Size::wrap` finds it.
    pub fn wrapped(&self, x: i32, y: i32) -> Option<&T> {
        let (x, y) = self.size.wrap(x, y)?;
        self.get(x, y)
    }

    pub fn wrapped_mut(&mut self, x: i32, y: i32) -> Option<&mut T> {
        let (x, y) = self.size.wrap(x, y)?;
        self.get_mut(x, y)
    }

    /// Row by row, as `Size::all`.
    pub fn iter(&self) -> std::slice::Iter<'_, T> {
        self.squares.iter()
    }

    pub fn iter_mut(&mut self) -> std::slice::IterMut<'_, T> {
        self.squares.iter_mut()
    }

    pub fn with_squares(&self) -> impl Iterator<Item = ((u32, u32), &T)> {
        self.size.all().zip(&self.squares)
    }

    pub fn map<U>(&self, change: impl FnMut(&T) -> U) -> Layer<U> {
        Layer {
            size: self.size,
            squares: self.squares.iter().map(change).collect(),
        }
    }

    pub fn rows(&self) -> &[T] {
        &self.squares
    }
}

/// A square off the plane is a mistake of the caller and panics, as for a list.
impl<T> std::ops::Index<(u32, u32)> for Layer<T> {
    type Output = T;

    fn index(&self, (x, y): (u32, u32)) -> &T {
        &self.squares[self.size.place(x, y)]
    }
}

impl<T> std::ops::IndexMut<(u32, u32)> for Layer<T> {
    fn index_mut(&mut self, (x, y): (u32, u32)) -> &mut T {
        &mut self.squares[self.size.place(x, y)]
    }
}

impl<T> IntoIterator for Layer<T> {
    type Item = T;
    type IntoIter = std::vec::IntoIter<T>;

    fn into_iter(self) -> Self::IntoIter {
        self.squares.into_iter()
    }
}

impl<'a, T> IntoIterator for &'a Layer<T> {
    type Item = &'a T;
    type IntoIter = std::slice::Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_square_past_the_edge_is_none_and_never_one_of_the_next_row() {
        for (width, height) in [(1, 1), (5, 3), (3, 5), (60, 40)] {
            let size = Size::new(width, height);
            let squares: Vec<(u32, u32)> = size.all().collect();
            let layer = Layer::from_rows(size, squares).expect("one value for each square");
            for (x, y) in size.all() {
                assert_eq!(layer.get(x, y), Some(&(x, y)));
                assert_eq!(layer[(x, y)], (x, y));
                let (east, west) = ((x + width) as i32, x as i32 - width as i32);
                assert_eq!(layer.wrapped(east, y as i32), Some(&(x, y)));
                assert_eq!(layer.wrapped(west, y as i32), Some(&(x, y)));
            }
            for y in 0..height {
                assert_eq!(layer.get(width, y), None);
            }
            assert_eq!(layer.get(0, height), None);
            assert_eq!(layer.wrapped(0, -1), None);
            assert_eq!(layer.wrapped(0, height as i32), None);
        }
    }

    #[test]
    fn a_list_of_another_length_is_no_layer_and_the_empty_layer_has_no_square() {
        assert_eq!(Layer::from_rows(Size::new(3, 2), vec![0; 5]), None);
        let none = Layer::<bool>::default();
        assert!(none.is_empty());
        assert_eq!((none.get(0, 0), none.wrapped(0, 0)), (None, None));
    }
}
