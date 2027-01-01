//! The characters, which come standing with their arms out: this makes them walk,
//! run and jump, and works out how their arms hold the pistol.

use std::f64::consts::{FRAC_PI_2, TAU};
use std::sync::OnceLock;

use bevy::math::{DMat3, DVec3};

use super::{resize, shirts::Shirt, solid_texture, units, Glb};
use crate::data::{
    Model, Texture, NUM_FRAMES, NUM_JUMP_FRAMES, NUM_RISE_FRAMES, NUM_RUN_FRAMES, NUM_SIT_FRAMES,
};

const UPPER: f64 = 56.0; // length of an upper arm
/// The PS1's axes: y down, z away
const FLIP: DVec3 = DVec3::new(1.0, -1.0, -1.0);

fn clamp(v: f64) -> f64 {
    v.clamp(0.0, 1.0)
}

/// Turn a point by "angle" around an axis (0 = x, 1 = y, 2 = z) through "pivot"
fn rot(q: DVec3, axis: usize, angle: f64, pivot: DVec3) -> DVec3 {
    let (a, b) = [(1, 2), (2, 0), (0, 1)][axis];
    let (s, c) = angle.sin_cos();
    let (u, v) = (q[a] - pivot[a], q[b] - pivot[b]);
    let mut r = q;
    r[a] = pivot[a] + c * u - s * v;
    r[b] = pivot[b] + s * u + c * v;
    r
}

/// Keep the planted foot on the floor
fn grounded(rest: &[DVec3], mut posed: Vec<DVec3>) -> Vec<DVec3> {
    let low = rest.iter().zip(&posed).filter(|(p, _)| p.y < 110.0).map(|(_, q)| q.y).fold(f64::MAX, f64::min);
    for q in &mut posed {
        q.y -= low;
    }
    posed
}

/// How much of a leg and of a knee a vertex is
fn leg_weights(p: DVec3, side: f64) -> (f64, f64) {
    let m = if p.x * side > 0.0 { 1.0 } else { 0.0 };
    let leg = m * clamp((195.0 - p.y) / 40.0) * if p.y > 150.0 { clamp(p.x.abs() / 14.0) } else { 1.0 };
    let knee = m * clamp((108.0 - p.y) / 28.0) * if p.y < 150.0 { 1.0 } else { 0.0 };
    (leg, knee)
}

fn arm_weight(p: DVec3) -> f64 {
    clamp((p.x.abs() - 32.0) / 28.0) * clamp((p.y - 270.0) / 20.0)
}

const SIDES: [(f64, f64); 2] = [(1.0, 0.0), (-1.0, std::f64::consts::PI)]; // and phase

fn walk_pose(rest: &[DVec3], t: f64, walking: bool) -> Vec<DVec3> {
    let rad = f64::to_radians;
    let posed = rest
        .iter()
        .map(|&p| {
            let mut q = p;
            for (side, phase) in SIDES {
                // legs: bend knee, then swing from the hip
                if walking {
                    let (leg, knee) = leg_weights(p, side);
                    q = rot(q, 0, knee * rad(50.0) * (t + phase).cos().max(0.0), DVec3::new(0.0, 95.0, 0.0));
                    q = rot(q, 0, -leg * rad(27.0) * (t + phase).sin(), DVec3::new(0.0, 185.0, 0.0));
                }
                // arms: lower from the T-pose, then swing opposite to the leg
                let arm = if p.x * side > 0.0 { arm_weight(p) } else { 0.0 };
                let shoulder = DVec3::new(side * 42.0, 315.0, 0.0);
                q = rot(q, 2, -side * arm * rad(78.0), shoulder);
                if walking {
                    q = rot(q, 0, arm * rad(22.0) * (t + phase).sin(), shoulder);
                }
            }
            q
        })
        .collect();
    grounded(rest, posed)
}

fn run_pose(rest: &[DVec3], t: f64) -> Vec<DVec3> {
    let rad = f64::to_radians;
    let posed = rest
        .iter()
        .map(|&p| {
            let mut q = p;
            for (side, phase) in SIDES {
                let (leg, knee) = leg_weights(p, side);
                // the knee folds far up while the leg comes forward
                q = rot(
                    q,
                    0,
                    knee * rad(18.0 + 85.0 * (t + phase).cos().max(0.0)),
                    DVec3::new(0.0, 95.0, 0.0),
                );
                q = rot(q, 0, -leg * rad(8.0 + 42.0 * (t + phase).sin()), DVec3::new(0.0, 185.0, 0.0));
                // arms: down from the T-pose, elbows bent, pumping
                let arm = if p.x * side > 0.0 { arm_weight(p) } else { 0.0 };
                let fore = arm * clamp((p.x.abs() - 90.0) / 16.0);
                let shoulder = DVec3::new(side * 42.0, 315.0, 0.0);
                q = rot(q, 2, -side * arm * rad(76.0), shoulder);
                let elbow =
                    DVec3::new(side * (42.0 + 56.0 * rad(76.0).cos()), 315.0 - 56.0 * rad(76.0).sin(), 0.0);
                q = rot(q, 0, -fore * rad(80.0), elbow);
                q = rot(q, 0, arm * rad(8.0 + 40.0 * (t + phase).sin()), shoulder);
            }
            // lean forward
            rot(q, 0, clamp((p.y - 175.0) / 50.0) * rad(12.0), DVec3::new(0.0, 185.0, 0.0))
        })
        .collect();
    let mut posed = grounded(rest, posed);
    for q in &mut posed {
        q.y += 18.0 * t.sin().powi(2); // both feet off the ground
    }
    posed
}

/// A moment of a jump. Angles are in degrees, and pairs are the left side and the
/// right.
struct Key {
    /// which of the jump's frames this is
    at: f64,
    /// thighs forwards
    hip: [f64; 2],
    /// shins back
    knee: [f64; 2],
    /// toes down, from level
    toe: [f64; 2],
    /// arms forwards, from hanging
    arm: [f64; 2],
    elbow: f64,
    /// arms down from the T-pose
    lower: f64,
    /// the back, forwards
    lean: f64,
    /// 1 = standing on the lowest foot, 0 = hips where they are when standing
    ground: f64,
}

/// On the spot: crouch, spring up off both feet with the arms swung up, land in a
/// crouch and stand
#[rustfmt::skip]
const JUMP: [Key; 7] = [
    Key { at: 0.0, hip: [0.0; 2], knee: [0.0; 2], toe: [0.0; 2], arm: [0.0; 2], elbow: 0.0, lower: 78.0, lean: 0.0, ground: 1.0 },
    Key { at: 5.5, hip: [52.0; 2], knee: [92.0; 2], toe: [0.0; 2], arm: [-50.0; 2], elbow: 15.0, lower: 74.0, lean: 32.0, ground: 1.0 },
    Key { at: 8.0, hip: [2.0; 2], knee: [6.0; 2], toe: [38.0; 2], arm: [95.0; 2], elbow: 20.0, lower: 74.0, lean: 2.0, ground: 1.0 },
    Key { at: 12.0, hip: [42.0, 30.0], knee: [70.0, 62.0], toe: [30.0; 2], arm: [125.0; 2], elbow: 30.0, lower: 68.0, lean: 8.0, ground: 0.0 },
    Key { at: 16.0, hip: [18.0; 2], knee: [22.0; 2], toe: [12.0; 2], arm: [45.0; 2], elbow: 30.0, lower: 58.0, lean: 8.0, ground: 1.0 },
    Key { at: 19.0, hip: [55.0; 2], knee: [95.0; 2], toe: [0.0; 2], arm: [15.0; 2], elbow: 30.0, lower: 60.0, lean: 36.0, ground: 1.0 },
    Key { at: 24.0, hip: [0.0; 2], knee: [0.0; 2], toe: [0.0; 2], arm: [0.0; 2], elbow: 0.0, lower: 78.0, lean: 0.0, ground: 1.0 },
];

/// On the move: push off one leg, stretch out in the air, come down on the other
/// leg and run on
#[rustfmt::skip]
const LEAP: [Key; 6] = [
    Key { at: 0.0, hip: [15.0, 5.0], knee: [45.0, 25.0], toe: [10.0, 0.0], arm: [-20.0, 25.0], elbow: 70.0, lower: 76.0, lean: 14.0, ground: 1.0 },
    Key { at: 8.0, hip: [65.0, -30.0], knee: [75.0, 8.0], toe: [10.0, 45.0], arm: [-45.0, 60.0], elbow: 75.0, lower: 72.0, lean: 16.0, ground: 1.0 },
    Key { at: 12.0, hip: [74.0, -40.0], knee: [38.0, 42.0], toe: [-10.0, 75.0], arm: [-55.0, 80.0], elbow: 50.0, lower: 56.0, lean: 14.0, ground: 0.0 },
    Key { at: 16.0, hip: [36.0, -12.0], knee: [12.0, 62.0], toe: [-8.0, 60.0], arm: [-15.0, 35.0], elbow: 55.0, lower: 60.0, lean: 10.0, ground: 1.0 },
    Key { at: 20.0, hip: [44.0, 15.0], knee: [66.0, 85.0], toe: [0.0, 55.0], arm: [15.0, -5.0], elbow: 70.0, lower: 68.0, lean: 28.0, ground: 1.0 },
    Key { at: 24.0, hip: [-8.0, 40.0], knee: [18.0, 65.0], toe: [10.0, 15.0], arm: [35.0, -25.0], elbow: 80.0, lower: 76.0, lean: 14.0, ground: 1.0 },
];

#[rustfmt::skip]
const SIT: [Key; 2] = [
    Key { at: 0.0, hip: [0.0; 2], knee: [0.0; 2], toe: [0.0; 2], arm: [0.0; 2], elbow: 0.0, lower: 78.0, lean: 0.0, ground: 0.0 },
    Key { at: 8.0, hip: [84.0; 2], knee: [66.0; 2], toe: [10.0; 2], arm: [52.0; 2], elbow: 30.0, lower: 76.0, lean: 0.0, ground: 0.0 },
];

/// From lying flat (pose.rs turns the body upright meanwhile)
#[rustfmt::skip]
const RISE: [Key; 5] = [
    Key { at: 0.0, hip: [26.0, -12.0], knee: [48.0, 20.0], toe: [25.0; 2], arm: [18.0, -14.0], elbow: 28.0, lower: 28.0, lean: -6.0, ground: 0.0 },
    Key { at: 7.0, hip: [50.0, 20.0], knee: [85.0, 40.0], toe: [10.0; 2], arm: [20.0, 45.0], elbow: 60.0, lower: 62.0, lean: 30.0, ground: 0.0 },
    Key { at: 13.0, hip: [95.0, 55.0], knee: [125.0, 110.0], toe: [0.0, 40.0], arm: [45.0, 30.0], elbow: 40.0, lower: 66.0, lean: 50.0, ground: 1.0 },
    Key { at: 18.0, hip: [60.0, 30.0], knee: [85.0, 60.0], toe: [0.0, 20.0], arm: [25.0, 10.0], elbow: 30.0, lower: 72.0, lean: 34.0, ground: 1.0 },
    Key { at: 24.0, hip: [0.0; 2], knee: [0.0; 2], toe: [0.0; 2], arm: [0.0; 2], elbow: 0.0, lower: 78.0, lean: 0.0, ground: 1.0 },
];

fn jump_pose(rest: &[DVec3], keys: &[Key], at: f64) -> Vec<DVec3> {
    let rad = f64::to_radians;
    let next = keys.iter().position(|k| k.at > at).unwrap_or(keys.len() - 1);
    let (a, b) = (&keys[next - 1], &keys[next]);
    let t = clamp((at - a.at) / (b.at - a.at));
    let t = t * t * (3.0 - 2.0 * t);
    let mix = |a: f64, b: f64| a + (b - a) * t;

    let mut posed: Vec<DVec3> = rest
        .iter()
        .map(|&p| {
            let mut q = p;
            for (i, side) in [1.0, -1.0].into_iter().enumerate() {
                let (leg, knee) = leg_weights(p, side);
                let hip_turn = mix(a.hip[i], b.hip[i]);
                let knee_turn = mix(a.knee[i], b.knee[i]);
                // the foot first, making up for what the leg will turn it
                let foot = knee * clamp((30.0 - p.y) / 12.0);
                let toe = mix(a.toe[i], b.toe[i]) - (knee_turn - hip_turn);
                q = rot(q, 0, foot * rad(toe), DVec3::new(0.0, 24.0, 0.0));
                q = rot(q, 0, knee * rad(knee_turn), DVec3::new(0.0, 95.0, 0.0));
                q = rot(q, 0, -leg * rad(hip_turn), DVec3::new(0.0, 185.0, 0.0));

                let arm = if p.x * side > 0.0 { arm_weight(p) } else { 0.0 };
                let fore = arm * clamp((p.x.abs() - 90.0) / 16.0);
                let shoulder = DVec3::new(side * 42.0, 315.0, 0.0);
                let lower = rad(mix(a.lower, b.lower));
                q = rot(q, 2, -side * arm * lower, shoulder);
                let elbow = DVec3::new(side * (42.0 + UPPER * lower.cos()), 315.0 - UPPER * lower.sin(), 0.0);
                q = rot(q, 0, -fore * rad(mix(a.elbow, b.elbow)), elbow);
                q = rot(q, 0, -arm * rad(mix(a.arm[i], b.arm[i])), shoulder);
            }
            rot(q, 0, clamp((p.y - 175.0) / 50.0) * rad(mix(a.lean, b.lean)), DVec3::new(0.0, 185.0, 0.0))
        })
        .collect();
    let ground = mix(a.ground, b.ground);
    let standing = grounded(rest, posed.clone());
    for (q, on_floor) in posed.iter_mut().zip(standing) {
        *q = q.lerp(on_floor, ground);
    }
    posed
}

/// Axes with x along "u" and y as close to up as that allows
fn frame_of(u: DVec3) -> DMat3 {
    let up = (DVec3::Y - u * u.y).normalize();
    DMat3::from_cols(u, up, u.cross(up))
}

struct Arm {
    verts: Vec<DVec3>,
    /// the vertices of the hand
    hand: Vec<usize>,
    /// where the middle of the pistol's grip belongs
    grip: DVec3,
}

/// Two-bone posing of an arm from the T-pose, so that the wrist heads for
/// "target". Every character's arms and hands differ, so the hand is measured on
/// each. The pistol hand's wrist follows the gun instead of the forearm, and its
/// fingers curl round the grip.
fn pose_arm(rest: &[DVec3], tip: f64, ids: &[usize], side: f64, target: DVec3, grip_hand: bool) -> Arm {
    let shoulder = DVec3::new(side * 42.0, 315.0, 0.0);
    let hand: Vec<usize> = ids.iter().copied().filter(|&i| rest[i].x.abs() > tip - 18.0).collect();
    let palm = hand.iter().map(|&i| rest[i]).sum::<DVec3>() / hand.len() as f64;
    let elbow0 = DVec3::new(side * (42.0 + UPPER), palm.y, palm.z);
    let fore = palm.x.abs() - 42.0 - UPPER;
    let to = target - shoulder;
    let d = to.length().min(UPPER + fore);
    let to = to.normalize();
    let a = (UPPER * UPPER - fore * fore + d * d) / (2.0 * d);
    let pole = DVec3::new(side, -1.0, 0.0).normalize();
    let pole = (pole - to * pole.dot(to)).normalize();
    let elbow = shoulder + to * a + pole * (UPPER * UPPER - a * a).max(0.0).sqrt();
    let t = frame_of(DVec3::new(side, 0.0, 0.0)).transpose();
    let upper_turn = frame_of((elbow - shoulder).normalize()) * t;
    let fore_turn = frame_of((shoulder + to * d - elbow).normalize()) * t;

    // turn the wrist so that the thumb is on top
    let rolled = |point: DVec3, amount: f64| {
        let l = point - elbow0;
        let (s, c) = (-FRAC_PI_2 * amount).sin_cos();
        DVec3::new(l.x, c * l.y - s * l.z, s * l.y + c * l.z)
    };

    let wrist_x = tip - 32.0;
    let knuckle_x = tip - 17.0;
    let wrist0 = DVec3::new(side * wrist_x, palm.y, palm.z);
    let wrist = fore_turn * rolled(wrist0, clamp((wrist_x - 98.0) / 45.0)) + elbow;
    let hand_turn = frame_of(DVec3::Z) * t;

    let verts = ids
        .iter()
        .map(|&i| {
            let q = rest[i];
            let reach = q.x.abs();
            let upper = upper_turn * (q - shoulder) + shoulder;
            let mut lower = fore_turn * rolled(q, clamp((reach - 98.0) / 45.0)) + elbow;
            if grip_hand {
                // bend the fingers towards the palm at two joints
                let mut flat = q;
                for (start, soft, angle) in [(tip - 10.0, 5.0, 65.0_f64), (knuckle_x, 6.0, 80.0)] {
                    let turn = -side * angle.to_radians() * clamp((reach - start + 2.0) / soft);
                    let (s, c) = turn.sin_cos();
                    let (u, v) = (flat.x - side * start, flat.y - (palm.y - 1.0));
                    flat.x = side * start + c * u - s * v;
                    flat.y = palm.y - 1.0 + s * u + c * v;
                }
                let held = hand_turn * (rolled(flat, 1.0) - rolled(wrist0, 1.0)) + wrist;
                lower = lower.lerp(held, clamp((reach - wrist_x + 3.0) / 7.0));
            }
            upper.lerp(lower, clamp((reach - 90.0) / 16.0))
        })
        .collect();

    // just behind the knuckles and to the palm side of them
    let grip = wrist + DVec3::new(0.0, 0.0, knuckle_x - wrist_x) + DVec3::new(-side * 6.0, 1.0, -6.0);
    Arm { verts, hand, grip }
}

/// A character as they come, standing with their arms out
struct Plain {
    /// feet at y=0, centred, 400 units tall (still glTF axes: y up)
    rest: Vec<DVec3>,
    uvs: Vec<[i32; 2]>,
    tris: Vec<[usize; 3]>,
    tex: Texture,
}

/// Everybody, and all they can put on
pub struct Wardrobe {
    people: Vec<Plain>,
    shirts: Vec<Shirt>,
    pub texture: Texture,
    /// each one in each shirt, once somebody has worn it
    made: Vec<OnceLock<Model>>,
}

impl Wardrobe {
    pub(super) fn load(glb: &Glb, (shirts, texture): (Vec<Shirt>, Texture)) -> Wardrobe {
        let people: Vec<Plain> = glb
            .prims()
            .iter()
            .map(|prim| {
                let lo = prim.pos.iter().copied().fold(DVec3::MAX, DVec3::min);
                let hi = prim.pos.iter().copied().fold(DVec3::MIN, DVec3::max);
                let base = DVec3::new((lo.x + hi.x) / 2.0, lo.y, (lo.z + hi.z) / 2.0);
                Plain {
                    rest: prim.pos.iter().map(|&p| (p - base) * (400.0 / (hi.y - lo.y))).collect(),
                    uvs: prim
                        .uv
                        .iter()
                        .map(|uv| [uv.x, uv.y].map(|c| ((c * 128.0) as i32).clamp(0, 127)))
                        .collect(),
                    tris: prim.tris.clone(),
                    tex: solid_texture(&resize(&glb.image(prim.material), 128), |c| c),
                }
            })
            .collect();
        let made = (0..people.len() * shirts.len()).map(|_| OnceLock::new()).collect();
        Wardrobe { people, shirts, texture, made }
    }

    /// How many shirts there are
    pub fn shirts(&self) -> usize {
        self.shirts.len()
    }

    pub fn plain(&self) -> Vec<Model> {
        self.people.iter().map(|person| character(person, None)).collect()
    }

    pub fn dressed(&self, model: usize, shirt: usize) -> &Model {
        self.made[model * self.shirts.len() + shirt]
            .get_or_init(|| character(&self.people[model], Some(&self.shirts[shirt])))
    }
}

fn character(person: &Plain, shirt: Option<&Shirt>) -> Model {
    let mut rest = person.rest.clone();
    let mut tris = person.tris.clone();
    let body_verts = rest.len();
    if let Some(shirt) = shirt {
        let (cloth, seen) = shirt.put_on(&rest, &tris);
        rest.extend(cloth);
        tris = seen;
    }

    let mut frames = vec![walk_pose(&rest, 0.0, false)];
    frames.extend((0..NUM_FRAMES - 1).map(|k| walk_pose(&rest, k as f64 * TAU / 16.0, true)));
    frames.extend((0..NUM_RUN_FRAMES).map(|k| run_pose(&rest, k as f64 * TAU / 8.0)));
    for keys in [&JUMP[..], &LEAP[..]] {
        frames.extend((0..NUM_JUMP_FRAMES).map(|k| jump_pose(&rest, keys, k as f64)));
    }
    frames.extend((0..NUM_SIT_FRAMES).map(|k| jump_pose(&rest, &SIT, k as f64)));
    frames.extend((0..NUM_RISE_FRAMES).map(|k| jump_pose(&rest, &RISE, k as f64)));

    // holding the pistol (the character's right hand is at -x)
    let right: Vec<usize> =
        (0..rest.len()).filter(|&i| arm_weight(rest[i]) > 0.0 && rest[i].x < 0.0).collect();
    let left: Vec<usize> =
        (0..rest.len()).filter(|&i| arm_weight(rest[i]) > 0.0 && rest[i].x > 0.0).collect();
    let tip = rest.iter().map(|p| p.x.abs()).fold(0.0, f64::max);

    let straight = DVec3::new(-42.0, 315.0, 0.0) + DVec3::new(0.14, 0.0, 1.0).normalize() * 200.0;
    let in_close = DVec3::new(0.0, 296.0, 70.0);
    // where the grip goes (None: arm straight out) and where the left hand goes
    let keys = [
        (Some(in_close), DVec3::new(-3.0, 314.0, 64.0)), // ready
        (Some(in_close), DVec3::new(-3.0, 314.0, 46.0)), // slide pulled
        (None, DVec3::new(-3.0, 314.0, 64.0)),           // aim (the left arm is not used)
    ];
    let mut poses = Vec::new();
    let mut palm = Vec::new();
    let mut offset = DVec3::ZERO;
    for (want, left_target) in keys {
        let arm = match want {
            None => {
                let arm = pose_arm(&rest, tip, &right, -1.0, straight, true);
                let middle =
                    arm.hand.iter().map(|i| arm.verts[right.binary_search(i).unwrap()]).sum::<DVec3>()
                        / arm.hand.len() as f64;
                offset = arm.grip - middle;
                arm
            }
            Some(want) => {
                // move the arm until the grip ends up where the other hand can reach
                let mut target = want;
                let mut arm = pose_arm(&rest, tip, &right, -1.0, target, true);
                for _ in 0..7 {
                    target += (want - arm.grip) * 0.7;
                    arm = pose_arm(&rest, tip, &right, -1.0, target, true);
                }
                arm
            }
        };
        let other = pose_arm(&rest, tip, &left, 1.0, left_target, false);
        poses.extend(arm.verts.iter().chain(&other.verts).map(|&v| units(v * FLIP)));
        palm = arm.hand;
    }

    let chest_at = DVec3::new(0.0, 300.0, 0.0);
    let chest = (0..rest.len())
        .min_by(|&a, &b| rest[a].distance(chest_at).total_cmp(&rest[b].distance(chest_at)))
        .unwrap();
    let moving: Vec<usize> = right.iter().chain(&left).copied().collect();

    Model {
        num_verts: rest.len(),
        verts: frames.iter().flatten().map(|&v| units(v * FLIP)).collect(),
        body_verts,
        shirt_uvs: shirt.map_or(Vec::new(), |s| s.uv.clone()),
        shirt_tris: shirt.map_or(Vec::new(), |s| s.tris.iter().map(|t| [t[0], t[2], t[1]]).collect()),
        uvs: person.uvs.clone(),
        tris: tris.iter().map(|t| [t[0], t[2], t[1]]).collect(),
        tex: Texture { size: person.tex.size, rgba: person.tex.rgba.clone() },
        arm_weights: moving.iter().map(|&i| (arm_weight(rest[i]) * 255.0).round_ties_even() as i32).collect(),
        arm_verts: moving,
        arm_right: right.len(),
        arm_poses: poses,
        palm,
        chest,
        grip: units(offset * FLIP),
    }
}
