//! The cars: their bodies, number plates, doors and wheels, in metres from the
//! middle, with x to the left, y up and z forwards. They stand 0.38 m under it.

use bevy::math::{DMat4, DVec3, Vec3};
use image::{imageops::FilterType, Rgba, RgbaImage};

use super::{resize, solid_texture, Glb, Prim};
use crate::data::{CarModel, CarPart, Flap, Texture};

/// What is particular about a model
struct Kind {
    /// the node everything hangs from, left out with how it was turned for display.
    /// None for the whole scene as it is shown
    root: Option<&'static str>,
    place: fn(DVec3) -> DVec3,
    /// how the wheels' names start
    wheels: &'static str,
    /// of the left door, the right one, the boot and the bonnet
    flaps: [&'static str; 4],
    /// how much lighter it is made, to be seen at night
    light: f64,
}

fn kind(name: &str) -> Kind {
    match name {
        // 5.7 m long, which a small saloon is not, and a little to one side
        "renault" => Kind {
            root: Some("Car"),
            place: |p| DVec3::new(p.y + 0.081, p.z, p.x) * 0.77,
            wheels: "Tire",
            flaps: [""; 4],
            light: 1.4,
        },
        "lambo" => Kind {
            root: None,
            place: |p| p * 0.5 + DVec3::Y * 0.23,
            wheels: "diablo_wheel",
            flaps: [""; 4],
            light: 2.3,
        },
        "bmw" => Kind {
            root: None,
            place: |p| DVec3::new(p.z, p.y - 0.43, -p.x),
            wheels: "Wheel ",
            flaps: ["Left Door", "Right Door", "Boot", "Hood"],
            light: 1.0,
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

    let (tires, rest): (Vec<Prim>, Vec<Prim>) =
        prims.into_iter().partition(|p| p.node.starts_with(kind.wheels) || p.parent.starts_with(kind.wheels));
    assert_eq!(tires.len(), 4, "a car has four wheels");
    let mut wheels: Vec<(Vec3, CarPart)> = tires
        .iter()
        .map(|tire| {
            let (lo, hi) = bounds(&part(tire, kind.place, Vec3::ZERO).pos);
            let hub = (lo + hi) / 2.0;
            (hub, part(tire, kind.place, hub))
        })
        .collect();
    // front left, front right, rear left, rear right
    wheels.sort_by_key(|(hub, _)| (hub.z < 0.0, hub.x < 0.0));

    let flap_of = |p: &Prim| kind.flaps.iter().position(|f| !f.is_empty() && p.parent.starts_with(f));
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
    let body =
        rest.iter().filter(|p| flap_of(p).is_none()).map(|p| part(p, kind.place, Vec3::ZERO)).collect();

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
            let light = kind.light;
            let lift = if light > 1.0 { 6.0 } else { 0.0 };
            let mut texture =
                solid_texture(&resize(&image, size), |c| (c as f64 * light + lift).min(255.0) as u8);
            if material.alpha_mode() == gltf::material::AlphaMode::Mask {
                cut_out(&mut texture, &image);
            }
            texture
        })
        .collect();

    let hubs = std::array::from_fn(|i| wheels[i].0);
    CarModel { body, wheels: wheels.into_iter().map(|w| w.1).collect(), hubs, flaps, textures }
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
