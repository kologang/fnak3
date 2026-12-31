//! The map: what is drawn, the sliding gate, trees as crossed cutouts, and the
//! grid of floors that says where one can walk.

use std::collections::{BTreeSet, HashMap, VecDeque};

use bevy::math::{DVec2, DVec3};
use image::{Rgba, RgbaImage};

use super::{fifteen_bit, resize, Glb, Prim};
use crate::data::{Map, MapTri, Texture};

const S: f64 = 229.0; // PS1 units per metre
                      // playable area in map metres
const X0: f64 = -95.0;
const X1: f64 = 110.0;
const Z0: f64 = -45.0;
const Z1: f64 = 78.0;
const SPAWN: (f64, f64) = (105.0, 16.0);
const CELL: f64 = 0.4; // of the collision grid
const BODY_HEIGHT: f64 = 1.5;
const OPEN: f64 = 1e9;
const TREES: [&str; 5] = ["BarkDecidious", "Trees_04", "Trees_05", "Trees", "Trees_01"];
const SKIP: [&str; 7] = [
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

fn inside(c: DVec3) -> bool {
    X0 < c.x && c.x < X1 && Z0 < c.z && c.z < Z1
}

fn bounds<'a>(points: impl Iterator<Item = &'a DVec3>) -> (DVec3, DVec3) {
    points.fold((DVec3::MAX, DVec3::MIN), |(lo, hi), &p| (lo.min(p), hi.max(p)))
}

/// Cut into small pieces, keeping those within the playable area
fn split(t: Tri, out: &mut Vec<Tri>) {
    let (lo, hi) = bounds(t.v.iter());
    if !(hi.x > X0 && lo.x < X1 && hi.z > Z0 && lo.z < Z1) {
        return;
    }
    let edge = |i: usize| t.v[i].distance(t.v[(i + 1) % 3]);
    let longest = (1..3).fold(0, |best, i| if edge(i) > edge(best) { i } else { best });
    if edge(longest) <= 8.0 {
        if inside((t.v[0] + t.v[1] + t.v[2]) / 3.0) {
            out.push(t);
        }
        return;
    }
    let (a, b, c) = (longest, (longest + 1) % 3, (longest + 2) % 3);
    let mv = (t.v[a] + t.v[b]) / 2.0;
    let mu = (t.u[a] + t.u[b]) / 2.0;
    split(Tri { v: [t.v[a], mv, t.v[c]], u: [t.u[a], mu, t.u[c]], ..t }, out);
    split(Tri { v: [mv, t.v[b], t.v[c]], u: [mu, t.u[b], t.u[c]], ..t }, out);
}

/// Draw a tree side on, to stand in for all of them
fn render_tree(glb: &Glb, parts: &[&Prim], lo: DVec3, hi: DVec3) -> RgbaImage {
    const N: i32 = 64;
    let n = N as f64;
    let mut image = RgbaImage::new(N as u32, N as u32);
    let mut depth = vec![-1e9; (N * N) as usize];
    let mut textures = HashMap::new();
    for part in parts {
        let texture = textures.entry(part.material).or_insert_with(|| resize(&glb.image(part.material), 128));
        for t in &part.tris {
            let v = t.map(|i| part.pos[i]);
            let x = v.map(|p| (p.x - lo.x) / (hi.x - lo.x) * n);
            let y = v.map(|p| (hi.y - p.y) / (hi.y - lo.y) * n);
            let den = (y[1] - y[2]) * (x[0] - x[2]) + (x[2] - x[1]) * (y[0] - y[2]);
            if den.abs() < 1e-6 {
                continue;
            }
            let range = |c: [f64; 3]| {
                let low = c[0].min(c[1]).min(c[2]) as i32;
                let high = c[0].max(c[1]).max(c[2]) as i32;
                low.max(0)..(high + 1).min(N)
            };
            for py in range(y) {
                for px in range(x) {
                    let (cx, cy) = (px as f64 + 0.5, py as f64 + 0.5);
                    let a = ((y[1] - y[2]) * (cx - x[2]) + (x[2] - x[1]) * (cy - y[2])) / den;
                    let b = ((y[2] - y[0]) * (cx - x[2]) + (x[0] - x[2]) * (cy - y[2])) / den;
                    let c = 1.0 - a - b;
                    if a < 0.0 || b < 0.0 || c < 0.0 {
                        continue;
                    }
                    let uv = part.uv[t[0]] * a + part.uv[t[1]] * b + part.uv[t[2]] * c;
                    let at = |c: f64| (c.rem_euclid(1.0) * 128.0) as u32 % 128;
                    let colour: Rgba<u8> = *texture.get_pixel(at(uv.x), at(uv.y));
                    let d = a * v[0].z + b * v[1].z + c * v[2].z;
                    let slot = (py * N + px) as usize;
                    if colour[3] > 127 && d > depth[slot] {
                        depth[slot] = d;
                        image.put_pixel(px as u32, py as u32, colour);
                    }
                }
            }
        }
    }
    image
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

/// 64x64 in the PS1's colours, with its see-through pixels
fn map_texture(image: &RgbaImage) -> Texture {
    let rgba = resize(image, 64)
        .pixels()
        .flat_map(|p| {
            if p[3] < 128 {
                return [0; 4];
            }
            let c = [0, 1, 2].map(|k| fifteen_bit(p[k]));
            let c = if c == [0; 3] { [8; 3] } else { c };
            [c[0], c[1], c[2], 255]
        })
        .collect();
    Texture { size: 64, rgba }
}

/// Places where a person fits in one square of the grid, each a floor and a
/// ceiling, from the samples of floors and walls found there
fn cell_spans(floors: &[f64], walls: &[f64]) -> Vec<(f64, f64)> {
    let mut points: Vec<(f64, bool)> =
        floors.iter().map(|&y| (y, true)).chain(walls.iter().map(|&y| (y, false))).collect();
    points.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut solid: Vec<[f64; 3]> = Vec::new(); // bottom, top, highest floor
    for (y, floor) in points {
        if solid.last().is_none_or(|s| y - s[1] > 0.35) {
            solid.push([y, y, -OPEN]);
        }
        let last = solid.last_mut().unwrap();
        last[1] = y;
        if floor {
            last[2] = y;
        }
    }
    (0..solid.len())
        .filter_map(|i| {
            let [_, top, floor] = solid[i];
            let ceiling = solid.get(i + 1).map_or(OPEN, |s| s[0]);
            (floor > top - 0.15 && ceiling - top >= BODY_HEIGHT).then_some((top, ceiling))
        })
        .collect()
}

/// The collision tables: see `floor_from` in game.rs
struct Grid {
    span_rows: Vec<i32>,
    span_runs: Vec<[i32; 2]>,
    span_start: Vec<i32>,
    spans: Vec<i32>,
    width: i32,
    height: i32,
    /// the floor height at the spawn point, which is y = 0 in the game
    start: f64,
}

/// Flood fill the floor from the spawn point
fn collision(solid: &[[DVec3; 3]], trunks: &[DVec3]) -> Grid {
    let width = ((X1 - X0) / CELL) as i32;
    let height = ((Z1 - Z0) / CELL) as i32;
    let cells = (width * height) as usize;
    let in_grid = |x: i32, z: i32| x >= 0 && x < width && z >= 0 && z < height;
    let slot = |x: i32, z: i32| (z * width + x) as usize;
    let mut floors = vec![Vec::new(); cells];
    let mut walls = vec![Vec::new(); cells];

    for v in solid {
        let normal = (v[1] - v[0]).cross(v[2] - v[0]);
        let length = normal.length();
        let (lo, hi) = bounds(v.iter());
        if length < 1e-9 || !(hi.x > X0 && lo.x < X1 && hi.z > Z0 && lo.z < Z1) {
            continue;
        }
        let longest = v[0].distance(v[1]).max(v[0].distance(v[2])).max(v[1].distance(v[2]));
        let steps = (longest / (CELL / 2.0)) as i32 + 1;
        let list = if normal.y.abs() / length > 0.7 { &mut floors } else { &mut walls };
        for j in 0..=steps {
            for i in 0..=steps - j {
                let (a, b) = (i as f64 / steps as f64, j as f64 / steps as f64);
                let p = v[0] + (v[1] - v[0]) * a + (v[2] - v[0]) * b;
                let (x, z) = (((p.x - X0) / CELL) as i32, ((p.z - Z0) / CELL) as i32);
                if in_grid(x, z) {
                    list[slot(x, z)].push(p.y);
                }
            }
        }
    }
    for c in trunks {
        let (x, z) = (((c.x - X0) / CELL) as i32, ((c.z - Z0) / CELL) as i32);
        if in_grid(x, z) {
            let count = (15.0_f64 / 0.2).ceil() as i32;
            walls[slot(x, z)].extend((0..count).map(|k| c.y - 12.0 + k as f64 * 0.2));
        }
    }

    let spans: Vec<Vec<(f64, f64)>> = (0..cells).map(|i| cell_spans(&floors[i], &walls[i])).collect();
    // from a floor at "h": up to 0.5 m higher, or any distance down
    let step_to = |i: usize, h: f64| {
        let top = spans[i].iter().rev().find(|s| s.0 <= h + 0.5)?;
        (top.1 >= h + 1.4).then_some(*top)
    };

    let (sx, sz) = (((SPAWN.0 - X0) / CELL) as i32, ((SPAWN.1 - Z0) / CELL) as i32);
    let mut lowest: Vec<f64> =
        floors.iter().filter_map(|f| f.iter().copied().min_by(f64::total_cmp)).collect();
    lowest.sort_by(f64::total_cmp);
    let ground = (lowest[(lowest.len() - 1) / 2] + lowest[lowest.len() / 2]) / 2.0;
    let first = *spans[slot(sx, sz)]
        .iter()
        .min_by(|a, b| (a.0 - ground).abs().total_cmp(&(b.0 - ground).abs()))
        .expect("somewhere to stand at the spawn point");
    let start = first.0;

    let mut reach = vec![Vec::<(f64, f64)>::new(); cells];
    reach[slot(sx, sz)].push(first);
    let mut todo = VecDeque::from([(sx, sz, start)]);
    while let Some((x, z, h)) = todo.pop_front() {
        for (nx, nz) in [(x - 1, z), (x + 1, z), (x, z - 1), (x, z + 1)] {
            if !in_grid(nx, nz) {
                continue;
            }
            let i = slot(nx, nz);
            match step_to(i, h) {
                Some(s) if !reach[i].contains(&s) => {
                    reach[i].push(s);
                    todo.push_back((nx, nz, s.0));
                }
                _ => {}
            }
        }
    }

    // Heights in tenths of a metre; identical squares share their list
    let level = |y: f64| ((y - start) * 10.0).round_ties_even().clamp(-127.0, 126.0) as i32;
    let mut lists: HashMap<Vec<(i32, i32)>, i32> = HashMap::from([(Vec::new(), 0)]);
    let mut keys = vec![Vec::new()];
    let mut runs = Vec::new();
    let mut rows = vec![0];
    for row in 0..height {
        let z = height - 1 - row; // row 0 = smallest PS1 z
        let mut last = None;
        for x in 0..width {
            let mut here = reach[slot(x, z)].clone();
            here.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
            let key: Vec<(i32, i32)> =
                here.iter().map(|&(f, c)| (level(f), if c >= OPEN { 127 } else { level(c) })).collect();
            let index = *lists.entry(key.clone()).or_insert_with(|| {
                keys.push(key);
                keys.len() as i32 - 1
            });
            if last != Some(index) {
                runs.push([x, index]);
                last = Some(index);
            }
        }
        rows.push(runs.len() as i32);
    }
    let mut starts = vec![0];
    let mut levels = Vec::new();
    for key in &keys {
        for &(f, c) in key {
            levels.extend([f, c]);
        }
        starts.push(levels.len() as i32 / 2);
    }
    Grid { span_rows: rows, span_runs: runs, span_start: starts, spans: levels, width, height, start }
}

pub fn load(glb: &Glb) -> Map {
    let name = |m: usize| glb.material(m).name().unwrap_or("").to_string();
    let prims = glb.prims();

    let mut tris = Vec::new(); // what is drawn
    let mut trees = Vec::new();
    let mut solid = Vec::new(); // for collision
    let mut gate = Vec::new(); // the sliding gate D_M
    let mut twin = Vec::new(); // and D_M.001, where it slides to
    for prim in &prims {
        let material = prim.material;
        let each =
            prim.tris.iter().map(|t| Tri { v: t.map(|i| prim.pos[i]), u: t.map(|i| prim.uv[i]), material });
        if prim.node.starts_with("D_M_") {
            gate.extend(each);
            continue;
        }
        if prim.node.starts_with("D_M.001_") {
            twin.extend(prim.pos.iter().copied());
        }
        let n = name(material);
        if SKIP.contains(&n.as_str()) {
            continue;
        }
        if TREES.contains(&n.as_str()) {
            trees.push(prim);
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
            split(t, &mut drawn);
        }
    }

    // Trees: group the parts that stand on the same spot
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
    let size = |parts: &[&Prim]| parts.iter().map(|p| p.tris.len()).sum::<usize>();
    let sample = groups
        .iter()
        .fold(None::<&Vec<&Prim>>, |best, g| match best {
            Some(b) if size(b) >= size(&g.1) => Some(b),
            _ => Some(&g.1),
        })
        .expect("a tree");
    let box_of = |parts: &[&Prim]| bounds(parts.iter().flat_map(|p| p.pos.iter()));
    let tree_material = glb.doc.materials().len(); // one past the model's own
    let (lo, hi) = box_of(sample);
    let tree_image = render_tree(glb, sample, lo, hi);

    let mut trunks = Vec::new();
    for (c, parts) in &groups {
        let (lo, hi) = box_of(parts);
        if !inside(*c) || hi.y - lo.y < 2.0 {
            continue;
        }
        let w = (hi.x - lo.x).max(hi.z - lo.z) / 2.0;
        for (dx, dz) in [(w, 0.0), (0.0, w)] {
            let a = DVec3::new(c.x - dx, lo.y, c.z - dz);
            let b = DVec3::new(c.x + dx, lo.y, c.z + dz);
            let h = DVec3::new(0.0, hi.y - lo.y, 0.0);
            let (low, high) = (0.02, 0.98);
            let uv = DVec2::new;
            drawn.push(Tri {
                v: [a, b, b + h],
                u: [uv(low, high), uv(high, high), uv(high, low)],
                material: tree_material,
            });
            drawn.push(Tri {
                v: [a, b + h, a + h],
                u: [uv(low, high), uv(high, low), uv(low, low)],
                material: tree_material,
            });
        }
        trunks.push(*c);
    }

    let mut moving = Vec::new();
    for t in gate {
        split(t, &mut moving);
    }

    let used: BTreeSet<usize> = drawn.iter().chain(&moving).map(|t| t.material).collect();
    let used: Vec<usize> = used.into_iter().collect();
    let plant = |m: usize| m != tree_material && name(m).starts_with("NaturePlants");
    let picture = |m: usize| {
        if m == tree_material {
            return tree_image.clone();
        }
        let mut image = glb.image(m);
        if plant(m) {
            cut_out_black(&mut image);
        }
        image
    };
    let textures = used.iter().map(|&m| map_texture(&picture(m))).collect();
    let two_sided: Vec<bool> = used
        .iter()
        .map(|&m| {
            m == tree_material || plant(m) || glb.material(m).alpha_mode() == gltf::material::AlphaMode::Mask
        })
        .collect();

    let grid = collision(&solid, &trunks);
    let ps = |v: DVec3| DVec3::new(v.x * S, -(v.y - grid.start) * S, -v.z * S);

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
        let order = [0, 2, 1]; // clockwise on screen = front, as on the PS1
        MapTri {
            pos: order.map(|i| super::units(v[i])),
            uv: order.map(|i| (t.u[i] - base).as_vec2().to_array()),
            tex,
            flags: two_sided[tex] as i32 * (ground as i32) + flat as i32 * 2 + terrain as i32 * 4,
        }
    };

    let (gate_lo, gate_hi) = bounds(moving.iter().flat_map(|t| t.v.map(ps)).collect::<Vec<_>>().iter());
    let twin: Vec<DVec3> = twin.into_iter().map(ps).collect();
    let slide = bounds(twin.iter()).0 - gate_lo;

    Map {
        tris: drawn.iter().map(|t| finish(t, true)).collect(),
        gate: moving.iter().map(|t| finish(t, false)).collect(),
        textures,
        span_rows: grid.span_rows,
        span_runs: grid.span_runs,
        span_start: grid.span_start,
        spans: grid.spans,
        grid_w: grid.width,
        grid_h: grid.height,
        grid_x0: (X0 * S).round() as i32,
        grid_z0: (-Z1 * S).round() as i32,
        grid_cell_mm: (CELL * S * 16.0).round() as i32,
        spawn_x: (SPAWN.0 * S) as i32,
        spawn_z: (-SPAWN.1 * S) as i32,
        height_unit: (S * 0.1).round() as i32,
        gate_x0: gate_lo.x as i32,
        gate_x1: gate_hi.x as i32,
        gate_z0: gate_lo.z as i32,
        gate_z1: gate_hi.z as i32,
        gate_slide: slide.z.round_ties_even() as i32,
    }
}
