//! The squares of a map that somebody can stand on, and how one gets from one to another:
//! for the monster, which finds everybody, and for the notes, which have to be somewhere
//! that one can walk to.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use crate::data::Map;

/// The eight squares around one, those that are straight on first
const AROUND: [(i32, i32); 8] = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)];
/// What getting up something higher than a step costs, and for each tenth of a metre of
/// it. A square straight on costs 10
const CLIMB: u32 = 300;
const HIGHER: u32 = 100;
/// The sky, as a ceiling
const SKY: i32 = 127;

/// A place on the way: in the middle of a square, and on which floor
pub type Spot = (i32, i32, i32);

#[derive(Default)]
pub struct Nav {
    wide: i32,
    high: i32,
    x0: i32,
    z0: i32,
    cell: i32,
    /// where the floors of each square start in "floors"
    starts: Vec<u32>,
    /// and each of these, with its ceiling, the square it is in, and its number in the map
    floors: Vec<(i32, i32, u32, u32)>,
}

impl Nav {
    pub fn of(map: &Map) -> Nav {
        let mut nav = Nav {
            wide: map.grid_w,
            high: map.grid_h,
            x0: map.grid_x0,
            z0: map.grid_z0,
            cell: map.grid_cell_mm,
            starts: vec![0],
            floors: Vec::new(),
        };
        for row in 0..map.grid_h as usize {
            let runs = &map.span_runs[map.span_rows[row] as usize..map.span_rows[row + 1] as usize];
            for (i, &[from, list]) in runs.iter().enumerate() {
                let end = runs.get(i + 1).map_or(map.grid_w, |next| next[0]);
                for col in from..end {
                    let square = (row as i32 * map.grid_w + col) as u32;
                    for k in map.span_start[list as usize]..map.span_start[list as usize + 1] {
                        let at = k as usize * 2;
                        nav.floors.push((map.spans[at], map.spans[at + 1], square, k as u32));
                    }
                    nav.starts.push(nav.floors.len() as u32);
                }
            }
        }
        nav
    }

    /// How many squares there are
    pub fn squares(&self) -> usize {
        (self.wide * self.high) as usize
    }

    /// The square at a place
    pub fn square(&self, x: i32, z: i32) -> Option<usize> {
        let col = ((x - self.x0) * 16).div_euclid(self.cell);
        let row = ((z - self.z0) * 16).div_euclid(self.cell);
        self.at(col, row)
    }

    fn at(&self, col: i32, row: i32) -> Option<usize> {
        let inside = (0..self.wide).contains(&col) && (0..self.high).contains(&row);
        inside.then(|| (row * self.wide + col) as usize)
    }

    fn of_square(&self, square: usize) -> std::ops::Range<usize> {
        self.starts[square] as usize..self.starts[square + 1] as usize
    }

    fn place(&self, node: usize) -> (i32, i32) {
        let square = self.floors[node].2 as i32;
        (square % self.wide, square / self.wide)
    }

    pub fn spot(&self, node: usize) -> Spot {
        let (col, row) = self.place(node);
        let at = |n: i32, start: i32| start + (n * self.cell + self.cell / 2) / 16;
        (at(col, self.x0), at(row, self.z0), self.floors[node].0)
    }

    /// Whether there is something over it
    pub fn is_inside(&self, node: usize) -> bool {
        self.floors[node].1 != SKY
    }

    /// The floor nearest to a place, at "height" in tenths of a metre, if there is any
    /// not too far away
    pub fn nearest(&self, x: i32, z: i32, height: i32) -> Option<usize> {
        let col = ((x - self.x0) * 16).div_euclid(self.cell).clamp(0, self.wide - 1);
        let row = ((z - self.z0) * 16).div_euclid(self.cell).clamp(0, self.high - 1);
        for far in 0..40i32 {
            let ring = (-far..=far).flat_map(|a| (-far..=far).map(move |b| (a, b)));
            let ring = ring.filter(|(a, b)| a.abs().max(b.abs()) == far);
            let nodes = ring.filter_map(|(a, b)| self.at(col + a, row + b)).flat_map(|s| self.of_square(s));
            if let Some(best) = nodes.min_by_key(|&n| (self.floors[n].0 - height).abs()) {
                return Some(best);
            }
        }
        None
    }

    /// Where one is who walks from a floor to the next square, as `Game::floor_from` has it
    fn step(&self, node: usize, square: usize) -> Option<usize> {
        let from = self.floors[node].0;
        let to = self.of_square(square).rev().find(|&n| self.floors[n].0 <= from + 5)?;
        (self.floors[to].1 >= from + 14).then_some(to)
    }

    /// Every floor somebody can walk to from one, without jumping ("back": or from which one
    /// can walk there). Squares that are "shut" are walls
    pub fn walkable(&self, start: usize, back: bool, shut: &[bool]) -> Vec<bool> {
        let mut seen = vec![false; self.floors.len()];
        let mut todo = vec![start];
        seen[start] = true;
        while let Some(node) = todo.pop() {
            let (col, row) = self.place(node);
            for &(a, b) in &AROUND[..4] {
                let Some(square) = self.at(col + a, row + b).filter(|&s| !shut[s]) else { continue };
                let mut reach = |to: usize| {
                    if !std::mem::replace(&mut seen[to], true) {
                        todo.push(to);
                    }
                };
                if back {
                    let here = self.floors[node].2 as usize;
                    self.of_square(square).filter(|&n| self.step(n, here) == Some(node)).for_each(&mut reach);
                } else {
                    self.step(node, square).into_iter().for_each(&mut reach);
                }
            }
        }
        seen
    }

    /// The best way from one floor to another. It climbs where it has to, and "more" is
    /// what each square costs on top, where something is in the way
    pub fn way(&self, from: usize, to: usize, more: &[u32]) -> Vec<Spot> {
        let goal = self.place(to);
        let left = |node: usize| {
            let (c, r) = self.place(node);
            let (a, b) = ((c - goal.0).unsigned_abs(), (r - goal.1).unsigned_abs());
            // (a little too much, which looks at far less of the map, and the way is hardly
            // longer)
            (10 * a.max(b) + 4 * a.min(b)) * 3 / 2
        };
        let mut came = vec![(u32::MAX, u32::MAX); self.floors.len()];
        let mut open = BinaryHeap::from([Reverse((left(from), 0u32, from))]);
        came[from] = (0, from as u32);
        let mut done = vec![false; self.floors.len()];
        while let Some(Reverse((_, cost, node))) = open.pop() {
            if node == to {
                break;
            }
            // (each only once, even if there turns out to be a slightly better way to it)
            if std::mem::replace(&mut done[node], true) {
                continue;
            }
            let (col, row) = self.place(node);
            let (floor, ceiling, ..) = self.floors[node];
            let mut level = [false; 4];
            for (i, &(a, b)) in AROUND.iter().enumerate() {
                let Some(square) = self.at(col + a, row + b) else { continue };
                let mut reach = |next: usize, price: u32| {
                    let cost = cost + price + more[square];
                    if !done[next] && cost < came[next].0 {
                        came[next] = (cost, node as u32);
                        open.push(Reverse((cost + left(next), cost, next)));
                    }
                };
                let walk = self.step(node, square).filter(|&n| (self.floors[n].0 - floor).abs() <= 5);
                if i >= 4 {
                    // (not across corners)
                    let (x, z) = (if a > 0 { 0 } else { 1 }, if b > 0 { 2 } else { 3 });
                    if let Some(next) = walk.filter(|_| level[x] && level[z]) {
                        reach(next, 14);
                    }
                    continue;
                }
                level[i] = walk.is_some();
                if let Some(next) = self.step(node, square) {
                    reach(next, 10);
                }
                for next in self.of_square(square) {
                    let higher = self.floors[next].0 - floor;
                    if higher > 5 && ceiling.min(SKY) >= (self.floors[next].0 + 14).min(SKY) {
                        reach(next, CLIMB + HIGHER * higher as u32);
                    }
                }
            }
        }
        let mut way = Vec::new();
        let mut node = to;
        while node != from && came[node].0 != u32::MAX {
            way.push(self.spot(node));
            node = came[node].1 as usize;
        }
        way.reverse();
        way
    }
}

#[cfg(test)]
mod tests {
    use crate::data::{GameData, Map};

    /// How many floors there are, and how long the longest way takes to find
    fn measure(map: &Map) {
        let nav = &map.nav;
        let start = nav.nearest(map.spawn_x, map.spawn_z, 0).unwrap();
        let (x, z, floor) = nav.spot(start);
        assert!((x - map.spawn_x).abs() < 100 && (z - map.spawn_z).abs() < 100 && floor.abs() < 3);
        let more = vec![0; nav.squares()];
        let began = std::time::Instant::now();
        let (mut longest, mut found) = (0.0f32, 0);
        for i in 0..40 {
            let node = (i * 7919 * 13) % nav.floors.len();
            let now = std::time::Instant::now();
            let way = nav.way(start, node, &more);
            found += (node == start || way.last() == Some(&nav.spot(node))) as i32;
            longest = longest.max(now.elapsed().as_secs_f32());
        }
        // (a few are cut off as heights are rounded)
        assert!(found >= 37, "{found} of 40");
        println!(
            "{found} of 40, {} floors, {:?} for 40 ways, longest {longest}",
            nav.floors.len(),
            began.elapsed()
        );
    }

    #[test]
    fn one_gets_away_from_every_ledge() {
        let data = GameData::shared();
        let (map, nav) = (&data.map, &data.map.nav);
        let start = nav.nearest(map.spawn_x, map.spawn_z, 0).unwrap();
        let back = nav.walkable(start, true, &vec![false; nav.squares()]);
        let ledges: Vec<usize> = (0..back.len()).filter(|&n| map.ledges[nav.floors[n].3 as usize]).collect();
        assert!(ledges.len() > 50 && ledges.iter().all(|&n| back[n]));
    }

    #[test]
    fn there_is_a_way_to_everywhere() {
        measure(&GameData::shared().map);
    }

    #[test]
    fn there_is_one_in_the_cities_too() {
        std::thread::scope(|s| {
            for which in [1, 2] {
                s.spawn(move || measure(&crate::load::load_map(which).unwrap()));
            }
        });
    }
}
