//! The RPG: the launcher with a rocket in its mouth, around the grip.

use bevy::math::DVec3;

use super::{resize, solid_texture, units, Glb};
use crate::data::Gun;

/// The model's own units: where the grip is that the right hand holds, how far the
/// rocket is moved to sit in the mouth (it lies under the launcher in the file), and
/// how many of the game's units long one is
const GRIP: DVec3 = DVec3::new(1.47, -0.5, -0.07);
const LOADED: DVec3 = DVec3::new(3.07, 1.36, -0.07);
const SIZE: f64 = 48.0;

pub fn load(glb: &Glb) -> Gun {
    let mut prims = glb.prims();
    let flies = |node: &str| node.starts_with("Rocket_") || node.starts_with("Plane");
    // the launcher first
    prims.sort_by_key(|prim| flies(&prim.node));
    let (mut verts, mut slide, mut tris, mut uvs) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut rocket_from = 0;
    for prim in &prims {
        let flies = flies(&prim.node);
        if !flies {
            rocket_from += prim.tris.len();
        }
        let first = verts.len();
        for (&p, uv) in prim.pos.iter().zip(&prim.uv) {
            let p = if flies { p + LOADED } else { p } - GRIP;
            // (x is forwards in the model, and z to the right)
            verts.push(units(DVec3::new(-p.z, -p.y, -p.x) * 4.0 * SIZE));
            slide.push(flies);
            uvs.push([uv.x, uv.y].map(|c| ((c.rem_euclid(1.0) * 128.0) as i32).clamp(0, 127)));
        }
        tris.extend(prim.tris.iter().map(|t| [t[0] + first, t[2] + first, t[1] + first]));
    }
    let tip = verts.iter().zip(&slide).filter(|v| !v.1).map(|(v, _)| v[2]).min().expect("vertices");
    let mouth: Vec<i32> = verts
        .iter()
        .zip(&slide)
        .filter(|(v, flies)| !**flies && v[2] < tip + 20)
        .map(|(v, _)| v[1])
        .collect();
    Gun {
        tex: solid_texture(&resize(&glb.image(prims[0].material), 128), |c| {
            (c as f64 * 1.15 + 6.0).min(255.0) as u8
        }),
        muzzle_y: mouth.iter().sum::<i32>() / mouth.len() as i32,
        muzzle_z: tip,
        rocket_from,
        verts,
        slide,
        tris,
        uvs,
    }
}
