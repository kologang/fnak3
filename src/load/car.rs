//! The cars: their bodies, number plates, doors and wheels, in metres from the
//! middle, with x to the left, y up and z forwards. They stand 0.38 m under it.

use bevy::{
    math::{DMat4, DVec3, Vec2, Vec3},
    utils::default,
};
use image::{imageops::FilterType, Rgba, RgbaImage};

use super::{resize, solid_texture, Glb, Prim};
use crate::car::{BIKE_HEAD, BIKE_TRACK};
use crate::data::{CarModel, CarPart, Flap, Texture, FORK};

enum Wheels {
    /// how their names start
    Named(&'static str),
    /// which one a triangle belongs to, by the name of its part and where it is on
    /// the car
    Cut(fn(&str, [DVec3; 3]) -> Option<usize>),
}

/// The left door, the right one, the boot and the bonnet
enum Flaps {
    Named([&'static str; 4]),
    /// what is within these, from corner to corner: the left door's is the other one's
    /// too, and the last says whether doors swing upwards
    Cut([Option<[Vec3; 2]>; 3], bool),
}

/// What is particular about a model
struct Kind {
    /// the node everything hangs from, left out with how it was turned for display.
    /// None for the whole scene as it is shown
    root: Option<&'static str>,
    place: fn(DVec3) -> DVec3,
    wheels: Wheels,
    flaps: Flaps,
    /// how much lighter it is made, to be seen at night
    light: f64,
}

fn kind(name: &str) -> Kind {
    match name {
        // 5.7 m long, which a small saloon is not, and a little to one side
        "renault" => Kind {
            root: Some("Car"),
            place: |p| DVec3::new(p.y + 0.081, p.z, p.x) * 0.77,
            wheels: Wheels::Named("Tire"),
            flaps: Flaps::Cut(
                [
                    Some([Vec3::new(0.35, 0.0, -0.4), Vec3::new(1.2, 1.0, 0.62)]),
                    Some([Vec3::new(-0.66, 0.42, -2.06), Vec3::new(0.66, 0.9, -1.4)]),
                    Some([Vec3::new(-0.64, 0.4, 0.98), Vec3::new(0.64, 0.9, 2.02)]),
                ],
                false,
            ),
            light: 1.4,
        },
        "lambo" => Kind {
            root: None,
            place: |p| p * 0.5 + DVec3::Y * 0.23,
            wheels: Wheels::Named("diablo_wheel"),
            flaps: Flaps::Cut(
                [
                    Some([Vec3::new(0.4, -0.08, -0.4), Vec3::new(1.2, 0.68, 0.72)]),
                    Some([Vec3::new(-0.6, 0.38, -1.62), Vec3::new(0.6, 0.72, -0.85)]),
                    Some([Vec3::new(-0.62, 0.12, 1.12), Vec3::new(0.62, 0.6, 2.0)]),
                ],
                true,
            ),
            light: 2.3,
        },
        "bmw" => Kind {
            root: None,
            place: |p| DVec3::new(p.z, p.y - 0.43, -p.x),
            wheels: Wheels::Named("Wheel "),
            flaps: Flaps::Named(["Left Door", "Right Door", "Boot", "Hood"]),
            light: 1.0,
        },
        "gun-truck" => Kind {
            root: None,
            place: |p| DVec3::new(-(p.x + 33.85), p.y + 29.56, -(p.z + 24.1)) * 0.045 - DVec3::Y * 0.38,
            wheels: Wheels::Cut(|_, v| {
                let one = |p: &DVec3| p.x.abs() > 0.72 && p.y < 0.72 && (p.z.abs() - 1.29).abs() < 0.64;
                v.iter().all(one).then_some((v[0].z < 0.0) as usize * 2 + (v[0].x < 0.0) as usize)
            }),
            flaps: Flaps::Cut(
                [
                    Some([Vec3::new(0.55, 0.05, -0.42), Vec3::new(1.2, 1.45, 0.5)]),
                    None,
                    Some([Vec3::new(-0.6, 0.82, 0.62), Vec3::new(0.6, 1.3, 2.1)]),
                ],
                false,
            ),
            light: 1.35,
        },
        // (its two wheels are one part)
        "cross" => Kind {
            root: None,
            place: |p| DVec3::new(p.z + 67.185, p.y + 0.05, -p.x - 11.23) * 0.265 - DVec3::Y * 0.38,
            wheels: Wheels::Cut(|name, v| (name == "Part_0").then_some(if v[0].z > 0.0 { 0 } else { 2 })),
            flaps: Flaps::Cut([None; 3], false),
            light: 1.25,
        },
        _ => panic!("nothing is known about the car {name}"),
    }
}

fn part(prim: &Prim, place: fn(DVec3) -> DVec3, middle: Vec3) -> CarPart {
    CarPart {
        pos: prim.pos.iter().map(|&p| place(p).as_vec3() - middle).collect(),
        uv: prim.uv.iter().map(|uv| uv.as_vec2()).collect(),
        tris: prim.tris.clone(),
        tex: prim.material,
    }
}

fn bounds(pos: &[Vec3]) -> (Vec3, Vec3) {
    pos.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), &p| (lo.min(p), hi.max(p)))
}

pub fn load(glb: &Glb, name: &str) -> CarModel {
    let kind = kind(name);
    let mut prims = Vec::new();
    match kind.root {
        None => prims = glb.prims(),
        Some(root) => {
            let car = glb.doc.nodes().find(|n| n.name() == Some(root)).expect("the car's own node");
            for node in car.children() {
                glb.walk(node, DMat4::IDENTITY, &mut prims);
            }
        }
    }

    let two_wheels = name == "cross";
    let around = |mut part: CarPart| {
        let (lo, hi) = bounds(&part.pos);
        let hub = (lo + hi) / 2.0;
        part.pos.iter_mut().for_each(|p| *p -= hub);
        (hub, part)
    };
    let (mut wheels, rest): (Vec<(Vec3, CarPart)>, Vec<Prim>) = match kind.wheels {
        Wheels::Named(start) => {
            let (tires, rest): (Vec<Prim>, Vec<Prim>) =
                prims.into_iter().partition(|p| p.node.starts_with(start) || p.parent.starts_with(start));
            (tires.iter().map(|tire| around(part(tire, kind.place, Vec3::ZERO))).collect(), rest)
        }
        Wheels::Cut(which) => {
            let mut wheels: [Option<CarPart>; 4] = [const { None }; 4];
            for prim in &mut prims {
                let whole = part(prim, kind.place, Vec3::ZERO);
                let name = prim.node.clone();
                prim.tris.retain(|t| {
                    let Some(i) = which(&name, t.map(|i| whole.pos[i].as_dvec3())) else { return true };
                    let wheel = wheels[i].get_or_insert_with(|| CarPart { tex: prim.material, ..default() });
                    assert_eq!(wheel.tex, prim.material, "a wheel has one picture");
                    let first = wheel.pos.len();
                    wheel.tris.push([first, first + 1, first + 2]);
                    wheel.pos.extend(t.map(|i| whole.pos[i]));
                    // (the motocross bike's front one is a whole picture further up, where
                    // there would only be the grey of its edge)
                    let uv = t.map(|i| whole.uv[i]);
                    let aside = uv[0].min(uv[1]).min(uv[2]).floor();
                    wheel.uv.extend(uv.map(|uv| uv - aside));
                    false
                });
            }
            let wheels: Vec<_> = wheels.into_iter().flatten().map(around).collect();
            (wheels, prims.into_iter().filter(|p| !p.tris.is_empty()).collect())
        }
    };
    if two_wheels {
        // one on each side for the springs, the right ones with nothing to be seen
        wheels = wheels
            .into_iter()
            .flat_map(|(hub, part)| {
                let none = CarPart { tex: part.tex, ..default() };
                // (drawn in the bike's middle, with what is not the same on both its sides)
                let aside = hub.x - if hub.z > 0.0 { FORK_ASIDE } else { 0.0 };
                let mut part = part;
                part.pos.iter_mut().for_each(|p| p.x += aside);
                [(hub.with_x(BIKE_TRACK), part), (hub.with_x(-BIKE_TRACK), none)]
            })
            .collect();
    }
    assert_eq!(wheels.len(), 4, "a car has four wheels");
    // front left, front right, rear left, rear right
    wheels.sort_by_key(|(hub, _)| (hub.z < 0.0, hub.x < 0.0));

    let names = if let Flaps::Named(names) = &kind.flaps { *names } else { [""; 4] };
    let flap_of = |p: &Prim| names.iter().position(|f| !f.is_empty() && p.parent.starts_with(f));
    let mut flaps: Vec<Flap> = Vec::new();
    for prim in &rest {
        let Some(which) = flap_of(prim) else { continue };
        let (lo, hi) = bounds(&part(prim, kind.place, Vec3::ZERO).pos);
        let middle = (lo + hi) / 2.0;
        // doors turn about their front edge, and the lids about the one by the glass
        let (hinge, turn) = match which {
            0 => (Vec3::new(hi.x, middle.y, hi.z), Vec3::Y * -1.15),
            1 => (Vec3::new(lo.x, middle.y, hi.z), Vec3::Y * 1.15),
            2 => (Vec3::new(middle.x, hi.y, hi.z), Vec3::X * 1.0),
            _ => (Vec3::new(middle.x, hi.y, lo.z), Vec3::X * -1.0),
        };
        flaps.push(Flap { which, hinge, turn, part: part(prim, kind.place, hinge) });
    }
    let mut body: Vec<CarPart> =
        rest.iter().filter(|p| flap_of(p).is_none()).map(|p| part(p, kind.place, Vec3::ZERO)).collect();
    if two_wheels {
        for (part, prim) in body.iter_mut().zip(&rest) {
            let (front, others) = fork(part, prim.node == "Part_2");
            *part = others;
            flaps.push(Flap { which: FORK, hinge: BIKE_HEAD[0], turn: BIKE_HEAD[1], part: front });
        }
    }
    if let Flaps::Cut([door, boot, bonnet], upwards) = kind.flaps {
        let other = door.map(|[lo, hi]| [lo.with_x(-hi.x), hi.with_x(-lo.x)]);
        for (which, within) in [door, other, boot, bonnet].into_iter().enumerate() {
            let Some([lo, hi]) = within else { continue };
            for i in 0..body.len() {
                let (inside, outside) = cut(&body[i], lo, hi);
                if inside.tris.is_empty() {
                    continue;
                }
                body[i] = outside;
                let (lo, hi) = bounds(&inside.pos);
                let middle = (lo + hi) / 2.0;
                let (hinge, turn) = match which {
                    // (the Lamborghini's)
                    0 | 1 if upwards => (Vec3::new(middle.x, lo.y + 0.1, hi.z), Vec3::X * 0.95),
                    0 => (Vec3::new(hi.x, middle.y, hi.z), Vec3::Y * -1.15),
                    1 => (Vec3::new(lo.x, middle.y, hi.z), Vec3::Y * 1.15),
                    2 => (Vec3::new(middle.x, hi.y, hi.z), Vec3::X * 1.0),
                    _ => (Vec3::new(middle.x, hi.y, lo.z), Vec3::X * -1.0),
                };
                let mut part = inside;
                part.pos.iter_mut().for_each(|p| *p -= hinge);
                flaps.push(Flap { which, hinge, turn, part: finer(part) });
            }
        }
    }
    if !two_wheels {
        body = body.into_iter().map(finer).collect();
    }

    let mut shades = Vec::new();
    let textures = glb
        .doc
        .materials()
        .enumerate()
        .map(|(i, material)| {
            let mut image = glb.image(i);
            // the Renault's lamps are in a picture of their own
            if material.name() == Some("Material.002") {
                if let Some(info) = material.emissive_texture() {
                    add(&mut image, &glb.picture(&info.texture()));
                }
                // inside the wheel arches, on the picture's right, it is bare white
                for (x, _, p) in image.enumerate_pixels_mut() {
                    if x >= 90 && p.0[..3].iter().all(|&c| c > 200) {
                        *p = Rgba([12, 12, 14, 255]);
                    }
                }
            }
            let size = image.width().max(image.height());
            let image = if image.width() == image.height() { image } else { square(&image, size) };
            let image = resize(&image, size);
            shades.push(image.enumerate_pixels().map(|(x, y, p)| shade(name, i, size, [x, y], p)).collect());
            let light = kind.light;
            let lift = if light > 1.0 { 6.0 } else { 0.0 };
            let mut texture = solid_texture(&image, |c| (c as f64 * light + lift).min(255.0) as u8);
            if material.alpha_mode() == gltf::material::AlphaMode::Mask {
                cut_out(&mut texture, &image);
            }
            texture
        })
        .collect();

    let hubs = std::array::from_fn(|i| wheels[i].0);
    CarModel { body, wheels: wheels.into_iter().map(|w| w.1).collect(), hubs, flaps, textures, shades }
}

/// How light a texel is as paint, 1 being just the colour. Below 0 it is something else
fn shade(name: &str, material: usize, size: u32, [x, y]: [u32; 2], p: &Rgba<u8>) -> f32 {
    let [r, g, b] = [p[0], p[1], p[2]].map(f32::from);
    let light = (r + g + b) / 3.0;
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let (u, v) = (x as f32 / size as f32, y as f32 / size as f32);
    let part = match (name, material) {
        // what is dark blue, but not its windows, nor what is under it
        ("renault", 0) if b > r && light > 24.0 && !(0.39..0.7).contains(&u) => light / 85.0,
        // (it is black, and some of that has gone brown)
        ("lambo", 0) if light > 4.0 && light < 40.0 && r - b < 10.0 => (light / 20.0).clamp(0.3, 1.4),
        // everything grey on the sides, the lids and the roof
        ("bmw", 0) if most - least < 26.0 && light > 62.0 && v < 0.64 => (light / 165.0).min(1.3),
        ("cross", _) if b > 45.0 && b > r * 1.6 && b > g * 1.35 => b / 185.0,
        // its green and its rust, but not bare metal
        ("gun-truck", 0 | 1) if light > 40.0 && most - least >= 13.0 => (light / 105.0).min(1.4),
        _ => return -1.0,
    };
    part.max(0.0)
}

/// How far the motocross bike's front wheel and the lower half of its fork are to one
/// side of everything else in its model
const FORK_ASIDE: f32 = 0.028;

/// What of a motorbike turns with its handlebars, around the point they turn about, and
/// the rest. The "lower" half of the fork is put under the upper one
fn fork(part: &CarPart, lower: bool) -> (CarPart, CarPart) {
    // Everything that hangs together
    let mut group: Vec<usize> = (0..part.pos.len()).collect();
    fn first(group: &[usize], mut i: usize) -> usize {
        while group[i] != i {
            i = group[i];
        }
        i
    }
    let mut places = std::collections::HashMap::new();
    for (i, p) in part.pos.iter().enumerate() {
        let same = *places.entry((*p * 1000.0).round().as_ivec3()).or_insert(i);
        group[i] = first(&group, same);
    }
    for t in &part.tris {
        for i in 1..3 {
            let (a, b) = (first(&group, t[0]), first(&group, t[i]));
            group[b] = a;
        }
    }
    let mut boxes = std::collections::HashMap::new();
    for &i in part.tris.iter().flatten() {
        let (lo, hi) = boxes.entry(first(&group, i)).or_insert((Vec3::MAX, Vec3::MIN));
        (*lo, *hi) = (lo.min(part.pos[i]), hi.max(part.pos[i]));
    }
    // (what is not far behind the line that the fork is on, or is right at the front)
    let turns = |i: usize| {
        let (lo, hi) = boxes[&first(&group, i)];
        let middle = (lo + hi) / 2.0;
        middle.z + (middle.y - 0.543) * 0.48 - 0.444 > -0.045 || middle.z > 0.45
    };
    let new = || CarPart { tex: part.tex, ..default() };
    let (mut front, mut rest) = (new(), new());
    for t in &part.tris {
        let moves = turns(t[0]);
        let to = if moves { &mut front } else { &mut rest };
        let first = to.pos.len();
        let shift = BIKE_HEAD[0] + if lower { Vec3::X * FORK_ASIDE } else { Vec3::ZERO };
        to.pos.extend(t.map(|i| part.pos[i] - if moves { shift } else { Vec3::ZERO }));
        to.uv.extend(t.map(|i| part.uv[i]));
        to.tris.push([first, first + 1, first + 2]);
    }
    (front, rest)
}

/// What of a part is between two corners, and the rest of it
fn cut(part: &CarPart, lo: Vec3, hi: Vec3) -> (CarPart, CarPart) {
    type Shape = Vec<(Vec3, Vec2)>;
    let new = || CarPart { tex: part.tex, ..default() };
    let (mut inside, mut outside) = (new(), new());
    let add = |to: &mut CarPart, shape: &Shape| {
        let first = to.pos.len();
        to.pos.extend(shape.iter().map(|c| c.0));
        to.uv.extend(shape.iter().map(|c| c.1));
        to.tris.extend((2..shape.len()).map(|i| [first, first + i - 1, first + i]));
    };
    for t in &part.tris {
        let whole: Shape = t.iter().map(|&i| (part.pos[i], part.uv[i])).collect();
        let all = |f: fn(f32, f32) -> f32| {
            Vec3::from_array([0, 1, 2].map(|k| whole.iter().map(|c| c.0[k]).reduce(f).unwrap()))
        };
        let (from, to) = (all(f32::min), all(f32::max));
        if (0..3).any(|k| to[k] <= lo[k] || from[k] >= hi[k]) {
            add(&mut outside, &whole);
            continue;
        }
        // Along each side of the box, what is beyond it goes
        let mut left = whole;
        for k in 0..3 {
            for (edge, way) in [(lo[k], 1.0), (hi[k], -1.0)] {
                let (mut keep, mut drop) = (Shape::new(), Shape::new());
                for i in 0..left.len() {
                    let (a, b) = (left[i], left[(i + 1) % left.len()]);
                    let (da, db) = ((a.0[k] - edge) * way, (b.0[k] - edge) * way);
                    if da >= 0.0 { &mut keep } else { &mut drop }.push(a);
                    if (da >= 0.0) != (db >= 0.0) {
                        let t = da / (da - db);
                        let between = (a.0.lerp(b.0, t), a.1.lerp(b.1, t));
                        keep.push(between);
                        drop.push(between);
                    }
                }
                if drop.len() > 2 {
                    add(&mut outside, &drop);
                }
                left = keep;
            }
        }
        if left.len() > 2 {
            add(&mut inside, &left);
        }
    }
    (inside, outside)
}

/// Long triangles halved until they are short, as only corners can be dented
fn finer(part: CarPart) -> CarPart {
    const LONG: f32 = 0.55;
    let mut out = CarPart { tex: part.tex, ..default() };
    let whole = |t: &[usize; 3]| t.map(|i| (part.pos[i], part.uv[i]));
    let mut todo: Vec<[(Vec3, Vec2); 3]> = part.tris.iter().map(whole).collect();
    while let Some(t) = todo.pop() {
        let long = |i: usize| t[i].0.distance(t[(i + 1) % 3].0);
        let k = (1..3).fold(0, |best, i| if long(i) > long(best) { i } else { best });
        let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
        if long(k) <= LONG {
            let first = out.pos.len();
            out.pos.extend(t.map(|c| c.0));
            out.uv.extend(t.map(|c| c.1));
            out.tris.push([first, first + 1, first + 2]);
            continue;
        }
        let middle = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
        todo.extend([[a, middle, c], [middle, b, c]]);
    }
    out
}

fn square(image: &RgbaImage, size: u32) -> RgbaImage {
    image::imageops::resize(image, size, size, FilterType::Nearest)
}

/// Keep what is see-through that way
fn cut_out(texture: &mut Texture, image: &RgbaImage) {
    for (p, from) in texture.rgba.chunks_exact_mut(4).zip(image.pixels()) {
        if from[3] < 128 {
            p.fill(0);
        }
    }
}

fn add(image: &mut RgbaImage, light: &RgbaImage) {
    let light = image::imageops::resize(light, image.width(), image.height(), FilterType::Nearest);
    for (p, l) in image.pixels_mut().zip(light.pixels()) {
        for k in 0..3 {
            p[k] = p[k].saturating_add(l[k]);
        }
    }
}
