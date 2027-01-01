//! The skibidi virus: a spiky ball, and a smaller block inside it that does not show.

use bevy::math::Vec3;

use super::Glb;

/// Its triangles, around its middle, with the longest spikes one metre long
pub fn load(glb: &Glb) -> Vec<[Vec3; 3]> {
    let prims = glb.prims();
    let corners = prims.iter().flat_map(|prim| prim.tris.iter().map(|t| t.map(|i| prim.pos[i])));
    let corners: Vec<_> = corners.collect();
    let long = corners.iter().flatten().map(|p| p.length()).fold(0.0, f64::max);
    corners.into_iter().map(|t| t.map(|p| (p / long).as_vec3())).collect()
}
