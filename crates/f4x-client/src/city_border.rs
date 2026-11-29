//! The borders of the cities' land on the map (`docs/game-flow.md`, "City borders"): a dashed line,
//! one pixel of the 320 by 200 picture wide, in the owner's banner colour, just inside the owner's
//! land. The land is the squares the rules let a city work (`economy::area_offsets`). The squares of
//! one owner's cities are one piece of land; a square that cities of two owners work is cut through
//! its middle, straight or diagonally, so that the two borders touch there.
//!
//! To cut a square it is split into eight triangles round its centre, each of which has one owner:
//! every cut through the centre runs along their sides.
//!
//! Tests: below.

use std::rc::Rc;

use f4x_core::city::economy::area_offsets;
use f4x_core::map::{Plane, Position};
use f4x_core::player::PlayerId;
use macroquad::prelude::*;

/// A piece of border on one square. Its ends are in half squares from the square's top left
/// corner, 0 to 2.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Edge {
    pub owner: PlayerId,
    /// The square it is drawn on: column and row.
    pub square: (u32, u32),
    pub from: (i32, i32),
    pub to: (i32, i32),
    /// Which way the owner's land lies from the line (not of unit length).
    pub inward: (i32, i32),
}

/// The eight points round a square's centre, clockwise from the middle of its top side. Triangle
/// `i` lies between the centre, point `i` and the next point.
const RIM: [(i32, i32); 8] = [
    (1, 0),
    (2, 0),
    (2, 1),
    (2, 2),
    (1, 2),
    (0, 2),
    (0, 1),
    (0, 0),
];
const CENTRE: (i32, i32) = (1, 1);

/// For triangle `i`: the step to the square beyond its outer side, and the triangle that lies
/// against that side there.
const ACROSS: [((i32, i32), usize); 8] = [
    ((0, -1), 3),
    ((1, 0), 6),
    ((1, 0), 5),
    ((0, 1), 0),
    ((0, 1), 7),
    ((-1, 0), 2),
    ((-1, 0), 1),
    ((0, -1), 4),
];

/// A city's claim on a square: its owner, and where the square lies from the city.
#[derive(Debug, Clone, Copy)]
struct Claim {
    owner: PlayerId,
    offset: (i32, i32),
}

/// Whether the point goes to the first city rather than the second, both working the square. The
/// point is in sixths of a square from the square's centre. The line between the two cities runs
/// half way, straight when one lies more than twice as far along one axis as along the other, else
/// diagonally. A point on the line goes to the nearer city.
fn goes_to(point: (i32, i32), first: Claim, second: Claim) -> bool {
    // From the first city to the second.
    let (dx, dy) = (
        first.offset.0 - second.offset.0,
        first.offset.1 - second.offset.1,
    );
    let across = if 2 * dy.abs() < dx.abs() {
        (dx.signum(), 0)
    } else if 2 * dx.abs() < dy.abs() {
        (0, dy.signum())
    } else {
        (dx.signum(), dy.signum())
    };
    // The point from the middle between the cities, in sixths.
    let side = (point.0 + 3 * (first.offset.0 + second.offset.0)) * across.0
        + (point.1 + 3 * (first.offset.1 + second.offset.1)) * across.1;
    if side != 0 {
        return side < 0;
    }
    let far = |c: Claim| {
        let (x, y) = (point.0 + 6 * c.offset.0, point.1 + 6 * c.offset.1);
        (x * x + y * y, c.offset)
    };
    far(first) < far(second)
}

/// Who owns each triangle of a square that `claims` work.
fn shares(claims: &[Claim]) -> [Option<PlayerId>; 8] {
    let Some(first) = claims.first() else {
        return [None; 8];
    };
    if claims.iter().all(|c| c.owner == first.owner) {
        return [Some(first.owner); 8];
    }
    std::array::from_fn(|i| {
        let (a, b) = (RIM[i], RIM[(i + 1) % 8]);
        let middle = (a.0 + b.0 - 2 * CENTRE.0, a.1 + b.1 - 2 * CENTRE.1);
        claims
            .iter()
            .find(|&&a| {
                claims
                    .iter()
                    .filter(|b| b.owner != a.owner)
                    .all(|&b| goes_to(middle, a, b))
            })
            // Three owners can each beat one of the others: then the nearest city has it.
            .or_else(|| {
                claims.iter().min_by_key(|c| {
                    let (x, y) = (middle.0 + 6 * c.offset.0, middle.1 + 6 * c.offset.1);
                    (x * x + y * y, c.offset)
                })
            })
            .map(|c| c.owner)
    })
}

/// The borders of `cities`, which stand on one plane of a map of `width` by `height` squares (it
/// wraps round from side to side).
pub(crate) fn edges(width: u32, height: u32, cities: &[(Position, PlayerId)]) -> Vec<Edge> {
    let (w, h) = (width as i32, height as i32);
    let index = |x: i32, y: i32| {
        (0..h)
            .contains(&y)
            .then(|| (y * w + x.rem_euclid(w)) as usize)
    };
    let mut claims: Vec<Vec<Claim>> = vec![Vec::new(); (width * height) as usize];
    for &(city, owner) in cities {
        for offset in area_offsets() {
            let at = index(city.x as i32 + offset.0, city.y as i32 + offset.1);
            if let Some(i) = at {
                claims[i].push(Claim { owner, offset });
            }
        }
    }
    let land: Vec<[Option<PlayerId>; 8]> = claims.iter().map(|c| shares(c)).collect();
    let mut out = Vec::new();
    for (i, square_land) in land.iter().enumerate() {
        let square = (i as u32 % width, i as u32 / width);
        for t in 0..8 {
            let own = square_land[t];
            // The outer side, against the next square.
            let ((dx, dy), facing) = ACROSS[t];
            let beyond = index(square.0 as i32 + dx, square.1 as i32 + dy);
            if let Some(owner) = own {
                if beyond.and_then(|j| land[j][facing]) != Some(owner) {
                    out.push(Edge {
                        owner,
                        square,
                        from: RIM[t],
                        to: RIM[(t + 1) % 8],
                        inward: (-dx, -dy),
                    });
                }
            }
            // The side from the centre, against the triangle before.
            let before = square_land[(t + 7) % 8];
            if own != before {
                let (x, y) = (RIM[t].0 - CENTRE.0, RIM[t].1 - CENTRE.1);
                for (owner, inward) in [(own, (-y, x)), (before, (y, -x))] {
                    if let Some(owner) = owner {
                        out.push(Edge {
                            owner,
                            square,
                            from: CENTRE,
                            to: RIM[t],
                            inward,
                        });
                    }
                }
            }
        }
    }
    out
}

/// The pattern of the line, in pixels along it: a dash, then a gap.
const DASH: i64 = 2;
const GAP: i64 = 1;

/// The top left corners of the pixels of an edge's dashes: squares of side `pixel` on the owner's
/// side of the line. The result is in screen pixels from the map's top left corner, for squares of
/// `tile` pixels, so the dashes stay where they are when the map scrolls and run on from one edge
/// to the next.
pub(crate) fn dashes(edge: &Edge, tile: Vec2, pixel: f32) -> impl Iterator<Item = Vec2> {
    let corner = vec2(edge.square.0 as f32, edge.square.1 as f32) * tile;
    let place = |(x, y): (i32, i32)| corner + vec2(x as f32, y as f32) * tile / 2.0;
    let (a, b) = (place(edge.from), place(edge.to));
    // Count along the longer axis, and step aside along the other.
    let wide = (b.x - a.x).abs() >= (b.y - a.y).abs();
    let turned = move |v: Vec2| if wide { v } else { vec2(v.y, v.x) };
    let (a, b) = (turned(a), turned(b));
    let aside = turned(vec2(edge.inward.0 as f32, edge.inward.1 as f32))
        .y
        .signum();
    let (low, high) = if a.x <= b.x { (a, b) } else { (b, a) };
    let slope = (high.y - low.y) / (high.x - low.x);
    let first = (low.x / pixel - 0.01).ceil() as i64;
    (first..)
        .map(move |n| (n, n as f32 * pixel))
        .take_while(move |&(_, u)| u < high.x - 0.01)
        .filter(|&(n, _)| n.rem_euclid(DASH + GAP) < DASH)
        .map(move |(_, u)| {
            let middle = u + pixel / 2.0;
            let v = low.y + slope * (middle - low.x) + aside * pixel / 2.0;
            turned(vec2(u, v - pixel / 2.0))
        })
}

/// What the borders of a plane were made from: the map's size and its cities with their owners.
type Source = (u32, u32, Vec<(Position, PlayerId)>);

/// The borders of each plane, made again only when its cities or their owners change.
#[derive(Default)]
pub(crate) struct BorderCache {
    planes: [Option<(Source, Rc<Vec<Edge>>)>; 2],
}

impl BorderCache {
    /// [`edges`] of the cities of `plane`.
    pub fn get(
        &mut self,
        plane: Plane,
        width: u32,
        height: u32,
        cities: Vec<(Position, PlayerId)>,
    ) -> Rc<Vec<Edge>> {
        let source = (width, height, cities);
        let kept = &mut self.planes[plane as usize];
        match kept {
            Some((made_from, edges)) if *made_from == source => Rc::clone(edges),
            _ => {
                let made = Rc::new(edges(width, height, &source.2));
                *kept = Some((source, Rc::clone(&made)));
                made
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::{App, HUMAN};
    use f4x_core::city::economy::{works, AREA_RADIUS};
    use std::collections::{HashMap, HashSet};

    const R: u32 = AREA_RADIUS as u32;
    const RIVAL: PlayerId = PlayerId(1);

    /// The size of a plane of the test game's map.
    fn size() -> (u32, u32) {
        let app = App::for_test();
        let map = app.game.map().expect("a map");
        (map.width(), map.height())
    }

    fn at(x: u32, y: u32) -> Position {
        Position {
            plane: Plane::Arcanus,
            x,
            y,
        }
    }

    /// An edge's ends in half squares of the whole map, in a fixed order.
    fn line(width: u32, e: &Edge) -> ((i32, i32), (i32, i32)) {
        let end = |(x, y): (i32, i32)| {
            (
                (2 * e.square.0 as i32 + x).rem_euclid(2 * width as i32),
                2 * e.square.1 as i32 + y,
            )
        };
        let (a, b) = (end(e.from), end(e.to));
        (a.min(b), a.max(b))
    }

    /// The sides of squares that bound the squares `inside` holds for, worked out square by
    /// square: each as two half sides.
    fn outline(
        width: u32,
        height: u32,
        inside: impl Fn(u32, u32) -> bool,
    ) -> HashSet<((i32, i32), (i32, i32))> {
        let mut out = HashSet::new();
        for y in 0..height {
            for x in 0..width {
                if !inside(x, y) {
                    continue;
                }
                let (left, top) = (2 * x as i32, 2 * y as i32);
                let w = 2 * width as i32;
                let open = [
                    (y == 0 || !inside(x, y - 1), (0, 0), (1, 0)),
                    (y + 1 == height || !inside(x, y + 1), (0, 2), (1, 0)),
                    (!inside((x + width - 1) % width, y), (0, 0), (0, 1)),
                    (!inside((x + 1) % width, y), (2, 0), (0, 1)),
                ];
                for (_, start, step) in open.into_iter().filter(|s| s.0) {
                    for n in 0..2 {
                        let end = |k: i32| {
                            (
                                (left + start.0 + k * step.0).rem_euclid(w),
                                top + start.1 + k * step.1,
                            )
                        };
                        let (a, b) = (end(n), end(n + 1));
                        out.insert((a.min(b), a.max(b)));
                    }
                }
            }
        }
        out
    }

    fn lines_of(width: u32, edges: &[Edge], owner: PlayerId) -> HashSet<((i32, i32), (i32, i32))> {
        edges
            .iter()
            .filter(|e| e.owner == owner)
            .map(|e| line(width, e))
            .collect()
    }

    #[test]
    fn a_city_is_outlined_round_the_squares_it_works_across_the_seam_and_at_the_poles() {
        let (w, h) = size();
        for city in [at(w / 2, h / 2), at(0, h / 2), at(w - 1, 0), at(3, h - 1)] {
            let made = edges(w, h, &[(city, HUMAN)]);
            let expected = outline(w, h, |x, y| works(w, city, at(x, y)));
            assert_eq!(lines_of(w, &made, HUMAN), expected, "{city:?}");
            assert_eq!(made.len(), expected.len(), "{city:?}: no line twice");
            // The line lies on the city's own square, with the land inward of it.
            for e in &made {
                assert!(works(w, city, at(e.square.0, e.square.1)), "{e:?}");
                let to_centre = (1 - e.from.0, 1 - e.from.1);
                let dot = to_centre.0 * e.inward.0 + to_centre.1 * e.inward.1;
                assert!(dot > 0, "{e:?}");
            }
        }
    }

    #[test]
    fn the_cities_of_one_owner_have_one_outline_whether_they_overlap_or_touch() {
        let (w, h) = size();
        let first = at(w / 2, h / 2);
        for apart in 1..=2 * R + 1 {
            let second = at(first.x + apart, first.y + 1);
            let made = edges(w, h, &[(first, HUMAN), (second, HUMAN)]);
            let expected = outline(w, h, |x, y| {
                works(w, first, at(x, y)) || works(w, second, at(x, y))
            });
            assert_eq!(lines_of(w, &made, HUMAN), expected, "{apart}");
            assert_eq!(made.len(), expected.len(), "{apart}");
        }
    }

    #[test]
    fn two_owners_whose_land_touches_both_draw_the_side_between_them() {
        let (w, h) = size();
        let first = at(w / 2, h / 2);
        let second = at(first.x + 2 * R + 1, first.y);
        let made = edges(w, h, &[(first, HUMAN), (second, RIVAL)]);
        for (owner, city) in [(HUMAN, first), (RIVAL, second)] {
            let expected = outline(w, h, |x, y| works(w, city, at(x, y)));
            assert_eq!(lines_of(w, &made, owner), expected, "{owner:?}");
        }
        let shared: Vec<_> = lines_of(w, &made, HUMAN)
            .intersection(&lines_of(w, &made, RIVAL))
            .copied()
            .collect();
        assert!(!shared.is_empty());
        for e in made.iter().filter(|e| shared.contains(&line(w, e))) {
            let expected = if e.owner == HUMAN { -1 } else { 1 };
            assert_eq!(e.inward, (expected, 0), "{e:?}");
        }
    }

    /// The pieces of a square's border that run from its centre, for each owner.
    fn cuts(edges: &[Edge], square: Position) -> HashMap<PlayerId, HashSet<(i32, i32)>> {
        let mut out: HashMap<PlayerId, HashSet<(i32, i32)>> = HashMap::new();
        for e in edges {
            if e.square == (square.x, square.y) && e.from == CENTRE {
                out.entry(e.owner).or_default().insert(e.to);
            }
        }
        out
    }

    #[test]
    fn a_square_two_owners_work_is_cut_through_its_middle_the_way_their_land_meets() {
        let (w, h) = size();
        let first = at(w / 2, h / 2);
        let r = R as i32;
        // Where the second city is, and the two ends of the cut.
        type Case = ((i32, i32), [(i32, i32); 2]);
        let cases: [Case; 8] = [
            ((2 * r, 0), [(1, 0), (1, 2)]),
            ((-2 * r, 0), [(1, 0), (1, 2)]),
            ((0, 2 * r), [(0, 1), (2, 1)]),
            ((0, -2 * r), [(0, 1), (2, 1)]),
            ((2 * r, r), [(0, 2), (2, 0)]),
            ((-2 * r, -r), [(0, 2), (2, 0)]),
            ((2 * r, -r), [(0, 0), (2, 2)]),
            ((r, 2 * r), [(0, 2), (2, 0)]),
        ];
        for ((dx, dy), ends) in cases {
            let second = at(
                first.x.checked_add_signed(dx).expect("on the map"),
                first.y.checked_add_signed(dy).expect("on the map"),
            );
            let made = edges(w, h, &[(first, HUMAN), (second, RIVAL)]);
            // The square half way between the cities.
            let middle = at(
                first.x.checked_add_signed(dx / 2).expect("on the map"),
                first.y.checked_add_signed(dy / 2).expect("on the map"),
            );
            assert!(works(w, first, middle) && works(w, second, middle));
            let cut = cuts(&made, middle);
            let ends: HashSet<_> = ends.into_iter().collect();
            assert_eq!(cut.get(&HUMAN), Some(&ends), "{dx},{dy}");
            assert_eq!(cut.get(&RIVAL), Some(&ends), "{dx},{dy}");
            // The two borders lie on opposite sides of the cut.
            for e in made
                .iter()
                .filter(|e| e.square == (middle.x, middle.y) && e.from == CENTRE)
            {
                let toward = |city: Position| {
                    e.inward.0 * (city.x as i32 - middle.x as i32)
                        + e.inward.1 * (city.y as i32 - middle.y as i32)
                };
                let (own, other) = match e.owner == HUMAN {
                    true => (first, second),
                    false => (second, first),
                };
                assert!(toward(own) > 0 && toward(other) < 0, "{dx},{dy}: {e:?}");
            }
        }
    }

    /// Every owner's border is made of closed lines: an even number of its pieces meets at every
    /// point, but on the top and bottom of the map no less than elsewhere.
    fn assert_closed(width: u32, made: &[Edge]) {
        let mut ends: HashMap<(PlayerId, (i32, i32)), u32> = HashMap::new();
        for e in made {
            let (a, b) = line(width, e);
            *ends.entry((e.owner, a)).or_default() += 1;
            *ends.entry((e.owner, b)).or_default() += 1;
        }
        for (point, count) in ends {
            assert_eq!(count % 2, 0, "{point:?}");
        }
    }

    #[test]
    fn the_borders_of_crowded_cities_of_many_owners_are_closed_lines() {
        let (w, h) = size();
        // Rows of cities closer than any game allows, of three owners.
        for gap in 1..=2 * R + 1 {
            let cities: Vec<_> = (0..24u32)
                .map(|n| {
                    let (column, row) = (n % 6, n / 6);
                    let city = at((column * gap + row) % w, 2 + row * gap + column % 2);
                    (city, PlayerId((n % 3) as u8))
                })
                .collect();
            assert_closed(w, &edges(w, h, &cities));
        }
    }

    #[test]
    fn the_borders_of_a_new_games_cities_lie_on_squares_their_owner_works() {
        let app = App::for_test();
        let (w, h) = size();
        for plane in [Plane::Arcanus, Plane::Myrror] {
            let cities = app.cities_with_owners(plane);
            assert!(!cities.is_empty(), "{plane:?}");
            let made = edges(w, h, &cities);
            assert_closed(w, &made);
            for e in &made {
                let square = Position {
                    plane,
                    x: e.square.0,
                    y: e.square.1,
                };
                assert!(
                    cities
                        .iter()
                        .any(|&(city, owner)| owner == e.owner && works(w, city, square)),
                    "{e:?}"
                );
            }
        }
    }

    #[test]
    fn a_planes_borders_are_made_again_only_when_its_cities_or_their_owners_change() {
        let (w, h) = size();
        let mut cache = BorderCache::default();
        let city = at(w / 2, h / 2);
        let first = cache.get(Plane::Arcanus, w, h, vec![(city, HUMAN)]);
        cache.get(Plane::Myrror, w, h, Vec::new());
        let again = cache.get(Plane::Arcanus, w, h, vec![(city, HUMAN)]);
        assert!(Rc::ptr_eq(&first, &again));
        let taken = cache.get(Plane::Arcanus, w, h, vec![(city, RIVAL)]);
        assert!(taken.iter().all(|e| e.owner == RIVAL) && !taken.is_empty());
        let razed = cache.get(Plane::Arcanus, w, h, Vec::new());
        assert!(razed.is_empty());
    }

    #[test]
    fn the_line_is_dashes_of_two_pixels_inside_it_and_two_owners_dashes_touch() {
        let tile = vec2(80.0, 72.0);
        let pixel = 4.0;
        let edge = |from, to, inward| Edge {
            owner: HUMAN,
            square: (1, 1),
            from,
            to,
            inward,
        };
        // The top side of a square: from x 80 to 160 on the line y 72, pixels below it, two
        // drawn and one left out, in step across the two halves of the side.
        let top: Vec<_> = [((0, 0), (1, 0)), ((1, 0), (2, 0))]
            .into_iter()
            .flat_map(|(a, b)| dashes(&edge(a, b, (0, 1)), tile, pixel))
            .collect();
        let expected: Vec<_> = [21, 22, 24, 25, 27, 28, 30, 31, 33, 34, 36, 37, 39]
            .map(|n| vec2(n as f32 * pixel, 72.0))
            .to_vec();
        assert_eq!(top, expected);
        // Both sides of a cut: straight and diagonal.
        for (to, inward) in [((1, 2), (1, 0)), ((2, 0), (1, 1))] {
            let one: Vec<_> = dashes(&edge(CENTRE, to, inward), tile, pixel).collect();
            let other: Vec<_> =
                dashes(&edge(CENTRE, to, (-inward.0, -inward.1)), tile, pixel).collect();
            assert!(!one.is_empty());
            assert_eq!(one.len(), other.len());
            for (a, b) in one.iter().zip(&other) {
                let gap = (*a - *b).abs();
                assert!(
                    (gap.x - pixel).abs() < 0.01 && gap.y < 0.01
                        || (gap.y - pixel).abs() < 0.01 && gap.x < 0.01,
                    "{a} {b}"
                );
            }
        }
    }
}
