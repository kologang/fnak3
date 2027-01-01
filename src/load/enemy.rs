//! The enemy, who comes with a skeleton: every pose the game uses is worked out
//! here once, so that it only has vertices to deal with.

use std::collections::{HashMap, HashSet};

use bevy::math::{DMat4, DQuat, DVec3, DVec4};
use gltf::animation::util::ReadOutputs;

use super::{resize, solid_texture, units, Glb};
use crate::data::{EnemyModel, EnemyPart, ENEMY_CROUCHES, ENEMY_STEPS};

/// As tall as the others, with the helmet
const TALL: f64 = 415.0;

/// What an animation does to the nodes at one time
type Moves = HashMap<usize, (Option<DVec3>, Option<DQuat>, Option<DVec3>)>;

struct Rig<'a> {
    glb: &'a Glb,
    nodes: Vec<gltf::Node<'a>>,
    parents: Vec<Option<usize>>,
    joints: Vec<usize>,
    unbind: Vec<DMat4>,
}

impl<'a> Rig<'a> {
    fn new(glb: &'a Glb) -> Self {
        let nodes: Vec<_> = glb.doc.nodes().collect();
        let mut parents = vec![None; nodes.len()];
        for node in &nodes {
            for child in node.children() {
                parents[child.index()] = Some(node.index());
            }
        }
        let skin = glb.doc.skins().next().expect("a skeleton");
        let unbind = skin
            .reader(|_| Some(&glb.blob))
            .read_inverse_bind_matrices()
            .expect("where the bones start")
            .map(|m| DMat4::from_cols_array_2d(&m.map(|c| c.map(f64::from))))
            .collect();
        Rig { glb, nodes, parents, joints: skin.joints().map(|j| j.index()).collect(), unbind }
    }

    fn named(&self, start: &str) -> usize {
        let found = self.nodes.iter().find(|n| n.name().is_some_and(|n| n.starts_with(start)));
        found.unwrap_or_else(|| panic!("the enemy has no {start}")).index()
    }

    /// An animation at a time, between its keyframes
    fn moves(&self, name: &str, time: f64) -> Moves {
        let animation = self.glb.doc.animations().find(|a| a.name() == Some(name)).expect("an animation");
        let mut out = Moves::new();
        for channel in animation.channels() {
            let reader = channel.reader(|_| Some(&self.glb.blob));
            let times: Vec<f64> = reader.read_inputs().expect("times").map(f64::from).collect();
            let next = times.iter().position(|&t| t > time).unwrap_or(times.len());
            let (a, b) = (next.saturating_sub(1), next.min(times.len() - 1));
            let mix = if a == b { 0.0 } else { ((time - times[a]) / (times[b] - times[a])).clamp(0.0, 1.0) };
            let blend = |values: Vec<[f32; 3]>| {
                let [a, b] = [a, b].map(|i| DVec3::from_array(values[i].map(f64::from)));
                a.lerp(b, mix)
            };
            let entry = out.entry(channel.target().node().index()).or_default();
            match reader.read_outputs().expect("values") {
                ReadOutputs::Translations(v) => entry.0 = Some(blend(v.collect())),
                ReadOutputs::Scales(v) => entry.2 = Some(blend(v.collect())),
                ReadOutputs::Rotations(v) => {
                    let v: Vec<[f32; 4]> = v.into_f32().collect();
                    let [a, b] = [a, b].map(|i| DQuat::from_array(v[i].map(f64::from)).normalize());
                    entry.1 = Some(a.slerp(b, mix));
                }
                _ => {}
            }
        }
        out
    }

    /// Where every node is then
    fn places(&self, moves: &Moves) -> Vec<DMat4> {
        let local: Vec<DMat4> = self
            .nodes
            .iter()
            .map(|node| {
                let Some((t, r, s)) = moves.get(&node.index()) else {
                    let m = node.transform().matrix().map(|c| c.map(f64::from));
                    return DMat4::from_cols_array_2d(&m);
                };
                let (t0, r0, s0) = node.transform().decomposed();
                DMat4::from_scale_rotation_translation(
                    s.unwrap_or(DVec3::from_array(s0.map(f64::from))),
                    r.unwrap_or(DQuat::from_array(r0.map(f64::from))),
                    t.unwrap_or(DVec3::from_array(t0.map(f64::from))),
                )
            })
            .collect();
        (0..local.len())
            .map(|i| {
                let (mut m, mut at) = (local[i], self.parents[i]);
                while let Some(up) = at {
                    m = local[up] * m;
                    at = self.parents[up];
                }
                m
            })
            .collect()
    }

    /// Bend the knees, until everything above them is "down" lower
    fn crouch(&self, places: &mut [DMat4], down: f64) {
        let legs: HashSet<usize> = self
            .joints
            .iter()
            .copied()
            .filter(|&j| {
                let name = self.nodes[j].name().unwrap_or("");
                ["Leg", "Foot", "Poleleg"].iter().any(|n| name.starts_with(n))
            })
            .collect();
        let at = |m: &DMat4| m.transform_point3(DVec3::ZERO);
        let drop = DMat4::from_translation(DVec3::new(0.0, -down, -down * 0.25));
        for side in ["L", "R"] {
            let thigh = self.named(&format!("LegThigh.{side}"));
            let shin = self.named(&format!("LegShin.{side}"));
            let foot = self.named(&format!("Foot.{side}"));
            let (hip, knee, ankle) = (at(&places[thigh]), at(&places[shin]), at(&places[foot]));
            let (upper, lower) = (hip.distance(knee), knee.distance(ankle));
            let to = drop.transform_point3(hip);
            let way = ankle - to;
            let long = way.length().min((upper + lower) * 0.999);
            // the knee goes forwards
            let along = (upper * upper - lower * lower + long * long) / (2.0 * long);
            let bend = (upper * upper - along * along).max(0.0).sqrt();
            let way = way.normalize();
            let forward = (DVec3::Z - way * way.z).normalize();
            let bent = to + way * along + forward * bend;
            let about = |from: DVec3, old: DVec3, new: DVec3, to: DVec3| {
                let turn = DQuat::from_rotation_arc((old - from).normalize(), (new - to).normalize());
                DMat4::from_translation(to) * DMat4::from_quat(turn) * DMat4::from_translation(-from)
            };
            let (a, b) = (about(hip, knee, bent, to), about(knee, ankle, ankle, bent));
            places[thigh] = a * places[thigh];
            places[shin] = b * places[shin];
        }
        for &j in self.joints.iter().filter(|j| !legs.contains(j)) {
            places[j] = drop * places[j];
        }
    }
}

struct Skinned {
    pos: Vec<DVec3>,
    bones: Vec<([u16; 4], DVec4)>,
}

pub fn load(glb: &Glb) -> EnemyModel {
    let rig = Rig::new(glb);
    let mut skinned = Skinned { pos: Vec::new(), bones: Vec::new() };
    let mut parts: [EnemyPart; 2] = Default::default();
    let mut gun = 0..0;
    for node in glb.doc.nodes() {
        let Some(mesh) = node.mesh() else { continue };
        // (it has one gun too many: a shotgun)
        if node.name() == Some("Object_21") {
            continue;
        }
        for primitive in mesh.primitives() {
            let reader = primitive.reader(|_| Some(&glb.blob));
            let first = skinned.pos.len();
            let vectors = reader.read_positions().expect("positions");
            skinned.pos.extend(vectors.map(|p| DVec3::from_array(p.map(f64::from))));
            let joints = reader.read_joints(0).expect("bones").into_u16();
            let weights = reader.read_weights(0).expect("weights").into_f32();
            skinned.bones.extend(joints.zip(weights.map(|w| DVec4::from_array(w.map(f64::from)))));
            let part = &mut parts[primitive.material().index().expect("a material").min(1)];
            let uvs: Vec<[f32; 2]> = reader.read_tex_coords(0).expect("texture").into_f32().collect();
            let indices: Vec<usize> =
                reader.read_indices().expect("triangles").into_u32().map(|i| i as usize).collect();
            for t in indices.chunks_exact(3) {
                part.verts.extend([t[0], t[1], t[2]].map(|i| first + i));
                part.uvs.extend([t[0], t[1], t[2]].map(|i| uvs[i]));
            }
            if node.name() == Some("Object_23") {
                gun = first..skinned.pos.len();
            }
        }
    }

    let pose = |places: &[DMat4]| -> Vec<DVec3> {
        let bones: Vec<DMat4> = rig.joints.iter().zip(&rig.unbind).map(|(&j, m)| places[j] * *m).collect();
        let placed = skinned.pos.iter().zip(&skinned.bones).map(|(&p, (joints, weights))| {
            let total: f64 = weights.to_array().iter().sum();
            let moved = (0..4).map(|k| bones[joints[k] as usize].transform_point3(p) * weights[k]);
            moved.sum::<DVec3>() / total.max(1e-6)
        });
        placed.collect()
    };
    // Legs from one animation, and the rest from another
    let legs = ["Leg", "Foot", "Poleleg"];
    let both = |walk: &Moves, arms: &Moves| -> Moves {
        let is_leg = |i: usize| legs.iter().any(|l| rig.nodes[i].name().unwrap_or("").starts_with(l));
        let mut out: Moves = arms.iter().filter(|m| !is_leg(*m.0)).map(|(k, v)| (*k, *v)).collect();
        out.extend(walk.iter().filter(|m| is_leg(*m.0)).map(|(k, v)| (*k, *v)));
        out
    };
    let (low, aim) = (rig.moves("SMGpose2", 0.0), rig.moves("SMGpose3", 0.0));
    let steps: Vec<Moves> =
        (0..ENEMY_STEPS).map(|k| rig.moves("SMGwalk", k as f64 / ENEMY_STEPS as f64)).collect();

    // In the order that data.rs says
    let mut frames: Vec<Vec<DVec3>> = steps.iter().map(|walk| pose(&rig.places(walk))).collect();
    frames.extend(steps.iter().map(|walk| pose(&rig.places(&both(walk, &aim)))));
    frames.push(pose(&rig.places(&low)));
    frames.push(pose(&rig.places(&aim)));
    let standing = &frames[2 * ENEMY_STEPS];
    let bottom = standing.iter().map(|p| p.y).fold(f64::MAX, f64::min);
    let top = standing.iter().map(|p| p.y).fold(f64::MIN, f64::max);
    for k in 1..=ENEMY_CROUCHES {
        let mut places = rig.places(&low);
        rig.crouch(&mut places, (top - bottom) * 0.24 * k as f64 / ENEMY_CROUCHES as f64);
        frames.push(pose(&places));
    }

    let scale = TALL / (top - bottom);
    let place = |p: &DVec3| units(DVec3::new(p.x, bottom - p.y, -p.z) * scale);
    let frames: Vec<Vec<_>> = frames.iter().map(|f| f.iter().map(place).collect()).collect();
    let muzzle = gun.map(|i| frames[2 * ENEMY_STEPS + 1][i]).min_by_key(|v| v[2]).expect("a gun");
    for (i, part) in parts.iter_mut().enumerate() {
        let image = glb.image(i);
        let size = image.width();
        // (dressed in black, and the game is set at night)
        part.tex = solid_texture(&resize(&image, size), |c| (c as f64 * 1.7 + 8.0).min(255.0) as u8);
    }
    EnemyModel { frames, parts, muzzle }
}
