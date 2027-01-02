//! The map: what is drawn, the sliding gate, the scenery around it, and the grid
//! of floors that says where one can walk.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::sync::Mutex;

use bevy::{
    math::{DVec2, DVec3},
    utils::default,
};
use image::RgbaImage;

use super::{fifteen_bit, resize, Glb, Prim};
use crate::data::{FencePanel, Map, MapTri, Texture, GROUND_CELL};
use crate::nav::Nav;
use crate::radar::Overview;

const S: f64 = 229.0; // PS1 units per metre

/// What the loader has to know about a map, in metres in the game
pub struct Site {
    pub file: &'static str,
    /// how much larger than in the file it is, and how far that is moved then
    scale: f64,
    shift: DVec3,
    /// the playable area
    x0: f64,
    x1: f64,
    z0: f64,
    z1: f64,
    /// how far beyond it things are still drawn
    view: f64,
    spawn: (f64, f64),
    /// of the collision grid
    cell: f64,
    /// the longest edge of what is drawn
    piece: f64,
    /// the size of the textures, and whether they get the PS1's few colours
    texels: u32,
    few_colours: bool,
    /// where the fog starts and ends, with one view and with two
    fog: [(f32, f32); 2],
    /// how large the parts are that it is drawn in
    chunk: f32,
    /// whether the file says what is seen from both sides, and there is sky over its roofs
    newer: bool,
}

/// The maps, in the order of `maps::MAPS`
pub const SITES: [Site; 3] = [
    Site {
        file: "deathmatch.glb",
        scale: 1.0,
        shift: DVec3::ZERO,
        x0: -95.0,
        x1: 110.0,
        z0: -45.0,
        z1: 78.0,
        view: 40.0,
        spawn: (105.0, 16.0),
        cell: 0.4,
        piece: 8.0,
        texels: 64,
        few_colours: true,
        fog: [(1450.0, 7000.0), (1000.0, 6000.0)],
        chunk: 24.0,
        newer: false,
    },
    Site {
        file: "city.glb",
        scale: 1.0,
        // (its middle, so that the numbers stay small)
        shift: DVec3::new(165.0, 0.0, 178.0),
        x0: -338.0,
        x1: 338.0,
        z0: -338.0,
        z1: 338.0,
        view: 8.0,
        spawn: (85.0, 150.0),
        cell: 0.5,
        piece: 16.0,
        texels: 64,
        few_colours: true,
        fog: [(9000.0, 36000.0), (7000.0, 26000.0)],
        chunk: 64.0,
        newer: true,
    },
    Site {
        file: "city2.glb",
        scale: 18.0,
        shift: DVec3::ZERO,
        x0: -140.0,
        x1: 140.0,
        z0: -140.0,
        z1: 140.0,
        view: 30.0,
        spawn: (0.0, 3.0),
        cell: 0.4,
        piece: 12.0,
        texels: 2048,
        few_colours: false,
        fog: [(9000.0, 32000.0), (7000.0, 26000.0)],
        chunk: 64.0,
        newer: true,
    },
];
const BODY_HEIGHT: f64 = 1.5;
const OPEN: f64 = 1e9;
/// How high what one can jump onto is at most, over where one jumps
const LEDGE: f64 = 1.1;
const FLOOR: f64 = 0.7; // how level a floor is at least: about 45 degrees
const TREES: [&str; 5] = ["BarkDecidious", "Trees_04", "Trees_05", "Trees", "Trees_01"];
/// Only for show: one walks through these
const SCENERY: [&str; 7] = [
    "Background",
    "Background_01",
    "GrassTall",
    "NaturePlants",
    "NaturePlants_01",
    "NaturePlants_04",
    "NaturePlants_05",
];

#[derive(Clone, Copy)]
struct Tri {
    v: [DVec3; 3],
    u: [DVec2; 3],
    material: usize,
}

impl Site {
    fn inside(&self, c: DVec3) -> bool {
        self.x0 < c.x && c.x < self.x1 && self.z0 < c.z && c.z < self.z1
    }

    /// Whether a box reaches into the playable area, or closer to it than "by"
    fn touches(&self, (lo, hi): (DVec3, DVec3), by: f64) -> bool {
        hi.x > self.x0 - by && lo.x < self.x1 + by && hi.z > self.z0 - by && lo.z < self.z1 + by
    }
}

fn bounds<'a>(points: impl Iterator<Item = &'a DVec3>) -> (DVec3, DVec3) {
    points.fold((DVec3::MAX, DVec3::MIN), |(lo, hi), &p| (lo.min(p), hi.max(p)))
}

/// Cut into small pieces, keeping those that can be seen
fn split(site: &Site, t: Tri, out: &mut Vec<Tri>) {
    if !site.touches(bounds(t.v.iter()), site.view) {
        return;
    }
    let edge = |i: usize| t.v[i].distance(t.v[(i + 1) % 3]);
    let longest = (1..3).fold(0, |best, i| if edge(i) > edge(best) { i } else { best });
    if edge(longest) <= site.piece {
        out.push(t);
        return;
    }
    let (a, b, c) = (longest, (longest + 1) % 3, (longest + 2) % 3);
    let mv = (t.v[a] + t.v[b]) / 2.0;
    let mu = (t.u[a] + t.u[b]) / 2.0;
    split(site, Tri { v: [t.v[a], mv, t.v[c]], u: [t.u[a], mu, t.u[c]], ..t }, out);
    split(site, Tri { v: [mv, t.v[b], t.v[c]], u: [mu, t.u[b], t.u[c]], ..t }, out);
}

/// Some plants' pictures have no see-through pixels, only a black background:
/// cut that out
fn cut_out_black(image: &mut RgbaImage) {
    if image.pixels().any(|p| p[3] < 255) {
        return;
    }
    for p in image.pixels_mut() {
        if p[0].max(p[1]).max(p[2]) < 16 {
            p[3] = 0;
        }
    }
}

/// In the PS1's colours, with its see-through pixels: those under "cutoff"
fn map_texture(image: &RgbaImage, size: u32, cutoff: u8, few_colours: bool) -> Texture {
    let fitted = if image.width() == size && image.height() == size { image } else { &resize(image, size) };
    let rgba = fitted
        .pixels()
        .flat_map(|p| {
            if p[3] < cutoff {
                return [0; 4];
            }
            if !few_colours {
                return [p[0], p[1], p[2], 255];
            }
            let c = [0, 1, 2].map(|k| fifteen_bit(p[k]));
            let c = if c == [0; 3] { [8; 3] } else { c };
            [c[0], c[1], c[2], 255]
        })
        .collect();
    Texture { size, rgba }
}

/// What is in the way in one square of the grid, from below: where it starts and ends
/// and the highest floor in it
type Solid = Vec<[f64; 3]>;
/// Things that are this close above each other are one
const GAP: f64 = 0.35;

/// Something is in the way at a height: a floor or a wall
fn add_solid(solid: &mut Solid, y: f64, floor: bool) {
    let floor = if floor { y } else { -OPEN };
    let i = solid.iter().position(|s| y - s[1] <= GAP).unwrap_or(solid.len());
    match solid.get_mut(i) {
        Some(s) if s[0] - y <= GAP => {
            *s = [s[0].min(y), s[1].max(y), s[2].max(floor)];
            let top = s[1];
            if let Some(&above) = solid.get(i + 1).filter(|above| above[0] - top <= GAP) {
                solid[i] = [solid[i][0], above[1], solid[i][2].max(above[2])];
                solid.remove(i + 1);
            }
        }
        _ => solid.insert(i, [y, y, floor]),
    }
}

/// Places where a person fits there, each a floor and a ceiling
fn cell_spans(solid: &Solid) -> Vec<(f64, f64)> {
    (0..solid.len())
        .filter_map(|i| {
            let [_, top, floor] = solid[i];
            let ceiling = solid.get(i + 1).map_or(OPEN, |s| s[0]);
            (floor > top - 0.15 && ceiling - top >= BODY_HEIGHT).then_some((top, ceiling))
        })
        .collect()
}

/// Do something with every item on all of the processor's cores, in any order
fn side_by_side<T: Send>(items: Vec<T>, work: impl Fn(T) + Sync) {
    let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
    let queue = Mutex::new(items.into_iter());
    std::thread::scope(|scope| {
        for _ in 0..cores {
            scope.spawn(|| loop {
                let Some(next) = queue.lock().unwrap().next() else { break };
                work(next);
            });
        }
    });
}

/// The collision tables: see `floor_from` in game.rs
struct Grid {
    span_rows: Vec<i32>,
    span_runs: Vec<[i32; 2]>,
    span_start: Vec<i32>,
    spans: Vec<i32>,
    ledges: Vec<bool>,
    width: i32,
    height: i32,
    /// the floor height at the spawn point, which is y = 0 in the game
    start: f64,
}

/// Flood fill the floor from the spawn point
fn collision(site: &Site, solid: &[[DVec3; 3]], trunks: &[DVec3]) -> Grid {
    let &Site { x0, x1, z0, z1, cell, spawn, .. } = site;
    let width = ((x1 - x0) / cell) as i32;
    let height = ((z1 - z0) / cell) as i32;
    let cells = (width * height) as usize;
    let in_grid = |x: i32, z: i32| x >= 0 && x < width && z >= 0 && z < height;
    let slot = |x: i32, z: i32| (z * width + x) as usize;

    // Every triangle is sampled all over, in steps of half a square
    struct Sampled {
        v: [DVec3; 3],
        steps: i32,
        floor: bool,
        rows: (f64, f64),
    }
    let sampled: Vec<Sampled> = solid
        .iter()
        .filter_map(|&v| {
            let normal = (v[1] - v[0]).cross(v[2] - v[0]);
            let length = normal.length();
            let (lo, hi) = bounds(v.iter());
            if length < 1e-9 || !site.touches((lo, hi), 0.0) {
                return None;
            }
            let longest = v[0].distance(v[1]).max(v[0].distance(v[2])).max(v[1].distance(v[2]));
            Some(Sampled {
                v,
                steps: (longest / (cell / 2.0)) as i32 + 1,
                floor: normal.y.abs() / length > FLOOR,
                rows: ((lo.z - z0) / cell, (hi.z - z0) / cell),
            })
        })
        .collect();
    let mut in_way = vec![Solid::new(); cells];
    // (the lowest floor in each square)
    let mut lowest = vec![f64::MAX; cells];
    // Each core takes some rows of squares at a time
    const BAND: usize = 32;
    let band = BAND * width as usize;
    let bands = in_way.chunks_mut(band).zip(lowest.chunks_mut(band)).enumerate().collect();
    side_by_side(bands, |(number, (in_way, lowest))| {
        let first = (number * BAND) as i32;
        let end = first + (in_way.len() / width as usize) as i32;
        // (a little more, as they round towards 0)
        let (from, to) = (first as f64 - 1.5, end as f64 + 0.5);
        for &Sampled { v, steps, floor, rows } in &sampled {
            if rows.1 < from || rows.0 > to {
                continue;
            }
            let (across, down) = (v[1] - v[0], v[2] - v[0]);
            for j in 0..=steps {
                let b = j as f64 / steps as f64;
                // which of this line's samples can be in these rows
                let start = (v[0].z + down.z * b - z0) / cell;
                let step = across.z / cell / steps as f64;
                let (mut low, mut high) = (0, steps - j);
                if step.abs() > 1e-9 {
                    let ends = [(from - start) / step, (to - start) / step];
                    low = low.max((ends[0].min(ends[1]) as i32).saturating_sub(1));
                    high = high.min((ends[0].max(ends[1]) as i32).saturating_add(1));
                } else if start < from || start > to {
                    continue;
                }
                for i in low..=high {
                    let p = v[0] + across * (i as f64 / steps as f64) + down * b;
                    let (x, z) = (((p.x - x0) / cell) as i32, ((p.z - z0) / cell) as i32);
                    if x < 0 || x >= width || z < first || z >= end {
                        continue;
                    }
                    let i = slot(x, z - first);
                    add_solid(&mut in_way[i], p.y, floor);
                    if floor {
                        lowest[i] = lowest[i].min(p.y);
                    }
                }
            }
        }
    });
    for c in trunks {
        let (x, z) = (((c.x - x0) / cell) as i32, ((c.z - z0) / cell) as i32);
        if in_grid(x, z) {
            let count = (15.0_f64 / 0.2).ceil() as i32;
            (0..count).for_each(|k| add_solid(&mut in_way[slot(x, z)], c.y - 12.0 + k as f64 * 0.2, false));
        }
    }

    let spans: Vec<Vec<(f64, f64)>> = in_way.iter().map(cell_spans).collect();
    // from a floor at "h": up to 0.5 m higher, or any distance down
    let step_to = |i: usize, h: f64| {
        let top = spans[i].iter().rev().find(|s| s.0 <= h + 0.5)?;
        (top.1 >= h + 1.4).then_some(*top)
    };
    // or what somebody gets onto who jumps, if there is room over them for that
    let jump_to = |i: usize, (h, ceiling): (f64, f64)| {
        let onto = spans[i].iter().filter(move |s| s.0 > h + 0.5 && s.0 <= h + LEDGE);
        onto.filter(move |s| ceiling >= s.0 + 1.4).copied()
    };

    let (sx, sz) = (((spawn.0 - x0) / cell) as i32, ((spawn.1 - z0) / cell) as i32);
    lowest.retain(|&y| y < f64::MAX);
    lowest.sort_by(f64::total_cmp);
    let ground = (lowest[(lowest.len() - 1) / 2] + lowest[lowest.len() / 2]) / 2.0;
    let first = *spans[slot(sx, sz)]
        .iter()
        .min_by(|a, b| (a.0 - ground).abs().total_cmp(&(b.0 - ground).abs()))
        .expect("somewhere to stand at the spawn point");
    let start = first.0;

    // First where one walks, and then also where one only jumps
    let mut reach = vec![Vec::<(f64, f64)>::new(); cells];
    let mut jumped = vec![Vec::<(f64, f64)>::new(); cells];
    reach[slot(sx, sz)].push(first);
    let mut walked = vec![(sx, sz, first)];
    for jumps in [false, true] {
        let mut todo = VecDeque::from(walked.clone());
        while let Some((x, z, here)) = todo.pop_front() {
            for (nx, nz) in [(x - 1, z), (x + 1, z), (x, z - 1), (x, z + 1)] {
                if !in_grid(nx, nz) {
                    continue;
                }
                let i = slot(nx, nz);
                let onto = jumps.then(|| jump_to(i, here)).into_iter().flatten();
                for s in step_to(i, here.0).into_iter().chain(onto) {
                    if reach[i].contains(&s) || jumped[i].contains(&s) {
                        continue;
                    }
                    if jumps {
                        jumped[i].push(s);
                    } else {
                        reach[i].push(s);
                        walked.push((nx, nz, s));
                    }
                    todo.push_back((nx, nz, s));
                }
            }
        }
    }

    // Heights in tenths of a metre; identical squares share their list
    let level = |y: f64| ((y - start) * 10.0).round_ties_even().clamp(-127.0, 126.0) as i32;
    let mut lists: HashMap<Vec<(i32, i32, bool)>, i32> = HashMap::from([(Vec::new(), 0)]);
    let mut keys = vec![Vec::new()];
    let mut key: Vec<(i32, i32, bool)> = Vec::new();
    let mut runs = Vec::new();
    let mut rows = vec![0];
    for row in 0..height {
        let z = height - 1 - row; // row 0 = smallest PS1 z
        let mut last = None;
        for x in 0..width {
            let i = slot(x, z);
            let mut here: Vec<_> = reach[i].iter().map(|&(f, c)| (f, c, false)).collect();
            here.extend(jumped[i].iter().map(|&(f, c)| (f, c, true)));
            here.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
            key.clear();
            key.extend(here.iter().map(|&(f, c, j)| (level(f), if c >= OPEN { 127 } else { level(c) }, j)));
            // (mostly the same as the one before)
            let index = match last.filter(|&index| keys[index as usize] == key) {
                Some(index) => index,
                None => *lists.entry(key.clone()).or_insert_with(|| {
                    keys.push(key.clone());
                    keys.len() as i32 - 1
                }),
            };
            if last != Some(index) {
                runs.push([x, index]);
                last = Some(index);
            }
        }
        rows.push(runs.len() as i32);
    }
    let mut starts = vec![0];
    let (mut levels, mut ledges) = (Vec::new(), Vec::new());
    for key in &keys {
        for &(f, c, jumped) in key {
            levels.extend([f, c]);
            ledges.push(jumped);
        }
        starts.push(levels.len() as i32 / 2);
    }
    Grid { span_rows: rows, span_runs: runs, span_start: starts, spans: levels, ledges, width, height, start }
}

/// The fence's pieces that hang together, by where their corners are
fn pieces(tris: &[Tri]) -> Vec<Vec<Tri>> {
    fn find(up: &mut [usize], mut i: usize) -> usize {
        while up[i] != i {
            up[i] = up[up[i]];
            i = up[i];
        }
        i
    }
    let mut corners: HashMap<[i64; 3], usize> = HashMap::new();
    let mut up: Vec<usize> = (0..tris.len()).collect();
    for (i, t) in tris.iter().enumerate() {
        for v in t.v {
            let key = [v.x, v.y, v.z].map(|c| (c * 500.0).round() as i64);
            let other = *corners.entry(key).or_insert(i);
            let (a, b) = (find(&mut up, i), find(&mut up, other));
            up[a] = b;
        }
    }
    let mut out: Vec<(usize, Vec<Tri>)> = Vec::new();
    for (i, t) in tris.iter().enumerate() {
        let root = find(&mut up, i);
        match out.iter_mut().find(|p| p.0 == root) {
            Some(piece) => piece.1.push(*t),
            None => out.push((root, vec![*t])),
        }
    }
    out.into_iter().map(|p| p.1).collect()
}

/// Sort the fence into panels, each a mesh with its rails and posts
fn panels(mesh: &[Tri], metal: &[Tri]) -> Vec<(DVec3, DVec3, f64, f64, Vec<Tri>)> {
    let box_of = |piece: &[Tri]| bounds(piece.iter().flat_map(|t| &t.v));
    let (large, small): (Vec<_>, Vec<_>) = pieces(mesh).into_iter().partition(|p| p.len() > 2);
    let mut out: Vec<_> = large
        .into_iter()
        .map(|piece| {
            let (lo, hi) = box_of(&piece);
            // the two corners furthest apart, seen from above
            let flat = |v: DVec3| DVec3::new(v.x, 0.0, v.z);
            let points: Vec<DVec3> = piece.iter().flat_map(|t| t.v).map(flat).collect();
            let far = |from: DVec3| {
                points.iter().copied().max_by(|a, b| a.distance(from).total_cmp(&b.distance(from))).unwrap()
            };
            let a = far(points[0]);
            let b = far(a);
            let base = ((a + b) / 2.0).with_y(lo.y);
            (base, (b - a).normalize(), a.distance(b) / 2.0, hi.y - lo.y, piece)
        })
        .collect();
    let mut posts = vec![[false; 2]; out.len()];
    for piece in small.into_iter().chain(pieces(metal)) {
        let (lo, hi) = box_of(&piece);
        let middle = (lo + hi) / 2.0;
        let post = hi.y - lo.y > 2.0;
        // (where two panels meet there are two posts, one for each)
        let nearest = (0..out.len())
            .filter_map(|i| {
                let (base, along, half, ..) = &out[i];
                let to = (middle - *base).with_y(0.0);
                let s = to.dot(*along);
                let end = (s > 0.0) as usize;
                let away = (to - *along * s).length() + (s.abs() - half).max(0.0);
                let score = away + if post { (s.abs() - half).abs() } else { s.abs() * 0.1 };
                (!post || !posts[i][end]).then_some((score, i, end))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let Some((_, i, end)) = nearest else { continue };
        if post {
            posts[i][end] = true;
        }
        out[i].4.extend(piece);
    }
    out
}

/// Whether a triangle and a square meet, seen from above
fn over_square(v: [DVec2; 3], lo: DVec2, size: f64) -> bool {
    let middle = lo + DVec2::splat(size / 2.0);
    (0..3).all(|i| {
        let (a, b) = (v[i], v[(i + 1) % 3]);
        let out = (b - a).perp();
        let sides = v.map(|p| (p - a).dot(out));
        let reach = (out.x.abs() + out.y.abs()) * size / 2.0;
        let at = (middle - a).dot(out);
        let (low, high) = sides.iter().fold((0.0f64, 0.0f64), |(l, h), &s| (l.min(s), h.max(s)));
        at + reach >= low && at - reach <= high
    })
}

pub fn load(glb: &Glb, site: &Site) -> Map {
    let name = |m: usize| glb.material(m).name().unwrap_or("").to_string();
    let mut prims = glb.prims();
    for p in prims.iter_mut().flat_map(|prim| &mut prim.pos) {
        *p = *p * site.scale + site.shift;
    }

    let mut tris = Vec::new(); // what is drawn
    let mut trees = Vec::new();
    let mut solid = Vec::new(); // for collision
    let mut gate = Vec::new(); // the sliding gate D_M
    let mut twin = Vec::new(); // and D_M.001, where it slides to
    let (mut mesh, mut metal) = (Vec::new(), Vec::new()); // the fence
    for prim in &prims {
        let material = prim.material;
        let each =
            prim.tris.iter().map(|t| Tri { v: t.map(|i| prim.pos[i]), u: t.map(|i| prim.uv[i]), material });
        if prim.node.starts_with("D_M_") {
            gate.extend(each);
            continue;
        }
        if prim.node.starts_with("Fence") {
            if name(material) == "Fence" {
                mesh.extend(each)
            } else {
                metal.extend(each)
            }
            continue;
        }
        if prim.node.starts_with("D_M.001_") {
            twin.extend(prim.pos.iter().copied());
        }
        let n = name(material);
        let tree = TREES.contains(&n.as_str());
        if tree {
            trees.push(prim);
        }
        if tree || SCENERY.contains(&n.as_str()) {
            tris.extend(each);
            continue;
        }
        for t in each {
            solid.push(t.v);
            tris.push(t);
        }
    }

    let mut drawn = Vec::new();
    for t in tris {
        if (t.v[1] - t.v[0]).cross(t.v[2] - t.v[0]).length() > 1e-9 {
            split(site, t, &mut drawn);
        }
    }

    // One bumps into trees' trunks: group the parts that stand on the same spot
    let middle = |p: &Prim| {
        let (lo, hi) = bounds(p.pos.iter());
        (lo + hi) / 2.0
    };
    let mut groups: Vec<(DVec3, Vec<&Prim>)> = Vec::new();
    for part in trees {
        let c = middle(part);
        match groups.iter_mut().find(|g| (c.x - g.0.x).hypot(c.z - g.0.z) < 1.5) {
            Some(group) => group.1.push(part),
            None => groups.push((c, vec![part])),
        }
    }
    let box_of = |parts: &[&Prim]| bounds(parts.iter().flat_map(|p| p.pos.iter()));
    let mut trunks = Vec::new();
    for (c, parts) in &groups {
        let (lo, hi) = box_of(parts);
        if site.inside(*c) && hi.y - lo.y >= 2.0 {
            trunks.push(*c);
        }
    }

    let mut moving = Vec::new();
    for t in gate {
        split(site, t, &mut moving);
    }

    let panels: Vec<_> = panels(&mesh, &metal)
        .into_iter()
        .map(|(base, along, half, height, piece)| {
            let mut parts = Vec::new();
            piece.into_iter().for_each(|t| split(site, t, &mut parts));
            (base, along, half, height, parts)
        })
        .collect();

    let used: BTreeSet<usize> =
        drawn.iter().chain(&moving).chain(panels.iter().flat_map(|p| &p.4)).map(|t| t.material).collect();
    let used: Vec<usize> = used.into_iter().collect();
    let plant = |m: usize| name(m).starts_with("NaturePlants");
    let scenery = |m: usize| TREES.contains(&name(m).as_str()) || SCENERY.contains(&name(m).as_str());
    let texture = |m: usize| {
        let mut image = glb.image(m);
        if plant(m) {
            cut_out_black(&mut image);
        }
        // the leaves are finer than the walls, and the forest behind is wide
        let size = match name(m) {
            n if n.starts_with("Background") => 256,
            _ if scenery(m) => 128,
            _ => site.texels,
        };
        let cutoff = if scenery(m) { glb.material(m).alpha_cutoff().unwrap_or(0.5) } else { 0.5 };
        map_texture(&image, size, (cutoff * 255.0) as u8 + 1, site.few_colours)
    };
    let mut textures: Vec<Texture> = used.iter().map(|_| default()).collect();
    side_by_side(used.iter().zip(&mut textures).collect(), |(&m, place)| *place = texture(m));
    let two_sided: Vec<bool> = used
        .iter()
        .map(|&m| {
            let material = glb.material(m);
            let both = site.newer && material.double_sided();
            both || plant(m) || material.alpha_mode() == gltf::material::AlphaMode::Mask
        })
        .collect();
    let edges: Vec<Option<f64>> =
        used.iter().zip(&textures).map(|(&m, t)| scenery(m).then_some(0.5 / t.size as f64)).collect();

    let grid = collision(site, &solid, &trunks);
    let ps = |v: DVec3| DVec3::new(v.x * S, -(v.y - grid.start) * S, -v.z * S);

    // The floors themselves, for standing exactly on them
    let mut ground = Vec::new();
    let mut ground_cells: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
    for v in &solid {
        let normal = (v[1] - v[0]).cross(v[2] - v[0]);
        if normal.length() < 1e-9
            || normal.y.abs() <= FLOOR * normal.length()
            || !site.touches(bounds(v.iter()), 0.0)
        {
            continue;
        }
        let v = v.map(|p| (ps(p) * DVec3::new(1.0, -1.0, 1.0)).as_vec3());
        let cells = |k: usize| {
            let low = v.iter().map(|p| p[k]).fold(f32::MAX, f32::min);
            let high = v.iter().map(|p| p[k]).fold(f32::MIN, f32::max);
            (low as i32 - 1).div_euclid(GROUND_CELL)..=(high as i32 + 1).div_euclid(GROUND_CELL)
        };
        for x in cells(0) {
            for z in cells(2) {
                // (long thin ones are over few of those that they go past)
                let flat = v.map(|p| DVec2::new(p.x as f64, p.z as f64));
                let size = GROUND_CELL as f64;
                if !over_square(flat, DVec2::new(x as f64, z as f64) * size - 1.0, size + 2.0) {
                    continue;
                }
                ground_cells.entry((x, z)).or_default().push(ground.len() as u32);
            }
        }
        ground.push(v);
    }

    let finish = |t: &Tri, ground: bool| {
        let tex = used.binary_search(&t.material).unwrap();
        let v = t.v.map(ps);
        let normal = (v[1] - v[0]).cross(v[2] - v[0]);
        let flat = ground && normal.y.abs() > 0.8 * normal.length();
        let terrain = flat && {
            let n = name(used[tex]);
            n.starts_with("Grass") || n.starts_with("Soil")
        };
        // whole repeats of the texture do not matter: keep the numbers small
        let base = t.u[0].min(t.u[1]).min(t.u[2]).floor();
        // Pictures that do not repeat stop half a pixel short of their edges, or the
        // bottom of a tree would show again above its top
        let mut u = t.u.map(|u| u - base);
        if let Some(edge) = edges[tex] {
            for k in 0..2 {
                if u.iter().all(|u| u[k] <= 1.001) {
                    u.iter_mut().for_each(|u| u[k] = u[k].clamp(edge, 1.0 - edge));
                }
            }
        }
        let order = [0, 2, 1]; // clockwise on screen = front, as on the PS1
        MapTri {
            pos: order.map(|i| super::units(v[i])),
            uv: order.map(|i| u[i].as_vec2().to_array()),
            tex,
            flags: two_sided[tex] as i32 * (ground as i32) + flat as i32 * 2 + terrain as i32 * 4,
        }
    };

    let (mut gate_lo, mut gate_hi) =
        bounds(moving.iter().flat_map(|t| t.v.map(ps)).collect::<Vec<_>>().iter());
    let twin: Vec<DVec3> = twin.into_iter().map(ps).collect();
    let mut slide = bounds(twin.iter()).0 - gate_lo;
    if moving.is_empty() {
        // no gate: one that nobody can be at
        (gate_lo, gate_hi, slide) = (DVec3::splat(1e7), DVec3::splat(-1e7), DVec3::ZERO);
    }
    let top = bounds(drawn.iter().flat_map(|t| &t.v)).1.y - grid.start;

    let mut map = Map {
        tris: drawn.iter().map(|t| finish(t, true)).collect(),
        gate: moving.iter().map(|t| finish(t, false)).collect(),
        fences: panels
            .iter()
            .map(|(base, along, half, height, parts)| FencePanel {
                base: (*base - DVec3::Y * grid.start).as_vec3(),
                along: along.as_vec3(),
                half: *half as f32,
                height: *height as f32,
                tris: parts.iter().map(|t| finish(t, true)).collect(),
            })
            .collect(),
        textures,
        span_rows: grid.span_rows,
        span_runs: grid.span_runs,
        span_start: grid.span_start,
        spans: grid.spans,
        ledges: grid.ledges,
        ground,
        ground_cells,
        grid_w: grid.width,
        grid_h: grid.height,
        grid_x0: (site.x0 * S).round() as i32,
        grid_z0: (-site.z1 * S).round() as i32,
        grid_cell_mm: (site.cell * S * 16.0).round() as i32,
        spawn_x: (site.spawn.0 * S) as i32,
        spawn_z: (-site.spawn.1 * S) as i32,
        height_unit: (S * 0.1).round() as i32,
        gate_x0: gate_lo.x as i32,
        gate_x1: gate_hi.x as i32,
        gate_z0: gate_lo.z as i32,
        gate_z1: gate_hi.z as i32,
        gate_slide: slide.z.round_ties_even() as i32,
        sky: if site.newer { ((top + 15.0) * S) as i32 } else { 127 * 23 + 4000 },
        fog: site.fog,
        chunk: site.chunk,
        overview: default(),
        nav: default(),
    };
    map.nav = Nav::of(&map);
    map.overview = Overview::of(&map);
    map
}
