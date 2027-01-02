//! Weapons that somebody has dropped: how they fall, and who picks them up.
//! In metres and Bevy's axes, as in car.rs.

use bevy::math::{Quat, Vec3};

use crate::car::{in_metres, in_units, TICK};
use crate::game::*;
use crate::wire::wire;

/// Metres a second that one is thrown, ahead and up
const AHEAD: f32 = 3.0;
const UPWARDS: f32 = 2.2;
/// How close one has to come to pick it up, and how far whoever dropped it has to go
/// away before they can
const NEAR: f32 = 1.0;
const AWAY: f32 = 1.3;
pub const MAX_DROPS: usize = 16;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Drop {
    pub weapon: usize,
    /// what is in it, and came with it
    pub mag: i32,
    pub spare: i32,
    pub pos: Vec3,
    pub vel: Vec3,
    /// how it is turned round, and over on the way down
    pub turn: f32,
    pub roll: f32,
    pub lies: bool,
    /// who has dropped it, until they have gone away from it
    pub by: Option<usize>,
}

wire!(Drop { weapon, mag, spare, pos, vel, turn, roll, lies, by });

impl Drop {
    pub fn makes_sense(&self) -> bool {
        let near = |v: Vec3| v.is_finite() && v.abs().max_element() < 1e5;
        self.weapon < ITEM_NAMES.len()
            && Player::can_hold(self.weapon, self.mag, self.spare)
            && near(self.pos)
            && near(self.vel)
            && self.turn.is_finite()
            && self.roll.is_finite()
            && self.by.is_none_or(|by| by < PLAYERS)
    }

    /// How it is turned: on its side once it lies there
    pub fn rotation(&self) -> Quat {
        let over = std::f32::consts::FRAC_PI_2 + self.roll;
        Quat::from_rotation_y(self.turn) * Quat::from_rotation_z(over)
    }
}

impl Game {
    /// Throw a player's weapon on the floor in front of them, with all that is for it
    pub fn drop_weapon(&mut self, index: usize, weapon: usize) {
        let p = &mut self.players[index];
        let Some((mag, spare)) = p.lose(weapon) else { return };
        let facing = -(p.cam_yaw as f32) * std::f32::consts::TAU / 4096.0;
        let chest = in_metres(p.px, p.py - p.chest(), p.pz);
        let ahead = Quat::from_rotation_y(facing) * Vec3::Z;
        // (not through a wall they stand right in front of)
        let hand = chest + ahead * 0.35;
        let pos = if self.trace_clear(chest, hand) { hand } else { chest };
        if self.drops.len() >= MAX_DROPS {
            self.drops.remove(0);
        }
        self.drops.push(Drop {
            weapon,
            mag,
            spare,
            pos,
            vel: ahead * AHEAD + Vec3::Y * UPWARDS,
            turn: facing,
            roll: 0.0,
            lies: false,
            by: Some(index),
        });
    }

    /// Let them fall, and give them to whoever walks over one
    pub fn move_drops(&mut self) {
        let mut drops = std::mem::take(&mut self.drops);
        for drop in drops.iter_mut().filter(|drop| !drop.lies) {
            let next = drop.pos + drop.vel.with_y(0.0) * TICK;
            let (from, to) = (in_units(drop.pos), in_units(next));
            let fenced = self.fenced((from.0, from.2), (to.0, to.2), from.1);
            // (a wall, and then it goes straight down)
            if !fenced && self.trace_clear(drop.pos, next + drop.vel.with_y(0.0).normalize_or_zero() * 0.15) {
                drop.pos = next;
            } else {
                drop.vel = drop.vel.with_x(0.0).with_z(0.0);
            }
            drop.vel.y -= 9.8 * TICK;
            drop.pos.y += drop.vel.y * TICK;
            drop.roll += 9.0 * TICK;
            let (x, _, z) = in_units(drop.pos);
            // (the floor that was under it before this tick)
            let feet = -from.1.max(in_units(drop.pos).1 - 400);
            let floor = self.floor_below(x, z, feet);
            let ground = if floor == BLOCKED { None } else { Some(self.surface(x, z, floor)) };
            let ground = ground.map_or(-50.0, |up| in_metres(x, -up, z).y);
            if drop.pos.y <= ground {
                (drop.pos.y, drop.vel, drop.roll, drop.lies) = (ground, Vec3::ZERO, 0.0, true);
            }
        }
        drops.retain_mut(|drop| {
            for (i, p) in self.players.iter_mut().enumerate() {
                let to = in_metres(p.px, p.py, p.pz) - drop.pos;
                let far = to.with_y(0.0).length();
                if drop.by == Some(i) {
                    if far > AWAY || !p.is_playing() {
                        drop.by = None;
                    }
                    continue;
                }
                let can = p.is_playing() && p.hearts > 0 && p.car.is_none() && p.down.is_none();
                if !can || !drop.lies || far > NEAR || to.y.abs() > 1.0 {
                    continue;
                }
                let before = (drop.mag, drop.spare);
                let all = p.pick_up(drop);
                if all || before != (drop.mag, drop.spare) {
                    self.sounds.push((Sound::Reload, [p.px, p.py - 200, p.pz]));
                }
                if all {
                    return false;
                }
            }
            true
        });
        self.drops = drops;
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

    fn playing() -> Game {
        let mut g = Game::new(GameData::shared());
        hold(&mut g, 1, CROSS);
        hold(&mut g, 1, 0);
        g
    }

    /// Put somebody where it lies
    fn walk_over(g: &mut Game, index: usize) {
        let (x, _, z) = in_units(g.drops[0].pos);
        g.stand(index, (x, z, 0));
        hold(g, 2, 0);
    }

    #[test]
    fn what_is_dropped_can_be_picked_up() {
        let mut g = playing();
        // (empty hands have nothing to drop)
        hold(&mut g, 1, DROP);
        assert!(g.drops.is_empty());
        for weapon in [RPG, PISTOL] {
            let _ = g.players[0].give(RPG);
            (g.players[0].equipped, g.players[0].weapon) = (true, weapon);
            g.stand(0, (g.map.spawn_x, g.map.spawn_z, 0));
            let ammo = g.players[0].ammo(weapon);
            hold(&mut g, 1, 0);
            hold(&mut g, 1, DROP);
            let p = &g.players[0];
            assert!(g.drops.len() == 1 && !p.equipped && !p.has[weapon] && p.has[1 - weapon]);
            assert!(p.item == 1 - weapon && g.drops[0].makes_sense());
            // it lies in front of them, and they do not get it back at once
            hold(&mut g, 60, 0);
            let feet = in_metres(g.players[0].px, g.players[0].py, g.players[0].pz);
            let drop = g.drops[0];
            assert!(drop.lies && (0.8..3.5).contains(&feet.distance(drop.pos)));
            assert!((drop.pos.y - feet.y).abs() < 0.3);
            // the other computer sees it there
            let mut there = Game::new(g.data.clone());
            assert!(there.restore(&g.snapshot()) && there.drops == g.drops);
            walk_over(&mut g, 0);
            let p = &g.players[0];
            assert!(g.drops.is_empty() && p.has == [true; 2] && p.ammo(weapon) == ammo);
        }
    }

    #[test]
    fn another_takes_it_or_its_ammo() {
        let mut g = playing();
        g.join(1);
        g.players[1].choosing = false;
        (g.players[1].hearts, g.players[1].has, g.players[1].spare) = (MAX_HEARTS, [true, false], [90, 0]);
        g.players[1].mags = [12, 0];
        g.stand(1, (g.map.spawn_x + 2000, g.map.spawn_z, 0));
        g.drop_weapon(0, PISTOL);
        hold(&mut g, 60, 0);
        // as much as they can carry, and the rest stays
        walk_over(&mut g, 1);
        assert!(g.players[1].ammo(PISTOL) == "12/100" && g.drops.len() == 1);
        assert_eq!((g.drops[0].mag, g.drops[0].spare), (12, 14));
        g.players[1].spare[PISTOL] = 0;
        hold(&mut g, 1, 0);
        assert!(g.players[1].ammo(PISTOL) == "12/26" && g.drops.is_empty());
    }

    #[test]
    fn the_inventory_drops_and_may_be_empty() {
        let mut g = playing();
        for left in [1, 0, 0] {
            if left == 1 {
                g.players[0].give(RPG).unwrap();
            }
            for button in [ITEMS, SQUARE] {
                hold(&mut g, 1, button);
                hold(&mut g, 1, 0);
            }
            assert_eq!(g.players[0].items().len(), left);
        }
        // there is nothing to take in hand then
        assert!(g.players[0].inventory && g.drops.len() == 2);
        for button in [RIGHT, CROSS, FIRE] {
            hold(&mut g, 1, button);
            hold(&mut g, 1, 0);
        }
        assert!(!g.players[0].equipped && !g.players[0].inventory);
        g.players[0].give(PISTOL).unwrap();
        assert!(g.players[0].ammo(PISTOL) == "12/24" && g.players[0].has[PISTOL]);
    }
}
