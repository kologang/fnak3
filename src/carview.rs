//! Draws the cars, their fire and explosions, and plays their engines.

use std::collections::HashMap;

use bevy::{
    asset::RenderAssetUsages,
    audio::{SpatialAudioSink, Volume},
    camera::visibility::{NoFrustumCulling, RenderLayers},
    image::ImageSamplerDescriptor,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use bevy_psx::prelude::*;

use crate::car::{Car, BIKE_HEAD, BLAST_TIME, FUSE};
use crate::data::{CarPart, Texture, FORK};
use crate::game::{Game, State};
use crate::guns::TRACER_TIME;
use crate::paint::repaint;
use crate::scene::{self, glow, image, material, WORLD};
use crate::sound::heard;
use crate::Running;

const PUFFS: usize = 170;
const TRACERS: usize = 12;
/// The health below which a car smokes
const SMOKES: f32 = 650.0;
const BLAST_PUFFS: usize = 16;

/// What is drawn of each kind of car
struct Look {
    body: Vec<(Handle<Mesh>, usize)>,
    flaps: Vec<(Handle<Mesh>, usize)>,
    wheels: Vec<(Handle<Mesh>, usize)>,
}

/// What a car's textures look like: its kind, whether it is a wreck, and its colour
type Coat = (usize, bool, Option<u32>);

#[derive(Resource)]
pub struct CarAssets {
    looks: Vec<Look>,
    /// a material for each texture, made when a car first looks like that
    coats: HashMap<Coat, Vec<Handle<PsxMaterial>>>,
    fire: Handle<PsxMaterial>,
    smoke: Handle<PsxMaterial>,
    /// the outside of nitro's flame and its middle
    jets: [(Handle<Mesh>, Handle<PsxMaterial>); 2],
    engine: Handle<AudioSource>,
}

/// A car's entity, by its number
#[derive(Component)]
pub struct CarBody(u32);

#[derive(Component)]
pub struct CarWheel(u32, usize);

/// A part of a car's body that dents: one of the body's, or after those one of its
/// flaps, and the dents it is shown with
#[derive(Component)]
pub struct Panel(u32, usize, [f32; 8]);

/// Which texture a part has, and whether it is sprayed with the rest
#[derive(Component)]
pub struct Painted(usize, bool);

/// Nitro's blue fire behind an exhaust, and how long it is
#[derive(Component)]
pub struct Jet(u32, f32);

#[derive(Component)]
pub struct JetLight(u32);

/// A ball of fire or smoke
#[derive(Component)]
pub struct Puff(usize);

/// One of the RPG's rockets, and the light of the last one
#[derive(Component)]
pub struct RocketMesh(usize);
#[derive(Component)]
pub struct RocketLight;

#[derive(Component)]
pub struct Tracer(usize);

#[derive(Component)]
pub struct FireLight;

#[derive(Component)]
pub struct Engine(u32);

fn mesh(part: &CarPart) -> Mesh {
    mesh_at(part, part.pos.clone())
}

/// A part pushed in where the car is dented. "hinge" is where it is on the car
fn dented(part: &CarPart, hinge: Vec3, dents: &[f32; 8], (lo, hi): (Vec3, Vec3)) -> Mesh {
    let middle = (lo + hi) / 2.0;
    let half = (hi - lo) / 2.0;
    // (a motorbike has less to push in)
    let give = (half.x / 0.8).min(1.0);
    let pos = part.pos.iter().map(|&p| {
        let at = p + hinge - middle;
        let mut moved = Vec3::ZERO;
        for (k, &dent) in dents.iter().enumerate().filter(|d| *d.1 > 0.0) {
            let (s, c) = (k as f32 * std::f32::consts::TAU / 8.0).sin_cos();
            // (the corners are further out than a circle has them)
            let out = 1.0 / s.abs().max(c.abs());
            let spot = Vec3::new(s * out * half.x, 0.0, c * out * half.z);
            let near = (1.0 - (at - spot).with_y(0.0).length() / 1.35).max(0.0);
            // the same for vertices in the same place, or it would come apart
            let cell = (at * 9.0).round();
            let rough = (cell.dot(Vec3::new(12.9, 78.2, 37.7)).sin() * 43758.5).rem_euclid(1.0);
            let deep = dent * near * (0.35 + 0.65 * rough);
            moved -= Vec3::new(s * 0.34, 0.1 * (rough - 0.3), c * 0.5) * deep * give;
        }
        p + moved
    });
    mesh_at(part, pos.collect())
}

fn mesh_at(part: &CarPart, pos: Vec<Vec3>) -> Mesh {
    let indices = part.tris.iter().flatten().map(|&i| i as u32).collect();
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, part.uv.clone())
        .with_inserted_indices(Indices::U32(indices));
    mesh.compute_smooth_normals();
    mesh
}

pub fn setup(
    mut commands: Commands,
    game: Res<Running>,
    settings: Res<PsxSettings>,
    asset_server: Res<AssetServer>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<PsxMaterial>>,
) {
    let looks = game
        .0
        .data
        .cars
        .iter()
        .map(|car| {
            let mut all = |parts: &[CarPart]| parts.iter().map(|p| (meshes.add(mesh(p)), p.tex)).collect();
            let (body, wheels) = (all(&car.body), all(&car.wheels));
            let flaps = car.flaps.iter().map(|f| (meshes.add(mesh(&f.part)), f.part.tex)).collect();
            Look { body, flaps, wheels }
        })
        .collect();

    let mut plain = |colors: &[[u8; 4]; 3]| {
        let texture = Texture { size: 3, rgba: colors.concat().repeat(3) };
        let texture = images.add(image(&texture, ImageSamplerDescriptor::linear()));
        materials.add(material(&settings, texture, false, false))
    };
    let fire = plain(&[[255, 225, 120, 255], [240, 120, 15, 255], [150, 35, 0, 255]]);
    let smoke = plain(&[[34, 32, 32, 255], [24, 22, 22, 255], [14, 13, 13, 255]]);

    let blue = plain(&[[120, 190, 255, 255], [30, 90, 255, 255], [20, 40, 210, 255]]);
    let white = plain(&[[235, 250, 255, 255], [190, 230, 255, 255], [140, 205, 255, 255]]);
    // (pointing backwards, from the exhaust)
    let mut cone = |radius: f32| {
        let cone = Cone { radius, height: 1.0 }.mesh().resolution(7).build();
        meshes.add(
            cone.translated_by(Vec3::Y * 0.5).rotated_by(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
        )
    };
    let jets = [(cone(0.1), blue), (cone(0.065), white)];

    let ball = meshes.add(Sphere::new(1.0).mesh().ico(1).expect("a small sphere"));
    for i in 0..PUFFS {
        commands.spawn((
            Puff(i),
            Mesh3d(ball.clone()),
            MeshMaterial3d(fire.clone()),
            Visibility::Hidden,
            RenderLayers::layer(WORLD),
        ));
    }
    commands.spawn((
        FireLight,
        PointLight {
            color: Color::srgb(1.0, 0.6, 0.25),
            intensity: 0.0,
            range: 25.0,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::default(),
        RenderLayers::layer(WORLD),
    ));
    let rocket = meshes.add(scene::rocket_mesh(&game.0.data));
    let look = images.add(scene::image(&game.0.data.rpg.tex, ImageSamplerDescriptor::nearest()));
    let look = materials.add(material(&settings, look, false, true));
    for i in 0..crate::rocket::MAX_ROCKETS {
        commands.spawn((
            RocketMesh(i),
            Mesh3d(rocket.clone()),
            MeshMaterial3d(look.clone()),
            Visibility::Hidden,
            RenderLayers::layer(WORLD),
        ));
    }
    commands.spawn((
        RocketLight,
        PointLight { color: Color::srgb(1.0, 0.65, 0.3), intensity: 0.0, range: 14.0, ..default() },
        Transform::default(),
        RenderLayers::layer(WORLD),
    ));
    let trail = meshes.add(Cuboid::new(0.035, 0.035, 1.0));
    for i in 0..TRACERS {
        commands.spawn((
            Tracer(i),
            Mesh3d(trail.clone()),
            MeshMaterial3d(fire.clone()),
            Visibility::Hidden,
            NoFrustumCulling,
            RenderLayers::layer(WORLD),
        ));
    }
    commands.insert_resource(CarAssets {
        looks,
        coats: default(),
        fire,
        smoke,
        jets,
        engine: asset_server.load("sounds/engine.wav"),
    });
}

/// The cars in the world: new ones, those that have gone, and where they are
pub fn update_cars(
    mut commands: Commands,
    game: Res<Running>,
    settings: Res<PsxSettings>,
    mut assets: ResMut<CarAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<PsxMaterial>>,
    mut bodies: Query<(Entity, &CarBody, &mut Transform, &Children), Without<CarWheel>>,
    mut wheels: Query<(&CarWheel, &mut Transform), Without<CarBody>>,
    mut panels: Query<(&mut Panel, &mut Transform, &mut Mesh3d), (Without<CarBody>, Without<CarWheel>)>,
    mut parts: Query<(&Painted, &mut MeshMaterial3d<PsxMaterial>)>,
) {
    let game = &game.0;
    let find = |id: u32| game.cars.iter().find(|car| car.id == id);
    // (with this many they have tried out a good deal of paint)
    if assets.coats.len() > 40 {
        let worn: Vec<Coat> =
            game.cars.iter().flat_map(|car| [true, false].map(|all| coat(car, all))).collect();
        assets.coats.retain(|coat, _| worn.contains(coat));
    }
    for car in &game.cars {
        let model = &game.data.cars[car.kind];
        for all in [true, false] {
            let (_, _, colour) = coat(car, all);
            assets.coats.entry(coat(car, all)).or_insert_with(|| {
                let textures = model.textures.iter().zip(&model.shades);
                textures
                    .map(|(texture, shades)| {
                        let painted = colour.map(|colour| repaint(texture, shades, colour));
                        let texture = painted.as_ref().unwrap_or(texture);
                        let masked = texture.rgba.chunks_exact(4).any(|p| p[3] == 0);
                        let picture = images.add(image(texture, ImageSamplerDescriptor::nearest()));
                        let mut m = material(&settings, picture, masked, true);
                        m.base.emissive = glow(if car.wreck { 42.0 } else { 128.0 });
                        materials.add(m)
                    })
                    .collect()
            });
        }
    }
    for (entity, body, mut transform, children) in &mut bodies {
        let Some(car) = find(body.0) else {
            commands.entity(entity).despawn();
            continue;
        };
        *transform = car.shown();
        for &child in children {
            if let Ok((painted, mut material)) = parts.get_mut(child) {
                let paint = &assets.coats[&coat(car, painted.1)][painted.0];
                if material.0 != *paint {
                    material.0 = paint.clone();
                }
            }
        }
    }
    for (wheel, mut transform) in &mut wheels {
        if let Some(car) = find(wheel.0) {
            *transform = wheel_place(game, car, wheel.1);
        }
    }
    for (mut panel, mut transform, mut shown) in &mut panels {
        let Some(car) = find(panel.0) else { continue };
        let model = &game.data.cars[car.kind];
        let flap = panel.1.checked_sub(model.body.len()).map(|i| &model.flaps[i]);
        if let Some(flap) = flap {
            let angle = if flap.which == FORK { car.bars() } else { car.open[flap.which] };
            transform.rotation = Quat::from_scaled_axis(flap.turn * angle);
        }
        if panel.2 != car.dents {
            panel.2 = car.dents;
            let all = || model.body.iter().flat_map(|part| part.pos.iter().copied());
            let bounds = (all().fold(Vec3::MAX, Vec3::min), all().fold(Vec3::MIN, Vec3::max));
            let (part, hinge) = flap
                .map_or((&model.body[panel.1.min(model.body.len() - 1)], Vec3::ZERO), |f| (&f.part, f.hinge));
            shown.0 = meshes.add(dented(part, hinge, &car.dents, bounds));
        }
    }
    for car in &game.cars {
        if bodies.iter().any(|b| b.1 .0 == car.id) {
            continue;
        }
        let look = &assets.looks[car.kind];
        let part = |(mesh, tex): &(Handle<Mesh>, usize), sprayed: bool| {
            let paint = MeshMaterial3d(assets.coats[&coat(car, sprayed)][*tex].clone());
            (Mesh3d(mesh.clone()), paint, Painted(*tex, sprayed), RenderLayers::layer(WORLD))
        };
        commands.spawn((CarBody(car.id), car.shown(), Visibility::default())).with_children(|parent| {
            for (i, body) in look.body.iter().enumerate() {
                parent.spawn((part(body, true), Panel(car.id, i, [0.0; 8]), Transform::default()));
            }
            for (i, flap) in look.flaps.iter().enumerate() {
                let hinge = game.data.cars[car.kind].flaps[i].hinge;
                let panel = Panel(car.id, look.body.len() + i, [0.0; 8]);
                parent.spawn((part(flap, true), panel, Transform::from_translation(hinge)));
            }
            let exhaust = car.handling().exhaust;
            for x in [-exhaust.x, exhaust.x] {
                for ((mesh, material), (length, back)) in assets.jets.iter().zip([(0.75, 0.0), (0.35, 0.02)])
                {
                    parent.spawn((
                        Jet(car.id, length),
                        Mesh3d(mesh.clone()),
                        MeshMaterial3d(material.clone()),
                        Transform::from_translation(Vec3::new(x, exhaust.y, exhaust.z - back)),
                        Visibility::Hidden,
                        RenderLayers::layer(WORLD),
                    ));
                }
            }
            parent.spawn((
                JetLight(car.id),
                PointLight {
                    color: Color::srgb(0.3, 0.55, 1.0),
                    intensity: 0.0,
                    range: 6.0,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_translation(exhaust.with_x(0.0) - Vec3::Z * 0.5),
                RenderLayers::layer(WORLD),
            ));
            for (i, wheel) in look.wheels.iter().enumerate() {
                // (a motorbike has only two)
                if game.data.cars[car.kind].wheels[i].tris.is_empty() {
                    continue;
                }
                parent.spawn((
                    part(wheel, car.handling().two_wheels),
                    CarWheel(car.id, i),
                    wheel_place(game, car, i),
                ));
            }
        });
    }
}

/// How a car's parts look now, those that are "sprayed" or the others
fn coat(car: &Car, sprayed: bool) -> Coat {
    (car.kind, car.wreck, car.colour.filter(|_| sprayed))
}

fn wheel_place(game: &Game, car: &Car, i: usize) -> Transform {
    let wheel = car.wheels[i];
    let mut hub = game.data.cars[car.kind].hubs[i];
    if car.handling().two_wheels {
        // between the two that it has for the springs, and the front one in its fork
        hub.x = 0.0;
        hub.y += (wheel.offset + car.wheels[i ^ 1].offset) / 2.0;
        let [head, axis] = BIKE_HEAD;
        let turn = Quat::from_scaled_axis(axis * if i < 2 { car.bars() } else { 0.0 });
        return Transform::from_translation(head + turn * (hub - head))
            .with_rotation(turn * Quat::from_rotation_x(wheel.roll));
    }
    Transform::from_translation(hub + Vec3::Y * wheel.offset)
        .with_rotation(Quat::from_rotation_y(wheel.turn) * Quat::from_rotation_x(wheel.roll))
}

/// The blue flames flicker while nitro burns
pub fn update_jets(
    game: Res<Running>,
    time: Res<Time>,
    mut jets: Query<(&Jet, &mut Transform, &mut Visibility)>,
    mut lights: Query<(&JetLight, &mut PointLight)>,
) {
    let burning = |id: u32| game.0.cars.iter().any(|car| car.id == id && car.burning);
    let t = time.elapsed_secs();
    for (jet, mut transform, mut visibility) in &mut jets {
        let on = burning(jet.0);
        visibility.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
        if on {
            let flicker = 0.85 + 0.25 * (t * 71.0 + transform.translation.x * 9.0).sin() * (t * 43.0).cos();
            transform.scale = Vec3::new(flicker, flicker, jet.1 * flicker);
        }
    }
    for (light, mut lamp) in &mut lights {
        lamp.intensity = if burning(light.0) { 60_000.0 } else { 0.0 };
    }
}

/// A number from 0 to 1 that looks random, the same each time
pub fn scatter(i: usize, salt: usize) -> f32 {
    let n = (i * 127 + salt * 311 + 17) as f32;
    (n.sin() * 43758.547).rem_euclid(1.0)
}

/// Every ball of fire and smoke now: where, how big, and whether it is smoke
fn puffs(game: &Game) -> Vec<(Vec3, f32, bool)> {
    let mut out = Vec::new();
    for &(at, t) in &game.blasts {
        for i in 0..BLAST_PUFFS {
            let angle = scatter(i, 1) * std::f32::consts::TAU;
            let rise = scatter(i, 2);
            let way = Vec3::new(angle.cos(), 0.2 + rise * 1.3, angle.sin());
            let burst = 1.0 - (-t * 5.0).exp();
            let place = at + way * burst * (1.0 + 2.2 * scatter(i, 3)) + Vec3::Y * t * (0.6 + rise);
            let size = (0.4 + burst * (0.6 + 0.7 * scatter(i, 4))) * (1.0 - t / BLAST_TIME).max(0.0).sqrt();
            out.push((place, size, t > 0.35 + 0.6 * scatter(i, 5)));
        }
    }
    // A rocket's flame, and the smoke it leaves behind
    for rocket in &game.rockets {
        out.push((
            rocket.pos - rocket.way * 0.55,
            0.1 + 0.04 * scatter((rocket.age * 90.0) as usize, 1),
            false,
        ));
        for i in 1..14 {
            let back = i as f32 * 0.75 - rocket.gone % 0.75;
            // (nor right in front of whoever fired it)
            if back + 2.5 < rocket.gone {
                let at = rocket.pos - rocket.way * (0.6 + back);
                out.push((at + Vec3::Y * back * 0.02, 0.06 + back * 0.014, true));
            }
        }
    }
    // Smoke from a battered one, thicker the less health it has
    let smoking = |car: &&Car| !car.wreck && car.health < SMOKES;
    for car in game.cars.iter().filter(smoking) {
        for i in 0..4 {
            let t = (car.age * 0.9 + i as f32 / 4.0).fract();
            let at = car.point(engine(car, scatter(i, 8) * 0.8 - 0.4, 0.0));
            let strength = (0.15 + (SMOKES - car.health) / 900.0).min(0.65);
            out.push((at + Vec3::Y * t * 1.5, strength * (0.15 + 0.35 * t) * (1.0 - t * t), true));
        }
    }
    // Flames from the bonnet: more and more before it blows, and on the wreck
    for car in &game.cars {
        let burning = if car.on_fire() { 0.9 } else { car.flipped / FUSE };
        let strength = if car.wreck { (1.0 - car.age / 12.0).max(0.0) } else { burning };
        if strength <= 0.0 {
            continue;
        }
        for i in 0..5 {
            let t = (car.age * 1.3 + i as f32 / 5.0).fract();
            let at = car.point(engine(car, scatter(i, 6) - 0.5, scatter(i, 7) - 0.3));
            let place = at + Vec3::Y * (0.2 + t * 1.6);
            out.push((place, 0.3 * strength * (1.0 - t * 0.6), t > 0.55));
        }
    }
    // The truck's guns, and the dust where they hit
    for &(from, to, t) in &game.tracers {
        let left = 1.0 - t / TRACER_TIME;
        out.push((from, 0.16 * left, false));
        out.push((to, 0.05 + 0.12 * (1.0 - left), true));
    }
    out
}

/// Where a car burns: under its bonnet, somewhere across and along that
fn engine(car: &Car, across: f32, along: f32) -> Vec3 {
    let h = car.handling();
    if h.two_wheels {
        Vec3::new(across * 0.3, 0.3, along * 0.4)
    } else {
        Vec3::new(across, h.deck - 0.15, h.front * 0.72 + along * 0.5)
    }
}

/// The RPG's rockets on their way
pub fn update_rockets(
    game: Res<Running>,
    mut rockets: Query<(&RocketMesh, &mut Transform, &mut Visibility), Without<RocketLight>>,
    mut lights: Query<(&mut Transform, &mut PointLight), With<RocketLight>>,
) {
    for (mesh, mut transform, mut visibility) in &mut rockets {
        let Some(rocket) = game.0.rockets.get(mesh.0) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        let up = if rocket.way.y.abs() > 0.99 { Vec3::X } else { Vec3::Y };
        *transform = Transform::from_translation(rocket.pos).looking_to(-rocket.way, up);
        transform.rotate_local_z(rocket.age * 9.0);
    }
    for (mut transform, mut light) in &mut lights {
        let last = game.0.rockets.last();
        light.intensity = last.map_or(0.0, |_| 90_000.0);
        if let Some(rocket) = last {
            transform.translation = rocket.pos - rocket.way * 0.8;
        }
    }
}

/// The trails of the truck's bullets
pub fn update_tracers(game: Res<Running>, mut trails: Query<(&Tracer, &mut Transform, &mut Visibility)>) {
    for (trail, mut transform, mut visibility) in &mut trails {
        let Some(&(from, to, t)) = game.0.tracers.get(trail.0) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        // a streak that has gone some of the way
        let (way, far) = ((to - from).normalize_or(Vec3::Z), from.distance(to));
        let length = far.min(7.0);
        let start = (far - length) * (t / TRACER_TIME).min(1.0);
        *transform = Transform::from_translation(from + way * (start + length / 2.0))
            .looking_to(way, if way.y.abs() > 0.99 { Vec3::X } else { Vec3::Y })
            .with_scale(Vec3::new(1.0, 1.0, length));
    }
}

pub fn update_fire(
    game: Res<Running>,
    assets: Res<CarAssets>,
    mut balls: Query<(&Puff, &mut Transform, &mut Visibility, &mut MeshMaterial3d<PsxMaterial>)>,
    mut lights: Query<(&mut Transform, &mut PointLight), (With<FireLight>, Without<Puff>)>,
) {
    let puffs = puffs(&game.0);
    for (puff, mut transform, mut visibility, mut material) in &mut balls {
        let Some(&(at, size, smoke)) = puffs.get(puff.0) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        *transform = Transform::from_translation(at).with_scale(Vec3::splat(size.max(0.01)));
        let wanted = if smoke { &assets.smoke } else { &assets.fire };
        if material.0 != *wanted {
            material.0 = wanted.clone();
        }
    }
    for (mut transform, mut light) in &mut lights {
        let last = game.0.blasts.last();
        light.intensity = last.map_or(0.0, |b| 1_500_000.0 * (1.0 - b.1 / 0.8).max(0.0));
        if let Some(blast) = last {
            transform.translation = blast.0 + Vec3::Y;
        }
    }
}

/// An engine's sound for each car that is being driven
pub fn update_engines(
    mut commands: Commands,
    game: Res<Running>,
    pads: Res<crate::pads::Pads>,
    assets: Res<CarAssets>,
    mut engines: Query<(Entity, &Engine, &mut Transform, Option<&mut SpatialAudioSink>)>,
) {
    let game = &game.0;
    let waiting = (pads.menu().is_some() && game.online.is_none())
        || (game.players[0].inventory && !game.players[1].active)
        || game.is_frozen();
    let running = |car: &&Car| game.state == State::Play && !waiting && !car.wreck && car.driver().is_some();
    for (entity, engine, mut transform, sink) in &mut engines {
        match game.cars.iter().filter(running).find(|car| car.id == engine.0) {
            None => commands.entity(entity).despawn(),
            Some(car) => {
                let (place, near) = heard(game, car.pos, 12.0);
                *transform = place;
                if let Some(mut sink) = sink {
                    // (nitro makes it scream)
                    let boost = if car.burning { 1.25 } else { 1.0 };
                    sink.set_speed((0.6 + 1.5 * car.revs) * boost * car.handling().pitch);
                    sink.set_volume(Volume::Linear((0.22 + 0.25 * car.revs) * near));
                }
            }
        }
    }
    for car in game.cars.iter().filter(running) {
        if engines.iter().all(|e| e.1 .0 != car.id) {
            let (place, near) = heard(game, car.pos, 12.0);
            commands.spawn((
                Engine(car.id),
                place,
                AudioPlayer::new(assets.engine.clone()),
                PlaybackSettings::LOOP
                    .with_spatial(true)
                    .with_volume(Volume::Linear(0.22 * near))
                    .with_speed(0.6),
            ));
        }
    }
}
