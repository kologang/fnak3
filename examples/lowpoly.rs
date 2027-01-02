//! Makes a model as coarse as those of the PS1: merges its triangles, leaves out
//! specks, and shrinks its pictures to a few texels in 15-bit colours.
//!
//!     cargo run --release --example lowpoly -- in.glb out.glb [option=value ...]
//!
//! tris=N       stop at so many triangles (default 0: at "error")
//! error=D      how far a surface may move, in the model's own units
//! parts=D      leave out loose parts smaller than this
//! edge=D       make no edge longer than this
//! tex=N        how many texels wide the pictures are (default 64)
//! light=F      how much lighter to make them
//! seams=1      pictures may tear a little where they meet, for very few triangles
//! box=x0,z0,x1,z1   keep only what is within this, seen from above

use std::{
    cmp::Ordering,
    collections::{BinaryHeap, HashMap, HashSet},
};

use bevy::math::{DMat4, DVec2, DVec3};
use image::{imageops::FilterType, ImageFormat, RgbaImage};
use serde_json::json;

/// How far points are from some planes, squared and added up
#[derive(Clone, Copy, Default)]
struct Planes([f64; 10]);

impl Planes {
    fn of(n: DVec3, at: DVec3, weight: f64) -> Planes {
        let d = -n.dot(at);
        let [a, b, c] = n.to_array();
        Planes([a * a, a * b, a * c, a * d, b * b, b * c, b * d, c * c, c * d, d * d].map(|v| v * weight))
    }

    fn add(&mut self, other: &Planes) {
        self.0.iter_mut().zip(other.0).for_each(|(a, b)| *a += b);
    }

    fn at(&self, p: DVec3) -> f64 {
        let q = &self.0;
        let (x, y, z) = (p.x, p.y, p.z);
        let twice = q[1] * x * y + q[2] * x * z + q[3] * x + q[5] * y * z + q[6] * y + q[8] * z;
        (q[0] * x * x + q[4] * y * y + q[7] * z * z + 2.0 * twice + q[9]).max(0.0)
    }
}

/// A corner as triangles use it: a place, with a picture on it
#[derive(Clone, Copy)]
struct Corner {
    place: usize,
    uv: DVec2,
}

#[derive(Clone, Copy)]
struct Tri {
    corners: [usize; 3],
    material: usize,
}

#[derive(Default)]
struct Mesh {
    places: Vec<DVec3>,
    corners: Vec<Corner>,
    tris: Vec<Option<Tri>>,
    /// the triangles at each place
    around: Vec<Vec<usize>>,
}

struct Step {
    cost: f64,
    from: usize,
    to: usize,
    age: u32,
}

impl PartialEq for Step {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}
impl Eq for Step {}
impl PartialOrd for Step {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Step {
    // (the heap gives the largest first)
    fn cmp(&self, other: &Self) -> Ordering {
        other.cost.total_cmp(&self.cost).then(other.from.cmp(&self.from)).then(other.to.cmp(&self.to))
    }
}

impl Mesh {
    fn place(&self, corner: usize) -> DVec3 {
        self.places[self.corners[corner].place]
    }

    fn of(&self, tri: &Tri) -> [DVec3; 3] {
        tri.corners.map(|c| self.place(c))
    }

    fn live(&self, place: usize) -> impl Iterator<Item = (usize, Tri)> + '_ {
        self.around[place].iter().filter_map(|&t| Some((t, self.tris[t]?)))
    }

    fn neighbours(&self, place: usize) -> HashSet<usize> {
        let all = self.live(place).flat_map(|(_, t)| t.corners).map(|c| self.corners[c].place);
        all.filter(|&p| p != place).collect()
    }

    /// Which corner there each of those at "from" becomes, and how badly that fits
    fn moves(&self, from: usize, to: usize, seams: bool) -> Option<(HashMap<usize, usize>, f64)> {
        let mut out = HashMap::new();
        let mut cost = 0.0;
        let size = self.places[from].distance(self.places[to]);
        for (_, t) in self.live(from) {
            let here = t.corners.into_iter().find(|&c| self.corners[c].place == from)?;
            if let Some(there) = t.corners.into_iter().find(|&c| self.corners[c].place == to) {
                out.insert(here, there);
            }
        }
        for (_, t) in self.live(from) {
            let here = t.corners.into_iter().find(|&c| self.corners[c].place == from)?;
            if out.contains_key(&here) {
                continue;
            }
            if !seams {
                return None;
            }
            // one with the nearest picture will have to do
            let uv = self.corners[here].uv;
            let those = self.live(to).filter(|(_, o)| o.material == t.material);
            let those = those.flat_map(|(_, o)| o.corners).filter(|&c| self.corners[c].place == to);
            let there = those.min_by(|&a, &b| {
                self.corners[a].uv.distance(uv).total_cmp(&self.corners[b].uv.distance(uv))
            })?;
            let off = self.corners[there].uv.distance(uv);
            if off > 0.12 {
                return None;
            }
            cost += (size * (0.2 + off * 8.0)).powi(2);
            out.insert(here, there);
        }
        Some((out, cost))
    }

    /// What it costs to move a place onto another. None if that cannot be
    fn cost(&self, planes: &[Planes], from: usize, to: usize, edge: f64, seams: bool) -> Option<f64> {
        let (a, b) = (self.places[from], self.places[to]);
        let (moves, mut cost) = self.moves(from, to, seams)?;
        let mut both = planes[from];
        both.add(&planes[to]);
        cost += both.at(b);
        for (_, t) in self.live(from) {
            if t.corners.iter().any(|&c| self.corners[c].place == to) {
                continue;
            }
            let old = self.of(&t);
            let k = t.corners.iter().position(|&c| self.corners[c].place == from)?;
            let mut new = old;
            new[k] = b;
            let normal = |v: &[DVec3; 3]| (v[1] - v[0]).cross(v[2] - v[0]);
            let (n, m) = (normal(&old), normal(&new));
            if m.length() < 1e-12 || n.normalize_or_zero().dot(m.normalize()) < 0.3 && n.length() > 1e-9 {
                return None;
            }
            let longest = |v: &[DVec3; 3]| (0..3).map(|i| v[i].distance(v[(i + 1) % 3])).fold(0.0, f64::max);
            if longest(&new) > edge && longest(&new) > longest(&old) {
                return None;
            }
            // How far the picture slides: where it was at "a", against where it is now
            let (p, q, r) = (old[k], old[(k + 1) % 3], old[(k + 2) % 3]);
            let uv = |c: usize| self.corners[c].uv;
            let (up, uq, ur) = (uv(t.corners[k]), uv(t.corners[(k + 1) % 3]), uv(t.corners[(k + 2) % 3]));
            let area = n.length_squared();
            if area < 1e-18 {
                continue;
            }
            // (the old picture carried on as far as the new corner)
            let v = ((b - p).cross(r - p)).dot(n) / area;
            let w = ((q - p).cross(b - p)).dot(n) / area;
            let there = up + (uq - up) * v + (ur - up) * w;
            let slid = there.distance(uv(*moves.get(&t.corners[k])?));
            let scale = (uq - up).length().max((ur - up).length()).max(1e-6);
            cost += (slid / scale * (q - p).length().max((r - p).length()) * 0.25).powi(2);
        }
        Some(cost + a.distance_squared(b) * 1e-7)
    }

    fn simplify(&mut self, tris: usize, error: f64, edge: f64, seams: bool) {
        let mut planes = vec![Planes::default(); self.places.len()];
        let mut edges: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
        for (i, t) in self.tris.iter().enumerate() {
            let Some(t) = t else { continue };
            let v = self.of(t);
            let n = (v[1] - v[0]).cross(v[2] - v[0]).normalize_or_zero();
            let plane = Planes::of(n, v[0], 1.0);
            for k in 0..3 {
                let (a, b) = (self.corners[t.corners[k]].place, self.corners[t.corners[(k + 1) % 3]].place);
                planes[a].add(&plane);
                edges.entry((a.min(b), a.max(b))).or_default().push(i);
            }
        }
        // Edges with nothing beyond them stay where they are, or there would be holes
        for (&(a, b), tris) in &edges {
            let used = tris.iter().filter_map(|&t| self.tris[t]).collect::<Vec<_>>();
            let changes = used.iter().any(|t| t.material != used[0].material);
            if tris.len() > 1 && !changes {
                continue;
            }
            for t in used {
                let v = self.of(&t);
                let n = (v[1] - v[0]).cross(v[2] - v[0]).normalize_or_zero();
                let along = (self.places[b] - self.places[a]).normalize_or_zero();
                let plane = Planes::of(along.cross(n), self.places[a], 2.0);
                planes[a].add(&plane);
                planes[b].add(&plane);
            }
        }
        let mut ages = vec![0u32; self.places.len()];
        let mut heap = BinaryHeap::new();
        for &(a, b) in edges.keys() {
            for (from, to) in [(a, b), (b, a)] {
                if let Some(cost) = self.cost(&planes, from, to, edge, seams) {
                    heap.push(Step { cost, from, to, age: 0 });
                }
            }
        }
        let mut left = self.tris.iter().flatten().count();
        while let Some(step) = heap.pop() {
            if left <= tris || tris == 0 && step.cost > error * error {
                break;
            }
            let (from, to) = (step.from, step.to);
            if step.age != ages[from] + ages[to] || self.around[from].is_empty() {
                continue;
            }
            let Some((moves, _)) = self.moves(from, to, seams) else { continue };
            for t in std::mem::take(&mut self.around[from]) {
                let Some(tri) = &mut self.tris[t] else { continue };
                if tri.corners.iter().any(|&c| self.corners[c].place == to) {
                    self.tris[t] = None;
                    left -= 1;
                    continue;
                }
                for c in &mut tri.corners {
                    *c = *moves.get(c).unwrap_or(c);
                }
                self.around[to].push(t);
            }
            let taken = planes[from];
            planes[to].add(&taken);
            let near = self.neighbours(to);
            ages[to] += 1;
            for &p in &near {
                ages[p] += 1;
            }
            let all: HashSet<usize> = near.iter().copied().chain([to]).collect();
            let mut done = HashSet::new();
            for &a in &all {
                for b in self.neighbours(a) {
                    for (from, to) in [(a, b), (b, a)] {
                        if !done.insert((from, to)) {
                            continue;
                        }
                        if let Some(cost) = self.cost(&planes, from, to, edge, seams) {
                            heap.push(Step { cost, from, to, age: ages[from] + ages[to] });
                        }
                    }
                }
            }
        }
    }

    /// Leave out what hangs together and is smaller than "size"
    fn drop_specks(&mut self, size: f64) -> usize {
        let mut seen = vec![false; self.places.len()];
        let mut dropped = 0;
        for start in 0..self.places.len() {
            if std::mem::replace(&mut seen[start], true) {
                continue;
            }
            let (mut part, mut at) = (vec![start], 0);
            while at < part.len() {
                for p in self.neighbours(part[at]) {
                    if !std::mem::replace(&mut seen[p], true) {
                        part.push(p);
                    }
                }
                at += 1;
            }
            let lo = part.iter().fold(DVec3::MAX, |lo, &p| lo.min(self.places[p]));
            let hi = part.iter().fold(DVec3::MIN, |hi, &p| hi.max(self.places[p]));
            if lo.distance(hi) < size {
                for &p in &part {
                    for t in self.around[p].clone() {
                        dropped += self.tris[t].take().is_some() as usize;
                    }
                }
            }
        }
        dropped
    }
}

fn walk(node: gltf::Node, parent: DMat4, blob: &[u8], out: &mut Vec<(usize, [DVec3; 3], [DVec2; 3])>) {
    let local = node.transform().matrix().map(|column| column.map(f64::from));
    let matrix = parent * DMat4::from_cols_array_2d(&local);
    for primitive in node.mesh().iter().flat_map(|m| m.primitives()) {
        let reader = primitive.reader(|_| Some(blob));
        let pos: Vec<DVec3> = reader
            .read_positions()
            .expect("positions")
            .map(|p| matrix.transform_point3(DVec3::from_array(p.map(f64::from))))
            .collect();
        let uv: Vec<DVec2> = match reader.read_tex_coords(0) {
            Some(uv) => uv.into_f32().map(|p| DVec2::new(p[0] as f64, p[1] as f64)).collect(),
            None => vec![DVec2::ZERO; pos.len()],
        };
        let indices: Vec<usize> = match reader.read_indices() {
            Some(i) => i.into_u32().map(|i| i as usize).collect(),
            None => (0..pos.len()).collect(),
        };
        let material = primitive.material().index().expect("a material");
        for t in indices.chunks_exact(3) {
            out.push((material, [pos[t[0]], pos[t[1]], pos[t[2]]], [uv[t[0]], uv[t[1]], uv[t[2]]]));
        }
    }
    for child in node.children() {
        walk(child, matrix, blob, out);
    }
}

fn shrink(image: &RgbaImage, size: u32, light: f64) -> RgbaImage {
    let wide = size.min(image.width());
    let high = (size * image.height() / image.width()).clamp(8, image.height());
    let mut out = image::imageops::resize(image, wide, high, FilterType::Triangle);
    for p in out.pixels_mut() {
        for k in 0..3 {
            let c = (p[k] as f64 * light).min(255.0) as u32 >> 3;
            p[k] = (c * 255 / 31) as u8;
        }
        p[3] = if p[3] < 128 { 0 } else { 255 };
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [from, to, options @ ..] = &args[..] else { panic!("usage: lowpoly in.glb out.glb [option=value]") };
    let text = |name: &str| options.iter().find_map(|o| o.strip_prefix(&format!("{name}=")));
    let number = |name: &str, usual: f64| text(name).map_or(usual, |v| v.parse().expect("a number"));
    let area: Option<Vec<f64>> =
        text("box").map(|b| b.split(',').map(|v| v.parse().expect("a number")).collect());

    let glb = gltf::Gltf::from_slice(&std::fs::read(from).expect("the model")).expect("a .glb");
    let blob = glb.blob.as_deref().expect("its data");
    let mut all = Vec::new();
    for node in glb.default_scene().or(glb.scenes().next()).expect("a scene").nodes() {
        walk(node, DMat4::IDENTITY, blob, &mut all);
    }
    let before = all.len();
    if let Some(area) = &area {
        let inside = |p: &DVec3| p.x >= area[0] && p.z >= area[1] && p.x <= area[2] && p.z <= area[3];
        all.retain(|(_, v, _)| v.iter().all(inside));
    }
    let size = all.iter().flat_map(|t| t.1).fold((DVec3::MAX, DVec3::MIN), |b, p| (b.0.min(p), b.1.max(p)));
    let fine = size.0.distance(size.1) * 1e-6;

    // The same place once, and the same triangle too
    let mut mesh = Mesh::default();
    let mut places = HashMap::new();
    let mut corners = HashMap::new();
    let mut known = HashSet::new();
    for (material, v, uv) in all {
        if (v[1] - v[0]).cross(v[2] - v[0]).length() < 1e-12 {
            continue;
        }
        let ids: [usize; 3] = std::array::from_fn(|k| {
            let key = v[k].to_array().map(|c| (c / fine).round() as i64);
            let place = *places.entry(key).or_insert_with(|| {
                mesh.places.push(v[k]);
                mesh.around.push(Vec::new());
                mesh.places.len() - 1
            });
            let key = (place, material, uv[k].to_array().map(|c| (c * 4096.0).round() as i64));
            *corners.entry(key).or_insert_with(|| {
                mesh.corners.push(Corner { place, uv: uv[k] });
                mesh.corners.len() - 1
            })
        });
        let mut same = ids.map(|c| mesh.corners[c].place);
        same.sort_unstable();
        if same[0] == same[1] || same[1] == same[2] || !known.insert((same, material)) {
            continue;
        }
        for p in same {
            mesh.around[p].push(mesh.tris.len());
        }
        mesh.tris.push(Some(Tri { corners: ids, material }));
    }
    let specks = mesh.drop_specks(number("parts", 0.0));
    mesh.simplify(
        number("tris", 0.0) as usize,
        number("error", fine),
        number("edge", f64::MAX),
        number("seams", 0.0) > 0.0,
    );

    // Write it: one mesh for each material
    let mut by_material: HashMap<usize, Vec<Tri>> = HashMap::new();
    for t in mesh.tris.iter().flatten() {
        by_material.entry(t.material).or_default().push(*t);
    }
    let mut used: Vec<usize> = by_material.keys().copied().collect();
    used.sort_unstable();
    let mut bin: Vec<u8> = Vec::new();
    let (mut views, mut accessors, mut meshes) = (Vec::new(), Vec::new(), Vec::new());
    let (mut images, mut materials, mut nodes) = (Vec::new(), Vec::new(), Vec::new());
    let mut view = |bytes: &[u8]| {
        views.push(json!({"buffer": 0, "byteOffset": bin.len(), "byteLength": bytes.len()}));
        bin.extend(bytes);
        bin.resize(bin.len().next_multiple_of(4), 0);
        views.len() - 1
    };
    let bytes = |v: &[f32]| v.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
    let mut after = 0;
    for (new, &material) in used.iter().enumerate() {
        let mut ids = HashMap::new();
        let (mut pos, mut uv, mut indices) = (Vec::<f32>::new(), Vec::<f32>::new(), Vec::<u32>::new());
        for t in &by_material[&material] {
            after += 1;
            for c in t.corners {
                let id = *ids.entry(c).or_insert_with(|| {
                    pos.extend(mesh.place(c).as_vec3().to_array());
                    uv.extend(mesh.corners[c].uv.as_vec2().to_array());
                    (pos.len() / 3 - 1) as u32
                });
                indices.push(id);
            }
        }
        let end = |k: usize, most: bool| {
            let all = pos.iter().skip(k).step_by(3).copied();
            if most {
                all.fold(f32::MIN, f32::max)
            } else {
                all.fold(f32::MAX, f32::min)
            }
        };
        let (lo, hi) = ([0, 1, 2].map(|k| end(k, false)), [0, 1, 2].map(|k| end(k, true)));
        let first = accessors.len();
        let count = pos.len() / 3;
        accessors.push(json!({"bufferView": view(&bytes(&pos)), "componentType": 5126, "count": count,
            "type": "VEC3", "min": lo, "max": hi}));
        accessors.push(json!({"bufferView": view(&bytes(&uv)), "componentType": 5126, "count": count,
            "type": "VEC2"}));
        let list: Vec<u8> = indices.iter().flat_map(|i| i.to_le_bytes()).collect();
        accessors.push(json!({"bufferView": view(&list), "componentType": 5125, "count": indices.len(),
            "type": "SCALAR"}));
        let old = glb.materials().nth(material).expect("the material");
        meshes.push(json!({"primitives": [{"attributes": {"POSITION": first, "TEXCOORD_0": first + 1},
            "indices": first + 2, "material": new}]}));
        nodes.push(json!({"mesh": new, "name": format!("Part_{material}")}));

        let info = old.pbr_metallic_roughness().base_color_texture();
        let picture = info.map(|info| match info.texture().source().source() {
            gltf::image::Source::View { view, .. } => {
                image::load_from_memory(&blob[view.offset()..view.offset() + view.length()])
                    .expect("a readable picture")
                    .to_rgba8()
            }
            _ => panic!("a picture that is not in the file"),
        });
        let plain = old.pbr_metallic_roughness().base_color_factor().map(|c| (c * 255.0) as u8);
        let picture = picture.unwrap_or_else(|| RgbaImage::from_pixel(8, 8, image::Rgba(plain)));
        let small = shrink(&picture, number("tex", 64.0) as u32, number("light", 1.0));
        let see_through = small.pixels().any(|p| p[3] == 0);
        let mut png = std::io::Cursor::new(Vec::new());
        small.write_to(&mut png, ImageFormat::Png).expect("a picture");
        images.push(json!({"bufferView": view(&png.into_inner()), "mimeType": "image/png"}));
        materials.push(json!({"name": old.name(), "doubleSided": old.double_sided(),
            "alphaMode": if see_through { "MASK" } else { "OPAQUE" },
            "pbrMetallicRoughness": {"baseColorTexture": {"index": new}, "metallicFactor": 0}}));
    }
    let textures: Vec<_> = (0..used.len()).map(|i| json!({"source": i, "sampler": 0})).collect();
    // (whose work it is goes with it)
    let extras = glb.as_json().asset.extras.as_ref().map(|e| e.get().to_string());
    let extras: serde_json::Value = extras.and_then(|e| serde_json::from_str(&e).ok()).unwrap_or_default();
    let roots: Vec<usize> = (0..nodes.len()).collect();
    let document = json!({
        "asset": {"version": "2.0", "generator": "kologang lowpoly", "extras": extras},
        "scene": 0, "scenes": [{"nodes": roots}], "nodes": nodes, "meshes": meshes,
        "materials": materials, "textures": textures, "images": images,
        "samplers": [{"magFilter": 9728, "minFilter": 9728, "wrapS": 10497, "wrapT": 10497}],
        "accessors": accessors, "bufferViews": views, "buffers": [{"byteLength": bin.len()}],
    });
    let mut head = serde_json::to_vec(&document).expect("a document");
    head.resize(head.len().next_multiple_of(4), b' ');
    let mut file = Vec::new();
    file.extend(b"glTF");
    file.extend(2u32.to_le_bytes());
    file.extend((12 + 8 + head.len() as u32 + 8 + bin.len() as u32).to_le_bytes());
    for (kind, part) in [(b"JSON", &head), (b"BIN\0", &bin)] {
        file.extend((part.len() as u32).to_le_bytes());
        file.extend(kind);
        file.extend(part);
    }
    std::fs::write(to, &file).expect("somewhere to write it");
    println!("{before} triangles to {after} ({specks} in specks), {} bytes", file.len());
}
