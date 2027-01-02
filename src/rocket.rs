//! The RPG's rockets: how they fly, and what they do where they end.
//! In metres and Bevy's axes, as in car.rs.

use bevy::math::Vec3;

use crate::car::{in_metres, in_units, TICK};
use crate::fence;
use crate::game::*;
use crate::guns::Target;
use crate::wire::wire;

/// Metres a second, as it leaves and at most, and how fast it gets there
const SLOW: f32 = 24.0;
const FAST: f32 = 62.0;
const PUSH: f32 = 80.0;
/// Seconds until one goes off by itself
const BURNS_OUT: f32 = 5.0;
/// How far the explosion kills, and how far it hurts
const DEADLY: f32 = 3.0;
const HARMFUL: f32 = 7.0;
/// What it takes off a vehicle's health right next to it, out of 1000
const HARM: f32 = 900.0;
/// How far the crosshair is looked along for something to hit
const SIGHTED: f32 = 150.0;
pub const MAX_ROCKETS: usize = 8;

/// On its way
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rocket {
    pub pos: Vec3,
    pub way: Vec3,
    /// which player's it is
    pub owner: usize,
    /// in seconds
    pub age: f32,
    /// how far it has come
    pub gone: f32,
}

wire!(Rocket { pos, way, owner, age, gone });

impl Rocket {
    pub fn makes_sense(&self) -> bool {
        self.owner < PLAYERS
            && self.pos.is_finite()
            && self.pos.abs().max_element() < 1e5
            && (self.way.length() - 1.0).abs() < 0.01
            && (0.0..60.0).contains(&self.age)
            && (0.0..1e5).contains(&self.gone)
    }
}

/// What an explosion does: how far away it kills, hurts, and destroys vehicles, and
/// how hard it throws things about
pub struct Shock {
    pub deadly: f32,
    pub harmful: f32,
    pub crushing: f32,
    pub push: f32,
}

impl Game {
    /// Fire a player's rocket at what is under their crosshair
    pub fn launch(&mut self, index: usize) {
        let p = &self.players[index];
        let (eye, way) = self.sight_line(p);
        let eye = in_metres(eye.x as i32, eye.y as i32, eye.z as i32);
        let way = (way * Vec3::new(1.0, -1.0, -1.0)).normalize_or(Vec3::Z);
        let chest = in_metres(p.px, p.py - p.chest() - 30, p.pz);
        let mouth = if p.in_first() {
            let right = way.cross(Vec3::Y).normalize_or(Vec3::X);
            eye + way * 0.8 + right * 0.16 - Vec3::Y * 0.08
        } else {
            let [x, y, z] = self.muzzle(index);
            in_metres(x, y, z)
        };
        // (not from behind a wall or fence that one stands right in front of)
        let out = mouth - chest;
        let past = self.fence_along(chest, out.normalize_or(way)).is_some_and(|far| far < out.length());
        let from = if self.trace_clear(chest, mouth) && !past { mouth } else { chest };
        // what is there, past whoever fires: the camera is behind them
        let start = eye + way * ((chest - eye).dot(way).max(0.0) + 0.3);
        let (far, _) = self.rocket_trace(start, way, SIGHTED, index);
        let to = (start + way * far - from).normalize_or(way);
        let way = if far > 1.5 && to.dot(way) > 0.5 { to } else { way };
        if self.rockets.len() >= MAX_ROCKETS {
            self.rockets.remove(0);
        }
        let (x, y, z) = in_units(from);
        self.sounds.push((Sound::Launch, [x, y, z]));
        self.rockets.push(Rocket { pos: from, way, owner: index, age: 0.0, gone: 0.0 });
    }

    /// What a rocket meets first. Bullets go through the wire mesh fence, but it does not
    fn rocket_trace(&self, from: Vec3, way: Vec3, range: f32, owner: usize) -> (f32, Option<Target>) {
        let met = self.trace(from, way, range, Some(owner), None);
        match self.fence_along(from, way) {
            Some(far) if far < met.0 => (far, None),
            _ => met,
        }
    }

    /// Move all rockets on by a tick
    pub fn fly_rockets(&mut self) {
        let mut ended = Vec::new();
        let mut flying = std::mem::take(&mut self.rockets);
        flying.retain_mut(|rocket| {
            let step = (SLOW + PUSH * rocket.age).min(FAST) * TICK;
            // (its nose is ahead of it)
            let (far, target) = self.rocket_trace(rocket.pos, rocket.way, step + 0.2, rocket.owner);
            let hits = far < step + 0.2;
            rocket.pos += rocket.way * far.min(step);
            rocket.gone += far.min(step);
            rocket.age += TICK;
            if hits || rocket.age > BURNS_OUT {
                // (a little before the wall, or that would be in the way)
                ended.push((rocket.pos - rocket.way * 0.1, target));
                return false;
            }
            true
        });
        self.rockets = flying;
        for (at, target) in ended {
            self.burst(at, target);
        }
    }

    /// A rocket goes off. It destroys a vehicle it hits, and kills those close by
    fn burst(&mut self, at: Vec3, target: Option<Target>) {
        let from = in_units(at);
        self.sounds.push((Sound::Boom, [from.0, from.1, from.2]));
        self.blasts.push((at, 0.0));
        self.shock(at, target, Shock { deadly: DEADLY, harmful: HARMFUL, crushing: 0.5, push: 1.0 });
    }

    /// What an explosion does to everything around it. What it has hit, if anything,
    /// does not survive it
    pub fn shock(&mut self, at: Vec3, target: Option<Target>, shock: Shock) {
        let Shock { deadly, harmful, crushing, push } = shock;
        let from = in_units(at);
        let map = self.map.clone();
        fence::blow_down(&mut self.fences, &map.fences, at, deadly + 1.0);
        self.blast_enemies(at, deadly, harmful);
        for i in 0..self.monsters.len() {
            if self.monsters[i].metres().distance(at) < harmful {
                self.stun_monster(i);
            }
        }

        let mut destroyed = Vec::new();
        for i in 0..self.cars.len() {
            let away = self.cars[i].distance(at);
            if away >= harmful {
                continue;
            }
            let force = 1.0 - away / harmful;
            if (target == Some(Target::Car(i)) || away < crushing) && !self.cars[i].wreck {
                destroyed.push(self.cars[i].id);
                continue;
            }
            self.wound_car(i, HARM * force);
            let car = &mut self.cars[i];
            let way = (car.pos - at).normalize_or(Vec3::Y);
            car.vel += (way * 5.0 + Vec3::Y * 2.5) * force * push;
            car.scratch(at, 0.5 * force);
        }

        for i in 0..PLAYERS {
            let p = &self.players[i];
            // (the doors are in between, and what happens to the car is seen to above)
            let covered = self.car_of(p).is_some_and(|car| !car.handling().two_wheels);
            if !p.is_playing() || p.hearts <= 0 || p.noclip || covered {
                continue;
            }
            let (feet, yaw) = (in_metres(p.px, p.py, p.pz), p.yaw);
            let middle = at.clamp(feet, feet + Vec3::Y * 1.7);
            let away = middle.with_x(feet.x).with_z(feet.z).distance(at);
            if away >= harmful {
                continue;
            }
            let force = 1.0 - away / harmful;
            let deadly = away < deadly || target == Some(Target::Player(i));
            self.hurt(i, if deadly { MAX_HEARTS } else { 2 }, (from.0, from.2));
            if self.players[i].hearts > 0 {
                self.leave_car(i, true);
                let way = (feet - at).with_y(0.0).normalize_or(Vec3::X);
                let speed = way * (2.0 + 7.0 * force * push) + Vec3::Y * (2.0 + 4.0 * force);
                let (down, yaw) = Self::thrown(speed, yaw);
                self.knock_over(i, down, yaw);
            }
        }
        for id in destroyed {
            self.explode(id);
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

    /// With the RPG on the shoulder, at the start
    fn armed() -> Game {
        let mut g = Game::new(GameData::shared());
        g.tick([CROSS, 0]);
        hold(&mut g, 2, 0);
        g.players[0].give(RPG).unwrap();
        for button in [ITEMS, CROSS] {
            hold(&mut g, 1, button);
            hold(&mut g, 2, 0);
        }
        assert!(g.players[0].equipped && g.players[0].weapon == RPG);
        hold(&mut g, 60, 0);
        g
    }

    #[test]
    fn a_rocket_flies_and_goes_off() {
        for first in [false, true] {
            let mut g = armed();
            g.players[0].first = first;
            hold(&mut g, 30, R2);
            hold(&mut g, 1, R2 | FIRE);
            assert!(g.rockets.len() == 1 && g.heard(Sound::Launch) && g.rockets[0].makes_sense());
            let way = g.rockets[0].way;
            assert!(
                way.dot(
                    in_metres(
                        -crate::math::isin(g.players[0].cam_yaw),
                        0,
                        -crate::math::icos(g.players[0].cam_yaw)
                    )
                    .normalize()
                ) > 0.9
            );
            // no other before it is loaded again, and then there is
            hold(&mut g, 1, R2);
            hold(&mut g, 1, R2 | FIRE);
            assert_eq!(g.players[0].fire_time, 4);
            let mut boom = false;
            for _ in 0..(RELOAD / DT + 5) {
                hold(&mut g, 1, R2);
                boom |= g.heard(Sound::Boom);
            }
            assert!(boom && g.rockets.is_empty());
            let hearts = g.players[0].hearts;
            hold(&mut g, 1, R2 | FIRE);
            assert!(g.rockets.len() == 1 && hearts > 0, "{hearts}");
            // and a third one, but then there is none in it
            hold(&mut g, RELOAD as usize, R2);
            assert!(g.players[0].ammo(RPG) == "1/0" && g.poses[0].loaded);
            g.players[0].hearts = MAX_HEARTS;
            hold(&mut g, 1, R2 | FIRE);
            hold(&mut g, RELOAD as usize, R2);
            g.players[0].hearts = MAX_HEARTS;
            hold(&mut g, 1, R2 | FIRE);
            assert!(g.rockets.is_empty() && g.players[0].ammo(RPG) == "0/0" && !g.poses[0].loaded);
            // until they get more
            g.players[0].give(RPG).unwrap();
            hold(&mut g, RELOAD as usize / 2, R2);
            assert!(g.players[0].ammo(RPG) == "1/2" && g.poses[0].loaded);
        }
    }

    #[test]
    fn the_pistol_is_still_there() {
        let mut g = armed();
        for button in [ITEMS, LEFT, CROSS] {
            hold(&mut g, 1, button);
            hold(&mut g, 2, 0);
        }
        assert!(g.players[0].equipped && g.players[0].weapon == PISTOL);
        hold(&mut g, 60, 0);
        hold(&mut g, 30, R2);
        hold(&mut g, 1, R2 | FIRE);
        assert!(g.rockets.is_empty() && g.heard(Sound::Shot));
    }

    #[test]
    fn it_destroys_a_car_and_who_stands_close() {
        let mut g = armed();
        g.spawn_car(0, 2).unwrap();
        hold(&mut g, 60, 0);
        let car = g.cars[0].pos;
        let from = car + Vec3::new(0.0, 0.3, 0.0) - g.cars[0].rot * Vec3::X * 4.0;
        let way = (car - from).normalize();
        // far enough away themselves
        let p = &mut g.players[0];
        p.px -= 3000;
        g.rockets.push(Rocket { pos: from, way, owner: 0, age: 0.0, gone: 0.0 });
        for _ in 0..20 {
            hold(&mut g, 1, 0);
        }
        assert!(g.cars[0].wreck && g.rockets.is_empty());

        // and next to it, others lose some health, and people their lives
        let mut g = armed();
        let p = &g.players[0];
        let at = in_metres(p.px, p.py - 100, p.pz);
        g.burst(at + Vec3::X * 5.0, None);
        assert!(g.players[0].hearts == MAX_HEARTS - 2 && g.players[0].down.is_some());
        g.burst(at + Vec3::X, None);
        assert_eq!(g.players[0].hearts, 0);
    }

    #[test]
    fn they_do_not_pass_the_fence() {
        let mut g = armed();
        // (one that nothing else is in the way of)
        let places = g.map.fences.iter().map(|panel| (panel.base + Vec3::Y, panel.out()));
        let clear = |&(middle, out): &(Vec3, Vec3)| {
            g.trace_clear(middle - out * 2.0, middle + out)
                && g.fence_along(middle - out * 2.0, out).is_some_and(|far| (far - 2.0).abs() < 0.01)
        };
        let (middle, out) = places.into_iter().find(clear).unwrap();
        let from = middle - out * 2.0;
        g.rockets.push(Rocket { pos: from, way: out, owner: 0, age: 0.0, gone: 0.0 });
        hold(&mut g, 10, 0);
        assert!(g.rockets.is_empty() && g.blasts.len() == 1 && g.blasts[0].0.distance(middle) < 0.3);
        assert!(g.fence_along(from, out).is_none_or(|far| far > 2.1), "it has blown that panel down");
    }

    #[test]
    fn rockets_go_over_the_network() {
        let mut g = armed();
        hold(&mut g, 30, R2);
        hold(&mut g, 2, R2 | FIRE);
        let mut there = Game::new(GameData::shared());
        assert!(there.restore(&g.snapshot()));
        assert!(there.rockets == g.rockets && there.rockets.len() == 1);
        g.rockets[0].way = Vec3::ZERO;
        assert!(!there.restore(&g.snapshot()));
    }
}
