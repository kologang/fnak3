//! The monster: one figure that does not move, so that only its size and the way it
//! faces have to be put right.

use bevy::math::{DVec3, Vec2, Vec3};

use super::{resize, solid_texture, Glb};
use crate::data::{CarPart, MonsterModel};

/// In metres
const TALL: f64 = 2.2;

pub fn load(glb: &Glb) -> MonsterModel {
    let mut part = CarPart { pos: Vec::new(), uv: Vec::new(), tris: Vec::new(), tex: 0 };
    let prims = glb.prims();
    let all = || prims.iter().flat_map(|prim| &prim.pos);
    let low = all().fold(DVec3::MAX, |a, &b| a.min(b));
    let high = all().fold(DVec3::MIN, |a, &b| a.max(b));
    let foot = ((low + high) / 2.0).with_y(low.y);
    let scale = TALL / (high.y - low.y);
    for prim in &prims {
        let first = part.pos.len();
        part.pos.extend(prim.pos.iter().map(|&p| -> Vec3 { ((p - foot) * scale).as_vec3() }));
        part.uv.extend(prim.uv.iter().map(|uv| -> Vec2 { uv.as_vec2() }));
        part.tris.extend(prim.tris.iter().map(|t| t.map(|i| first + i)));
    }
    let image = glb.image(prims[0].material);
    let size = image.width().next_power_of_two().min(128);
    let texture = solid_texture(&resize(&image, size), |c| c);
    MonsterModel { part, texture }
}
