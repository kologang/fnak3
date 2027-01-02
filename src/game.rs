//! The game itself, with no drawing: menus, movement, collision, the gate, the
//! pistol, hits and rounds. A close port of the PS1 version's main.c. One tick
//! is two of the PS1's 60 Hz frames (it ran at 30), and times are in 60ths.

use std::sync::Arc;

use bevy::math::Vec3;

use crate::car::{Car, Controls};
use crate::console::Line;
use crate::controls;
use crate::data::{GameData, Map, GROUND_CELL, NUM_FRAMES, NUM_RISE_FRAMES, UNITS, V3};
use crate::desk::Desk;
use crate::drop::Drop;
use crate::enemy::{off_by, towards, Enemy, MAX_ENEMIES};
use crate::fence::Fence;
use crate::hud::Crosshair;
use crate::hud::CREDITS_WAY;
use crate::math::{icos, isin, isqrt, ramp};
use crate::monster::Monster;
use crate::pose::{self, Diving, Lying, Pose, PoseInput, COCK_TIME};
use crate::rocket::Rocket;
use crate::spawnmenu::SpawnMenu;
use crate::story::{Story, INTRO};
use crate::virus::{Nuke, Virus};
use crate::vote::Vote;
use crate::wire::{wire, wire_enum, Wire};

pub const UP: u32 = 1 << 0;
pub const DOWN: u32 = 1 << 1;
pub const LEFT: u32 = 1 << 2;
pub const RIGHT: u32 = 1 << 3;
pub const CROSS: u32 = 1 << 4;
pub const CIRCLE: u32 = 1 << 5;
pub const SQUARE: u32 = 1 << 6;
pub const TRIANGLE: u32 = 1 << 7;
pub const R2: u32 = 1 << 8; // aims, and the gas in a car
pub const L1: u32 = 1 << 9;
pub const SELECT: u32 = 1 << 10;
pub const START: u32 = 1 << 11;
pub const USE: u32 = 1 << 12; // E on the keyboard: only opens the gate
pub const JUMP: u32 = 1 << 13; // Space: jumps in the world, and selects elsewhere
pub const BACK: u32 = 1 << 14; // Esc: the menu over the world, and back elsewhere
pub const FIRE: u32 = 1 << 15; // click or Enter: as CROSS, but without its jumping
pub const ITEMS: u32 = 1 << 17; // Tab: as TRIANGLE, but never a car's door
pub const DOOR: u32 = 1 << 18; // F: in and out of cars
pub const RUN: u32 = 1 << 19; // Shift: as SQUARE, but never a car's brake
pub const R1: u32 = 1 << 20; // the handbrake in a car, and fires on foot
pub const NOCLIP: u32 = 1 << 21; // V, for those who may
pub const DUCK: u32 = 1 << 22; // Ctrl: flies down in noclip, and aims otherwise
pub const VIEW: u32 = 1 << 23; // C, or both sticks pressed: first person or not
pub const AIM: u32 = 1 << 25; // the right mouse button: aims, and lifts a motorbike's front wheel
pub const BACKWARD: u32 = 1 << 26; // the left stick or D-pad back, or the stick pressed in: a wheelie, on the gas
pub const LEGEND: u32 = 1 << 24; // L, or Select: whether the screen names the buttons
pub const INFO: u32 = 1 << 16; // H: coordinates and frames a second

pub const SPAWN: u32 = 1 << 27; // F1: the menu of what can be spawned, and yes to a vote
pub const NO: u32 = 1 << 28; // F2: no to a vote
pub const DROP: u32 = 1 << 30; // G: throws the weapon in one's hands on the floor
pub const REFILL: u32 = 1 << 29; // R: another magazine. Square does that too while aiming
/// How many can play, and the first of them who is at the other computer
pub const PLAYERS: usize = 4;
pub const GUEST: usize = 2;

/// Pixels a second that the credits go by themselves, and with a button
const CREDITS_SPEED: f32 = 15.0;
const CREDITS_FAST: f32 = 120.0;

pub const DT: i32 = 2; // 60ths of a second per tick
const RATE: i32 = 60;

const CAM_DIST: i32 = 710;
const CAM_HEIGHT: i32 = 450;
const CAR_CAM_DIST: i32 = 1180;
const CAR_CAM_HEIGHT: i32 = 440;
const CAR_CAM_DROP: i32 = 290; // how far down it looks, over its distance
const EYES: i32 = 362; // over the floor, in first person
const SIGHT_DIST: i32 = 400; // how far behind the camera is while aiming
const SIGHT_SIDE: i32 = 62; // how far past the pistol, to keep the arm in view
const SIGHT_HEIGHT: i32 = 400; // and how far over the floor it turns up and down
const SIGHT_LOW: i32 = 270; // the same when one lies there
const SIGHT_FAR: i32 = 300; // and how much further behind, to see all of it
/// Looking up or down, until it is moved: the crosshair is then on somebody's chest
const REST_PITCH: i32 = -28;
pub const MAX_PITCH: i32 = 600; // about 53 degrees
const MAX_LOOK: i32 = 980; // in first person: almost straight up and down
pub const SHOT_RANGE: f32 = 9000.0;
const BODY: i32 = 30; // how far the player stays from walls
pub const BLOCKED: i32 = -128;
const FIRE_DELAY: i32 = 20;
/// What can be held: the numbers of the items
pub const PISTOL: usize = 0;
pub const RPG: usize = 1;
/// (two places, if somebody is that quick)
const MOST_GLIDE: i32 = 512;
pub const ITEM_NAMES: [&str; 2] = ["USP", "RPG"];
/// What goes into each, what one has for it besides that at first, and at most
const MAGAZINE: [i32; 2] = [12, 1];
const SPARE: [i32; 2] = [24, 2];
const MOST_SPARE: i32 = 100;
/// Ticks until the pistol has its next magazine: the arm comes down, and then it is as
/// when it is drawn. And when that is heard
const ARM_DOWN: i32 = 12;
const REFILLED: i32 = ARM_DOWN + COCK_TIME;
const REFILL_HEARD: i32 = ARM_DOWN + 32;
/// Where the RPG's time after a shot stops while there is no other rocket
const NO_ROCKET: i32 = 22;
/// Ticks until the RPG has its next rocket, and when that is taken
pub const RELOAD: i32 = 132;
const RELOADS: i32 = 46;
// Jumps: ticks until the feet leave the floor and ticks of landing, on the spot
// and leaping; and upward speeds, in sixteenths of a unit per tick
const TAKE_OFF: [i32; 2] = [6, 4];
const LANDING: [i32; 2] = [18, 14];
const JUMP_SPEED: i32 = 255;
/// How far over their feet somebody who jumps still gets onto something
const GRAB: i32 = 60;
// Walking as in Counter-Strike 1.6: its friction and acceleration, and its speeds
// for the characters' size. Speeds are in units per 60th of a second
const WALK: i32 = 10;
const SPRINT: i32 = 20;
const AIM_WALK: i32 = 6;
const FRICTION: i32 = 4;
const STOP_SPEED: i32 = 6; // below this friction is no weaker
const ACCELERATE: i32 = 5;
const AIR_ACCELERATE: i32 = 10;
const AIR_SPEED: i32 = 12; // the most one can gain in the air in any direction, in fifths
const JUMP_LIMIT: i32 = 24; // jumping again and again gets no faster than this
const TALL: i32 = 400; // the characters
const FLY: i32 = 20; // noclip's speed, along the floor and up and down
const FLY_FAST: i32 = 40;
const FLY_MARGIN: i32 = 4000; // how far outside the map it can go
const GATE_MOVE: i32 = 90; // ticks to slide open or shut (1.5 s)
const GATE_WAIT: i32 = 3; // seconds it stays open

pub const MAX_HEARTS: i32 = 5;
const TITLE_START: i32 = 30; // the body gets a moment before the title
const TITLE_FADE: i32 = 45;
const TITLE_STAY: i32 = 180; // 3 seconds, from when it starts to appear
/// 60ths of a second to lean in to the PC's screen
pub const ZOOM: i32 = 40;
pub const TITLE_END: i32 = TITLE_START + TITLE_STAY + TITLE_FADE;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Menu,
    Play,
    /// hosting or joining a server
    Multiplayer,
    /// typing a host's address
    Join,
    /// connecting, or for the host to start
    Waiting,
    Options,
    Credits,
    /// choosing one's character and shirt
    Skin,
    /// typing one's nickname
    Name,
    /// which key does what
    Controls,
    /// the crosshair's own options
    Crosshair,
    /// the menu over the world
    Paused,
}

/// What the menus ask of net.rs
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Request {
    Host,
    Join,
    Leave,
    /// leave for the main menu
    Quit,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sound {
    Shot,
    Hurt,
    Boom,
    Crash,
    /// a rocket leaves, and the next one goes in
    Launch,
    Reload,
    Nuke,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Gate {
    #[default]
    Closed,
    Opening,
    Open,
    Closing,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum JumpStage {
    TakeOff,
    Air,
    Landing,
}

#[derive(Clone, Copy, Debug)]
struct Jump {
    /// forwards, from a walk or a run, rather than on the spot
    leap: bool,
    stage: JumpStage,
    time: i32, // in this stage
    up: i32,   // speed the jump starts with
}

impl Jump {
    /// How far through its frames the animation is, in 256ths of one
    fn progress(&self, fall_speed: i32) -> i32 {
        const STAGE: i32 = 8 * 256;
        let part = |t: i32, of: i32| (t * STAGE / of).clamp(0, STAGE);
        match self.stage {
            JumpStage::TakeOff => part(self.time, TAKE_OFF[self.leap as usize]),
            // (after a long drop: ready to land)
            JumpStage::Air => STAGE + part(fall_speed + self.up, 2 * self.up),
            JumpStage::Landing => 2 * STAGE + part(self.time, LANDING[self.leap as usize]),
        }
    }
}

/// Knocked over by a car
#[derive(Clone, Copy, Debug)]
pub struct Down {
    pub stage: DownStage,
    pub time: i32,
    /// in metres a second
    pub vel: Vec3,
    /// how far they turn over in the air, backwards, and how long that takes
    pub turn: i32,
    pub length: i32,
    /// how long a car has been on top of them
    pub under: i32,
    /// they jumped themselves, aiming: which way that went, as an angle
    pub dive: Option<i32>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DownStage {
    Thrown,
    Lying,
    Rising,
}

/// How long they lie there at least, and take to get up
const LIE: i32 = 50;
const RISE: i32 = 66;
/// How long it takes a car to squeeze a heart out of somebody under it
pub const SQUEEZE: i32 = 120;

/// Where somebody is who is being thrown about
pub struct Body {
    pub fx: i32,
    pub fz: i32,
    pub y: i32,
    pub floor: i32,
}

/// Diving while one aims, as Max Payne does: how fast, along the floor and up, how long
/// the body takes to go over, and how much quicker than others one is back up
const DIVE: [f32; 2] = [6.4, 3.0];
const DIVE_TURN: i32 = 30;
const DIVE_RISE: i32 = 3; // halves
const ROLL: i32 = 20; // onto the stomach or back, before getting up

impl Down {
    /// A jump to the side, or any other way
    fn dive(way: i32) -> Down {
        let angle = way as f32 * std::f32::consts::TAU / 4096.0;
        let vel = Vec3::new(-angle.sin() * DIVE[0], DIVE[1], angle.cos() * DIVE[0]);
        Down { stage: DownStage::Thrown, time: 0, vel, turn: 0, length: DIVE_TURN, under: 0, dive: Some(way) }
    }

    /// Whether they can aim and shoot meanwhile
    fn shoots(&self) -> bool {
        self.dive.is_some() && self.stage != DownStage::Rising
    }

    /// How near the floor the eyes are, out of 256
    fn low(&self) -> i32 {
        match self.stage {
            DownStage::Thrown => ramp(self.time, 0, 40),
            DownStage::Lying => 256,
            DownStage::Rising => 256 - ramp(self.time, 16, RISE * 3 / 4),
        }
    }

    /// How somebody who dived looks, who faces "yaw"
    fn diving(&self, yaw: i32) -> Option<Diving> {
        let side = ((self.dive? - yaw + 2048) & 4095) - 2048;
        Some(match self.stage {
            DownStage::Thrown => {
                let t = ramp(self.time, 0, DIVE_TURN);
                let angle = (1024 * (512 * t - t * t) / 256) / 256;
                Diving {
                    angle,
                    side,
                    fling: ramp(self.time, 0, 20),
                    legs: ramp(self.time, 2, 18),
                    rise: None,
                }
            }
            DownStage::Lying => {
                Diving { angle: 1024, side, fling: 256, legs: 256 - ramp(self.time, 0, 16), rise: None }
            }
            DownStage::Rising => {
                // (rolled over by now, see "get_up")
                let t = (self.time - ROLL).max(0);
                let angle = 1024 * (256 - ramp(t, 2, (RISE - ROLL) * 3 / 5)) / 256;
                let at = t * (NUM_RISE_FRAMES - 1) * 256 / (RISE - ROLL);
                Diving { angle, side, fling: 256, legs: 0, rise: Some(at) }
            }
        })
    }

    /// Which way they turn while they roll over: onto the nearer of stomach and back
    fn rolled(&self, yaw: i32) -> Option<i32> {
        let side = ((self.dive? - yaw + 2048) & 4095) - 2048;
        Some(if side.abs() > 1400 { (self.dive? + 2048) & 4095 } else { self.dive? })
    }

    pub fn lying(&self) -> Lying {
        // (they end up flat, whichever way round)
        let flat = if self.turn < 0 { -1024 } else { 1024 };
        match self.stage {
            DownStage::Thrown => {
                let t = ramp(self.time, 0, self.length);
                let angle = (self.turn * (512 * t - t * t) / 256) / 256;
                Lying { angle, fling: ramp(self.time, 0, 14), rise: None }
            }
            DownStage::Lying => Lying { angle: flat, fling: 256, rise: None },
            DownStage::Rising => {
                let angle = flat * (256 - ramp(self.time, 4, RISE * 3 / 5)) / 256;
                let at = self.time * (NUM_RISE_FRAMES - 1) * 256 / RISE;
                Lying { angle, fling: 256, rise: Some(at) }
            }
        }
    }

    pub fn makes_sense(&self) -> bool {
        self.vel.is_finite()
            && (0..1_000_000).contains(&self.time)
            && self.turn.abs() < 20000
            && (1..1000).contains(&self.length)
            && (0..=SQUEEZE).contains(&self.under)
            && self.dive.is_none_or(|way| (0..4096).contains(&way))
    }
}

/// Getting into a car, or out
#[derive(Clone, Copy, Debug)]
pub struct Entry {
    pub leaving: bool,
    pub time: i32,
    /// where they stood, and which way they faced
    pub from: V3,
    pub yaw: i32,
}

/// The longest nickname
pub const MAX_NAME: usize = 16;

/// What a nickname is made of
pub fn in_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

/// A nickname without anything else, and no longer than that
pub fn clean_name(name: &str) -> String {
    name.chars().filter(|&c| in_name(c)).take(MAX_NAME).collect()
}

#[derive(Clone, Default)]
pub struct Player {
    /// what others see over their head. Empty for player 2 on the same screen
    pub name: String,
    pub held: u32,
    pub hit: u32,
    pub active: bool,
    pub choosing: bool,
    /// has chosen the character, and now chooses a shirt
    pub dressing: bool,
    pub model: usize,
    /// 0 for none over their own clothes
    pub shirt: usize,
    pub spin: i32,
    pub px: i32,
    pub pz: i32,
    fx: i32, // position in 1/4096 units
    fz: i32,
    vx: i32, // and how far it moves in a 60th of a second
    vz: i32,
    pub yaw: i32,
    pub anim: i32,
    pub height: i32, // the floor underfoot
    pub py: i32,     // where the feet are
    fall_speed: i32,
    jump: Option<Jump>,
    /// how steeply the floor rises to the left, right, back and front, in 256ths
    slope: [i32; 4],
    ease: i32, // ticks left of softening the change to another animation
    pub inventory: bool,
    pub equipped: bool,
    /// which of the items is in their hands when one is, and which they look at
    pub weapon: usize,
    pub item: usize,
    /// which of the items they have
    pub has: [bool; 2],
    /// what is in each weapon, and what they have for it besides that
    pub mags: [i32; 2],
    pub spare: [i32; 2],
    /// ticks since they began to put another magazine in the pistol, or 0
    reload: i32,
    /// how far the ring of them still has to turn until that is in the middle, in 256ths
    /// of a place
    pub glide: i32,
    pub cock: i32,
    pub aim: i32,
    /// how far up the aim is, in the game's angles
    pub pitch: i32,
    pub fire_time: i32,
    look: i32, // 0 = usual camera, 256 = sighting along the pistol
    pub hearts: i32,
    /// ticks since they died
    pub dead_time: i32,
    fall_dir: i32,
    death_swing: i32,
    pub show_info: bool,
    pub frame: i32,
    pub sprint: bool,
    falling: bool,
    /// flying through everything (see console.rs for who may)
    pub noclip: bool,
    /// "wheelie 1": a motorbike on its rear wheel needs no balancing
    pub steady: bool,
    /// while flying: the last place with room to stand, as x, z and floor
    pub safe: (i32, i32, i32),
    /// the car this player is in
    pub car: Option<u32>,
    /// on the way into it or out of it
    pub entry: Option<Entry>,
    /// knocked over, until back up
    pub down: Option<Down>,
    /// ticks before a car can hurt them again
    pub safe_time: i32,
    /// which way the camera turns to, in a car
    pub cam_goal: i32,
    /// where the player looks, which the mouse and right stick turn
    pub cam_yaw: i32,
    /// through the character's own eyes
    pub first: bool,
    /// ticks since they last looked around, in a moving car
    pub look_time: i32,
    /// how far the legs are turned from the body, to walk sideways
    legs: i32,
    /// walking backwards
    back: bool,
    cam_h: i32,
    cam_dist: i32,
    cam_level: i32,
    swing: i32,
    // the camera: where it is, the way round it faces, and its downward tilt
    pub cam_x: i32,
    pub cam_y: i32,
    pub cam_z: i32,
    pub view: i32,
    pub tilt_c: i32,
    pub tilt_s: i32,
    /// sits at the PC, and how close to its screen the camera is, up to ZOOM
    pub using: bool,
    pub zoom: i32,
    /// which of the PCs that is
    pub desk: usize,
    /// what is left of the first look at them, in which they do nothing
    pub intro: i32,
}

impl Player {
    pub fn is_playing(&self) -> bool {
        self.active && !self.choosing
    }

    /// Whether everything that has to be in some range is, in one from elsewhere
    fn makes_sense(&self, models: usize, shirts: usize) -> bool {
        let small = |v: i32| (-(1 << 20)..1 << 20).contains(&v);
        let places = [self.px, self.pz, self.py, self.cam_x, self.cam_y, self.cam_z, self.cam_h];
        let others = [self.cam_dist, self.cam_level, self.fall_speed, self.swing, self.death_swing];
        let angles =
            [self.yaw, self.spin, self.cam_yaw, self.cam_goal, self.view, self.legs, self.vx, self.vz];
        self.name == clean_name(&self.name)
            && self.model < models
            && self.shirt <= shirts
            && self.weapon < ITEM_NAMES.len()
            && self.item < ITEM_NAMES.len()
            && (0..2).all(|i| Player::can_hold(i, self.mags[i], self.spare[i]))
            && (0..REFILLED).contains(&self.reload)
            && self.glide.abs() <= MOST_GLIDE
            && places.into_iter().chain(others).chain(angles).chain(self.slope).all(small)
            && [self.fx >> 12, self.fz >> 12].into_iter().all(small)
            && [self.safe.0, self.safe.1, self.tilt_c, self.tilt_s].into_iter().all(small)
            && (-128..128).contains(&self.height)
            && (-128..128).contains(&self.safe.2)
            && (0..NUM_FRAMES).contains(&self.frame)
            && (0..(NUM_FRAMES - 1) * 18).contains(&self.anim)
            && (0..=MAX_HEARTS).contains(&self.hearts)
            && (0..=ZOOM).contains(&self.zoom)
            && (0..=INTRO).contains(&self.intro)
            && (-1..=1).contains(&self.fall_dir)
            && (-MAX_LOOK..=MAX_LOOK).contains(&self.pitch)
            && [
                self.cock,
                self.aim,
                self.fire_time,
                self.look,
                self.ease,
                self.safe_time,
                self.look_time,
                self.dead_time,
            ]
            .iter()
            .all(|v| (0..1000).contains(v))
            && self
                .entry
                .is_none_or(|e| (0..1000).contains(&e.time) && e.from.into_iter().all(small) && small(e.yaw))
            && self.down.is_none_or(|d| d.makes_sense())
            && self.jump.is_none_or(|j| (0..1000).contains(&j.time) && (1..1000).contains(&j.up))
    }

    /// How solid the "lost" title is, 0-255
    pub fn title_alpha(&self) -> i32 {
        if self.hearts > 0 {
            return 0;
        }
        let fade_in = ramp(self.dead_time, TITLE_START, TITLE_START + TITLE_FADE);
        let fade_out = ramp(self.dead_time, TITLE_START + TITLE_STAY, TITLE_END);
        (fade_in - fade_out).clamp(0, 255)
    }

    /// The items they have
    pub fn items(&self) -> Vec<usize> {
        (0..ITEM_NAMES.len()).filter(|&i| self.has[i]).collect()
    }

    /// What is some places further in the ring of them than the one they look at
    pub fn item_at(&self, places: i32) -> Option<usize> {
        let items = self.items();
        let at = items.iter().position(|&i| i == self.item)? as i32 + places;
        Some(items[at.rem_euclid(items.len() as i32) as usize])
    }

    /// Whether that much can be in a weapon, and carried for it
    pub fn can_hold(weapon: usize, mag: i32, spare: i32) -> bool {
        (0..=MAGAZINE[weapon]).contains(&mag) && (0..=MOST_SPARE).contains(&spare)
    }

    /// Take a weapon away from them, if they have it: what was in it, and for it
    pub fn lose(&mut self, weapon: usize) -> Option<(i32, i32)> {
        if !std::mem::take(&mut self.has[weapon]) {
            return None;
        }
        if self.weapon == weapon {
            (self.equipped, self.reload, self.aim) = (false, 0, 0);
        }
        self.item = self.items().first().copied().unwrap_or(0);
        Some((std::mem::take(&mut self.mags[weapon]), std::mem::take(&mut self.spare[weapon])))
    }

    /// Pick up something that lies there, or only its ammo if they have one. True if
    /// nothing of it is left
    pub fn pick_up(&mut self, drop: &mut Drop) -> bool {
        let weapon = drop.weapon;
        if !self.has[weapon] {
            (self.has[weapon], self.item) = (true, weapon);
            (self.mags[weapon], self.spare[weapon]) = (drop.mag, drop.spare);
            return true;
        }
        let takes = (drop.mag + drop.spare).min(MOST_SPARE - self.spare[weapon]);
        self.spare[weapon] += takes;
        let spare = takes.min(drop.spare);
        drop.spare -= spare;
        drop.mag -= takes - spare;
        takes > 0 && drop.mag + drop.spare == 0
    }

    /// What is in one of their weapons, and what they have besides, as it is shown
    pub fn ammo(&self, weapon: usize) -> String {
        format!("{}/{}", self.mags[weapon], self.spare[weapon])
    }

    /// Give them a weapon, or more for one they have
    pub fn give(&mut self, weapon: usize) -> Result<String, String> {
        let name = ITEM_NAMES[weapon];
        if !self.has[weapon] {
            (self.has[weapon], self.item) = (true, weapon);
            (self.mags[weapon], self.spare[weapon]) = (MAGAZINE[weapon], SPARE[weapon]);
            return Ok(format!("The {name} is in your inventory: {}", self.ammo(weapon)));
        }
        if self.spare[weapon] == MOST_SPARE {
            return Err(format!("You have all the ammo you can carry for the {name}: {}", self.ammo(weapon)));
        }
        self.spare[weapon] = (self.spare[weapon] + MAGAZINE[weapon] + SPARE[weapon]).min(MOST_SPARE);
        Ok(format!("More ammo for the {name}: {}", self.ammo(weapon)))
    }

    /// Put as much into a weapon as goes in, of what they have
    fn fill(&mut self, weapon: usize) {
        let more = (MAGAZINE[weapon] - self.mags[weapon]).min(self.spare[weapon]);
        self.mags[weapon] += more;
        self.spare[weapon] -= more;
    }

    /// Get on with loading what is in their hands. "asked" is for whoever does not wait
    /// until the magazine is empty. Gives when that is heard
    fn load(&mut self, asked: bool, free: bool, dt: i32) -> bool {
        let passes = |from: i32, at: i32| (from..from + dt).contains(&at);
        let holds = self.equipped && free;
        if self.weapon == RPG {
            self.reload = 0;
            // (the next rocket goes in by itself, if there is one)
            let waits = self.mags[RPG] == 0 && (self.spare[RPG] == 0 || !holds);
            if self.fire_time >= RELOAD || waits && self.fire_time >= NO_ROCKET {
                return false;
            }
            let before = self.fire_time;
            self.fire_time = (before + dt).min(if waits { NO_ROCKET } else { RELOAD });
            if self.fire_time == RELOAD {
                self.fill(RPG);
            }
            return passes(before, RELOADS) && holds;
        }
        self.fire_time = (self.fire_time + dt).min(RELOAD);
        if !holds {
            self.reload = 0;
            return false;
        }
        if self.reload == 0 {
            let empty = self.mags[PISTOL] == 0 && self.fire_time >= FIRE_DELAY;
            if (empty || asked) && self.mags[PISTOL] < MAGAZINE[PISTOL] && self.spare[PISTOL] > 0 {
                self.reload = 1;
            }
            return false;
        }
        let before = self.reload;
        self.reload += dt;
        if self.reload >= REFILLED {
            self.reload = 0;
            self.fill(PISTOL);
        }
        passes(before, REFILL_HEARD)
    }

    /// Whether the crosshair is up
    pub fn sighting(&self) -> bool {
        let drawn = self.in_first() && self.car.is_none() && self.cock >= COCK_TIME;
        self.equipped && (self.look > 160 || drawn) && self.hearts > 0
    }

    /// Whether they see through their own eyes now: not while lying somewhere or
    /// climbing into a car
    pub fn in_first(&self) -> bool {
        self.first && self.hearts > 0 && self.down.is_none() && self.entry.is_none()
    }

    /// How high over what is lowest of them their chest is
    pub fn chest(&self) -> i32 {
        300 - self.down.map_or(0, |down| down.low() * 210 / 256)
    }

    /// Turn somebody to look some way
    pub fn face(&mut self, yaw: i32) {
        (self.yaw, self.cam_yaw) = (yaw & 4095, yaw & 4095);
    }

    /// The mouse or right stick
    fn look_around(&mut self, [right, up]: [i32; 2]) {
        let most = if self.first { MAX_LOOK } else { MAX_PITCH };
        self.cam_yaw = (self.cam_yaw + right) & 4095;
        self.pitch = (self.pitch + up).clamp(-most, most);
    }

    /// How fast they move, in 4096ths of a unit
    fn speed(&self) -> i32 {
        let (x, z) = (self.vx as f64, self.vz as f64);
        (x * x + z * z).sqrt() as i32
    }

    /// Friction, and speeding up towards "way" (a direction, or nothing) the way
    /// Counter-Strike does. In the air there is no friction, and only what is gained
    /// across the way one flies counts, which is how turning in the air works
    fn speed_up(&mut self, way: Option<(i32, i32)>, speed: i32, air: bool, dt: i32) {
        for _ in 0..dt {
            let now = self.speed();
            if !air && now > 0 {
                let left = (now - now.max(STOP_SPEED * 4096) * FRICTION / RATE).max(0) as i64;
                self.vx = (self.vx as i64 * left / now as i64) as i32;
                self.vz = (self.vz as i64 * left / now as i64) as i32;
            }
            let Some((x, z)) = way else { continue };
            let along = ((self.vx as i64 * x as i64 + self.vz as i64 * z as i64) >> 12) as i32;
            let most = if air { (speed * 4096).min(AIR_SPEED * 4096 / 5) } else { speed * 4096 };
            let rate = if air { AIR_ACCELERATE } else { ACCELERATE };
            let more = (most - along).clamp(0, rate * speed * 4096 / RATE);
            self.vx += ((more as i64 * x as i64) >> 12) as i32;
            self.vz += ((more as i64 * z as i64) >> 12) as i32;
        }
    }

    /// Standing or walking, with their hands free
    pub fn on_feet(&self) -> bool {
        self.jump.is_none() && self.fall_speed == 0 && !(self.equipped && self.cock < COCK_TIME)
    }

    /// Down in the car's driver's seat, what the buttons do
    pub fn controls(&self, bike: bool) -> Controls {
        if self.inventory {
            return Controls::default();
        }
        let held = |buttons: u32| (self.held & buttons != 0) as i32 as f32;
        // (the stick back is the brake too, without any gas)
        let back = bike && self.held & BACKWARD != 0 && self.held & (CROSS | R2 | RUN) != 0;
        let down = if back { 0.0 } else { held(DOWN) };
        Controls {
            pedal: held(CROSS | UP | R2 | RUN) - held(SQUARE).max(down),
            wheelie: back || bike && self.held & AIM != 0,
            steady: self.steady,
            steer: held(RIGHT) - held(LEFT),
            handbrake: self.held & (R1 | JUMP) != 0,
            nitro: self.held & (CROSS | RUN) != 0,
            lean: held(UP) - held(DOWN),
        }
    }

    /// Whether the driver of something with guns fires them
    pub fn is_shooting(&self) -> bool {
        self.held & (FIRE | CIRCLE) != 0 && !self.inventory && self.hearts > 0
    }

    /// Get into a car
    pub fn sit(&mut self, car: u32) {
        self.car = Some(car);
        self.entry = None;
        self.safe = (self.px, self.pz, self.height);
        self.cam_goal = self.cam_yaw;
        self.look_time = 100;
        (self.vx, self.vz, self.legs) = (0, 0, 0);
        self.frame = 0;
        self.anim = 0;
        self.sprint = false;
        (self.aim, self.reload) = (0, 0);
        self.look = 0;
        self.swing = 0;
    }

    pub fn jump_is_on(&self) -> bool {
        self.jump.is_some()
    }

    pub fn move_to(&mut self, x: i32, z: i32, floor: i32) {
        (self.px, self.pz, self.height) = (x, z, floor);
        self.fx = x * 4096;
        self.fz = z * 4096;
        (self.vx, self.vz) = (0, 0);
    }
}

wire_enum!(Gate { Closed, Opening, Open, Closing });
wire_enum!(JumpStage { TakeOff, Air, Landing });
wire!(Jump { leap, stage, time, up });
wire_enum!(DownStage { Thrown, Lying, Rising });
wire!(Down { stage, time, vel, turn, length, under, dive });
wire!(Entry { leaving, time, from, yaw });
wire!(Player {
    name,
    held,
    hit,
    active,
    choosing,
    dressing,
    model,
    shirt,
    spin,
    px,
    pz,
    fx,
    fz,
    vx,
    vz,
    yaw,
    anim,
    height,
    py,
    fall_speed,
    jump,
    slope,
    ease,
    inventory,
    equipped,
    weapon,
    item,
    has,
    mags,
    spare,
    reload,
    glide,
    cock,
    aim,
    pitch,
    fire_time,
    look,
    hearts,
    dead_time,
    fall_dir,
    death_swing,
    show_info,
    frame,
    sprint,
    falling,
    noclip,
    steady,
    safe,
    car,
    entry,
    down,
    safe_time,
    cam_goal,
    cam_yaw,
    first,
    look_time,
    legs,
    back,
    cam_h,
    cam_dist,
    cam_level,
    swing,
    cam_x,
    cam_y,
    cam_z,
    view,
    tilt_c,
    tilt_s,
    using,
    desk,
    zoom,
    intro
});

/// Somebody who can be shot, by their number
#[derive(Clone, Copy)]
enum Target {
    Enemy(usize),
    Monster(usize),
    Player(usize),
}

pub struct Game {
    pub data: Arc<GameData>,
    /// where this is played: a map, its number in `maps::MAPS`, and that of the one
    /// that is on its way
    pub map: Arc<Map>,
    pub place: usize,
    pub wanted: Option<usize>,
    pub state: State,
    pub menu_item: usize,
    /// a menu over the world: that of the pause, or one reached from there
    pub over: Option<State>,
    pub color: usize,
    /// of all sounds, from 0 to 10
    pub volume: usize,
    /// play something, to hear how loud that is
    pub sample: bool,
    pub crosshair: Crosshair,
    pub controls: controls::Controls,
    /// which of a row's keys is chosen in their menu, and the row and place that waits
    /// for one to be pressed
    pub slot: usize,
    pub binding: Option<(usize, usize)>,
    /// whether what the buttons do is shown in the corner
    pub legend: bool,
    /// the whole game is to close
    pub closing: bool,
    /// how far the credits have gone up, in the screen's pixels
    pub credits: f32,
    /// the character and shirt of whoever plays at this computer
    pub skin: (usize, usize),
    /// and their nickname, what is being typed for it, and what to go on with after
    pub name: String,
    pub name_box: Line,
    then: Option<Request>,
    /// how far they have turned in their menu
    pub spin: i32,
    /// the two at the host's computer, and then the two at the other one: the second of
    /// each comes and goes with a gamepad
    pub players: [Player; PLAYERS],
    pub gate: Gate,
    pub gate_time: i32,
    pub gate_slide: i32,
    pub poses: [Pose; PLAYERS],
    /// sounds started during the last tick, and where
    pub sounds: Vec<(Sound, V3)>,
    /// how far each player looks round in the next tick, to the right and up
    pub turned: [[i32; 2]; PLAYERS],
    /// "sv_cheats 1": everybody can cheat, for themselves
    pub sv_cheats: bool,
    /// "host_cheats 1": only the host (player 1) can
    pub host_cheats: bool,
    /// "party 1": everybody can use the cheats but noclip
    pub party: bool,
    /// for another map
    pub vote: Option<Vote>,
    /// the menus under F1 of the two at this computer, and what was chosen there that the
    /// host has still to be told
    pub spawn_menus: [SpawnMenu; 2],
    pub orders: Vec<(usize, String)>,
    pub cars: Vec<Car>,
    /// what has become of each panel of `Map::fences`
    pub fences: Vec<Fence>,
    /// explosions: where, and how many seconds ago
    pub blasts: Vec<(Vec3, f32)>,
    /// bullets of the truck: from where to where, and how many seconds ago
    pub tracers: Vec<(Vec3, Vec3, f32)>,
    pub rockets: Vec<Rocket>,
    /// weapons that lie about
    pub drops: Vec<Drop>,
    pub viruses: Vec<Virus>,
    pub nukes: Vec<Nuke>,
    /// every PC, with the one that was there from the start first
    pub desks: Vec<Desk>,
    pub enemies: Vec<Enemy>,
    pub next_enemy: u32,
    pub monsters: Vec<Monster>,
    /// "ai 0": nobody of them thinks
    pub ai: bool,
    /// what there is to do on the first map, and whether there is anything
    pub story: Story,
    pub with_story: bool,
    /// for the enemies' chances
    pub dice: u32,
    /// the number the last car got
    pub next_car: u32,
    /// the first player at this computer, when there is another one: 0 or GUEST
    pub online: Option<usize>,
    pub request: Option<Request>,
    /// what to say about the server
    pub notice: String,
    previous: [u32; PLAYERS],
    /// what was held when "pause" last looked, and what the world must not see of it
    menu_held: [u32; 2],
    blocked: [u32; 2],
}

impl Game {
    pub fn new(data: Arc<GameData>) -> Self {
        let count = data.map.fences.len();
        Game {
            map: data.map.clone(),
            place: 0,
            wanted: None,
            data,
            state: State::Menu,
            menu_item: 0,
            over: None,
            color: crate::settings::GREEN,
            volume: 10,
            sample: false,
            crosshair: Crosshair::default(),
            controls: controls::Controls::default(),
            slot: 0,
            binding: None,
            credits: 0.0,
            closing: false,
            legend: false,
            skin: (0, 0),
            name: String::new(),
            name_box: Line::default(),
            then: None,
            spin: 0,
            players: Default::default(),
            gate: Gate::Closed,
            gate_time: 0,
            gate_slide: 0,
            poses: Default::default(),
            sounds: Vec::new(),
            turned: Default::default(),
            sv_cheats: false,
            host_cheats: false,
            party: false,
            vote: None,
            spawn_menus: Default::default(),
            orders: Vec::new(),
            cars: Vec::new(),
            fences: vec![Fence::default(); count],
            blasts: Vec::new(),
            tracers: Vec::new(),
            rockets: Vec::new(),
            drops: Vec::new(),
            viruses: Vec::new(),
            nukes: Vec::new(),
            desks: Vec::new(),
            enemies: Vec::new(),
            next_enemy: 0,
            monsters: Vec::new(),
            ai: true,
            story: Story::default(),
            with_story: false,
            dice: 20127,
            next_car: 0,
            online: None,
            request: None,
            notice: String::new(),
            previous: [0; PLAYERS],
            menu_held: [0; 2],
            blocked: [0; 2],
        }
    }

    /* Over the network */

    /// The player that a half of the screen, or all of it, is for
    pub fn viewer(&self, view: usize) -> usize {
        self.online.unwrap_or(0) + view
    }

    /// The buttons a player held in the last tick
    pub fn last_held(&self, index: usize) -> u32 {
        self.previous[index]
    }

    /// Whether another computer runs the game, and this one only follows
    pub fn is_guest(&self) -> bool {
        self.online == Some(GUEST)
    }

    /// Whether nobody else plays, and the world can wait
    pub fn is_alone(&self) -> bool {
        self.players[1..].iter().all(|p| !p.active)
    }

    /// Buttons that are down already, and so not pressed in the next tick
    pub fn ignore_held(&mut self, held: u32) {
        self.previous = [held; PLAYERS];
    }

    /// Everything about the world that changes, for the other computer
    pub fn snapshot(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.place.put(&mut out);
        self.players.put(&mut out);
        (self.gate, self.gate_time, self.gate_slide).put(&mut out);
        (self.sv_cheats, self.host_cheats, self.party).put(&mut out);
        self.vote.put(&mut out);
        self.cars.put(&mut out);
        (self.blasts.clone(), self.next_car, self.previous).put(&mut out);
        self.tracers.put(&mut out);
        self.rockets.put(&mut out);
        self.drops.put(&mut out);
        (self.viruses.clone(), self.nukes.clone()).put(&mut out);
        self.desks.put(&mut out);
        // (only those that are not as they were built)
        let changed = self.fences.iter().enumerate().filter(|f| *f.1 != Fence::default());
        changed.map(|(i, f)| (i as u32, *f)).collect::<Vec<(u32, Fence)>>().put(&mut out);
        (self.enemies.clone(), self.next_enemy).put(&mut out);
        (self.monsters.clone(), self.ai, self.story.clone()).put(&mut out);
        out
    }

    /// Take over what "snapshot" gave there. False, and nothing changes, if it
    /// makes no sense
    pub fn restore(&mut self, mut from: &[u8]) -> bool {
        match usize::get(&mut from) {
            Some(place) if place == self.place => self.wanted = None,
            Some(place) if place < crate::maps::MAPS.len() => {
                // (nothing in there makes sense without its map: first that)
                self.wanted = Some(place);
                return true;
            }
            _ => return false,
        }
        type State = ([Player; PLAYERS], (Gate, i32, i32), (bool, bool, bool));
        let Some((players, gate, rules)) = State::get(&mut from) else { return false };
        let Some(vote) = Option::<Vote>::get(&mut from) else { return false };
        let Some(cars) = Vec::<Car>::get(&mut from) else { return false };
        let Some((blasts, next_car, previous)) = Wire::get(&mut from) else { return false };
        let Some(tracers) = Vec::<(Vec3, Vec3, f32)>::get(&mut from) else { return false };
        let Some(rockets) = Vec::<Rocket>::get(&mut from) else { return false };
        let Some(drops) = Vec::<Drop>::get(&mut from) else { return false };
        let Some((viruses, nukes)) = <(Vec<Virus>, Vec<Nuke>)>::get(&mut from) else { return false };
        let Some(desks) = Vec::<Desk>::get(&mut from) else { return false };
        let Some(changed) = Vec::<(u32, Fence)>::get(&mut from) else { return false };
        let Some((enemies, next_enemy)) = <(Vec<Enemy>, u32)>::get(&mut from) else { return false };
        type Hunt = (Vec<Monster>, bool, Story);
        let Some((monsters, ai, story)) = Hunt::get(&mut from) else { return false };
        let mut fences = vec![Fence::default(); self.map.fences.len()];
        for (i, fence) in changed {
            match fences.get_mut(i as usize) {
                Some(f) if fence.makes_sense() => *f = fence,
                _ => return false,
            }
        }
        let sound =
            players.iter().all(|p| p.makes_sense(self.data.models.len(), self.data.wardrobe.shirts()))
                && cars.iter().all(|car| car.makes_sense(self.data.cars.len()))
                && cars.len() <= crate::car::MAX_CARS
                && desks.len() <= crate::desk::MAX_DESKS
                && desks.iter().all(Desk::makes_sense)
                && players.iter().all(|p| !p.using && p.zoom == 0 || p.desk < desks.len())
                && rockets.len() <= crate::rocket::MAX_ROCKETS
                && rockets.iter().all(Rocket::makes_sense)
                && drops.len() <= crate::drop::MAX_DROPS
                && drops.iter().all(Drop::makes_sense)
                && viruses.len() <= crate::virus::MAX_VIRUSES
                && viruses.iter().all(Virus::makes_sense)
                && nukes.iter().all(Nuke::makes_sense)
                && enemies.len() <= MAX_ENEMIES
                && enemies.iter().all(Enemy::makes_sense)
                && monsters.len() <= crate::monster::MAX_MONSTERS
                && monsters.iter().all(Monster::makes_sense)
                && story.makes_sense()
                && vote.is_none_or(|v| v.makes_sense())
                && (0..=GATE_MOVE.max(RATE * GATE_WAIT) * 100).contains(&gate.1)
                && (0..=self.map.gate_slide).contains(&gate.2);

        if !sound || !from.is_empty() {
            return false;
        }
        for (i, p) in players.iter().enumerate() {
            // (somebody in other clothes has to be posed anew)
            if (p.model, p.shirt) != (self.players[i].model, self.players[i].shirt) {
                self.poses[i] = Pose::default();
            }
        }
        self.players = players;
        (self.gate, self.gate_time, self.gate_slide) = gate;
        (self.sv_cheats, self.host_cheats, self.party) = rules;
        self.vote = vote;
        self.cars = cars;
        (self.blasts, self.next_car, self.previous) = (blasts, next_car, previous);
        (self.tracers, self.rockets, self.desks) = (tracers, rockets, desks);
        self.drops = drops;
        (self.viruses, self.nukes) = (viruses, nukes);
        self.fences = fences;
        (self.enemies, self.next_enemy) = (enemies, next_enemy);
        (self.monsters, self.ai, self.story) = (monsters, ai, story);
        true
    }

    /// The second player at a computer comes, and chooses a character first
    pub fn join(&mut self, index: usize) {
        let next = (self.players[index - 1].model + 1) % self.data.models.len();
        let p = &mut self.players[index];
        p.active = true;
        p.choosing = true;
        p.dressing = false;
        p.name.clear();
        p.shirt = 0;
        p.model = next;
        p.spin = 0;
    }

    /// Somebody at another computer comes, who has chosen already
    pub fn arrive(&mut self, skin: (usize, usize), name: &str) {
        let p = &mut self.players[GUEST];
        (p.active, p.choosing, p.name) = (true, false, clean_name(name));
        (p.hit, p.held) = (0, 0);
        self.change(GUEST, skin);
        self.spawn(GUEST);
        self.start_intro(GUEST);
    }

    /// Other clothes, or another character altogether
    pub fn change(&mut self, index: usize, (model, shirt): (usize, usize)) {
        let p = &mut self.players[index];
        p.model = model % self.data.models.len();
        p.shirt = shirt % (self.data.wardrobe.shirts() + 1);
        self.pose_player(index);
    }

    /// Somebody goes
    pub fn part(&mut self, index: usize) {
        self.unseat(index);
        let p = &mut self.players[index];
        (p.active, p.using, p.zoom) = (false, false, 0);
    }

    /// Everybody does but player 1
    fn part_all(&mut self) {
        (1..PLAYERS).for_each(|i| self.part(i));
    }

    /// The server is over, or was not there
    pub fn leave_online(&mut self, state: State) {
        // (the rules of somebody else's game stay there)
        let keep = state == State::Menu && !self.is_guest();
        self.online = None;
        self.over = None;
        self.state = state;
        self.menu_item = 0;
        self.part_all();
        self.sv_cheats &= keep;
        self.host_cheats &= keep;
        self.party &= keep;
        self.ai |= !self.has_spawn_menu();
        self.vote = None;
        self.spawn_menus = Default::default();
        self.orders.clear();
    }

    /// A new game
    fn begin(&mut self) {
        self.state = State::Play;
        self.vote = None;
        self.spawn_menus = Default::default();
        self.notice.clear();
        let one = &mut self.players[0];
        (one.model, one.shirt) = self.skin;
        one.name = self.name.clone();
        (one.hit, one.held) = (0, 0);
        self.players[0].active = true;
        self.players[0].choosing = false;
        self.part_all();
        self.reset_world();
        self.spawn(0);
        self.start_intro(0);
        self.update_player(0, DT);
        self.pose_player(0);
    }

    /// Go to another map, with everybody who plays. From a menu that starts a game
    pub fn enter_map(&mut self, place: usize, map: Arc<Map>) {
        (self.map, self.place, self.wanted) = (map, place, None);
        self.vote = None;
        if self.state != State::Play {
            return self.begin();
        }
        self.over = None;
        for i in 0..PLAYERS {
            self.unseat(i);
            (self.players[i].using, self.players[i].zoom) = (false, 0);
        }
        self.reset_world();
        for i in 0..PLAYERS {
            if self.players[i].active {
                self.spawn(i);
                self.start_intro(i);
                self.pose_player(i);
            }
        }
    }

    /// The map that was asked for cannot be read. Somebody else's game cannot go on
    /// without it
    pub fn map_is_missing(&mut self) {
        self.wanted = None;
        if self.is_guest() {
            self.request = Some(Request::Quit);
        }
    }

    /// The same, for others to join
    pub fn host(&mut self) {
        self.begin();
        self.request = Some(Request::Host);
    }

    /* Collision */

    /// Which list of levels the square of the grid at (x, z) has
    pub fn column_at(&self, x: i32, z: i32) -> Option<usize> {
        let map = &self.map;
        let col = ((x - map.grid_x0) * 16) / map.grid_cell_mm;
        let row = ((z - map.grid_z0) * 16) / map.grid_cell_mm;
        if col < 0 || row < 0 || col >= map.grid_w || row >= map.grid_h {
            return None;
        }
        // Find the last run in this row that starts at or before the column
        let mut low = map.span_rows[row as usize] as usize;
        let mut high = map.span_rows[row as usize + 1] as usize - 1;
        while low < high {
            let mid = (low + high + 1) / 2;
            if map.span_runs[mid][0] <= col {
                low = mid;
            } else {
                high = mid - 1;
            }
        }
        Some(map.span_runs[low][1] as usize)
    }

    /// The (floor, ceiling) pairs of a square, from the lowest up
    pub fn levels(&self, list: usize) -> impl Iterator<Item = (i32, i32)> + '_ {
        let map = &self.map;
        let range = map.span_start[list] as usize..map.span_start[list + 1] as usize;
        range.map(|i| (map.spans[i * 2], map.spans[i * 2 + 1]))
    }

    /// The same for cars, which do not jump onto walls
    pub fn levels_to_drive(&self, list: usize) -> impl Iterator<Item = (i32, i32)> + '_ {
        let map = &self.map;
        let range = map.span_start[list] as usize..map.span_start[list + 1] as usize;
        range.filter(|&i| !map.ledges[i]).map(|i| (map.spans[i * 2], map.spans[i * 2 + 1]))
    }

    /// The floor you would be on after moving to (x, z) from a floor at
    /// "height": up to 0.5 m higher or any distance lower.
    pub fn floor_from(&self, x: i32, z: i32, height: i32) -> i32 {
        let Some(list) = self.column_at(x, z) else { return BLOCKED };
        match self.levels(list).filter(|l| l.0 <= height + 5).last() {
            Some((floor, ceiling)) if ceiling >= height + 14 => floor,
            _ => BLOCKED,
        }
    }

    /// How high the floor of a level really is at (x, z), in units and upwards. The
    /// grid only has the highest part of each square, in tenths of a metre, which on
    /// a slope is well above or below the spot itself
    pub fn surface(&self, x: i32, z: i32, level: i32) -> i32 {
        let map = &self.map;
        let about = (level * map.height_unit) as f64;
        let (px, pz) = (x as f64, z as f64);
        let cell = (x.div_euclid(GROUND_CELL), z.div_euclid(GROUND_CELL));
        let here = map.ground_cells.get(&cell).into_iter().flatten().filter_map(|&i| {
            let [a, b, c] = map.ground[i as usize].map(|p| p.as_dvec3());
            let area = (b.x - a.x) * (c.z - a.z) - (c.x - a.x) * (b.z - a.z);
            let u = ((px - a.x) * (c.z - a.z) - (c.x - a.x) * (pz - a.z)) / area;
            let v = ((b.x - a.x) * (pz - a.z) - (px - a.x) * (b.z - a.z)) / area;
            let over = u >= -1e-6 && v >= -1e-6 && u + v <= 1.0 + 1e-6;
            over.then(|| a.y + (b.y - a.y) * u + (c.y - a.y) * v)
        });
        let best = here.filter(|y| (about - 140.0..=about + 70.0).contains(y)).fold(f64::MIN, f64::max);
        if best == f64::MIN {
            about as i32
        } else {
            best.round() as i32
        }
    }

    pub fn in_gate(&self, x: i32, z: i32) -> bool {
        let m = &self.map;
        x > m.gate_x0 - 20
            && x < m.gate_x1 + 20
            && z > m.gate_z0 + self.gate_slide
            && z < m.gate_z1 + self.gate_slide
    }

    /// Close enough to the doorway, on either side, to use it
    fn near_gate(&self, x: i32, z: i32) -> bool {
        let m = &self.map;
        x > m.gate_x0 - 350 && x < m.gate_x1 + 350 && z > m.gate_z0 && z < m.gate_z1
    }

    /// Whether the action button opens the gate, which the screen then says, rather
    /// than jumping
    pub fn can_open_gate(&self, p: &Player) -> bool {
        self.gate == Gate::Closed && !p.noclip && self.near_gate(p.px, p.pz)
    }

    pub fn can_step(&self, x: i32, z: i32, height: i32) -> bool {
        !self.in_gate(x, z)
            && self.floor_from(x, z, height) != BLOCKED
            && !self.at_desk(x, z, height * self.map.height_unit)
    }

    /// The same from where somebody is, with nothing in between either
    pub fn can_walk(&self, from: (i32, i32), (x, z): (i32, i32), height: i32, y: i32) -> bool {
        self.can_step(x, z, height) && !self.fenced(from, (x, z), y)
    }

    /// The floor under (x, z) for somebody in the air with their feet "feet" units up
    pub fn floor_below(&self, x: i32, z: i32, feet: i32) -> i32 {
        let unit = self.map.height_unit;
        let Some(list) = self.column_at(x, z) else { return BLOCKED };
        match self.levels(list).filter(|l| self.surface(x, z, l.0) <= feet + unit).last() {
            Some((floor, ceiling)) if ceiling >= feet.div_euclid(unit) + 15 && !self.in_gate(x, z) => floor,
            _ => BLOCKED,
        }
    }

    /// How high the ceiling is over a floor, unless that is the sky
    fn ceiling(&self, x: i32, z: i32, floor: i32) -> Option<i32> {
        let list = self.column_at(x, z)?;
        self.levels(list).find(|l| l.0 == floor && l.1 != 127).map(|l| l.1 * self.map.height_unit)
    }

    /// How far back the camera can go from the player before it hits a wall
    fn camera_room(&self, px: i32, pz: i32, height: i32, yaw: i32) -> i32 {
        self.room_behind(px, pz, height, yaw, CAM_DIST)
    }

    fn room_behind(&self, px: i32, pz: i32, height: i32, yaw: i32, most: i32) -> i32 {
        let mut dist = 60;
        while dist < most {
            let x = px + ((isin(yaw) * (dist + 60)) >> 12);
            let z = pz + ((icos(yaw) * (dist + 60)) >> 12);
            if self.floor_from(x, z, height) == BLOCKED || self.in_gate(x, z) {
                break;
            }
            dist += 60;
        }
        dist.min(most).max(240)
    }

    /// The camera for somebody in a car: further back, and swinging round behind it
    /// once nobody has looked around for a while. In first person it is at "eyes",
    /// which look "nose" up already
    pub fn chase_camera(&self, p: &mut Player, speed: f32, turned: [i32; 2], eyes: V3, nose: i32) {
        if p.inventory {
        } else if turned != [0; 2] {
            p.look_around(turned);
            p.look_time = 0;
        } else if speed > 2.0 && p.look_time < 100 {
            p.look_time += 1;
        }
        let first = p.in_first();
        if p.look_time > 40 {
            let towards = |now: i32, goal: i32| {
                let diff = ((goal - now + 2048) & 4095) - 2048;
                let step = diff * DT / 14;
                now + if step == 0 { diff.signum() } else { step }
            };
            p.cam_yaw = towards(p.cam_yaw, if first { p.yaw } else { p.cam_goal }) & 4095;
            p.pitch = towards(p.pitch, REST_PITCH);
        }
        let back = p.held & L1 != 0 && !p.inventory;
        let orbit = (p.cam_yaw + if back { 2048 } else { 0 }) & 4095;
        p.cam_h += (p.py - p.cam_h) / 3;
        let room = self.room_behind(p.px, p.pz, p.height, orbit, CAR_CAM_DIST + (speed * 8.0) as i32);
        p.cam_dist += (room - p.cam_dist) / if room < p.cam_dist { 2 } else { 8 };
        if first {
            [p.cam_x, p.cam_y, p.cam_z] = eyes;
            let pitch = (p.pitch + if back { -nose } else { nose }).clamp(-1000, 1000);
            (p.tilt_c, p.tilt_s) = (icos(pitch), -isin(pitch));
        } else {
            let pivot = p.cam_h - CAR_CAM_HEIGHT + CAR_CAM_DROP;
            let off = p.pitch - REST_PITCH;
            let ((away, up), (c, s)) = swing_up(p.cam_dist, CAR_CAM_DROP, p.cam_dist, off, 110, i32::MAX);
            p.cam_x = p.px + ((isin(orbit) * away) >> 12);
            p.cam_z = p.pz + ((icos(orbit) * away) >> 12);
            p.cam_y = pivot - up;
            (p.tilt_c, p.tilt_s) = (c, s);
        }
        p.cam_level = p.height;
        p.view = (2048 - orbit) & 4095;
    }

    /* Cheats */

    /// Whether player "who" may use cheats on player "target". The host is player 1
    pub fn may_cheat(&self, who: usize, target: usize) -> bool {
        if who == 0 {
            self.sv_cheats || self.host_cheats
        } else {
            self.sv_cheats && target == who
        }
    }

    /// Whether player "who" may use the other cheats, for themselves
    pub fn may_use(&self, who: usize) -> bool {
        self.party || self.may_cheat(who, who)
    }

    /// Switch the cheats on or off. Once nobody can cheat, nobody flies either
    pub fn set_cheats(&mut self, sv: bool, host: bool) {
        (self.sv_cheats, self.host_cheats) = (sv, host);
        if !sv && !host {
            for i in 0..PLAYERS {
                self.set_noclip(i, false);
            }
        }
        self.set_party(self.party);
    }

    /// Let everybody use the cheats but noclip, or only those who may anyway
    pub fn set_party(&mut self, on: bool) {
        self.party = on;
        if !on && !self.sv_cheats && !self.host_cheats {
            self.players.iter_mut().for_each(|p| p.steady = false);
            self.ai = true;
        }
    }

    pub fn set_noclip(&mut self, index: usize, on: bool) {
        if on {
            self.unseat(index);
        }
        let mut p = self.players[index].clone();
        if p.noclip == on {
            return;
        }
        p.noclip = on;
        p.down = None;
        p.fall_speed = 0;
        p.ease = 3;
        if on {
            p.jump = None;
            p.falling = false;
            p.safe = (p.px, p.pz, p.height);
        } else {
            // Drop from here, unless this is inside something: then go back to
            // the last place that was not (or, if the gate has shut on it, the start)
            let here = self.floor_below(p.px, p.pz, -p.py);
            if here != BLOCKED {
                p.height = here;
            } else {
                let (x, z, height) = p.safe;
                if self.can_step(x, z, height) {
                    (p.px, p.pz, p.height) = (x, z, height);
                } else {
                    (p.px, p.pz) = (self.map.spawn_x, self.map.spawn_z);
                    p.height = self.floor_from(p.px, p.pz, 0);
                }
                p.fx = p.px * 4096;
                p.fz = p.pz * 4096;
                p.py = -self.surface(p.px, p.pz, p.height);
                p.cam_h = p.py;
            }
            p.cam_level = p.height;
        }
        self.players[index] = p;
    }

    /// Noclip's movement: through everything, up with the jump button and down
    /// with Ctrl or circle
    fn fly(&self, p: &mut Player, held: u32, way: Option<(i32, i32)>, dt: i32) {
        let m = &self.map;
        let speed = if held & (SQUARE | RUN) != 0 { FLY_FAST } else { FLY };
        // (while aiming, the button that fires does only that)
        let up = if p.equipped && held & (R2 | AIM) != 0 { JUMP } else { CROSS | JUMP };
        let (x, z) = way.unwrap_or((0, 0));
        let rise = (held & up != 0) as i32 - (held & (DUCK | CIRCLE) != 0) as i32;
        let (x1, z1) =
            (m.grid_x0 + m.grid_w * m.grid_cell_mm / 16, m.grid_z0 + m.grid_h * m.grid_cell_mm / 16);
        (p.vx, p.vz) = (0, 0);
        p.fx = (p.fx + x * speed * dt).clamp((m.grid_x0 - FLY_MARGIN) * 4096, (x1 + FLY_MARGIN) * 4096);
        p.fz = (p.fz + z * speed * dt).clamp((m.grid_z0 - FLY_MARGIN) * 4096, (z1 + FLY_MARGIN) * 4096);
        p.px = p.fx >> 12;
        p.pz = p.fz >> 12;
        p.py = (p.py - rise * speed * dt).clamp(-m.sky, FLY_MARGIN);
        let floor = self.floor_below(p.px, p.pz, -p.py);
        if floor != BLOCKED {
            p.height = floor;
            p.safe = (p.px, p.pz, floor);
        }
    }

    /* Players */

    /// Put a player on the road in front of the gate, facing it
    pub fn spawn(&mut self, index: usize) {
        self.unseat(index);
        let (spawn_x, spawn_z) = (self.map.spawn_x, self.map.spawn_z);
        let px = spawn_x;
        let mut pz = spawn_z + index as i32 * 160;
        if self.floor_from(px, pz, 0) == BLOCKED {
            pz = spawn_z;
        }
        let height = self.floor_from(px, pz, 0);
        let up = self.surface(px, pz, height);
        let p = &mut self.players[index];
        p.px = px;
        p.pz = pz;
        p.fx = px * 4096;
        p.fz = pz * 4096;
        p.height = height;
        p.cam_level = height;
        p.py = -up;
        p.cam_h = p.py;
        p.cam_dist = CAM_DIST;
        p.face(1024);
        (p.vx, p.vz, p.legs) = (0, 0, 0);
        p.anim = 0;
        p.fall_speed = 0;
        p.jump = None;
        p.ease = 0;
        p.frame = 0;
        p.sprint = false;
        p.falling = false;
        p.noclip = false;
        p.down = None;
        p.inventory = false;
        p.equipped = false;
        (p.weapon, p.item, p.has) = (PISTOL, PISTOL, [true, false]);
        (p.mags, p.spare, p.reload) = (MAGAZINE, SPARE, 0);
        p.swing = 0;
        p.aim = 0;
        p.pitch = REST_PITCH;
        p.cock = COCK_TIME;
        p.fire_time = RELOAD;
        p.look = 0;
        p.show_info = false;
        p.intro = 0;
        p.hearts = MAX_HEARTS;
        p.dead_time = 0;
        (p.using, p.zoom, p.desk) = (false, 0, 0);
        self.poses[index] = Pose::default();
    }

    /// Put a player on their feet somewhere, out of a car
    pub fn stand(&mut self, index: usize, (x, z, floor): (i32, i32, i32)) {
        let up = self.surface(x, z, floor);
        let p = &mut self.players[index];
        p.move_to(x, z, floor);
        p.py = -up;
        p.fall_speed = 0;
        p.jump = None;
        p.falling = false;
        p.cam_level = floor;
        p.safe_time = 30;
    }

    /// Whether a bullet can pass through (x, z) at "height"
    pub fn open_at(&self, x: i32, z: i32, height: i32) -> bool {
        match self.column_at(x, z) {
            Some(list) if !self.in_gate(x, z) => {
                // (127 is the open sky)
                self.levels(list).any(|(floor, top)| floor <= height && (height <= top || top == 127))
            }
            _ => false,
        }
    }

    /// How far the pistol is to the side of the middle of its owner, as a step
    /// across the floor
    fn gun_offset(&self, index: usize) -> (i32, i32) {
        let side = self.poses[index].hand[0];
        let yaw = self.players[index].yaw;
        ((icos(yaw) * side) >> 12, -(isin(yaw) * side) >> 12)
    }

    /// Where the mouth of what somebody holds is in the world
    pub fn muzzle(&self, index: usize) -> V3 {
        let p = &self.players[index];
        let [x, y, z] = flash_shape(&self.data, &self.poses[index], 0)[0][0];
        let (c, s) = (icos(p.yaw), isin(p.yaw));
        [p.px + ((c * x + s * z) >> 12), p.py + y, p.pz + ((c * z - s * x) >> 12)]
    }

    /// What is under the crosshair: from the camera through the middle of the view
    pub fn sight_line(&self, p: &Player) -> (Vec3, Vec3) {
        let orbit = (2048 - p.view) & 4095;
        let way = Vec3::new(
            (-isin(orbit) * p.tilt_c / 4096) as f32,
            p.tilt_s as f32,
            (-icos(orbit) * p.tilt_c / 4096) as f32,
        );
        (Vec3::new(p.cam_x as f32, p.cam_y as f32, p.cam_z as f32), way.normalize_or(Vec3::X))
    }

    /// Whether nothing solid is between two places
    pub fn clear(&self, from: Vec3, to: Vec3) -> bool {
        let steps = (from.distance(to) / 50.0) as i32 + 1;
        (1..steps).all(|i| {
            let p = from.lerp(to, i as f32 / steps as f32);
            self.open_at(p.x as i32, p.z as i32, (-p.y / self.map.height_unit as f32).floor() as i32)
        })
    }

    /// How far along a line somebody standing with their feet at (x, y, z) is hit
    fn hit_along(from: Vec3, way: Vec3, feet: [i32; 3]) -> Option<f32> {
        let [x, y, z] = feet.map(|v| v as f32);
        let to = Vec3::new(x, y - 200.0, z) - from;
        let flat = Vec3::new(way.x, 0.0, way.z);
        let along = to.dot(flat) / flat.length_squared().max(1e-4);
        let miss = from + way * along - Vec3::new(x, y, z);
        let near = miss.x.hypot(miss.z) < 62.0 && miss.y > -410.0 && miss.y < 5.0;
        (near && along > 0.0 && along < SHOT_RANGE).then_some(along)
    }

    /// Shoot at what is under the crosshair, if nothing solid is in between
    fn shoot(&mut self, index: usize) {
        let p = self.players[index].clone();
        let (eye, way) = self.sight_line(&p);
        let chest = Vec3::new(p.px as f32, (p.py - p.chest()) as f32, p.pz as f32);
        // Until the aim is moved up or down the pistol is level, which has to do
        // for those who cannot, or do not care to
        let level = p.pitch == REST_PITCH && !p.in_first();

        // the nearest of those it would hit
        let hit = self.targets(index).into_iter().filter(|&(feet, _)| {
            let middle = Vec3::new(feet[0] as f32, (feet[1] - 250) as f32, feet[2] as f32);
            let direct =
                Self::hit_along(eye, way, feet).is_some_and(|along| self.clear(chest, eye + way * along));
            direct || level && self.level_shot(index, feet) && self.clear(chest, middle)
        });
        let away = |feet: V3| (feet[0] - p.px).abs() + (feet[2] - p.pz).abs();
        let hit = hit.min_by_key(|t| away(t.0));
        // (or a car, if that is in front of them)
        let near = hit.map_or(f32::MAX, |(feet, _)| ((feet[0] - p.px) as f32).hypot((feet[2] - p.pz) as f32));
        if self.shoot_car(index, eye, way, level, near) {
            return;
        }
        match hit {
            Some((_, Target::Monster(monster))) => self.stun_monster(monster),
            Some((_, Target::Enemy(enemy))) => self.hurt_enemy(enemy, 1, (p.px, p.pz)),
            Some((_, Target::Player(who))) => self.hurt(who, 1, (p.px, p.pz)),
            None => {}
        }
    }

    /// Whoever can be shot by a player, and where their feet are
    fn targets(&self, index: usize) -> Vec<(V3, Target)> {
        let enemies = self.enemies.iter().enumerate().filter(|(_, e)| e.is_up());
        let others = self.players.iter().enumerate();
        let others = others.filter(|&(i, p)| i != index && p.is_playing() && p.hearts > 0);
        let enemies = enemies.map(|(i, e)| (e.feet(), Target::Enemy(i)));
        let monsters = self.monsters.iter().enumerate().map(|(i, m)| (m.feet(), Target::Monster(i)));
        enemies.chain(monsters).chain(others.map(|(i, p)| ([p.px, p.py, p.pz], Target::Player(i)))).collect()
    }

    /// Whether a shot straight ahead passes close enough to somebody
    fn level_shot(&self, index: usize, feet: [i32; 3]) -> bool {
        let p = &self.players[index];
        let (dx, dz) = (-isin(p.yaw), -icos(p.yaw));
        let (side_x, side_z) = self.gun_offset(index);
        let (rx, rz) = (feet[0] - p.px - side_x, feet[2] - p.pz - side_z);
        // (64 bit, as the PS1's numbers only just fit)
        let along = ((rx as i64 * dx as i64 + rz as i64 * dz as i64) >> 12) as i32;
        let beside = ((rx as i64 * dz as i64 - rz as i64 * dx as i64).abs() >> 12) as i32;
        along > 0 && along <= 8000 && beside <= 90 && (feet[1] - p.py).abs() <= 460
    }

    /// Take hearts from a player, for something that came from "from"
    pub fn hurt(&mut self, index: usize, hearts: i32, from: (i32, i32)) {
        let p = &self.players[index];
        if p.intro > 0 {
            return;
        }
        self.sounds.push((Sound::Hurt, [p.px, p.py - 300, p.pz]));
        let left = (self.players[index].hearts - hearts).max(0);
        self.players[index].hearts = left;
        if left > 0 {
            return;
        }

        // (the dead neither fly nor drive)
        self.set_noclip(index, false);
        self.leave_car(index, true);
        let target = self.players[index].clone();
        let (dx, dz) = (target.px - from.0, target.pz - from.1);

        // Shot from behind: fall on the face, otherwise on the back, unless
        // there is a wall that way and room the other way
        let (fx, fz) = (-isin(target.yaw), -icos(target.yaw));
        let dir = if dx as i64 * fx as i64 + dz as i64 * fz as i64 > 0 { -1 } else { 1 };
        let room: [bool; 2] = std::array::from_fn(|i| {
            let way = if i == 1 { -dir } else { dir };
            let x = target.px - ((fx * way * 360) >> 12);
            let z = target.pz - ((fz * way * 360) >> 12);
            self.floor_from(x, z, target.height) != BLOCKED
        });

        // Watch it from whichever side has space, away from the shooter
        let mut best = i32::MIN;
        let mut swing = 800;
        for side in [-800, 800] {
            let orbit = (target.cam_yaw + side) & 4095;
            let away = self.camera_room(target.px, target.pz, target.height, orbit);
            let x = target.px + ((isin(orbit) * away) >> 12);
            let z = target.pz + ((icos(orbit) * away) >> 12);
            let score = away * 2 + (x - from.0).abs() + (z - from.1).abs();
            if score > best {
                best = score;
                swing = side;
            }
        }

        let t = &mut self.players[index];
        t.fall_dir = if !room[0] && room[1] { -dir } else { dir };
        t.death_swing = swing;
        t.inventory = false;
    }

    /// One player's controls, movement, pistol and camera
    fn update_player(&mut self, index: usize, dt: i32) {
        let mut p = self.players[index].clone();
        let dead = p.hearts <= 0;
        let helpless = p.down.is_some_and(|down| !down.shoots());
        let (held, hit) = if dead || helpless { (0, 0) } else { (p.held, p.hit) };

        if p.inventory {
            p.spin = (p.spin + 16 * dt) & 4095;
            // (quick at first, and then slower and slower)
            let most = p.glide.abs();
            p.glide -= p.glide.signum() * (most * dt / 9).max(4 * dt).min(most);
            if hit & (TRIANGLE | ITEMS | CIRCLE) != 0 {
                p.inventory = false;
            } else if hit & CROSS != 0 {
                p.inventory = false;
                p.equipped = (!p.equipped || p.weapon != p.item) && p.has[p.item];
                if p.equipped {
                    p.weapon = p.item;
                    p.cock = if p.weapon == RPG { COCK_TIME / 2 } else { 0 };
                    (p.aim, p.fire_time) = (0, RELOAD);
                    if p.weapon == RPG && p.mags[RPG] == 0 {
                        p.fire_time = NO_ROCKET;
                    }
                }
                p.reload = 0;
            } else if hit & (DROP | SQUARE) != 0 && p.has[p.item] {
                p.inventory = false;
                let item = p.item;
                self.players[index] = p;
                self.drop_weapon(index, item);
                return;
            } else if hit & (LEFT | RIGHT) != 0 && p.items().len() > 1 {
                p.item = p.item_at(if hit & RIGHT != 0 { 1 } else { -1 }).unwrap_or(p.item);
                let way = if hit & RIGHT != 0 { 256 } else { -256 };
                p.glide = (p.glide + way).clamp(-MOST_GLIDE, MOST_GLIDE);
            }
            p.frame = 0;
            p.sprint = false;
            p.anim = 0;
            self.players[index] = p;
            return;
        }

        if hit & VIEW != 0 {
            p.first = !p.first;
            p.look_around([0, 0]);
        }

        // Somebody in a car goes where it goes: see car.rs
        if p.car.is_some() {
            if hit & ITEMS != 0 {
                p.inventory = true;
                (p.spin, p.glide) = (3072, 0);
            }
            if hit & INFO != 0 {
                p.show_info = !p.show_info;
            }
            self.players[index] = p;
            return;
        }

        // The mouse or right stick looks around, and the rest is as in Counter-Strike:
        // forwards, backwards and sideways from there
        p.look_around(self.turned[index]);
        let first = p.in_first();
        let mut side = (held & RIGHT != 0) as i32 - (held & LEFT != 0) as i32;
        let mut walk = (held & UP != 0) as i32 - (held & DOWN != 0) as i32;

        // Holding aim raises the pistol: no running, only careful steps
        let wants = held & (R2 | AIM) != 0 || held & DUCK != 0 && !p.noclip;
        let aiming = p.equipped && wants && p.cock >= COCK_TIME && p.jump.is_none();
        p.frame = 0; // standing
        let run = held & (SQUARE | RUN) != 0 && !aiming;

        // Stand still while cocking the pistol
        let cocking = p.equipped && p.cock < COCK_TIME;
        if cocking {
            p.cock = (p.cock + dt).min(COCK_TIME);
            (walk, side) = (0, 0);
        }
        // (in first person the pistol is always up, as in Counter-Strike)
        let armed = first && p.equipped && !cocking;

        // Which way that is, as far diagonally as straight on
        let way = (walk != 0 || side != 0).then(|| {
            let (c, s) = (icos(p.cam_yaw), isin(p.cam_yaw));
            let (x, z) = (-s * walk - c * side, -c * walk + s * side);
            if walk != 0 && side != 0 {
                (x * 181 / 256, z * 181 / 256)
            } else {
                (x, z)
            }
        });
        let speed = match (aiming, run) {
            (true, _) => AIM_WALK,
            (_, true) => SPRINT,
            _ => WALK,
        };

        // Jump on the spot, or leap when moving, the same way on
        if hit & JUMP != 0
            && p.jump.is_none_or(|j| j.stage == JumpStage::Landing)
            && p.fall_speed == 0
            && !cocking
            && !aiming
            && p.down.is_none()
            && !p.noclip
            && !self.can_open_gate(&p)
            && self.desk_at(&p).is_none()
            && !(hit & CROSS != 0 && self.note_at(&p).is_some())
        {
            let (now, most) = (p.speed(), JUMP_LIMIT * 4096);
            if now > most {
                p.vx = (p.vx as i64 * most as i64 / now as i64) as i32;
                p.vz = (p.vz as i64 * most as i64 / now as i64) as i32;
            }
            let leap = way.is_some() && now > STOP_SPEED * 4096 / 2;
            p.jump = Some(Jump { leap, stage: JumpStage::TakeOff, time: 0, up: JUMP_SPEED });
            p.ease = 3;
        }
        // Or dive that way while aiming, and shoot on the way
        if hit & JUMP != 0 && aiming && p.down.is_none() && !p.falling && p.fall_speed == 0 && !p.noclip {
            let way = way.map_or(p.cam_yaw, |(x, z)| towards(x, z));
            p.down = Some(Down::dive(way));
            (p.vx, p.vz, p.ease) = (0, 0, 2);
        }
        if p.jump.is_some() {
            self.advance_jump(&mut p, way.is_some(), dead, dt);
        }

        // The body turns to where one looks, unless one only stands there
        let behind = ((p.cam_yaw - p.yaw + 2048) & 4095) - 2048;
        if let Some(rolled) = p.down.filter(|d| d.stage == DownStage::Rising).and_then(|d| d.rolled(p.yaw)) {
            let most = 1024 * dt / ROLL + 1;
            p.yaw = (p.yaw + off_by(p.yaw, rolled).clamp(-most, most)) & 4095;
        } else if first {
            p.yaw = p.cam_yaw;
        } else if aiming || way.is_some() && !p.noclip || p.jump.is_some_and(|j| j.leap) {
            let most = if aiming { 200 } else { 120 } * dt;
            p.yaw = (p.yaw + behind.clamp(-most, most)) & 4095;
        } else if way.is_some() {
            p.yaw = p.cam_yaw;
        }

        p.falling = p.fall_speed > 0 && p.jump.is_none();
        p.sprint = false;
        let mut turned = 0;
        if p.noclip {
            p.anim = 0;
            self.fly(&mut p, if cocking { 0 } else { held }, way, dt);
        } else if p.down.is_none() {
            let air = p.falling || p.jump.is_some_and(|j| j.stage == JumpStage::Air);
            p.speed_up(way, speed, air, dt);
            if dead {
                (p.vx, p.vz) = (0, 0);
            }
            self.slide(&mut p, dt);

            // The legs keep pace with the distance covered, and turn to the way it
            // goes. The cycle runs backwards when backing up. A running stride
            // covers more ground than a walking one.
            let now = p.speed();
            if now > 2 * 4096 && !air {
                if way.is_some() {
                    p.back = walk < 0;
                }
                p.sprint = now > 13 * 4096;
                let pace = (if p.sprint { now * 13 / SPRINT } else { now } / 4096).max(1);
                let length = (NUM_FRAMES - 1) * 18;
                p.anim = (p.anim + length + if p.back { -pace } else { pace } * dt) % length;
                p.frame = 1 + p.anim / 18;
                let aside = match (walk, side) {
                    (0, _) => side * 1024,
                    (w, s) => w * s * 512,
                };
                let behind = ((p.cam_yaw - p.yaw + 2048) & 4095) - 2048;
                turned = if way.is_some() { (aside + behind).clamp(-1100, 1100) } else { p.legs };
            } else {
                p.anim = 0;
            }
        }
        p.legs += (turned - p.legs).clamp(-130 * dt, 130 * dt);

        // Raise or lower the pistol, and fire it
        if hit & DROP != 0 && p.equipped && !cocking {
            let weapon = p.weapon;
            self.players[index] = p;
            self.drop_weapon(index, weapon);
            p = self.players[index].clone();
        }
        let asked = hit & REFILL != 0 || aiming && hit & SQUARE != 0;
        if p.load(asked, !cocking && !dead, dt) {
            self.sounds.push((Sound::Reload, [p.px, p.py - 300, p.pz]));
        }
        if p.reload > 0 && p.reload < ARM_DOWN {
            p.aim = (p.aim - 24 * dt).max(0);
        } else if cocking || p.reload > 0 {
            p.aim = 256; // cocking ends with the arm straight out
        } else if aiming && !p.falling || armed {
            p.aim = (p.aim + 24 * dt).min(256);
        } else {
            p.aim = (p.aim - 16 * dt).max(0);
        }

        let trigger = hit & (FIRE | R1) != 0;
        let delay = if p.weapon == RPG { RELOAD } else { FIRE_DELAY };
        let ready = p.fire_time >= delay && p.reload == 0 && p.mags[p.weapon] > 0;
        let fired = (aiming || armed) && p.aim == 256 && trigger && ready;
        if fired {
            p.fire_time = 0;
            p.mags[p.weapon] -= 1;
            self.players[index] = p.clone();
            if p.weapon == RPG {
                self.launch(index);
            } else {
                self.sounds.push((Sound::Shot, [p.px, p.py - 300, p.pz]));
                self.shoot(index);
            }
            // shooting closes inventories when it kills
        }

        if let Some(mut down) = p.down {
            let mut body = Body { fx: p.fx, fz: p.fz, y: p.py, floor: p.height };
            if down.dive.is_some() && down.stage == DownStage::Lying && !dead {
                // They stay there for as long as they aim, and can shoot all around
                let time = down.time + dt;
                let wait = time < 20 || aiming && hit & JUMP == 0 || down.under != 0;
                (down.time, down.stage) =
                    if wait { (time.min(LIE - 2 * dt), down.stage) } else { (0, DownStage::Rising) };
            } else if down.dive.is_some() && down.stage == DownStage::Rising {
                down.time += dt * (DIVE_RISE - 2) / 2;
            }
            let up = self.tumble(&mut body, &mut down, dead, dt);
            (p.fx, p.fz, p.py, p.height) = (body.fx, body.fz, body.y, body.floor);
            (p.px, p.pz) = (p.fx >> 12, p.fz >> 12);
            p.cam_level = p.height;
            if up || down.stage != p.down.map_or(DownStage::Lying, |d| d.stage) {
                p.ease = 3;
            }
            p.down = (!up).then_some(down);
            p.anim = 0;
        }

        // Small steps are taken at once, bigger drops fall with gravity
        let height_unit = self.map.height_unit;
        let ground_y = -self.surface(p.px, p.pz, p.height);
        if p.noclip || p.down.is_some() {
            // (nothing pulls it down)
        } else if let Some(jump) = p.jump.as_mut().filter(|j| j.stage == JumpStage::Air) {
            for _ in 0..dt {
                p.fall_speed += 10;
                p.py += p.fall_speed >> 4;
            }
            // bump the head (but never go through the floor under a low ceiling)
            if let Some(ceiling) = self.ceiling(p.px, p.pz, p.height) {
                let highest = (TALL - ceiling).min(ground_y);
                if p.py < highest {
                    p.py = highest;
                    p.fall_speed = p.fall_speed.max(0);
                }
            }
            if p.fall_speed > 0 && p.py >= ground_y {
                p.py = ground_y;
                p.fall_speed = 0;
                (jump.stage, jump.time) = (JumpStage::Landing, 0);
            }
        } else if p.fall_speed == 0 && ground_y - p.py <= 5 * height_unit {
            p.py = ground_y;
        } else {
            p.jump = None; // (landed on an edge, and slipped off)
            for _ in 0..dt {
                p.fall_speed += 10;
                p.py += p.fall_speed >> 4;
            }
            if p.py >= ground_y {
                p.py = ground_y;
                p.fall_speed = 0;
            }
        }

        // The action button opens the gate
        let busy = cocking || aiming || p.down.is_some() || armed && hit & FIRE != 0;
        let note = self.note_at(&p).filter(|_| hit & (CROSS | USE) != 0 && !busy);
        if let Some(note) = note {
            self.story.notes[note].taken = true;
        } else if hit & (CROSS | USE) != 0 && self.can_open_gate(&p) && !busy {
            self.gate = Gate::Opening;
            self.gate_time = 0;
        } else if let Some(desk) = self.desk_at(&p).filter(|_| hit & (CROSS | USE) != 0 && !busy) {
            (p.using, p.desk) = (true, desk);
            (p.vx, p.vz) = (0, 0);
        }

        // The camera goes where one looks. Holding L1 brings it round to the
        // character's back quickly
        if held & L1 != 0 && !first {
            let step = |diff: i32| if diff.abs() < 6 { diff } else { diff * dt / 6 };
            p.cam_yaw = (p.cam_yaw + step(((p.yaw - p.cam_yaw + 2048) & 4095) - 2048)) & 4095;
            p.pitch += step(REST_PITCH - p.pitch);
        }

        // Ease up and down stairs, and move in quickly near walls. After a drop
        // the camera stays up until it is past the ledge
        let level = -p.cam_level * height_unit;
        // (and only half as high as a jump)
        let follow = if p.jump.is_some() { (level + p.py) / 2 } else { p.py };
        p.cam_h += (if p.noclip { p.py } else { level.min(follow) } - p.cam_h) / 4;
        let room_floor = p.cam_level.max(p.height);
        let noclip = p.noclip; // (the camera goes through walls too)
        let room_at = |p: &Player, height: i32, yaw: i32| {
            if noclip {
                CAM_DIST
            } else {
                self.camera_room(p.px, p.pz, height, yaw)
            }
        };
        let room = room_at(&p, room_floor, p.cam_yaw);
        p.cam_dist += (room - p.cam_dist) / if room < p.cam_dist { 2 } else { 8 };

        // Holding aim brings the camera in behind the pistol
        let sighting = p.equipped && wants && !cocking && !p.falling && p.jump.is_none() && !first;
        if sighting {
            p.look = (p.look + 28 * dt).min(256);
        } else {
            p.look = (p.look - 24 * dt).max(0);
        }

        // Swing round to the front to watch the cocking, then back, and watch a
        // death from the side
        let swing_to = if dead {
            p.death_swing
        } else if cocking && p.cock < 62 && p.weapon == PISTOL {
            1450
        } else {
            0
        };
        let mut swing_step = (swing_to - p.swing) * dt / 10;
        if swing_step == 0 && swing_to != p.swing {
            swing_step = (swing_to - p.swing).signum();
        }
        p.swing += swing_step;
        let mut orbit = (p.cam_yaw + p.swing) & 4095;
        let mut dist = p.cam_dist;
        if p.swing != 0 {
            let room = room_at(&p, p.height, orbit);
            let near = p.cam_dist - ((p.cam_dist - 480) * p.swing.abs()) / 1450;
            dist = room.min(near);
        }

        // Sighting: exactly behind, closer, and across in line with the pistol,
        // so that it points straight up the middle of the screen
        let (mut side_x, mut side_z) = (0, 0);
        if p.look != 0 {
            let off = ((p.cam_yaw - orbit + 2048) & 4095) - 2048;
            orbit = (orbit + ((off * p.look) >> 8)) & 4095;
            let side = self.poses[index].hand[0];
            // (not into a wall)
            let (c, s) = (icos(p.cam_yaw), isin(p.cam_yaw));
            let across = |side: i32| ((c * side) >> 12, -(s * side) >> 12);
            (side_x, side_z) = across(side - SIGHT_SIDE);
            let (x, z) = across(side - SIGHT_SIDE - 40);
            if !p.noclip && !self.can_step(p.px + x, p.pz + z, p.height) {
                (side_x, side_z) = across(side);
            }
            side_x = (side_x * p.look) >> 8;
            side_z = (side_z * p.look) >> 8;
        }

        // (it goes round the shoulder as the aim goes up and down)
        let sighted = |usual: i32, sighted: i32| usual + (((sighted - usual) * p.look) >> 8);
        let (pitch_c, pitch_s) = (icos(p.pitch), isin(p.pitch));
        // (and lower next to somebody who dives)
        let low = p.down.filter(|d| d.dive.is_some()).map_or(0, |d| d.low());
        let behind = dist.min(SIGHT_DIST + ((SIGHT_FAR * low) >> 8));
        let sight_height = SIGHT_HEIGHT - (((SIGHT_HEIGHT - SIGHT_LOW) * low) >> 8);
        let sight_y = (p.cam_h - sight_height + ((behind * pitch_s) >> 12)).min(p.py - 50);
        let level_y = p.cam_h - CAM_HEIGHT;
        // Look at a point a little below the character's chest, so that the view
        // tilts down when the camera is higher than usual
        let drop = (p.py - level_y - if dead { 130 } else { 200 }).clamp(250, 1000);
        let reach_to = if dist < 500 && p.swing == 0 && p.look == 0 { 710 } else { dist };
        // Looking up and down takes the camera round that point, as far as the floor
        // and the ceiling
        let pivot = level_y + drop;
        let roof = self.ceiling(p.px, p.pz, p.height).filter(|_| !p.noclip);
        let most = roof.map_or(i32::MAX, |roof| pivot + roof - 30);
        let off = if dead { 0 } else { p.pitch - REST_PITCH };
        let lowest = (p.py - pivot - 40).max(20);
        let ((back, rise), (c, s)) = swing_up(dist, drop, reach_to, off, lowest, most);
        let back = sighted(back, (behind * pitch_c) >> 12);
        p.cam_x = p.px + side_x + ((isin(orbit) * back) >> 12);
        p.cam_z = p.pz + side_z + ((icos(orbit) * back) >> 12);
        p.cam_y = sighted(pivot - rise, sight_y);
        let (c, s) = (sighted(c, pitch_c), sighted(s, -pitch_s));
        let length = isqrt(c * c + s * s).max(1);
        p.tilt_c = c * 4096 / length;
        p.tilt_s = s * 4096 / length;

        // The camera has its own floor, found the same way as the player's
        let under = self.floor_from(p.cam_x, p.cam_z, p.cam_level);
        p.cam_level = if p.noclip || under == BLOCKED || under < p.height || under - p.height > 40 {
            p.height
        } else {
            under
        };
        // (nor does it go into a slope behind them)
        if under != BLOCKED && !p.noclip && off > 0 {
            p.cam_y = p.cam_y.min(-self.surface(p.cam_x, p.cam_z, under) - 30);
        }
        p.view = (2048 - orbit) & 4095;

        // Or through their own eyes
        if p.in_first() {
            p.cam_h += (p.py - p.cam_h) / 2;
            if p.jump.is_some() || p.falling || p.noclip {
                p.cam_h = p.py;
            }
            (p.cam_x, p.cam_y, p.cam_z) = (p.px, p.cam_h - EYES, p.pz);
            (p.tilt_c, p.tilt_s) = (icos(p.pitch), -isin(p.pitch));
            p.view = (2048 - p.cam_yaw) & 4095;
        }

        // (next to a car Triangle is for its doors)
        let items = hit & ITEMS != 0 || hit & TRIANGLE != 0 && !self.at_car(&p);
        if items && !cocking && !p.falling && p.jump.is_none() && p.down.is_none() {
            p.inventory = true;
            (p.spin, p.glide) = (3072, 0);
        }
        if hit & INFO != 0 {
            p.show_info = !p.show_info;
        }
        self.players[index] = p;
    }

    /// Off their feet, to be thrown about
    pub fn knock_over(&mut self, index: usize, down: Down, yaw: i32) {
        let p = &mut self.players[index];
        p.down = Some(down);
        p.yaw = yaw;
        (p.jump, p.falling, p.fall_speed) = (None, false, 0);
        (p.vx, p.vz, p.legs) = (0, 0, 0);
        (p.inventory, p.sprint, p.aim, p.cock) = (false, false, 0, COCK_TIME);
        (p.ease, p.reload) = (3, 0);
        p.safe_time = 45;
    }

    /// Get on with being thrown, lying there and getting up. True once on their feet
    pub fn tumble(&self, body: &mut Body, down: &mut Down, dead: bool, dt: i32) -> bool {
        down.time += dt;
        let seconds = dt as f32 / 60.0;
        if down.stage == DownStage::Thrown {
            // One axis at a time, and back off walls a little
            for axis in 0..2 {
                let (x, z) = (body.fx >> 12, body.fz >> 12);
                let step =
                    (if axis == 0 { down.vel.x } else { -down.vel.z } * seconds * UNITS * 4096.0) as i32;
                let (mut fx, mut fz) = (body.fx, body.fz);
                if axis == 0 {
                    fx += step
                } else {
                    fz += step
                }
                let ahead = step.signum() * BODY;
                let to = if axis == 0 { ((fx >> 12) + ahead, z) } else { (x, (fz >> 12) + ahead) };
                if self.can_walk((x, z), to, body.floor, body.y)
                    && self.can_step(fx >> 12, fz >> 12, body.floor)
                {
                    (body.fx, body.fz) = (fx, fz);
                    body.floor = self.floor_from(fx >> 12, fz >> 12, body.floor);
                } else if axis == 0 {
                    down.vel.x *= -0.25;
                } else {
                    down.vel.z *= -0.25;
                }
            }
            down.vel.y -= 9.8 * seconds;
            body.y -= (down.vel.y * seconds * UNITS) as i32;
        }
        let ground = -self.surface(body.fx >> 12, body.fz >> 12, body.floor);
        if down.stage != DownStage::Thrown {
            body.y = ground;
        } else if body.y >= ground {
            body.y = ground;
            down.vel.y = if down.vel.y < -3.0 { down.vel.y * -0.25 } else { 0.0 };
            // (sliding along)
            let flat = down.vel.with_y(0.0);
            let slower = (flat.length() - 10.0 * seconds).max(0.0);
            down.vel = (flat.normalize_or_zero() * slower).with_y(down.vel.y);
            if slower == 0.0 && down.vel.y == 0.0 && down.time >= down.length {
                (down.stage, down.time) = (DownStage::Lying, 0);
            }
        }
        if down.stage == DownStage::Lying && down.time >= LIE && down.under == 0 && !dead {
            (down.stage, down.time) = (DownStage::Rising, 0);
        }
        down.stage == DownStage::Rising && down.time >= RISE
    }

    /// The stages of a jump
    fn advance_jump(&self, p: &mut Player, onwards: bool, dead: bool, dt: i32) {
        let Some(mut jump) = p.jump else { return };
        jump.time += dt;
        match jump.stage {
            JumpStage::TakeOff if jump.time >= TAKE_OFF[jump.leap as usize] => {
                (jump.stage, jump.time) = (JumpStage::Air, 0);
                p.fall_speed = -jump.up;
            }
            JumpStage::Landing => {
                // (who walks on does not finish it)
                if jump.time >= if onwards { 6 } else { LANDING[jump.leap as usize] } {
                    p.jump = None;
                    p.ease = 3;
                    return;
                }
            }
            _ => {}
        }
        p.jump = Some(jump);
        if dead && jump.stage != JumpStage::Air {
            p.jump = None;
        }
    }

    /// Move as fast as they go: one axis at a time, so that you slide along walls
    fn slide(&self, p: &mut Player, dt: i32) {
        let air = p.jump.is_some_and(|j| j.stage == JumpStage::Air);
        let feet = -p.py;
        let from = (p.px, p.pz);
        // (whoever got into a table can walk out of it)
        let held_up = !self.at_desk(p.px, p.pz, feet);
        let floor = |x: i32, z: i32, height: i32| {
            if self.fenced(from, (x, z), -feet) || held_up && self.at_desk(x, z, feet) {
                BLOCKED
            } else if air {
                // (they pull themselves up the last bit)
                self.floor_below(x, z, feet + GRAB)
            } else if self.in_gate(x, z) {
                BLOCKED
            } else {
                self.floor_from(x, z, height)
            }
        };
        let (nx, nz) = (p.fx + p.vx * dt, p.fz + p.vz * dt);
        let reach_x = (nx - p.fx).signum() * BODY;
        let reach_z = (nz - p.fz).signum() * BODY;
        let under = floor(nx >> 12, p.pz, p.height);
        if under != BLOCKED && floor((nx >> 12) + reach_x, p.pz, p.height) != BLOCKED {
            p.fx = nx;
            p.px = nx >> 12;
            p.height = under;
        } else {
            p.vx = 0;
        }
        let under = floor(p.px, nz >> 12, p.height);
        if under != BLOCKED && floor(p.px, (nz >> 12) + reach_z, p.height) != BLOCKED {
            p.fz = nz;
            p.pz = nz >> 12;
            p.height = under;
        } else {
            p.vz = 0;
        }
    }

    /// Move the gate along
    fn update_gate(&mut self, elapsed: i32) {
        let (driving_up, car_in_way) = self.cars_at_gate();
        if driving_up && self.gate == Gate::Closed {
            self.gate = Gate::Opening;
            self.gate_time = 0;
        }
        match self.gate {
            Gate::Opening => {
                self.gate_time += elapsed;
                if self.gate_time >= GATE_MOVE {
                    self.gate = Gate::Open;
                    self.gate_time = 0;
                }
            }
            Gate::Open => {
                self.gate_time += elapsed;
                // Never shut it on a player: wait until the doorway is clear
                let m = &self.map;
                let in_way = self.players.iter().any(|p| {
                    p.is_playing()
                        && p.px > m.gate_x0 - 80
                        && p.px < m.gate_x1 + 80
                        && p.pz > m.gate_z0 - 80
                        && p.pz < m.gate_z1 + 80
                });
                if self.gate_time >= RATE * GATE_WAIT && !in_way && !car_in_way {
                    self.gate = Gate::Closing;
                    self.gate_time = 0;
                }
            }
            Gate::Closing => {
                self.gate_time += elapsed;
                if self.gate_time >= GATE_MOVE {
                    self.gate = Gate::Closed;
                }
            }
            Gate::Closed => {}
        }

        // Ease in and out: t * t * (3 - 2t), with 4096 as 1.0
        let t = self.gate_time.min(GATE_MOVE) * 4096 / GATE_MOVE;
        let eased = (((t * t) >> 12) * (3 * 4096 - 2 * t)) >> 12;
        let eased = match self.gate {
            Gate::Closed => 0,
            Gate::Open => 4096,
            Gate::Closing => 4096 - eased,
            Gate::Opening => eased,
        };
        self.gate_slide = (self.map.gate_slide * eased) >> 12;
    }

    /// Find how the floor lies around a player's feet
    fn feel_slope(&mut self, index: usize) {
        let p = &self.players[index];
        // (the dead lie on more of it)
        let reach = if p.hearts <= 0 { 250 } else { 36 };
        let (c, s) = (icos(p.yaw), isin(p.yaw));
        let flying = p.noclip || p.fall_speed != 0 || p.jump.is_some_and(|j| j.stage == JumpStage::Air);
        let here = self.surface(p.px, p.pz, p.height);
        let wanted = [(reach, 0), (-reach, 0), (0, reach), (0, -reach)].map(|(x, z)| {
            let (wx, wz) = (p.px + ((c * x + s * z) >> 12), p.pz + ((c * z - s * x) >> 12));
            let floor = self.floor_from(wx, wz, p.height);
            if flying || floor == BLOCKED {
                return 0;
            }
            // not for stairs and ledges
            let rise = self.surface(wx, wz, floor) - here;
            if rise.abs() > reach * 11 / 10 {
                0
            } else {
                rise * 256 / reach
            }
        });
        let slope = &mut self.players[index].slope;
        for (now, wanted) in slope.iter_mut().zip(wanted) {
            *now += (wanted - *now) / 2;
        }
    }

    fn pose_player(&mut self, index: usize) {
        self.feel_slope(index);
        let entry = self.entry_place(index);
        let p = &self.players[index];
        let riding = entry.is_none() && self.car_of(p).is_some_and(|car| car.handling().two_wheels);
        let bike = self.car_of(p).filter(|_| riding);
        let turn = |angle: f32| (angle * 4096.0 / std::f32::consts::TAU) as i32;
        let grips = bike.map_or([[0; 3]; 2], |car| car.grips(index));
        let sway = bike.map_or(0, |car| turn(car.lean()));
        let death = (p.hearts <= 0).then(|| (p.dead_time, p.fall_dir));
        let jump = p.jump.filter(|_| p.hearts > 0).map(|j| (j.leap, j.progress(p.fall_speed)));
        let mut posed = pose::pose(
            &self.data,
            &PoseInput {
                model: p.model,
                shirt: p.shirt,
                // (they walk up to the door)
                frame: entry.map_or(p.frame, |e| if e.walking { 1 + self.round_ticks(index) } else { 0 }),
                sprint: p.sprint,
                legs: if entry.is_some() || riding { 0 } else { p.legs },
                sit: entry.map(|e| e.sit).or(riding.then_some(256)),
                riding,
                grips,
                sway,
                down: p.down.filter(|d| d.dive.is_none()).map(|d| d.lying()),
                dive: p.down.and_then(|d| d.diving(p.yaw)),
                anim: p.anim,
                jump,
                equipped: p.equipped && entry.is_none() && !riding,
                weapon: p.weapon,
                cock: if p.reload >= ARM_DOWN { p.reload - ARM_DOWN } else { p.cock },
                aim: p.aim,
                pitch: p.pitch,
                fire_time: p.fire_time,
                death,
            },
        );
        if entry.is_none() && !riding {
            let flat = match p.down {
                Some(d) if d.stage == DownStage::Thrown => Some(d.time),
                Some(d) if d.stage == DownStage::Lying => Some(60),
                Some(d) => Some(54 - d.time),
                None => death.map(|d| d.0),
            };
            posed.stand_on(p.slope, flat);
        }
        if p.ease > 0 {
            posed.ease_from(&self.poses[index]);
            self.players[index].ease -= 1;
        }
        self.poses[index] = posed;
    }

    /// A frame of walking that goes with getting into a car
    fn round_ticks(&self, index: usize) -> i32 {
        self.players[index].entry.map_or(0, |e| e.time / 3 % (NUM_FRAMES - 1))
    }

    pub fn reset_world(&mut self) {
        self.gate = Gate::Closed;
        self.gate_slide = 0;
        self.gate_time = 0;
        self.cars.clear();
        self.blasts.clear();
        self.tracers.clear();
        self.rockets.clear();
        self.drops.clear();
        self.viruses.clear();
        self.nukes.clear();
        let pc = &self.data.pc;
        self.desks.clear();
        if self.place == 0 {
            self.desks.push(Desk { at: pc.table, turn: pc.turn, own: false });
        }
        self.enemies.clear();
        self.reset_story();
        self.fences = vec![Fence::default(); self.map.fences.len()];
    }

    /// Advance by one tick. "held" are the buttons down on each controller.
    /// Those who have none there hold nothing
    pub fn tick<const N: usize>(&mut self, buttons: [u32; N]) {
        let mut held = [0; PLAYERS];
        held[..N].copy_from_slice(&buttons);
        [held[0], held[1]] = self.pause([held[0], held[1]]);
        if self.is_frozen() {
            self.sounds.clear();
            self.turned = Default::default();
            self.previous = held;
        } else {
            self.simulate(held);
        }
    }

    /// The same, without the menu over the world
    pub fn simulate(&mut self, held: [u32; PLAYERS]) {
        let dt = DT;
        self.sounds.clear();
        for i in 0..PLAYERS {
            self.players[i].held = held[i];
            self.players[i].hit = held[i] & !self.previous[i];
            self.previous[i] = held[i];

            // Some buttons do other things in the world than in menus
            let world = self.state == State::Play && !self.players[i].inventory && !self.players[i].choosing;
            let mut hit = self.players[i].hit;
            if world {
                if hit & CROSS != 0 {
                    hit |= JUMP; // (unless there is something else for it to do)
                }
            } else {
                hit = Self::in_menus(hit);
            }
            if hit & FIRE != 0 {
                hit |= CROSS;
            }
            self.players[i].hit = hit;
        }
        self.advance(dt);
        self.turned = Default::default();
    }

    fn advance(&mut self, dt: i32) {
        if self.state == State::Play {
            self.take_votes();
            self.tick_play(dt);
            self.update_vote(dt);
        } else {
            self.use_menu(self.players[0].hit, dt);
        }
    }

    /// What is marked for everybody: the PC that was there from the start
    pub fn markers(&self) -> impl Iterator<Item = Vec3> + '_ {
        self.desks.first().filter(|desk| !desk.own).map(|desk| desk.at).into_iter()
    }

    /// Which player somebody is
    pub fn number_of(&self, p: &Player) -> usize {
        self.players.iter().position(|other| std::ptr::eq(other, p)).unwrap_or(0)
    }

    /// The menu on the screen: over the world there can be one too
    pub fn shown(&self) -> State {
        self.over.unwrap_or(self.state)
    }

    /// Whether the world stands still behind a menu. With others it cannot
    pub fn is_frozen(&self) -> bool {
        self.over.is_some() && self.online.is_none()
    }

    /// Go to a menu, with one of its items chosen
    pub fn go(&mut self, to: State, item: usize) {
        if self.state == State::Play {
            self.over = Some(to);
        } else {
            self.state = to;
        }
        self.menu_item = item;
    }

    /// The menus over the world, for those at this computer: opens them, uses them, and
    /// gives the buttons that are left for the world. Only the first of the two has that of
    /// the pause
    pub fn pause(&mut self, held: [u32; 2]) -> [u32; 2] {
        let hit: [u32; 2] = std::array::from_fn(|i| held[i] & !self.menu_held[i]);
        self.menu_held = held;
        (0..2).for_each(|i| self.blocked[i] &= held[i]);
        if self.state == State::Play {
            let open = self.over.is_some();
            let taken = self.use_spawn_menus(held, hit);
            if open {
                self.use_menu(Self::in_menus(hit[0]), DT);
            }
            for view in 0..2 {
                let me = self.viewer(view);
                let p = &self.players[me];
                if !p.is_playing() || p.using || taken[view] || open && view == 0 {
                    continue;
                }
                // (Select is noclip instead for those who may use it, and votes)
                let noclip = self.may_cheat(me, me) || self.may_vote(me);
                let names = if noclip { LEGEND } else { LEGEND | SELECT };
                self.legend ^= hit[view] & names != 0;
                if view == 0 && hit[0] & (BACK | START) != 0 && !p.inventory {
                    self.go(State::Paused, 0);
                }
            }
            // (also what has just closed them)
            for view in 0..2 {
                if taken[view] || view == 0 && (open || self.over.is_some()) {
                    self.blocked[view] = held[view];
                }
            }
        }
        std::array::from_fn(|i| held[i] & !self.blocked[i])
    }

    /// What buttons do in menus
    pub fn in_menus(hit: u32) -> u32 {
        let swap = |hit: u32, from: u32, to: u32| if hit & from != 0 { hit & !from | to } else { hit };
        swap(swap(swap(hit, JUMP, CROSS), BACK, CIRCLE), FIRE, CROSS)
    }

    /// Up and down in a menu, as far as its first and last items
    fn choose(&mut self, hit: u32, count: usize) {
        if hit & UP != 0 {
            self.menu_item = self.menu_item.saturating_sub(1);
        }
        if hit & DOWN != 0 {
            self.menu_item = (self.menu_item + 1).min(count - 1);
        }
    }

    /// The character chosen in the menu, at once if they are in the world. (Somebody
    /// at another computer tells the host: see net.rs)
    fn dress(&mut self) {
        if self.state == State::Play && !self.is_guest() {
            self.change(0, self.skin);
        }
    }

    /// Ask for a nickname, and then go on with "then", or back to the options
    fn ask_name(&mut self, then: Option<Request>) {
        self.name_box = Line::new(&self.name);
        self.then = then;
        self.go(State::Name, 0);
    }

    /// What has been typed is the nickname from now on
    pub fn take_name(&mut self) {
        self.name = clean_name(&self.name_box.text);
        if self.name.is_empty() {
            self.name = "Player".into();
        }
        // (somebody at another computer tells the host: see net.rs)
        if self.state == State::Play && !self.is_guest() {
            self.players[0].name = self.name.clone();
        }
        match self.then.take() {
            Some(Request::Host) => self.host(),
            Some(_) => {
                self.state = State::Join;
                self.connect();
            }
            None => self.go(State::Options, 3),
        }
    }

    /// Leave it as it was
    pub fn leave_name(&mut self) {
        match self.then.take() {
            Some(Request::Host) => self.go(State::Multiplayer, 1),
            Some(_) => self.state = State::Join,
            None => self.go(State::Options, 3),
        }
    }

    /// Join the server whose address has been typed. The first time one needs a name
    pub fn connect(&mut self) {
        if self.name.is_empty() {
            self.ask_name(Some(Request::Join));
        } else {
            self.request = Some(Request::Join);
        }
    }

    fn use_menu(&mut self, hit: u32, dt: i32) {
        let over = self.state == State::Play;
        // where the menus that are in both of them go back to
        let home = |item: usize| if over { (State::Paused, item - 1) } else { (State::Menu, item) };
        let press = hit & (CROSS | START) != 0;
        let back = hit & CIRCLE != 0;
        let step = (hit & RIGHT != 0) as i32 - (hit & LEFT != 0) as i32;
        let turn = |now: usize, of: usize| (now as i32 + step).rem_euclid(of as i32) as usize;
        match self.shown() {
            State::Play => {}
            State::Menu => {
                self.choose(hit, 6);
                if press {
                    match self.menu_item {
                        0 => self.begin(),
                        1 => self.go(State::Multiplayer, 0),
                        2 => self.go(State::Options, 0),
                        3 => self.go(State::Skin, 0),
                        5 => self.closing = true,
                        _ => {
                            // (the first line is there at once)
                            self.credits = 90.0;
                            self.go(State::Credits, 0);
                        }
                    }
                }
            }
            State::Paused => {
                self.choose(hit, 4);
                if back || hit & START != 0 {
                    self.over = None;
                } else if press {
                    match self.menu_item {
                        0 => self.over = None,
                        1 => self.go(State::Options, 0),
                        2 => self.go(State::Skin, 0),
                        _ => self.quit(),
                    }
                }
            }
            State::Multiplayer => {
                self.choose(hit, 2);
                if back {
                    self.go(State::Menu, 1);
                    self.notice.clear();
                } else if press {
                    self.notice.clear();
                    if self.menu_item == 0 {
                        self.state = State::Join;
                    } else if self.name.is_empty() {
                        self.ask_name(Some(Request::Host));
                    } else {
                        self.host();
                    }
                }
            }
            // (the keyboard types the address: see console.rs)
            State::Join => {
                if back {
                    self.go(State::Multiplayer, 0);
                    self.notice.clear();
                } else if press {
                    self.connect();
                }
            }
            State::Name => {
                if back {
                    self.leave_name();
                } else if press {
                    self.take_name();
                }
            }
            State::Waiting => {
                if hit & (CIRCLE | START) != 0 {
                    self.request = Some(Request::Leave);
                }
            }
            State::Skin => {
                let (model, shirt) = self.skin;
                if self.menu_item == 0 {
                    self.skin = (turn(model, self.data.models.len()), shirt);
                } else {
                    self.skin = (model, turn(shirt, self.data.wardrobe.shirts() + 1));
                }
                if self.skin != (model, shirt) {
                    self.dress();
                }
                self.spin = (self.spin + 24 * dt / 2) & 4095;
                self.choose(hit, 2);
                // (it is saved as it is chosen)
                if hit & CROSS != 0 && self.menu_item == 0 {
                    self.menu_item = 1;
                } else if press || back {
                    let (to, item) = home(3);
                    self.go(to, item);
                }
            }
            State::Options => {
                self.choose(hit, 5);
                match self.menu_item {
                    0 => self.color = turn(self.color, 3),
                    1 if step != 0 => {
                        self.volume = (self.volume as i32 + step).clamp(0, 10) as usize;
                        self.sample = true;
                    }
                    2 if press || step > 0 => return self.go(State::Crosshair, 0),
                    3 if press || step > 0 => return self.ask_name(None),
                    4 if press || step > 0 => return self.go(State::Controls, 0),
                    _ => {}
                }
                if back {
                    let (to, item) = home(2);
                    self.go(to, item);
                }
            }
            State::Controls => {
                if self.binding.is_some() {
                    // (main.rs waits for the key)
                    if back {
                        self.binding = None;
                    }
                    return;
                }
                self.choose(hit, controls::COUNT + 1);
                self.slot = (self.slot as i32 + step).clamp(0, controls::SLOTS as i32 - 1) as usize;
                if back {
                    self.go(State::Options, 4);
                } else if press && self.menu_item == controls::COUNT {
                    self.controls = controls::Controls::default();
                } else if press {
                    self.binding = Some((self.menu_item, self.slot));
                }
            }
            State::Crosshair => {
                self.choose(hit, Crosshair::ROWS.len());
                self.crosshair.change(self.menu_item, step);
                if press && self.menu_item == Crosshair::ROWS.len() - 1 {
                    self.crosshair = Crosshair::default();
                }
                if back {
                    self.go(State::Options, 2);
                }
            }
            State::Credits => {
                // By themselves, and faster or back with the buttons
                let held = self.players[0].held;
                let speed = match (held & UP != 0, held & DOWN != 0) {
                    (true, false) => -CREDITS_FAST,
                    (false, true) => CREDITS_FAST,
                    _ => CREDITS_SPEED,
                };
                self.scroll_credits(speed * dt as f32 / 60.0);
                if back {
                    self.go(State::Menu, 4);
                }
            }
        }
    }

    /// Move the credits up by so many pixels. After the last line they start again
    pub fn scroll_credits(&mut self, by: f32) {
        self.credits = (self.credits + by).max(0.0);
        if self.credits >= CREDITS_WAY as f32 {
            self.credits = 0.0;
        }
    }

    /// From the world to the main menu
    fn quit(&mut self) {
        self.over = None;
        self.menu_item = 0;
        if self.is_guest() {
            self.request = Some(Request::Quit);
        } else {
            self.state = State::Menu;
            self.part_all();
        }
    }

    /// The second player at a computer joins, chooses who to be, or leaves
    fn come_or_go(&mut self, index: usize, dt: i32) {
        if !self.players[index - 1].active {
            return;
        }
        if self.players[index].hit & START != 0 {
            if self.players[index].active {
                self.part(index);
            } else {
                self.join(index);
            }
            self.players[index].hit = 0;
        }
        let (models, shirts) = (self.data.models.len(), self.data.wardrobe.shirts() + 1);
        let p = &mut self.players[index];
        if !p.active || !p.choosing {
            return;
        }
        let (choice, of) = if p.dressing { (&mut p.shirt, shirts) } else { (&mut p.model, models) };
        if p.hit & LEFT != 0 {
            *choice = (*choice + of - 1) % of;
        }
        if p.hit & RIGHT != 0 {
            *choice = (*choice + 1) % of;
        }
        p.spin = (p.spin + 24 * dt) & 4095;
        if p.hit & CROSS != 0 && !p.dressing {
            p.dressing = true;
        } else if p.hit & CIRCLE != 0 {
            p.dressing = false;
        } else if p.hit & CROSS != 0 {
            p.choosing = false;
            (p.hit, p.held) = (0, 0);
            self.spawn(index);
            self.start_intro(index);
        }
    }

    fn tick_play(&mut self, dt: i32) {
        // Whoever sits at the PC does nothing else, until they leave or are made to
        for i in 0..PLAYERS {
            let p = &mut self.players[i];
            if p.using {
                let stays = p.is_playing() && p.hearts > 0 && p.down.is_none();
                p.using = stays && p.hit & (BACK | START) == 0;
                (p.hit, p.held) = (0, 0);
                self.turned[i] = [0; 2];
            }
            if p.intro > 0 {
                p.intro = (p.intro - dt).max(0);
                (p.hit, p.held) = (0, 0);
                self.turned[i] = [0; 2];
            }
            p.zoom = (p.zoom + if p.using { dt } else { -dt }).clamp(0, ZOOM);
        }

        // Start on the second controller of a computer joins, and leaves again
        for i in [1, GUEST + 1] {
            self.come_or_go(i, dt);
        }

        self.update_story(dt);

        // Once the title has gone, whoever died starts again, and the world goes on
        for i in 0..PLAYERS {
            let p = &mut self.players[i];
            if p.is_playing() && p.hearts <= 0 {
                p.dead_time += dt;
                if p.dead_time >= TITLE_END {
                    let show = p.show_info;
                    self.spawn(i);
                    self.players[i].show_info = show;
                }
            }
        }

        // Select is "noclip" on a gamepad and V on the keyboard, for those who may use it
        for i in 0..PLAYERS {
            let p = &self.players[i];
            if p.is_playing() && p.hit & (SELECT | NOCLIP) != 0 && self.may_cheat(i, i) {
                let p = &mut self.players[i];
                p.hit &= !(SELECT | NOCLIP);
                let on = !p.noclip;
                if p.hearts > 0 && !p.inventory {
                    self.set_noclip(i, on);
                }
            }
        }

        // In and out of cars
        for i in 0..PLAYERS {
            let p = &self.players[i];
            if p.is_playing()
                && p.hearts > 0
                && p.down.is_none()
                && !p.inventory
                && p.hit & (DOOR | TRIANGLE) != 0
                && self.at_car(p)
            {
                self.players[i].hit &= !(DOOR | TRIANGLE);
                self.use_car(i);
            }
        }

        // Alone, the world is paused while the inventory is open
        if !self.is_alone() || !self.players[0].inventory {
            for i in 0..PLAYERS {
                if self.players[i].is_playing() {
                    self.update_player(i, dt);
                }
            }
            self.update_gate(dt);
            self.update_cars();
            self.update_enemies(dt);
            self.update_monsters(dt);
        } else {
            self.update_player(0, dt);
        }

        for i in 0..PLAYERS {
            if self.players[i].is_playing() {
                self.pose_player(i);
            }
        }
    }
}

/// Take a camera that is "away" behind what it looks at and "up" over it further
/// round it, by "off" upwards: how far behind and over it is then, no lower than
/// "lowest" under it and not much higher than "highest", and the tilt of its view,
/// which was down by "up" over "reach"
fn swing_up(away: i32, up: i32, reach: i32, off: i32, lowest: i32, highest: i32) -> ((i32, i32), (i32, i32)) {
    let (c, s) = (icos(off), isin(off));
    let turn = |x: i32, y: i32| ((x * c + y * s) >> 12, (y * c - x * s) >> 12);
    let (mut back, mut rise) = turn(away, up);
    let highest = highest.max(up);
    if rise < -lowest {
        (back, rise) = (back * lowest / -rise, -lowest);
    } else if rise > highest {
        (back, rise) = (back * highest / rise, highest);
    }
    let length = isqrt(up * up + reach * reach);
    let (x, y) = turn(reach, up);
    ((back.max(20), rise), (x * 4096 / length, y * 4096 / length))
}

/// Where the barrel's flame is: ten triangles around the muzzle, in the
/// owner's own space. "turn" spins the star.
pub fn flash_shape(data: &GameData, pose: &Pose, turn: i32) -> Vec<[V3; 3]> {
    let (c, s) = (icos(pose.pitch), isin(pose.pitch));
    // Corners around the muzzle: sideways, up (negative) and forwards
    // (negative). The first four are the white hot middle.
    let mut shape: Vec<[V3; 3]> = vec![
        [[0, 0, 0], [0, -8, -8], [0, 0, -44]],
        [[0, 0, 0], [0, 8, -8], [0, 0, -44]],
        [[0, 0, 0], [-8, 0, -8], [0, 0, -44]],
        [[0, 0, 0], [8, 0, -8], [0, 0, -44]],
    ];
    // and a star facing along the barrel, which is what you see from behind
    for i in 0..6 {
        let angle = turn + i * 683;
        let reach = if i & 1 == 1 { 14 } else { 24 };
        shape.push([
            [0, 0, -2],
            [(icos(angle - 400) * 5) >> 12, (isin(angle - 400) * 5) >> 12, -3],
            [(icos(angle) * reach) >> 12, (isin(angle) * reach) >> 12, -5],
        ]);
    }

    let gun = data.weapon(pose.weapon);
    let muzzle_y = gun.muzzle_y >> 2;
    let muzzle_z = (gun.muzzle_z >> 2) - 2;
    for corner in shape.iter_mut().flatten() {
        let (py, pz) = (corner[1] + muzzle_y, corner[2] + muzzle_z);
        *corner = [
            corner[0] + pose.hand[0],
            pose.hand[1] + ((py * c - pz * s) >> 12),
            pose.hand[2] + ((py * s + pz * c) >> 12),
        ];
    }
    shape
}

#[cfg(test)]
impl Game {
    pub fn heard(&self, sound: Sound) -> bool {
        self.sounds.iter().any(|s| s.0 == sound)
    }

    /// What is wrong with a state that is refused
    pub fn nonsense(&self) -> String {
        let p = self.players.iter().find(|p| !p.makes_sense(5, 12));
        let gate = (self.gate as i32, self.gate_time, self.gate_slide);
        let p = p.map(|p| {
            format!(
                "{:?}",
                [
                    [p.px, p.pz, p.fx >> 12, p.fz >> 12, p.py, p.height, p.frame, p.anim],
                    [p.cock, p.aim, p.fire_time, p.look, p.ease, p.safe_time, p.hearts, p.fall_dir],
                    [p.cam_x, p.cam_y, p.cam_z, p.cam_h, p.cam_dist, p.cam_level, p.fall_speed, p.swing],
                    [p.yaw, p.spin, p.cam_yaw, p.cam_goal, p.view, p.tilt_c, p.tilt_s, p.safe.2],
                ]
            )
        });
        format!("player {p:?} jump gate {gate:?} cars {}", self.cars.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game() -> Game {
        Game::new(GameData::shared())
    }

    fn press(g: &mut Game, pad: usize, buttons: u32) {
        let mut held = [0; 2];
        held[pad] = buttons;
        g.tick(held);
        g.tick([0; 2]);
    }

    fn hold(g: &mut Game, ticks: i32, held: [u32; 2]) {
        for _ in 0..ticks {
            g.tick(held);
        }
    }

    fn playing() -> Game {
        let mut g = game();
        press(&mut g, 0, CROSS);
        g
    }

    /// In front of the PC, looking at it
    fn at_the_pc() -> Game {
        let mut g = playing();
        g.players[0].move_to(10538, 1079, g.players[0].height);
        g.players[0].face(1024);
        hold(&mut g, 2, [0, 0]);
        g
    }

    #[test]
    fn sits_down_at_the_pc_and_gets_up() {
        for (button, leave) in [(USE, BACK), (CROSS, START)] {
            let mut g = at_the_pc();
            assert!(g.desk_at(&g.players[0]).is_some());
            press(&mut g, 0, button);
            assert!(g.players[0].using && g.players[0].jump.is_none());
            let at = (g.players[0].px, g.players[0].pz, g.players[0].cam_yaw);
            g.turned[0] = [300, 0];
            hold(&mut g, 30, [UP | CROSS, 0]);
            let p = &g.players[0];
            assert!(p.zoom == ZOOM && (p.px, p.pz, p.cam_yaw) == at);
            // and the menu stays closed
            hold(&mut g, 3, [leave, 0]);
            assert!(!g.players[0].using && g.over.is_none());
            hold(&mut g, 30, [0, 0]);
            assert!(g.players[0].zoom == 0 && g.desk_at(&g.players[0]).is_some());
            press(&mut g, 0, leave);
            assert!(g.over.is_some());
        }
        // not with one's back to it, from behind the wall, or from far away
        let mut g = at_the_pc();
        g.players[0].face(3072);
        assert!(g.desk_at(&g.players[0]).is_none());
        g.players[0].face(1024);
        g.players[0].px += 400;
        assert!(g.desk_at(&g.players[0]).is_none());
        g.players[0].px = 10100;
        g.players[0].face(3072);
        assert!(g.desk_at(&g.players[0]).is_none());
    }

    #[test]
    fn a_new_game_starts_on_ones_feet() {
        let mut g = at_the_pc();
        press(&mut g, 0, USE);
        hold(&mut g, 30, [0, 0]);
        assert!(g.players[0].using);
        g.leave_online(State::Menu);
        press(&mut g, 0, CROSS);
        let p = &g.players[0];
        assert!(g.state == State::Play && !p.using && p.zoom == 0);
    }

    #[test]
    fn nicknames_have_letters_numbers_and_lines() {
        assert_eq!(clean_name("  xX =Zo_sia-9= Ü!\n"), "xXZo_sia-9");
        assert_eq!(clean_name("a".repeat(40).as_str()).len(), MAX_NAME);
        assert_eq!(clean_name(" {}"), "");
    }

    #[test]
    fn one_at_a_time_and_only_while_alive() {
        let mut g = at_the_pc();
        press(&mut g, 1, START);
        press(&mut g, 1, CROSS);
        press(&mut g, 1, CROSS);
        let height = g.players[0].height;
        g.players[1].move_to(10538, 1150, height);
        g.players[1].face(1024);
        hold(&mut g, 2, [0, 0]);
        press(&mut g, 0, USE);
        assert!(g.players[0].using && g.desk_at(&g.players[1]).is_none());
        g.hurt(0, MAX_HEARTS, (0, 0));
        hold(&mut g, 1, [0, 0]);
        assert!(!g.players[0].using);
        press(&mut g, 1, CROSS);
        assert!(g.players[1].using);
        // Start gets player 2 up, and does not take them out of the game
        hold(&mut g, 3, [0, START]);
        assert!(!g.players[1].using && g.players[1].active);
    }

    #[test]
    fn walks_and_stops_at_the_closed_gate() {
        let mut g = playing();
        let start = g.players[0].px;
        hold(&mut g, 10, [UP, 0]);
        let first = start - g.players[0].px;
        hold(&mut g, 10, [UP, 0]);
        // (it takes a moment to get going)
        let second = start - first - g.players[0].px;
        assert!(first > 100 && first < second && (195..=200).contains(&second), "{first} {second}");
        hold(&mut g, 300, [UP, 0]);
        assert!(g.players[0].px > g.map.gate_x1, "walked through the gate");
    }

    #[test]
    fn gate_opens_and_shuts_again() {
        let mut g = playing();
        hold(&mut g, 300, [UP, 0]);
        press(&mut g, 0, CROSS);
        hold(&mut g, 60, [0, 0]);
        assert!(g.gate == Gate::Open);
        // it waits while someone stands in the doorway, then shuts
        hold(&mut g, 200, [0, 0]);
        assert!(g.gate == Gate::Open);
        hold(&mut g, 20, [DOWN, 0]);
        hold(&mut g, 100, [0, 0]);
        assert!(g.gate == Gate::Closed);
    }

    #[test]
    fn scenery_goes_on_beyond_the_walkable_map() {
        let g = game();
        let m = &g.map;
        let edge = m.grid_x0 + ((m.grid_w as i64 * m.grid_cell_mm as i64) >> 4) as i32;
        // cutouts, standing up: grass and trees across the road
        let beyond = m.tris.iter().filter(|t| t.flags & 3 == 1 && t.pos.iter().all(|p| p[0] > edge)).count();
        assert!(beyond > 1000, "only {beyond}");
        // which one still cannot walk into
        assert!(!g.can_step(edge + 100, g.players[0].pz, 0));
    }

    #[test]
    fn start_goes_to_the_menu_and_circle_does_not() {
        let mut g = playing();
        press(&mut g, 0, CIRCLE);
        assert!(g.state == State::Play && g.players[0].jump.is_none());
        press(&mut g, 0, TRIANGLE);
        assert!(g.players[0].inventory);
        press(&mut g, 0, START);
        assert!(g.state == State::Play && g.players[0].inventory);
        press(&mut g, 0, CIRCLE);
        assert!(!g.players[0].inventory && g.players[0].jump.is_none());
        press(&mut g, 0, START);
        assert!(g.state == State::Play && g.over == Some(State::Paused));
        quit(&mut g);
        assert!(g.state == State::Menu);
        // on the keyboard: Space selects here, without a jump to start with
        press(&mut g, 0, JUMP);
        assert!(g.state == State::Play && g.players[0].jump.is_none());
        press(&mut g, 0, BACK);
        quit(&mut g);
        assert!(g.state == State::Menu);
    }

    /// From the top of the menu over the world
    fn quit(g: &mut Game) {
        for _ in 0..3 {
            press(g, 0, DOWN);
        }
        // (held for a while, it does not start a game at once)
        hold(g, 5, [CROSS, 0]);
        hold(g, 1, [0, 0]);
    }

    #[test]
    fn the_world_waits_behind_the_menu() {
        let mut g = playing();
        hold(&mut g, 10, [UP, 0]);
        for (open, shut) in [(BACK, BACK), (START, START), (BACK, CIRCLE), (START, CROSS), (BACK, JUMP)] {
            hold(&mut g, 2, [UP | open, 0]);
            let (x, fast) = (g.players[0].px, g.players[0].speed());
            hold(&mut g, 20, [UP, 0]);
            assert!(g.over == Some(State::Paused) && g.players[0].px == x && g.players[0].speed() == fast);
            hold(&mut g, 1, [0, 0]);
            // what closes it does nothing else
            hold(&mut g, 5, [shut, 0]);
            assert!(g.over.is_none() && g.players[0].jump.is_none() && g.state == State::Play);
            hold(&mut g, 2, [0, 0]);
        }
    }

    #[test]
    fn options_and_skin_go_back_to_the_pause() {
        let mut g = playing();
        press(&mut g, 0, START);
        press(&mut g, 0, DOWN);
        press(&mut g, 0, CROSS);
        assert!(g.shown() == State::Options);
        press(&mut g, 0, DOWN);
        press(&mut g, 0, LEFT);
        assert!(g.volume == 9 && g.sample);
        press(&mut g, 0, RIGHT);
        press(&mut g, 0, RIGHT);
        assert_eq!(g.volume, 10);
        press(&mut g, 0, DOWN);
        press(&mut g, 0, CROSS);
        assert!(g.shown() == State::Crosshair);
        let before = g.crosshair;
        press(&mut g, 0, RIGHT);
        assert!(g.crosshair != before);
        for _ in 0..20 {
            press(&mut g, 0, DOWN);
        }
        press(&mut g, 0, CROSS);
        assert!(g.crosshair == before);
        press(&mut g, 0, BACK);
        press(&mut g, 0, BACK);
        assert!(g.over == Some(State::Paused) && g.menu_item == 1);
        press(&mut g, 0, DOWN);
        press(&mut g, 0, CROSS);
        press(&mut g, 0, RIGHT);
        press(&mut g, 0, DOWN);
        press(&mut g, 0, RIGHT);
        assert!((g.players[0].model, g.players[0].shirt) == (1, 1));
        press(&mut g, 0, CROSS);
        assert!(g.over == Some(State::Paused) && g.menu_item == 2 && g.state == State::Play);
    }

    #[test]
    fn menus_stop_at_their_ends() {
        let mut g = game();
        press(&mut g, 0, UP);
        assert_eq!(g.menu_item, 0);
        for _ in 0..9 {
            press(&mut g, 0, DOWN);
        }
        assert_eq!(g.menu_item, 5);
    }

    /// Jump with "held" down: how high and how far it goes
    fn jump(g: &mut Game, held: u32) -> (i32, i32) {
        let (x, z) = (g.players[0].px, g.players[0].pz);
        g.tick([held | CROSS, 0]);
        let mut top = 0;
        for _ in 0..100 {
            if g.players[0].jump.is_none() {
                break;
            }
            top = top.max(-g.players[0].py);
            g.tick([held, 0]);
        }
        let p = &g.players[0];
        assert!(p.jump.is_none() && p.py == 0 && p.fall_speed == 0, "never landed");
        (top, isqrt((p.px - x).pow(2) + (p.pz - z).pow(2)))
    }

    #[test]
    fn jumps_and_leaps() {
        // turned round, along the road, with room ahead
        let mut g = playing();
        g.players[0].face(2048);
        let (up, along) = jump(&mut g, 0);
        assert!((180..230).contains(&up) && along == 0, "on the spot: {up} {along}");
        hold(&mut g, 10, [UP, 0]);
        let (up, walked) = jump(&mut g, UP);
        assert!((180..230).contains(&up) && walked > 400, "walking: {up} {walked}");
        hold(&mut g, 15, [UP | SQUARE, 0]);
        let (up, ran) = jump(&mut g, UP | SQUARE);
        assert!((180..230).contains(&up) && ran > walked + 200, "running: {up} {ran}");
    }

    #[test]
    fn walks_sideways_without_turning() {
        let mut g = playing();
        g.players[0].face(2048);
        let at = |g: &Game| (g.players[0].px, g.players[0].pz);
        // facing +z, right is +x
        for (held, way) in [(RIGHT, (1, 0)), (LEFT, (-1, 0)), (UP | RIGHT, (1, 1)), (DOWN, (0, -1))] {
            hold(&mut g, 30, [0, 0]);
            let (x, z) = at(&g);
            hold(&mut g, 20, [held, 0]);
            let (dx, dz) = (at(&g).0 - x, at(&g).1 - z);
            assert!(g.players[0].yaw == 2048 && g.players[0].cam_yaw == 2048);
            assert!((dx.signum() * (dx.abs() > 9) as i32, dz.signum() * (dz.abs() > 9) as i32) == way);
            // and no faster across
            let far = isqrt(dx * dx + dz * dz);
            assert!((270..=330).contains(&far), "{far}");
            assert_eq!(g.players[0].legs.abs() > 300, held != DOWN);
        }
    }

    #[test]
    fn stops_by_friction_and_turns_in_the_air() {
        let mut g = playing();
        g.players[0].face(2048);
        hold(&mut g, 30, [UP | RUN, 0]);
        let z = g.players[0].pz;
        hold(&mut g, 30, [0, 0]);
        let slid = g.players[0].pz - z;
        assert!((100..350).contains(&slid) && g.players[0].speed() == 0, "{slid}");
        // nothing stops one in the air, and turning with A or D down bends the way
        hold(&mut g, 20, [UP | RUN, 0]);
        g.tick([UP | RUN | JUMP, 0]);
        hold(&mut g, 4, [0, 0]);
        let fast = g.players[0].speed();
        for _ in 0..12 {
            g.turned[0] = [60, 0];
            g.tick([RIGHT, 0]);
        }
        let p = &g.players[0];
        assert!(p.py < 0 && p.speed() >= fast && p.vx > 4096 * 5, "{} {} {}", p.speed(), fast, p.vx);
    }

    #[test]
    fn looks_around_while_standing() {
        let mut g = playing();
        let (yaw, height) = (g.players[0].yaw, g.players[0].cam_y);
        g.turned[0] = [700, 0];
        hold(&mut g, 2, [0, 0]);
        // the camera goes round them, and up and down
        assert!(g.players[0].yaw == yaw && g.players[0].cam_yaw == yaw + 700);
        g.turned[0] = [0, -400];
        hold(&mut g, 2, [0, 0]);
        let p = &g.players[0];
        assert!(p.cam_y < height - 150 && p.tilt_s > 3000, "{} {}", p.cam_y, p.tilt_s);
        g.turned[0] = [0, 1000];
        hold(&mut g, 2, [0, 0]);
        let p = &g.players[0];
        assert!(p.cam_y < p.py - 20 && p.tilt_s < -1000, "{} {}", p.cam_y, p.tilt_s);
        // walking turns them there, and L1 looks straight ahead again
        hold(&mut g, 20, [UP, 0]);
        assert_eq!(g.players[0].yaw, yaw + 700);
        hold(&mut g, 60, [L1, 0]);
        assert_eq!(g.players[0].pitch, REST_PITCH);
    }

    #[test]
    fn first_person_shoots_without_aiming() {
        let mut g = facing();
        hold(&mut g, 30, [0, 0]);
        g.tick([FIRE, 0]);
        assert!(!g.heard(Sound::Shot));
        press(&mut g, 0, VIEW);
        hold(&mut g, 20, [0, 0]);
        let p = &g.players[0];
        assert!(p.in_first() && p.sighting() && (p.cam_x, p.cam_z) == (p.px, p.pz));
        for (button, shoots) in [(FIRE, true), (R1, true), (CROSS, false)] {
            let hearts = g.players[1].hearts;
            g.tick([button, 0]);
            assert_eq!(g.heard(Sound::Shot), shoots);
            assert_eq!(hearts - g.players[1].hearts, shoots as i32);
            hold(&mut g, 40, [0, 0]);
        }
        // almost straight up, and back to a third person's view that cannot
        g.turned[0] = [0, 5000];
        g.tick([0, 0]);
        assert_eq!(g.players[0].pitch, MAX_LOOK);
        press(&mut g, 0, VIEW);
        assert!(!g.players[0].in_first() && g.players[0].pitch == MAX_PITCH);
    }

    #[test]
    fn opens_the_gate_rather_than_jump() {
        for button in [CROSS, JUMP] {
            let mut g = playing();
            assert!(g.players[0].jump.is_none());
            hold(&mut g, 300, [UP, 0]);
            assert!(g.can_open_gate(&g.players[0]));
            press(&mut g, 0, button);
            assert!(g.players[0].jump.is_none());
            // Space does not open it: that is E on the keyboard
            assert!((g.gate == Gate::Opening) == (button == CROSS));
            if button == CROSS {
                // and once it is moving one can jump there
                press(&mut g, 0, CROSS);
                assert!(g.players[0].jump.is_some());
            }
        }
    }

    #[test]
    fn firing_does_not_jump() {
        let mut g = playing();
        press(&mut g, 0, FIRE);
        assert!(g.players[0].jump.is_none());
        press(&mut g, 0, TRIANGLE);
        press(&mut g, 0, CROSS);
        assert!(g.players[0].equipped && g.players[0].jump.is_none());
        hold(&mut g, 60, [R2, 0]);
        for button in [R1, FIRE] {
            g.tick([R2 | button, 0]);
            assert!(g.heard(Sound::Shot) && g.players[0].jump.is_none() && g.players[0].down.is_none());
            hold(&mut g, 30, [R2, 0]);
        }
        // while Cross, which jumps, is a dive then
        g.tick([R2 | CROSS, 0]);
        assert!(!g.heard(Sound::Shot) && g.players[0].down.is_some_and(|d| d.dive.is_some()));
    }

    #[test]
    fn cannot_leap_through_the_closed_gate() {
        let mut g = playing();
        for _ in 0..12 {
            g.tick([UP | SQUARE, 0]);
            g.tick([UP | SQUARE | JUMP, 0]);
            hold(&mut g, 45, [UP | SQUARE, 0]);
        }
        assert!(g.players[0].px > g.map.gate_x1, "jumped through the gate");
    }

    #[test]
    fn second_gate_is_there_and_solid() {
        let g = game();
        let m = &g.map;
        let z = (m.gate_z0 + m.gate_z1) / 2 + m.gate_slide;
        let in_second = |t: &&crate::data::MapTri| {
            t.pos.iter().all(|p| p[0] >= m.gate_x0 - 2 && p[0] <= m.gate_x1 + 2 && p[2] > m.gate_z1)
        };
        assert_eq!(m.tris.iter().filter(in_second).filter(|t| t.tex == m.gate[0].tex).count(), m.gate.len());
        // walking from the road side into the middle of it
        let mut x = m.gate_x1 + 100;
        let height = g.floor_from(x, z, 0);
        while x > m.gate_x0 - 100 && g.can_step(x, z, height) {
            x -= 10;
        }
        assert!(x > m.gate_x0 - 100, "walked through the second gate");
    }

    #[test]
    fn five_hits_kill_and_only_the_dead_start_again() {
        let mut g = playing();
        // (things that stay as they are)
        g.gate = Gate::Open;
        let data = g.data.clone();
        crate::fence::blow_down(&mut g.fences, &data.map.fences, data.map.fences[3].base, 1.0);
        press(&mut g, 1, START);
        press(&mut g, 1, CROSS);
        press(&mut g, 1, CROSS);
        press(&mut g, 0, TRIANGLE);
        press(&mut g, 0, CROSS);
        hold(&mut g, 60, [0, 0]);
        // turn to face the second player, standing to the side
        g.players[0].face(2048);
        hold(&mut g, 20, [R2, 0]);
        for shot in 1..=5 {
            g.tick([R2 | FIRE, 0]);
            assert!(g.heard(Sound::Shot));
            assert!(g.heard(Sound::Hurt), "shot {shot} missed");
            assert_eq!(g.players[1].hearts, MAX_HEARTS - shot);
            hold(&mut g, 14, [R2, 0]);
        }
        g.players[0].hearts = 2;
        let fell = (g.players[1].px, g.players[1].pz);
        hold(&mut g, 40, [0, 0]);
        assert!(g.players[1].title_alpha() > 0 && g.players[0].title_alpha() == 0);
        g.players[1].move_to(fell.0 + 300, fell.1, g.players[1].height);
        let (x, z) = (g.players[0].px, g.players[0].pz);
        hold(&mut g, 120, [0, 0]);
        let [one, two, ..] = &g.players;
        assert!(two.hearts == MAX_HEARTS && (two.px, two.pz) == fell && two.title_alpha() == 0);
        assert!(one.equipped && one.hearts == 2 && (one.px, one.pz) == (x, z));
        assert!(g.fences[3] != Fence::default());
    }

    #[test]
    fn a_miss_makes_no_cry() {
        let mut g = playing();
        press(&mut g, 1, START);
        press(&mut g, 1, CROSS);
        press(&mut g, 1, CROSS);
        press(&mut g, 0, TRIANGLE);
        press(&mut g, 0, CROSS);
        hold(&mut g, 60, [R2, 0]);
        g.tick([R2 | FIRE, 0]);
        assert!(g.sounds.len() == 1 && g.heard(Sound::Shot));
        assert_eq!(g.players[1].hearts, MAX_HEARTS);
    }

    #[test]
    fn noclip_goes_through_the_gate_and_lands() {
        let mut g = playing();
        g.set_noclip(0, true);
        hold(&mut g, 30, [UP | SQUARE | JUMP, 0]);
        let p = &g.players[0];
        assert!(p.px < g.map.gate_x0 && p.py < -1000 && p.jump.is_none());
        // far outside the map, it cannot drop where it is
        hold(&mut g, 2000, [UP | SQUARE | DUCK, 0]);
        assert!(g.column_at(g.players[0].px, g.players[0].pz).is_none());
        g.set_noclip(0, false);
        hold(&mut g, 100, [0, 0]);
        let p = &g.players[0];
        assert!(g.can_step(p.px, p.pz, p.height));
        assert_eq!(p.py, -g.surface(p.px, p.pz, p.height));
    }

    #[test]
    fn noclip_ends_with_a_fall() {
        let mut g = playing();
        g.set_noclip(0, true);
        hold(&mut g, 10, [JUMP, 0]);
        hold(&mut g, 10, [0, 0]);
        assert_eq!(g.players[0].py, -10 * FLY * DT);
        g.set_noclip(0, false);
        g.tick([0, 0]);
        assert!(g.players[0].py < 0);
        hold(&mut g, 60, [0, 0]);
        assert_eq!(g.players[0].py, 0);
    }

    #[test]
    fn dives_while_aiming() {
        for (way, x, z) in [(UP, 0, -1), (DOWN, 0, 1), (LEFT, 1, 0), (RIGHT, -1, 0), (0, 0, -1)] {
            let mut g = playing();
            g.players[0].equipped = true;
            g.players[0].face(0);
            hold(&mut g, 20, [R2, 0]);
            let (from, yaw) = ((g.players[0].px, g.players[0].pz), g.players[0].yaw);
            press(&mut g, 0, R2 | way | JUMP);
            assert!(g.players[0].jump.is_none() && g.players[0].down.is_some_and(|d| d.dive.is_some()));
            hold(&mut g, 9, [R2, 0]);
            // in the air, still on what they aim at, and can shoot there
            let floor = -g.surface(g.players[0].px, g.players[0].pz, g.players[0].height);
            assert!(g.players[0].py < floor - 60 && g.players[0].yaw == yaw && g.players[0].sighting());
            g.players[0].aim = 256;
            g.tick([R2 | FIRE, 0]);
            assert!(g.heard(Sound::Shot) && g.poses[0].firing);
            assert!(!g.poses[0].gun.is_empty() && g.poses[0].hand[2] < 60, "{:?}", g.poses[0].hand);
            // they stay there for as long as they aim
            hold(&mut g, 120, [R2, 0]);
            let p = &g.players[0];
            let went = (p.px - from.0, p.pz - from.1);
            println!("dived {went:?}");
            assert!(went.0 * x + went.1 * z > 700 && (went.0 * z).abs() + (went.1 * x).abs() < 40);
            assert!(p.down.is_some_and(|d| d.stage == DownStage::Lying));
            let lies = g.poses[0].body.iter().map(|v| -v[1]).max().unwrap();
            assert!(lies < 260, "{lies}");
            g.tick([R2 | FIRE, 0]);
            assert!(g.heard(Sound::Shot));
            // and then get up, with all of their hearts
            hold(&mut g, 50, [0, 0]);
            let p = &g.players[0];
            assert!(p.down.is_none() && p.on_feet() && p.hearts == MAX_HEARTS && p.equipped);
        }
        // without the aim it is a jump, and with nothing in one's hands too
        let mut g = playing();
        press(&mut g, 0, R2 | JUMP);
        assert!(g.players[0].down.is_none() && g.players[0].jump.is_some());
    }

    #[test]
    fn dies_in_the_middle_of_a_dive() {
        let mut g = playing();
        g.players[0].equipped = true;
        hold(&mut g, 20, [R2, 0]);
        press(&mut g, 0, R2 | JUMP);
        g.hurt(0, MAX_HEARTS, (0, 0));
        hold(&mut g, 100, [R2, 0]);
        assert!(g.players[0].down.is_some() && g.players[0].hearts == 0);
        hold(&mut g, 60, [0, 0]);
        assert!(g.players[0].down.is_none() && g.players[0].hearts == MAX_HEARTS);
    }

    #[test]
    fn select_is_noclip_for_player_1_once_allowed() {
        let mut g = playing();
        // before that it is for the buttons' names, as L on the keyboard is
        press(&mut g, 0, SELECT);
        assert!(g.legend && !g.players[0].show_info && !g.players[0].noclip);
        g.set_cheats(false, true);
        press(&mut g, 0, SELECT);
        assert!(g.legend && g.players[0].noclip);
        // and H only shows the numbers
        press(&mut g, 0, INFO);
        assert!(g.players[0].show_info && g.players[0].noclip);
        press(&mut g, 0, LEGEND);
        assert!(!g.legend);
        press(&mut g, 0, SELECT);
        assert!(!g.players[0].noclip);
    }

    #[test]
    fn circle_flies_down() {
        for button in [CIRCLE, DUCK] {
            let mut g = playing();
            g.set_noclip(0, true);
            hold(&mut g, 10, [CROSS, 0]);
            hold(&mut g, 4, [button, 0]);
            assert_eq!(g.players[0].py, -6 * FLY * DT);
        }
    }

    #[test]
    fn player_2_flies_with_select_only_under_sv_cheats() {
        let mut g = playing();
        press(&mut g, 1, START);
        press(&mut g, 1, CROSS);
        press(&mut g, 1, CROSS);
        press(&mut g, 1, SELECT);
        g.set_cheats(false, true);
        press(&mut g, 1, SELECT);
        assert!(!g.players[1].noclip);
        g.set_cheats(true, false);
        press(&mut g, 1, SELECT);
        assert!(g.players[1].noclip && !g.players[0].noclip);
        g.set_cheats(false, false);
        assert!(!g.players[1].noclip);
    }

    /// How far the soles are off the floor: the deepest and the highest
    fn soles(g: &Game) -> (i32, i32) {
        let (p, pose) = (&g.players[0], &g.poses[0]);
        let still = g.data.look(p.model, p.shirt).frame(0);
        let (c, s) = (icos(p.yaw), isin(p.yaw));
        let gaps = pose.body.iter().zip(still).filter(|(_, rest)| rest[1] > -6).map(|(v, _)| {
            let (x, z) = (p.px + ((c * v[0] + s * v[2]) >> 12), p.pz + ((c * v[2] - s * v[0]) >> 12));
            -(p.py + v[1]) - g.surface(x, z, g.floor_from(x, z, p.height))
        });
        gaps.fold((i32::MAX, i32::MIN), |(lo, hi), gap| (lo.min(gap), hi.max(gap)))
    }

    #[test]
    fn feet_stand_on_slopes() {
        let mut g = playing();
        let (mut worst, mut slopes) = ((0, 0), 0);
        // all over the sides of the ditch, facing every way
        for x in (-20000..18000).step_by(1900) {
            for z in (3600..6400).step_by(130) {
                let floor = g.floor_from(x, z, 0);
                let around = [-60, 60].map(|d| g.surface(x, z + d, g.floor_from(x, z + d, floor)));
                let here = g.surface(x, z, floor);
                let bend = (around[0] + around[1] - 2 * here).abs();
                // (on the slope itself, not its edges)
                if floor == BLOCKED || (around[0] - around[1]).abs() < 50 || bend > 3 {
                    continue;
                }
                slopes += 1;
                g.stand(0, (x, z, floor));
                g.players[0].face(x + z * 7);
                hold(&mut g, 12, [0, 0]);
                let (low, high) = soles(&g);
                worst = (worst.0.min(low), worst.1.max(high));
            }
        }
        println!("{slopes} places, soles from {worst:?}");
        // in units: 229 to a metre
        assert!(slopes > 50 && worst.0 > -6 && worst.1 < 14, "{worst:?} in {slopes} places");
    }

    #[test]
    fn walks_and_jumps_smoothly_on_slopes() {
        let mut g = playing();
        let (x, z) = (-9488, 3700);
        g.stand(0, (x, z, g.floor_from(x, z, 0)));
        g.players[0].face(2048); // down it
        let mut last = g.players[0].py;
        let mut steepest = 0;
        for _ in 0..50 {
            g.tick([UP, 0]);
            steepest = steepest.max((g.players[0].py - last).abs());
            last = g.players[0].py;
        }
        assert!(last > 200 && steepest <= 22, "down {last}, {steepest} in one tick");
        // a leap back up gets somewhere
        g.players[0].face(0);
        hold(&mut g, 10, [UP, 0]);
        let before = g.players[0].pz;
        g.tick([UP | JUMP, 0]);
        hold(&mut g, 40, [UP, 0]);
        assert!(before - g.players[0].pz > 350, "stuck from {before} to {}", g.players[0].pz);
    }

    #[test]
    fn v_is_noclip_once_allowed() {
        let mut g = playing();
        press(&mut g, 0, NOCLIP);
        assert!(!g.players[0].noclip);
        g.set_cheats(true, false);
        press(&mut g, 0, NOCLIP);
        assert!(g.players[0].noclip && !g.players[0].show_info);
        press(&mut g, 0, NOCLIP);
        assert!(!g.players[0].noclip);
    }

    #[test]
    fn menus_lead_to_servers() {
        let mut g = game();
        press(&mut g, 0, DOWN);
        press(&mut g, 0, CROSS);
        assert!(g.state == State::Multiplayer && g.menu_item == 0);
        press(&mut g, 0, CROSS);
        assert!(g.state == State::Join);
        press(&mut g, 0, CIRCLE);
        press(&mut g, 0, DOWN);
        press(&mut g, 0, CROSS);
        // the first time one is asked for a nickname, and can think better of it
        assert!(g.state == State::Name && g.request.is_none());
        press(&mut g, 0, CIRCLE);
        assert!(g.state == State::Multiplayer && g.menu_item == 1);
        press(&mut g, 0, CROSS);
        g.name_box = Line::new(" Zosia ");
        press(&mut g, 0, CROSS);
        assert!(g.state == State::Play && g.request == Some(Request::Host));
        assert!(g.name == "Zosia" && g.players[0].name == "Zosia");
        // not again after that, but it can be changed in the options
        let mut g = game();
        g.name = "Zosia".into();
        g.state = State::Join;
        press(&mut g, 0, CROSS);
        assert!(g.state == State::Join && g.request == Some(Request::Join));
        g.request = None;
        g.go(State::Options, 3);
        press(&mut g, 0, CROSS);
        assert!(g.state == State::Name && g.name_box.text == "Zosia");
        g.name_box = Line::default();
        press(&mut g, 0, CROSS);
        assert!(g.state == State::Options && g.menu_item == 3 && g.name == "Player");
        let mut g = game();
        for _ in 0..4 {
            press(&mut g, 0, DOWN);
        }
        press(&mut g, 0, CROSS);
        assert!(g.state == State::Credits);
        // they go up slowly, faster with down, and back with up
        let went = |g: &mut Game, button: u32| {
            let before = g.credits;
            (0..30).for_each(|_| g.tick([button, 0]));
            g.credits - before
        };
        let (slow, fast, back) = (went(&mut g, 0), went(&mut g, DOWN), went(&mut g, UP));
        assert!(slow > 5.0 && fast > 4.0 * slow && back < -4.0 * slow, "{slow} {fast} {back}");
        // not before the start, and after the end from there again
        g.scroll_credits(-9999.0);
        assert_eq!(g.credits, 0.0);
        g.scroll_credits(CREDITS_WAY as f32 - 0.1);
        assert!(g.credits > 0.0);
        g.tick([0, 0]);
        assert_eq!(g.credits, 0.0);
        press(&mut g, 0, CIRCLE);
        assert!(g.state == State::Menu && g.menu_item == 4);
        // and the last one closes the game
        press(&mut g, 0, DOWN);
        assert!(g.menu_item == 5 && !g.closing);
        press(&mut g, 0, CROSS);
        assert!(g.closing);
    }

    #[test]
    fn the_ring_of_items_turns_smoothly() {
        let mut g = playing();
        press(&mut g, 0, ITEMS);
        // (with nothing but the pistol there is nothing to turn)
        press(&mut g, 0, RIGHT);
        assert!(g.players[0].item == PISTOL && g.players[0].glide == 0);
        g.players[0].give(RPG).unwrap();
        for (button, way) in [(RIGHT, 1), (LEFT, -1)] {
            let item = g.players[0].item;
            g.tick([button, 0]);
            assert!(g.players[0].item != item && g.players[0].glide == 256 * way);
            let mut last = 256;
            for _ in 0..14 {
                g.tick([0; 2]);
                let now = g.players[0].glide * way;
                assert!((0..=last).contains(&now) && last - now < 70, "{last} {now}");
                last = now;
            }
            assert_eq!(last, 0);
        }
    }

    /// Shoot for as long as anything comes out, and count that
    fn empty(g: &mut Game) -> i32 {
        let mut shots = 0;
        for _ in 0..9 {
            g.tick([R2 | FIRE, 0]);
            shots += g.heard(Sound::Shot) as i32;
            hold(g, 10, [R2, 0]);
        }
        shots
    }

    #[test]
    fn the_pistol_has_to_be_loaded() {
        let mut g = playing();
        g.players[0].equipped = true;
        hold(&mut g, 20, [R2, 0]);
        assert_eq!(g.players[0].ammo(PISTOL), "12/24");
        // some, and then the rest when asked to
        assert_eq!(empty(&mut g), 9);
        assert_eq!(g.players[0].ammo(PISTOL), "3/24");
        for button in [REFILL, R2 | SQUARE] {
            let before = g.players[0].spare[PISTOL];
            g.players[0].mags[PISTOL] = 3;
            g.tick([button, 0]);
            let mut heard = false;
            for _ in 0..REFILLED / DT + 1 {
                g.tick([R2 | if before == 24 { FIRE } else { 0 }, 0]);
                heard |= g.heard(Sound::Reload);
                assert!(!g.heard(Sound::Shot));
                g.tick([R2, 0]);
                heard |= g.heard(Sound::Reload);
                if g.players[0].reload == 0 {
                    break;
                }
            }
            assert!(heard && g.players[0].mags[PISTOL] == 12 && g.players[0].spare[PISTOL] == before - 9);
            hold(&mut g, 20, [R2, 0]);
        }
        // full ones are left alone
        press(&mut g, 0, REFILL);
        assert_eq!(g.players[0].reload, 0);
        // by itself once it is empty, until there is nothing left
        assert!((0..60).map(|_| empty(&mut g)).sum::<i32>() > 12);
        assert_eq!(g.players[0].ammo(PISTOL), "0/0");
        hold(&mut g, 60, [R2, 0]);
        assert!(g.players[0].reload == 0 && empty(&mut g) == 0);
        g.players[0].give(PISTOL).unwrap();
        hold(&mut g, 60, [R2, 0]);
        assert!(g.players[0].ammo(PISTOL) == "12/24" && empty(&mut g) == 9);
    }

    #[test]
    fn there_is_only_so_much_to_carry() {
        let mut g = playing();
        let p = &mut g.players[0];
        assert!(p.items() == [PISTOL]);
        p.give(RPG).unwrap();
        assert!(p.has[RPG] && p.ammo(RPG) == "1/2");
        for weapon in [PISTOL, RPG] {
            while p.give(weapon).is_ok() {}
        }
        assert!(p.ammo(PISTOL) == "12/100" && p.ammo(RPG) == "1/100");
        assert!(p.makes_sense(5, 12));
        // who dies starts again with the pistol alone
        g.hurt(0, MAX_HEARTS, (0, 0));
        hold(&mut g, 200, [0, 0]);
        let p = &g.players[0];
        assert!(p.hearts == MAX_HEARTS && !p.has[RPG] && p.ammo(PISTOL) == "12/24");
    }

    #[test]
    fn the_legend_is_shown_when_asked_for() {
        let mut g = playing();
        assert!(!g.legend);
        g.tick([LEGEND, 0]);
        g.tick([LEGEND, 0]);
        assert!(g.legend, "once for each press");
        press(&mut g, 0, START);
        press(&mut g, 0, LEGEND);
        assert!(g.legend, "not in a menu");
        press(&mut g, 0, START);
        press(&mut g, 0, LEGEND);
        assert!(!g.legend);
    }

    /// Two players with a pistol in the first one's hand, who faces the second
    fn facing() -> Game {
        let mut g = playing();
        press(&mut g, 1, START);
        press(&mut g, 1, CROSS);
        press(&mut g, 1, CROSS);
        press(&mut g, 0, TRIANGLE);
        press(&mut g, 0, CROSS);
        hold(&mut g, 60, [0, 0]);
        g.players[0].face(2048);
        hold(&mut g, 40, [R2, 0]);
        g
    }

    #[test]
    fn the_mouse_aims_up_and_down_and_round() {
        let mut g = facing();
        let hand = g.poses[0].hand[1];
        let shoot = |g: &mut Game| {
            g.tick([R2 | FIRE, 0]);
            let hit = g.heard(Sound::Hurt);
            hold(g, 14, [R2, 0]);
            hit
        };
        // over their head, and the hand goes up with it
        g.turned[0] = [0, 400];
        hold(&mut g, 10, [R2, 0]);
        assert!(g.poses[0].hand[1] < hand - 40 && g.players[0].sighting());
        assert!(!shoot(&mut g));
        g.turned[0] = [0, -5000];
        hold(&mut g, 10, [R2, 0]);
        assert!(g.players[0].pitch == -MAX_PITCH && g.poses[0].hand[1] > hand + 40);
        // put the crosshair right on them
        let aim_at = |g: &mut Game, height: i32| {
            for _ in 0..12 {
                let (eye, way) = g.sight_line(&g.players[0]);
                let t = &g.players[1];
                let to = Vec3::new(t.px as f32, (t.py - height) as f32, t.pz as f32) - eye;
                let angle = |v: Vec3| v.normalize().y.asin() * 4096.0 / std::f32::consts::TAU;
                let round = |v: Vec3| v.x.atan2(-v.z) * 4096.0 / std::f32::consts::TAU;
                g.turned[0] = [(round(way) - round(to)) as i32, (angle(way) - angle(to)) as i32];
                g.tick([R2, 0]);
            }
        };
        for (height, hits) in [(250, true), (40, true), (380, true), (470, false)] {
            aim_at(&mut g, height);
            assert_eq!(shoot(&mut g), hits, "at {height}");
        }
        // and beside them
        aim_at(&mut g, 250);
        g.turned[0] = [400, 0];
        g.tick([R2, 0]);
        assert!(!shoot(&mut g));
    }

    #[test]
    fn aims_while_flying() {
        let mut g = facing();
        g.set_noclip(0, true);
        hold(&mut g, 10, [JUMP, 0]);
        let height = g.players[0].py;
        hold(&mut g, 30, [R2, 0]);
        assert!(g.players[0].aim == 256 && g.players[0].sighting() && g.players[0].py == height);
        g.tick([R2 | FIRE, 0]);
        assert!(g.heard(Sound::Shot));
        hold(&mut g, 5, [DUCK, 0]);
        assert!(g.players[0].py > height);
    }

    #[test]
    fn the_skin_is_chosen_in_its_menu() {
        let mut g = game();
        for _ in 0..3 {
            press(&mut g, 0, DOWN);
        }
        press(&mut g, 0, CROSS);
        assert!(g.state == State::Skin);
        press(&mut g, 0, LEFT);
        press(&mut g, 0, CROSS);
        press(&mut g, 0, RIGHT);
        press(&mut g, 0, RIGHT);
        assert!(g.skin == (4, 2) && g.state == State::Skin);
        press(&mut g, 0, CROSS);
        assert!(g.state == State::Menu);
        g.menu_item = 0;
        press(&mut g, 0, CROSS);
        let p = &g.players[0];
        assert!(g.state == State::Play && (p.model, p.shirt) == (4, 2));
        // the second player still chooses, and then a shirt as well
        press(&mut g, 1, START);
        press(&mut g, 1, RIGHT);
        press(&mut g, 1, CROSS);
        assert!(g.players[1].choosing && g.players[1].dressing);
        press(&mut g, 1, LEFT);
        press(&mut g, 1, CROSS);
        let p = &g.players[1];
        assert!(p.is_playing() && (p.model, p.shirt) == (1, 12));
    }

    #[test]
    fn shirts_fit_everybody() {
        let g = game();
        for model in 0..5 {
            for shirt in 1..=g.data.wardrobe.shirts() {
                let look = g.data.look(model, shirt);
                assert!(look.shirt_tris.len() > 300 && look.verts.len() % look.num_verts == 0);
                let hidden = g.data.models[model].tris.len() - look.tris.len();
                assert!(hidden > 60, "only {hidden} triangles under shirt {shirt} on {model}");
                // no part of it is left hanging somewhere
                for v in &look.frame(0)[look.body_verts..] {
                    assert!(v[0].abs() < 110 && (-365..-150).contains(&v[1]) && v[2].abs() < 75, "{v:?}");
                }
            }
        }
    }
}
