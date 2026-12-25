//! Shortest ways over a grid of costs; knows nothing of units or rules.

use f4x_def::half_int::HalfInt;

/// A square of one plane, by its column and row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Square {
    pub x: u32,
    pub y: u32,
}

pub type Cost = HalfInt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Road {
    #[default]
    None,
    Plain,
    Enchanted,
}

const NONE: u32 = u32::MAX;

const AROUND: &[(i32, i32)] = &[
    (-1, -1),
    (0, -1),
    (1, -1),
    (-1, 0),
    (1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathGridError {
    Empty,
    Size { expected: usize, got: usize },
    Mismatch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Costs {
    pub enter: Vec<Option<Cost>>,
    pub by_road: Vec<Option<Cost>>,
    pub by_enchanted_road: Vec<Option<Cost>>,
}

impl Costs {
    pub fn with_ordinary_roads(enter: Vec<Option<Cost>>) -> Self {
        let by = |cost: Cost| enter.iter().map(|e| e.map(|_| cost)).collect();
        Self {
            by_road: by(Cost::HALF),
            by_enchanted_road: by(Cost::ZERO),
            enter,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PathGrid {
    width: u32,
    height: u32,
    costs: Costs,
    roads: Vec<Road>,
    rivers: Vec<bool>,
    diagonal_extra: bool,
    region: std::cell::OnceCell<Vec<u32>>,
    min_step: Cost,
    max_step: Cost,
}

impl PartialEq for PathGrid {
    fn eq(&self, other: &Self) -> bool {
        (
            self.width,
            self.height,
            self.diagonal_extra,
            &self.costs,
            &self.roads,
            &self.rivers,
        ) == (
            other.width,
            other.height,
            other.diagonal_extra,
            &other.costs,
            &other.roads,
            &other.rivers,
        )
    }
}

impl Eq for PathGrid {}

impl PathGrid {
    pub fn new(
        width: u32,
        height: u32,
        costs: Costs,
        roads: Vec<Road>,
        diagonal_extra: bool,
    ) -> Result<Self, PathGridError> {
        if width == 0 || height == 0 {
            return Err(PathGridError::Empty);
        }
        let expected = width as usize * height as usize;
        for got in [
            costs.enter.len(),
            costs.by_road.len(),
            costs.by_enchanted_road.len(),
            roads.len(),
        ] {
            if got != expected {
                return Err(PathGridError::Size { expected, got });
            }
        }
        let mut grid = Self {
            width,
            height,
            costs,
            roads,
            rivers: Vec::new(),
            diagonal_extra,
            region: std::cell::OnceCell::new(),
            min_step: Cost::ZERO,
            max_step: Cost::ZERO,
        };
        grid.measure();
        Ok(grid)
    }

    pub fn with_rivers(mut self, rivers: Vec<bool>) -> Self {
        if rivers.len() == self.squares() {
            self.rivers = rivers;
            self.measure();
        }
        self
    }

    fn river(&self, square: Square) -> bool {
        self.rivers.get(self.slot(square)).copied().unwrap_or(false)
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn squares(&self) -> usize {
        self.costs.enter.len()
    }

    /// Every square, row by row: the order of the lists of costs, roads and rivers.
    pub fn all(&self) -> impl Iterator<Item = Square> {
        let (width, height) = (self.width, self.height);
        (0..height).flat_map(move |y| (0..width).map(move |x| Square { x, y }))
    }

    /// Where the lists hold a square.
    fn slot(&self, square: Square) -> usize {
        square.y as usize * self.width as usize + square.x as usize
    }

    pub fn is_blocked(&self, square: Square) -> bool {
        self.costs.enter[self.slot(square)].is_none()
    }

    pub fn step_cost(&self, from: Square, to: Square) -> Option<Cost> {
        self.step(from, to, from.x != to.x && from.y != to.y)
    }

    fn step(&self, from: Square, to: Square, diagonal: bool) -> Option<Cost> {
        let i = self.slot(to);
        self.costs.enter[i]?;
        let cost = match (self.roads[self.slot(from)], self.roads[i]) {
            (Road::None, _) | (_, Road::None) if self.river(from) && self.river(to) => {
                self.costs.enter[i]
                    .zip(self.costs.by_road[i])
                    .map(|(a, b)| a.min(b))
            }
            (Road::None, _) | (_, Road::None) => self.costs.enter[i],
            (Road::Enchanted, Road::Enchanted) => self.costs.by_enchanted_road[i],
            _ => self.costs.by_road[i],
        }?;
        Some(if diagonal && self.diagonal_extra {
            cost + cost.half()
        } else {
            cost
        })
    }

    pub fn flat_step(&self, diagonal: bool) -> Cost {
        let flat = Cost::from_int(1).clamp(self.min_step, self.max_step.max(self.min_step));
        if diagonal && self.diagonal_extra {
            (flat + flat.half()).min(self.max_step.max(flat))
        } else {
            flat
        }
    }

    pub fn entry_step(&self, to: Square, diagonal: bool) -> Option<Cost> {
        let cost = self.costs.enter[self.slot(to)]?;
        Some(if diagonal && self.diagonal_extra {
            cost + cost.half()
        } else {
            cost
        })
    }

    pub fn region(&self, square: Square) -> Option<u32> {
        let r = self.regions()[self.slot(square)];
        (r != NONE).then_some(r)
    }

    pub fn maybe_reachable(&self, from: Square, to: Square) -> bool {
        if self.is_blocked(to) {
            return false;
        }
        match (self.region(from), self.region(to)) {
            (Some(a), Some(b)) => a == b,
            _ => true,
        }
    }

    fn measure(&mut self) {
        let (mut min, mut max) = (Cost::MAX, Cost::ZERO);
        let mut note = |cost: Option<Cost>| {
            if let Some(cost) = cost {
                min = min.min(cost);
                max = max.max(cost);
            }
        };
        for (square, &enter) in self.all().zip(&self.costs.enter) {
            let i = self.slot(square);
            if enter.is_none() {
                continue;
            }
            note(enter);
            if self.river(square) {
                note(self.costs.by_road[i]);
            }
            match self.roads[i] {
                Road::None => {}
                Road::Plain => note(self.costs.by_road[i]),
                Road::Enchanted => {
                    note(self.costs.by_road[i]);
                    note(self.costs.by_enchanted_road[i]);
                }
            }
        }
        if min == Cost::MAX {
            min = Cost::ZERO;
        }
        self.min_step = min;
        self.max_step = if self.diagonal_extra {
            max + max.half()
        } else {
            max
        };
    }

    pub fn slowest(parts: &[&PathGrid]) -> Result<Self, PathGridError> {
        let Some((first, rest)) = parts.split_first() else {
            return Err(PathGridError::Empty);
        };
        let mut costs = first.costs.clone();
        for part in rest {
            if (part.width, part.height, part.diagonal_extra)
                != (first.width, first.height, first.diagonal_extra)
                || part.roads != first.roads
                || part.rivers != first.rivers
            {
                return Err(PathGridError::Mismatch);
            }
            for (mine, theirs) in [
                (&mut costs.enter, &part.costs.enter),
                (&mut costs.by_road, &part.costs.by_road),
                (&mut costs.by_enchanted_road, &part.costs.by_enchanted_road),
            ] {
                for (m, &t) in mine.iter_mut().zip(theirs) {
                    *m = m.zip(t).map(|(a, b)| a.max(b));
                }
            }
        }
        Self::new(
            first.width,
            first.height,
            costs,
            first.roads.clone(),
            first.diagonal_extra,
        )
        .map(|grid| {
            if first.rivers.is_empty() {
                grid
            } else {
                grid.with_rivers(first.rivers.clone())
            }
        })
    }

    fn regions(&self) -> &[u32] {
        self.region.get_or_init(|| self.label_regions())
    }

    fn label_regions(&self) -> Vec<u32> {
        let mut region = vec![NONE; self.squares()];
        let mut next = 0;
        let mut stack = Vec::new();
        for first in self.all() {
            if self.is_blocked(first) || region[self.slot(first)] != NONE {
                continue;
            }
            region[self.slot(first)] = next;
            stack.push(first);
            while let Some(here) = stack.pop() {
                for (there, _) in self.around(here) {
                    if !self.is_blocked(there) && region[self.slot(there)] == NONE {
                        region[self.slot(there)] = next;
                        stack.push(there);
                    }
                }
            }
            next += 1;
        }
        region
    }

    fn around(&self, square: Square) -> impl Iterator<Item = (Square, bool)> + '_ {
        AROUND.iter().filter_map(move |&(dx, dy)| {
            let y = square
                .y
                .checked_add_signed(dy)
                .filter(|&y| y < self.height)?;
            let x = match square.x.checked_add_signed(dx) {
                None => self.width - 1,
                Some(x) if x == self.width => 0,
                Some(x) => x,
            };
            let next = Square { x, y };
            (next != square).then_some((next, dx != 0 && dy != 0))
        })
    }

    fn estimate(&self, from: Square, to: Square) -> Cost {
        let dx = from.x.abs_diff(to.x);
        self.min_step * dx.min(self.width - dx).max(from.y.abs_diff(to.y)) as i32
    }
}

#[derive(Default)]
struct Buckets {
    ring: Vec<Vec<(Square, Cost)>>,
    key: u32,
    len: usize,
}

impl Buckets {
    fn bucket(cost: Cost) -> u32 {
        cost.raw().max(0) as u32
    }

    fn reset(&mut self, jump: Cost) {
        let size = Self::bucket(jump) as usize + 1;
        if self.ring.len() == size {
            self.ring.iter_mut().for_each(Vec::clear);
        } else {
            self.ring = vec![Vec::new(); size];
        }
        self.key = 0;
        self.len = 0;
    }

    fn push(&mut self, key: Cost, entry: (Square, Cost)) {
        let key = Self::bucket(key).max(self.key);
        let size = self.ring.len();
        self.ring[key as usize % size].push(entry);
        self.len += 1;
    }

    fn pop(&mut self) -> Option<(Square, Cost)> {
        if self.len == 0 {
            return None;
        }
        let size = self.ring.len();
        loop {
            if let Some(entry) = self.ring[self.key as usize % size].pop() {
                self.len -= 1;
                return Some(entry);
            }
            self.key += 1;
        }
    }
}

enum Back {
    Open,
    Met,
    ShutIn,
}

enum Goal<'a> {
    Square(Square),
    Any(&'a [Square]),
    Everything,
}

#[derive(Default)]
pub struct Searcher {
    width: u32,
    stamp: u32,
    mark: Vec<u32>,
    cost: Vec<Cost>,
    came: Vec<Square>,
    stop_mark: Vec<u32>,
    stop: Vec<bool>,
    settled: Vec<Square>,
    queue: Buckets,
    back_mark: Vec<u32>,
    back: std::collections::VecDeque<Square>,
}

impl Searcher {
    pub fn new() -> Self {
        Self::default()
    }

    fn begin(&mut self, grid: &PathGrid) {
        let squares = grid.squares();
        if self.mark.len() != squares {
            self.mark = vec![0; squares];
            self.cost = vec![Cost::ZERO; squares];
            self.came = vec![Square::default(); squares];
            self.back_mark = vec![0; squares];
            self.stop_mark = vec![0; squares];
            self.stop = vec![false; squares];
            self.stamp = 0;
        }
        self.stamp = self.stamp.wrapping_add(1);
        if self.stamp == 0 {
            self.mark.fill(0);
            self.stop_mark.fill(0);
            self.back_mark.fill(0);
            self.stamp = 1;
        }
        self.width = grid.width;
        self.settled.clear();
        self.back.clear();
        self.queue.reset(grid.max_step + grid.min_step);
    }

    fn slot(&self, square: Square) -> usize {
        square.y as usize * self.width as usize + square.x as usize
    }

    fn known(&self, square: Square) -> Option<Cost> {
        let i = self.slot(square);
        (self.mark[i] == self.stamp).then(|| self.cost[i])
    }

    /// A square the search starts from came from itself.
    fn set(&mut self, square: Square, cost: Cost, came: Square) {
        let i = self.slot(square);
        self.mark[i] = self.stamp;
        self.cost[i] = cost;
        self.came[i] = came;
    }

    fn came(&self, square: Square) -> Square {
        self.came[self.slot(square)]
    }

    fn stopped(&mut self, square: Square, stops: &impl Fn(Square) -> bool) -> bool {
        let i = self.slot(square);
        if self.stop_mark[i] != self.stamp {
            self.stop[i] = stops(square);
            self.stop_mark[i] = self.stamp;
        }
        self.stop[i]
    }

    fn look_back_from(&mut self, square: Square) {
        let i = self.slot(square);
        if self.back_mark[i] != self.stamp {
            self.back_mark[i] = self.stamp;
            self.back.push_back(square);
        }
    }

    /// Goes one square on from the target towards the start, so that a target that is shut in ends the search
    /// before all the land around the start is searched.
    fn look_back(
        &mut self,
        grid: &PathGrid,
        stops: &impl Fn(Square) -> bool,
        closed: &impl Fn(Square) -> bool,
        flat: &impl Fn(Square) -> bool,
    ) -> Back {
        let Some(here) = self.back.pop_front() else {
            return Back::ShutIn;
        };
        for (before, _) in grid.around(here) {
            if self.known(before).is_some() {
                return Back::Met;
            }
            if closed(before) || self.stopped(before, stops) {
                continue;
            }
            if !grid.is_blocked(before) || flat(before) {
                self.look_back_from(before);
            }
        }
        Back::Open
    }

    pub fn path(
        &mut self,
        grid: &PathGrid,
        from: Square,
        to: Square,
        stops: impl Fn(Square) -> bool,
        closed: impl Fn(Square) -> bool,
    ) -> Option<Vec<Square>> {
        if from == to || !grid.maybe_reachable(from, to) {
            return None;
        }
        self.path_over(grid, from, to, &stops, &closed, &|_| false)
    }

    pub fn path_flat(
        &mut self,
        grid: &PathGrid,
        from: Square,
        to: Square,
        stops: impl Fn(Square) -> bool,
        closed: impl Fn(Square) -> bool,
        flat: impl Fn(Square) -> bool,
    ) -> Option<Vec<Square>> {
        if from == to {
            return None;
        }
        self.path_over(grid, from, to, &stops, &closed, &flat)
    }

    fn path_over(
        &mut self,
        grid: &PathGrid,
        from: Square,
        to: Square,
        stops: &impl Fn(Square) -> bool,
        closed: &impl Fn(Square) -> bool,
        flat: &impl Fn(Square) -> bool,
    ) -> Option<Vec<Square>> {
        let end = self.run(grid, from, &Goal::Square(to), stops, closed, flat)?;
        let mut path = vec![end];
        let mut at = end;
        while self.came(at) != from {
            at = self.came(at);
            path.push(at);
        }
        path.reverse();
        Some(path)
    }

    pub fn reaches_any(
        &mut self,
        grid: &PathGrid,
        from: Square,
        targets: &[Square],
        stops: impl Fn(Square) -> bool,
    ) -> bool {
        if targets.contains(&from) {
            return true;
        }
        if !targets.iter().any(|&t| grid.maybe_reachable(from, t)) {
            return false;
        }
        self.run(grid, from, &Goal::Any(targets), &stops, &|_| false, &|_| {
            false
        })
        .is_some()
    }

    pub fn reaches_any_closed(
        &mut self,
        grid: &PathGrid,
        from: Square,
        targets: &[Square],
        stops: impl Fn(Square) -> bool,
        closed: impl Fn(Square) -> bool,
    ) -> bool {
        if targets.contains(&from) {
            return true;
        }
        if !targets.iter().any(|&t| grid.maybe_reachable(from, t)) {
            return false;
        }
        self.run(grid, from, &Goal::Any(targets), &stops, &closed, &|_| false)
            .is_some()
    }

    pub fn walk(
        &mut self,
        grid: &PathGrid,
        from: Square,
        targets: &[Square],
        stops: impl Fn(Square) -> bool,
    ) -> bool {
        self.walk_closed(grid, from, targets, stops, |_| false)
    }

    pub fn walk_closed(
        &mut self,
        grid: &PathGrid,
        from: Square,
        targets: &[Square],
        stops: impl Fn(Square) -> bool,
        closed: impl Fn(Square) -> bool,
    ) -> bool {
        let goal = if targets.is_empty() {
            Goal::Everything
        } else {
            Goal::Any(targets)
        };
        self.run(grid, from, &goal, &stops, &closed, &|_| false)
            .is_some()
    }

    pub fn settled(&self) -> &[Square] {
        &self.settled
    }

    fn run(
        &mut self,
        grid: &PathGrid,
        from: Square,
        goal: &Goal,
        stops: &impl Fn(Square) -> bool,
        closed: &impl Fn(Square) -> bool,
        flat: &impl Fn(Square) -> bool,
    ) -> Option<Square> {
        self.begin(grid);
        let aim = match goal {
            Goal::Square(to) => Some(*to),
            _ => None,
        };
        let guess = |square: Square| aim.map_or(Cost::ZERO, |to| grid.estimate(square, to));
        self.set(from, Cost::ZERO, from);
        self.queue.push(guess(from), (from, Cost::ZERO));
        let mut looks_back = false;
        if let Some(to) = aim {
            if closed(to) || (grid.is_blocked(to) && !flat(to)) {
                return None;
            }
            self.look_back_from(to);
            looks_back = true;
        }
        while let Some((here, spent)) = self.queue.pop() {
            if self.known(here).is_some_and(|best| spent > best) {
                continue;
            }
            match goal {
                Goal::Square(to) if *to == here => return Some(here),
                Goal::Square(_) => {}
                Goal::Any(targets) => {
                    self.settled.push(here);
                    if targets.contains(&here) {
                        return Some(here);
                    }
                }
                Goal::Everything => self.settled.push(here),
            }
            if looks_back {
                match self.look_back(grid, stops, closed, flat) {
                    Back::Open => {}
                    Back::Met => looks_back = false,
                    Back::ShutIn => return None,
                }
            }
            for (next, diagonal) in grid.around(here) {
                if closed(next) {
                    continue;
                }
                let is_goal = matches!(goal, Goal::Square(to) if *to == next);
                if !is_goal && self.stopped(next, stops) {
                    continue;
                }
                let step = if flat(next) {
                    Some(grid.flat_step(diagonal))
                } else if flat(here) {
                    grid.entry_step(next, diagonal)
                } else {
                    grid.step(here, next, diagonal)
                };
                let Some(step) = step else {
                    continue;
                };
                let total = spent + step;
                if self.known(next).is_none_or(|best| total < best) {
                    self.set(next, total, here);
                    self.queue.push(total + guess(next), (next, total));
                }
            }
        }
        None
    }

    pub fn distance_field(
        &mut self,
        grid: &PathGrid,
        targets: &[Square],
        stops: impl Fn(Square) -> bool,
    ) {
        self.begin(grid);
        for &t in targets {
            self.set(t, Cost::ZERO, t);
            self.queue.push(Cost::ZERO, (t, Cost::ZERO));
        }
        while let Some((here, spent)) = self.queue.pop() {
            if self.known(here).is_some_and(|best| spent > best) {
                continue;
            }
            if self.came(here) != here && self.stopped(here, &stops) {
                continue;
            }
            for (before, diagonal) in grid.around(here) {
                let Some(step) = grid.step(before, here, diagonal) else {
                    continue;
                };
                let total = spent + step;
                if self.known(before).is_none_or(|best| total < best) {
                    self.set(before, total, here);
                    self.queue.push(total, (before, total));
                }
            }
        }
    }

    pub fn distance(&self, square: Square) -> Option<Cost> {
        self.known(square)
    }
}
