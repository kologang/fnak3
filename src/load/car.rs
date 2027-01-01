//! The car: its body, number plates and wheels, in metres from the middle, with
//! x to the left, y up and z forwards.

use bevy::math::{DMat4, DVec3, Vec3};
use image::{imageops::FilterType, Rgba, RgbaImage};

use super::{resize, solid_texture, Glb, Prim};
use crate::data::{CarModel, CarPart};

/// The model is 5.7 m long, which a small saloon is not
const SCALE: f64 = 0.77;
/// Its middle is a little to one side
const MIDDLE: f64 = -0.081;

/// The model's own axes: x forwards, y left and z up
fn place(p: DVec3) -> Vec3 {
    (DVec3::new(p.y - MIDDLE, p.z, p.x) * SCALE).as_vec3()
}

fn part(prim: &Prim, middle: Vec3) -> CarPart {
    CarPart {
        pos: prim.pos.iter().map(|&p| place(p) - middle).collect(),
        uv: prim.uv.iter().map(|uv| uv.as_vec2()).collect(),
        tris: prim.tris.clone(),
        tex: prim.material,
    }
}

pub fn load(glb: &Glb) -> CarModel {
    // from the car's own node down, leaving out how it was turned for display
    let car = glb.doc.nodes().find(|n| n.name() == Some("Car")).expect("a node called Car");
    let mut prims = Vec::new();
    for node in car.children() {
        glb.walk(node, DMat4::IDENTITY, &mut prims);
    }

    let (tires, body): (Vec<Prim>, Vec<Prim>) = prims.into_iter().partition(|p| p.node.starts_with("Tire"));
    assert_eq!(tires.len(), 4, "a car has four wheels");
    let mut wheels: Vec<(Vec3, CarPart)> = tires
        .iter()
        .map(|tire| {
            let at = || tire.pos.iter().map(|&p| place(p));
            let hub = (at().fold(Vec3::MAX, Vec3::min) + at().fold(Vec3::MIN, Vec3::max)) / 2.0;
            (hub, part(tire, hub))
        })
        .collect();
    // front left, front right, rear left, rear right
    wheels.sort_by_key(|(hub, _)| (hub.z < 0.0, hub.x < 0.0));

    let textures = glb
        .doc
        .materials()
        .enumerate()
        .map(|(i, material)| {
            let mut image = glb.image(i);
            // the lamps are in a picture of their own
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
            solid_texture(&resize(&image, size), |c| (c as f64 * 1.4 + 6.0).min(255.0) as u8)
        })
        .collect();

    let hubs = std::array::from_fn(|i| wheels[i].0);
    CarModel {
        body: body.iter().map(|p| part(p, Vec3::ZERO)).collect(),
        wheels: wheels.into_iter().map(|w| w.1).collect(),
        hubs,
        textures,
    }
}

fn square(image: &RgbaImage, size: u32) -> RgbaImage {
    image::imageops::resize(image, size, size, FilterType::Nearest)
}

fn add(image: &mut RgbaImage, light: &RgbaImage) {
    let light = image::imageops::resize(light, image.width(), image.height(), FilterType::Nearest);
    for (p, l) in image.pixels_mut().zip(light.pixels()) {
        for k in 0..3 {
            p[k] = p[k].saturating_add(l[k]);
        }
    }
}
