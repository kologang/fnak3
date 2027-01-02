//! The monster. It always knows where everybody is, finds a way there, and whoever it
//! touches starts the level again with all the others. Bullets only stop it for a moment.

use std::collections::VecDeque;

use bevy::math::Vec3;

use crate::car::in_metres;
use crate::data::V3;
use crate::enemy::{off_by, towards, Route};
use crate::game::*;
use crate::nav::Spot;
use crate::wire::wire;

pub const MAX_MONSTERS: usize = 4;
/// In units per 60th of a second: who runs does 20
const SPEED: i32 = 25;
/// Up walls, where there is no other way
const CLIMB: i32 = 5;
/// How close it has to come, along the floor and up or down
const TOUCH: f32 = 125.0;
const TALL: i32 = 480;
/// and to somebody's car, in metres
const TOUCH_CAR: f32 = 0.5;
/// 60ths of a second that a hit stops it, and that it waits when it has just come
pub const STUN: i32 = 180;
const WAITS: i32 = 60;
/// What a fence or a car in the way costs, in tenths of a square
const FENCE: u32 = 900;
const PARKED: u32 = 250;

#[derive(Clone, Debug)]
pub struct Monster {
    fx: i32,
    fz: i32,
    pub y: i32,
    pub floor: i32,
    fall_speed: i32,
    pub yaw: i32,
    /// how long it is there
    pub age: i32,
    pub stun: i32,
    /// it moved in the last tick
    pub walking: bool,
    rethink: i32,
    route: Route<Spot>,
}

wire!(Monster { fx, fz, y, floor, fall_speed, yaw, age, stun, walking, rethink, route });

impl Monster {
    pub fn x(&self) -> i32 {
        self.fx >> 12
    }

    pub fn z(&self) -> i32 {
        self.fz >> 12
    }

    pub fn feet(&self) -> V3 {
        [self.x(), self.y, self.z()]
    }

    pub fn metres(&self) -> Vec3 {
        in_metres(self.x(), self.y, self.z())
    }

    pub fn makes_sense(&self) -> bool {
        let small = |v: i32| (-(1 << 20)..1 << 20).contains(&v);
        [self.x(), self.z(), self.y, self.floor, self.fall_speed, self.yaw, self.rethink]
            .into_iter()
            .all(small)
            && (0..=STUN).contains(&self.stun)
            && (0..=1 << 20).contains(&self.age)
    }
}

impl Game {
    /// Put one on the floor nearest to a place
    pub fn monster_from(&mut self, x: i32, z: i32) {
        if let Some(node) = self.map.nav.nearest(x, z, 0) {
            let at = self.map.nav.spot(node);
            self.add_monster(at, 0);
        }
    }

    fn add_monster(&mut self, (x, z, floor): Spot, yaw: i32) {
        self.monsters.push(Monster {
            fx: x * 4096,
            fz: z * 4096,
            y: -self.surface(x, z, floor),
            floor,
            fall_speed: 0,
            yaw,
            age: 0,
            stun: 0,
            walking: false,
            rethink: 0,
            route: Route::default(),
        });
    }

    /// Put one a few steps in front of a player
    pub fn spawn_monster(&mut self, index: usize) -> Result<(), String> {
        if self.monsters.len() >= MAX_MONSTERS {
            return Err("Too many monsters".into());
        }
        let (x, z, floor) = self.room_before(index).ok_or("No room for a monster here")?;
        let p = &self.players[index];
        let yaw = towards(p.px - x, p.pz - z);
        self.add_monster((x, z, floor), yaw);
        Ok(())
    }

    /// A bullet or an explosion stops it for a moment
    pub fn stun_monster(&mut self, index: usize) {
        let monster = &mut self.monsters[index];
        monster.stun = STUN;
        let [x, y, z] = monster.feet();
        self.sounds.push((Sound::Hurt, [x, y - 300, z]));
    }

    pub fn update_monsters(&mut self, dt: i32) {
        // (another computer does this for a guest, and it is over once it has somebody)
        if self.is_guest() || self.story.caught > 0 || self.monsters.is_empty() {
            return;
        }
        let mut monsters = std::mem::take(&mut self.monsters);
        let mut may_search = true;
        for m in &mut monsters {
            m.age = (m.age + dt).min(1 << 20);
            m.walking = false;
            if m.stun > 0 {
                m.stun = (m.stun - dt).max(0);
                continue;
            }
            if !self.ai || m.age < WAITS || self.story.caught > 0 {
                continue;
            }
            let here = m.metres();
            let hunted = (0..PLAYERS).filter(|&i| {
                let p = &self.players[i];
                p.is_playing() && p.hearts > 0 && p.intro == 0
            });
            let away = |i: usize| {
                let p = &self.players[i];
                in_metres(p.px, p.py, p.pz).distance(here)
            };
            let Some(who) = hunted.min_by(|&a, &b| away(a).total_cmp(&away(b))) else { continue };
            self.hunt(m, who, &mut may_search, dt);
            if self.touches(m, who) {
                self.hurt(who, MAX_HEARTS, (m.x(), m.z()));
                self.story.caught = 1;
            }
        }
        self.monsters = monsters;
    }

    fn touches(&self, m: &Monster, who: usize) -> bool {
        let p = &self.players[who];
        if p.noclip {
            return false;
        }
        if let Some(car) = self.car_of(p) {
            let middle = (m.y - car_height(car)).abs() < TALL;
            return middle && car.distance(m.metres()) < TOUCH_CAR;
        }
        let (dx, dz) = ((p.px - m.x()) as f32, (p.pz - m.z()) as f32);
        dx.hypot(dz) < TOUCH && (p.py - m.y).abs() < TALL
    }

    /// The way to somebody, over whatever there is
    fn way_to(&self, m: &Monster, who: usize) -> VecDeque<Spot> {
        let (nav, p) = (&self.map.nav, &self.players[who]);
        let mut more = vec![0; nav.squares()];
        for (x, z) in self.standing_fence() {
            if let Some(square) = nav.square(x, z) {
                more[square] = FENCE;
            }
        }
        for car in self.cars.iter().filter(|car| Some(car.id) != p.car) {
            let (cx, _, cz) = crate::car::in_units(car.pos);
            for (a, b) in (-7..=7).flat_map(|a| (-7..=7).map(move |b| (a, b))) {
                let (x, z) = (cx + a * 92, cz + b * 92);
                if car.distance(in_metres(x, 0, z).with_y(car.pos.y)) < 0.45 {
                    if let Some(square) = nav.square(x, z) {
                        more[square] = PARKED;
                    }
                }
            }
        }
        let feet = (-p.py).div_euclid(self.map.height_unit);
        match (nav.nearest(m.x(), m.z(), m.floor), nav.nearest(p.px, p.pz, feet)) {
            (Some(from), Some(to)) => nav.way(from, to, &more).into(),
            _ => VecDeque::new(),
        }
    }

    fn hunt(&mut self, m: &mut Monster, who: usize, may_search: &mut bool, dt: i32) {
        let p = &self.players[who];
        let to = (p.px, p.pz);
        let away = ((to.0 - m.x()) as f32).hypot((to.1 - m.z()) as f32);
        let here = |m: &Monster| (m.x(), m.z(), m.floor);
        m.rethink -= dt;
        // Straight to them, if nothing is in between
        let level = (p.py - m.y).abs() < TALL;
        if level && away < 2500.0 && p.car.is_none() && self.straight(here(m), to) {
            let floor = self.floor_from(to.0, to.1, m.floor);
            m.route.0 = VecDeque::from([(to.0, to.1, floor)]);
            m.rethink = 0;
        } else if m.rethink <= 0 && *may_search {
            *may_search = false;
            m.route.0 = self.way_to(m, who);
            // (more often when they are near)
            m.rethink = (away as i32 / 100).clamp(8, 60);
        }
        // Cut corners
        for _ in 0..3 {
            let Some(&(x, z, floor)) = m.route.0.get(1) else { break };
            if (floor - m.floor).abs() > 12 || !self.straight(here(m), (x, z)) {
                break;
            }
            m.route.0.pop_front();
        }

        let unit = self.map.height_unit;
        let mut left = (SPEED * dt) as f32;
        while let Some(&(x, z, floor)) = m.route.0.front() {
            let (dx, dz) = (x - m.x(), z - m.z());
            let far = (dx as f32).hypot(dz as f32);
            if far < 2.0 {
                m.floor = floor;
                m.route.0.pop_front();
                continue;
            }
            if left < 1.0 {
                break;
            }
            let way = towards(dx, dz);
            m.yaw = (m.yaw + off_by(m.yaw, way).clamp(-110 * dt, 110 * dt)) & 4095;
            // Up first, where it has to climb
            let top = -self.surface(x, z, floor);
            if m.y - top > 6 * unit {
                m.y = (m.y - CLIMB * dt).max(top);
                (m.fall_speed, m.walking) = (0, true);
                if m.y - top <= 6 * unit {
                    (m.y, m.floor) = (top, floor);
                }
                return;
            }
            // A gate in the way is for opening
            let (ax, az) = (m.x() + dx.signum() * 150, m.z() + dz.signum() * 30);
            if self.gate != Gate::Open && (self.in_gate(ax, m.z()) || self.in_gate(ax, az)) {
                if self.gate == Gate::Closed {
                    (self.gate, self.gate_time) = (Gate::Opening, 0);
                }
                break;
            }
            let part = (left / far).min(1.0);
            m.fx += (dx as f32 * part * 4096.0) as i32;
            m.fz += (dz as f32 * part * 4096.0) as i32;
            left -= far * part;
            m.walking = true;
            // (still over the edge of what it climbed it does not fall back)
            let under = self.floor_from(m.x(), m.z(), m.floor);
            if under != BLOCKED && under + 5 >= floor.min(m.floor) {
                m.floor = under;
            }
        }

        let ground = -self.surface(m.x(), m.z(), m.floor);
        if m.fall_speed == 0 && ground - m.y <= 6 * unit {
            m.y = ground;
            return;
        }
        for _ in 0..dt {
            m.fall_speed += 10;
            m.y += m.fall_speed >> 4;
        }
        if m.y >= ground {
            (m.y, m.fall_speed) = (ground, 0);
        }
    }
}

/// Where the floor under a car is, about
fn car_height(car: &crate::car::Car) -> i32 {
    crate::car::in_units(car.pos - Vec3::Y * 0.3).1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::run;
    use crate::data::GameData;

    fn hold(g: &mut Game, ticks: usize, held: u32) {
        for _ in 0..ticks {
            g.tick([held, 0]);
        }
    }

    fn playing() -> Game {
        let mut g = Game::new(GameData::shared());
        g.tick([CROSS, 0]);
        hold(&mut g, 2, 0);
        g.party = true;
        g
    }

    /// Ticks until the monster has player 1
    fn until_caught(g: &mut Game, most: usize) -> Option<usize> {
        (0..most).find(|_| {
            g.tick([0; 2]);
            g.story.caught > 0
        })
    }

    #[test]
    fn it_comes_from_its_place_to_wherever_one_is() {
        let map = GameData::shared().map.clone();
        let step = map.nav.squares();
        let mut slowest = std::time::Duration::ZERO;
        // at the start, by the PC, and all over the place
        let spots = [(map.spawn_x, map.spawn_z), (10330, 1088), (1507, -7609), (-5000, 500), (18000, 700)];
        for (k, (x, z)) in spots.into_iter().enumerate() {
            let mut g = playing();
            let node = map.nav.nearest(x, z, [0, 0, 0, 80, 40][k]).unwrap();
            g.stand(0, map.nav.spot(node));
            g.monster_from(map.spawn_x - 29000, map.spawn_z - 6500);
            let mut ticks = 0;
            while g.story.caught == 0 && ticks < 3000 {
                let now = std::time::Instant::now();
                g.tick([0; 2]);
                slowest = slowest.max(now.elapsed());
                ticks += 1;
            }
            println!("{k}: caught after {} s", ticks / 30);
            assert!(g.story.caught > 0 && g.players[0].hearts == 0, "{k}: {:?}", g.monsters[0].feet());
        }
        println!("{step} squares, slowest tick {slowest:?}");
    }

    #[test]
    fn it_is_faster_than_who_runs() {
        let mut g = playing();
        let (x, z) = (g.map.spawn_x, g.map.spawn_z);
        g.add_monster((x + 200, z, 0), 0);
        g.players[0].hearts = MAX_HEARTS;
        g.stand(0, (x - 1000, z + 1500, 0));
        hold(&mut g, WAITS as usize / 2 + 1, 0);
        let before = g.monsters[0].feet();
        hold(&mut g, 6, 0);
        let now = g.monsters[0].feet();
        let gone = ((now[0] - before[0]) as f32).hypot((now[2] - before[2]) as f32);
        assert!((gone - (SPEED * DT * 6) as f32).abs() < 15.0, "{gone}");
    }

    #[test]
    fn bullets_and_rockets_stop_it_for_a_while() {
        let mut g = playing();
        run(&mut g, 0, "spawn monster").unwrap();
        g.ai = false;
        g.players[0].equipped = true;
        hold(&mut g, 60, R2);
        let to = towards(g.monsters[0].x() - g.players[0].px, g.monsters[0].z() - g.players[0].pz);
        g.players[0].face(to);
        hold(&mut g, 30, R2);
        hold(&mut g, 1, R2 | FIRE);
        assert!(g.monsters[0].stun > STUN - 5, "{}", g.monsters[0].stun);
        g.ai = true;
        let at = g.monsters[0].feet();
        hold(&mut g, STUN as usize / 2 - 5, 0);
        assert!(g.monsters[0].feet() == at && g.players[0].hearts == MAX_HEARTS);
        assert!(until_caught(&mut g, 90).is_some());
        let middle = g.monsters[0].metres();
        let shock = crate::rocket::Shock { deadly: 2.0, harmful: 5.0, crushing: 0.5, push: 1.0 };
        g.shock(middle + Vec3::X * 3.0, None, shock);
        assert!(g.monsters.len() == 1 && g.monsters[0].stun == STUN);
    }

    #[test]
    fn who_sits_in_a_car_is_not_safe() {
        let mut g = playing();
        g.spawn_car(0, 2).unwrap();
        hold(&mut g, 20, 0);
        g.cars[0].seats[0] = Some(0);
        let id = g.cars[0].id;
        g.players[0].sit(id);
        hold(&mut g, 2, 0);
        let car = crate::car::in_units(g.cars[0].pos);
        g.monster_from(car.0 - 1500, car.2);
        assert!(until_caught(&mut g, 300).is_some(), "{:?}", g.monsters[0].feet());
    }

    #[test]
    fn a_low_wall_can_be_jumped_over_and_it_goes_round() {
        // the one behind the house, from X -22538 and Z -3945 on the screen
        let mut g = playing();
        let (x, z) = (g.map.spawn_x - 22538, g.map.spawn_z - 3945);
        let beyond = -36 * 229;
        let run_at_it = |g: &mut Game, jumps: bool| {
            g.stand(0, (x, z, 0));
            g.players[0].face(0);
            for i in 0..90 {
                g.tick([UP | if jumps && i % 20 == 8 { JUMP } else { 0 }, 0]);
            }
            println!("{jumps}: {} {} {}", g.players[0].px, g.players[0].py, g.players[0].pz);
            g.players[0].pz < beyond
        };
        assert!(!run_at_it(&mut g, false), "one cannot walk through it");
        assert!(run_at_it(&mut g, true), "one can jump over it");
        // straight through the wall it would be there at once
        let (px, pz, floor) = (g.players[0].px, g.players[0].pz, g.players[0].height);
        g.add_monster((x, z, 0), 0);
        g.stand(0, (px, pz, floor));
        let far = ((px - x) as f32).hypot((pz - z) as f32);
        let ticks = until_caught(&mut g, 1500).expect("it finds the way");
        println!("{far} away, caught after {ticks} ticks");
        assert!(ticks as f32 > WAITS as f32 / 2.0 + 2.0 * far / (SPEED * DT) as f32, "{ticks} {far}");
    }

    #[test]
    fn jumping_leads_past_the_fence_nowhere_that_walking_does_not() {
        let mut g = playing();
        g.ai = false;
        let inside = g.map.gate_x0 - 600;
        let x = g.map.gate_x1 + 500;
        let low = g.map.grid_z0 + 60;
        let high = g.map.grid_z0 + g.map.grid_h * g.map.grid_cell_mm / 16 - 60;
        let (mut walked, mut jumped, mut tried) = (Vec::new(), Vec::new(), 0);
        for z in (low..high).step_by(90) {
            let floor = g.floor_from(x, z, 0);
            if floor == BLOCKED {
                continue;
            }
            tried += 1;
            for (jumps, past) in [(false, &mut walked), (true, &mut jumped)] {
                g.gate = Gate::Closed;
                g.stand(0, (x, z, floor));
                g.players[0].face(1024);
                for i in 0..70 {
                    g.tick([UP | RUN | if jumps && i % 16 == 5 { JUMP } else { 0 }, 0]);
                }
                if g.players[0].px <= inside {
                    past.push(z);
                }
            }
        }
        let new: Vec<_> = jumped.iter().filter(|z| !walked.contains(z)).collect();
        println!(
            "{tried} tried, walked {}, jumped {}, only by jumping {new:?}, gate {}..{}",
            walked.len(),
            jumped.len(),
            g.map.gate_z0,
            g.map.gate_z1
        );
        println!("walked {walked:?}");
        assert!(tried > 100 && new.is_empty());
    }

    #[test]
    fn commands_bring_it_and_stop_everybody() {
        let mut g = playing();
        g.party = false;
        assert!(run(&mut g, 0, "spawn monster").is_err() && run(&mut g, 0, "ai 0").is_err() && g.ai);
        run(&mut g, 0, "sv_cheats 1").unwrap();
        run(&mut g, 0, "ai 0").unwrap();
        for line in ["spawn monster", "spawn npc monster", "spawn npc 2"] {
            run(&mut g, 0, line).unwrap();
        }
        for line in ["spawn enemy", "spawn npc enemy", "spawn npc 1"] {
            run(&mut g, 0, line).unwrap();
        }
        assert!(g.monsters.len() == 3 && g.enemies.len() == 3);
        assert!(run(&mut g, 0, "spawn npc 3").is_err() && run(&mut g, 0, "ai 2").is_err());
        let at: Vec<V3> = g.monsters.iter().map(Monster::feet).collect();
        hold(&mut g, 200, 0);
        assert!(g.monsters.iter().map(Monster::feet).eq(at) && g.players[0].hearts == MAX_HEARTS);
        let mut there = Game::new(GameData::shared());
        assert!(there.restore(&g.snapshot()) && !there.ai && there.monsters.len() == 3);
        // (it does not stay that way without cheats)
        run(&mut g, 0, "sv_cheats 0").unwrap();
        assert!(g.ai && until_caught(&mut g, 200).is_some());
    }
}
