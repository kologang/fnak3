//! Draws the skibidi viruses, and the flash, fireball and mushroom cloud they end in.

use std::f32::consts::TAU;

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::{NoFrustumCulling, RenderLayers},
    image::ImageSamplerDescriptor,
    mesh::PrimitiveTopology,
    prelude::*,
};
use bevy_psx::prelude::*;

use crate::carview::scatter;
use crate::data::Texture;
use crate::scene::{glow, image, material, WORLD};
use crate::virus::{Nuke, MAX_VIRUSES, NUKE_TIME};
use crate::Running;

/// Of each explosion: the cloud's cap, its stem, and the dust around its foot
const CAP: usize = 40;
const STEM: usize = 18;
const DUST: usize = 22;
const CLOUD: usize = CAP + STEM + DUST;
/// How many of them are drawn at once
const SHOWN: usize = 2;

#[derive(Component)]
pub struct VirusMesh(usize);

/// A ball of an explosion's cloud
#[derive(Component)]
pub struct Cloud(usize);

/// The wave that runs out over the ground
#[derive(Component)]
pub struct Wave(usize);

#[derive(Component)]
pub struct NukeLight;

/// White hot, fire, dying fire, and smoke
#[derive(Resource)]
pub struct Heat([Handle<PsxMaterial>; 4]);

/// The model is one even grey: each side gets the shade it has in the light
fn virus_mesh(tris: &[[Vec3; 3]]) -> Mesh {
    let light = Vec3::new(0.35, 0.85, 0.4).normalize();
    let (mut positions, mut uvs) = (Vec::<Vec3>::new(), Vec::new());
    for t in tris {
        let normal = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or(Vec3::Y);
        // (and the gaps between the spikes are darker)
        let deep = (t[0] + t[1] + t[2]).length() / 3.0;
        let shade = (0.30 + 0.32 * (normal.dot(light) * 0.5 + 0.5) + 0.38 * deep).clamp(0.02, 0.98);
        positions.extend(t);
        uvs.extend([[shade, 0.5]; 3]);
    }
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.compute_flat_normals();
    mesh
}

pub fn setup(
    mut commands: Commands,
    game: Res<Running>,
    settings: Res<PsxSettings>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<PsxMaterial>>,
) {
    let greys: Vec<u8> = (0..16u32).flat_map(|i| [(i * 14 + 10) as u8; 3].into_iter().chain([255])).collect();
    let greys = Texture { size: 16, rgba: greys.repeat(16) };
    let greys = images.add(image(&greys, ImageSamplerDescriptor::nearest()));
    let mut skin = material(&settings, greys, false, true);
    skin.base.emissive = glow(118.0);
    let ball = meshes.add(virus_mesh(&game.0.data.virus));
    for i in 0..MAX_VIRUSES {
        commands.spawn((
            VirusMesh(i),
            Mesh3d(ball.clone()),
            // (each has its own colour)
            MeshMaterial3d(materials.add(skin.clone())),
            Visibility::Hidden,
            RenderLayers::layer(WORLD),
        ));
    }

    // (one sees it from far away, where the fog hides everything else)
    let mut hot = |colours: [[u8; 4]; 3]| {
        let texture = Texture { size: 3, rgba: colours.concat().repeat(3) };
        let texture = images.add(image(&texture, ImageSamplerDescriptor::linear()));
        let mut m = material(&settings, texture, false, true);
        m.base.fog_enabled = false;
        materials.add(m)
    };
    let heat = [
        hot([[255, 255, 235, 255], [255, 245, 190, 255], [255, 225, 130, 255]]),
        hot([[255, 200, 80, 255], [245, 125, 20, 255], [190, 60, 5, 255]]),
        hot([[190, 75, 20, 255], [125, 45, 20, 255], [75, 32, 22, 255]]),
        hot([[104, 92, 84, 255], [72, 63, 58, 255], [44, 39, 37, 255]]),
    ];
    let puff = meshes.add(Sphere::new(1.0).mesh().ico(1).expect("a small sphere"));
    for i in 0..SHOWN * CLOUD {
        commands.spawn((
            Cloud(i),
            Mesh3d(puff.clone()),
            MeshMaterial3d(heat[0].clone()),
            Visibility::Hidden,
            RenderLayers::layer(WORLD),
        ));
    }
    let ring =
        meshes.add(Torus { minor_radius: 0.045, major_radius: 1.0 }.mesh().major_resolution(28).build());
    for i in 0..SHOWN {
        commands.spawn((
            Wave(i),
            Mesh3d(ring.clone()),
            MeshMaterial3d(heat[0].clone()),
            Visibility::Hidden,
            NoFrustumCulling,
            RenderLayers::layer(WORLD),
        ));
    }
    commands.spawn((
        NukeLight,
        PointLight {
            color: Color::srgb(1.0, 0.72, 0.42),
            intensity: 0.0,
            range: 160.0,
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::default(),
        RenderLayers::layer(WORLD),
    ));
    commands.insert_resource(Heat(heat));
}

pub fn update_viruses(
    game: Res<Running>,
    mut materials: ResMut<Assets<PsxMaterial>>,
    mut viruses: Query<(&VirusMesh, &mut Transform, &mut Visibility, &MeshMaterial3d<PsxMaterial>)>,
) {
    for (mesh, mut transform, mut visibility, skin) in &mut viruses {
        let Some(virus) = game.0.viruses.get(mesh.0) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        // (never quite without any of the three, so that one still sees its shape)
        let [r, g, b] = virus.colour().map(|v| 0.06 + 1.5 * v.powf(2.2));
        let colour = LinearRgba::rgb(r, g, b);
        if materials.get(skin).is_some_and(|m| m.base.emissive != colour) {
            if let Some(mut material) = materials.get_mut(skin) {
                material.base.emissive = colour;
                material.base.base_color = Color::linear_rgb(r.min(1.0), g.min(1.0), b.min(1.0));
            }
        }
        // it turns, and throbs
        let t = virus.age;
        let size = virus.size() * (1.0 + 0.035 * (t * 5.0).sin());
        *transform = Transform::from_translation(virus.pos)
            .with_rotation(Quat::from_rotation_y(t * 0.7) * Quat::from_rotation_x(t * 0.43))
            .with_scale(Vec3::splat(size));
    }
}

/// How far something that slows down has come after a time
fn eased(t: f32, speed: f32) -> f32 {
    1.0 - (-t * speed).exp()
}

/// A ball of an explosion's cloud: where, how large, and how hot from 0 to 3
fn cloud(nuke: &Nuke, i: usize) -> (Vec3, f32, usize) {
    let t = nuke.age;
    let k = 1.0 + nuke.size / 22.0;
    let round = scatter(i, 21) * TAU;
    let out = Vec3::new(round.cos(), 0.0, round.sin());
    let height = 34.0 * eased(t, 0.42) * k;
    let wide = (5.0 + 13.0 * eased(t, 0.75)) * k;
    let (place, size, lasts) = if i < CAP {
        // it rolls: up in the middle, and down outside
        let roll = scatter(i, 22) * TAU + t * 1.1;
        let tube = wide * 0.42;
        let across = wide * 0.55 + tube * roll.cos();
        (
            out * across + Vec3::Y * (height + tube * 0.75 * roll.sin()),
            wide * (0.24 + 0.16 * scatter(i, 23)),
            2.2 + 3.4 * scatter(i, 24),
        )
    } else if i < CAP + STEM {
        let up = (i - CAP) as f32 / STEM as f32;
        let thin = (1.9 + 2.4 * (up - 0.45).abs()) * k * eased(t, 2.0);
        (
            out * thin * 0.5 + Vec3::Y * height * (up + 0.04 * (t * 1.3 + i as f32).sin()),
            thin * (0.85 + 0.4 * scatter(i, 23)),
            1.4 + 3.0 * up + scatter(i, 24),
        )
    } else {
        let far = (6.0 + 26.0 * eased(t, 0.9) * (0.55 + 0.45 * scatter(i, 22))) * k;
        (
            out * far + Vec3::Y * (0.6 + 1.4 * eased(t, 0.6)),
            (1.4 + 2.2 * eased(t, 0.9)) * k * (0.7 + 0.6 * scatter(i, 23)),
            0.7 + 0.9 * scatter(i, 24),
        )
    };
    let heat = if t < 0.45 {
        0
    } else if t < lasts {
        1
    } else if t < lasts * 1.45 {
        2
    } else {
        3
    };
    let fade = ((NUKE_TIME - t) / 3.0).clamp(0.0, 1.0).sqrt();
    (nuke.pos + place, size * fade * eased(t, 9.0), heat)
}

pub fn update_nukes(
    game: Res<Running>,
    heat: Res<Heat>,
    mut clouds: Query<
        (&Cloud, &mut Transform, &mut Visibility, &mut MeshMaterial3d<PsxMaterial>),
        Without<Wave>,
    >,
    mut waves: Query<(&Wave, &mut Transform, &mut Visibility), Without<Cloud>>,
    mut lights: Query<(&mut Transform, &mut PointLight), (With<NukeLight>, Without<Cloud>, Without<Wave>)>,
) {
    // the latest ones
    let latest = |i: usize| game.0.nukes.iter().rev().nth(i);
    for (ball, mut transform, mut visibility, mut material) in &mut clouds {
        let Some(nuke) = latest(ball.0 / CLOUD) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        let (at, size, hot) = cloud(nuke, ball.0 % CLOUD);
        *transform = Transform::from_translation(at).with_scale(Vec3::splat(size.max(0.01)));
        if material.0 != heat.0[hot] {
            material.0 = heat.0[hot].clone();
        }
    }
    for (wave, mut transform, mut visibility) in &mut waves {
        let Some(nuke) = latest(wave.0).filter(|nuke| nuke.age < 2.6) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        let wide = nuke.size + 4.0 + nuke.age * 48.0;
        *transform = Transform::from_translation(nuke.pos - Vec3::Y).with_scale(Vec3::new(
            wide,
            11.0 * (1.0 - nuke.age / 2.6),
            wide,
        ));
    }
    for (mut transform, mut light) in &mut lights {
        light.intensity =
            latest(0).map_or(0.0, |nuke| 90_000_000.0 * (1.0 - nuke.age / 6.0).max(0.0).powi(2));
        if let Some(nuke) = latest(0) {
            transform.translation = nuke.pos + Vec3::Y * (4.0 + 25.0 * eased(nuke.age, 0.42));
        }
    }
}
