//! Draws the monsters, and the sticky notes on the walls.

use bevy::{camera::visibility::RenderLayers, image::ImageSamplerDescriptor, prelude::*};
use bevy_psx::prelude::*;

use crate::data::{Texture, UNITS};
use crate::game::State;
use crate::hud::Canvas;
use crate::monster::MAX_MONSTERS;
use crate::pc::part_mesh;
use crate::scene::{glow, image, local, material, turn, WORLD};
use crate::story::NOTE;
use crate::Running;

#[derive(Component)]
pub struct MonsterBody(usize);

/// One of the notes, and what was last written on it
#[derive(Component)]
pub struct NoteMesh(usize, i32);

pub fn setup(
    mut commands: Commands,
    game: Res<Running>,
    settings: Res<PsxSettings>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<PsxMaterial>>,
) {
    let model = &game.0.data.monster;
    let body = meshes.add(part_mesh(&model.part));
    let skin = images.add(image(&model.texture, ImageSamplerDescriptor::nearest()));
    let skin = materials.add(material(&settings, skin, false, true));
    for i in 0..MAX_MONSTERS {
        commands.spawn((
            MonsterBody(i),
            Mesh3d(body.clone()),
            MeshMaterial3d(skin.clone()),
            Visibility::Hidden,
            RenderLayers::layer(WORLD),
        ));
    }
    let half = NOTE as f32 / UNITS;
    let paper = meshes.add(Rectangle::new(half * 2.0, half * 2.0));
    for i in 0..4 {
        let blank = images.add(image(&written(i, 0), ImageSamplerDescriptor::nearest()));
        let mut paint = material(&settings, blank, false, true);
        // (it is easier to see than the walls are)
        paint.base.emissive = glow(150.0);
        commands.spawn((
            NoteMesh(i, 0),
            Mesh3d(paper.clone()),
            MeshMaterial3d(materials.add(paint)),
            Visibility::Hidden,
            RenderLayers::layer(WORLD),
        ));
    }
}

/// A yellow note with its number, and under that which part of the address it is
fn written(place: usize, number: i32) -> Texture {
    const SIZE: i32 = 64;
    const INK: [u8; 3] = [35, 30, 60];
    let mut rgba = vec![0; (SIZE * SIZE * 4) as usize];
    let mut c = Canvas::on(&mut rgba, SIZE, SIZE);
    c.solid(0, 0, SIZE, SIZE, [240, 215, 75]);
    c.solid(0, 0, SIZE, 7, [215, 185, 50]);
    let mut middle = |y: i32, text: &str, scale: i32| {
        let wide = text.len() as i32 * 6 * scale - scale;
        c.big((SIZE - wide) / 2, y, text, INK, scale);
    };
    middle(13, &number.to_string(), 3);
    middle(44, &(place + 1).to_string(), 2);
    c.solid(20, 39, 24, 1, INK);
    Texture { size: SIZE as u32, rgba }
}

pub fn update_monsters(
    game: Res<Running>,
    mut bodies: Query<(&MonsterBody, &mut Transform, &mut Visibility)>,
) {
    let game = &game.0;
    for (body, mut transform, mut visibility) in &mut bodies {
        let Some(m) = game.monsters.get(body.0).filter(|_| game.state == State::Play) else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        // It sways as it goes, and shakes when something has hit it
        let t = m.age as f32 / 60.0;
        let (side, ahead, up) = if m.stun > 0 {
            ((t * 45.0).sin() * 0.05, -0.22, 0.0)
        } else if m.walking {
            ((t * 11.0).sin() * 0.09, 0.14, (t * 22.0).sin().abs() * 0.07)
        } else {
            ((t * 1.7).sin() * 0.02, 0.0, 0.0)
        };
        *transform = Transform::from_translation(m.metres() + Vec3::Y * up)
            .with_rotation(turn(m.yaw) * Quat::from_rotation_x(ahead) * Quat::from_rotation_z(side));
    }
}

pub fn update_notes(
    game: Res<Running>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<PsxMaterial>>,
    mut notes: Query<(&mut NoteMesh, &mut Transform, &mut Visibility, &MeshMaterial3d<PsxMaterial>)>,
) {
    let game = &game.0;
    for (mut mesh, mut transform, mut visibility, paint) in &mut notes {
        let note = game.story.notes.get(mesh.0).filter(|n| !n.taken && game.state == State::Play);
        let Some(note) = note else {
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        visibility.set_if_neq(Visibility::Inherited);
        // (a little askew, as somebody stuck it there)
        let askew = [0.06, -0.09, 0.03, -0.05][mesh.0];
        let to = Transform::from_translation(local(note.at)).looking_to(-note.out(), Vec3::Y);
        transform.set_if_neq(to.with_rotation(to.rotation * Quat::from_rotation_z(askew)));
        if mesh.1 != note.number {
            mesh.1 = note.number;
            let paper = images.add(image(&written(mesh.0, note.number), ImageSamplerDescriptor::nearest()));
            if let Some(mut paint) = materials.get_mut(paint) {
                (paint.base.base_color_texture, paint.base.emissive_texture) =
                    (Some(paper.clone()), Some(paper));
            }
        }
    }
}
