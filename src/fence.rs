//! The wire mesh fence: panels that swing when something leans on them, and that
//! break off and fall when a car drives through.

use bevy::math::{Quat, Vec3};

use crate::car::{body_points, in_metres, Car, STEP};
use crate::data::FencePanel;
use crate::game::Game;

/// How far a panel leans before its posts give way
const BREAKS: f32 = 0.45;
/// Flat on the ground, almost
const FLAT: f32 = 1.54;
/// How hard it pushes back, for each metre it is pushed
const SPRING: f32 = 40.0;

/// What has happened to a panel. All zero while it stands as it was built
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fence {
    /// how far it leans, towards its "out" side, and how fast that changes
    pub lean: f32,
    pub swing: f32,
    pub broken: bool,
    /// how far it has slid, and how fast it does
    pub shift: Vec3,
    pub slide: Vec3,
    /// turned on the ground, and how fast
    pub twist: f32,
    pub twirl: f32,
}

impl Fence {
    pub fn makes_sense(&self) -> bool {
        self.lean.abs() < 2.0
            && [self.swing, self.twist, self.twirl].iter().all(|v| v.is_finite())
            && self.shift.is_finite()
            && self.slide.is_finite()
    }

    /// Where it is drawn, as something done to the whole world around it
    pub fn placed(&self, panel: &FencePanel) -> (Vec3, Quat) {
        let turn = Quat::from_rotation_y(self.twist)
            * Quat::from_axis_angle(Vec3::Y.cross(panel.out()).normalize(), self.lean);
        // (not in the grass when it is flat)
        let lift = Vec3::Y * 0.06 * (self.lean.abs() / FLAT);
        (panel.base + self.shift + lift - turn * panel.base, turn)
    }

    fn stands(&self) -> bool {
        !self.broken
    }

    fn step(&mut self) {
        if *self == Fence::default() {
            return;
        }
        if !self.broken {
            self.swing += (-90.0 * self.lean - 3.0 * self.swing) * STEP;
            self.lean += self.swing * STEP;
            if self.lean.abs() < 0.002 && self.swing.abs() < 0.02 {
                *self = Fence::default();
            }
            return;
        }
        self.swing += 5.4 * self.lean.sin() * STEP;
        self.lean += self.swing * STEP;
        if self.lean.abs() >= FLAT {
            self.lean = FLAT.copysign(self.lean);
            self.swing = if self.swing.abs() > 1.5 { self.swing * -0.2 } else { 0.0 };
        }
        self.shift += self.slide * STEP;
        self.twist += self.twirl * STEP;
        let speed = self.slide.length();
        let left = (speed - 7.0 * STEP).max(0.0) / speed.max(1e-6);
        self.slide *= left;
        self.twirl *= left;
    }

    fn snap(&mut self, push: Vec3, twirl: f32) {
        self.broken = true;
        self.slide = push.with_y(0.0).clamp_length_max(12.0);
        self.twirl = twirl;
    }
}

/// One small step of a car against the panels near it. Gives where one broke
pub fn push(fences: &mut [Fence], panels: &[FencePanel], car: &mut Car) -> Option<Vec3> {
    let mut broke = None;
    for (fence, panel) in fences.iter_mut().zip(panels) {
        let base = panel.base + fence.shift;
        if fence.lean.abs() > 1.2 || (car.pos - base).with_y(0.0).length() > panel.half + 3.2 {
            continue;
        }
        let out = panel.out();
        // it goes to the side the car does not come from
        let side = if (car.pos - base).dot(out) > 0.0 { -1.0 } else { 1.0 };
        let mut lean = fence.lean * side;
        let mut along = 0.0;
        let before = lean;
        for point in body_points(car.handling()) {
            let p = car.point(point) - base;
            let s = p.dot(panel.along);
            if s.abs() > panel.half || p.y < 0.1 || p.y > panel.height {
                continue;
            }
            let wanted = (p.dot(out) * side).atan2(p.y.max(0.6));
            if wanted > lean && wanted > 0.0 {
                (lean, along) = (wanted, s);
            }
        }
        if lean <= before {
            continue;
        }
        fence.swing = ((lean - before) / STEP).min(4.0) * side;
        fence.lean = lean.min(FLAT) * side;
        if fence.broken {
            continue;
        }
        if lean > BREAKS {
            let speed = car.vel.dot(out * side).max(0.0);
            fence.snap(car.vel * 0.45, along / panel.half * speed * 0.12);
            car.vel -= out * side * (0.5 + speed * 0.06).min(speed);
            broke = Some(base);
        } else {
            car.vel -= out * side * SPRING * lean.tan() * 0.8 * STEP;
        }
    }
    broke
}

pub fn step(fences: &mut [Fence]) {
    fences.iter_mut().for_each(Fence::step);
}

/// An explosion blows down what is near
pub fn blow_down(fences: &mut [Fence], panels: &[FencePanel], middle: Vec3, reach: f32) {
    for (fence, panel) in fences.iter_mut().zip(panels) {
        let away = panel.base + fence.shift - middle;
        let side = away.dot(panel.out());
        let beside = (away.dot(panel.along).abs() - panel.half).max(0.0);
        let distance = side.hypot(beside);
        if distance < reach && fence.stands() {
            let force = 1.0 - distance / reach;
            fence.swing = (2.0 + 5.0 * force).copysign(side);
            fence.lean = 0.05f32.copysign(side);
            fence.snap(panel.out().with_y(0.0) * (1.0 + 6.0 * force).copysign(side), 0.0);
        }
    }
}

impl Game {
    /// Whether the fence is in the way from one place to another, for somebody with
    /// their feet at "y". (All in units, as the players' positions are)
    pub fn fenced(&self, from: (i32, i32), to: (i32, i32), y: i32) -> bool {
        let (a, b) = (in_metres(from.0, y, from.1), in_metres(to.0, y, to.1));
        self.fences.iter().zip(&self.map.fences).any(|(fence, panel)| {
            let (a, b) = (a - panel.base, b - panel.base);
            if !fence.stands() || a.y > panel.height || a.y < -1.0 || a.x.abs().max(a.z.abs()) > 6.0 {
                return false;
            }
            let (da, db) = (a.dot(panel.out()), b.dot(panel.out()));
            if da * db > 0.0 || da == db {
                return false;
            }
            let across = a.lerp(b, da / (da - db)).dot(panel.along);
            across.abs() < panel.half + 0.05
        })
    }

    /// How far along a line the nearest panel is that still stands
    pub fn fence_along(&self, from: Vec3, way: Vec3) -> Option<f32> {
        let standing = self.fences.iter().zip(&self.map.fences).filter(|(fence, _)| fence.stands());
        let hits = standing.filter_map(|(_, panel)| {
            let (from, out) = (from - panel.base, panel.out());
            let far = -from.dot(out) / way.dot(out);
            let at = from + way * far;
            let within = at.dot(panel.along).abs() <= panel.half && (0.0..=panel.height).contains(&at.y);
            (far >= 0.0 && within).then_some(far)
        });
        hits.min_by(f32::total_cmp)
    }

    /// Places along every panel that still stands, in units
    pub fn standing_fence(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        let standing = self.fences.iter().zip(&self.map.fences).filter(|(fence, _)| fence.stands());
        standing.flat_map(|(_, panel)| {
            (-12..=12).map(|k| {
                let (x, _, z) = crate::car::in_units(panel.base + panel.along * panel.half * k as f32 / 12.0);
                (x, z)
            })
        })
    }

    /// Whether a standing panel goes through a place for a car
    pub fn fence_in(&self, car: &Car) -> bool {
        self.fences.iter().zip(&self.map.fences).any(|(fence, panel)| {
            fence.stands()
                && (-4..=4).any(|k| {
                    let p = panel.base + panel.along * panel.half * k as f32 / 4.0;
                    (p.y - car.pos.y).abs() < 2.0 && car.distance(p.with_y(car.pos.y)) < 0.2
                })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::GameData;
    use crate::game::*;

    /// A car that drives itself at a panel from some metres away, and which one
    fn facing_a_panel(speed: f32) -> (Game, usize) {
        let mut g = Game::new(GameData::shared());
        g.tick([CROSS, 0]);
        g.tick([0; 2]);
        g.spawn_car(0, 0).unwrap();
        let data = g.data.clone();
        for (i, panel) in data.map.fences.iter().enumerate() {
            for side in [1.0, -1.0] {
                let way = panel.out() * side;
                let open = (-16..=16).all(|k| {
                    [-1.2, 0.0, 1.2].into_iter().all(|x| {
                        let p = panel.base - way * k as f32 * 0.5 + panel.along * x;
                        let (x, z) = ((p.x * 229.0) as i32, (-p.z * 229.0) as i32);
                        g.can_step(x, z, 0) && g.floor_from(x, z, 0).abs() <= 1
                    })
                });
                if open {
                    let car = &mut g.cars[0];
                    car.pos = (panel.base - way * 5.0).with_y(car.pos.y);
                    car.rot = Quat::from_rotation_y(way.x.atan2(way.z));
                    car.vel = way * speed;
                    return (g, i);
                }
            }
        }
        panic!("no panel with room around it");
    }

    #[test]
    fn panels_are_whole() {
        let data = GameData::shared();
        assert_eq!(data.map.fences.len(), 100);
        for panel in &data.map.fences {
            assert!((0.9..2.0).contains(&panel.half) && panel.tris.len() > 50, "{}", panel.tris.len());
            for v in panel.tris.iter().flat_map(|t| t.pos) {
                let p = in_metres(v[0], v[1], v[2]) - panel.base;
                assert!(p.dot(panel.along).abs() < panel.half + 0.2 && p.dot(panel.out()).abs() < 0.8, "{p}");
                assert!((-0.5..3.2).contains(&p.y), "{p}");
            }
        }
    }

    #[test]
    fn a_car_goes_through_it() {
        let (mut g, i) = facing_a_panel(14.0);
        for _ in 0..90 {
            g.tick([0; 2]);
        }
        let (fence, panel) = (g.fences[i], &g.map.fences[i]);
        assert!(fence.broken && fence.lean.abs() > 1.5 && fence.slide == Vec3::ZERO, "{fence:?}");
        let moved = (g.cars[0].pos - panel.base).dot(fence.shift);
        assert!(moved > 0.0 && fence.shift.length() < 8.0, "{fence:?}");
        // the others are as they were, or close to this one
        let broken = g.fences.iter().filter(|f| f.broken).count();
        assert!(broken <= 2, "{broken}");
        // and it is sent to the other side
        let sent = g.snapshot();
        let mut other = Game::new(g.data.clone());
        other.state = State::Play;
        assert!(other.restore(&sent) && other.fences == g.fences);
    }

    #[test]
    fn it_holds_a_slow_one() {
        let (mut g, i) = facing_a_panel(0.0);
        let data = g.data.clone();
        let panel = &data.map.fences[i];
        let way = (panel.base - g.cars[0].pos).with_y(0.0).normalize();
        g.cars[0].pos += way * 2.7;
        g.cars[0].vel = way * 1.9;
        let mut most = 0.0f32;
        for _ in 0..240 {
            g.tick([0; 2]);
            most = most.max(g.fences[i].lean.abs());
        }
        assert!(most > 0.03 && !g.fences[i].broken, "{most}");
        assert!((g.cars[0].pos - panel.base).dot(way) < 0.0);
    }

    #[test]
    fn people_do_not_walk_through_it() {
        for broken in [false, true] {
            let (mut g, i) = facing_a_panel(0.0);
            g.cars.clear();
            let data = g.data.clone();
            let panel = &data.map.fences[i];
            let at = |away: f32| {
                let p = panel.base + panel.out() * away;
                ((p.x * 229.0) as i32, (-p.z * 229.0) as i32, 0)
            };
            if broken {
                g.fences[i].snap(Vec3::ZERO, 0.0);
                g.fences[i].lean = FLAT;
            }
            g.stand(0, at(1.5));
            let way = -panel.out();
            g.players[0].face(((-way.x).atan2(way.z) * 4096.0 / std::f32::consts::TAU) as i32);
            for _ in 0..90 {
                g.tick([UP, 0]);
            }
            let p = &g.players[0];
            let side = (in_metres(p.px, p.py, p.pz) - panel.base).dot(panel.out());
            assert_eq!(side < 0.0, broken, "{side}");
        }
    }
}
