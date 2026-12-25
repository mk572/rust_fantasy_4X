//! The turn of the battle view (task 450): the field seen from another side, a quarter turn at a
//! time.

use f4x_battle::map::layout::{EXTRA_X, W};
use f4x_battle::map::layout::{MAX_CGX_CITY, MAX_CGY_CITY, MIN_CGX_CITY, MIN_CGY_CITY, RIVER_TILE};
use f4x_battle::map::GRID_H;

const LAST_X: i32 = W - 1;
const FIRST_X: i32 = -EXTRA_X;
const LAST_Y: i32 = GRID_H - 1;
pub(crate) const SUM: i32 = (FIRST_X + LAST_X + LAST_Y) / 2;
pub(crate) const DIFF: i32 = (LAST_Y - FIRST_X - LAST_X) / 2;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Turn(u8);

impl Turn {
    pub(crate) const NONE: Self = Self(0);

    pub(crate) fn step(self, back: bool) -> Self {
        Self((self.0 + if back { 3 } else { 1 }) % 4)
    }

    pub(crate) fn quarters(self) -> u8 {
        self.0
    }

    pub(crate) fn cg_f(self, mut p: (f32, f32)) -> (f32, f32) {
        for _ in 0..self.0 {
            p = (SUM as f32 - p.1, p.0 + DIFF as f32);
        }
        p
    }

    pub(crate) fn cg(self, mut p: (i32, i32)) -> (i32, i32) {
        for _ in 0..self.0 {
            p = (SUM - p.1, p.0 + DIFF);
        }
        p
    }

    pub(crate) fn of_core(self, pos: (f32, f32)) -> (f32, f32) {
        self.cg_f(((W - 1) as f32 - pos.0, pos.1))
    }

    pub(crate) fn facing(self, facing: u8) -> u8 {
        (facing + 2 * self.0) % 8
    }

    pub(crate) fn sub(self, mut sub: (i32, i32)) -> (i32, i32) {
        for _ in 0..self.0 {
            sub = (15 - sub.1, sub.0);
        }
        sub
    }

    pub(crate) fn ring_shift(self) -> (i32, i32) {
        let a = self.cg((MIN_CGX_CITY, MIN_CGY_CITY));
        let b = self.cg((MAX_CGX_CITY, MAX_CGY_CITY));
        (a.0.min(b.0) - MIN_CGX_CITY, a.1.min(b.1) - MIN_CGY_CITY)
    }

    pub(crate) fn ring_cell(self, cell: (i32, i32)) -> (i32, i32) {
        let (dx, dy) = self.ring_shift();
        (cell.0 - dx, cell.1 - dy)
    }

    pub(crate) fn piece(self, mut piece: usize) -> usize {
        for _ in 0..self.0 {
            piece = match piece {
                0 => 1,
                1 => 0,
                2 => 3,
                3 => 4,
                4 => 5,
                5 => 2,
                other => other,
            };
        }
        piece
    }

    pub(crate) fn ground(self, tile: usize) -> usize {
        let river = RIVER_TILE as usize;
        match tile {
            8..=31 => {
                let (pair, variant) = ((tile - 8) / 2, (tile - 8) % 2);
                8 + 2 * self.edge(pair) + variant
            }
            32..=47 => 32 + self.rough(tile - 32),
            t if t >= river => river + (t - river) / 6 * 6 + self.piece((t - river) % 6),
            t => t,
        }
    }

    fn edge(self, mut pair: usize) -> usize {
        for _ in 0..self.0 {
            pair = EDGE_TURNED[pair];
        }
        pair
    }

    fn rough(self, mut variant: usize) -> usize {
        for _ in 0..self.0 {
            let (up, right, down, left) = ROUGH[variant];
            variant = rough_variant((left, up, right, down));
        }
        variant
    }
}

const ROUGH: [(bool, bool, bool, bool); 16] = [
    (false, false, true, false),
    (true, false, true, false),
    (false, true, false, false),
    (false, true, false, true),
    (true, true, true, true),
    (true, false, false, false),
    (false, false, false, true),
    (false, true, true, false),
    (false, true, true, true),
    (false, false, true, true),
    (true, true, true, false),
    (true, false, true, true),
    (true, true, false, false),
    (true, true, false, true),
    (true, false, false, true),
    (false, false, false, false),
];

#[expect(
    clippy::expect_used,
    reason = "the table has every combination of four"
)]
fn rough_variant(neighbours: (bool, bool, bool, bool)) -> usize {
    ROUGH
        .iter()
        .position(|&n| n == neighbours)
        .expect("every combination of four neighbours has a picture")
}

const EDGE_TURNED: [usize; 12] = [3, 5, 4, 6, 7, 8, 9, 10, 11, 0, 2, 1];

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_battle::map::layout::{self, DIRT, GRASS, H, ROUGH as ROUGH_GROUND};
    use rand::{RngExt, SeedableRng};

    #[test]
    fn a_quarter_turn_maps_cells_to_cells_and_four_of_them_are_none() {
        let field = |(x, y): (i32, i32)| (-EXTRA_X..W).contains(&x) && (0..GRID_H).contains(&y);
        for turn in 0..4u8 {
            let turn = Turn(turn);
            let mut seen = std::collections::HashSet::new();
            for y in 0..GRID_H {
                for x in -EXTRA_X..W {
                    let turned = turn.cg((x, y));
                    assert!(field(turned), "{turned:?}");
                    assert!(seen.insert(turned));
                }
            }
        }
        let mut turned = Turn::NONE;
        for _ in 0..4 {
            turned = turned.step(false);
        }
        assert_eq!(turned, Turn::NONE);
        assert_eq!(Turn::NONE.step(true).step(false), Turn::NONE);
    }

    #[test]
    fn the_playable_band_keeps_its_middle_on_the_screen() {
        let middle = ((W - 1 - EXTRA_X) as f32 / 2.0, (GRID_H - 1) as f32 / 2.0);
        for turn in 0..4u8 {
            assert_eq!(Turn(turn).cg_f(middle), middle);
        }
    }

    #[test]
    fn the_turned_band_is_inside_the_field_the_core_has_and_the_screen_shows() {
        let spots = |turn: Turn| -> std::collections::BTreeSet<(i32, i32)> {
            (0..GRID_H)
                .flat_map(|y| (-EXTRA_X..W).map(move |x| (x, y)))
                .map(|c| turn.cg(c))
                .collect()
        };
        for turn in 1..4u8 {
            assert_eq!(spots(Turn(turn)), spots(Turn::NONE));
        }
    }

    #[test]
    fn a_unit_looks_the_way_the_turned_view_shows_it() {
        for turn in 0..4u8 {
            let turn = Turn(turn);
            for (a, b) in [
                ((5, 5), (4, 4)),
                ((5, 5), (5, 4)),
                ((5, 5), (6, 4)),
                ((5, 5), (6, 5)),
                ((5, 5), (6, 6)),
                ((5, 5), (5, 6)),
                ((5, 5), (4, 6)),
                ((5, 5), (4, 5)),
            ] {
                let core = |p: (i32, i32)| {
                    let (x, y) = turn.of_core((p.0 as f32, p.1 as f32));
                    (20 - x as i32, y as i32)
                };
                assert_eq!(
                    crate::battle_anim::facing(core(a), core(b)),
                    turn.facing(crate::battle_anim::facing(a, b)),
                    "turn {} from {a:?} to {b:?}",
                    turn.quarters()
                );
            }
        }
    }

    #[test]
    fn a_tree_stays_on_the_same_spot_of_a_cell_turned() {
        for turn in 0..4u8 {
            let one = Turn(turn);
            let turned = one.sub((3, 12));
            assert!((0..16).contains(&turned.0) && (0..16).contains(&turned.1));
        }
        assert_eq!(Turn(1).sub((0, 0)), (15, 0));
        let mut sub = (2, 9);
        for _ in 0..4 {
            sub = Turn(1).sub(sub);
        }
        assert_eq!(sub, (2, 9));
    }

    #[test]
    fn the_walled_ring_turns_into_a_ring_of_the_same_size_in_its_turned_place() {
        for (ring, turn) in (0..=2u8).flat_map(|r| (0..4u8).map(move |t| (r, t))) {
            let turn = Turn(turn);
            let (dx, dy) = turn.ring_shift();
            let (xs, ys) = layout::wall_bounds(ring);
            let mut cells: Vec<(i32, i32)> = Vec::new();
            for y in ys.clone() {
                for x in xs.clone() {
                    let at = turn.cg((x, y));
                    cells.push(at);
                    let home = turn.ring_cell(at);
                    assert!(xs.contains(&home.0));
                    assert!(ys.contains(&home.1));
                    assert_eq!((at.0 - dx, at.1 - dy), home);
                }
            }
            cells.sort();
            cells.dedup();
            assert_eq!(cells.len(), xs.count() * ys.count());
        }
    }

    fn patches(seed: u64) -> Vec<u8> {
        let mut rng = rand_pcg::Pcg64Mcg::seed_from_u64(seed);
        let mut group = vec![GRASS; (W * H) as usize];
        for y in 4..=17 {
            for x in 4..=17 {
                group[(y * W + x) as usize] =
                    [GRASS, ROUGH_GROUND, DIRT, layout::RIVER][rng.random_range(0..4)];
            }
        }
        group
    }

    fn turned(group: &[u8]) -> Vec<u8> {
        let mut out = vec![GRASS; (W * H) as usize];
        for y in 0..H {
            for x in 0..W {
                let (tx, ty) = Turn(1).cg((x, y));
                if (0..W).contains(&tx) && (0..H).contains(&ty) {
                    out[(ty * W + tx) as usize] = group[(y * W + x) as usize];
                }
            }
        }
        out
    }

    fn sort_of(tile: usize) -> usize {
        match tile {
            0..=3 => 0,
            4..=7 => 4,
            8..=31 => 8 + (tile - 8) / 2 * 2,
            32..=47 => tile,
            t if t >= RIVER_TILE as usize => RIVER_TILE as usize + (t - RIVER_TILE as usize) % 6,
            t => t,
        }
    }

    #[test]
    fn the_pictures_of_the_ground_turn_into_the_pictures_the_generator_gives_the_turned_ground() {
        for seed in 0..40 {
            let group = patches(seed);
            let before = layout::tile_types(&group, &mut rand_pcg::Pcg64Mcg::seed_from_u64(1));
            let after =
                layout::tile_types(&turned(&group), &mut rand_pcg::Pcg64Mcg::seed_from_u64(2));
            for y in 5..=16 {
                for x in 5..=16 {
                    let (tx, ty) = Turn(1).cg((x, y));
                    let was = before[(y * W + x) as usize] as usize;
                    let rivers = [(0, -1), (1, 0), (0, 1), (-1, 0)]
                        .iter()
                        .filter(|&&(dx, dy)| {
                            group[((y + dy) * W + x + dx) as usize] == layout::RIVER
                        })
                        .count();
                    if was >= RIVER_TILE as usize && rivers != 2 {
                        continue;
                    }
                    if (8..32).contains(&was) {
                        let dirt =
                            |dx: i32, dy: i32| group[((y + dy) * W + x + dx) as usize] == DIRT;
                        let (u, r, d, l) = (dirt(0, -1), dirt(1, 0), dirt(0, 1), dirt(-1, 0));
                        let sides = [u, r, d, l].iter().filter(|&&b| b).count();
                        let corners = [(-1, -1), (1, -1), (-1, 1), (1, 1)]
                            .iter()
                            .filter(|&&(dx, dy)| dirt(dx, dy))
                            .count();
                        if sides >= 3 || (u && d) || (l && r) || (sides == 0 && corners > 1) {
                            continue;
                        }
                    }
                    let now = after[(ty * W + tx) as usize] as usize;
                    assert_eq!(
                        sort_of(Turn(1).ground(was)),
                        sort_of(now),
                        "seed {seed}, cell ({x}, {y}) picture {was}"
                    );
                }
            }
        }
    }

    #[test]
    fn four_turns_of_a_picture_are_the_picture_and_each_turn_is_a_permutation() {
        for tile in 0..100 {
            let mut t = tile;
            for _ in 0..4 {
                t = Turn(1).ground(t);
            }
            assert_eq!(t, tile);
        }
        for turn in 0..4u8 {
            let mut seen = [false; 6];
            for piece in 0..6 {
                seen[Turn(turn).piece(piece)] = true;
            }
            assert!(seen.iter().all(|&s| s));
        }
        assert_eq!(Turn(1).ground(8) % 2, 0);
        assert_eq!(Turn(1).ground(9) % 2, 1);
    }

    #[test]
    fn a_straight_river_turns_into_the_other_straight_and_a_bend_into_the_next_bend() {
        assert_eq!((Turn(1).piece(0), Turn(1).piece(1)), (1, 0));
        assert_eq!(Turn(2).piece(0), 0);
        assert_eq!(Turn(1).piece(2), 3);
        assert_eq!(Turn(2).piece(2), 4);
    }
}
