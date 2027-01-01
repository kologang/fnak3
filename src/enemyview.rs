//! Draws the enemies.

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::{NoFrustumCulling, RenderLayers},
    image::ImageSamplerDescriptor,
    mesh::PrimitiveTopology,
    prelude::*,
};
use bevy_psx::prelude::*;

use crate::data::{GameData, Texture, UNITS, V3};
use crate::game::{flash_shape, State};
use crate::math::{icos, isin};
use crate::pose::Pose;
use crate::scene::{flash_mesh, glow, image, local, material, turn, WORLD};
use crate::Running;

#[derive(Resource)]
pub struct EnemyLook {
    /// for each frame, one for each texture
    frames: Vec<[Handle<Mesh>; 2]>,
    materials: [Handle<PsxMaterial>; 2],
    flash: Handle<Mesh>,
    flame: Handle<PsxMaterial>,
}

#[derive(Component)]
pub struct EnemyBody(u32);

/// Either of the two parts of one
#[derive(Component)]
pub struct EnemyPiece(u32, usize);

#[derive(Component)]
pub struct EnemyFlash(u32);

#[derive(Component)]
pub struct EnemyLamp(u32);

/// A frame's part with one of the textures
fn mesh(data: &GameData, frame: usize, part: usize) -> Mesh {
    let (verts, part) = (&data.enemy.frames[frame], &data.enemy.parts[part]);
    let positions: Vec<Vec3> = part.verts.iter().map(|&i| local(verts[i])).collect();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, part.uvs.clone())
        .with_computed_flat_normals()
}

pub fn setup(
    mut commands: Commands,
    game: Res<Running>,
    settings: Res<PsxSettings>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<PsxMaterial>>,
) {
    let data = &game.0.data;
    let frames =
        (0..data.enemy.frames.len()).map(|f| [0, 1].map(|part| meshes.add(mesh(data, f, part)))).collect();
    let mut painted = |tex: &Texture, sampler: ImageSamplerDescriptor, light: f32| {
        let mut m = material(&settings, images.add(image(tex, sampler)), false, true);
        m.base.emissive = glow(light);
        materials.add(m)
    };
    let looks = [0, 1].map(|i| painted(&data.enemy.parts[i].tex, ImageSamplerDescriptor::nearest(), 128.0));
    let flame = Texture {
        size: 3,
        rgba: [[255, 240, 180, 255], [220, 110, 10, 255], [90, 20, 0, 255]].concat().repeat(3),
    };
    let flame = painted(&flame, ImageSamplerDescriptor::linear(), 128.0);
    // (that is drawn around the end of the pistol's barrel)
    let [x, y, z] = data.enemy.muzzle;
    let hand = [x, y - (data.gun.muzzle_y >> 2), z - (data.gun.muzzle_z >> 2)];
    let flash = meshes.add(flash_mesh(&flash_shape(data, &Pose { hand, ..default() }, 0)));
    commands.insert_resource(EnemyLook { frames, materials: looks, flash, flame });
}

/// Turn somebody over backwards around the hips, and lay them on the floor
fn turned_over(verts: &[V3], angle: i32) -> Transform {
    if angle == 0 {
        return Transform::default();
    }
    let (c, s) = (icos(angle), isin(angle));
    let lowest = verts.iter().map(|v| ((v[1] + 185) * c + v[2] * s) >> 12).max().unwrap_or(0);
    let turn = Quat::from_rotation_x(-(angle as f32) * std::f32::consts::TAU / 4096.0);
    let hips = Vec3::Y * 185.0 / UNITS;
    Transform::from_translation(Vec3::Y * lowest as f32 / UNITS - turn * hips).with_rotation(turn)
}

pub fn update(
    mut commands: Commands,
    game: Res<Running>,
    look: Res<EnemyLook>,
    mut bodies: Query<(Entity, &EnemyBody, &mut Transform)>,
    mut pieces: Query<(&EnemyPiece, &mut Mesh3d)>,
    mut flashes: Query<(&EnemyFlash, &mut Visibility)>,
    mut lamps: Query<(&EnemyLamp, &mut PointLight)>,
) {
    let game = &game.0;
    let here: &[_] = if game.state == State::Play { &game.enemies } else { &[] };
    let find = |id: u32| here.iter().find(|e| e.id == id);
    for (entity, body, mut transform) in &mut bodies {
        let Some(e) = find(body.0) else {
            commands.entity(entity).despawn();
            continue;
        };
        let pose = e.look();
        let stand = Transform::from_translation(e.metres()).with_rotation(turn(e.yaw));
        *transform = stand * turned_over(&game.data.enemy.frames[pose.frame], pose.angle);
    }
    for (piece, mut shown) in &mut pieces {
        if let Some(e) = find(piece.0) {
            shown.set_if_neq(Mesh3d(look.frames[e.look().frame][piece.1].clone()));
        }
    }
    for (flash, mut visibility) in &mut flashes {
        let firing = find(flash.0).is_some_and(|e| e.firing());
        visibility.set_if_neq(if firing { Visibility::Inherited } else { Visibility::Hidden });
    }
    for (lamp, mut light) in &mut lamps {
        light.intensity = if find(lamp.0).is_some_and(|e| e.firing()) { 60_000.0 } else { 0.0 };
    }
    for e in here {
        if bodies.iter().any(|b| b.1 .0 == e.id) {
            continue;
        }
        let layer = RenderLayers::layer(WORLD);
        let body = (EnemyBody(e.id), Transform::from_translation(e.metres()), Visibility::default());
        commands.spawn(body).with_children(|parent| {
            for part in 0..2 {
                parent.spawn((
                    EnemyPiece(e.id, part),
                    Mesh3d(look.frames[e.look().frame][part].clone()),
                    MeshMaterial3d(look.materials[part].clone()),
                    NoFrustumCulling,
                    layer.clone(),
                ));
            }
            parent.spawn((
                EnemyFlash(e.id),
                Mesh3d(look.flash.clone()),
                MeshMaterial3d(look.flame.clone()),
                Visibility::Hidden,
                NoFrustumCulling,
                layer.clone(),
            ));
            parent.spawn((
                EnemyLamp(e.id),
                PointLight {
                    color: Color::srgb(1.0, 0.75, 0.4),
                    intensity: 0.0,
                    range: 7.0,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_translation(local(game.data.enemy.muzzle)),
                layer.clone(),
            ));
        });
    }
}
