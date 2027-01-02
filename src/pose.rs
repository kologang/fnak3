//! Posing the characters and the pistol: the same integer maths as the PS1
//! version, which works on vertex positions.

use crate::data::{
    GameData, Gun, Model, NUM_FRAMES, NUM_JUMP_FRAMES, NUM_RISE_FRAMES, NUM_RUN_FRAMES, NUM_SIT_FRAMES, V3,
};
use bevy::math::{Quat, Vec3};

use crate::game::{RELOAD, RPG};
use crate::math::{icos, isin, ramp};

pub const COCK_TIME: i32 = 80; // ticks the whole drawing and cocking takes
const LOW_PITCH: i32 = 820; // how far the arm hangs below aiming (72 degrees)
const ARM_READY: usize = 0; // pistol drawn in close, other hand on the slide
const ARM_PULLED: usize = 1; // slide pulled back
const ARM_AIM: usize = 2; // arm straight out

/// Where the hands hold the RPG: its grip, and under the barrel
const RPG_RIGHT: V3 = [-60, -322, -84];
const RPG_LEFT: V3 = [-44, -326, -92];
const RPG_LOW: i32 = 110; // how far its mouth hangs below aiming
/// The time after a shot when the next rocket starts to go in, and is in
const LOADS: i32 = 60;
const LOADED: i32 = 104;
const WAY_IN: i32 = 380; // and how far it comes, in stored units

/// What a player looks like this tick
#[derive(Default, Clone, PartialEq)]
pub struct Pose {
    pub body: Vec<V3>,
    /// empty when no pistol is held
    pub gun: Vec<V3>,
    pub hand: V3,
    pub pitch: i32,
    pub firing: bool,
    /// what is held, and whether there is a rocket in it
    pub weapon: usize,
    pub loaded: bool,
}

/// How somebody lies who was knocked over
#[derive(Clone, Copy, Debug)]
pub struct Lying {
    /// how far they are turned over backwards: 1024 is on the back
    pub angle: i32,
    /// how far the arms and legs are flung, out of 256
    pub fling: i32,
    /// how far they have got up again, in 256ths of a frame
    pub rise: Option<i32>,
}

/// How somebody looks who dives while aiming, or lies there after that
#[derive(Clone, Copy, Debug)]
pub struct Diving {
    /// how far they are turned over, 1024 being flat, with the head to which side of
    /// where they face
    pub angle: i32,
    pub side: i32,
    /// how far the free arm and the legs are flung, and the knees bent, out of 256
    pub fling: i32,
    pub legs: i32,
    /// how far they have got up again, in 256ths of a frame
    pub rise: Option<i32>,
}

/// Turn somebody over, and put whatever is lowest of them on the floor
pub fn lay_down(verts: &mut [V3], lying: &Lying) {
    let (c, s) = (icos(lying.angle), isin(lying.angle));
    let mut lowest = i32::MIN;
    for v in verts.iter_mut() {
        let [x, y, z] = *v;
        let y = y + 185;
        *v = [x, (y * c + z * s) >> 12, (z * c - y * s) >> 12];
        lowest = lowest.max(v[1]);
    }
    for v in verts {
        v[1] -= lowest;
    }
}

/// The parts of a player's state that decide the pose
pub struct PoseInput {
    pub model: usize,
    pub shirt: usize,
    pub frame: i32,
    pub sprint: bool,
    pub anim: i32,
    /// how far the legs are turned to walk sideways
    pub legs: i32,
    /// whether this is a leap, and how far into the jump it is, in 256ths of a frame
    pub jump: Option<(bool, i32)>,
    /// getting into a car: how far they sit, out of 256
    pub sit: Option<i32>,
    /// with both hands on a motorbike's handlebars
    pub riding: bool,
    /// where those are, for the right hand and the left one, and how far it leans to
    /// the left
    pub grips: [V3; 2],
    pub sway: i32,
    /// knocked over
    pub down: Option<Lying>,
    /// or diving
    pub dive: Option<Diving>,
    pub equipped: bool,
    pub weapon: usize,
    pub cock: i32,
    pub aim: i32,
    /// how far up it points
    pub pitch: i32,
    pub fire_time: i32,
    /// ticks since this player died, and which way they fall
    pub death: Option<(i32, i32)>,
}

/// A blend of two frames, "mix" out of 256 of the way from the first
fn blend_frames(model: &Model, from: i32, to: i32, mix: i32) -> Vec<V3> {
    let a = model.frame(from as usize);
    let b = model.frame(to as usize);
    a.iter().zip(b).map(|(a, b)| std::array::from_fn(|k| a[k] + (((b[k] - a[k]) * mix) >> 8))).collect()
}

/// The pistol's vertices at a position, "scale" 0 = full stored size, 2 = hand
/// sized. "back" is how far the slide is pulled, in stored units, and "pitch"
/// how far the barrel points downwards.
pub fn place_gun(gun: &Gun, at: V3, scale: i32, back: i32, pitch: i32) -> Vec<V3> {
    let (c, s) = (icos(pitch), isin(pitch));
    gun.verts
        .iter()
        .zip(&gun.slide)
        .map(|(v, &slides)| {
            let gy = v[1];
            let gz = v[2] + if slides { back } else { 0 };
            [
                at[0] + (v[0] >> scale),
                at[1] + (((gy * c - gz * s) >> 12) >> scale),
                at[2] + (((gy * s + gz * c) >> 12) >> scale),
            ]
        })
        .collect()
}

/// Put the pistol arm(s) into a pose. "t" is the time into the cocking animation
/// (COCK_TIME or more: finished). Afterwards "aim" (0-256) raises the right arm
/// from hanging to straight out, and "tilt" turns it for the swing of walking and
/// the kick of a shot. Gives the place of the right hand, how far the barrel
/// points down and how far the slide is back.
fn hold_gun(model: &Model, blended: &mut [V3], t: i32, aim: i32, tilt: i32) -> (V3, i32, i32) {
    let still = model.frame(0);
    // The arms move with the chest, which leans and bobs while running
    let chest: V3 = std::array::from_fn(|k| blended[model.chest][k] - still[model.chest][k]);
    let [dx, dy, dz] = chest;

    let cocking = t < COCK_TIME;
    let down = if cocking { 0 } else { 256 - aim };
    let angle = if cocking { 0 } else { ((LOW_PITCH * down) >> 8) + tilt };
    let (c, s) = (icos(angle), isin(angle));
    // the right shoulder
    let (sy, sz) = (-315 + dy, dz);

    // Once cocked only the right arm is posed
    let total = model.arm_verts.len();
    let count = if cocking { total } else { model.arm_right };

    for i in 0..count {
        let left = i >= model.arm_right;
        let (from, to, mix, amount);
        if t < 32 {
            // bring both hands together
            (from, to, mix, amount) = (ARM_READY, ARM_READY, 0, ramp(t, 0, 24));
        } else if t < 52 {
            // pull the slide
            (from, to, mix, amount) = (ARM_READY, ARM_PULLED, ramp(t, 32, 44), 256);
        } else if left {
            // let go: the left arm drops back
            (from, to, mix, amount) = (ARM_PULLED, ARM_PULLED, 0, 256 - ramp(t, 52, 72));
        } else {
            // push the pistol out straight
            (from, to, mix, amount) = (ARM_READY, ARM_AIM, ramp(t, 54, COCK_TIME), 256);
        }

        let a = model.arm_poses[from * total + i];
        let b = model.arm_poses[to * total + i];
        let weight = (model.arm_weights[i] * amount) >> 8;
        let v = &mut blended[model.arm_verts[i]];
        let mut x = a[0] + (((b[0] - a[0]) * mix) >> 8) + dx;
        let mut y = a[1] + (((b[1] - a[1]) * mix) >> 8) + dy;
        let mut z = a[2] + (((b[2] - a[2]) * mix) >> 8) + dz;
        if !left {
            let (ry, rz) = (y - sy, z - sz);
            y = sy + ((ry * c - rz * s) >> 12);
            z = sz + ((ry * s + rz * c) >> 12);
            x += (rz * down * 70) >> 16; // hang clear of the hip
        }
        v[0] += ((x - v[0]) * weight) / 255;
        v[1] += ((y - v[1]) * weight) / 255;
        v[2] += ((z - v[2]) * weight) / 255;
    }

    let mut sum = [0; 3];
    for &i in &model.palm {
        for k in 0..3 {
            sum[k] += blended[i][k];
        }
    }
    // Each character has its own offset, measured from its hand
    let n = model.palm.len() as i32;
    let (gy, gz) = (model.grip[1], model.grip[2]);
    let hand = [
        sum[0] / n + model.grip[0],
        sum[1] / n + ((gy * c - gz * s) >> 12),
        sum[2] / n + ((gy * s + gz * c) >> 12),
    ];

    // The slide follows the hand back, then snaps shut when released
    let back = if t < 52 { (ramp(t, 32, 44) * 48) >> 8 } else { 48 - ((ramp(t, 52, 56) * 48) >> 8) };
    (hand, angle, back)
}

/// Fold a pose into a death "t" ticks after the last hit, the way Counter
/// Strike's players go down: jolted, knees giving way, then flat with a bounce
fn die_pose(verts: &mut [V3], t: i32, dir: i32) {
    let jolt = ramp(t, 0, 8) - ramp(t, 12, 32);
    let buckle = ramp(t, 6, 28) - ramp(t, 36, 56) * 3 / 4;
    let drop = if t < 16 {
        0
    } else if t < 54 {
        (t - 16) * 256 / 38
    } else {
        256
    };
    let mut angle = (drop * drop) >> 6; // speeds up: 1024 is flat
    if t > 54 && t < 70 {
        angle -= (isin((t - 54) * 2048 / 16) * 80) >> 12;
    }
    let (c, s) = (icos(angle), isin(angle) * dir);
    let lift = (32 * isin(angle)) >> 12; // lie on the floor, not in it

    for v in verts {
        let [mut x, mut y, mut z] = *v;
        let h = -y;

        if h > 200 {
            z += dir * ((jolt * (h - 200)) >> 10);
        }
        let knee = 100 - (h - 110).abs();
        if knee > 0 {
            z -= (buckle * knee) >> 9;
        }
        y += (buckle * h.min(200)) >> 10;
        if h > 150 && h < 340 && x.abs() > 55 {
            // arms flung out
            x += if x > 0 { (drop * 36) >> 8 } else { -((drop * 36) >> 8) };
        }

        *v = [x, ((y * c + z * s) >> 12) - lift, (z * c - y * s) >> 12];
    }
}

/// Turn the legs to walk some other way than the body faces. The waist gives way,
/// and the chest and arms stay, or follow a little by "lean"
fn turn_legs(model: &Model, verts: &mut [V3], legs: i32, lean: i32) {
    let mut free = vec![256; verts.len()];
    for (&i, weight) in model.arm_verts.iter().zip(&model.arm_weights) {
        free[i] = 256 - weight * 256 / 255;
    }
    for (v, free) in verts.iter_mut().zip(free) {
        let low = ((255 + v[1]) * 256 / 95).clamp(0, 256) * free / 256;
        let angle = lean + (((legs - lean) * low) >> 8);
        let (c, s) = (icos(angle), isin(angle));
        *v = [(c * v[0] + s * v[2]) >> 12, v[1], (c * v[2] - s * v[0]) >> 12];
    }
}

/// The RPG on the right shoulder, held with both hands, and all of that turned by
/// "angle" about the shoulder. "drawn" is how far it is up already, out of 256.
/// Gives the place of its grip
fn hold_rpg(model: &Model, blended: &mut [V3], drawn: i32, angle: i32) -> V3 {
    let still = model.frame(0);
    let chest: V3 = std::array::from_fn(|k| blended[model.chest][k] - still[model.chest][k]);
    let total = model.arm_verts.len();
    let ready = &model.arm_poses[ARM_READY * total..][..total];
    let (c, s) = (icos(angle), isin(angle));
    let turned = |[x, y, z]: V3| {
        let (y, z) = (y + 315, z);
        [x + chest[0], ((y * c - z * s) >> 12) - 315 + chest[1], ((y * s + z * c) >> 12) + chest[2]]
    };
    for left in [false, true] {
        let arm = if left { model.arm_right..total } else { 0..model.arm_right };
        // the hand is what is furthest forward, and the rest follows it
        let tip = ready[arm.clone()].iter().map(|v| v[2]).min().unwrap_or(-1).min(-1);
        let hand: Vec<&V3> = ready[arm.clone()].iter().filter(|v| v[2] < tip + 26).collect();
        let middle: V3 = std::array::from_fn(|k| hand.iter().map(|v| v[k]).sum::<i32>() / hand.len() as i32);
        let to = if left { RPG_LEFT } else { RPG_RIGHT };
        for i in arm {
            let part = (ready[i][2] * 256 / middle[2].min(-1)).clamp(0, 256);
            let at = turned(std::array::from_fn(|k| ready[i][k] + (((to[k] - middle[k]) * part) >> 8)));
            let weight = (model.arm_weights[i] * drawn) >> 8;
            let v = &mut blended[model.arm_verts[i]];
            for k in 0..3 {
                v[k] += (at[k] - v[k]) * weight / 255;
            }
        }
    }
    let [x, y, z] = RPG_RIGHT;
    turned([x, y + (256 - drawn) / 3, z])
}

/// On a motorbike in a bend the body goes further into it than the bike, from the
/// hips up, also forwards, and the knee on that side comes out
fn sway(verts: &mut [V3], angle: i32) {
    for v in verts {
        let up = (-v[1] - 185).max(0);
        v[0] += (up * isin(angle / 2)) >> 12;
        v[2] -= up / 5;
        let knee = (60 - (v[2] + 75).abs()).clamp(0, 40);
        if up == 0 && v[0] * angle > 0 {
            v[0] += (knee * 3 / 2 * isin(angle)) >> 12;
        }
    }
}

/// Both hands, the right one first, on what there is to hold on a motorbike
fn hold_on(model: &Model, blended: &mut [V3], grips: [V3; 2]) {
    let still = model.frame(0);
    let chest: V3 = std::array::from_fn(|k| blended[model.chest][k] - still[model.chest][k]);
    let total = model.arm_verts.len();
    let ready = &model.arm_poses[ARM_READY * total..][..total];
    for (arm, to) in [0..model.arm_right, model.arm_right..total].into_iter().zip(grips) {
        // as with the RPG: the hand goes there, and the rest of the arm follows it
        let tip = ready[arm.clone()].iter().map(|v| v[2]).min().unwrap_or(-1).min(-1);
        let hand: Vec<&V3> = ready[arm.clone()].iter().filter(|v| v[2] < tip + 26).collect();
        let middle: V3 = std::array::from_fn(|k| hand.iter().map(|v| v[k]).sum::<i32>() / hand.len() as i32);
        for i in arm {
            let part = (ready[i][2] * 256 / middle[2].min(-1)).clamp(0, 256);
            let v = &mut blended[model.arm_verts[i]];
            for k in 0..3 {
                let at = ready[i][k] + chest[k] + (((to[k] - middle[k] - chest[k]) * part) >> 8);
                v[k] += (at - v[k]) * model.arm_weights[i] / 255;
            }
        }
    }
}

impl Pose {
    /// Put the feet on a floor that rises by "slope" (256ths) to the left, right,
    /// back and front: the legs give way or stretch, and the body stays upright.
    /// Somebody "dead" for some ticks goes down onto it with all of their body
    pub fn stand_on(&mut self, slope: [i32; 4], dead: Option<i32>) {
        if slope == [0; 4] {
            return;
        }
        let down = dead.map_or(0, |t| ramp(t, 16, 54));
        for (v, gun) in self.body.iter_mut().map(|v| (v, false)).chain(self.gun.iter_mut().map(|v| (v, true)))
        {
            let [x, y, z] = *v;
            let side = if x > 0 { slope[0] * x } else { slope[1] * -x };
            let along = if z > 0 { slope[2] * z } else { slope[3] * -z };
            // all of a foot, and none of the hips
            let leg = if gun { 0 } else { ((185 + y) * 256 / 150).clamp(0, 256) };
            v[1] -= ((side + along) / 256 * leg.max(down)) / 256;
        }
    }

    /// Go only half of the way here from an earlier pose, to soften a change
    pub fn ease_from(&mut self, old: &Pose) {
        if old.body.len() != self.body.len() {
            return;
        }
        let half = |new: &mut V3, old: &V3| *new = std::array::from_fn(|k| (new[k] + old[k]) / 2);
        self.body.iter_mut().zip(&old.body).for_each(|(new, old)| half(new, old));
        if old.gun.len() == self.gun.len() {
            self.gun.iter_mut().zip(&old.gun).for_each(|(new, old)| half(new, old));
            half(&mut self.hand, &old.hand);
        }
    }
}

/// Diving: the body goes over with the head first, whichever way that is, while the
/// weapon and the eyes stay on what is aimed at
fn dive_pose(data: &GameData, p: &PoseInput, dive: &Diving) -> Pose {
    let model = data.look(p.model, p.shirt);
    let vec = |v: V3| Vec3::new(v[0] as f32, v[1] as f32, v[2] as f32);
    let units = |v: Vec3| [v.x.round() as i32, v.y.round() as i32, v.z.round() as i32];
    let angle = |a: i32| a as f32 * std::f32::consts::TAU / 4096.0;
    let part = |v: i32| v as f32 / 256.0;

    // Flung out, as in the first frame of getting up, or on the way up
    let first = NUM_FRAMES + NUM_RUN_FRAMES + 2 * NUM_JUMP_FRAMES + NUM_SIT_FRAMES;
    let mut body = match dive.rise {
        Some(at) => {
            let frame = (at >> 8).clamp(0, NUM_RISE_FRAMES - 2);
            blend_frames(model, first + frame, first + frame + 1, (at - frame * 256).clamp(0, 256))
        }
        None => blend_frames(model, 0, first, dive.fling * 5 / 8),
    };
    // one knee bent more than the other
    for v in &mut body {
        let below = (v[1] + 95).max(0) as f32;
        let bend = part(dive.legs) * if v[0] > 0 { 1.1 } else { 0.45 };
        if below > 0.0 {
            v[2] += (below * bend.sin()) as i32;
            v[1] -= (below * (1.0 - bend.cos())) as i32;
        }
    }

    // How it is turned over, and how the weapon is aimed. Both hands are there already,
    // as if they stood
    let head_first = Vec3::new(-angle(dive.side).sin(), 0.0, -angle(dive.side).cos());
    let over = Quat::from_axis_angle(Vec3::NEG_Y.cross(head_first).normalize(), angle(dive.angle));
    let kick = if p.fire_time < 16 { (16 - p.fire_time) * 9 } else { 0 };
    let rpg = p.weapon == RPG;
    let loads = ramp(p.fire_time, 24, LOADS - 8) - ramp(p.fire_time, LOADED, RELOAD);
    let pitch = -p.pitch - kick + if rpg { (loads * 170) >> 8 } else { 0 };
    let aimed = Quat::from_rotation_x(angle(pitch));
    let hips = Vec3::new(0.0, -185.0, 0.0);
    let turned = |v: Vec3| over * (v - hips);
    let up = if dive.rise.is_some() { 0 } else { p.aim };

    let (mut low, mut high) = (body.clone(), body.clone());
    let mut out = Pose { weapon: p.weapon, loaded: true, ..Default::default() };
    let (shoulder, arms, guns, hands);
    if rpg {
        shoulder = Vec3::new(0.0, -315.0, 0.0);
        arms = model.arm_verts.len();
        out.loaded = p.fire_time >= LOADS;
        let out_of_it = ((256 - ramp(p.fire_time, LOADS, LOADED)) * WAY_IN) >> 8;
        hands = [hold_rpg(model, &mut low, 256, RPG_LOW), hold_rpg(model, &mut high, 256, 0)];
        guns = [(hands[0], RPG_LOW), (hands[1], 0)].map(|(at, a)| place_gun(&data.rpg, at, 2, -out_of_it, a));
    } else {
        shoulder = Vec3::new(-55.0, -315.0, 0.0);
        arms = model.arm_right;
        let [a, b] =
            [(&mut low, 0), (&mut high, 256)].map(|(body, aim)| hold_gun(model, body, COCK_TIME, aim, 0));
        hands = [a.0, b.0];
        let back = if p.fire_time < 6 { 40 } else { 0 };
        guns = [(a.0, a.1), (b.0, b.1)].map(|(at, a)| place_gun(&data.gun, at, 2, back, a));
    }
    let held = p.equipped;
    let pivot = turned(shoulder);
    // From the body's own way to that of the aim, by how much of it follows
    let follow = |low: V3, high: V3, much: f32| {
        pivot + over.slerp(aimed, much) * (vec(low).lerp(vec(high), much) - shoulder)
    };

    let mut weights = vec![0; body.len()];
    if held {
        for (&i, &weight) in model.arm_verts[..arms].iter().zip(&model.arm_weights) {
            weights[i] = weight;
        }
    }
    let neck = Vec3::new(0.0, -322.0, 0.0);
    let nod = over.slerp(aimed, 0.7 * part(up));
    let mut lowest = f32::MIN;
    let placed: Vec<Vec3> = (0..body.len())
        .map(|i| {
            let weight = weights[i];
            if weight > 0 {
                return follow(low[i], high[i], weight as f32 / 255.0 * part(up));
            }
            let v = vec(body[i]);
            let at = if v.y < neck.y && v.x.abs() < 50.0 {
                turned(neck) + over.slerp(nod, ((neck.y - v.y) / 16.0).min(1.0)) * (v - neck)
            } else {
                turned(v)
            };
            lowest = lowest.max(at.y);
            at
        })
        .collect();
    let down = Vec3::Y * lowest;
    out.body = placed.into_iter().map(|v| units(v - down)).collect();
    if held {
        let much = part(up);
        out.hand = units(follow(hands[0], hands[1], much) - down);
        out.pitch = pitch;
        out.firing = p.fire_time < 6 && p.death.is_none();
        out.gun = guns[0].iter().zip(&guns[1]).map(|(&a, &b)| units(follow(a, b, much) - down)).collect();
    }
    out
}

pub fn pose(data: &GameData, p: &PoseInput) -> Pose {
    let model = data.look(p.model, p.shirt);
    let walk_length = (NUM_FRAMES - 1) * 18;
    let mut out = Pose {
        body: if let Some(sit) = p.sit.filter(|&sit| sit > 0) {
            let first = NUM_FRAMES + NUM_RUN_FRAMES + 2 * NUM_JUMP_FRAMES;
            let at = sit * (NUM_SIT_FRAMES - 1);
            let frame = (at >> 8).min(NUM_SIT_FRAMES - 2);
            blend_frames(model, first + frame, first + frame + 1, at - frame * 256)
        } else if let Some((leap, at)) = p.jump {
            let first = NUM_FRAMES + NUM_RUN_FRAMES + leap as i32 * NUM_JUMP_FRAMES;
            let frame = (at >> 8).clamp(0, NUM_JUMP_FRAMES - 2);
            let mix = (at - frame * 256).clamp(0, 256);
            blend_frames(model, first + frame, first + frame + 1, mix)
        } else if p.sprint {
            // Fewer frames are stored for running: blend between them
            let step = p.anim * NUM_RUN_FRAMES;
            let first = step / walk_length;
            blend_frames(
                model,
                NUM_FRAMES + first,
                NUM_FRAMES + (first + 1) % NUM_RUN_FRAMES,
                (step % walk_length) * 256 / walk_length,
            )
        } else {
            model.frame(p.frame as usize).to_vec()
        },
        ..Default::default()
    };

    if let Some(dive) = &p.dive {
        return dive_pose(data, p, dive);
    }
    if let Some(lying) = &p.down {
        out.body = match lying.rise {
            Some(at) => {
                let first = NUM_FRAMES + NUM_RUN_FRAMES + 2 * NUM_JUMP_FRAMES + NUM_SIT_FRAMES;
                let frame = (at >> 8).clamp(0, NUM_RISE_FRAMES - 2);
                blend_frames(model, first + frame, first + frame + 1, (at - frame * 256).clamp(0, 256))
            }
            // (the first frame of that is flung out)
            None => blend_frames(
                model,
                0,
                NUM_FRAMES + NUM_RUN_FRAMES + 2 * NUM_JUMP_FRAMES + NUM_SIT_FRAMES,
                lying.fling,
            ),
        };
        lay_down(&mut out.body, lying);
        return out;
    }
    if p.legs != 0 && p.jump.is_none() && p.sit.is_none() && p.death.is_none() {
        let lean = if p.equipped { 0 } else { p.legs / 4 };
        turn_legs(model, &mut out.body, p.legs, lean);
    }
    if p.riding {
        sway(&mut out.body, p.sway);
        hold_on(model, &mut out.body, p.grips);
    }
    if !p.equipped {
        if let Some((t, dir)) = p.death {
            out.body = model.frame(0).to_vec();
            die_pose(&mut out.body, t, dir);
        }
        return out;
    }

    // The lowered arm swings a little with the steps, and a shot kicks it up
    // before it settles
    let mut tilt = 0;
    if p.frame != 0 {
        let phase = p.anim * 4096 / walk_length;
        tilt = -(isin(phase) * if p.sprint { 300 } else { 140 }) >> 12;
        tilt = (tilt * (256 - p.aim)) >> 8;
    }
    tilt -= (p.pitch * p.aim) >> 8;
    if p.fire_time < 16 {
        tilt -= (16 - p.fire_time) * 9;
    }
    out.weapon = p.weapon;
    out.loaded = true;
    if p.weapon == RPG {
        // (lowered a little to put the next one in)
        let down = ramp(p.fire_time, 24, LOADS - 8) - ramp(p.fire_time, LOADED, RELOAD);
        tilt += ((RPG_LOW * (256 - p.aim)) >> 8) + ((down * 170) >> 8);
        out.hand = hold_rpg(model, &mut out.body, ramp(p.cock, COCK_TIME / 2, COCK_TIME), tilt);
        out.pitch = tilt;
        out.firing = p.fire_time < 6 && p.death.is_none();
        out.loaded = p.fire_time >= LOADS;
        let out_of_it = ((256 - ramp(p.fire_time, LOADS, LOADED)) * WAY_IN) >> 8;
        out.gun = place_gun(&data.rpg, out.hand, 2, -out_of_it, tilt);
        if let Some((t, dir)) = p.death {
            die_pose(&mut out.body, t, dir);
            die_pose(&mut out.gun, t, dir);
        }
        return out;
    }

    let (hand, pitch, mut back) = hold_gun(model, &mut out.body, p.cock, p.aim, tilt);
    out.hand = hand;
    out.pitch = pitch;
    out.firing = p.fire_time < 6 && p.death.is_none();
    if out.firing {
        back = 40; // the slide blows back
    }
    out.gun = place_gun(&data.gun, hand, 2, back, pitch);
    if let Some((t, dir)) = p.death {
        die_pose(&mut out.body, t, dir);
        die_pose(&mut out.gun, t, dir);
    }
    out
}
