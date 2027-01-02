//! Turns the game's state into Bevy entities. Each player's half has one camera,
//! which looks either at the world or at its own little "stage" (character
//! select and inventory).

use std::{collections::HashMap, f32::consts::TAU, sync::Arc};

use bevy::{
    asset::RenderAssetUsages,
    camera::{
        visibility::{NoFrustumCulling, RenderLayers},
        ClearColorConfig, Viewport,
    },
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor},
    mesh::{Indices, PrimitiveTopology},
    pbr::{DistanceFog, FogFalloff},
    prelude::*,
    render::render_resource::{Extent3d, Face, TextureDimension, TextureFormat},
};
use bevy_psx::prelude::*;

use crate::data::{GameData, Gun, Map, MapTri, Model, Texture, UNITS, V3};
use crate::game::{flash_shape, Game, State, PLAYERS};
use crate::pose::place_gun;

pub const COLORS: [[u8; 3]; 3] = [[0, 0, 80], [60, 0, 0], [0, 50, 20]];
const MODELS: usize = 5;
pub const WORLD: usize = 0;
// (1 and 2 are the views' stages.) A player as others see them, and the arm and
// pistol they see themselves in first person: each view leaves one or the other out
const OUTSIDE: usize = 3;
const OWN: usize = 5;
/// Where the right shoulder is then, from the camera, in the PS1's units
const SHOULDER: V3 = [-38, 38, 6];

/// A position in the PS1 game's units, in Bevy's space
fn world(x: i32, y: i32, z: i32) -> Vec3 {
    Vec3::new(x as f32, -y as f32, -z as f32) / UNITS
}

pub fn local(v: V3) -> Vec3 {
    world(v[0], v[1], v[2])
}

pub fn turn(yaw: i32) -> Quat {
    Quat::from_rotation_y(-(yaw as f32) * TAU / 4096.0)
}

/// Whether the game is drawn in two halves
pub fn is_split(game: &Game) -> bool {
    let whole = game.over == Some(State::Skin);
    game.state == State::Play && game.players[game.viewer(1)].active && !whole
}

#[derive(Component)]
pub struct View(usize);

#[derive(Component)]
pub struct Body(usize);

/// The shirt over a player's body
#[derive(Component)]
pub struct Cloth(usize);

#[derive(Component)]
pub struct HeldGun(usize);

#[derive(Component)]
pub struct Flash(usize);

/// What a player sees of themselves in first person
#[derive(Component, Clone, Copy)]
pub enum Own {
    Arm(usize),
    Sleeve(usize),
    Gun(usize),
    Flash(usize),
}

#[derive(Component)]
pub struct MuzzleLight(usize);

#[derive(Component)]
pub struct GateMesh;

/// A part of a panel of the fence
#[derive(Component)]
pub struct FenceMesh(usize);

/// Things on a view's stage
#[derive(Component, Clone, Copy)]
pub enum Stage {
    Model(usize, usize), // view, character
    Shirt(usize),        // view: on the chosen character
    Item(usize, i32),    // view, place in the ring: 0 is the middle of the inventory
    EquippedGun,         // the small one in the corner of the full inventory
    Frames(usize),       // view: around the items, and behind them
}

#[derive(Resource)]
pub struct Assets3d {
    /// per character: as chosen, one place further back, two places back
    model_materials: Vec<[Handle<PsxMaterial>; 3]>,
    /// per player: their own, so that a shot can light them up
    body_materials: [Handle<PsxMaterial>; PLAYERS],
    shirt_materials: [Handle<PsxMaterial>; PLAYERS],
    model_textures: Vec<Handle<Image>>,
    body_meshes: [Handle<Mesh>; PLAYERS],
    shirt_meshes: [Handle<Mesh>; PLAYERS],
    arm_meshes: [Handle<Mesh>; PLAYERS],
    sleeve_meshes: [Handle<Mesh>; PLAYERS],
    /// characters standing in their own clothes, and as they are with a shirt on,
    /// with the shirt: by character and shirt
    plain: Vec<Handle<Mesh>>,
    dressed: HashMap<(usize, usize), [Handle<Mesh>; 2]>,
    gun_meshes: [Handle<Mesh>; PLAYERS],
    flash_meshes: [Handle<Mesh>; PLAYERS],
    /// each item as the inventory shows it: in the middle, and darker further back
    items: [(Handle<Mesh>, [Handle<PsxMaterial>; 3]); 2],
    /// the frames behind them on the whole screen, and in its upper and lower half
    frames: [Handle<Mesh>; 3],
    frame_material: Handle<PsxMaterial>,
    held_materials: [Handle<PsxMaterial>; 2],
}

/// How far the picture is in front of the eye, in its pixels
pub fn focal(split: bool) -> f32 {
    if split {
        180.0
    } else {
        320.0
    }
}

pub fn image(t: &Texture, sampler: ImageSamplerDescriptor) -> Image {
    let mut image = Image::new(
        Extent3d { width: t.size, height: t.size, depth_or_array_layers: 1 },
        TextureDimension::D2,
        t.rgba.clone(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::Descriptor(sampler);
    image
}

/// A material showing its texture at its own colours, whatever the lights do
/// (the PSX shader always lights, so the texture is given as emission), and
/// which a lamp such as the muzzle flash can still brighten.
pub fn material(
    settings: &PsxSettings,
    texture: Handle<Image>,
    masked: bool,
    two_sided: bool,
) -> PsxMaterial {
    let mut extension = PsxMaterialExtension::default();
    extension.snap_amount = settings.snap_amount;
    extension.set_snap_enabled(settings.snap_enabled);
    extension.quantize_steps = settings.quantize_steps;
    extension.set_quantize_enabled(settings.quantize_enabled);
    extension.set_use_palette(settings.use_palette);
    extension.set_dither_enabled(settings.dither_enabled);
    extension.dither_strength = settings.dither_strength;
    PsxMaterial {
        base: StandardMaterial {
            base_color_texture: Some(texture.clone()),
            emissive: LinearRgba::WHITE,
            emissive_texture: Some(texture),
            perceptual_roughness: 1.0,
            reflectance: 0.0,
            alpha_mode: if masked { AlphaMode::Mask(0.5) } else { AlphaMode::Opaque },
            cull_mode: if two_sided { None } else { Some(Face::Back) },
            double_sided: two_sided,
            ..default()
        },
        extension,
    }
}

/// Brightness as the PS1 meant it: 128 is the texture's own
pub fn glow(light: f32) -> LinearRgba {
    let k = (light / 128.0).powf(2.2);
    LinearRgba::rgb(k, k, k)
}

/// An indexed mesh from posed vertices. The PS1 winds the other way round.
fn posed_mesh(verts: &[V3], tris: &[[usize; 3]], uvs: &[[i32; 2]]) -> Mesh {
    let positions: Vec<Vec3> = verts.iter().map(|&v| local(v)).collect();
    let uvs: Vec<[f32; 2]> =
        uvs.iter().map(|uv| [(uv[0] as f32 + 0.5) / 128.0, (uv[1] as f32 + 0.5) / 128.0]).collect();
    let indices: Vec<u32> = tris.iter().flat_map(|t| [t[0] as u32, t[2] as u32, t[1] as u32]).collect();
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_indices(Indices::U32(indices));
    mesh.compute_smooth_normals();
    mesh
}

/// Something held, turning around its own middle, and "part" as large
fn shown_mesh(gun: &Gun, scale: i32, part: f32) -> Mesh {
    let verts = place_gun(gun, [0; 3], scale, 0, 0);
    let mut mesh = posed_mesh(&verts, &gun.tris, &gun.uvs);
    let (lo, hi) =
        verts.iter().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), &v| (lo.min(local(v)), hi.max(local(v))));
    mesh.transform_by(
        Transform::from_scale(Vec3::splat(part)) * Transform::from_translation(-(lo + hi) / 2.0),
    );
    mesh
}

/// A weapon that lies somewhere, and how far its middle is over the floor then
#[derive(Component)]
pub struct DropMesh(usize);

#[derive(Resource)]
pub struct DropLooks([(Handle<Mesh>, f32); 2]);

pub fn update_drops(
    game: Res<crate::Running>,
    assets: Res<Assets3d>,
    looks: Res<DropLooks>,
    mut drops: Query<(
        &DropMesh,
        &mut Transform,
        &mut Visibility,
        &mut Mesh3d,
        &mut MeshMaterial3d<PsxMaterial>,
    )>,
) {
    for (drop, mut transform, mut visibility, mut mesh, mut material) in &mut drops {
        let Some(drop) = game.0.drops.get(drop.0) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        let (look, over) = &looks.0[drop.weapon];
        mesh.set_if_neq(Mesh3d(look.clone()));
        material.set_if_neq(MeshMaterial3d(assets.held_materials[drop.weapon].clone()));
        transform.set_if_neq(
            Transform::from_translation(drop.pos + Vec3::Y * *over).with_rotation(drop.rotation()),
        );
    }
}

/// What the inventory's frames are drawn in
const GREYS: [[u8; 3]; 5] = [[120; 3], [70; 3], [45; 3], [25; 3], [34, 34, 40]];

/// Rectangles behind the items: x, y, width and height on a screen that is twice as
/// high as "middle", and which of GREYS. Positions are in pixels from its middle
fn frames_mesh(middle: i32, rects: &[([i32; 4], usize)]) -> Mesh {
    let (mut positions, mut uvs) = (Vec::new(), Vec::new());
    for &([x, y, w, h], grey) in rects {
        let corner = |right: i32, down: i32| {
            Vec3::new((x + right * w - 160) as f32, (middle - y - down * h) as f32, 0.0)
        };
        for (right, down) in [(0, 0), (0, 1), (1, 1), (0, 0), (1, 1), (1, 0)] {
            positions.push(corner(right, down));
            uvs.push([(grey as f32 + 0.5) / GREYS.len() as f32, 0.5]);
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_computed_flat_normals()
}

/// Those on the whole screen: the chosen item's with something dim in it, two on each
/// side, and the one around what is in one's hands
fn full_frames() -> Mesh {
    let frames = [
        ([100, 74, 120, 90], 0),
        ([216, 26, 96, 42], 1),
        ([44, 98, 40, 40], 2),
        ([236, 98, 40, 40], 2),
        ([-6, 104, 28, 28], 3),
        ([286, 104, 28, 28], 3),
    ];
    let mut rects = vec![([101, 75, 118, 88], 4)];
    for ([x, y, w, h], grey) in frames {
        let lines = [[x, y, w, 1], [x, y + h - 1, w, 1], [x, y + 1, 1, h - 2], [x + w - 1, y + 1, 1, h - 2]];
        rects.extend(lines.map(|line| (line, grey)));
    }
    frames_mesh(120, &rects)
}

/// The RPG's rocket by itself, around its middle, with its nose towards z
pub fn rocket_mesh(data: &GameData) -> Mesh {
    let gun = &data.rpg;
    let tris = &gun.tris[gun.rocket_from..];
    let along = || tris.iter().flatten().map(|&i| gun.verts[i]);
    let middle: V3 = std::array::from_fn(|k| {
        (along().map(|v| v[k]).min().unwrap_or(0) + along().map(|v| v[k]).max().unwrap_or(0)) / 2
    });
    let verts: Vec<V3> = gun.verts.iter().map(|v| std::array::from_fn(|k| (v[k] - middle[k]) / 4)).collect();
    posed_mesh(&verts, tris, &gun.uvs)
}

/// Those of some triangles that belong to the arms, with "first" added to their
/// numbers
fn of_arms(model: &Model, tris: &[[usize; 3]], first: usize) -> Vec<[usize; 3]> {
    let mut arms = vec![false; model.num_verts];
    for (&i, &weight) in model.arm_verts.iter().zip(&model.arm_weights) {
        arms[i] = weight > 100;
    }
    tris.iter().filter(|t| t.iter().all(|&i| arms[i + first])).copied().collect()
}

/// A model's shirt, or some of its triangles, from all of its posed vertices
fn shirt_mesh(model: &Model, verts: &[V3], tris: &[[usize; 3]]) -> Mesh {
    let positions: Vec<Vec3> = verts[model.body_verts..].iter().map(|&v| local(v)).collect();
    let indices = tris.iter().flat_map(|t| [t[0] as u32, t[2] as u32, t[1] as u32]).collect();
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, model.shirt_uvs.clone())
        .with_inserted_indices(Indices::U32(indices));
    mesh.compute_smooth_normals();
    mesh
}

/// The map's triangles that share a texture
fn map_mesh(tris: &[&MapTri]) -> Mesh {
    let mut positions = Vec::new();
    let mut uvs = Vec::new();
    for t in tris {
        // bare ground goes just under any floor built on it
        let sink = if t.flags & 4 != 0 { Vec3::Y * 0.01 } else { Vec3::ZERO };
        for k in [0, 2, 1] {
            positions.push(local(t.pos[k]) - sink);
            uvs.push(t.uv[k]);
        }
    }
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.compute_flat_normals();
    mesh
}

pub fn flash_mesh(shape: &[[V3; 3]]) -> Mesh {
    let positions: Vec<Vec3> = shape.iter().flatten().map(|&v| local(v)).collect();
    // white hot, orange, dark red: one texel of the flame's texture each
    let uvs: Vec<[f32; 2]> = (0..positions.len()).map(|i| [(i % 3) as f32 / 3.0 + 1.0 / 6.0, 0.5]).collect();
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    mesh.compute_flat_normals();
    mesh
}

/// Some of the map, by its middle and how far it reaches from there
#[derive(Component)]
pub struct Square(Vec3, f32);

impl Square {
    fn around(tris: &[&MapTri]) -> Square {
        let corners = || tris.iter().flat_map(|t| t.pos).map(local);
        let (lo, hi) = corners().fold((Vec3::MAX, Vec3::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)));
        let middle = (lo + hi) / 2.0;
        Square(middle, corners().map(|p| p.distance(middle)).fold(0.0, f32::max))
    }
}

/// What belongs to the map, and goes with it
#[derive(Component)]
pub struct OfMap;

/// Build what is seen of the map, when it is another one
pub fn show_map(
    mut commands: Commands,
    game: Res<crate::Running>,
    settings: Res<PsxSettings>,
    mut shown: Local<Option<Arc<Map>>>,
    old: Query<Entity, With<OfMap>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<PsxMaterial>>,
) {
    let map = &game.0.map;
    if shown.as_ref().is_some_and(|shown| Arc::ptr_eq(shown, map)) {
        return;
    }
    *shown = Some(map.clone());
    for entity in &old {
        commands.entity(entity).despawn();
    }

    let repeat = ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        ..ImageSamplerDescriptor::nearest()
    };

    // The map: one mesh for each texture and sidedness
    let map_textures: Vec<(Handle<Image>, bool)> = map
        .textures
        .iter()
        .map(|t| {
            let masked = t.rgba.chunks_exact(4).any(|p| p[3] == 0);
            (images.add(image(t, repeat.clone())), masked)
        })
        .collect();
    for (tris, is_gate) in [(&map.tris, false), (&map.gate, true)] {
        for (i, (texture, masked)) in map_textures.iter().enumerate() {
            for two_sided in [false, true] {
                // (in squares, so that what is not in view or lost in the fog is left out)
                let mut parts: HashMap<[i32; 2], Vec<&MapTri>> = HashMap::new();
                for t in tris.iter().filter(|t| t.tex == i && (t.flags & 1 != 0) == two_sided) {
                    let square = [0, 2].map(|k| (t.pos[0][k] as f32 / (map.chunk * UNITS)).floor() as i32);
                    parts.entry(square).or_default().push(t);
                }
                if parts.is_empty() {
                    continue;
                }
                let look = materials.add(material(&settings, texture.clone(), *masked, two_sided));
                for part in parts.values() {
                    let mut entity = commands.spawn((
                        OfMap,
                        Mesh3d(meshes.add(map_mesh(part))),
                        MeshMaterial3d(look.clone()),
                        Transform::default(),
                        RenderLayers::layer(WORLD),
                    ));
                    if is_gate {
                        entity.insert((GateMesh, NoFrustumCulling));
                    } else {
                        entity.insert(Square::around(part));
                    }
                }
            }
        }
    }

    // The fence, each panel by itself
    for (i, (texture, masked)) in map_textures.iter().enumerate() {
        let mut shared = None;
        for (number, panel) in map.fences.iter().enumerate() {
            let part: Vec<&MapTri> = panel.tris.iter().filter(|t| t.tex == i).collect();
            if part.is_empty() {
                continue;
            }
            let look = shared
                .get_or_insert_with(|| materials.add(material(&settings, texture.clone(), *masked, true)));
            commands.spawn((
                OfMap,
                FenceMesh(number),
                Mesh3d(meshes.add(map_mesh(&part))),
                MeshMaterial3d(look.clone()),
                Transform::default(),
                RenderLayers::layer(WORLD),
            ));
        }
    }
}

/// Leave out the parts of the map that are black with fog anyway, for everybody
pub fn leave_out_far(
    game: Res<crate::Running>,
    cameras: Query<(&Camera, &Transform), With<View>>,
    mut squares: Query<(&Square, &mut Visibility)>,
) {
    let game = &game.0;
    let end = game.map.fog[is_split(game) as usize].1 / UNITS;
    let eyes: Vec<Vec3> = cameras.iter().filter(|c| c.0.is_active).map(|c| c.1.translation).collect();
    for (square, mut visibility) in &mut squares {
        let near = eyes.iter().any(|eye| eye.distance(square.0) < end + square.1);
        visibility.set_if_neq(if near { Visibility::Inherited } else { Visibility::Hidden });
    }
}

pub fn setup(
    mut commands: Commands,
    game: Res<crate::Running>,
    settings: Res<PsxSettings>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<PsxMaterial>>,
    mut ambient: ResMut<GlobalAmbientLight>,
) {
    let data = game.0.data.clone();
    ambient.brightness = 0.0;

    let nearest = ImageSamplerDescriptor::nearest();
    // The characters and pistol
    let model_textures: Vec<Handle<Image>> =
        data.models.iter().map(|m| images.add(image(&m.tex, nearest.clone()))).collect();
    let gun_texture = images.add(image(&data.gun.tex, nearest.clone()));
    // Those in the world disappear into the fog with it; on the stages there is none
    let character = |materials: &mut Assets<PsxMaterial>, texture: &Handle<Image>, light: f32, fog: bool| {
        let mut m = material(&settings, texture.clone(), true, false);
        m.base.fog_enabled = fog;
        m.base.emissive = glow(light);
        materials.add(m)
    };
    let model_materials: Vec<[Handle<PsxMaterial>; 3]> = model_textures
        .iter()
        .map(|t| [128.0, 84.0, 54.0].map(|light| character(&mut materials, t, light, false)))
        .collect();
    let body_materials = [(); PLAYERS].map(|_| character(&mut materials, &model_textures[0], 128.0, true));
    let shirt_texture = images.add(image(&data.wardrobe.texture, nearest.clone()));
    let mut cloth = |fog: bool| {
        let mut m = material(&settings, shirt_texture.clone(), false, true);
        m.base.fog_enabled = fog;
        materials.add(m)
    };
    let shirt_materials = [(); PLAYERS].map(|_| cloth(true));
    let stage_shirt = cloth(false);
    const LIGHTS: [f32; 3] = [128.0, 96.0, 58.0];
    let gun_material = LIGHTS.map(|light| character(&mut materials, &gun_texture, light, false));
    let held_gun_material = character(&mut materials, &gun_texture, 128.0, true);
    let rpg_texture = images.add(image(&data.rpg.tex, nearest.clone()));
    let held_materials = [held_gun_material.clone(), character(&mut materials, &rpg_texture, 128.0, true)];
    let rpg_material = LIGHTS.map(|light| character(&mut materials, &rpg_texture, light, false));
    let flame = Texture {
        size: 3,
        rgba: [[255, 240, 180, 255], [220, 110, 10, 255], [90, 20, 0, 255]].concat().repeat(3),
    };
    let flame = images.add(image(&flame, ImageSamplerDescriptor::linear()));
    // (drawn solid: additive blending gave nothing through the PSX shader)
    let flash_material = material(&settings, flame, false, true);
    let flash_material = materials.add(flash_material);

    let still = |model: usize| {
        let m = &data.models[model];
        posed_mesh(m.frame(0), &m.tris, &m.uvs)
    };
    let body_meshes = [(); PLAYERS].map(|_| meshes.add(still(0)));
    let shirt_meshes = [(); PLAYERS].map(|_| meshes.add(still(0)));
    let arm_meshes = [(); PLAYERS].map(|_| meshes.add(still(0)));
    let sleeve_meshes = [(); PLAYERS].map(|_| meshes.add(still(0)));
    let plain: Vec<Handle<Mesh>> = (0..MODELS).map(|model| meshes.add(still(model))).collect();
    let gun_verts = place_gun(&data.gun, [0, 0, 0], 2, 0, 0);
    let gun_meshes = [(); PLAYERS].map(|_| meshes.add(posed_mesh(&gun_verts, &data.gun.tris, &data.gun.uvs)));
    let dummy = [[[0, 0, 0], [0, 0, 0], [0, 0, 0]]; 10];
    let flash_meshes = [(); PLAYERS].map(|_| meshes.add(flash_mesh(&dummy)));

    for i in 0..PLAYERS {
        commands.spawn((
            Body(i),
            Mesh3d(body_meshes[i].clone()),
            MeshMaterial3d(body_materials[i].clone()),
            Visibility::Hidden,
            NoFrustumCulling,
            RenderLayers::layer(OUTSIDE + i),
        ));
        commands.spawn((
            Cloth(i),
            Mesh3d(shirt_meshes[i].clone()),
            MeshMaterial3d(shirt_materials[i].clone()),
            Visibility::Hidden,
            NoFrustumCulling,
            RenderLayers::layer(OUTSIDE + i),
        ));
        commands.spawn((
            HeldGun(i),
            Mesh3d(gun_meshes[i].clone()),
            MeshMaterial3d(held_gun_material.clone()),
            Visibility::Hidden,
            NoFrustumCulling,
            RenderLayers::layer(OUTSIDE + i),
        ));
        commands.spawn((
            Flash(i),
            Mesh3d(flash_meshes[i].clone()),
            MeshMaterial3d(flash_material.clone()),
            Visibility::Hidden,
            NoFrustumCulling,
            RenderLayers::layer(OUTSIDE + i),
        ));
        for (own, mesh, look) in [
            (Own::Arm(i), &arm_meshes[i], &body_materials[i]),
            (Own::Sleeve(i), &sleeve_meshes[i], &shirt_materials[i]),
            (Own::Gun(i), &gun_meshes[i], &held_gun_material),
            (Own::Flash(i), &flash_meshes[i], &flash_material),
        ] {
            commands.spawn((
                own,
                Mesh3d(mesh.clone()),
                MeshMaterial3d(look.clone()),
                Visibility::Hidden,
                NoFrustumCulling,
                RenderLayers::layer(OWN + i),
            ));
        }
        commands.spawn((
            MuzzleLight(i),
            PointLight {
                color: Color::srgb(1.0, 0.75, 0.4),
                intensity: 0.0,
                range: 7.0,
                shadow_maps_enabled: false,
                ..default()
            },
            Transform::default(),
            RenderLayers::layer(WORLD),
        ));
    }

    // Each view's stage
    let full_gun = meshes.add(shown_mesh(&data.gun, 0, 0.85));
    // (much longer)
    let full_rpg = meshes.add(shown_mesh(&data.rpg, 2, 0.85));
    let frames = [
        full_frames(),
        frames_mesh(60, &[([101, 22, 118, 58], 4)]),
        frames_mesh(60, &[([101, 14, 118, 58], 4)]),
    ]
    .map(|mesh| meshes.add(mesh));
    let greys = Texture {
        size: GREYS.len() as u32,
        rgba: GREYS.map(|[r, g, b]| [r, g, b, 255]).concat().repeat(GREYS.len()),
    };
    let mut greys = material(&settings, images.add(image(&greys, nearest.clone())), false, false);
    greys.base.fog_enabled = false;
    greys.extension.set_snap_enabled(false);
    let greys = materials.add(greys);

    for view in 0..2 {
        let layer = RenderLayers::layer(1 + view);
        for model in 0..MODELS {
            commands.spawn((
                Stage::Model(view, model),
                Mesh3d(plain[model].clone()),
                MeshMaterial3d(model_materials[model][0].clone()),
                Visibility::Hidden,
                NoFrustumCulling,
                layer.clone(),
            ));
        }
        commands.spawn((
            Stage::Shirt(view),
            Mesh3d(plain[0].clone()),
            MeshMaterial3d(stage_shirt.clone()),
            Visibility::Hidden,
            NoFrustumCulling,
            layer.clone(),
        ));
        let places = (-PLACES..=PLACES).map(|place| Stage::Item(view, place));
        for part in places.chain([Stage::Frames(view)]) {
            let behind = matches!(part, Stage::Frames(_));
            commands.spawn((
                part,
                Mesh3d(if behind { frames[0].clone() } else { full_gun.clone() }),
                MeshMaterial3d(if behind { greys.clone() } else { gun_material[0].clone() }),
                Visibility::Hidden,
                NoFrustumCulling,
                layer.clone(),
            ));
        }
        commands.spawn((
            View(view),
            Camera3d::default(),
            Camera::default(),
            Projection::Perspective(PerspectiveProjection::default()),
            Transform::default(),
            Tonemapping::None,
            DebandDither::Disabled,
            Msaa::Off,
            DistanceFog::default(),
            RenderLayers::layer(WORLD),
            PsxCamera,
        ));
    }
    let drops = [&data.gun, &data.rpg].map(|gun| {
        let wide = |far: fn(i32, i32) -> i32| gun.verts.iter().map(|v| v[0]).reduce(far).unwrap_or(0);
        // (they are kept four times as large)
        let half = (wide(i32::max) - wide(i32::min)) as f32 / 8.0 / UNITS;
        (meshes.add(shown_mesh(gun, 2, 1.0)), half)
    });
    for i in 0..crate::drop::MAX_DROPS {
        commands.spawn((
            DropMesh(i),
            Mesh3d(drops[0].0.clone()),
            MeshMaterial3d(held_materials[0].clone()),
            Visibility::Hidden,
            NoFrustumCulling,
            RenderLayers::layer(WORLD),
        ));
    }
    commands.insert_resource(DropLooks(drops));
    let items = [(full_gun.clone(), gun_material.clone()), (full_rpg, rpg_material)];
    commands.spawn((
        Stage::EquippedGun,
        Mesh3d(full_gun),
        MeshMaterial3d(gun_material[0].clone()),
        Visibility::Hidden,
        NoFrustumCulling,
        RenderLayers::layer(1),
    ));

    commands.insert_resource(Assets3d {
        model_materials,
        body_materials,
        shirt_materials,
        model_textures,
        body_meshes,
        shirt_meshes,
        arm_meshes,
        sleeve_meshes,
        plain,
        dressed: default(),
        gun_meshes,
        flash_meshes,
        items,
        frames,
        frame_material: greys,
        held_materials,
    });
}

/// What a view's camera is showing
#[derive(Clone, Copy, PartialEq)]
enum Shows {
    Nothing,
    World,
    Skin,
    Join,
    Inventory,
}

fn shows(game: &Game, view: usize) -> Shows {
    let p = &game.players[game.viewer(view)];
    match game.state {
        _ if game.shown() == State::Skin => {
            // (over the world it is the second view's, drawn on top of the first)
            match (view, game.over.is_some()) {
                (0, false) | (1, true) => Shows::Skin,
                (0, true) => Shows::World,
                _ => Shows::Nothing,
            }
        }
        State::Play if view == 0 || is_split(game) => {
            if p.choosing {
                Shows::Join
            } else if p.inventory {
                Shows::Inventory
            } else {
                Shows::World
            }
        }
        _ => Shows::Nothing,
    }
}

/// The camera while the game starts: from high up in front of somebody at "feet" it goes
/// round them, from the right to the left and then behind them, and down to where it is in
/// the game ("end")
fn first_look(feet: Vec3, yaw: i32, left: i32, end: Transform) -> Transform {
    let smooth = |t: f32| t * t * (3.0 - 2.0 * t);
    let t = 1.0 - left as f32 / crate::story::INTRO as f32;
    let round = smooth(t);
    // (where it ends, as seen from them)
    let behind = turn(yaw).inverse() * (end.translation - feet);
    let (far, angle) = (behind.x.hypot(behind.z), behind.x.atan2(behind.z));
    // (an angle of 0 is in front of them)
    let goal = if angle > 0.0 { angle - TAU } else { angle };
    let angle = 0.9 + (goal - 0.9) * round;
    let far = 6.5 + (far - 6.5) * round;
    let high = 13.0 + (behind.y - 13.0) * round;
    let at = feet + turn(yaw) * Vec3::new(angle.sin() * far, high, angle.cos() * far);
    let look = Transform::from_translation(at).looking_at(feet + Vec3::Y * 1.2, Vec3::Y);
    let straight = smooth(((t - 0.45) / 0.55).clamp(0.0, 1.0));
    look.with_rotation(look.rotation.slerp(end.rotation, straight))
}

/// Point the two cameras
pub fn update_views(
    game: Res<crate::Running>,
    render: Res<PsxRenderSettings>,
    mut cameras: Query<(
        &View,
        &mut Camera,
        &mut Projection,
        &mut Transform,
        &mut DistanceFog,
        &mut RenderLayers,
    )>,
) {
    let game = &game.0;
    let split = is_split(game);
    let size = render.render_resolution;
    let height = if split { size.y / 2 } else { size.y };
    let focal = focal(split);

    for (view, mut camera, mut projection, mut transform, mut fog, mut layers) in &mut cameras {
        let i = view.0;
        let shows = shows(game, i);
        camera.is_active = i == 0 || split || shows == Shows::Skin;
        // the top half is drawn first, and clears the whole picture
        camera.order = i as isize - 2;
        camera.viewport = Some(Viewport {
            physical_position: UVec2::new(0, if split { i as u32 * height } else { 0 }),
            physical_size: UVec2::new(size.x, height),
            ..default()
        });
        let background = if matches!(game.state, State::Play | State::Skin) {
            Color::BLACK
        } else {
            let c = COLORS[game.color];
            Color::srgb_u8(c[0], c[1], c[2])
        };
        camera.clear_color =
            if i == 0 { ClearColorConfig::Custom(background) } else { ClearColorConfig::None };

        *projection = Projection::Perspective(PerspectiveProjection {
            fov: 2.0 * (height as f32 / 2.0 / focal).atan(),
            aspect_ratio: size.x as f32 / height as f32,
            ..default()
        });
        let me = game.viewer(i);
        *layers = if shows == Shows::World {
            let own = if game.players[me].in_first() { OWN + me } else { OUTSIDE + me };
            // (they stand in front of themselves, and would be in the way of the PC)
            let hidden = game.shown() == State::Skin || game.players[me].zoom > 0;
            let others = (0..PLAYERS).filter(|&other| other != me).map(|other| OUTSIDE + other);
            let seen = [WORLD].into_iter().chain(others).chain((!hidden).then_some(own));
            RenderLayers::from_layers(&seen.collect::<Vec<_>>())
        } else {
            RenderLayers::layer(1 + i)
        };
        fog.color = Color::BLACK;
        let (start, end) = game.map.fog[split as usize];
        fog.falloff = FogFalloff::Linear { start: start / UNITS, end: end / UNITS };

        *transform = if shows == Shows::World {
            let p = &game.players[game.viewer(i)];
            let orbit = (2048 - p.view) as f32 * TAU / 4096.0;
            let (cos, sin) = (p.tilt_c as f32 / 4096.0, p.tilt_s as f32 / 4096.0);
            let forward = Vec3::new(-orbit.sin() * cos, -sin, orbit.cos() * cos);
            let mut eye =
                Transform::from_translation(world(p.cam_x, p.cam_y, p.cam_z)).looking_to(forward, Vec3::Y);
            // (the ground shakes)
            for nuke in &game.nukes {
                let (much, t) = (nuke.shake(eye.translation) * 0.035, nuke.age);
                eye.rotate_local_x(much * (t * 47.0).sin());
                eye.rotate_local_z(much * (t * 38.0 + 1.0).sin());
            }
            if p.intro > 0 {
                first_look(world(p.px, p.py, p.pz), p.yaw, p.intro, eye)
            } else if p.zoom > 0 {
                // on the way to the PC's screen
                let to = crate::pc::in_front(game, p.desk, Vec2::new(size.x as f32, height as f32), focal);
                let t = p.zoom as f32 / crate::game::ZOOM as f32;
                let t = t * t * (3.0 - 2.0 * t);
                Transform::from_translation(eye.translation.lerp(to.translation, t))
                    .with_rotation(eye.rotation.slerp(to.rotation, t))
            } else {
                eye
            }
        } else {
            Transform::default()
        };
    }
}

/// What the meshes of a player were last made from
#[derive(PartialEq)]
pub struct Drawn {
    look: (usize, usize),
    first: bool,
    fire: i32,
    pose: crate::pose::Pose,
}

/// The players in the world, their pistols and flashes, and the gate
pub fn update_world(
    game: Res<crate::Running>,
    assets: Res<Assets3d>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<PsxMaterial>>,
    mut parts: Query<
        (
            Option<&Body>,
            Option<&Cloth>,
            Option<&HeldGun>,
            Option<&Flash>,
            Option<&Own>,
            &mut Transform,
            &mut Visibility,
        ),
        (Without<MuzzleLight>, Without<GateMesh>),
    >,
    mut looks: Query<(Option<&HeldGun>, Option<&Own>, &mut MeshMaterial3d<PsxMaterial>)>,
    mut drawn: Local<[Option<Drawn>; PLAYERS]>,
    mut lights: Query<(&MuzzleLight, &mut Transform, &mut PointLight)>,
    mut gates: Query<
        &mut Transform,
        (
            With<GateMesh>,
            Without<Body>,
            Without<Cloth>,
            Without<HeldGun>,
            Without<Flash>,
            Without<MuzzleLight>,
        ),
    >,
) {
    let game = &game.0;
    let data = &game.data;
    for mut gate in &mut gates {
        gate.set_if_neq(Transform::from_translation(world(0, 0, game.gate_slide)));
    }

    for (gun, own, mut look) in &mut looks {
        let i = match (gun, own) {
            (Some(gun), _) => gun.0,
            (_, Some(&Own::Gun(i))) => i,
            _ => continue,
        };
        look.set_if_neq(MeshMaterial3d(assets.held_materials[game.poses[i].weapon].clone()));
    }

    let mut muzzles = [None; PLAYERS];
    for i in 0..PLAYERS {
        let p = &game.players[i];
        if game.state != State::Play || !p.is_playing() {
            continue;
        }
        let pose = &game.poses[i];
        if pose.body.is_empty() {
            continue;
        }
        let model = data.look(p.model, p.shirt);
        // (the world moves on less often than it is drawn)
        let now =
            Drawn { look: (p.model, p.shirt), first: p.in_first(), fire: p.fire_time, pose: pose.clone() };
        if drawn[i].as_ref() == Some(&now) {
            muzzles[i] = pose.firing.then(|| flash_shape(data, pose, p.fire_time * 1100)[0][0]);
            continue;
        }
        drawn[i] = Some(now);
        if let Some(mut mesh) = meshes.get_mut(&assets.body_meshes[i]) {
            *mesh = posed_mesh(&pose.body[..model.body_verts], &model.tris, &model.uvs);
        }
        if p.shirt > 0 {
            if let Some(mut mesh) = meshes.get_mut(&assets.shirt_meshes[i]) {
                *mesh = shirt_mesh(model, &pose.body, &model.shirt_tris);
            }
            let cloth = &assets.shirt_materials[i];
            let lit = glow(if pose.firing { 170.0 } else { 128.0 });
            if materials.get(cloth).is_some_and(|m| m.base.emissive != lit) {
                if let Some(mut material) = materials.get_mut(cloth) {
                    material.base.emissive = lit;
                }
            }
        }
        let light = if pose.firing { 170.0 } else { 128.0 };
        // (only touched when it changes, as that uploads the material again)
        let (texture, emissive) = (&assets.model_textures[p.model], glow(light));
        let body = &assets.body_materials[i];
        let stale = materials.get(body).is_some_and(|m| {
            m.base.emissive != emissive || m.base.emissive_texture.as_ref() != Some(texture)
        });
        if stale {
            if let Some(mut material) = materials.get_mut(body) {
                material.base.emissive = emissive;
                material.base.base_color_texture = Some(texture.clone());
                material.base.emissive_texture = Some(texture.clone());
            }
        }
        if p.in_first() && !pose.gun.is_empty() {
            let arms = of_arms(model, &model.tris, 0);
            if let Some(mut mesh) = meshes.get_mut(&assets.arm_meshes[i]) {
                *mesh = posed_mesh(&pose.body[..model.body_verts], &arms, &model.uvs);
            }
            let worn = if p.shirt > 0 { &model.shirt_tris[..] } else { &[] };
            let sleeves = of_arms(model, worn, model.body_verts);
            if let Some(mut mesh) = meshes.get_mut(&assets.sleeve_meshes[i]).filter(|_| p.shirt > 0) {
                *mesh = shirt_mesh(model, &pose.body, &sleeves);
            }
        }
        if !pose.gun.is_empty() {
            if let Some(mut mesh) = meshes.get_mut(&assets.gun_meshes[i]) {
                let gun = data.weapon(pose.weapon);
                let tris = if pose.loaded { &gun.tris[..] } else { &gun.tris[..gun.rocket_from] };
                *mesh = posed_mesh(&pose.gun, tris, &gun.uvs);
            }
        }
        if pose.firing {
            let shape = flash_shape(data, pose, p.fire_time * 1100);
            muzzles[i] = Some(shape[0][0]);
            if let Some(mut mesh) = meshes.get_mut(&assets.flash_meshes[i]) {
                *mesh = flash_mesh(&shape);
            }
        }
    }

    let place = |i: usize| {
        let p = &game.players[i];
        if let Some(entry) = game.entry_place(i) {
            return Transform::from_translation(entry.at).with_rotation(turn(entry.yaw));
        }
        if let Some(on) = game.car_of(p).and_then(|car| car.rider(i)) {
            return on;
        }
        Transform::from_translation(world(p.px, p.py, p.pz)).with_rotation(turn(p.yaw))
    };
    let rides = |p: &crate::game::Player| game.car_of(p).is_some_and(|car| car.handling().two_wheels);
    // In first person the arm is held where one sees it
    let held = |i: usize| {
        let p = &game.players[i];
        let way = turn(p.cam_yaw);
        let down = Quat::from_rotation_x(-p.pitch as f32 * TAU / 4096.0);
        let shoulder = world(p.cam_x, p.cam_y, p.cam_z) + way * (down * local(SHOULDER));
        Transform::from_translation(shoulder - way * local([-52, -315, 0])).with_rotation(way)
    };
    for (body, cloth, gun, flash, own, mut transform, mut visibility) in &mut parts {
        if let Some(&own) = own {
            let (i, there) = match own {
                Own::Arm(i) | Own::Gun(i) => (i, true),
                Own::Sleeve(i) => (i, game.players[i].shirt > 0),
                Own::Flash(i) => (i, muzzles[i].is_some()),
            };
            let p = &game.players[i];
            let there = there && game.state == State::Play && p.is_playing() && p.in_first();
            let there = there && p.car.is_none() && !game.poses[i].gun.is_empty();
            visibility.set_if_neq(if there { Visibility::Inherited } else { Visibility::Hidden });
            transform.set_if_neq(held(i));
            continue;
        }
        let (i, visible) = if let Some(body) = body {
            (body.0, true)
        } else if let Some(cloth) = cloth {
            (cloth.0, game.players[cloth.0].shirt > 0)
        } else if let Some(gun) = gun {
            (gun.0, !game.poses[gun.0].gun.is_empty())
        } else if let Some(flash) = flash {
            (flash.0, muzzles[flash.0].is_some())
        } else {
            continue;
        };
        let p = &game.players[i];
        let visible = visible
            && game.state == State::Play
            && p.is_playing()
            && (p.car.is_none() || p.entry.is_some() || rides(p));
        visibility.set_if_neq(if visible { Visibility::Inherited } else { Visibility::Hidden });
        transform.set_if_neq(place(i));
    }
    for (light, mut transform, mut lamp) in &mut lights {
        match muzzles[light.0] {
            Some(muzzle) => {
                let first = game.players[light.0].in_first();
                let at = if first { held(light.0) } else { place(light.0) };
                transform.translation = at.transform_point(local(muzzle));
                lamp.intensity = 60_000.0;
            }
            None if lamp.intensity > 0.0 => lamp.intensity = 0.0,
            None => {}
        }
    }
}

/// The character and shirt being chosen on a view, and how far they have turned
fn dressing(game: &Game, view: usize) -> (usize, usize, i32) {
    if game.shown() == State::Skin {
        return (game.skin.0, game.skin.1, game.spin);
    }
    let p = &game.players[game.viewer(view)];
    (p.model, p.shirt, p.spin)
}

/// How many places of the ring of items there are on each side of the chosen one. (The
/// last is only there to come from, or go to)
const PLACES: i32 = 3;

/// How far to the side something in the ring is on the screen, and how large: those
/// places are where their frames are
fn in_ring(at: f32) -> (f32, f32) {
    const RING: [(f32, f32); 4] = [(0.0, 1.0), (96.0, 0.34), (140.0, 0.22), (172.0, 0.0)];
    let far = at.abs().min(2.999);
    let (a, b, t) = (RING[far as usize], RING[far as usize + 1], far.fract());
    ((a.0 + (b.0 - a.0) * t) * at.signum(), a.1 + (b.1 - a.1) * t)
}

/// The character select and inventory screens
pub fn update_stage(
    game: Res<crate::Running>,
    render: Res<PsxRenderSettings>,
    mut assets: ResMut<Assets3d>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<PsxMaterial>>,
    mut parts: Query<(
        &Stage,
        &mut Transform,
        &mut Visibility,
        &mut Mesh3d,
        Option<&mut MeshMaterial3d<PsxMaterial>>,
    )>,
) {
    let game = &game.0;
    let split = is_split(game);
    let focal = focal(split);
    let middle = if split { 60.0 } else { 120.0 };
    // a point of the 320x240 (or 320x120) in the middle of the view's screen,
    // "distance" PS1 units away
    let on_screen = |sx: f32, sy: f32, distance: f32| {
        Vec3::new((sx - 160.0) * distance / focal, -(sy - middle) * distance / focal, -distance) / UNITS
    };

    // (bevy_psx switches that on for all of them when the window gets another size, and
    // lines that are a pixel wide can't do with it)
    let snapped = materials.get(&assets.frame_material).is_some_and(|m| m.extension.get_snap_enabled());
    if let Some(mut frames) = materials.get_mut(&assets.frame_material).filter(|_| snapped) {
        frames.extension.set_snap_enabled(false);
    }

    // Whoever is being dressed, as they are then
    for view in 0..2 {
        let (model, shirt, _) = dressing(game, view);
        if shirt > 0 && matches!(shows(game, view), Shows::Skin | Shows::Join) {
            assets.dressed.entry((model, shirt)).or_insert_with(|| {
                let look = game.data.look(model, shirt);
                let still = look.frame(0);
                let body = posed_mesh(&still[..look.body_verts], &look.tris, &look.uvs);
                [meshes.add(body), meshes.add(shirt_mesh(look, still, &look.shirt_tris))]
            });
        }
    }
    const CHOSEN: (f32, f32) = (160.0, 97.0); // and 900 units away

    for (part, mut transform, mut visibility, mut mesh, mut material) in &mut parts {
        let (mut placed, mut shown) = (None, None::<(usize, usize)>);
        match *part {
            Stage::Model(view, model) => {
                let (chosen, shirt, spin) = dressing(game, view);
                let worn = assets.dressed.get(&(model, shirt)).filter(|_| model == chosen);
                mesh.set_if_neq(Mesh3d(worn.map_or(&assets.plain[model], |worn| &worn[0]).clone()));
                match shows(game, view) {
                    // The chosen character large and turning in the middle, the
                    // others smaller and darker behind, two on each side
                    Shows::Skin => {
                        const PLACE: [(f32, f32, f32, usize); 5] = [
                            (CHOSEN.0, CHOSEN.1, 900.0, 0),
                            (244.0, 106.0, 1400.0, 1),
                            (295.0, 100.0, 2000.0, 2),
                            (25.0, 100.0, 2000.0, 2),
                            (76.0, 106.0, 1400.0, 1),
                        ];
                        let slot = (model + MODELS - chosen) % MODELS;
                        let (sx, sy, distance, light) = PLACE[slot];
                        // the models' feet are at 0 and they are 400 tall
                        let at = on_screen(sx, sy, distance) - Vec3::Y * (200.0 / UNITS);
                        let facing = if slot == 0 {
                            turn(spin)
                        } else {
                            Quat::from_rotation_y(-(at.x / -at.z).atan())
                        };
                        if let Some(material) = &mut material {
                            material.set_if_neq(MeshMaterial3d(assets.model_materials[model][light].clone()));
                        }
                        placed = Some(Transform::from_translation(at).with_rotation(facing));
                    }
                    Shows::Join if model == chosen => {
                        if let Some(material) = &mut material {
                            material.set_if_neq(MeshMaterial3d(assets.model_materials[model][0].clone()));
                        }
                        let at = on_screen(160.0, middle, 960.0) - Vec3::Y * (140.0 / UNITS);
                        placed = Some(Transform::from_translation(at).with_rotation(turn(spin)));
                    }
                    _ => {}
                }
            }
            Stage::Shirt(view) => {
                let (model, shirt, spin) = dressing(game, view);
                let at = match shows(game, view) {
                    Shows::Skin => Some(on_screen(CHOSEN.0, CHOSEN.1, 900.0) - Vec3::Y * (200.0 / UNITS)),
                    Shows::Join => Some(on_screen(160.0, middle, 960.0) - Vec3::Y * (140.0 / UNITS)),
                    _ => None,
                };
                if let (Some(at), Some([_, shirt])) = (at, assets.dressed.get(&(model, shirt))) {
                    mesh.set_if_neq(Mesh3d(shirt.clone()));
                    placed = Some(Transform::from_translation(at).with_rotation(turn(spin)));
                }
            }
            Stage::Item(view, place) => {
                if shows(game, view) == Shows::Inventory {
                    let p = &game.players[game.viewer(view)];
                    // (one alone has nothing beside it)
                    let count = p.items().len() as i32;
                    let item = p.item_at(place).unwrap_or(0);
                    let at = place as f32 + p.glide as f32 / 256.0;
                    shown = Some((item, (at.abs().round() as usize).min(2)));
                    let (aside, size) = in_ring(at);
                    let at = if split {
                        let top = if view == 1 { 4.0 } else { 12.0 };
                        on_screen(160.0 + aside * 0.9, top + 39.0, 900.0 * focal / 320.0 / size)
                    } else {
                        on_screen(160.0 + aside, 119.0, 560.0 / size)
                    };
                    placed = (size > 0.0 && (count > 1 || count == 1 && place == 0))
                        .then(|| Transform::from_translation(at).with_rotation(turn(p.spin)));
                }
            }
            Stage::EquippedGun => {
                if !split && shows(game, 0) == Shows::Inventory && game.players[game.viewer(0)].equipped {
                    shown = Some((game.players[game.viewer(0)].weapon, 0));
                    let at = on_screen(264.0, 52.0, 1700.0);
                    placed = Some(Transform::from_translation(at).with_rotation(turn(3072)));
                }
            }
            Stage::Frames(view) => {
                if shows(game, view) == Shows::Inventory {
                    mesh.set_if_neq(Mesh3d(assets.frames[if split { 1 + view } else { 0 }].clone()));
                    // far enough back to stay behind everything
                    let distance = 6000.0;
                    let pixel = distance / focal / UNITS;
                    // (on whole pixels, as hud.rs is, when the middle is not between two)
                    let size = render.render_resolution;
                    let odd = UVec2::new(size.x, if split { size.y / 2 } else { size.y }) % 2;
                    let at =
                        Vec3::new(odd.x as f32 * -0.5 * pixel, odd.y as f32 * 0.5 * pixel, -distance / UNITS);
                    placed = Some(Transform::from_translation(at).with_scale(Vec3::new(pixel, pixel, 1.0)));
                }
            }
        }
        if let (Some((item, back)), Some(material)) = (shown, &mut material) {
            let (look, paint) = &assets.items[item];
            mesh.set_if_neq(Mesh3d(look.clone()));
            material.set_if_neq(MeshMaterial3d(paint[back].clone()));
        }
        visibility.set_if_neq(if placed.is_some() { Visibility::Inherited } else { Visibility::Hidden });
        if let Some(t) = placed {
            transform.set_if_neq(t);
        }
    }
}

/// Put the fence's panels where they have been knocked to
pub fn draw_fences(game: Res<crate::Running>, mut panels: Query<(&FenceMesh, &mut Transform)>) {
    for (panel, mut transform) in &mut panels {
        let (fence, panel) = (&game.0.fences[panel.0], &game.0.map.fences[panel.0]);
        let (at, turn) = if *fence == default() { default() } else { fence.placed(panel) };
        transform.set_if_neq(Transform::from_translation(at).with_rotation(turn));
    }
}
