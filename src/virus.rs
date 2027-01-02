//! The skibidi virus: it hangs in the air and grows, until somebody or a vehicle
//! touches it. Then it goes off like a nuclear bomb. In metres and Bevy's axes.

use bevy::math::{Quat, Vec3};

use crate::car::{in_metres, in_units, TICK};
use crate::game::*;
use crate::rocket::Shock;
use crate::wire::wire;

/// How far its longest spikes reach at first, how much further they do every
/// second, and at most
const SMALL: f32 = 0.35;
const GROWTH: f32 = 0.3;
const LARGE: f32 = 45.0;
/// How much of that is solid: there is air between the spikes
const SOLID: f32 = 0.85;
/// Over the floor: in front of somebody's belly
const BELLY: f32 = 1.05;
/// Seconds to go through all the colours
const COLOURS_TIME: f32 = 1.5;
pub const MAX_VIRUSES: usize = 8;
/// How far past itself it kills, and how far it hurts
const DEADLY: f32 = 22.0;
const HARMFUL: f32 = 55.0;
/// Seconds until the last of its cloud has gone
pub const NUKE_TIME: f32 = 11.0;
const MAX_NUKES: usize = 4;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Virus {
    pub pos: Vec3,
    /// in seconds
    pub age: f32,
}

/// The explosion of one
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Nuke {
    pub pos: Vec3,
    pub age: f32,
    /// how large the virus was
    pub size: f32,
}

wire!(Virus { pos, age });
wire!(Nuke { pos, age, size });

/// A colour of the rainbow, from 0 to 1 and round again: red, yellow, green, blue, purple
pub fn rainbow(at: f32) -> [f32; 3] {
    [0.0, 4.0, 2.0].map(|k| (((at * 6.0 + k).rem_euclid(6.0) - 3.0).abs() - 1.0).clamp(0.0, 1.0))
}

impl Virus {
    /// The colour it has now: it goes through all of them again and again
    pub fn colour(&self) -> [f32; 3] {
        rainbow(self.age / COLOURS_TIME)
    }

    /// How far its spikes reach from its middle
    pub fn size(&self) -> f32 {
        (SMALL + GROWTH * self.age).min(LARGE)
    }

    pub fn makes_sense(&self) -> bool {
        self.pos.is_finite() && self.pos.abs().max_element() < 1e5 && (0.0..1e7).contains(&self.age)
    }
}

impl Nuke {
    pub fn makes_sense(&self) -> bool {
        self.pos.is_finite()
            && self.pos.abs().max_element() < 1e5
            && (0.0..60.0).contains(&self.age)
            && (0.0..=LARGE).contains(&self.size)
    }

    /// How much it shakes somebody at a place, from 0 to 1
    pub fn shake(&self, at: Vec3) -> f32 {
        let left = (1.0 - self.age / 4.0).max(0.0);
        left * left * (1.0 - at.distance(self.pos) / 220.0).max(0.0)
    }
}

impl Game {
    /// What a virus touches
    fn virus_meets(&self, virus: &Virus) -> bool {
        let reach = virus.size() * SOLID;
        let person = |p: &Player| {
            let feet = in_metres(p.px, p.py, p.pz);
            let nearest = virus.pos.clamp(feet, feet + Vec3::Y * 1.7).with_x(feet.x).with_z(feet.z);
            nearest.distance(virus.pos) < reach + 0.25
        };
        let on_foot = |p: &&Player| p.is_playing() && p.hearts > 0 && !p.noclip && p.car.is_none();
        self.players.iter().filter(on_foot).any(person) || self.cars.iter().any(|c| c.gap(virus.pos) < reach)
    }

    /// Put a virus in the air in front of somebody
    pub fn spawn_virus(&mut self, index: usize) -> Result<(), String> {
        if self.viruses.len() >= MAX_VIRUSES {
            return Err("Too many viruses".into());
        }
        let p = &self.players[index];
        let feet = in_metres(p.px, p.py, p.pz);
        let facing = -(p.cam_yaw as f32) * std::f32::consts::TAU / 4096.0;
        // (far enough away to get out of its reach)
        for distance in [7.0, 6.0, 5.0, 4.0, 3.0] {
            for turn in [0.0, 0.35, -0.35, 0.8, -0.8, 1.6, -1.6, 2.4, -2.4, 3.1] {
                let out = Quat::from_rotation_y(facing + turn) * Vec3::Z * distance;
                let (x, _, z) = in_units(feet + out);
                let floor = self.floor_from(x, z, p.height);
                if floor == BLOCKED {
                    continue;
                }
                let at = in_metres(x, -self.surface(x, z, floor), z) + Vec3::Y * BELLY;
                let virus = Virus { pos: at, age: 0.0 };
                if self.trace_clear(feet + Vec3::Y * 1.4, at) && !self.virus_meets(&virus) {
                    self.viruses.push(virus);
                    return Ok(());
                }
            }
        }
        Err("No room for a virus here".into())
    }

    /// Let all of them grow for a tick, and see what they touch
    pub fn grow_viruses(&mut self) {
        for nuke in &mut self.nukes {
            nuke.age += TICK;
        }
        self.nukes.retain(|nuke| nuke.age < NUKE_TIME);
        for virus in &mut self.viruses {
            virus.age += TICK;
        }
        while let Some(i) = self.viruses.iter().position(|virus| self.virus_meets(virus)) {
            let virus = self.viruses.remove(i);
            self.detonate(virus);
        }
    }

    fn detonate(&mut self, virus: Virus) {
        let (at, size) = (virus.pos, virus.size());
        let (x, y, z) = in_units(at);
        self.sounds.push((Sound::Nuke, [x, y, z]));
        if self.nukes.len() >= MAX_NUKES {
            self.nukes.remove(0);
        }
        self.nukes.push(Nuke { pos: at, age: 0.0, size });
        // (it takes others that are close with it)
        self.viruses.retain(|other| other.pos.distance(at) > size + DEADLY);
        let shock =
            Shock { deadly: size + DEADLY, harmful: size + HARMFUL, crushing: size + DEADLY, push: 2.5 };
        self.shock(at, None, shock);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::run;
    use crate::data::GameData;

    fn hold(g: &mut Game, ticks: usize) {
        for _ in 0..ticks {
            g.tick([0; 2]);
        }
    }

    fn with_virus() -> Game {
        let mut g = Game::new(GameData::shared());
        g.tick([CROSS, 0]);
        hold(&mut g, 2);
        assert!(run(&mut g, 0, "spawn skibidi-virus").is_err() && g.viruses.is_empty());
        g.sv_cheats = true;
        run(&mut g, 0, "spawn skibidi-virus").unwrap();
        g
    }

    #[test]
    fn it_grows_in_the_air_until_it_touches_somebody() {
        let mut g = with_virus();
        let p = &g.players[0];
        let (feet, at) = (in_metres(p.px, p.py, p.pz), g.viruses[0].pos);
        assert!((0.7..1.5).contains(&(at.y - feet.y)) && at.distance(feet) > 2.9, "{at} {feet}");
        let mut size = g.viruses[0].size();
        for _ in 0..3 {
            hold(&mut g, 30);
            assert!(g.viruses[0].size() > size + 0.25 && g.viruses[0].pos == at);
            size = g.viruses[0].size();
        }
        // it gets to them in the end, and that is the end of them
        let mut ticks = 90;
        while g.nukes.is_empty() && ticks < 1200 {
            hold(&mut g, 1);
            ticks += 1;
        }
        println!("after {} s", ticks / 30);
        assert!((240..1000).contains(&ticks) && g.viruses.is_empty() && g.heard(Sound::Nuke));
        assert_eq!(g.players[0].hearts, 0);
        hold(&mut g, (NUKE_TIME / TICK) as usize + 2);
        assert!(g.nukes.is_empty() && g.players[0].hearts == MAX_HEARTS);
    }

    #[test]
    fn a_vehicle_sets_it_off() {
        let mut g = with_virus();
        g.viruses.clear();
        g.spawn_car(0, 2).unwrap();
        hold(&mut g, 1);
        // (too far away to die from it)
        let (x, z) = (g.players[0].px - 40 * 229, g.players[0].pz);
        g.stand(0, (x, z, 0));
        let car = g.cars[0].pos;
        g.viruses = vec![Virus { pos: car + Vec3::new(4.0, 0.5, 0.0), age: 0.0 }];
        hold(&mut g, 1);
        assert!(g.nukes.is_empty(), "too early");
        g.cars[0].vel = Vec3::X * 12.0;
        for _ in 0..60 {
            hold(&mut g, 1);
        }
        assert!(g.nukes.len() == 1 && g.cars[0].wreck && g.viruses.is_empty());
        // from that far away it only hurts
        assert!((1..MAX_HEARTS).contains(&g.players[0].hearts), "{}", g.players[0].hearts);
    }

    #[test]
    fn viruses_go_over_the_network() {
        let mut g = with_virus();
        g.nukes.push(Nuke { pos: Vec3::ONE, age: 1.0, size: 3.0 });
        hold(&mut g, 3);
        let mut there = Game::new(GameData::shared());
        assert!(there.restore(&g.snapshot()) && there.viruses == g.viruses && there.nukes == g.nukes);
        g.nukes[0].size = 1e9;
        assert!(!there.restore(&g.snapshot()));
    }
}
