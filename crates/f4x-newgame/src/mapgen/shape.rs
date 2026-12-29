//! The shape of the land: one continent, continents of a greatest size, no water inside the land.

use std::collections::BinaryHeap;

use f4x_core::map::layer::{Layer, Size};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shape {
    pub single: bool,
    /// The most squares of a continent.
    pub most: Option<usize>,
    /// Water inside the land of at most so many squares becomes land.
    pub fill: usize,
}

type Square = (u32, u32);

/// The squares around, corners too; east and west meet.
fn around(size: Size, (x, y): Square) -> impl Iterator<Item = Square> {
    (-1..=1)
        .flat_map(|dy| (-1..=1).map(move |dx| (dx, dy)))
        .filter(|&d| d != (0, 0))
        .filter_map(move |(dx, dy)| size.wrap(x as i32 + dx, y as i32 + dy))
}

/// The connected parts of the marked squares, the largest first; of equal ones the first by rows.
pub fn parts(mask: &Layer<bool>, size: Size) -> Vec<Vec<Square>> {
    let mut seen = Layer::new(size, false);
    let mut found: Vec<Vec<Square>> = Vec::new();
    for first in size.all() {
        if !mask[first] || seen[first] {
            continue;
        }
        seen[first] = true;
        let mut part = vec![first];
        let mut next = 0;
        while let Some(&at) = part.get(next) {
            next += 1;
            for n in around(size, at) {
                if mask[n] && !seen[n] {
                    seen[n] = true;
                    part.push(n);
                }
            }
        }
        found.push(part);
    }
    found.sort_by_key(|p| std::cmp::Reverse(p.len()));
    found
}

/// The land of `wanted` squares in the asked shape, all of it on `open` squares, the highest first. Where the shape
/// leaves no room for so much, there is less.
pub fn shape(
    land: &Layer<bool>,
    open: &Layer<bool>,
    height: &Layer<i32>,
    size: Size,
    wanted: usize,
    shape: Shape,
) -> Layer<bool> {
    let mut kept = Layer::new(size, false);
    for at in size.all() {
        kept[at] = land[at] && open[at];
    }
    if shape.single {
        kept = one_continent(&kept, open, height, size, wanted);
    } else if let Some(most) = shape.most {
        kept = up_to(&kept, open, height, size, wanted, most.max(1));
    }
    if shape.fill > 0 {
        fill_waters(&mut kept, open, size, shape.fill);
    }
    kept
}

fn one_continent(
    land: &Layer<bool>,
    open: &Layer<bool>,
    height: &Layer<i32>,
    size: Size,
    wanted: usize,
) -> Layer<bool> {
    let mut out = Layer::new(size, false);
    let mut reached = Layer::new(size, false);
    // The highest square first; of equal ones the first by rows.
    let rank = |at: Square| (height[at], std::cmp::Reverse((at.1, at.0)));
    let mut edge = BinaryHeap::new();
    let start = parts(land, size).into_iter().next().unwrap_or_default();
    let Some(&highest) = start.iter().max_by_key(|&&at| rank(at)) else {
        return out;
    };
    reached[highest] = true;
    edge.push(rank(highest));
    let mut made = 0;
    while made < wanted {
        let Some((_, std::cmp::Reverse((y, x)))) = edge.pop() else {
            break;
        };
        out[(x, y)] = true;
        made += 1;
        for n in around(size, (x, y)) {
            if open[n] && !reached[n] {
                reached[n] = true;
                edge.push(rank(n));
            }
        }
    }
    out
}

fn up_to(
    land: &Layer<bool>,
    open: &Layer<bool>,
    height: &Layer<i32>,
    size: Size,
    wanted: usize,
    most: usize,
) -> Layer<bool> {
    let index = |(x, y): Square| size.place(x, y);
    let mut order: Vec<Square> = size.all().filter(|&at| open[at]).collect();
    order.sort_by_key(|&at| {
        (
            std::cmp::Reverse(land[at]),
            std::cmp::Reverse(height[at]),
            at.1,
            at.0,
        )
    });
    let mut out = Layer::new(size, false);
    let mut parent: Vec<usize> = (0..size.squares()).collect();
    let mut count = vec![1usize; parent.len()];
    let mut made = 0;
    loop {
        let before = made;
        order.retain(|&at| {
            if made >= wanted {
                return false;
            }
            let mut beside: Vec<usize> = around(size, at)
                .filter(|&n| out[n])
                .map(|n| root(&mut parent, index(n)))
                .collect();
            beside.sort_unstable();
            beside.dedup();
            // New land grows on what is there: no specks in the open sea.
            if beside.is_empty() && !land[at] {
                return true;
            }
            let whole = 1 + beside.iter().map(|&r| count[r]).sum::<usize>();
            if whole > most {
                // What it would join only grows.
                return false;
            }
            let me = index(at);
            for r in beside {
                parent[r] = me;
            }
            count[me] = whole;
            out[at] = true;
            made += 1;
            false
        });
        if made == before || made >= wanted {
            return out;
        }
    }
}

fn root(parent: &mut [usize], mut i: usize) -> usize {
    while parent[i] != i {
        parent[i] = parent[parent[i]];
        i = parent[i];
    }
    i
}

/// Water that does not reach the greatest sea, up to `most` squares of it, becomes land.
fn fill_waters(land: &mut Layer<bool>, open: &Layer<bool>, size: Size, most: usize) {
    let mut water = Layer::new(size, false);
    for at in size.all() {
        water[at] = !land[at];
    }
    for part in parts(&water, size).into_iter().skip(1) {
        if part.len() <= most && part.iter().all(|&at| open[at]) {
            for at in part {
                land[at] = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `#` is land; the height of a square is its letter's place in the text, so that no two are equal.
    fn plane(rows: &[&str]) -> (Size, Layer<bool>, Layer<bool>, Layer<i32>) {
        let size = Size::new(rows[0].len() as u32, rows.len() as u32);
        let mut land = Layer::new(size, false);
        let mut height = Layer::new(size, 0);
        for (i, at) in size.all().enumerate() {
            land[at] = rows[at.1 as usize].as_bytes()[at.0 as usize] == b'#';
            height[at] = 1000 * i32::from(land[at]) - i as i32;
        }
        (size, land, Layer::new(size, true), height)
    }

    const TWO: [&str; 6] = [
        "..........",
        ".###...##.",
        ".###...##.",
        ".###......",
        "..........",
        "..........",
    ];

    fn asked(single: bool, most: Option<usize>, fill: usize) -> Shape {
        Shape { single, most, fill }
    }

    #[test]
    fn one_continent_has_all_the_land() {
        let (size, land, open, height) = plane(&TWO);
        let out = shape(&land, &open, &height, size, 13, asked(true, None, 0));
        let sizes: Vec<usize> = parts(&out, size).iter().map(Vec::len).collect();
        assert_eq!(sizes, [13]);
    }

    #[test]
    fn no_continent_is_greater_than_the_most() {
        let (size, land, open, height) = plane(&TWO);
        for most in 1..=9 {
            let out = shape(&land, &open, &height, size, 13, asked(false, Some(most), 0));
            let sizes: Vec<usize> = parts(&out, size).iter().map(Vec::len).collect();
            assert!(!sizes.is_empty() && sizes[0] <= most, "{most}: {sizes:?}");
        }
    }

    #[test]
    fn land_stays_on_open_squares_and_a_world_without_land_stays_so() {
        let (size, land, mut open, height) = plane(&TWO);
        for x in 0..size.width {
            open[(x, 1)] = false;
        }
        for one in [asked(true, None, 0), asked(false, Some(3), 0)] {
            let out = shape(&land, &open, &height, size, 13, one);
            assert!((0..size.width).all(|x| !out[(x, 1)]), "{one:?}");
            let none = Layer::new(size, false);
            let out = shape(&none, &open, &height, size, 0, one);
            assert!(parts(&out, size).is_empty(), "{one:?}");
        }
    }

    #[test]
    fn small_water_inside_the_land_is_filled_and_the_sea_is_not() {
        let (size, land, open, height) = plane(&[
            "..........",
            ".#####....",
            ".#.#.#....",
            ".#.###....",
            ".#####....",
            "..........",
        ]);
        let filled = |most| {
            let out = shape(&land, &open, &height, size, 0, asked(false, None, most));
            size.all().filter(|&at| out[at] && !land[at]).count()
        };
        assert_eq!((filled(0), filled(1), filled(2)), (0, 1, 3));
    }
}
