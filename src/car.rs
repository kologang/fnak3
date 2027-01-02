//! Cars, driven the way GTA San Andreas does it: a rigid body on four sprung
//! wheels that grip up to a limit, with gears, a steering lock that closes with
//! speed and a handbrake that lets the rear slide. They can be rolled back over as
//! in GTA V, and explode once they have been upside down for a while.
//!
//! In metres and seconds, and Bevy's axes: y up. A car's own are x left, y up and
//! z forwards. Everything is per kilogram, so a car's mass never comes up.

use bevy::{
    math::{Quat, Vec3},
    transform::components::Transform,
};

use crate::data::{CarModel, UNITS, V3};
use crate::fence::{self, Fence};
use crate::game::*;
use crate::wire::wire;

/// By the names of their models. The cars come first, and then what has two wheels
pub const CAR_NAMES: [&str; 5] = ["renault", "lambo", "bmw", "gun-truck", "cross"];
pub const MAX_CARS: usize = 8;
/// How many of them are cars rather than motorbikes
pub const FOUR_WHEELED: usize = 4;
/// Every car's health when it is new. With less than BURNS it is on fire, and
/// explodes BURN_TIME seconds later, as in San Andreas
pub const HEALTH: f32 = 1000.0;
pub const BURNS: f32 = 250.0;
const BURN_TIME: f32 = 5.0;
/// What hitting something costs of it, for every metre a second over HARMLESS
const CRASH_HARM: f32 = 21.0;
const HARMLESS: f32 = 3.5;
/// So fast into something, and whoever rides a motorbike goes on without it
const THROWN_OFF: f32 = 17.0;
pub const SEATS: usize = 4;
/// Seconds a full tank of nitro lasts, and that it takes to fill again
const NITRO_TIME: f32 = 6.0;
const NITRO_FILL: f32 = 12.0;
/// Seconds upside down until it explodes
pub const FUSE: f32 = 3.0;
const STEPS: usize = 6; // of the physics in a tick
pub const TICK: f32 = DT as f32 / 60.0;
pub const STEP: f32 = TICK / STEPS as f32;

const GRAVITY: f32 = 15.0; // heavier than life, like San Andreas
/// Middle of mass, from the model's middle
const MASS_AT: Vec3 = Vec3::new(0.0, 0.0, 0.15);
/// Resistance to turning about x (pitch), y (yaw) and z (roll)
const TURN_MASS: Vec3 = Vec3::new(1.7, 1.6, 0.45);

/// What San Andreas keeps in handling.cfg
pub struct Handling {
    /// fastest speed of each gear, and how hard it pulls there
    gears: [(f32, f32); 4],
    reverse: (f32, f32),
    drag: f32,
    brake: f32,
    /// slowing down with no pedal pressed
    coast: f32,
    grip: f32,
    /// how much of the grip is left once sliding
    loss: f32,
    /// of the rear wheels' grip with the handbrake on
    handbrake: f32,
    /// how hard nitro pushes, and up to what speed
    nitro: (f32, f32),
    steering_lock: f32,
    wheel_radius: f32,
    /// how far springs are pressed at rest, and how much further they can go
    sag: f32,
    travel: f32,
    damping: f32,
    seats: usize,
    // the body, as a box, and the roof on top of it
    side: f32,
    back: f32,
    pub front: f32,
    bottom: f32,
    pub deck: f32,
    roof: f32,
    roof_side: f32,
    roof_back: f32,
    roof_front: f32,
    /// the left exhaust, which has another across from it
    pub exhaust: Vec3,
    /// how high its engine sounds
    pub pitch: f32,
    /// kept upright by whoever rides it
    pub two_wheels: bool,
    /// how much more damage than others it takes
    pub frail: f32,
    /// the ends of its guns
    pub guns: &'static [Vec3],
}

impl Handling {
    /// The body and what is over it, each from corner to corner
    pub fn boxes(&self) -> [(Vec3, Vec3); 2] {
        let side = self.roof_side + 0.1;
        [
            (
                Vec3::new(-self.side, self.bottom - 0.2, self.back),
                Vec3::new(self.side, self.deck, self.front),
            ),
            (
                Vec3::new(-side, self.deck, self.roof_back - 0.3),
                Vec3::new(side, self.roof, self.roof_front + 0.3),
            ),
        ]
    }
}

const RENAULT: Handling = Handling {
    gears: [(11.0, 6.9), (20.0, 5.7), (31.0, 4.1), (44.0, 3.0)],
    reverse: (9.0, 5.0),
    drag: 0.0013,
    brake: 11.0,
    coast: 0.9,
    grip: 0.85,
    loss: 0.86,
    handbrake: 0.14,
    nitro: (6.0, 52.0),
    steering_lock: 0.61,
    wheel_radius: 0.313,
    sag: 0.12,
    travel: 0.15,
    damping: 2.3,
    seats: 4,
    side: 0.8,
    back: -2.15,
    front: 2.2,
    bottom: -0.1,
    deck: 0.5,
    roof: 1.07,
    roof_side: 0.52,
    roof_back: -0.75,
    roof_front: 0.56,
    exhaust: Vec3::new(0.45, -0.06, -2.1),
    pitch: 1.0,
    two_wheels: false,
    frail: 1.0,
    guns: &[],
};

/// Fast, low and wide
const LAMBO: Handling = Handling {
    gears: [(16.0, 9.6), (30.0, 8.2), (45.0, 6.2), (62.0, 4.4)],
    reverse: (11.0, 6.0),
    drag: 0.0009,
    brake: 14.0,
    grip: 1.05,
    loss: 0.88,
    handbrake: 0.16,
    nitro: (7.5, 72.0),
    steering_lock: 0.55,
    wheel_radius: 0.325,
    sag: 0.08,
    travel: 0.11,
    damping: 2.9,
    seats: 2,
    side: 0.95,
    back: -2.15,
    front: 2.28,
    bottom: -0.16,
    deck: 0.42,
    roof: 0.74,
    roof_side: 0.5,
    roof_back: -0.9,
    roof_front: 0.4,
    exhaust: Vec3::new(0.12, -0.08, -2.2),
    pitch: 1.3,
    ..RENAULT
};

/// Sits in between, and its rear comes round easily
const BMW: Handling = Handling {
    gears: [(13.0, 8.0), (24.0, 6.7), (37.0, 5.0), (52.0, 3.6)],
    drag: 0.0011,
    brake: 12.0,
    grip: 0.92,
    loss: 0.85,
    nitro: (6.5, 60.0),
    wheel_radius: 0.305,
    sag: 0.1,
    travel: 0.13,
    damping: 2.5,
    side: 0.82,
    back: -2.1,
    front: 2.22,
    bottom: -0.12,
    deck: 0.52,
    roof: 1.02,
    roof_side: 0.55,
    roof_back: -0.95,
    roof_front: 0.45,
    exhaust: Vec3::new(0.5, -0.14, -2.1),
    pitch: 1.12,
    ..RENAULT
};

/// Heavy and slow to turn, and it can take more
const TRUCK: Handling = Handling {
    gears: [(10.0, 7.4), (19.0, 6.2), (29.0, 4.7), (40.0, 3.2)],
    reverse: (9.0, 5.5),
    drag: 0.0015,
    brake: 11.0,
    grip: 0.9,
    handbrake: 0.16,
    nitro: (6.0, 50.0),
    steering_lock: 0.58,
    wheel_radius: 0.543,
    sag: 0.12,
    travel: 0.16,
    damping: 2.7,
    seats: 2,
    side: 0.95,
    back: -2.27,
    front: 2.4,
    bottom: 0.0,
    deck: 0.95,
    roof: 1.56,
    roof_side: 0.7,
    roof_back: -0.45,
    roof_front: 0.4,
    exhaust: Vec3::new(0.5, 0.0, -2.2),
    pitch: 0.72,
    frail: 0.5,
    guns: &[Vec3::new(-0.82, 0.955, 2.6), Vec3::new(-0.52, 1.715, 1.27)],
    ..RENAULT
};

/// As the BMW drives, but light: quicker off the line, and much better in bends
const MOTOCROSS: Handling = Handling {
    gears: [(12.0, 10.0), (21.0, 8.2), (31.0, 6.0), (42.0, 4.2)],
    reverse: (4.0, 4.0),
    grip: 1.6,
    nitro: (7.0, 54.0),
    steering_lock: 0.66,
    wheel_radius: 0.345,
    sag: 0.11,
    travel: 0.19,
    damping: 2.6,
    seats: 2,
    side: 0.2,
    back: -1.05,
    front: 1.05,
    bottom: 0.02,
    deck: 0.62,
    roof: 0.9,
    roof_side: 0.32,
    roof_back: 0.25,
    roof_front: 0.45,
    exhaust: Vec3::new(0.1, 0.5, -0.9),
    pitch: 1.75,
    two_wheels: true,
    frail: 1.3,
    ..BMW
};

/// In the order of their names
const HANDLING: [Handling; CAR_NAMES.len()] = [RENAULT, LAMBO, BMW, TRUCK, MOTOCROSS];
/// How far out the springs of a motorbike are, to both sides
pub const BIKE_TRACK: f32 = 0.12;
/// What its fork, handlebars and front wheel turn about: a point, and the way up
pub const BIKE_HEAD: [Vec3; 2] = [Vec3::new(0.003, 0.78, 0.3), Vec3::new(0.0, 0.9015, -0.4327)];
/// How far over it goes in a bend, at most
const MOST_LEAN: f32 = 0.42;
/// How high the nose goes on the rear wheel, and how fast it has to be for that
const WHEELIE: f32 = 0.72;
const WHEELIE_FROM: f32 = 1.5;
/// Without "wheelie 1" it does not stay there: whoever goes on leaning back creeps
/// further over, so fast, and from FALLS on is off. That takes some seconds
const CREEPS: f32 = 0.045;
/// (its tail is on the ground a little later)
const FALLS: f32 = 1.0;
/// How fast the nose comes down: riding on, without any gas, and braking
const COMES_DOWN: [f32; 3] = [-0.45, -0.8, -2.0];
/// How hard falling off like that is, as if into something at this speed
const FALLS_OFF: f32 = 5.0;

// Getting in: the walk to the door, then sitting down, and when the door is open.
// All in 60ths of a second
const ENTER: i32 = 84;
const WALK_UP: i32 = 26;
const SEATED: i32 = 64;
const LEAVE: i32 = 50;
/// How high the hips are, standing
const HIPS: f32 = 185.0 / UNITS;

/// What a car does to people: from these speeds on it knocks them over, and kills
pub const KNOCKS_OVER: f32 = 3.5;
const DEADLY_SPEED: f32 = 13.0;

/// How near one has to be to get in
const REACH: f32 = 1.1;
/// How far from an explosion people are killed, and hurt, in metres
const DEADLY: f32 = 4.2;
const HARMFUL: f32 = 7.5;
/// and how far it reaches vehicles and fences
const SPREADS: f32 = 6.0;

/// Where somebody is on the way into a car
#[derive(Clone, Copy, Debug)]
pub struct EntryPlace {
    pub at: Vec3,
    pub yaw: i32,
    /// how far they sit, out of 256
    pub sit: i32,
    pub walking: bool,
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Controls {
    /// 1 = forwards, -1 = brake, or backwards
    pub pedal: f32,
    /// 1 = right
    pub steer: f32,
    pub handbrake: bool,
    pub nitro: bool,
    /// in the air: 1 = nose down
    pub lean: f32,
    /// a motorbike goes on its rear wheel
    pub wheelie: bool,
    /// and stays there by itself
    pub steady: bool,
}

#[derive(Clone, Copy, Default)]
pub struct Wheel {
    /// how far the spring has let it drop (negative) or pushed it up
    pub offset: f32,
    pub roll: f32,
    pub turn: f32,
}

#[derive(Clone)]
pub struct Car {
    pub id: u32,
    pub kind: usize,
    /// its middle of mass
    pub pos: Vec3,
    pub rot: Quat,
    pub vel: Vec3,
    /// turning, in radians a second about the world's axes
    pub spin: Vec3,
    /// the players in it: the driver's seat is the first
    pub seats: [Option<usize>; SEATS],
    pub wheels: [Wheel; 4],
    pub controls: Controls,
    pub wreck: bool,
    /// seconds it has been upside down
    pub flipped: f32,
    /// seconds until it explodes, from a fire or from another's explosion
    fuse: Option<f32>,
    /// see HEALTH
    pub health: f32,
    /// what it has been sprayed with
    pub colour: Option<u32>,
    /// ticks until its guns can fire again, and which one did last
    pub gun: i32,
    pub barrel: usize,
    /// seconds since it was made or wrecked
    pub age: f32,
    /// how far a motorbike leans into its bend, to its left
    tilt: f32,
    /// how high its rider wants the nose while balancing it, and whether that went wrong
    rear: f32,
    looped: bool,
    /// how fast the engine turns, 0 to 1
    pub revs: f32,
    /// how full the nitro tank is, 0 to 1, and whether it is burning now
    pub tank: f32,
    pub burning: bool,
    gear: usize,
    throttle: f32,
    steer: f32,
    air_time: f32,
    quiet: f32,
    /// how far it is dented, 0 to 1, on each eighth of the way round from the front
    /// by way of the left
    pub dents: [f32; 8],
    /// how far open the doors, boot and bonnet are, 0 to 1 (see `data::Flap`)
    pub open: [f32; 4],
}

wire!(Controls { pedal, steer, handbrake, nitro, lean, wheelie, steady });
wire!(Wheel { offset, roll, turn });
wire!(Fence { lean, swing, broken, shift, slide, twist, twirl });
wire!(Car {
    id,
    kind,
    pos,
    rot,
    vel,
    spin,
    seats,
    wheels,
    controls,
    wreck,
    flipped,
    fuse,
    health,
    colour,
    gun,
    barrel,
    age,
    tilt,
    rear,
    looped,
    revs,
    tank,
    burning,
    gear,
    throttle,
    steer,
    air_time,
    quiet,
    dents,
    open
});

/// What is at a point
enum Probe {
    Free,
    Ground(f32),
    Wall,
}

impl Car {
    fn new(id: u32, kind: usize, pos: Vec3, heading: f32) -> Car {
        Car {
            id,
            kind,
            pos,
            rot: Quat::from_rotation_y(heading),
            vel: Vec3::ZERO,
            spin: Vec3::ZERO,
            seats: [None; SEATS],
            wheels: [Wheel::default(); 4],
            controls: Controls::default(),
            wreck: false,
            flipped: 0.0,
            fuse: None,
            health: HEALTH,
            colour: None,
            gun: 0,
            barrel: 0,
            age: 0.0,
            tilt: 0.0,
            rear: 0.0,
            looped: false,
            revs: 0.0,
            tank: 1.0,
            burning: false,
            gear: 0,
            throttle: 0.0,
            steer: 0.0,
            air_time: 0.0,
            quiet: 0.0,
            dents: [0.0; 8],
            open: [0.0; 4],
        }
    }

    /// Whether everything that has to be in some range is, in one from elsewhere
    pub fn makes_sense(&self, kinds: usize) -> bool {
        self.kind < kinds
            && self.gear < self.handling().gears.len()
            && self.pos.length() < 1000.0
            && self.vel.length() < 1000.0
            && self.spin.length() < 1000.0
            && (self.rot.length() - 1.0).abs() < 0.01
            && self.seats.iter().flatten().all(|&player| player < PLAYERS)
            && [
                self.flipped,
                self.age,
                self.revs,
                self.tank,
                self.throttle,
                self.steer,
                self.air_time,
                self.rear,
                self.quiet,
            ]
            .iter()
            .chain(&self.open)
            .all(|v| v.is_finite())
            && self.dents.iter().all(|d| (0.0..=1.0).contains(d))
            && (0.0..=HEALTH).contains(&self.health)
            && self.colour.is_none_or(|c| c <= 0xffffff)
            && (0..=100).contains(&self.gun)
            && self.barrel < self.handling().guns.len().max(1)
    }

    pub fn on_fire(&self) -> bool {
        !self.wreck && self.health < BURNS
    }

    /// How far a motorbike leans, to its left: into a bend, or onto its stand
    pub fn lean(&self) -> f32 {
        if !self.handling().two_wheels || self.wreck || self.up().y < 0.5 {
            return 0.0;
        }
        if self.driver().is_none() {
            return 0.2 * (1.0 - self.speed().abs() / 3.0).max(0.0);
        }
        self.tilt
    }

    /// How far a motorbike's handlebars are turned, to its left. (At speed the wheel
    /// itself hardly turns, so that it would not be seen)
    pub fn bars(&self) -> f32 {
        if self.handling().two_wheels {
            (self.wheels[0].turn * 0.8 - self.steer * 0.13).clamp(-0.6, 0.6)
        } else {
            0.0
        }
    }

    /// Where its model is drawn: a motorbike leans about the ground under it
    pub fn shown(&self) -> Transform {
        let rot = self.rot * Quat::from_rotation_z(-self.lean());
        let down = Vec3::Y * 0.38;
        Transform::from_translation(self.point(-down) + rot * down).with_rotation(rot)
    }

    /// Where somebody sitting on a motorbike is: their feet, if they stood there
    pub fn rider(&self, player: usize) -> Option<Transform> {
        let seat = self.seats.iter().position(|&s| s == Some(player))?;
        let on = self.shown();
        (self.handling().two_wheels)
            .then(|| on.with_translation(on.transform_point(self.seat(seat) - Vec3::Y * HIPS)))
    }

    /// What a rider's hands are on, the right one first, from where "rider" puts them: the
    /// handlebars, or for the passenger whoever drives
    pub fn grips(&self, player: usize) -> [V3; 2] {
        let seat = (self.driver() != Some(player)) as usize;
        let feet = self.seat(seat) - Vec3::Y * HIPS;
        let [head, axis] = BIKE_HEAD;
        let turn = Quat::from_scaled_axis(axis * self.bars());
        [-1.0, 1.0].map(|side| {
            let at = if seat == 0 {
                head + turn * (Vec3::new(side * 0.33, 0.9, 0.23) - head)
            } else {
                Vec3::new(side * 0.15, 0.95, -0.14)
            };
            let at = (at - feet) * UNITS;
            [at.x as i32, -at.y as i32, -at.z as i32]
        })
    }

    /// Where the hips of whoever is in a seat are, in the car
    fn seat(&self, seat: usize) -> Vec3 {
        if self.handling().two_wheels {
            return Vec3::new(0.0, 0.7, if seat == 0 { -0.2 } else { -0.55 });
        }
        let side = if seat % 2 == 0 { 1.0 } else { -1.0 };
        Vec3::new(side * 0.36, self.handling().roof - 0.97, if seat < 2 { -0.15 } else { -0.8 })
    }

    pub fn handling(&self) -> &'static Handling {
        &HANDLING[self.kind]
    }

    /// How battered it is altogether, 0 to 1
    pub fn damage(&self) -> f32 {
        self.dents.iter().sum::<f32>() / 4.0
    }

    /// Dent it where something hit it at a speed
    fn dent(&mut self, hit: f32, at: Vec3) {
        if hit < 3.0 {
            return;
        }
        self.push_in(at, (hit - 3.0) * 0.045);
    }

    /// The same for something small, at a place in the world
    pub fn scratch(&mut self, at: Vec3, deep: f32) {
        self.push_in(self.local(at), deep);
    }

    fn push_in(&mut self, at: Vec3, deep: f32) {
        let h = self.handling();
        let round = (at.x / h.side).atan2(at.z / h.front) / std::f32::consts::TAU * 8.0;
        let middle = round.round().rem_euclid(8.0) as usize;
        for (k, part) in [(0, 1.0), (1, 0.5), (7, 0.5)] {
            let dent = &mut self.dents[(middle + k) % 8];
            *dent = (*dent + deep * part).min(1.0);
        }
    }

    pub fn up(&self) -> Vec3 {
        self.rot * Vec3::Y
    }

    pub fn forward(&self) -> Vec3 {
        self.rot * Vec3::Z
    }

    /// Where the model's middle is
    pub fn origin(&self) -> Vec3 {
        self.point(Vec3::ZERO)
    }

    /// A point of the model, in the world
    pub fn point(&self, local: Vec3) -> Vec3 {
        self.pos + self.rot * (local - MASS_AT)
    }

    /// and the other way round
    pub fn local(&self, point: Vec3) -> Vec3 {
        self.rot.inverse() * (point - self.pos) + MASS_AT
    }

    fn free_seat(&self) -> Option<usize> {
        self.seats[..self.handling().seats].iter().position(|s| s.is_none())
    }

    pub fn driver(&self) -> Option<usize> {
        self.seats[0]
    }

    /// Forwards speed
    pub fn speed(&self) -> f32 {
        self.vel.dot(self.forward())
    }

    fn velocity_at(&self, point: Vec3) -> Vec3 {
        self.vel + self.spin.cross(point - self.pos)
    }

    /// "v" divided by the turning masses, which are along the car's own axes
    fn ease(&self, v: Vec3) -> Vec3 {
        self.rot * ((self.rot.inverse() * v) / TURN_MASS)
    }

    /// How much an impulse along "dir" at a point changes the speed there
    fn give(&self, point: Vec3, dir: Vec3) -> f32 {
        let r = point - self.pos;
        1.0 + self.ease(r.cross(dir)).cross(r).dot(dir)
    }

    fn push(&mut self, point: Vec3, impulse: Vec3) {
        self.vel += impulse;
        self.spin += self.ease((point - self.pos).cross(impulse));
    }

    /// How far a point is from its body or cabin, all round
    pub fn gap(&self, point: Vec3) -> f32 {
        let p = self.local(point);
        self.handling()
            .boxes()
            .map(|(lo, hi)| p.distance(p.clamp(lo, hi)))
            .into_iter()
            .fold(f32::MAX, f32::min)
    }

    /// How far a point is outside the body, looking from above
    pub fn distance(&self, point: Vec3) -> f32 {
        let (p, h) = (self.local(point), self.handling());
        let outside = Vec3::new(p.x.abs() - h.side, 0.0, (h.back - p.z).max(p.z - h.front));
        outside.max(Vec3::ZERO).length()
    }
}

/// The points of the body that bump into things
pub fn body_points(h: &Handling) -> impl Iterator<Item = Vec3> {
    let (side, back, front) = (h.side, h.back, h.front);
    let (bottom, deck, roof, roof_side) = (h.bottom, h.deck, h.roof, h.roof_side);
    let roof_ends = [h.roof_back, -0.1, h.roof_front];
    let along = (0..=11).map(move |i| back + (front - back) * i as f32 / 11.0);
    let sides = along.flat_map(move |z| [-side, side].map(|x| Vec3::new(x, 0.3, z)));
    let inner = (side / 2.0).min(0.4);
    let ends =
        [-inner, 0.0, inner].into_iter().flat_map(move |x| [back, front].map(|z| Vec3::new(x, 0.3, z)));
    let corners = [-side, side].into_iter().flat_map(move |x| {
        [back, front].into_iter().flat_map(move |z| [bottom, deck].map(|y| Vec3::new(x, y, z)))
    });
    let roof =
        [-roof_side, roof_side].into_iter().flat_map(move |x| roof_ends.map(|z| Vec3::new(x, roof, z)));
    sides.chain(ends).chain(corners).chain(roof)
}

/// Whether there is nitro to burn
fn ready(car: &Car) -> bool {
    car.tank > if car.burning { 0.0 } else { 0.1 }
}

/// Towards "target" by at most "step"
fn approach(value: f32, target: f32, step: f32) -> f32 {
    value + (target - value).clamp(-step, step)
}

/// The game's units, for a point in metres
pub fn in_units(p: Vec3) -> (i32, i32, i32) {
    ((p.x * UNITS) as i32, (-p.y * UNITS) as i32, (-p.z * UNITS) as i32)
}

pub fn in_metres(x: i32, y: i32, z: i32) -> Vec3 {
    Vec3::new(x as f32, -y as f32, -z as f32) / UNITS
}

/// The way something faces, as the game's angles have it
fn yaw_of(forward: Vec3) -> i32 {
    (((-forward.x).atan2(forward.z) * 4096.0 / std::f32::consts::TAU).round() as i32) & 4095
}

/* The world, for cars */

impl Game {
    /// The floor at a point's (x, z): the highest that is not above "highest", with
    /// room for the point over it. None inside walls
    fn car_floor(&self, p: Vec3, highest: f32) -> Option<f32> {
        let (x, _, z) = in_units(p);
        if self.in_gate(x, z) {
            return None;
        }
        let level = self.map.height_unit as f32 / UNITS;
        self.levels_to_drive(self.column_at(x, z)?)
            .filter(|&(_, top)| top == 127 || top as f32 * level > p.y)
            .map(|(floor, _)| self.surface(x, z, floor) as f32 / UNITS)
            .filter(|&floor| floor <= highest)
            .last()
    }

    /// The same, with kerbs and steps rounded off a little, as tyres are
    fn smooth_floor(&self, p: Vec3) -> Option<f32> {
        let highest = p.y + 0.35;
        let here = self.car_floor(p, highest)?;
        let around = [Vec3::X, -Vec3::X, Vec3::Z, -Vec3::Z].map(|way| {
            let floor = self.car_floor(p + way * 0.15, highest);
            floor.filter(|f| (f - here).abs() < 0.35).unwrap_or(here)
        });
        Some((here + around.iter().sum::<f32>()) / 5.0)
    }

    /// Which way the floor there faces
    fn floor_normal(&self, p: Vec3, here: f32) -> Vec3 {
        let at = |x: f32, z: f32| self.smooth_floor(p + Vec3::new(x, 0.0, z)).unwrap_or(here);
        let slope = |a: f32, b: f32| ((b - a) / 1.0).clamp(-0.8, 0.8);
        Vec3::new(-slope(at(-0.5, 0.0), at(0.5, 0.0)), 1.0, -slope(at(0.0, -0.5), at(0.0, 0.5))).normalize()
    }

    fn probe(&self, p: Vec3, middle: Vec3) -> Probe {
        if self.in_desk(p) {
            return Probe::Wall;
        }
        // (even for a part that has sunk in a little)
        match self.car_floor(p, (p.y + 0.35).max(middle.y - 0.5)) {
            None => Probe::Wall,
            Some(floor) if p.y < floor => Probe::Ground(floor),
            Some(_) => Probe::Free,
        }
    }

    /// Which way out of a wall it is: to where there is room, on the car's side
    fn wall_normal(&self, p: Vec3, middle: Vec3) -> Vec3 {
        let inwards = ((middle - p) * Vec3::new(1.0, 0.0, 1.0)).normalize_or(Vec3::X);
        let mut normal = Vec3::ZERO;
        for dx in -2..=2 {
            for dz in -2..=2 {
                let to = Vec3::new(dx as f32, 0.0, dz as f32) * 0.4;
                if to != Vec3::ZERO && !matches!(self.probe(p + to, middle), Probe::Wall) {
                    normal += to / to.length_squared();
                }
            }
        }
        let normal = normal.normalize_or(inwards);
        if normal.dot(inwards) > 0.15 {
            normal
        } else {
            inwards
        }
    }

    /* Driving */

    /// One small step for one car. Gives how hard it hit something, and with what
    fn step_car(&self, car: &mut Car, model: &CarModel) -> (f32, Vec3) {
        let h = car.handling();
        car.vel.y -= GRAVITY * STEP;
        let (up, forward) = (car.up(), car.forward());
        let speed = car.vel.dot(forward);
        let c = car.controls;

        // The engine: the pedal takes a moment, and each gear pulls less
        car.throttle = approach(car.throttle, c.pedal, STEP * 5.0);
        let pedal = if c.pedal == 0.0 { 0.0 } else { car.throttle };
        let braking = (pedal < 0.0 && speed > 0.5) || (pedal > 0.0 && speed < -0.5);
        while car.gear + 1 < h.gears.len() && speed > h.gears[car.gear].0 {
            car.gear += 1;
        }
        while car.gear > 0 && speed < h.gears[car.gear - 1].0 * 0.8 {
            car.gear -= 1;
        }
        let (top, pull) = if pedal < 0.0 { h.reverse } else { h.gears[car.gear] };
        let drive = if braking || speed.abs() > top { 0.0 } else { pedal * pull };
        // Nitro: once empty, it has to fill up a little before it lights again
        let ready = self::ready(car);
        car.burning = c.nitro && c.pedal > 0.0 && !braking && !car.wreck && ready;
        let used = if car.burning { -STEP / NITRO_TIME } else { STEP / NITRO_FILL };
        car.tank = (car.tank + used).clamp(0.0, 1.0);
        let revs = if car.driver().is_none() { 0.0 } else { 0.15 + 0.85 * (speed.abs() / top).min(1.0) };
        car.revs = approach(car.revs, revs, STEP * 3.0);
        let mut brake = if braking { h.brake * pedal.abs() } else { 0.0 };
        if pedal == 0.0 {
            brake = if car.driver().is_none() && speed.abs() < 3.0 { 4.0 } else { h.coast };
        }

        // At speed the wheel turns only as far as the tyres can follow, and
        // further into a slide
        let quick = if h.two_wheels { 1.5 } else { 1.0 };
        let rate = quick * if c.steer == 0.0 || c.steer * car.steer < 0.0 { 6.0 } else { 3.5 };
        car.steer = approach(car.steer, c.steer, STEP * rate);
        let base = model.hubs[0].z - model.hubs[2].z;
        let axle = car.point(Vec3::new(0.0, 0.0, model.hubs[2].z));
        let sideways = car.velocity_at(axle).dot(car.rot * Vec3::X);
        let slide = if speed > 4.0 { (sideways / speed).atan().abs() } else { 0.0 };
        let needed = (base * h.grip * GRAVITY * 1.1 / (speed * speed).max(0.1)).atan() + 0.03 + slide;
        // (and the handbrake is for throwing it into one)
        let needed = if c.handbrake { needed + 0.3 } else { needed };
        let turn = -car.steer * needed.min(h.steering_lock);

        // The wheels
        let spring = GRAVITY / 4.0 / h.sag;
        let (mut grounded, mut on_rear) = (0, None);
        for i in 0..4 {
            let front = i < 2;
            let highest = car.point(model.hubs[i] + Vec3::Y * h.travel);
            let wheel = &mut car.wheels[i];
            wheel.turn = if front { turn } else { 0.0 };
            let floor = self.smooth_floor(highest).filter(|_| up.y > 0.35);
            let length = floor.map(|floor| (highest.y - floor) / up.y - h.wheel_radius);
            let pressed = length.map_or(0.0, |length| h.sag + h.travel - length);
            wheel.offset = pressed.clamp(0.0, h.sag + h.travel) - h.sag;
            if pressed <= 0.0 || car.wreck {
                wheel.roll += car.throttle * STEP * 20.0 * front as i32 as f32;
                continue;
            }
            grounded += 1;
            let contact = highest - up * (length.unwrap() + h.wheel_radius);
            let normal = self.floor_normal(highest, floor.unwrap());
            if !front {
                on_rear = Some(normal);
            }

            // (on its rear wheel a motorbike's springs are far from upright, and riding
            // on is not being pressed into the ground)
            let closing = if h.two_wheels {
                -car.velocity_at(contact).dot(normal) / up.dot(normal).max(0.35)
            } else {
                -car.velocity_at(contact).dot(up)
            };
            let stop = (pressed - h.sag - h.travel).max(0.0) * spring * 3.0;
            let load = (pressed * spring + stop + closing * h.damping).clamp(0.0, GRAVITY * 1.5);
            car.push(contact, normal * load * STEP);

            // The tyre stops what sideways motion it can. (Held higher than the road,
            // or the body would lean far too much)
            let at = contact + up * 0.2;
            let wheel_dir = car.rot * Quat::from_rotation_y(car.wheels[i].turn) * Vec3::Z;
            let along = (wheel_dir - normal * wheel_dir.dot(normal)).normalize_or(forward);
            let across = normal.cross(along);
            let moving = car.velocity_at(at);
            let locked = c.handbrake && !front;
            let mut limit = h.grip * load * STEP;
            let mut side = -moving.dot(across) / car.give(at, across);
            let stopping = -moving.dot(along) / car.give(at, along);
            let mut long;
            if locked {
                side = side.clamp(-limit * h.handbrake, limit * h.handbrake);
                long = stopping.clamp(-limit * 0.4, limit * 0.4);
            } else {
                // (the brakes are stronger in front)
                let most = brake * STEP * if front { 0.3 } else { 0.2 };
                long = stopping.clamp(-most, most);
                long += drive * STEP / 4.0;
            }
            let wanted = side.hypot(long);
            if wanted > limit {
                limit *= h.loss;
                side *= limit / wanted;
                long *= limit / wanted;
            }
            car.push(at, across * side + along * long);
            if !locked {
                car.wheels[i].roll += moving.dot(along) / h.wheel_radius * STEP;
            }
        }

        // Two wheels stand for as long as somebody rides them, or on their stand
        if h.two_wheels && !car.wreck && (car.driver().is_some() || grounded > 0 && up.y > 0.5) {
            let tilt = up.cross(Vec3::Y).dot(forward);
            let wanted = if up.y < 0.0 { 9.0 * tilt.signum() } else { tilt * 9.0 };
            let rolling = car.spin.dot(forward);
            car.spin += forward * (wanted - rolling) * (STEP * 14.0);
            // (one that lies on its side is picked up, off the floor and no higher)
            let lies = (car.rot * Vec3::X).y.abs() > 0.8 || up.y < 0.0;
            if car.driver().is_some() && lies && grounded == 0 && car.vel.y < 1.5 {
                let low = self.car_floor(car.pos, car.pos.y + 0.35).is_some_and(|f| car.pos.y - f < 0.8);
                car.vel.y += if low { 30.0 * STEP } else { 0.0 };
            }
            // It leans as the bend asks for, which takes it a moment
            let bend = (speed * car.spin.y / GRAVITY).atan() * 0.6;
            let wanted = if grounded > 0 { bend.clamp(-MOST_LEAN, MOST_LEAN) } else { 0.0 };
            car.tilt += (wanted - car.tilt) * STEP * 7.0;

            // On the rear wheel: the nose comes up to where it stays
            let gas = c.pedal >= 0.0 && !c.handbrake && speed > WHEELIE_FROM;
            let left = car.rot * Vec3::X;
            let nose = forward.dot(on_rear.unwrap_or(Vec3::Y)).clamp(-1.0, 1.0).asin();
            let up_there = grounded < 4 && nose > 0.15 && speed > WHEELIE_FROM && !c.steady;
            let riding = car.driver().is_some() && (c.wheelie && gas || up_there);
            // (a hop does not end it)
            if riding && (on_rear.is_some() || up_there && car.air_time < 0.3) {
                let wanted = if c.steady {
                    ((WHEELIE - nose) * 5.0).clamp(-2.0, 2.4)
                } else {
                    let way = if c.wheelie && gas {
                        if car.rear < WHEELIE {
                            2.0
                        } else {
                            CREEPS
                        }
                    } else if c.pedal < 0.0 || c.handbrake {
                        COMES_DOWN[2]
                    } else {
                        COMES_DOWN[(c.pedal == 0.0) as usize]
                    };
                    car.rear = (car.rear + way * STEP).clamp(-0.3, FALLS + 0.2);
                    // (not for going over the edge of a slope)
                    car.looped = nose.min(forward.y.asin()) > FALLS;
                    ((car.rear - nose) * 8.0).clamp(-2.2, 2.4)
                };
                let more = -left * (wanted + car.spin.dot(left)) * (STEP * 45.0);
                car.spin += more;
                if let Some(normal) = on_rear {
                    // (about the rear wheel, which neither leaves the ground for that nor
                    // is pressed into it)
                    let wheel = car.point(model.hubs[2].with_x(0.0)) - car.pos;
                    car.vel -= normal * more.cross(wheel).dot(normal);
                }
                if grounded < 4 {
                    // (the front wheel is not there to pull or to steer)
                    car.vel += forward.with_y(0.0) * (drive * 0.4 * STEP);
                    let wanted = -car.steer * (0.7 * h.grip * GRAVITY / speed).min(1.3);
                    let more = (wanted - car.spin.y) * (STEP * 45.0);
                    car.spin.y += more;
                    // (about the wheel that is on the ground)
                    car.vel += (Vec3::Y * more).cross(forward) * 0.74;
                }
            } else if car.driver().is_some() && grounded < 4 && up.y > -0.3 {
                // (and comes down, or through the air, until it is level, or lands on the
                // rear wheel again)
                let level = if c.wheelie && gas && c.steady { WHEELIE * 0.85 } else { 0.0 };
                let wanted = ((forward.y.asin() - level) * 3.0).clamp(-1.6, 1.6);
                car.spin += left * (wanted - car.spin.dot(left)) * (STEP * 9.0);
            }
            if !riding || c.steady {
                car.rear = nose.clamp(0.0, WHEELIE);
            }
        }

        if car.burning && grounded >= 2 && speed < h.nitro.1 {
            // (on the rear wheel the nose points up, but it pushes along the road)
            let along = if h.two_wheels { forward.with_y(forward.y.min(0.25)) } else { forward };
            car.vel += along * h.nitro.0 * STEP;
        }
        car.vel -= car.vel * car.vel.length() * h.drag * STEP;
        car.spin *= 1.0 - 0.4 * STEP;

        // The body
        let (mut hardest, mut touching) = ((0.0f32, Vec3::ZERO), false);
        let (mut lift, mut out, mut walls) = (0.0f32, Vec3::ZERO, 0.0f32);
        for local in body_points(h) {
            let p = car.point(local);
            // (a motorbike's rider takes a landing better than a wall)
            let mut softer = 1.0;
            let (normal, rub) = match self.probe(p, car.pos) {
                Probe::Free => continue,
                Probe::Ground(floor) => {
                    lift = lift.max(floor - p.y);
                    softer = if h.two_wheels { 0.5 } else { 1.0 };
                    (self.floor_normal(p, floor), 0.5)
                }
                Probe::Wall => {
                    let normal = self.wall_normal(p, car.pos);
                    out += normal;
                    walls += 1.0;
                    (normal, 0.25)
                }
            };
            touching = true;
            let v = car.velocity_at(p);
            let into = -v.dot(normal);
            if into <= 0.0 {
                continue;
            }
            let bounce = if into > 2.0 { 0.25 } else { 0.0 };
            let hit = (1.0 + bounce) * into / car.give(p, normal);
            if into * softer > hardest.0 {
                hardest = (into * softer, local);
            }
            car.push(p, normal * hit);
            let v = car.velocity_at(p);
            let sliding = v - normal * v.dot(normal);
            let fast = sliding.length();
            if fast > 1e-3 {
                let dir = sliding / fast;
                car.push(p, -dir * (fast / car.give(p, dir)).min(hit * rub));
            }
        }
        car.pos.y += lift * 0.3;
        if walls > 0.0 {
            car.pos += out.normalize_or_zero() * 0.03;
        }

        // Rolling over, as in GTA V: the steering rocks a car that is not on its wheels
        car.air_time = if grounded == 0 { car.air_time + STEP } else { 0.0 };
        if !car.wreck && !h.two_wheels && car.driver().is_some() && (grounded == 0 || up.y < 0.35) {
            let strength = if touching { 34.0 } else { 7.0 };
            let rolling = car.spin.dot(forward);
            if c.steer != 0.0 && rolling * c.steer.signum() < 3.5 {
                car.spin += forward * c.steer * strength * STEP;
            }
            let left = car.rot * Vec3::X;
            if c.lean != 0.0 && car.air_time > 0.25 && car.spin.dot(left) * c.lean.signum() < 2.5 {
                car.spin += left * c.lean * 5.0 * STEP;
            }
        }

        car.pos += car.vel * STEP;
        car.rot = (Quat::from_scaled_axis(car.spin * STEP) * car.rot).normalize();
        hardest
    }

    /// Keep one car's points out of another. Gives how hard they hit, and where on each
    fn bump_cars(a: &mut Car, b: &mut Car) -> (f32, [Vec3; 2]) {
        let mut hardest = (0.0f32, [Vec3::ZERO; 2]);
        let h = b.handling();
        if a.pos.distance(b.pos) > 5.0 {
            return hardest;
        }
        for local in body_points(a.handling()) {
            let p = a.point(local);
            let q = b.local(p);
            let over_cabin = q.z > h.roof_back - 0.5 && q.z < h.roof_front + 0.5;
            let top = if over_cabin { h.roof } else { h.deck };
            // how deep it is, from each side
            let (x, z) = (h.side - q.x.abs(), (q.z - h.back).min(h.front - q.z));
            let y = (top - q.y).min(q.y - h.bottom);
            if x <= 0.0 || y <= 0.0 || z <= 0.0 {
                continue;
            }
            let (depth, way) = if y < x && y < z {
                (y, Vec3::Y * if top - q.y < q.y - h.bottom { 1.0 } else { -1.0 })
            } else if x < z {
                (x, Vec3::X * q.x.signum())
            } else {
                (z, Vec3::Z * if q.z - h.back < h.front - q.z { -1.0 } else { 1.0 })
            };
            let normal = b.rot * way;
            a.pos += normal * depth * 0.1;
            b.pos -= normal * depth * 0.1;
            let into = -(a.velocity_at(p) - b.velocity_at(p)).dot(normal);
            if into > 0.0 {
                let hit = 1.2 * into / (a.give(p, normal) + b.give(p, normal));
                a.push(p, normal * hit);
                b.push(p, -normal * hit);
                if into > hardest.0 {
                    hardest = (into, [local, q]);
                }
            }
        }
        hardest
    }

    /// Move all cars on by a tick, and what comes of it
    pub fn update_cars(&mut self) {
        for blast in &mut self.blasts {
            blast.1 += TICK;
        }
        self.blasts.retain(|b| b.1 < BLAST_TIME);
        for tracer in &mut self.tracers {
            tracer.2 += TICK;
        }
        self.tracers.retain(|t| t.2 < crate::guns::TRACER_TIME);

        let (data, map) = (self.data.clone(), self.map.clone());
        let mut cars = std::mem::take(&mut self.cars);
        for car in &mut cars {
            car.controls = match car.driver() {
                // (it waits for them to sit down)
                Some(i) if !car.wreck && self.players[i].entry.is_some() => {
                    Controls { handbrake: true, ..Default::default() }
                }
                Some(i) if !car.wreck => {
                    let c = self.players[i].controls(car.handling().two_wheels);
                    Controls { steady: c.steady && self.may_use(i), ..c }
                }
                _ => Controls::default(),
            };
        }
        let mut hits = vec![(0.0f32, Vec3::ZERO); cars.len()];
        let worse = |hit: &mut (f32, Vec3), new: (f32, Vec3)| {
            if new.0 > hit.0 {
                *hit = new;
            }
        };
        let mut fences = std::mem::take(&mut self.fences);
        let mut broke = None;
        for _ in 0..STEPS {
            fence::step(&mut fences);
            for (car, hit) in cars.iter_mut().zip(&mut hits) {
                worse(hit, self.step_car(car, &data.cars[car.kind]));
                if let Some(at) = fence::push(&mut fences, &map.fences, car) {
                    broke = Some(at);
                }
            }
            for i in 1..cars.len() {
                let (before, rest) = cars.split_at_mut(i);
                for (j, other) in before.iter_mut().enumerate() {
                    let (hit, [mine, theirs]) = Self::bump_cars(&mut rest[0], other);
                    worse(&mut hits[i], (hit, mine));
                    worse(&mut hits[j], (hit, theirs));
                    let (hit, [theirs, mine]) = Self::bump_cars(other, &mut rest[0]);
                    worse(&mut hits[i], (hit, mine));
                    worse(&mut hits[j], (hit, theirs));
                }
            }
        }
        self.fences = fences;
        if let Some(at) = broke {
            let at = in_units(at);
            self.sounds.push((Sound::Crash, [at.0, at.1, at.2]));
        }
        self.move_flaps(&mut cars);
        let mut exploding = Vec::new();
        let mut thrown_off = Vec::new();
        for (car, hit) in cars.iter_mut().zip(hits) {
            car.age += TICK;
            car.quiet -= TICK;
            if hit.0 > 3.5 && car.quiet <= 0.0 {
                car.quiet = 0.4;
                car.dent(hit.0, hit.1);
                if !car.wreck {
                    let harm = (hit.0 - HARMLESS) * CRASH_HARM * car.handling().frail;
                    car.health = (car.health - harm).max(0.0);
                }
                if car.handling().two_wheels && hit.0 > THROWN_OFF {
                    thrown_off.extend(car.seats.iter().flatten().map(|&i| (i, hit.0)));
                }
                let at = in_units(car.pos);
                self.sounds.push((Sound::Crash, [at.0, at.1, at.2]));
            }
            if std::mem::take(&mut car.looped) {
                thrown_off.extend(car.seats.iter().flatten().map(|&i| (i, FALLS_OFF)));
            }
            if car.wreck {
                continue;
            }
            let over = car.up().y < -0.3 && !car.handling().two_wheels;
            car.flipped = if over { car.flipped + TICK } else { 0.0 };
            if car.on_fire() {
                car.fuse.get_or_insert(BURN_TIME);
            }
            if let Some(fuse) = &mut car.fuse {
                *fuse -= TICK;
            }
            if car.flipped >= FUSE || car.fuse.is_some_and(|fuse| fuse <= 0.0) {
                exploding.push(car.id);
            }
        }
        self.cars = cars;

        for (player, hit) in thrown_off {
            self.throw_off(player, hit);
        }
        self.fire_guns();
        self.fly_rockets();
        self.move_drops();
        self.grow_viruses();
        for id in exploding {
            self.explode(id);
        }
        for i in 0..PLAYERS {
            self.go_through_door(i);
            self.carry(i);
            self.bump_player(i);
        }
    }

    /// Somebody's motorbike hit something, and they did not stop with it
    fn throw_off(&mut self, index: usize, hit: f32) {
        let p = &self.players[index];
        let Some(car) = self.car_of(p).filter(|_| p.entry.is_none()) else { return };
        let way = (car.forward() * Vec3::new(1.0, 0.0, 1.0)).normalize_or(Vec3::Z);
        let vel = way * (hit * 0.5).min(9.0) + Vec3::Y * (2.0 + hit * 0.12).min(5.0);
        let (yaw, from) = (p.yaw, in_units(car.pos));
        self.leave_car(index, true);
        let (down, yaw) = Self::thrown(vel, yaw);
        self.knock_over(index, down, yaw);
        self.hurt(index, Self::harm(hit * 0.75), (from.0, from.2));
    }

    /// Blow a car up, with everybody in it and around it
    pub fn explode(&mut self, id: u32) {
        let Some(at) = self.car_index(id) else { return };
        let middle = self.cars[at].pos;
        let riders = self.cars[at].seats;
        let from = in_units(middle);
        self.sounds.push((Sound::Boom, [from.0, from.1, from.2]));
        self.blasts.push((middle, 0.0));
        let car = &mut self.cars[at];
        car.wreck = true;
        car.health = 0.0;
        car.fuse = None;
        car.age = 0.0;
        car.flipped = 0.0;
        car.revs = 0.0;
        car.burning = false;
        car.dents = car.dents.map(|d| d.max(0.7));
        car.open = [0.8, 0.7, 1.0, 0.9];
        car.vel += Vec3::Y * 6.5;
        car.spin += car.rot * Vec3::new(1.2, 0.5, 2.0);
        for (i, other) in self.cars.iter_mut().enumerate() {
            let away = other.pos - middle;
            if i != at && !other.wreck && away.length() < SPREADS {
                other.fuse = Some(other.fuse.map_or(0.5, |fuse| fuse.min(0.5)));
                other.vel += away.normalize_or(Vec3::Y) * 3.0 + Vec3::Y * 2.0;
            }
        }

        let map = self.map.clone();
        fence::blow_down(&mut self.fences, &map.fences, middle, SPREADS);

        self.blast_enemies(middle, DEADLY, HARMFUL);

        for i in 0..PLAYERS {
            let inside = riders.contains(&Some(i));
            if !self.players[i].is_playing() || self.players[i].hearts <= 0 {
                continue;
            }
            let p = &self.players[i];
            let distance = in_metres(p.px, p.py, p.pz).distance(middle);
            if inside {
                self.leave_car(i, true);
            }
            if inside || distance < DEADLY {
                self.hurt(i, MAX_HEARTS, (from.0, from.2));
            } else if distance < HARMFUL {
                self.hurt(i, 2, (from.0, from.2));
            }
        }
    }

    /* People and cars */

    pub fn car_index(&self, id: u32) -> Option<usize> {
        self.cars.iter().position(|car| car.id == id)
    }

    /// The car a player is in
    pub fn car_of(&self, p: &Player) -> Option<&Car> {
        p.car.and_then(|id| self.car_index(id)).map(|i| &self.cars[i])
    }

    /// The nearest car within reach of somebody on foot, wrecks aside
    fn car_by(&self, p: &Player) -> Option<&Car> {
        if p.car.is_some() || p.noclip || p.hearts <= 0 {
            return None;
        }
        let at = in_metres(p.px, p.py, p.pz) + Vec3::Y * 0.5;
        self.cars
            .iter()
            .filter(|car| !car.wreck && (car.pos.y - at.y).abs() < 1.5)
            .map(|car| (car.distance(at), car))
            .filter(|(distance, _)| *distance < REACH)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, car)| car)
    }

    /// In a car or next to one, where a gamepad's Triangle is for its doors
    pub fn at_car(&self, p: &Player) -> bool {
        p.car.is_some() || self.car_by(p).is_some()
    }

    /// The car a player could get into now, if it is the right way up and slow enough
    pub fn can_enter(&self, p: &Player) -> Option<&Car> {
        self.car_by(p).filter(|car| {
            // (a motorbike that lies there is picked up)
            let stands = car.up().y > if car.handling().two_wheels { -1.1 } else { 0.2 };
            p.on_feet() && stands && car.vel.length() < 5.0 && car.free_seat().is_some()
        })
    }

    /// Get in or out. The first in drives, and others are passengers
    pub fn use_car(&mut self, index: usize) {
        let p = &self.players[index];
        if p.entry.is_some() {
            return;
        }
        let start = Entry { leaving: p.car.is_some(), time: 0, from: [p.px, p.py, p.pz], yaw: p.yaw };
        if let Some(car) = self.car_of(p) {
            // (out of a moving car, or one on its roof, there is no time for it)
            if car.vel.length() > 4.0 || car.up().y < 0.5 {
                self.leave_car(index, false);
            } else {
                self.players[index].entry = Some(start);
            }
        } else if let Some((id, seat)) = self.can_enter(p).and_then(|car| Some((car.id, car.free_seat()?))) {
            let at = self.car_index(id).unwrap();
            self.cars[at].seats[seat] = Some(index);
            self.players[index].sit(id);
            self.players[index].entry = Some(start);
            self.carry(index);
        }
    }

    /// Get on with getting in or out
    fn go_through_door(&mut self, index: usize) {
        let Some(entry) = &mut self.players[index].entry else { return };
        entry.time += DT;
        if entry.leaving && entry.time >= LEAVE {
            self.players[index].entry = None;
            self.leave_car(index, false);
        } else if !entry.leaving && entry.time >= ENTER {
            self.players[index].entry = None;
        }
    }

    /// Open and shut doors, and let those of a battered car swing
    fn move_flaps(&self, cars: &mut [Car]) {
        for car in cars.iter_mut().filter(|car| !car.wreck) {
            let mut wanted = [0.0f32; 4];
            for (seat, player) in car.seats.iter().enumerate() {
                let Some(entry) = player.and_then(|i| self.players[i].entry) else { continue };
                if entry.leaving || (10..SEATED - 4).contains(&entry.time) {
                    wanted[seat % 2] = 1.0;
                }
            }
            // (the further open the faster it goes)
            let swing = 0.06 * (car.age * 11.0).sin() * (car.speed().abs() / 10.0).min(1.0);
            let dents = car.dents;
            let loose = |part: f32, most: f32| ((part - 0.35) * 1.5).clamp(0.0, 1.0) * most;
            let ajar = [
                loose(dents[2], 0.22),
                loose(dents[6], 0.22),
                loose(dents[4].max(dents[3]).max(dents[5]), 0.6),
                loose(dents[0].max(dents[1]).max(dents[7]), 0.5),
            ];
            for k in 0..4 {
                let wanted = wanted[k].max(if ajar[k] > 0.0 { ajar[k] + swing } else { 0.0 });
                car.open[k] = approach(car.open[k], wanted, TICK * 3.2);
            }
        }
    }

    /// Where somebody getting in or out is, and how they look
    pub fn entry_place(&self, index: usize) -> Option<EntryPlace> {
        let p = &self.players[index];
        let (entry, car) = (p.entry?, self.car_of(p)?);
        let seat = car.seats.iter().position(|&s| s == Some(index))?;
        let side = if seat % 2 == 0 { 1.0 } else { -1.0 };
        let h = car.handling();
        let in_seat = car.point(car.seat(seat)) - Vec3::Y * HIPS;
        let door = car.point(Vec3::new(side * (h.side + 0.4), 0.0, -0.05));
        let door = door.with_y(self.car_floor(door, door.y + 0.6).unwrap_or(door.y - 0.38));
        let heading = yaw_of(car.forward());
        // (into the car, sideways)
        let facing = yaw_of(car.rot * Vec3::X * -side);
        let between = |a: i32, b: i32, t: f32| {
            let way = ((b - a + 2048) & 4095) - 2048;
            (a + (way as f32 * t) as i32) & 4095
        };
        let part = |start: i32, end: i32| crate::math::ramp(entry.time, start, end);
        let [x, y, z] = entry.from;
        let from = in_metres(x, y, z);
        Some(if entry.leaving {
            let out = part(10, LEAVE - 2);
            let t = out as f32 / 256.0;
            let at = in_seat.lerp(door, t);
            EntryPlace {
                at,
                yaw: between(heading, (facing + 2048) & 4095, t * 0.5),
                sit: 256 - out,
                walking: false,
            }
        } else if entry.time < WALK_UP {
            let t = part(0, WALK_UP) as f32 / 256.0;
            let walking = from.distance(door) > 0.25;
            EntryPlace { at: from.lerp(door, t), yaw: between(entry.yaw, facing, t), sit: 0, walking }
        } else {
            let sit = part(WALK_UP, SEATED);
            let t = sit as f32 / 256.0;
            EntryPlace { at: door.lerp(in_seat, t), yaw: between(facing, heading, t), sit, walking: false }
        })
    }

    /// Take a player out of their seat, leaving them where they are
    pub fn unseat(&mut self, index: usize) {
        self.players[index].car = None;
        self.players[index].entry = None;
        for seat in self.cars.iter_mut().flat_map(|car| &mut car.seats) {
            if *seat == Some(index) {
                *seat = None;
            }
        }
    }

    /// Put a player next to their car, on their own side if there is room there.
    /// Unless they have to get out, they stay in when there is none at all
    pub fn leave_car(&mut self, index: usize, must: bool) {
        let Some(car) = self.car_of(&self.players[index]) else { return };
        let driver = car.driver() == Some(index);
        let level = self.map.height_unit as f32 / UNITS;
        let base = ((car.pos.y - 0.3) / level).round() as i32;
        let ahead = (car.forward() * Vec3::new(1.0, 0.0, 1.0)).normalize_or(Vec3::Z);
        let left = Vec3::Y.cross(ahead);
        let side = if driver { 1.0 } else { -1.0 };
        let h = car.handling();
        let gap = h.side + 0.45;
        let spots = [
            left * gap * side,
            left * gap * side - ahead * 1.2,
            -left * gap * side,
            -left * gap * side - ahead * 1.2,
            ahead * (h.back - 0.5),
            ahead * (h.front + 0.5),
        ];
        let spot = spots.into_iter().find_map(|to| {
            let (x, _, z) = in_units(car.pos + to);
            let clear = self.cars.iter().all(|c| c.distance(car.pos + to) > 0.2);
            let (cx, cy, cz) = in_units(car.pos);
            (clear && self.can_walk((cx, cz), (x, z), base, cy)).then(|| (x, z, self.floor_from(x, z, base)))
        });
        if let Some(spot) = spot {
            self.unseat(index);
            self.stand(index, spot);
        } else if must {
            let (x, _, z) = in_units(car.pos);
            let floor = self.floor_from(x, z, base);
            self.unseat(index);
            if self.can_step(x, z, base) {
                self.stand(index, (x, z, floor));
            } else {
                let safe = self.players[index].safe;
                self.stand(index, safe);
            }
        }
    }

    /// Keep somebody in a car where the car is, with the camera behind it
    fn carry(&mut self, index: usize) {
        let Some(car) = self.car_of(&self.players[index]) else { return };
        let mut p = self.players[index].clone();
        let (x, y, z) = in_units(car.pos - Vec3::Y * 0.3);
        (p.px, p.py, p.pz) = (x, y, z);
        let floor = self.floor_from(x, z, (-y).div_euclid(self.map.height_unit));
        if self.can_step(x, z, p.height) && floor != BLOCKED {
            p.height = floor;
            p.safe = (x, z, floor);
        }
        let ahead = car.forward() * Vec3::new(1.0, 0.0, 1.0);
        let drift = car.vel * Vec3::new(1.0, 0.0, 1.0);
        let fast = drift.length();
        let mut look = p.cam_goal;
        if ahead.length() > 0.3 {
            let before = p.yaw;
            p.yaw = yaw_of(ahead);
            // (in there one turns with it)
            if p.in_first() {
                p.cam_yaw = (p.cam_yaw + p.yaw - before) & 4095;
            }
            // (half towards where it is really going, in a slide)
            let slide = if car.speed() > 4.0 { drift / fast } else { ahead.normalize() };
            look = yaw_of(ahead.normalize() + slide * 0.6);
        }
        p.cam_goal = look;
        // (first person is from the bonnet, as their windows are painted on)
        let h = car.handling();
        let eyes = if h.two_wheels {
            Vec3::new(0.0, 1.25, 0.15)
        } else {
            Vec3::new(0.0, h.deck + 0.3, h.front * 0.45)
        };
        let (x, y, z) = in_units(car.point(eyes));
        let nose = (car.forward().y.clamp(-1.0, 1.0).asin() * 4096.0 / std::f32::consts::TAU) as i32;
        self.chase_camera(&mut p, fast, self.turned[index], [x, y, z], nose);
        self.players[index] = p;
    }

    /// Somebody at "at" touches a car: how fast it comes at them, and the ways out,
    /// the shortest first
    pub fn touched(car: &Car, at: Vec3) -> Option<(f32, [Vec3; 2])> {
        let q = car.local(at);
        let h = car.handling();
        let margin = 0.25;
        let (x, z) = (h.side + margin - q.x.abs(), (q.z - h.back).min(h.front - q.z) + margin);
        if x <= 0.0 || z <= 0.0 || q.y < h.bottom - 0.7 || q.y > h.roof + 0.3 {
            return None;
        }
        let sideways = car.rot * Vec3::X * q.x.signum() * x;
        let endways = car.rot * Vec3::Z * if q.z > 0.0 { z } else { -z };
        let ways = if x < z { [sideways, endways] } else { [endways, sideways] };
        Some((car.velocity_at(at).dot(ways[0].normalize_or_zero()), ways))
    }

    /// How many hearts being hit at a speed costs
    pub fn harm(speed: f32) -> i32 {
        match speed {
            s if s > DEADLY_SPEED => MAX_HEARTS,
            s if s > 10.0 => 3,
            s if s > 7.0 => 2,
            _ => 1,
        }
    }

    /// Send somebody flying, who faces "yaw". Gives that, and the way they face then:
    /// straight along or against the throw
    pub fn thrown(vel: Vec3, yaw: i32) -> (Down, i32) {
        let along = yaw_of(vel);
        let behind = ((along - yaw + 1024) & 4095) < 2048;
        let speed = vel.with_y(0.0).length();
        // the legs go first, so that the head comes back over the bonnet
        let turns = 1024 + if speed > 8.0 { 4096 } else { 0 };
        let length = ((vel.y * 2.0 / 9.8 * 60.0) as i32 + 16).clamp(30, 90);
        let down = Down {
            stage: DownStage::Thrown,
            time: 0,
            vel,
            turn: if behind { turns } else { -turns },
            length,
            under: 0,
            dive: None,
        };
        (down, if behind { along } else { (along + 2048) & 4095 })
    }

    /// How a car at a speed throws whoever it hits
    pub fn throw(car: &Car, at: Vec3, speed: f32) -> Vec3 {
        let way = car.velocity_at(at).with_y(0.0).normalize_or(car.forward());
        // (at a higher speed they go up, and it passes underneath)
        let on = if speed > 9.0 { 0.6 } else { 0.95 };
        let aside = car.rot * Vec3::X * car.local(at).x * 0.15 * speed;
        way * speed * on + aside.with_y(0.0) + Vec3::Y * (1.5 + 0.24 * speed).min(7.0)
    }

    /// Whatever a car does to somebody who is down already: they roll over it, or it
    /// stands on them. True each time that costs a heart
    pub fn car_on_top(&self, down: &mut Down, at: Vec3, y: &mut i32) -> bool {
        let mut on_top = false;
        for car in &self.cars {
            let (q, h) = (car.local(at), car.handling());
            let inside = q.x.abs() < h.side && q.z > h.back && q.z < h.front;
            if !inside || q.y > h.roof + 0.4 || q.y < h.bottom - 1.0 {
                continue;
            }
            if down.stage != DownStage::Thrown {
                on_top |= car.up().y > 0.0 || car.wreck || q.y > h.bottom - 0.5;
            } else if down.turn.abs() > 2048 && car.vel.length() > 4.0 {
                let roof = q.z > h.roof_back - 0.4 && q.z < h.roof_front + 0.6;
                let top = car.point(q.with_y(if roof { h.roof } else { h.deck })).y;
                *y = (*y).min(-(top * UNITS) as i32);
                down.vel.y = down.vel.y.max(1.0);
            }
        }
        if !on_top {
            down.under = 0;
            return false;
        }
        if down.stage == DownStage::Rising {
            (down.stage, down.time) = (DownStage::Lying, 0);
        }
        down.under += DT;
        let squeezed = down.under >= SQUEEZE;
        if squeezed {
            down.under = DT;
        }
        squeezed
    }

    /// Keep a player on foot out of the cars, and run them over if they are fast
    fn bump_player(&mut self, index: usize) {
        let p = &mut self.players[index];
        p.safe_time = (p.safe_time - DT).max(0);
        if !p.is_playing() || p.noclip || p.car.is_some() {
            return;
        }
        let at = in_metres(p.px, p.py, p.pz) + Vec3::Y * 0.5;
        // (who dives against one is stopped, or knocked over by it)
        let flies = |down: &Down| down.dive.is_some() && down.stage == DownStage::Thrown;
        if let Some(mut down) = p.down.filter(|down| !flies(down)) {
            let mut y = p.py;
            let squeezed = self.car_on_top(&mut down, at, &mut y);
            let p = &mut self.players[index];
            (p.down, p.py) = (Some(down), y);
            if squeezed && p.hearts > 0 {
                let from = (p.px, p.pz);
                self.hurt(index, 1, from);
            }
            return;
        }
        if p.hearts <= 0 {
            return;
        }
        for i in 0..self.cars.len() {
            let p = &self.players[index];
            let at = in_metres(p.px, p.py, p.pz) + Vec3::Y * 0.5;
            let car = &self.cars[i];
            let Some((hit, ways)) = Self::touched(car, at) else { continue };
            let (from, height) = (in_units(car.pos), p.height);
            if hit > KNOCKS_OVER && p.safe_time == 0 {
                let (down, yaw) = Self::thrown(Self::throw(car, at, hit), p.yaw);
                self.cars[i].vel *= 0.95;
                self.knock_over(index, down, yaw);
                self.hurt(index, Self::harm(hit), (from.0, from.2));
                return;
            }
            let (px, pz, py) = (p.px, p.pz, p.py);
            for way in ways {
                let (x, _, z) = in_units(at + way);
                if self.can_walk((px, pz), (x, z), height, py) {
                    let floor = self.floor_from(x, z, height);
                    self.players[index].move_to(x, z, floor);
                    break;
                }
            }
        }
    }

    /// Put a new car in front of a player, or wherever there is room around them
    pub fn spawn_car(&mut self, index: usize, kind: usize) -> Result<(), String> {
        let p = &self.players[index];
        let middle = in_metres(p.px, 0, p.pz);
        let level = self.map.height_unit as f32 / UNITS;
        let floor = p.height as f32 * level;
        let facing = -(p.yaw as f32) * std::f32::consts::TAU / 4096.0;
        let model = &self.data.cars[kind];
        let stand = HANDLING[kind].wheel_radius - model.hubs[0].y + MASS_AT.y;
        let mut place = None;
        'search: for distance in [3.5, 4.5, 6.0, 8.0] {
            for turn in [0.0, 0.8, -0.8, 1.6, -1.6, 2.4, -2.4, 3.1] {
                let way = Quat::from_rotation_y(facing + turn) * Vec3::Z;
                for heading in [1.57, 0.0] {
                    let heading = facing + turn + heading;
                    let at = middle + way * distance;
                    let Some(ground) = self.car_floor(at.with_y(floor + 0.3), floor + 0.6) else { continue };
                    let car = Car::new(0, kind, at.with_y(ground + stand + 0.03), heading);
                    let free = body_points(car.handling()).all(|q| {
                        let q = car.point(q);
                        matches!(self.probe(q, car.pos), Probe::Free)
                            && self.car_floor(q, ground + 0.4).is_some_and(|f| (f - ground).abs() < 0.4)
                    });
                    let alone = self.cars.iter().all(|c| c.pos.distance(car.pos) > 4.7)
                        && self
                            .players
                            .iter()
                            .all(|p| !p.is_playing() || car.distance(in_metres(p.px, p.py, p.pz)) > 0.4);
                    if free && alone && !self.fence_in(&car) {
                        place = Some(car);
                        break 'search;
                    }
                }
            }
        }
        let mut car = place.ok_or("No room for a car here")?;
        if self.cars.len() >= MAX_CARS {
            // the oldest empty one makes way
            let old = self.cars.iter().position(|c| c.seats == [None; SEATS]).ok_or("Too many cars")?;
            self.cars.remove(old);
        }
        self.next_car += 1;
        car.id = self.next_car;
        self.cars.push(car);
        Ok(())
    }

    /// Give the car a player is in another colour, or None for its own
    pub fn respray(&mut self, index: usize, colour: Option<u32>) -> Result<(), String> {
        let id = self.players[index].car.ok_or("You are not in a vehicle")?;
        let at = self.car_index(id).ok_or("You are not in a vehicle")?;
        if self.cars[at].wreck {
            return Err("There is nothing left to paint".into());
        }
        self.cars[at].colour = colour;
        Ok(())
    }

    /// Turn the car a player is in upside down
    pub fn flip_car(&mut self, index: usize) -> Result<(), String> {
        let id = self.players[index].car.ok_or("You are not in a car")?;
        let at = self.car_index(id).ok_or("You are not in a car")?;
        let car = &mut self.cars[at];
        if car.up().y < -0.3 {
            return Err("It is upside down already".into());
        }
        let heading = yaw_of(car.forward()) as f32 * std::f32::consts::TAU / 4096.0;
        car.rot = Quat::from_rotation_y(-heading) * Quat::from_rotation_z(std::f32::consts::PI);
        // (the roof needs more room than the wheels did)
        car.pos.y += 0.85;
        car.spin = Vec3::ZERO;
        Ok(())
    }

    /// Whether the gate should open by itself for somebody driving up to it, and
    /// whether a car is in its way
    pub fn cars_at_gate(&self) -> (bool, bool) {
        let m = &self.map;
        let near = |car: &&Car, reach: i32| {
            let (x, _, z) = in_units(car.pos);
            x > m.gate_x0 - reach
                && x < m.gate_x1 + reach
                && z > m.gate_z0 - reach / 2
                && z < m.gate_z1 + reach / 2
        };
        let driven = self.cars.iter().filter(|c| c.driver().is_some() && !c.wreck);
        (driven.clone().any(|c| near(&c, 1400)), self.cars.iter().any(|c| near(&c, 620)))
    }
}

/// Seconds an explosion lasts
pub const BLAST_TIME: f32 = 2.4;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::GameData;
    use std::sync::Arc;

    const LANE_X: i32 = -18000;
    const SLOPE: (i32, i32) = (-9488, 4220);

    fn hold(g: &mut Game, ticks: i32, held: [u32; 2]) {
        for _ in 0..ticks {
            g.tick(held);
        }
    }

    fn press(g: &mut Game, pad: usize, buttons: u32) {
        let mut held = [0; 2];
        held[pad] = buttons;
        g.tick(held);
        g.tick([0; 2]);
    }

    /// Press the button for a door, and wait for them to get in or out
    fn door(g: &mut Game, pad: usize, button: u32) {
        press(g, pad, button);
        hold(g, 45, [0; 2]);
    }

    /// Player 1 on foot, next to a car on the open ground in the north
    fn beside_a_car() -> Game {
        let mut g = Game::new(GameData::shared());
        press(&mut g, 0, CROSS);
        // the widest lane without trees: one grid square is 92 units
        let clear = |z: i32, half: i32| {
            let ahead = LANE_X - 1200..LANE_X + 17000;
            let across = move || (-half..=half).step_by(60);
            ahead.step_by(80).all(|x| {
                let side = if x < LANE_X + 9000 { half } else { 500 };
                across().all(|dz| dz.abs() > side || g.floor_from(x, z + dz, 0) == 0)
            })
        };
        let widest = [3000, 2400, 1800, 1400].into_iter();
        let lane = widest.flat_map(|half| (-16000..-4500).step_by(100).map(move |z| (z, half)));
        let (lane, _) = lane.into_iter().find(|&(z, half)| clear(z, half)).expect("a clear lane");
        g.stand(0, (LANE_X, lane, 0));
        g.spawn_car(0, 0).unwrap();
        assert!(g.can_enter(&g.players[0]).is_none(), "too far away");
        // facing along the field
        let car = &mut g.cars[0];
        car.rot = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let at = car.point(Vec3::new(RENAULT.side + 0.5, 0.0, 0.0));
        let (x, _, z) = in_units(at);
        g.stand(0, (x, z, 0));
        hold(&mut g, 20, [0; 2]);
        g
    }

    fn driving() -> Game {
        let mut g = beside_a_car();
        door(&mut g, 0, DOOR);
        assert_eq!(g.cars[0].driver(), Some(0));
        g
    }

    /// Player 2 too, on foot by the car
    fn with_player_2(g: &mut Game) {
        press(g, 1, START);
        press(g, 1, CROSS);
        press(g, 1, CROSS);
        let (x, _, z) = in_units(g.cars[0].point(Vec3::new(-RENAULT.side - 0.5, 0.0, 0.0)));
        g.stand(1, (x, z, 0));
    }

    fn turn_over(g: &mut Game) {
        let car = &mut g.cars[0];
        car.rot = Quat::from_rotation_z(std::f32::consts::PI);
        car.pos.y = 1.2;
    }

    #[test]
    fn rests_on_its_wheels() {
        let mut g = beside_a_car();
        let before = g.cars[0].pos;
        hold(&mut g, 90, [0; 2]);
        let car = &g.cars[0];
        assert!(car.pos.distance(before) < 0.02, "crept {before} {}", car.pos);
        assert!(car.up().y > 0.999 && car.vel.length() < 0.05);
        for (wheel, hub) in car.wheels.iter().zip(&g.data.cars[0].hubs) {
            let bottom = car.point(*hub + Vec3::Y * (wheel.offset - RENAULT.wheel_radius)).y;
            assert!(bottom.abs() < 0.03, "a wheel is {bottom} off the ground");
        }
    }

    #[test]
    fn speeds_up_brakes_and_reverses() {
        let mut g = driving();
        let mut speeds = Vec::new();
        for _ in 0..6 {
            hold(&mut g, 30, [UP, 0]);
            speeds.push(g.cars[0].speed());
        }
        println!("speeds each second {speeds:?}");
        assert!((4.0..8.0).contains(&speeds[0]) && (24.0..36.0).contains(&speeds[5]), "{speeds:?}");
        assert!(speeds.windows(2).all(|s| s[1] > s[0]) && g.cars[0].gear >= 2);
        let (before, mut ticks) = (g.cars[0].speed(), 0);
        while g.cars[0].speed() > 0.5 && ticks < 200 {
            g.tick([DOWN, 0]);
            ticks += 1;
        }
        println!("from {before} to rest in {ticks} ticks");
        assert!((45..110).contains(&ticks), "{ticks}");
        hold(&mut g, 60, [DOWN, 0]);
        assert!((-9.5..-4.0).contains(&g.cars[0].speed()), "{}", g.cars[0].speed());
        // and it rolls to a stop by itself
        hold(&mut g, 300, [0; 2]);
        assert!(g.cars[0].speed().abs() < 0.3, "{}", g.cars[0].speed());
    }

    #[test]
    fn steers_without_falling_over() {
        for (button, way) in [(RIGHT, -1.0), (LEFT, 1.0)] {
            let mut g = driving();
            hold(&mut g, 75, [UP, 0]);
            let before = g.cars[0].forward();
            let mut level = 1.0f32;
            for _ in 0..25 {
                g.tick([UP | button, 0]);
                level = level.min(g.cars[0].up().y);
            }
            let turned = before.cross(g.cars[0].forward()).y.asin() * way;
            println!("turned {turned} in 25 ticks, up {level}, speed {}", g.cars[0].vel.length());
            assert!(turned > 0.3 && level > 0.97, "{turned} {level}");
        }
    }

    #[test]
    fn the_handbrake_slides_the_rear() {
        let slide = |buttons: u32| {
            let mut g = driving();
            hold(&mut g, 75, [UP, 0]);
            let mut most = 0.0f32;
            for _ in 0..25 {
                g.tick([RIGHT | buttons, 0]);
                let car = &g.cars[0];
                most = most.max((car.vel.dot(car.rot * Vec3::X) / car.vel.length().max(1.0)).abs());
            }
            most
        };
        let (with, without) = (slide(JUMP), slide(0));
        println!("sideways {with} with the handbrake, {without} without");
        assert!(with > 0.3 && with > 2.0 * without, "{with} {without}");
    }

    /// On the motocross bike after "ticks" of gas
    fn riding(ticks: i32) -> Game {
        let mut g = driving();
        g.cars[0].kind = 4;
        hold(&mut g, 10, [0; 2]);
        hold(&mut g, ticks, [UP, 0]);
        g
    }

    /// Steering for a second: how far the bike has turned, how far it has pointed
    /// away from where it goes at most, and its greatest lean
    fn bend(ticks: i32, buttons: u32) -> [f32; 3] {
        let mut g = riding(ticks);
        let (mut turned, mut slip, mut lean) = (0.0f32, 0.0f32, 0.0f32);
        let speed = g.cars[0].vel.length();
        for _ in 0..30 {
            let before = g.cars[0].forward().with_y(0.0);
            g.tick([buttons, 0]);
            let car = &g.cars[0];
            turned += before.angle_between(car.forward().with_y(0.0));
            slip = slip.max(car.vel.with_y(0.0).angle_between(car.forward().with_y(0.0)));
            lean = lean.max(car.lean().abs());
            assert!(car.driver().is_some() && car.up().y > 0.8, "fell over");
        }
        println!(
            "bike at {speed:.1}: turned {turned:.2}, slip {slip:.2}, lean {lean:.2}, now {:.1}",
            g.cars[0].vel.length()
        );
        [turned, slip, lean]
    }

    #[test]
    fn the_bike_turns_well() {
        // (it was 0.8, 0.5 and 0.4 with the grip of a car, and lay down for that)
        for (ticks, least) in [(30, 1.1), (60, 0.85), (90, 0.6)] {
            let [turned, slip, lean] = bend(ticks, UP | LEFT);
            assert!(turned > least && slip < 0.2 && lean > 0.1 && lean <= MOST_LEAN, "{ticks}");
        }
    }

    #[test]
    fn the_bike_goes_on_its_rear_wheel() {
        let nose = |g: &Game| g.cars[0].forward().y.asin();
        let riding = |ticks: i32| {
            let mut g = riding(ticks);
            (g.sv_cheats, g.players[0].steady) = (true, true);
            g
        };
        let mut g = riding(30);
        assert!(nose(&g).abs() < 0.1);
        hold(&mut g, 30, [UP | AIM, 0]);
        let before = g.cars[0].vel.length();
        for _ in 0..60 {
            g.tick([UP | AIM, 0]);
            let at = nose(&g);
            assert!((0.5..0.85).contains(&at) && g.cars[0].driver() == Some(0), "{at}");
        }
        println!("nose {} speed {before} to {}", nose(&g), g.cars[0].vel.length());
        assert!(g.cars[0].vel.length() > before);
        // it can be steered like that
        let way = g.cars[0].forward().with_y(0.0);
        hold(&mut g, 30, [UP | AIM | LEFT, 0]);
        let car = &g.cars[0];
        let turned = way.angle_between(car.forward().with_y(0.0));
        println!("nose {} turned {turned}", nose(&g));
        assert!(turned > 0.3 && nose(&g) > 0.4);
        // and comes down again, with its rider and unhurt
        let mut g = riding(20);
        hold(&mut g, 20, [UP | AIM, 0]);
        let (up, health) = (nose(&g), g.cars[0].health);
        // (the fork dips, and is out again after that)
        hold(&mut g, 45, [UP, 0]);
        let car = &g.cars[0];
        println!("nose from {up} to {}, health {health} to {}", nose(&g), car.health);
        assert!(up > 0.5 && nose(&g).abs() < 0.12 && car.driver() == Some(0) && car.health == health);
        // with the stick back and the gas, but that alone is the brake
        hold(&mut g, 30, [CROSS | DOWN | BACKWARD, 0]);
        assert!(nose(&g) > 0.5);
        hold(&mut g, 40, [DOWN | BACKWARD, 0]);
        assert!(nose(&g).abs() < 0.15);
        // not standing still, and never in a car
        let mut g = riding(0);
        hold(&mut g, 30, [AIM, 0]);
        assert!(nose(&g).abs() < 0.1);
        let mut g = driving();
        hold(&mut g, 60, [UP | AIM, 0]);
        assert!(nose(&g).abs() < 0.1);
    }

    /// How high over the floor the bike gets, at most, in rides from many places with
    /// some buttons held, and for how long it is in the air
    fn highest(which: Option<&Arc<crate::data::Map>>, buttons: u32) -> (f32, f32) {
        let (mut high, mut long) = (0.0f32, 0.0f32);
        for start in 0..16 {
            let mut g = driving();
            g.cars[0].kind = 4;
            (g.sv_cheats, g.players[0].steady) = (true, true);
            if let Some(map) = which {
                g.enter_map(1, map.clone());
                g.spawn_car(0, 4).unwrap();
                let id = g.cars[0].id;
                g.cars[0].seats[0] = Some(0);
                g.players[0].sit(id);
            }
            g.cars[0].rot = Quat::from_rotation_y(start as f32 * std::f32::consts::TAU / 16.0);
            hold(&mut g, 10, [0; 2]);
            for t in 0..240 {
                let steer = [0, LEFT, 0, RIGHT][(t / 20 + start) % 4];
                g.tick([buttons | steer, 0]);
                let car = &g.cars[0];
                if car.driver().is_none() {
                    break;
                }
                let floor = g.car_floor(car.pos, car.pos.y).unwrap_or(car.pos.y);
                // (the far side of a ditch is a ramp to jump from)
                if floor < -1.5 {
                    break;
                }
                high = high.max(car.pos.y - floor);
                long = long.max(car.air_time);
            }
        }
        (high, long)
    }

    #[test]
    fn the_rear_wheel_has_to_be_balanced() {
        let nose = |g: &Game| g.cars[0].forward().y.asin();
        // leaning back all the time ends on one's own back, but not soon
        let mut g = riding(30);
        let mut ticks = 0;
        while g.cars[0].driver().is_some() {
            g.tick([UP | AIM, 0]);
            // (slowly, for the field is only so long)
            g.cars[0].vel = g.cars[0].vel.clamp_length_max(6.0);
            ticks += 1;
            assert!(ticks < 360);
        }
        println!("fell off after {ticks} ticks, with {} hearts", g.players[0].hearts);
        assert!(ticks > 150 && g.players[0].down.is_some() && g.players[0].hearts > 0);
        // letting go in time puts the nose down again
        let mut g = riding(30);
        hold(&mut g, 15, [UP | AIM, 0]);
        let up = nose(&g);
        hold(&mut g, 60, [UP, 0]);
        println!("from {up} to {}", nose(&g));
        assert!(up > 0.4 && nose(&g).abs() < 0.2 && g.cars[0].driver() == Some(0));
        // and who does both as it is needed stays up there
        let mut g = riding(30);
        let (mut low, mut high) = (9.0f32, 0.0f32);
        for t in 0..180 {
            // (without looking: half a second of each)
            g.tick([if t % 30 < 15 { UP | AIM } else { UP }, 0]);
            g.cars[0].vel = g.cars[0].vel.clamp_length_max(8.0);
            assert!(g.cars[0].driver().is_some(), "fell off after {t}");
            if t > 40 {
                (low, high) = (low.min(nose(&g)), high.max(nose(&g)));
            }
        }
        println!("balanced between {low} and {high}");
        assert!(low > 0.25 && high < 1.1);
    }

    #[test]
    fn wheelies_stay_on_the_ground() {
        let city = Arc::new(crate::load::load_map(1).unwrap());
        for map in [None, Some(&city)] {
            for gas in [UP, UP | RUN] {
                let (without, with) = (highest(map, gas), highest(map, gas | AIM));
                println!("up to {without:?}, and on the rear wheel {with:?}");
                // (its middle is 0.9 higher like that)
                assert!(with.0 < without.0.max(2.0) + 1.3 && with.1 < without.1 + 0.8);
            }
        }
    }

    #[test]
    fn the_rear_wheel_does_not_hop() {
        for steady in [true, false] {
            let mut g = riding(30);
            (g.sv_cheats, g.players[0].steady) = (steady, steady);
            let hub = g.data.cars[4].hubs[2];
            let (mut low, mut high) = (9.0f32, 0.0f32);
            for t in 0..120 {
                g.tick([UP | AIM, 0]);
                g.cars[0].vel = g.cars[0].vel.clamp_length_max(12.0);
                let axle = g.cars[0].point(hub).y;
                if t > 20 {
                    (low, high) = (low.min(axle), high.max(axle));
                }
                assert!(g.cars[0].air_time == 0.0, "in the air after {t}");
            }
            println!("the rear axle stays between {low} and {high}");
            // (it was 0.5)
            assert!(high - low < 0.08);
        }
    }

    #[test]
    fn only_a_hard_crash_throws_the_rider_off() {
        for (speed, stays) in [(14.0, true), (25.0, false)] {
            let mut g = riding(5);
            let edge = g.map.grid_x0 as f32 / UNITS;
            let car = &mut g.cars[0];
            car.rot = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2);
            (car.pos.x, car.vel, car.spin) = (edge + 6.0, Vec3::X * -speed, Vec3::ZERO);
            let mut crash = false;
            for _ in 0..40 {
                g.tick([0; 2]);
                crash |= g.heard(Sound::Crash);
            }
            assert!(crash && g.cars[0].driver().is_some() == stays, "at {speed}");
        }
    }

    #[test]
    fn walls_stop_it() {
        // straight at the edge of the map
        let mut g = driving();
        let edge = g.map.grid_x0 as f32 / UNITS;
        g.cars[0].rot = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2);
        let mut crash = false;
        for _ in 0..240 {
            g.tick([UP, 0]);
            crash |= g.heard(Sound::Crash);
        }
        let car = &g.cars[0];
        assert!(crash && car.pos.x > edge && car.pos.y.abs() < 1.5, "{} {edge}", car.pos);
    }

    #[test]
    fn flipping_it_and_rolling_back() {
        let mut g = beside_a_car();
        assert!(g.flip_car(0).is_err());
        door(&mut g, 0, DOOR);
        hold(&mut g, 30, [UP, 0]);
        g.flip_car(0).unwrap();
        hold(&mut g, 15, [0; 2]);
        assert!(g.cars[0].up().y < -0.8 && g.flip_car(0).is_err());
        hold(&mut g, 50, [LEFT, 0]);
        hold(&mut g, 30, [0; 2]);
        assert!(g.cars[0].up().y > 0.9 && g.players[0].hearts == MAX_HEARTS);
    }

    #[test]
    fn rolls_back_over() {
        for button in [LEFT, RIGHT] {
            let mut g = driving();
            turn_over(&mut g);
            hold(&mut g, 10, [0; 2]);
            assert!(g.cars[0].up().y < -0.8);
            let mut ticks = 0;
            while g.cars[0].up().y < 0.9 && ticks < 80 {
                g.tick([button, 0]);
                ticks += 1;
            }
            println!("righted in {ticks} ticks");
            assert!(ticks < 75 && !g.cars[0].wreck);
            hold(&mut g, 60, [0; 2]);
            assert!(g.cars[0].up().y > 0.95 && g.cars[0].flipped == 0.0);
        }
    }

    #[test]
    fn explodes_upside_down_after_three_seconds() {
        let mut g = driving();
        with_player_2(&mut g);
        let (z, floor) = (g.players[0].pz, 0);
        g.stand(1, (LANE_X + 5000, z, floor));
        turn_over(&mut g);
        hold(&mut g, 85, [0; 2]);
        assert!(!g.cars[0].wreck && g.players[0].hearts == MAX_HEARTS);
        hold(&mut g, 10, [0; 2]);
        assert!(g.cars[0].wreck && g.blasts.len() == 1);
        assert!(g.players[0].hearts == 0 && g.players[0].car.is_none());
        assert_eq!(g.players[1].hearts, MAX_HEARTS, "far enough away");
        hold(&mut g, 200, [0; 2]);
        // they are back, and the wreck is still there
        assert!(g.cars.len() == 1 && g.players[0].hearts == MAX_HEARTS);
    }

    #[test]
    fn the_explosion_kills_passengers_and_those_nearby() {
        for inside in [true, false] {
            let mut g = driving();
            with_player_2(&mut g);
            if inside {
                door(&mut g, 1, TRIANGLE);
                assert_eq!(g.cars[0].seats[..2], [Some(0), Some(1)]);
            }
            turn_over(&mut g);
            hold(&mut g, 95, [0; 2]);
            assert!(g.cars[0].wreck);
            assert_eq!([g.players[0].hearts, g.players[1].hearts], [0, 0]);
        }
    }

    #[test]
    fn gets_in_and_out() {
        let mut g = beside_a_car();
        with_player_2(&mut g);
        // Triangle is for the door here, and Tab still for the items
        door(&mut g, 0, TRIANGLE);
        assert!(g.players[0].car.is_some() && !g.players[0].inventory);
        door(&mut g, 1, TRIANGLE);
        assert_eq!(g.cars[0].seats[..2], [Some(0), Some(1)]);
        hold(&mut g, 40, [UP, 0]);
        // (the passenger comes along)
        assert!(g.cars[0].speed() > 5.0);
        assert_eq!(g.players[1].px, g.players[0].px);
        hold(&mut g, 60, [DOWN, 0]);
        hold(&mut g, 250, [0, 0]);
        door(&mut g, 0, TRIANGLE);
        assert!(g.players[0].car.is_none() && !g.players[0].inventory && g.cars[0].driver().is_none());
        assert_eq!(g.cars[0].seats[1], Some(1));
        door(&mut g, 1, TRIANGLE);
        assert_eq!(g.cars[0].seats, [None; SEATS]);
        // away from it, Triangle opens the items as ever
        let z = g.players[0].pz;
        g.stand(0, (LANE_X + 9000, z, 0));
        press(&mut g, 0, TRIANGLE);
        assert!(g.players[0].inventory);
    }

    #[test]
    fn tab_opens_the_items_by_a_car() {
        let mut g = beside_a_car();
        press(&mut g, 0, ITEMS);
        assert!(g.players[0].inventory && g.players[0].car.is_none());
    }

    #[test]
    fn runs_people_over_and_does_not_let_them_through() {
        let mut g = driving();
        with_player_2(&mut g);
        let (x, _, z) = in_units(g.cars[0].point(Vec3::new(0.0, 0.0, 25.0)));
        g.stand(1, (x, z, 0));
        hold(&mut g, 120, [UP, 0]);
        assert!(g.players[1].hearts < MAX_HEARTS);
        // on foot, one cannot walk into it
        let mut g = beside_a_car();
        let way = yaw_of(g.cars[0].rot * -Vec3::X);
        g.players[0].face(way);
        hold(&mut g, 60, [UP, 0]);
        let p = &g.players[0];
        assert!(g.cars[0].distance(in_metres(p.px, p.py, p.pz)) > 0.15);
    }

    #[test]
    fn cars_do_not_go_through_each_other() {
        let mut g = driving();
        let mut other = g.cars[0].clone();
        other.id = 99;
        other.seats = [None; SEATS];
        other.pos = g.cars[0].point(Vec3::new(0.0, 0.0, 15.0) + MASS_AT);
        let before = other.pos;
        g.cars.push(other);
        hold(&mut g, 120, [UP, 0]);
        let apart = g.cars[1].pos - g.cars[0].pos;
        assert!(apart.length() > 1.4, "{apart}");
        assert!(g.cars[1].pos.distance(before) > 0.5, "it was not pushed");
    }

    #[test]
    fn the_gate_opens_for_a_car() {
        let mut g = Game::new(GameData::shared());
        press(&mut g, 0, CROSS);
        g.spawn_car(0, 0).unwrap();
        let m = &g.map;
        let at = in_metres(m.gate_x1 + 1000, 0, (m.gate_z0 + m.gate_z1) / 2);
        let car = &mut g.cars[0];
        car.pos = at.with_y(car.pos.y);
        car.rot = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2);
        car.seats[0] = Some(0);
        let id = car.id;
        g.players[0].sit(id);
        hold(&mut g, 50, [0; 2]);
        assert!(g.gate == Gate::Open);
        hold(&mut g, 75, [UP, 0]);
        assert!(g.players[0].px < g.map.gate_x0, "did not fit through");
    }

    #[test]
    fn wild_driving_goes_nowhere_strange() {
        let mut random = 12345u32;
        let mut next = || {
            random = random.wrapping_mul(1664525).wrapping_add(1013904223);
            random >> 16
        };
        let mut g = driving();
        g.spawn_car(0, 0).unwrap();
        g.spawn_car(0, 0).unwrap();
        let (mut buttons, mut farthest) = (UP, 0.0f32);
        let start = g.cars[0].pos;
        for tick in 0..6000 {
            if tick % 20 == 0 {
                buttons = [UP, UP, UP, DOWN][next() as usize % 4]
                    | [0, LEFT, RIGHT][next() as usize % 3]
                    | [0, RUN, 0, JUMP][next() as usize % 4];
            }
            g.players[0].hearts = MAX_HEARTS;
            g.tick([buttons, 0]);
            let m = &g.map;
            for car in &g.cars {
                let (x, _, z) = in_units(car.pos);
                assert!(car.pos.is_finite() && car.rot.is_finite(), "tick {tick}");
                assert!((-1.5..6.0).contains(&car.pos.y), "tick {tick}: at {}", car.pos);
                assert!(x > m.grid_x0 - 100 && z > m.grid_z0 - 100, "tick {tick}: left the map");
                assert!(car.vel.length() < 60.0, "tick {tick}: {}", car.vel);
            }
            if g.cars.is_empty() || g.cars[0].wreck {
                break;
            }
            farthest = farthest.max(g.cars[0].pos.distance(start));
        }
        assert!(farthest > 30.0, "{farthest}");
    }

    #[test]
    fn nitro_pushes_until_it_runs_out() {
        let speed = |buttons: u32| {
            let mut g = driving();
            hold(&mut g, 75, [buttons, 0]);
            (g.cars[0].speed(), g.cars[0].tank)
        };
        let ((plain, full), (fast, used)) = (speed(UP), speed(UP | RUN));
        println!("{plain} without nitro, {fast} with");
        assert!(fast > plain * 1.5 && full == 1.0 && used < 0.7);
        // Cross is both the pedal and the nitro
        assert_eq!(speed(CROSS), (fast, used));
        let mut g = driving();
        g.cars[0].tank = 0.05;
        g.cars[0].burning = true;
        hold(&mut g, 20, [CROSS, 0]);
        assert!(!g.cars[0].burning);
        hold(&mut g, 380, [0; 2]);
        assert_eq!(g.cars[0].tank, 1.0);
    }

    #[test]
    fn wheels_follow_slopes() {
        // down into the ditch along the south, and up the other side
        let mut g = driving();
        let at = in_metres(SLOPE.0, 0, SLOPE.1 - 700);
        let car = &mut g.cars[0];
        car.pos = at.with_y(0.5);
        car.rot = Quat::from_rotation_y(std::f32::consts::PI);
        car.vel = Vec3::ZERO;
        let (mut lowest, mut worst) = (0.0f32, 0.0f32);
        for _ in 0..110 {
            let gas = if g.cars[0].speed() < 5.0 { UP } else { 0 };
            g.tick([gas, 0]);
            let car = &g.cars[0];
            lowest = lowest.min(car.pos.y);
            for (wheel, hub) in car.wheels.iter().zip(&g.data.cars[0].hubs) {
                let p = car.point(*hub + Vec3::Y * wheel.offset);
                if let Some(floor) = g.smooth_floor(p) {
                    worst = worst.max(floor - (p.y - RENAULT.wheel_radius * car.up().y));
                }
            }
        }
        println!("down to {lowest}, wheels at most {worst} into the ground");
        assert!(lowest < -1.0 && worst < 0.16, "{lowest} {worst}");
    }

    #[test]
    fn every_car_drives() {
        for kind in 0..CAR_NAMES.len() {
            let mut g = beside_a_car();
            g.cars[0].kind = kind;
            g.cars[0].pos.y += 0.3;
            let (x, _, z) = in_units(g.cars[0].point(Vec3::X * (HANDLING[kind].side + 0.5)));
            g.stand(0, (x, z, 0));
            hold(&mut g, 30, [0; 2]);
            let car = &g.cars[0];
            for (wheel, hub) in car.wheels.iter().zip(&g.data.cars[kind].hubs) {
                let bottom = car.point(*hub + Vec3::Y * (wheel.offset - car.handling().wheel_radius)).y;
                assert!(bottom.abs() < 0.03, "{kind}: a wheel is {bottom} off the ground");
            }
            door(&mut g, 0, DOOR);
            let id = g.cars[0].id;
            assert!(g.players[0].car == Some(id) && g.players[0].entry.is_none());
            hold(&mut g, 120, [UP, 0]);
            let fast = g.cars[0].speed();
            println!("{}: {fast} m/s after 4 s", CAR_NAMES[kind]);
            assert!(fast > [20.0, 30.0, 24.0, 19.0, 26.0][kind] && g.cars[0].up().y > 0.99);
            // and it turns without falling over
            let before = g.cars[0].forward();
            let mut level = 1.0f32;
            for _ in 0..25 {
                g.tick([RIGHT, 0]);
                level = level.min(g.cars[0].up().y);
            }
            let turned = before.angle_between(g.cars[0].forward());
            assert!(turned > 0.2 && level > 0.96, "{kind}: {turned} {level}");
        }
    }

    #[test]
    fn getting_in_opens_the_door() {
        let mut g = beside_a_car();
        g.cars[0].kind = 2;
        press(&mut g, 0, DOOR);
        let mut widest = 0.0f32;
        let mut last = g.entry_place(0).unwrap();
        while let Some(place) = g.entry_place(0) {
            widest = widest.max(g.cars[0].open[0]);
            assert!(place.at.distance(last.at) < 0.25 && place.sit >= last.sit, "{place:?} {last:?}");
            last = place;
            // it does not drive off yet
            g.tick([UP, 0]);
        }
        assert!(last.sit == 256 && widest > 0.9 && g.cars[0].open[1] == 0.0);
        assert!(g.cars[0].speed() < 0.5);
        hold(&mut g, 30, [0; 2]);
        assert_eq!(g.cars[0].open, [0.0; 4]);
        press(&mut g, 0, DOOR);
        assert!(g.players[0].car.is_some());
        hold(&mut g, 30, [0; 2]);
        assert!(g.players[0].car.is_none() && g.cars[0].open[0] > 0.0);
        hold(&mut g, 30, [0; 2]);
        assert_eq!(g.cars[0].open, [0.0; 4]);
    }

    #[test]
    fn crashes_leave_dents() {
        let mut g = driving();
        g.cars[0].kind = 2;
        g.cars[0].rot = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2);
        hold(&mut g, 200, [UP, 0]);
        let car = &g.cars[0];
        println!("dents {:?} open {:?}", car.dents, car.open);
        // (a corner of the front may have been first)
        let front = car.dents[0].max(car.dents[1]).max(car.dents[7]);
        assert!(front > 0.3 && car.dents[4] < 0.1 && car.damage() > 0.1);
        let mut car = g.cars[0].clone();
        car.dents = [0.0; 8];
        car.dent(13.0, Vec3::new(0.8, 0.3, 0.0));
        assert!(car.dents[2] > 0.4 && car.dents[1] > 0.2 && car.dents[6] == 0.0);
    }

    /// Player 2 is hit by a car at a speed
    fn run_over(speed: f32) -> Game {
        let mut g = driving();
        with_player_2(&mut g);
        let (x, _, z) = in_units(g.cars[0].point(Vec3::new(0.0, 0.0, 6.0)));
        g.stand(1, (x, z, 0));
        g.players[1].safe_time = 0;
        let way = g.cars[0].forward();
        for _ in 0..60 {
            g.cars[0].vel = way * speed;
            g.tick([0; 2]);
            if g.players[1].down.is_some() {
                return g;
            }
        }
        panic!("was not hit");
    }

    #[test]
    fn a_fast_car_kills_and_a_slower_one_hurts() {
        for (speed, left) in [(20.0, 0), (11.0, 2), (5.0, 4)] {
            let mut g = run_over(speed);
            assert_eq!(g.players[1].hearts, left, "at {speed} m/s");
            let from = g.players[1].px;
            let mut highest = 0;
            for _ in 0..240 {
                g.tick([DOWN, 0]);
                g.cars[0].vel *= 0.8;
                highest = highest.max(-g.players[1].py);
                assert!(!g.poses[1].body.is_empty());
                if g.players[1].dead_time > 200 {
                    break;
                }
            }
            println!("{speed} m/s: thrown {} units, {highest} high", (g.players[1].px - from).abs());
            assert!((g.players[1].px - from).abs() > 100 && highest > 20);
            // those who can get up do so
            assert_eq!(g.players[1].down.is_none(), left > 0, "{:?}", g.players[1].down);
        }
    }

    #[test]
    fn a_car_on_top_squeezes_hearts_out() {
        let mut g = run_over(5.0);
        let mut ticks = 0;
        // (park on them)
        while g.players[1].hearts > 0 && ticks < 600 {
            let p = &g.players[1];
            let at = in_metres(p.px, p.py, p.pz);
            let car = &mut g.cars[0];
            car.pos = at.with_y(car.pos.y);
            car.vel = Vec3::ZERO;
            g.tick([0; 2]);
            ticks += 1;
            assert!(g.players[1].down.is_some());
            if ticks == 50 + 65 {
                assert_eq!(g.players[1].hearts, 3);
            }
        }
        // four hearts, two seconds each
        assert!((235..300).contains(&ticks), "{ticks}");
        // and off somebody it lets them up
        let mut g = run_over(5.0);
        g.cars.clear();
        for _ in 0..130 {
            g.tick([0; 2]);
        }
        assert!(g.players[1].down.is_none() && g.players[1].hearts == 4);
        g.tick([0, UP]);
        g.tick([0, UP]);
        assert!(g.players[1].frame > 0);
    }
}
