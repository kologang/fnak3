//! The T-shirts, which come laid out on their own: this puts one on a character,
//! close over what they wear, so that it then moves with the rest of them.

use std::collections::HashMap;

use bevy::math::{DMat4, DVec3, Vec2};
use image::{imageops::FilterType, RgbaImage};

use super::{solid_texture, Glb};
use crate::data::Texture;

/// Of the characters, which are 400 tall
const SIZE: f64 = 152.0;
const HEM: f64 = 180.0;
/// How far down the sleeves hang, when the characters hold their arms out
const SLEEVES: f64 = 50.0;
/// How loosely it sits
const CLOSE: f64 = 2.5;
const LOOSE: f64 = 7.0;

pub struct Shirt {
    pos: Vec<DVec3>,
    pub uv: Vec<Vec2>,
    pub tris: Vec<[usize; 3]>,
}

pub fn load(glb: &Glb) -> (Vec<Shirt>, Texture) {
    let mut nodes: Vec<_> = glb
        .doc
        .nodes()
        .filter(|n| n.name().is_some_and(|n| n.starts_with("t_shirt") && !n.contains("_M_")))
        .collect();
    nodes.sort_by_key(|n| n.name().unwrap_or_default().to_string());
    let shirts = nodes
        .iter()
        .map(|node| {
            let mut prims = Vec::new();
            for child in node.children() {
                glb.walk(child, DMat4::IDENTITY, &mut prims);
            }
            let prim = prims.remove(0);
            Shirt { pos: prim.pos, uv: prim.uv.iter().map(|uv| uv.as_vec2()).collect(), tris: prim.tris }
        })
        .collect();
    let image = glb.image(0);
    let size = image.width().max(image.height());
    let square: RgbaImage = image::imageops::resize(&image, size, size, FilterType::Nearest);
    (shirts, solid_texture(&square, |c| c))
}

/// How far along a line (in lengths of "way") it goes through a triangle
fn crossing(from: DVec3, way: DVec3, [a, b, c]: [DVec3; 3]) -> Option<f64> {
    let (ab, ac) = (b - a, c - a);
    let p = way.cross(ac);
    let area = ab.dot(p);
    if area.abs() < 1e-9 {
        return None;
    }
    let to = from - a;
    let u = to.dot(p) / area;
    let q = to.cross(ab);
    let v = way.dot(q) / area;
    (u >= -1e-6 && v >= -1e-6 && u + v <= 1.0 + 1e-6).then(|| ac.dot(q) / area)
}

/// The direction each vertex faces, smoothly over seams
fn normals(pos: &[DVec3], tris: &[[usize; 3]]) -> Vec<DVec3> {
    let key = |p: DVec3| [p.x, p.y, p.z].map(|c| (c * 20.0).round() as i64);
    let mut sums: HashMap<[i64; 3], DVec3> = HashMap::new();
    for t in tris {
        let [a, b, c] = t.map(|i| pos[i]);
        for p in [a, b, c] {
            *sums.entry(key(p)).or_default() += (b - a).cross(c - a);
        }
    }
    pos.iter().map(|&p| sums.get(&key(p)).copied().unwrap_or_default().normalize_or(DVec3::Z)).collect()
}

impl Shirt {
    /// Its vertices on a character in the T-pose, and which of the character's
    /// triangles can still be seen
    pub fn put_on(&self, body: &[DVec3], tris: &[[usize; 3]]) -> (Vec<DVec3>, Vec<[usize; 3]>) {
        let mut pos: Vec<DVec3> = self
            .pos
            .iter()
            .map(|p| {
                // raise the sleeves, around the shoulders
                let side = p.x.signum();
                // (the seam goes from the armpit inwards to the top)
                let seam = 0.27 - 0.2 * (p.y - 0.58);
                let sleeve =
                    ((p.x.abs() - seam) / 0.06 + 0.3).clamp(0.0, 1.0) * ((p.y - 0.5) / 0.05).clamp(0.0, 1.0);
                let (s, c) = (sleeve * SLEEVES.to_radians()).sin_cos();
                let (x, y) = (p.x.abs() - 0.21, p.y - 0.86);
                let (x, y) = (x * c - y * s, x * s + y * c);
                DVec3::new(side * (x + 0.21), y + 0.86, p.z) * SIZE + DVec3::Y * HEM
            })
            .collect();
        // in the middle of the chest, front to back
        let depth = |points: &[DVec3]| {
            let chest = points.iter().filter(|p| p.x.abs() < 30.0 && (220.0..290.0).contains(&p.y));
            let (lo, hi) = chest.fold((f64::MAX, f64::MIN), |(lo, hi), p| (lo.min(p.z), hi.max(p.z)));
            (lo + hi) / 2.0
        };
        let shift = depth(body) - depth(&pos);
        pos.iter_mut().for_each(|p| p.z += shift);

        // out of the body, and not far from it
        let skin: Vec<[DVec3; 3]> = tris.iter().map(|t| t.map(|i| body[i])).collect();
        for _ in 0..2 {
            let facing = normals(&pos, &self.tris);
            for (p, n) in pos.iter_mut().zip(facing) {
                let out =
                    skin.iter().filter_map(|t| crossing(*p, n, *t)).filter(|t| (-45.0..30.0).contains(t));
                let out = out.fold(f64::MIN, f64::max);
                if out > f64::MIN {
                    *p += n * 0.0f64.clamp(out + CLOSE, out + LOOSE);
                }
            }
        }

        // What is underneath would only show through when they move
        let cloth: Vec<[DVec3; 3]> = self.tris.iter().map(|t| t.map(|i| pos[i])).collect();
        let covered: Vec<bool> = body
            .iter()
            .zip(normals(body, tris))
            .map(|(&p, n)| {
                let over = |way: DVec3| {
                    cloth.iter().any(|t| crossing(p, way, *t).is_some_and(|d| (-2.0..32.0).contains(&d)))
                };
                p.y > HEM - 10.0 && over(n)
            })
            .collect();
        let seen = tris.iter().filter(|t| !t.iter().all(|&i| covered[i])).copied().collect();
        (pos, seen)
    }
}
