//! The PC on the table in the ruined building, in metres in the world. Its parts lie
//! on the floor in the model, and are put in their places here.

use bevy::math::{DVec3, Quat, Vec3};

use super::{solid_texture, Glb, Prim};
use crate::data::{CarPart, Pc, UNITS};

/// The middle of the table's top, and how far it is turned
const TABLE: [f32; 3] = [10330.0, -201.0, 1088.0];
const TURN: f32 = 0.055;
/// The table is small, for a school
const SCALE: f32 = 0.62;
/// The parts, by how their names start: how far to the front and to the right the
/// middle of each is, for whoever sits there, and how it is turned
const PLACES: [(&str, f32, f32, f32, f32); 8] = [
    ("RetroComputer", -0.03, -0.25, 0.0, 0.0),
    ("RetroMonitor", -0.07, 0.01, 0.0, 0.0),
    ("RetroKeyboard", 0.165, 0.0, 0.0, 0.0),
    ("RetroMouse", 0.16, 0.25, 0.0, -0.15),
    ("FloppyDisk_Black", -0.02, 0.25, 0.0, 0.1),
    ("FloppyDisk_Blue", -0.02, 0.252, 0.005, 0.5),
    ("FloppyDisk_Green", 0.05, 0.27, 0.0, 1.3),
    ("FloppyDisk_Red", -0.1, 0.26, 0.0, 2.2),
];
/// The glass of the monitor: its left and right, lower and upper edges, and how far
/// to the front it is, from the middle of the monitor's foot
const GLASS: [f64; 5] = [-0.195, 0.191, 0.155, 0.484, 0.209];

pub fn load(glb: &Glb) -> Pc {
    let way = Quat::from_rotation_y(TURN) * Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
    let table = Vec3::new(TABLE[0], -TABLE[1], -TABLE[2]) / UNITS;
    let put = |p: DVec3, (_, front, right, up, turn): (&str, f32, f32, f32, f32)| {
        let own = Quat::from_rotation_y(turn) * p.as_vec3() * SCALE;
        table + way * (own + Vec3::new(right, up, front))
    };
    let mut parts = Vec::new();
    let mut screen = [Vec3::ZERO; 4];
    for prim in glb.prims() {
        let place = PLACES.into_iter().find(|p| prim.node.starts_with(p.0)).expect("a part with a place");
        let (lo, hi) = bounds(&prim);
        // (the monitor's foot is around its own middle already, and its glass with it)
        let middle = if place.0 == "RetroMonitor" { DVec3::ZERO } else { (lo + hi) / 2.0 };
        let foot = DVec3::new(middle.x, lo.y, middle.z);
        if place.0 == "RetroMonitor" {
            let [left, right, low, high, front] = GLASS;
            screen = [(left, high), (right, high), (right, low), (left, low)]
                .map(|(x, y)| put(DVec3::new(x, y, front) - foot, place));
        }
        parts.push(CarPart {
            pos: prim.pos.iter().map(|&p| put(p - foot, place)).collect(),
            uv: prim.uv.iter().map(|uv| uv.as_vec2()).collect(),
            tris: prim.tris,
            tex: prim.material,
        });
    }
    let textures = (0..glb.doc.materials().count())
        .map(|i| solid_texture(&glb.image(i), |c| (c as f32 * 0.8) as u8))
        .collect();
    Pc { parts, textures, screen, table, turn: TURN + std::f32::consts::FRAC_PI_2 }
}

fn bounds(prim: &Prim) -> (DVec3, DVec3) {
    prim.pos.iter().fold((DVec3::MAX, DVec3::MIN), |(lo, hi), &p| (lo.min(p), hi.max(p)))
}
