//! What is hit by what flies: the guns on the truck, and what bullets do to cars.
//! In metres and Bevy's axes, as in car.rs.

use bevy::math::Vec3;

use crate::car::{in_metres, in_units, Car};
use crate::data::UNITS;
use crate::game::*;

/// Ticks between two shots of the truck's guns, and how far they reach
const GUN_GAP: i32 = 8;
const GUN_RANGE: f32 = 110.0;
/// They turn this much to hit something, as the tangent of the angle
const GUN_TURN: f32 = 0.11;
/// What a bullet takes off a car's health, out of 1000
const PISTOL_HARM: f32 = 75.0;
const GUN_HARM: f32 = 45.0;
/// Seconds a bullet's trail is seen
pub const TRACER_TIME: f32 = 0.09;

/// Somebody or something that can be hit
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Target {
    Player(usize),
    Enemy(usize),
    Monster(usize),
    /// by its place among the cars
    Car(usize),
}

/// How far along a line a box is hit
fn box_along(from: Vec3, way: Vec3, lo: Vec3, hi: Vec3) -> Option<f32> {
    let (mut near, mut far) = (0.0f32, f32::MAX);
    for k in 0..3 {
        if way[k].abs() < 1e-6 {
            if from[k] < lo[k] || from[k] > hi[k] {
                return None;
            }
            continue;
        }
        let (a, b) = ((lo[k] - from[k]) / way[k], (hi[k] - from[k]) / way[k]);
        near = near.max(a.min(b));
        far = far.min(a.max(b));
    }
    (near <= far).then_some(near)
}

impl Car {
    /// How far along a line it is hit, in metres
    pub fn hit_along(&self, from: Vec3, way: Vec3) -> Option<f32> {
        let (from, way) = (self.local(from), self.rot.inverse() * way);
        let [body, cabin] = self.handling().boxes();
        let hits = [body, cabin].into_iter().filter_map(|(lo, hi)| box_along(from, way, lo, hi));
        hits.min_by(f32::total_cmp)
    }
}

impl Game {
    /// What a line meets first, and how far away that is, up to "range". It leaves
    /// out a player and a car
    pub fn trace(
        &self,
        from: Vec3,
        way: Vec3,
        range: f32,
        shooter: Option<usize>,
        own: Option<u32>,
    ) -> (f32, Option<Target>) {
        let mut best = (range, None);
        let mut meet = |far: Option<f32>, what: Target| {
            if let Some(far) = far.filter(|&far| far < best.0) {
                best = (far, Some(what));
            }
        };
        let person = |feet: Vec3| {
            box_along(from, way, feet - Vec3::new(0.27, 0.0, 0.27), feet + Vec3::new(0.27, 1.75, 0.27))
        };
        for (i, car) in self.cars.iter().enumerate().filter(|c| Some(c.1.id) != own) {
            meet(car.hit_along(from, way), Target::Car(i));
        }
        for (i, e) in self.enemies.iter().enumerate().filter(|e| e.1.dead.is_none()) {
            meet(person(e.metres()), Target::Enemy(i));
        }
        for (i, m) in self.monsters.iter().enumerate() {
            meet(person(m.metres()), Target::Monster(i));
        }
        for (i, p) in self.players.iter().enumerate() {
            // (who sits inside is behind its doors)
            let covered = self.car_of(p).is_some_and(|car| !car.handling().two_wheels);
            if p.is_playing() && p.hearts > 0 && Some(i) != shooter && !covered {
                meet(person(in_metres(p.px, p.py, p.pz)), Target::Player(i));
            }
        }
        // and then walls
        const STEP: f32 = 0.2;
        let mut far = 0.0;
        while far < best.0 {
            if !self.is_open(from + way * far) {
                return (far, None);
            }
            far += STEP;
        }
        best
    }

    /// Whether a bullet can be there
    pub fn is_open(&self, at: Vec3) -> bool {
        let (x, y, z) = in_units(at);
        self.open_at(x, z, (-y).div_euclid(self.map.height_unit)) && !self.in_desk(at)
    }

    /// Take some of a car's health. Without much left it burns, and then explodes
    pub fn wound_car(&mut self, at: usize, harm: f32) {
        let car = &mut self.cars[at];
        if !car.wreck {
            car.health = (car.health - harm * car.handling().frail).max(0.0);
        }
    }

    /// A bullet strikes something
    fn strike(&mut self, target: Target, at: Vec3, harm: f32, from: (i32, i32)) {
        match target {
            Target::Player(i) => self.hurt(i, 1, from),
            Target::Enemy(i) => self.hurt_enemy(i, 1, from),
            Target::Monster(i) => self.stun_monster(i),
            Target::Car(i) => {
                self.wound_car(i, harm);
                self.cars[i].scratch(at, 0.05);
            }
        }
    }

    /// Whether a shot of the pistol hits a car, before anything that is "near" units
    /// away. Level shots go at it from the hip, or they would pass over most
    pub fn shoot_car(&mut self, index: usize, eye: Vec3, way: Vec3, level: bool, near: f32) -> bool {
        let p = &self.players[index];
        let chest = in_metres(p.px, p.py - p.chest(), p.pz);
        let (x, _, z) = (eye.x as i32, 0, eye.z as i32);
        let eye = in_metres(x, eye.y as i32, z);
        let way = (way * Vec3::new(1.0, -1.0, -1.0)).normalize_or(Vec3::Z);
        let straight = (way * Vec3::new(1.0, 0.0, 1.0)).normalize_or(Vec3::Z);
        let (from, way) = if level { (chest - Vec3::Y * 0.7, straight) } else { (eye, way) };
        let behind = (chest - from).dot(way).max(0.0);
        let hits = self.cars.iter().enumerate().filter_map(|(i, car)| {
            let far = car.hit_along(from, way).filter(|&far| far > behind)?;
            let at = from + way * far;
            let away = (at - chest).length() * UNITS;
            let reached = away < near.min(SHOT_RANGE) && self.trace_clear(chest, at);
            reached.then_some((i, at, away))
        });
        let Some((i, at, _)) = hits.min_by(|a, b| a.2.total_cmp(&b.2)) else { return false };
        let from = (self.players[index].px, self.players[index].pz);
        self.strike(Target::Car(i), at, PISTOL_HARM, from);
        true
    }

    /// Whether there is no wall between two places
    pub fn trace_clear(&self, from: Vec3, to: Vec3) -> bool {
        let steps = (from.distance(to) / 0.2) as i32 + 1;
        (1..steps).all(|i| self.is_open(from.lerp(to, i as f32 / steps as f32)))
    }

    /// The truck's guns, one after the other, for as long as its driver shoots
    pub fn fire_guns(&mut self) {
        for i in 0..self.cars.len() {
            let car = &mut self.cars[i];
            car.gun = (car.gun - DT).max(0);
            let guns = car.handling().guns;
            let (Some(driver), 0) = (car.driver(), car.gun) else { continue };
            let p = &self.players[driver];
            if guns.is_empty() || car.wreck || p.entry.is_some() || !p.is_shooting() {
                continue;
            }
            car.gun = GUN_GAP;
            car.barrel = (car.barrel + 1) % guns.len();
            let car = self.cars[i].clone();
            let muzzle = car.point(guns[car.barrel]);
            let way = self.take_aim(&car, driver, muzzle);
            let (far, target) = self.trace(muzzle, way, GUN_RANGE, Some(driver), Some(car.id));
            let end = muzzle + way * far;
            let from = in_units(muzzle);
            self.sounds.push((Sound::Shot, [from.0, from.1, from.2]));
            self.tracers.push((muzzle, end, 0.0));
            if let Some(target) = target {
                self.strike(target, end, GUN_HARM, (from.0, from.2));
            }
        }
    }

    /// Straight ahead, or a little to one side at what is nearest to that
    fn take_aim(&self, car: &Car, driver: usize, muzzle: Vec3) -> Vec3 {
        let ahead = car.forward();
        let enemies = self.enemies.iter().filter(|e| e.dead.is_none()).map(|e| e.metres() + Vec3::Y);
        let others = self
            .players
            .iter()
            .enumerate()
            .filter(|(i, p)| *i != driver && p.is_playing() && p.hearts > 0 && p.car != Some(car.id));
        let others = others.map(|(_, p)| in_metres(p.px, p.py, p.pz) + Vec3::Y);
        let cars = self.cars.iter().filter(|c| c.id != car.id && !c.wreck).map(|c| c.point(Vec3::Y * 0.3));
        let offs = enemies.chain(others).chain(cars).filter_map(|at| {
            let to = at - muzzle;
            let along = to.dot(ahead);
            let off = (to - ahead * along).length() / along.max(0.1);
            let seen = along > 1.0 && off < GUN_TURN && along < GUN_RANGE && self.trace_clear(muzzle, at);
            seen.then_some((off, to.normalize()))
        });
        offs.min_by(|a, b| a.0.total_cmp(&b.0)).map_or(ahead, |t| t.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::car::{BURNS, HEALTH};
    use crate::data::GameData;

    fn hold(g: &mut Game, ticks: usize, held: u32) {
        for _ in 0..ticks {
            g.tick([held, 0]);
        }
    }

    /// Player 1 on the road, with a car of some kind by them
    fn with_car(kind: usize) -> Game {
        let mut g = Game::new(GameData::shared());
        hold(&mut g, 1, CROSS);
        hold(&mut g, 1, 0);
        g.spawn_car(0, kind).unwrap();
        hold(&mut g, 20, 0);
        g
    }

    fn sit(g: &mut Game) {
        let id = g.cars[0].id;
        g.cars[0].seats[0] = Some(0);
        g.players[0].sit(id);
    }

    #[test]
    fn lines_meet_boxes() {
        let (lo, hi) = (Vec3::splat(-1.0), Vec3::ONE);
        assert_eq!(box_along(Vec3::new(-5.0, 0.0, 0.0), Vec3::X, lo, hi), Some(4.0));
        assert_eq!(box_along(Vec3::new(-5.0, 2.0, 0.0), Vec3::X, lo, hi), None);
        assert_eq!(box_along(Vec3::new(5.0, 0.0, 0.0), Vec3::X, lo, hi), None);
        assert_eq!(box_along(Vec3::ZERO, Vec3::X, lo, hi), Some(0.0));
    }

    #[test]
    fn a_car_shot_too_often_burns_and_explodes() {
        for kind in [0, 1, 2, 3, 4] {
            let mut g = with_car(kind);
            let at = g.cars[0].pos;
            let mut shots = 0;
            while !g.cars[0].on_fire() {
                // (aimed from beside it)
                let from = at + Vec3::new(3.0, 1.0, 0.0);
                let way = (at - from).normalize();
                let (far, target) = g.trace(from, way, 50.0, Some(0), None);
                assert_eq!(target, Some(Target::Car(0)), "{kind}");
                g.strike(Target::Car(0), from + way * far, PISTOL_HARM, (0, 0));
                shots += 1;
                assert!(shots < 30);
            }
            assert!(shots > 5 && g.cars[0].health < BURNS && g.cars[0].damage() > 0.05, "{kind}: {shots}");
            g.players[0].hearts = MAX_HEARTS;
            hold(&mut g, 120, 0);
            assert!(!g.cars[0].wreck, "it takes a moment");
            hold(&mut g, 60, 0);
            assert!(g.cars[0].wreck && g.cars[0].health == 0.0, "{kind}");
        }
    }

    #[test]
    fn the_pistol_hits_cars() {
        let mut g = with_car(0);
        // turned to it
        let to = g.cars[0].pos - in_metres(g.players[0].px, g.players[0].py, g.players[0].pz);
        let yaw = ((-to.x).atan2(to.z) * 4096.0 / std::f32::consts::TAU) as i32 & 4095;
        g.players[0].face(yaw);
        hold(&mut g, 30, 0);
        g.players[0].equipped = true;
        hold(&mut g, 40, 0);
        for _ in 0..4 {
            hold(&mut g, 14, R2);
            hold(&mut g, 1, R2 | FIRE);
        }
        println!("{}", g.cars[0].health);
        assert!(g.cars[0].health < HEALTH - 150.0);
    }

    #[test]
    fn the_truck_shoots() {
        let mut g = with_car(3);
        g.spawn_enemy(0).unwrap();
        sit(&mut g);
        hold(&mut g, 20, 0);
        assert!(g.tracers.is_empty());
        // an enemy in front of it
        let ahead = g.cars[0].point(Vec3::new(0.0, 0.0, 12.0));
        let (x, _, z) = in_units(ahead);
        g.enemies[0].place(x, z);
        let before = g.sounds.len();
        hold(&mut g, 2, FIRE);
        assert!(!g.tracers.is_empty() && g.sounds.len() >= before);
        let mut other = Game::new(g.data.clone());
        assert!(other.restore(&g.snapshot()) && other.tracers.len() == g.tracers.len());
        hold(&mut g, 60, FIRE);
        assert!(g.enemies.is_empty() || g.enemies[0].dead.is_some());
        // nobody else's car has guns
        let mut g = with_car(2);
        sit(&mut g);
        hold(&mut g, 30, FIRE);
        assert!(g.tracers.is_empty());
    }

    #[test]
    fn a_motorbike_stands_and_throws_its_rider_off() {
        let mut g = with_car(4);
        hold(&mut g, 200, 0);
        assert!(g.cars[0].up().y > 0.98, "it fell over");
        g.cars[0].rot *= bevy::math::Quat::from_rotation_z(1.5);
        g.cars[0].pos.y += 0.2;
        hold(&mut g, 60, 0);
        sit(&mut g);
        hold(&mut g, 60, 0);
        println!("up {}", g.cars[0].up().y);
        assert!(g.cars[0].up().y > 0.9, "picked up again");
        assert!(g.cars[0].rider(0).is_some() && !g.poses[0].body.is_empty());
        g.cars[0].vel = g.cars[0].forward() * 20.0;
        let mut thrown = false;
        for _ in 0..200 {
            hold(&mut g, 1, UP);
            thrown |= g.players[0].car.is_none() && g.players[0].down.is_some();
        }
        assert!(thrown && g.players[0].hearts < MAX_HEARTS);
    }
}
