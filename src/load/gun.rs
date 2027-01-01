//! The pistol: levelled, centred on its grip, with the slide marked.

use std::collections::HashMap;

use bevy::math::{DVec2, DVec3};

use super::{resize, solid_texture, units, Glb};
use crate::data::Gun;

/// How many triangles each separate piece of the slide has
const SLIDE_PIECES: [usize; 3] = [146, 34, 12];

/// For each triangle, which connected piece of the mesh it is part of
fn pieces(pos: &[DVec3], tris: &[[usize; 3]]) -> Vec<usize> {
    let mut welded = HashMap::new();
    let ids: Vec<usize> = pos
        .iter()
        .map(|p| {
            let key = [p.x, p.y, p.z].map(|c| (c * 1000.0).round() as i64);
            let next = welded.len();
            *welded.entry(key).or_insert(next)
        })
        .collect();
    let mut parent: Vec<usize> = (0..welded.len()).collect();
    fn root(parent: &mut [usize], mut a: usize) -> usize {
        while parent[a] != a {
            parent[a] = parent[parent[a]];
            a = parent[a];
        }
        a
    }
    for t in tris {
        for other in [t[1], t[2]] {
            let (a, b) = (root(&mut parent, ids[t[0]]), root(&mut parent, ids[other]));
            parent[b] = a;
        }
    }
    tris.iter().map(|t| root(&mut parent, ids[t[0]])).collect()
}

pub fn load(glb: &Glb) -> Gun {
    let prim = glb.prims().remove(0);
    // the mesh as stored, without the node's turning
    let mesh = glb.doc.meshes().next().expect("a mesh");
    let primitive = mesh.primitives().next().expect("a primitive");
    let pos: Vec<DVec3> = primitive
        .reader(|_| Some(&glb.blob))
        .read_positions()
        .expect("positions")
        .map(|p| DVec3::from_array(p.map(f64::from)))
        .collect();

    let piece = pieces(&pos, &prim.tris);
    let mut slide = vec![false; pos.len()];
    for (t, id) in prim.tris.iter().zip(&piece) {
        if SLIDE_PIECES.contains(&piece.iter().filter(|&p| p == id).count()) {
            for &i in t {
                slide[i] = true;
            }
        }
    }

    // mesh axes: -y forward, z up
    let mut q: Vec<DVec3> = pos.iter().map(|p| DVec3::new(p.x, p.z, -p.y)).collect();
    // level the barrel, which points up a little: turn the long axis of the slide
    let barrel: Vec<DVec2> =
        q.iter().zip(&slide).filter(|s| *s.1).map(|(p, _)| DVec2::new(p.z, p.y)).collect();
    let middle = barrel.iter().copied().sum::<DVec2>() / barrel.len() as f64;
    let (mut xx, mut yy, mut xy) = (0.0, 0.0, 0.0);
    for p in &barrel {
        let d = *p - middle;
        xx += d.x * d.x;
        yy += d.y * d.y;
        xy += d.x * d.y;
    }
    let (s, c) = (-0.5 * f64::atan2(2.0 * xy, xx - yy)).sin_cos();
    for p in &mut q {
        let (f, u) = (p.z, p.y);
        p.z = c * f - s * u;
        p.y = s * f + c * u;
    }

    // origin in the middle of the grip, 50 units long, stored four times larger
    let lo = q.iter().copied().fold(DVec3::MAX, DVec3::min);
    let hi = q.iter().copied().fold(DVec3::MIN, DVec3::max);
    let low = q.iter().filter(|p| p.y < lo.y + 0.35 * (hi.y - lo.y));
    let (back, front) = low.fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.z), b.max(p.z)));
    let grip = DVec3::new(0.0, lo.y + 0.42 * (hi.y - lo.y), (back + front) / 2.0);
    let verts: Vec<_> = q
        .iter()
        .map(|&p| units((p - grip) * (4.0 * 50.0 / (hi.z - lo.z)) * DVec3::new(1.0, -1.0, -1.0)))
        .collect();

    // whole texture repeats folded into 0..1, triangle by triangle
    let corners = || prim.tris.iter().flatten().map(|&i| prim.uv[i]);
    let base = corners().fold(DVec2::MAX, DVec2::min).floor();
    let mut uvs = vec![[0; 2]; pos.len()];
    for t in &prim.tris {
        let tri = t.map(|i| prim.uv[i] - base);
        let repeat = (tri[0].min(tri[1]).min(tri[2]) + 1e-4).floor();
        for (&i, uv) in t.iter().zip(tri) {
            uvs[i] = [uv.x - repeat.x, uv.y - repeat.y].map(|c| ((c * 128.0) as i32).clamp(0, 127));
        }
    }

    let tip = verts.iter().map(|v| v[2]).min().expect("vertices");
    let mouth: Vec<i32> = verts.iter().filter(|v| v[2] < tip + 12).map(|v| v[1]).collect();

    Gun {
        // very dark: lifted so that it reads at night
        tex: solid_texture(&resize(&glb.image(prim.material), 128), |c| {
            (c as f64 * 1.8 + 14.0).min(255.0) as u8
        }),
        muzzle_y: (mouth.iter().sum::<i32>() as f64 / mouth.len() as f64).round_ties_even() as i32,
        muzzle_z: tip,
        rocket_from: prim.tris.len(),
        tris: prim.tris.iter().map(|t| [t[0], t[2], t[1]]).collect(),
        verts,
        slide,
        uvs,
    }
}
