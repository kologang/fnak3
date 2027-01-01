//! The PCs in the world: the one that was there, and those that are put somewhere,
//! each on a table of its own.

use bevy::math::{Quat, Vec3};
use bevy::transform::components::Transform;

use crate::car::{in_metres, in_units};
use crate::data::{Pc, UNITS};
use crate::game::*;
use crate::math::{icos, isin};
use crate::wire::wire;

pub const MAX_DESKS: usize = 8;
/// How high the top of a table is, and half of how wide and deep it is, in metres
pub const TABLE: Vec3 = Vec3::new(0.55, 0.74, 0.34);
/// How close people get to it
const AROUND: f32 = 0.1;
/// How far away one can use one from, in units
const PC_REACH: f32 = 380.0;

/// A PC somewhere
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Desk {
    /// the middle of the top of its table
    pub at: Vec3,
    /// which way its screen faces: 0 is along z
    pub turn: f32,
    /// it has a table of its own, and was not there from the start
    pub own: bool,
}

wire!(Desk { at, turn, own });

impl Desk {
    pub fn makes_sense(&self) -> bool {
        self.at.is_finite() && self.at.abs().max_element() < 1e5 && self.turn.abs() < 100.0
    }

    /// From where the model of the PC is to where this one is
    pub fn moved(&self, pc: &Pc) -> Transform {
        let turn = Quat::from_rotation_y(self.turn - pc.turn);
        Transform::from_translation(self.at - turn * pc.table).with_rotation(turn)
    }

    /// The middle of its screen, and which way that faces
    pub fn screen(&self, pc: &Pc) -> (Vec3, Vec3) {
        let moved = self.moved(pc);
        (moved.transform_point((pc.screen[0] + pc.screen[2]) / 2.0), moved.rotation * pc.faces())
    }

    /// Whether something is in its table, or within "around" of it. "low" and "high"
    /// are its own lowest and highest places
    fn blocks(&self, x: f32, z: f32, (low, high): (f32, f32), around: f32) -> bool {
        let to = Quat::from_rotation_y(-self.turn) * Vec3::new(x - self.at.x, 0.0, z - self.at.z);
        let (top, floor) = (self.at.y + 0.35, self.at.y - TABLE.y);
        self.own
            && to.x.abs() < TABLE.x + around
            && to.z.abs() < TABLE.z + around
            && low < top
            && high > floor
    }
}

impl Game {
    /// The PC somebody could use: they stand in front of it and look there
    pub fn desk_at(&self, p: &Player) -> Option<usize> {
        if p.noclip || !p.on_feet() || p.car.is_some() || self.players.iter().any(|other| other.using) {
            return None;
        }
        let usable = |desk: &Desk| {
            let (screen, out) = desk.screen(&self.data.pc);
            let (x, y, z) = in_units(screen);
            let (dx, dz) = ((x - p.px) as f32, (z - p.pz) as f32);
            let away = dx.hypot(dz);
            let ahead = -(isin(p.cam_yaw) as f32 * dx + icos(p.cam_yaw) as f32 * dz) / 4096.0;
            // (game z goes the other way)
            let in_front = -dx * out.x + dz * out.z;
            let level = (100..400).contains(&(p.py - y));
            (away < PC_REACH && ahead > away * 0.5 && in_front > away * 0.5 && level).then_some(away)
        };
        let all = self.desks.iter().enumerate().filter_map(|(i, desk)| Some((i, usable(desk)?)));
        all.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
    }

    /// Whether a table is in the way of somebody with their feet "feet" units up
    pub fn at_desk(&self, x: i32, z: i32, feet: i32) -> bool {
        let at = in_metres(x, -feet, z);
        self.desks.iter().any(|desk| desk.blocks(at.x, at.z, (at.y + 0.05, at.y + 1.5), AROUND))
    }

    /// The same for a point of something else
    pub fn in_desk(&self, at: Vec3) -> bool {
        self.desks.iter().any(|desk| desk.blocks(at.x, at.z, (at.y, at.y), 0.0))
    }

    /// Put a PC in front of somebody, facing them
    pub fn spawn_desk(&mut self, index: usize) -> Result<(), String> {
        let p = &self.players[index];
        let middle = in_metres(p.px, 0, p.pz);
        let facing = -(p.cam_yaw as f32) * std::f32::consts::TAU / 4096.0;
        let unit = self.data.map.height_unit;
        let mut place = None;
        'search: for distance in [1.3, 1.7, 2.3, 3.0] {
            for turn in [0.0, 0.5, -0.5, 1.0, -1.0, 1.6, -1.6, 2.4, -2.4, 3.1] {
                let way = Quat::from_rotation_y(facing + turn) * Vec3::Z;
                let back = -way;
                let desk = Desk { at: middle + way * distance, turn: back.x.atan2(back.z), own: true };
                let floor = |across: f32, deep: f32| {
                    let at = desk.at + Quat::from_rotation_y(desk.turn) * Vec3::new(across, 0.0, deep);
                    let (x, _, z) = in_units(at);
                    let floor = self.floor_from(x, z, p.height);
                    let free = self.can_step(x, z, p.height) && !self.fenced((p.px, p.pz), (x, z), p.py);
                    free.then(|| self.surface(x, z, floor))
                };
                // room for it, and for whoever sits at it
                let (w, d) = (TABLE.x, TABLE.z);
                let spots = [(0.0, 0.0), (-w, -d), (w, -d), (-w, d), (w, d), (0.0, d + 0.5), (0.0, d + 0.9)];
                let floors: Option<Vec<i32>> = spots.iter().map(|&(x, z)| floor(x, z)).collect();
                let Some(floors) = floors else { continue };
                let (low, high) = (floors.iter().min().unwrap(), floors.iter().max().unwrap());
                let ground = *high as f32 / UNITS;
                let desk = Desk { at: desk.at.with_y(ground + TABLE.y), ..desk };
                let clear = |x: i32, y: i32, z: i32, around: f32| {
                    let at = in_metres(x, y, z);
                    !desk.blocks(at.x, at.z, (at.y, at.y + 1.5), around)
                };
                let people = self.players.iter().filter(|p| p.is_playing() && p.car.is_none());
                let mut alone =
                    people.map(|p| [p.px, p.py, p.pz]).chain(self.enemies.iter().map(|e| e.feet()));
                let (sx, sz) = (self.data.map.spawn_x, self.data.map.spawn_z);
                let start = in_metres(sx, 0, sz).with_y(desk.at.y).distance(desk.at) > 1.6;
                let apart = self.desks.iter().all(|other| other.at.distance(desk.at) > 1.5)
                    && self.cars.iter().all(|car| car.distance(desk.at) > 1.0);
                if high - low <= unit * 2
                    && start
                    && apart
                    && alone.all(|[x, y, z]| clear(x, y, z, AROUND + 0.1))
                {
                    place = Some(desk);
                    break 'search;
                }
            }
        }
        let desk = place.ok_or("No room for a PC here")?;
        if self.desks.len() >= MAX_DESKS {
            // the oldest that nobody sits at makes way
            let taken = |i: usize| self.players.iter().any(|p| p.zoom > 0 && p.desk == i);
            let old =
                (0..self.desks.len()).find(|&i| self.desks[i].own && !taken(i)).ok_or("Too many PCs")?;
            self.desks.remove(old);
            for p in &mut self.players {
                p.desk -= (p.desk > old) as usize;
            }
        }
        self.desks.push(desk);
        Ok(())
    }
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
        g.sv_cheats = true;
        g
    }

    #[test]
    fn a_pc_can_be_put_anywhere() {
        let mut g = playing();
        assert!(g.desks.len() == 1 && !g.desks[0].own);
        g.sv_cheats = false;
        assert!(run(&mut g, 0, "spawn pc").is_err());
        g.sv_cheats = true;
        run(&mut g, 0, "spawn pc").unwrap();
        assert!(g.desks.len() == 2 && g.desks[1].own);
        // one walks up to it, and no further
        let way = g.desks[1].at - in_metres(g.players[0].px, g.players[0].py, g.players[0].pz);
        let yaw = (-way.x).atan2(way.z) * 4096.0 / std::f32::consts::TAU;
        g.players[0].face(yaw as i32);
        hold(&mut g, 60, UP);
        let p = &g.players[0];
        let away = in_metres(p.px, p.py, p.pz).with_y(0.0).distance(g.desks[1].at.with_y(0.0));
        assert!((0.4..0.9).contains(&away), "{away}");
        assert_eq!(g.desk_at(p), Some(1));
        hold(&mut g, 2, 0);
        hold(&mut g, 1, USE);
        hold(&mut g, 30, 0);
        assert!(g.players[0].using && g.players[0].zoom == ZOOM && g.players[0].desk == 1);
        // and the other computer knows all of that
        let mut there = Game::new(GameData::shared());
        assert!(there.restore(&g.snapshot()) && there.desks == g.desks);
        g.players[0].desk = 5;
        assert!(!there.restore(&g.snapshot()));
    }

    #[test]
    fn the_oldest_makes_way_for_a_new_one() {
        let mut g = playing();
        let first = g.desks[0];
        for _ in 0..MAX_DESKS + 3 {
            // (somewhere else each time)
            g.desks.iter_mut().filter(|d| d.own).for_each(|d| d.at.y += 50.0);
            run(&mut g, 0, "spawn pc").unwrap();
        }
        assert!(g.desks.len() == MAX_DESKS && g.desks[0] == first);
    }

    #[test]
    fn rockets_and_cars_hit_it() {
        let mut g = playing();
        run(&mut g, 0, "spawn pc").unwrap();
        let at = g.desks[1].at;
        assert!(g.in_desk(at + Vec3::Y * 0.1) && !g.is_open(at + Vec3::Y * 0.1) && !g.in_desk(at + Vec3::Y));
    }
}
