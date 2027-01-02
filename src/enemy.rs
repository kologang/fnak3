//! Enemies: they patrol, look and listen, find their way to whoever they noticed,
//! and shoot. The computer that runs the game thinks for them.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet, VecDeque};

use bevy::math::Vec3;

use crate::car::in_metres;
use crate::data::{ENEMY_AIM, ENEMY_AIM_WALK, ENEMY_CROUCH, ENEMY_CROUCHES, ENEMY_LOW, ENEMY_STEPS, V3};
use crate::game::*;
use crate::math::{icos, isin, ramp};
use crate::wire::{wire, wire_enum, Wire};

pub const MAX_ENEMIES: usize = 8;
const HEARTS: i32 = 3;
/// How far they see, and shoot, in units
const SIGHT: f32 = 6000.0;
const RANGE: f32 = 3400.0;
/// closer than this they notice anybody, even behind them
const CLOSE: f32 = 600.0;
const HEARING: f32 = 7000.0;
/// from seeing somebody to shooting, and between shots and bursts
const REACTION: i32 = 36;
const SHOT_TIME: i32 = 8;
const PAUSE: i32 = 50;
const PATROL_SPEED: i32 = 6;
const CHASE_SPEED: i32 = 15;
const AIM_SPEED: i32 = 5;
/// How far they get in one round of the walk
const STRIDE: i32 = 330;
/// How long the dead stay
const REMAINS: i32 = 900;
/// How much of the map one search looks at
const SEARCH: usize = 12000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Patrol,
    Chase,
    Attack,
    Search,
}

/// The way they are going, which only the computer that thinks for them knows
#[derive(Clone, Debug)]
pub struct Route<Step = (i32, i32)>(pub VecDeque<Step>);

impl<Step> Default for Route<Step> {
    fn default() -> Self {
        Route(VecDeque::new())
    }
}

impl<Step> Wire for Route<Step> {
    fn put(&self, _: &mut Vec<u8>) {}
    fn get(_: &mut &[u8]) -> Option<Self> {
        Some(Route::default())
    }
}

#[derive(Clone, Debug)]
pub struct Enemy {
    pub id: u32,
    fx: i32,
    fz: i32,
    pub y: i32,
    pub floor: i32,
    fall_speed: i32,
    pub yaw: i32,
    pub hearts: i32,
    pub mode: Mode,
    /// how long this has gone on, or will
    timer: i32,
    /// how long they have been looking at somebody
    seen: i32,
    /// keeps them on their guard, looking all around
    alert: i32,
    /// where they think that somebody is
    goal: V3,
    route: Route,
    rethink: i32,
    stuck: i32,
    walking: bool,
    /// in 256ths of a frame
    step: i32,
    pub aim: i32,
    burst: i32,
    pub fire_time: i32,
    pub down: Option<Down>,
    /// for how long they have been dead, and which way they fall
    pub dead: Option<i32>,
    fall_dir: i32,
    safe_time: i32,
}

wire_enum!(Mode { Patrol, Chase, Attack, Search });
wire!(Enemy {
    id,
    fx,
    fz,
    y,
    floor,
    fall_speed,
    yaw,
    hearts,
    mode,
    timer,
    seen,
    alert,
    goal,
    route,
    rethink,
    stuck,
    walking,
    step,
    aim,
    burst,
    fire_time,
    down,
    dead,
    fall_dir,
    safe_time
});

/// Which frame of the model shows them, and how far they are turned over backwards
pub struct Look {
    pub frame: usize,
    pub angle: i32,
}

/// The angle from one place to another
pub fn towards(dx: i32, dz: i32) -> i32 {
    ((-dx as f32).atan2(-dz as f32) * 4096.0 / std::f32::consts::TAU).round() as i32 & 4095
}

pub fn off_by(from: i32, to: i32) -> i32 {
    ((to - from + 2048) & 4095) - 2048
}

fn vector(v: V3) -> Vec3 {
    Vec3::new(v[0] as f32, v[1] as f32, v[2] as f32)
}

impl Enemy {
    pub fn x(&self) -> i32 {
        self.fx >> 12
    }

    pub fn z(&self) -> i32 {
        self.fz >> 12
    }

    pub fn feet(&self) -> V3 {
        [self.x(), self.y, self.z()]
    }

    fn eyes(&self) -> Vec3 {
        vector([self.x(), self.y - 360, self.z()])
    }

    #[cfg(test)]
    pub fn place(&mut self, x: i32, z: i32) {
        (self.fx, self.fz) = (x * 4096, z * 4096);
    }

    pub fn metres(&self) -> Vec3 {
        in_metres(self.x(), self.y, self.z())
    }

    /// Alive and on their feet
    pub fn is_up(&self) -> bool {
        self.dead.is_none() && self.down.is_none()
    }

    pub fn firing(&self) -> bool {
        self.is_up() && self.fire_time < 5
    }

    pub fn look(&self) -> Look {
        if let Some(down) = self.down {
            let lying = down.lying();
            let crouch = lying.rise.map(|at| {
                // (from a deep crouch)
                let left = 256 - ramp(at, 10 * 256, 24 * 256);
                ENEMY_CROUCH + (left as usize * ENEMY_CROUCHES / 256).min(ENEMY_CROUCHES) - 1
            });
            // otherwise with the legs apart, as in the middle of a step
            let frame = crouch.map_or(ENEMY_STEPS / 4, |f| if f < ENEMY_CROUCH { ENEMY_LOW } else { f });
            return Look { frame, angle: lying.angle };
        }
        if let Some(t) = self.dead {
            // the knees give way, and then over they go
            let drop = ramp(t, 14, 54);
            let bounce = if (54..70).contains(&t) { (isin((t - 54) * 128) * 70) >> 12 } else { 0 };
            let angle = (((drop * drop) >> 6) - bounce) * self.fall_dir;
            let bend = ramp(t, 0, 20) as usize * ENEMY_CROUCHES / 256;
            let bend = if t > 40 { bend.min(1) } else { bend };
            return Look { frame: if bend == 0 { ENEMY_LOW } else { ENEMY_CROUCH + bend - 1 }, angle };
        }
        let step = (self.step >> 8) as usize % ENEMY_STEPS;
        let frame = match (self.walking, self.aim > 128) {
            (false, false) => ENEMY_LOW,
            (false, true) => ENEMY_AIM,
            (true, false) => step,
            (true, true) => ENEMY_AIM_WALK + step,
        };
        Look { frame, angle: 0 }
    }

    pub fn makes_sense(&self) -> bool {
        let small = |v: i32| (-(1 << 20)..1 << 20).contains(&v);
        [self.x(), self.z(), self.y, self.floor, self.fall_speed, self.timer, self.seen, self.alert]
            .into_iter()
            .chain(self.goal)
            .chain([self.yaw, self.rethink, self.stuck, self.burst, self.safe_time])
            .all(small)
            && (0..=HEARTS).contains(&self.hearts)
            && (0..ENEMY_STEPS as i32 * 256).contains(&self.step)
            && (0..=256).contains(&self.aim)
            && (0..=1000).contains(&self.fire_time)
            && self.fall_dir.abs() <= 1
            && self.dead.is_none_or(|t| (0..=REMAINS * 2).contains(&t))
            && self.down.is_none_or(|d| d.makes_sense())
    }
}

impl Game {
    /// Somewhere a few steps in front of a player, for somebody else to stand
    pub fn room_before(&self, index: usize) -> Option<(i32, i32, i32)> {
        let p = &self.players[index];
        let (px, pz, height) = (p.px, p.pz, p.height);
        for distance in [1000, 800, 1400, 600, 400, 250] {
            for turn in [0, 350, -350, 700, -700, 1100, -1100, 1600, -1600, 2048] {
                let yaw = p.cam_yaw + turn;
                let (x, z) = (px - ((isin(yaw) * distance) >> 12), pz - ((icos(yaw) * distance) >> 12));
                let floor = self.floor_from(x, z, height);
                let free = self.straight((px, pz, height), (x, z))
                    && self.cars.iter().all(|c| c.distance(in_metres(x, p.py, z)) > 0.4)
                    && self.enemies.iter().all(|e| (e.x() - x).abs().max((e.z() - z).abs()) > 120);
                if free && floor != BLOCKED {
                    return Some((x, z, floor));
                }
            }
        }
        None
    }

    /// Put an enemy a few steps in front of a player
    pub fn spawn_enemy(&mut self, index: usize) -> Result<(), String> {
        if self.enemies.len() >= MAX_ENEMIES {
            // one of the dead makes way
            let old = self.enemies.iter().position(|e| e.dead.is_some()).ok_or("Too many enemies")?;
            self.enemies.remove(old);
        }
        let (x, z, floor) = self.room_before(index).ok_or("No room for an enemy here")?;
        let (px, pz) = (self.players[index].px, self.players[index].pz);
        self.next_enemy += 1;
        self.enemies.push(Enemy {
            id: self.next_enemy,
            fx: x * 4096,
            fz: z * 4096,
            y: -self.surface(x, z, floor),
            floor,
            fall_speed: 0,
            yaw: towards(px - x, pz - z),
            hearts: HEARTS,
            mode: Mode::Patrol,
            timer: 60,
            seen: 0,
            alert: 0,
            goal: [x, 0, z],
            route: Route::default(),
            rethink: 0,
            stuck: 0,
            walking: false,
            step: 0,
            aim: 0,
            burst: 0,
            fire_time: 100,
            down: None,
            dead: None,
            fall_dir: 1,
            safe_time: 0,
        });
        Ok(())
    }

    /// A number below "sides"
    fn roll(&mut self, sides: i32) -> i32 {
        self.dice = self.dice.wrapping_mul(1664525).wrapping_add(1013904223);
        ((self.dice >> 12) % sides as u32) as i32
    }

    /* Finding the way */

    /// Whether one can walk straight from a place to another
    pub fn straight(&self, (x, z, floor): (i32, i32, i32), to: (i32, i32)) -> bool {
        let (dx, dz) = (to.0 - x, to.1 - z);
        let length = (dx as f32).hypot(dz as f32);
        let steps = (length / 40.0) as i32 + 1;
        // as wide as they are
        let (sx, sz) =
            ((-dz as f32 / length.max(1.0) * 32.0) as i32, (dx as f32 / length.max(1.0) * 32.0) as i32);
        let y = -self.surface(x, z, floor);
        if self.fenced((x, z), to, y) {
            return false;
        }
        let mut floor = floor;
        for i in 1..=steps {
            let (nx, nz) = (x + dx * i / steps, z + dz * i / steps);
            if ![(sx, sz), (-sx, -sz)].iter().all(|s| self.can_step(nx + s.0, nz + s.1, floor)) {
                return false;
            }
            let next = self.floor_from(nx, nz, floor);
            if next == BLOCKED || next < floor - 12 {
                return false;
            }
            floor = next;
        }
        let parked = |c: &crate::car::Car| {
            (0..=steps / 4).any(|i| {
                let k = (steps / 4).max(1);
                c.distance(in_metres(x + dx * i / k, y, z + dz * i / k)) < 0.3
            })
        };
        !self.cars.iter().any(parked)
    }

    /// The way from one place to another over the squares of the map's grid, or as
    /// near to it as one gets. Closed gates count as open, since they open them
    fn find_way(&self, from: (i32, i32, i32), to: (i32, i32, i32)) -> VecDeque<(i32, i32)> {
        let m = &self.map;
        let square = |x: i32, z: i32| {
            (
                ((x - m.grid_x0) * 16).div_euclid(m.grid_cell_mm),
                ((z - m.grid_z0) * 16).div_euclid(m.grid_cell_mm),
            )
        };
        let middle = |(c, r): (i32, i32)| {
            let at = |n: i32, start: i32| start + (n * m.grid_cell_mm + m.grid_cell_mm / 2) / 16;
            (at(c, m.grid_x0), at(r, m.grid_z0))
        };
        // What is in the way now, but not for ever
        let mut shut: HashSet<(i32, i32)> = HashSet::new();
        for (x, z) in self.standing_fence() {
            shut.insert(square(x, z));
        }
        for car in &self.cars {
            let (cx, _, cz) = crate::car::in_units(car.pos);
            let (c, r) = square(cx, cz);
            for c in c - 7..=c + 7 {
                for r in r - 7..=r + 7 {
                    let (x, z) = middle((c, r));
                    if car.distance(in_metres(x, 0, z).with_y(car.pos.y)) < 0.45 {
                        shut.insert((c, r));
                    }
                }
            }
        }
        type Node = ((i32, i32), i32);
        let start: Node = (square(from.0, from.1), from.2);
        let goal = square(to.0, to.1);
        let left = |(c, r): (i32, i32)| {
            let (a, b) = ((c - goal.0).abs(), (r - goal.1).abs());
            10 * a.max(b) + 4 * a.min(b)
        };
        let mut came: HashMap<Node, (Node, i32)> = HashMap::from([(start, (start, 0))]);
        let mut open = BinaryHeap::from([Reverse((left(start.0), 0, start))]);
        let mut best = (left(start.0), start);
        let mut looked = 0;
        while let Some(Reverse((_, cost, node))) = open.pop() {
            if came[&node].1 < cost {
                continue;
            }
            let ((c, r), floor) = node;
            let away = left((c, r)) + (floor - to.2).abs() / 4;
            if away < best.0 {
                best = (away, node);
            }
            looked += 1;
            if (c, r) == goal && (floor - to.2).abs() < 10 || looked > SEARCH {
                break;
            }
            let step = |c: i32, r: i32| {
                let (x, z) = middle((c, r));
                let next = self.floor_from(x, z, floor);
                (next != BLOCKED && next >= floor - 12 && !shut.contains(&(c, r))).then_some(next)
            };
            for (dc, dr) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
                let Some(next) = step(c + dc, r + dr) else { continue };
                // (not across corners)
                let corner = dc != 0 && dr != 0;
                if corner && (step(c + dc, r).is_none() || step(c, r + dr).is_none()) {
                    continue;
                }
                let node2 = ((c + dc, r + dr), next);
                let cost = cost + if corner { 14 } else { 10 };
                if came.get(&node2).is_none_or(|old| cost < old.1) {
                    came.insert(node2, (node, cost));
                    open.push(Reverse((cost + left(node2.0), cost, node2)));
                }
            }
        }
        let mut way = VecDeque::new();
        let mut node = best.1;
        while node != start {
            way.push_front(middle(node.0));
            node = came[&node].0;
        }
        way
    }

    /* Every tick */

    pub fn update_enemies(&mut self, dt: i32) {
        // (another computer does this for a guest)
        if self.is_guest() {
            return;
        }
        let noises: Vec<V3> = self
            .sounds
            .iter()
            .filter(|s| matches!(s.0, Sound::Shot | Sound::Launch | Sound::Boom | Sound::Crash))
            .map(|s| s.1)
            .collect();
        let mut enemies = std::mem::take(&mut self.enemies);
        let mut may_search = true;
        for e in &mut enemies {
            e.fire_time = (e.fire_time + dt).min(100);
            e.safe_time = (e.safe_time - dt).max(0);
            if let Some(t) = &mut e.dead {
                *t += dt;
            }
            self.run_over(e);
            let was = (e.fx, e.fz);
            e.walking = false;
            if let Some(mut down) = e.down {
                let mut body = Body { fx: e.fx, fz: e.fz, y: e.y, floor: e.floor };
                let up = self.tumble(&mut body, &mut down, e.dead.is_some(), dt);
                (e.fx, e.fz, e.y, e.floor) = (body.fx, body.fz, body.y, body.floor);
                e.down = (!up).then_some(down);
                continue;
            }
            self.fall(e, dt);
            if e.dead.is_some() {
                continue;
            }
            if !self.ai {
                continue;
            }
            self.notice(e, &noises, dt);
            self.act(e, &mut may_search, dt);
            // The legs keep pace with the ground
            let moved = (((e.fx - was.0) >> 6) as f32).hypot(((e.fz - was.1) >> 6) as f32) / 64.0;
            if e.walking {
                let whole = ENEMY_STEPS as i32 * 256;
                e.step = (e.step + (moved * whole as f32 / STRIDE as f32) as i32) % whole;
            }
        }
        // They do not stand in each other
        for i in 1..enemies.len() {
            let (before, rest) = enemies.split_at_mut(i);
            let e = &mut rest[0];
            for other in before.iter().filter(|o| o.is_up()) {
                let (dx, dz) = (e.x() - other.x(), e.z() - other.z());
                if e.is_up() && dx.abs().max(dz.abs()) < 90 && (e.y - other.y).abs() < 200 {
                    let to = (e.x() + if dx < 0 { -6 } else { 6 }, e.z() + if dz < 0 { -6 } else { 6 });
                    self.shift(e, to);
                }
            }
        }
        enemies.retain(|e| e.dead.is_none_or(|t| t < REMAINS));
        self.enemies = enemies;
    }

    fn shift(&self, e: &mut Enemy, (x, z): (i32, i32)) -> bool {
        let free = self.can_walk((e.x(), e.z()), (x, z), e.floor, e.y);
        if free {
            (e.fx, e.fz) = (x * 4096, z * 4096);
            e.floor = self.floor_from(x, z, e.floor);
        }
        free
    }

    fn fall(&self, e: &mut Enemy, dt: i32) {
        let ground = -self.surface(e.x(), e.z(), e.floor);
        if e.fall_speed == 0 && ground - e.y <= 5 * self.map.height_unit {
            e.y = ground;
            return;
        }
        for _ in 0..dt {
            e.fall_speed += 10;
            e.y += e.fall_speed >> 4;
        }
        if e.y >= ground {
            (e.y, e.fall_speed) = (ground, 0);
        }
    }

    /// Look and listen
    fn notice(&mut self, e: &mut Enemy, noises: &[V3], dt: i32) {
        e.alert = (e.alert - dt).max(0);
        let mut nearest: Option<(f32, V3)> = None;
        for p in self.players.iter().filter(|p| p.is_playing() && p.hearts > 0 && p.intro == 0) {
            let at = [p.px, p.py, p.pz];
            let chest = vector([p.px, p.py - 290, p.pz]);
            let away = e.eyes().distance(chest);
            let ahead = off_by(e.yaw, towards(p.px - e.x(), p.pz - e.z())).abs() < 750;
            let notices = away < CLOSE || ahead || e.alert > 0;
            if away < SIGHT && notices && nearest.is_none_or(|n| away < n.0) && self.clear(e.eyes(), chest) {
                nearest = Some((away, at));
            }
        }
        if let Some((away, at)) = nearest {
            e.seen = (e.seen + dt).min(1000);
            e.alert = 600;
            e.goal = at;
            // (not back and forth at the edge of it)
            let range = if e.mode == Mode::Attack { RANGE * 1.2 } else { RANGE };
            let mode = if away < range { Mode::Attack } else { Mode::Chase };
            if mode != e.mode {
                (e.mode, e.rethink) = (mode, 0);
            }
            return;
        }
        e.seen = 0;
        if e.mode == Mode::Attack {
            (e.mode, e.rethink) = (Mode::Chase, 0);
        }
        let heard = noises.iter().copied().filter(|n| vector(*n).distance(e.eyes()) < HEARING);
        let loudest = heard.min_by_key(|n| vector(*n).distance(e.eyes()) as i32);
        if let Some(noise) = loudest.filter(|_| e.mode != Mode::Chase) {
            // (roughly where it was)
            let near = [noise[0] + self.roll(400) - 200, noise[1] + 300, noise[2] + self.roll(400) - 200];
            (e.mode, e.goal, e.rethink, e.alert) = (Mode::Chase, near, 0, 600);
        }
    }

    fn act(&mut self, e: &mut Enemy, may_search: &mut bool, dt: i32) {
        e.rethink -= dt;
        e.timer -= dt;
        let turned = |e: &mut Enemy, to: i32, most: i32| {
            let off = off_by(e.yaw, to);
            e.yaw = (e.yaw + off.clamp(-most * dt, most * dt)) & 4095;
            off.abs()
        };
        if e.mode != Mode::Attack {
            e.aim = (e.aim - 10 * dt).max(0);
            e.burst = 0;
        }
        match e.mode {
            Mode::Attack => {
                let off = turned(e, towards(e.goal[0] - e.x(), e.goal[2] - e.z()), 60);
                e.aim = (e.aim + 12 * dt).min(256);
                let far = vector(e.goal).distance(vector(e.feet()));
                // come closer, slowly and with the gun up
                if far > 1500.0 && off < 300 {
                    let speed = if e.burst > 0 { 0 } else { AIM_SPEED };
                    self.walk(e, e.yaw, speed, dt);
                }
                if e.seen < REACTION || e.aim < 256 || off > 160 {
                    return;
                }
                if e.burst > 0 {
                    if e.fire_time >= SHOT_TIME {
                        e.burst -= 1;
                        if e.burst == 0 {
                            e.timer = PAUSE + self.roll(50);
                        }
                        self.enemy_shoots(e, far);
                    }
                } else if e.timer <= 0 {
                    e.burst = 3 + self.roll(3);
                }
            }
            Mode::Chase => {
                let at = (e.goal[0] - e.x()).abs().max((e.goal[2] - e.z()).abs());
                if at < 130 || e.route.0.is_empty() && e.rethink > 0 && e.stuck == 0 {
                    (e.mode, e.timer) = (Mode::Search, 200);
                    e.route.0.clear();
                    return;
                }
                if e.rethink <= 0 && *may_search {
                    *may_search = false;
                    self.plan(e);
                    e.rethink = 60;
                }
                self.follow(e, CHASE_SPEED, dt);
            }
            Mode::Search => {
                // look around, one way and then the other
                let way = if e.timer > 100 { 14 } else { -18 };
                e.yaw = (e.yaw + way * dt) & 4095;
                if e.timer <= 0 {
                    (e.mode, e.timer) = (Mode::Patrol, 30);
                }
            }
            Mode::Patrol => {
                if !e.route.0.is_empty() {
                    self.follow(e, PATROL_SPEED, dt);
                    if e.route.0.is_empty() {
                        e.timer = 60 + self.roll(150);
                    }
                } else if e.timer <= 0 && *may_search {
                    let way = self.roll(4096);
                    let far = 500 + self.roll(1800);
                    let (x, z) = (e.x() + ((isin(way) * far) >> 12), e.z() + ((icos(way) * far) >> 12));
                    let floor = self.floor_from(x, z, e.floor);
                    e.timer = 20;
                    // (only where there is an easy way, and not through the gate)
                    if floor != BLOCKED && self.straight((e.x(), e.z(), e.floor), (x, z)) {
                        e.route.0 = VecDeque::from([(x, z)]);
                    }
                }
            }
        }
    }

    fn plan(&self, e: &mut Enemy) {
        let [x, y, z] = e.goal;
        let feet = (-y).div_euclid(self.map.height_unit);
        let floor = self.floor_from(x, z, feet + 1);
        let here = (e.x(), e.z(), e.floor);
        e.route.0 = if self.straight(here, (x, z)) {
            VecDeque::from([(x, z)])
        } else {
            self.find_way(here, (x, z, if floor == BLOCKED { e.floor } else { floor }))
        };
    }

    fn follow(&mut self, e: &mut Enemy, speed: i32, dt: i32) {
        // Cut corners, where one can walk straight to what comes after
        for _ in 0..3 {
            let Some(&after) = e.route.0.get(1) else { break };
            if !self.straight((e.x(), e.z(), e.floor), after) {
                break;
            }
            e.route.0.pop_front();
        }
        let Some(&(x, z)) = e.route.0.front() else { return };
        let (dx, dz) = (x - e.x(), z - e.z());
        if dx.abs().max(dz.abs()) < 40 {
            e.route.0.pop_front();
            return;
        }
        let way = towards(dx, dz);
        let off = off_by(e.yaw, way);
        e.yaw = (e.yaw + off.clamp(-70 * dt, 70 * dt)) & 4095;
        if off.abs() > 700 {
            return;
        }
        // A gate in the way is for opening
        let (ax, az) = (e.x() + (dx.signum() * 150), e.z() + (dz.signum() * 30));
        if self.gate != Gate::Open && (self.in_gate(ax, e.z()) || self.in_gate(ax, az)) {
            if self.gate == Gate::Closed {
                self.gate = Gate::Opening;
                self.gate_time = 0;
            }
            return;
        }
        let was = (e.fx, e.fz);
        self.walk(e, way, speed, dt);
        let moved = ((e.fx - was.0) >> 12).abs() + ((e.fz - was.1) >> 12).abs();
        e.stuck = if moved * 3 < speed * dt { e.stuck + dt } else { 0 };
        if e.stuck > 30 {
            // something has changed: think again, from a little to the side
            let aside = way + if self.roll(2) == 0 { 1024 } else { -1024 };
            let to = (e.x() - ((isin(aside) * 60) >> 12), e.z() - ((icos(aside) * 60) >> 12));
            self.shift(e, to);
            e.route.0.clear();
            (e.rethink, e.stuck) = (0, 0);
        }
    }

    /// One axis at a time, as the players do
    fn walk(&self, e: &mut Enemy, way: i32, speed: i32, dt: i32) {
        if speed == 0 {
            return;
        }
        let from = e.metres() + Vec3::Y * 0.5;
        for axis in 0..2 {
            let step = if axis == 0 { -isin(way) } else { -icos(way) } * speed * dt;
            let ahead = step.signum() * 30;
            let (fx, fz) = if axis == 0 { (e.fx + step, e.fz) } else { (e.fx, e.fz + step) };
            let (x, z) = (fx >> 12, fz >> 12);
            let reach = if axis == 0 { (x + ahead, z) } else { (x, z + ahead) };
            let here = (e.x(), e.z());
            let to = in_metres(x, e.y, z) + Vec3::Y * 0.5;
            let car = self.cars.iter().any(|c| c.distance(to) < 0.28 && c.distance(to) < c.distance(from));
            if !car && self.can_walk(here, reach, e.floor, e.y) && self.can_step(x, z, e.floor) {
                (e.fx, e.fz) = (fx, fz);
                e.floor = self.floor_from(x, z, e.floor);
                e.walking = true;
            }
        }
    }

    fn enemy_shoots(&mut self, e: &mut Enemy, far: f32) {
        e.fire_time = 0;
        self.sounds.push((Sound::Shot, [e.x(), e.y - 300, e.z()]));
        // Whoever stands closest to where it points
        let target = (0..PLAYERS)
            .filter(|&i| self.players[i].is_playing() && self.players[i].hearts > 0)
            .map(|i| {
                let p = &self.players[i];
                let off = off_by(e.yaw, towards(p.px - e.x(), p.pz - e.z())).abs();
                (off, i, [p.px, p.py - p.chest() + 10, p.pz])
            })
            .filter(|t| t.0 < 250 && self.clear(e.eyes(), vector(t.2)))
            .min();
        let Some((_, i, _)) = target else { return };
        // They miss most of the time, and more so from afar or if one keeps moving
        let p = &self.players[i];
        let moving = p.car.is_some() || p.sprint || p.jump_is_on() || p.down.is_some();
        let chance = (250.0 - far * 0.05).max(50.0) as i32 * if moving { 1 } else { 2 } / 2;
        if self.roll(1000) < chance {
            self.hurt(i, 1, (e.x(), e.z()));
        }
    }

    /* What happens to them */

    /// Cost one some hearts, from somebody or something at "from"
    pub fn hurt_enemy(&mut self, index: usize, hearts: i32, from: (i32, i32)) {
        let mut e = self.enemies[index].clone();
        self.wound(&mut e, hearts, from);
        self.enemies[index] = e;
    }

    fn wound(&mut self, e: &mut Enemy, hearts: i32, from: (i32, i32)) {
        if e.dead.is_some() {
            return;
        }
        self.sounds.push((Sound::Hurt, [e.x(), e.y - 300, e.z()]));
        e.hearts = (e.hearts - hearts).max(0);
        // they know now where that came from
        (e.goal, e.alert, e.burst) = ([from.0, e.y, from.1], 600, 0);
        if e.mode != Mode::Attack {
            (e.mode, e.rethink) = (Mode::Chase, 0);
        }
        if e.hearts == 0 {
            e.dead = Some(0);
            e.walking = false;
            let off = off_by(e.yaw, towards(from.0 - e.x(), from.1 - e.z())).abs();
            e.fall_dir = if off < 1024 { 1 } else { -1 };
        }
    }

    /// Cars do to them what they do to players
    fn run_over(&mut self, e: &mut Enemy) {
        let at = e.metres() + Vec3::Y * 0.5;
        if let Some(mut down) = e.down {
            let squeezed = self.car_on_top(&mut down, at, &mut e.y);
            e.down = Some(down);
            if squeezed {
                self.wound(e, 1, (e.x(), e.z()));
            }
            return;
        }
        if e.dead.is_some() {
            return;
        }
        for i in 0..self.cars.len() {
            let Some((hit, ways)) = Self::touched(&self.cars[i], at) else { continue };
            if hit > crate::car::KNOCKS_OVER && e.safe_time == 0 {
                let car = &self.cars[i];
                let (down, yaw) = Self::thrown(Self::throw(car, at, hit), e.yaw);
                let (x, _, z) = crate::car::in_units(car.pos);
                self.cars[i].vel *= 0.95;
                (e.down, e.yaw, e.aim, e.safe_time) = (Some(down), yaw, 0, 45);
                self.wound(e, Self::harm(hit), (x, z));
                return;
            }
            for way in ways {
                let (x, _, z) = crate::car::in_units(at + way);
                if self.shift(e, (x, z)) {
                    break;
                }
            }
        }
    }

    /// An explosion at a place, which kills those who are nearer than "deadly"
    pub fn blast_enemies(&mut self, middle: Vec3, deadly: f32, harmful: f32) {
        for i in 0..self.enemies.len() {
            let e = &self.enemies[i];
            let away = e.metres() - middle;
            if away.length() >= harmful || e.dead.is_some() {
                continue;
            }
            let force = 1.0 - away.length() / harmful;
            let way = away.with_y(0.0).normalize_or(Vec3::X);
            let (down, yaw) = Self::thrown(way * (2.0 + 9.0 * force) + Vec3::Y * (2.0 + 4.0 * force), e.yaw);
            let (x, _, z) = crate::car::in_units(middle);
            let hearts = if away.length() < deadly { HEARTS } else { 1 };
            self.hurt_enemy(i, hearts, (x, z));
            let e = &mut self.enemies[i];
            (e.down, e.yaw, e.aim) = (Some(down), yaw, 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::GameData;

    fn hold(g: &mut Game, ticks: usize, held: u32) {
        for _ in 0..ticks {
            g.tick([held, 0]);
        }
    }

    /// Player 1 on the road, and an enemy in front of them
    fn meeting() -> Game {
        let mut g = Game::new(GameData::shared());
        hold(&mut g, 1, CROSS);
        hold(&mut g, 1, 0);
        g.spawn_enemy(0).unwrap();
        g
    }

    #[test]
    fn the_model_is_sound() {
        let data = GameData::shared();
        let model = &data.enemy;
        assert_eq!(model.frames.len(), ENEMY_CROUCH + ENEMY_CROUCHES);
        for (i, frame) in model.frames.iter().enumerate() {
            let low = frame.iter().map(|v| v[1]).max().unwrap();
            let high = frame.iter().map(|v| v[1]).min().unwrap();
            println!("{i}: {low} {high}");
            assert!((-25..30).contains(&low) && (-460..-270).contains(&high), "{i}: {low} {high}");
        }
        assert!(model.muzzle[2] < -80 && (-380..-220).contains(&model.muzzle[1]), "{:?}", model.muzzle);
    }

    #[test]
    fn sees_and_shoots_somebody() {
        let mut g = meeting();
        let (mut shots, mut ticks) = (0, 0);
        while g.players[0].hearts > 0 && ticks < 3000 {
            g.tick([0; 2]);
            ticks += 1;
            shots += g.heard(Sound::Shot) as i32;
        }
        println!("{shots} shots in {} s", ticks / 30);
        // it takes them a while, but not for ever
        assert!((120..1500).contains(&ticks) && shots > 8, "{ticks}");
        g.players[0].move_to(g.map.spawn_x + 90, g.map.spawn_z, 0);
        hold(&mut g, 135, 0);
        // one is back at the start, and the enemy is still about
        let p = &g.players[0];
        assert!(g.enemies.len() == 1 && p.hearts > 0 && p.dead_time == 0);
        assert!((p.px, p.pz) == (g.map.spawn_x, g.map.spawn_z));
    }

    #[test]
    fn dies_from_three_shots() {
        let mut g = meeting();
        g.enemies[0].safe_time = 0;
        g.players[0].equipped = true;
        let mut ticks = 0;
        while g.enemies[0].dead.is_none() && ticks < 400 {
            g.players[0].hearts = MAX_HEARTS;
            g.tick([R2 | if ticks % 20 == 0 { FIRE } else { 0 }, 0]);
            ticks += 1;
        }
        assert!(g.enemies[0].dead.is_some() && ticks > 40, "{ticks}");
        hold(&mut g, 60, 0);
        assert_eq!(g.enemies[0].look().angle.abs(), 1024);
        hold(&mut g, REMAINS as usize / 2, 0);
        assert!(g.enemies.is_empty());
    }

    #[test]
    fn finds_the_way_through_the_gate() {
        let mut g = meeting();
        let m = &g.data.clone().map;
        // somebody made a noise far inside
        let (x, z) = (m.gate_x0 - 1500, (m.gate_z0 + m.gate_z1) / 2);
        let floor = g.floor_from(x, z, 0);
        assert!(floor != BLOCKED);
        g.players[0].hearts = 5;
        g.stand(0, (m.spawn_x + 300, m.spawn_z + 9000, 0));
        let e = &mut g.enemies[0];
        (e.mode, e.goal, e.rethink) = (Mode::Chase, [x, 0, z], 0);
        let mut ticks = 0;
        while g.enemies[0].mode == Mode::Chase && ticks < 1500 {
            g.tick([0; 2]);
            ticks += 1;
        }
        let e = &g.enemies[0];
        println!("there in {} s", ticks / 30);
        assert!((e.x() - x).abs() < 200 && (e.z() - z).abs() < 200, "{:?} not {x} {z}", e.feet());
    }

    #[test]
    fn comes_round_corners_for_noises() {
        // from and to places all over the map, as far as there is a way
        let g = Game::new(GameData::shared());
        let m = &g.map;
        let start = (m.spawn_x, m.spawn_z, 0);
        let began = std::time::Instant::now();
        let (mut found, mut tries) = (0, 0);
        for i in 0..40 {
            let (x, z) = (m.spawn_x - 600 * (i % 10), m.spawn_z - 1800 + 1200 * (i / 10));
            let floor = g.floor_from(x, z, 0);
            if floor == BLOCKED {
                continue;
            }
            tries += 1;
            let way = g.find_way(start, (x, z, floor));
            let (mut at, mut height) = ((start.0, start.1), 0);
            for &to in &way {
                assert!((to.0 - at.0).abs() < 140 && (to.1 - at.1).abs() < 140);
                let next = g.floor_from(to.0, to.1, height);
                assert!(next != BLOCKED);
                (at, height) = (to, next);
            }
            found += ((at.0 - x).abs() < 100 && (at.1 - z).abs() < 100) as i32;
        }
        println!("{found} of {tries} found in {:?}", began.elapsed());
        assert!(found > 10 && found * 10 >= tries * 7, "{found} of {tries}");
    }

    #[test]
    fn hears_shots_behind_walls() {
        let mut g = meeting();
        g.enemies[0].yaw = (g.enemies[0].yaw + 2048) & 4095;
        hold(&mut g, 1, 0);
        // (too far behind them to be noticed)
        assert_eq!(g.enemies[0].mode, Mode::Patrol);
        let at = g.enemies[0].feet();
        let mut e = g.enemies[0].clone();
        g.notice(&mut e, &[[at[0] + 3000, at[1] - 300, at[2]]], DT);
        assert!(e.mode == Mode::Attack || e.mode == Mode::Chase);
    }

    #[test]
    fn cars_and_explosions_kill_them() {
        let mut g = meeting();
        g.spawn_car(0, 0).unwrap();
        let at = g.enemies[0].metres();
        let car = &mut g.cars[0];
        car.pos = (at - Vec3::Z * 4.0).with_y(car.pos.y);
        car.rot = bevy::math::Quat::IDENTITY;
        car.vel = Vec3::Z * 20.0;
        hold(&mut g, 12, 0);
        assert!(g.enemies[0].dead.is_some() && g.enemies[0].down.is_some());
        hold(&mut g, 90, 0);
        assert_eq!(g.enemies[0].down.map(|d| d.stage), Some(DownStage::Lying));

        let mut g = meeting();
        let at = g.enemies[0].metres();
        g.blast_enemies(at + Vec3::X * 7.0, 5.0, 9.0);
        assert!(g.enemies[0].hearts == HEARTS - 1 && g.enemies[0].down.is_some());
        g.players[0].hearts = 0; // (so that it has nobody to shoot at)
        hold(&mut g, 90, 0);
        assert!(g.enemies[0].is_up(), "{:?}", g.enemies[0].down);
        let at = g.enemies[0].metres();
        g.blast_enemies(at + Vec3::X * 2.0, 5.0, 9.0);
        assert!(g.enemies[0].dead.is_some());
    }

    #[test]
    fn there_are_only_so_many() {
        let mut g = meeting();
        while g.enemies.len() < MAX_ENEMIES {
            g.spawn_enemy(0).unwrap();
        }
        assert!(g.spawn_enemy(0).is_err());
        g.hurt_enemy(3, HEARTS, (0, 0));
        g.spawn_enemy(0).unwrap();
        // they spread out, and nothing strange happens to them or when sent
        let mut other = Game::new(g.data.clone());
        for _ in 0..600 {
            g.players[0].hearts = MAX_HEARTS;
            g.tick([UP, 0]);
            assert!(other.restore(&g.snapshot()));
        }
        assert_eq!(other.enemies.len(), g.enemies.len());
    }
}
