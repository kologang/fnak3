//! The radar, as in GTA San Andreas: the map from above around whoever plays, turned
//! with their view. hud.rs draws it in the corner.

use bevy::math::{Vec2, Vec3, Vec3Swizzles};

use crate::car::in_metres;
use crate::data::{Map, Texture, UNITS};
use crate::game::{Game, Player};
use crate::hud::Canvas;

/// Pixels of the picture from above for each metre
const FINE: f32 = 2.0;
/// Metres around where one can go that are on it too
const AROUND: f32 = 90.0;
/// Textures are made this small first, as they are seen from so far away
const SMALL: usize = 16;

/// The whole map from above, x to the right and z (in metres) downwards
#[derive(Default)]
pub struct Overview {
    /// where its first pixel is, in metres
    from: Vec2,
    wide: usize,
    /// black where there is nothing
    colours: Vec<[u8; 3]>,
}

impl Overview {
    /// Look down on a map: what is highest is what is seen
    pub fn of(map: &Map) -> Overview {
        let cell = map.grid_cell_mm as f32 / 16.0;
        let corner = |x: f32, z: f32| Vec2::new(x, -z) / UNITS;
        let a = corner(map.grid_x0 as f32, map.grid_z0 as f32);
        let b = corner(
            map.grid_x0 as f32 + map.grid_w as f32 * cell,
            map.grid_z0 as f32 + map.grid_h as f32 * cell,
        );
        // (and what one sees past the edge of where one can go)
        let drawn = || map.tris.iter().flat_map(|t| t.pos).map(|p| corner(p[0] as f32, p[2] as f32));
        let low = drawn().reduce(Vec2::min).unwrap_or(a).max(a.min(b) - AROUND);
        let high = drawn().reduce(Vec2::max).unwrap_or(b).min(a.max(b) + AROUND);
        let (from, size) = (low, ((high - low) * FINE).ceil().max(Vec2::ONE));
        let (wide, high) = (size.x as usize, size.y as usize);
        let mut colours = vec![[0; 3]; wide * high];
        let mut heights = vec![f32::MIN; wide * high];
        let small: Vec<_> = map.textures.iter().map(shrink).collect();
        for tri in &map.tris {
            let p = tri.pos.map(|[x, y, z]| Vec3::new(x as f32, -y as f32, -z as f32) / UNITS);
            let flat = p.map(|p| (p.xz() - from) * FINE - 0.5);
            let area = (flat[1] - flat[0]).perp_dot(flat[2] - flat[0]);
            if area.abs() < 1e-4 {
                continue;
            }
            let low = flat[0].min(flat[1]).min(flat[2]).ceil().max(Vec2::ZERO);
            let high_end = flat[0].max(flat[1]).max(flat[2]).floor().min(size - 1.0);
            for y in low.y as i32..=high_end.y as i32 {
                for x in low.x as i32..=high_end.x as i32 {
                    let at = Vec2::new(x as f32, y as f32);
                    let part = |i: usize, j: usize| (flat[i] - at).perp_dot(flat[j] - at) / area;
                    let (a, b, c) = (part(1, 2), part(2, 0), part(0, 1));
                    if a < 0.0 || b < 0.0 || c < 0.0 {
                        continue;
                    }
                    let height = p[0].y * a + p[1].y * b + p[2].y * c;
                    let i = y as usize * wide + x as usize;
                    if height <= heights[i] {
                        continue;
                    }
                    let uv = [0, 1].map(|k| tri.uv[0][k] * a + tri.uv[1][k] * b + tri.uv[2][k] * c);
                    let [u, v] = uv.map(|u| (u.rem_euclid(1.0) * SMALL as f32) as usize % SMALL);
                    if let Some(colour) = small[tri.tex][v * SMALL + u] {
                        (heights[i], colours[i]) = (height, colour);
                    }
                }
            }
        }
        Overview { from, wide, colours }
    }

    /// The colour at a place, in metres
    pub fn at(&self, place: Vec2) -> Option<[u8; 3]> {
        let p = (place - self.from) * FINE;
        if p.x < 0.0 || p.y < 0.0 || p.x >= self.wide as f32 {
            return None;
        }
        let colour = self.colours.get(p.y as usize * self.wide + p.x as usize)?;
        (*colour != [0; 3]).then_some(*colour)
    }
}

/// A texture in a few squares, those that can be seen through left out
fn shrink(texture: &Texture) -> Vec<Option<[u8; 3]>> {
    let size = texture.size as usize;
    let squares = (0..SMALL * SMALL).map(|i| {
        let span = |k: usize| k * size / SMALL..((k + 1) * size / SMALL).max(k * size / SMALL + 1);
        let (mut sum, mut solid, mut all) = ([0u32; 3], 0, 0);
        for y in span(i / SMALL) {
            for x in span(i % SMALL) {
                let p = &texture.rgba[(y.min(size - 1) * size + x.min(size - 1)) * 4..][..4];
                all += 1;
                if p[3] > 127 {
                    solid += 1;
                    (0..3).for_each(|k| sum[k] += p[k] as u32);
                }
            }
        }
        (solid * 2 > all).then(|| sum.map(|c| (c / solid).max(1) as u8))
    });
    squares.collect()
}

/// Metres from the middle to the edge, standing and as the fastest cars go
const NEAR: f32 = 32.0;
const FAR: f32 = 95.0;

/// How the radar shows the world
#[derive(Clone, Copy)]
struct Look {
    /// where its middle is, and the way that is up on it
    at: Vec2,
    ahead: Vec2,
    /// metres to a pixel
    scale: f32,
    radius: f32,
}

impl Look {
    /// What is at some pixels from its middle
    fn world(&self, pixels: Vec2) -> Vec2 {
        let right = Vec2::new(-self.ahead.y, self.ahead.x);
        self.at + (right * pixels.x - self.ahead * pixels.y) * self.scale
    }

    /// Where a place is on it, from its middle
    fn place(&self, world: Vec2) -> Vec2 {
        self.turned(world - self.at) / self.scale
    }

    /// The same for a direction
    fn turned(&self, way: Vec2) -> Vec2 {
        Vec2::new(way.dot(Vec2::new(-self.ahead.y, self.ahead.x)), -way.dot(self.ahead))
    }

    /// Where a marker is: at the edge, when it is further away
    fn at_edge(&self, world: Vec2) -> Vec2 {
        self.place(world).clamp_length_max(self.radius)
    }
}

/// Draw it around the canvas's origin for a player
pub fn draw(c: &mut Canvas, game: &Game, p: &Player, radius: i32) {
    let facing = |angle: i32| Vec2::from_angle(angle as f32 * std::f32::consts::TAU / 4096.0).perp();
    let car = game.car_of(p);
    let speed = car.map_or(0.0, |car| car.vel.length());
    let across = (NEAR + speed * 1.5).min(FAR);
    let at = in_metres(p.px, p.py, p.pz).xz();
    let look =
        Look { at, ahead: facing(2048 - p.view), scale: across / radius as f32, radius: radius as f32 };

    for y in -radius - 2..=radius + 2 {
        for x in -radius - 2..=radius + 2 {
            let from = Vec2::new(x as f32, y as f32);
            let far = from.length() - radius as f32;
            if far > 2.2 {
                continue;
            } else if far > 0.3 {
                c.solid(x, y, 1, 1, [8, 9, 12]);
                continue;
            }
            // (between pixels too, or thin things would flicker)
            let (mut sum, mut seen) = ([0u32; 3], 0);
            for part in [(-0.25, -0.25), (0.25, -0.25), (-0.25, 0.25), (0.25, 0.25)] {
                if let Some(colour) = game.map.overview.at(look.world(from + Vec2::from(part))) {
                    (0..3).for_each(|k| sum[k] += colour[k] as u32);
                    seen += 1;
                }
            }
            let colour =
                if seen == 0 { [30, 36, 46] } else { sum.map(|c| (c / seen * 5 / 4).min(235) as u8) };
            c.rect(x, y, 1, 1, colour, 225);
        }
    }

    let inside = |at: &Vec2| at.length() < radius as f32 - 1.5;
    let dot = |c: &mut Canvas, at: Vec2, size: i32, colour: [u8; 3]| {
        let at = at.round().as_ivec2() - size / 2;
        c.solid(at.x, at.y, size, size, colour);
    };
    // The vehicles, as long as they are, and lighter than what is left of one
    for car in &game.cars {
        let middle = look.place(car.pos.xz());
        if car.seats.contains(&Some(game.number_of(p))) || !inside(&middle) {
            continue;
        }
        let along = look.turned(car.forward().xz().normalize_or(Vec2::Y));
        let ends = if car.handling().two_wheels { 1.0 } else { 1.6 };
        let colour = if car.wreck { [70, 62, 58] } else { [120, 190, 255] };
        let parts = [-ends, 0.0, ends].map(|t| middle + along * t);
        parts.iter().for_each(|&at| dot(c, at, 4, [10, 12, 16]));
        parts.iter().for_each(|&at| dot(c, at, 2, colour));
    }
    for other in game.players.iter().filter(|o| !std::ptr::eq(*o, p) && o.is_playing() && o.hearts > 0) {
        let at = look.place(in_metres(other.px, other.py, other.pz).xz());
        if inside(&at) {
            dot(c, at, 5, [0; 3]);
            dot(c, at, 3, [90, 240, 110]);
        }
    }

    // North, where the Z of the coordinates gets smaller
    let north = look.turned(Vec2::Y) * radius as f32;
    let (x, y) = (north.x.round() as i32, north.y.round() as i32);
    c.solid(x - 3, y - 4, 7, 9, [8, 9, 12]);
    c.big(x - 2, y - 3, "N", [235; 3], 1);

    // The markers: a little monitor for the PC
    for marker in game.markers() {
        let at = look.at_edge(marker.xz()).round().as_ivec2();
        c.solid(at.x - 4, at.y - 3, 9, 7, [10, 12, 16]);
        c.solid(at.x - 3, at.y - 2, 7, 5, [255, 214, 90]);
        c.solid(at.x - 2, at.y - 1, 5, 3, [30, 60, 110]);
    }

    // And who it is for: an arrow, the way they face
    let way = look.turned(car.map_or(facing(p.yaw), |car| car.forward().xz().normalize_or(Vec2::Y)));
    for (grow, colour) in [(1.0, [0; 3]), (0.0, [255; 3])] {
        for y in -6i32..=6 {
            for x in -6i32..=6 {
                let at = Vec2::new(x as f32, y as f32);
                let (along, aside) = (at.dot(way), at.perp_dot(way).abs());
                // (with a notch at the back)
                let wide = (4.0 - along) * 0.45 + grow;
                if along < 4.0 + grow && aside <= wide && along > -3.5 - grow + (2.0 - aside).max(0.0) * 0.8 {
                    c.solid(x, y, 1, 1, colour);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_map_is_seen_from_above() {
        let data = crate::data::GameData::shared();
        let map = &data.map;
        let seen = &map.overview;
        // where one starts there is something, and nothing far outside
        let start = Vec2::new(map.spawn_x as f32, -map.spawn_z as f32) / UNITS;
        assert!(seen.at(start).is_some() && seen.at(start + 1e4).is_none() && seen.at(start - 1e4).is_none());
        // all around there, for as far as one can see
        for i in 0..400 {
            let at = start + Vec2::new((i % 20) as f32 * 3.0 - 60.0, (i / 20) as f32 - 10.0);
            assert!(seen.at(at).is_some(), "nothing at {at}");
        }
    }

    #[test]
    fn markers_stay_at_its_edge() {
        let look = Look { at: Vec2::new(10.0, 20.0), ahead: Vec2::Y, scale: 1.5, radius: 27.0 };
        // (x is to the left of who looks along z)
        assert_eq!(look.place(Vec2::new(10.0, 35.0)), Vec2::new(0.0, -10.0));
        assert_eq!(look.place(Vec2::new(-5.0, 20.0)), Vec2::new(10.0, 0.0));
        for far in [Vec2::new(900.0, 20.0), Vec2::new(-4000.0, 7000.0), Vec2::new(10.0, -60.0)] {
            let way = look.place(far);
            let edge = look.at_edge(far);
            assert!((edge.length() - 27.0).abs() < 0.01 && edge.normalize().dot(way.normalize()) > 0.999);
        }
        let near = Vec2::new(12.0, 22.0);
        assert_eq!(look.at_edge(near), look.place(near));
        // and looking the other way turns it round
        let back = Look { ahead: -Vec2::Y, ..look };
        assert!((back.place(near) + look.place(near)).length() < 0.001);
    }
}
