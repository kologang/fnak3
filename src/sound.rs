//! Sounds heard from where they are. In split screen each is heard by whoever is
//! nearest to it.

use std::f32::consts::TAU;

use bevy::{audio::Volume, prelude::*};

use crate::car::in_metres;
use crate::data::V3;
use crate::game::{Game, Sound, State};
use crate::scene::is_split;

#[derive(Resource)]
pub struct Sounds {
    shot: Handle<AudioSource>,
    hurt: Handle<AudioSource>,
    boom: Handle<AudioSource>,
    crash: Handle<AudioSource>,
    launch: Handle<AudioSource>,
    reload: Handle<AudioSource>,
    nuke: Handle<AudioSource>,
}

pub fn setup(mut commands: Commands, asset_server: Res<AssetServer>) {
    commands.insert_resource(Sounds {
        shot: asset_server.load("sounds/shot.wav"),
        hurt: asset_server.load("sounds/hurt.wav"),
        boom: asset_server.load("sounds/boom.wav"),
        crash: asset_server.load("sounds/crash.wav"),
        launch: asset_server.load("sounds/launch.wav"),
        reload: asset_server.load("sounds/reload.wav"),
        nuke: asset_server.load("sounds/nuke.wav"),
    });
    // The ears stay here, and sounds are put around them: see "heard"
    commands.spawn((SpatialListener::new(0.6), Transform::default()));
}

/// The cameras that somebody is looking through
fn ears(game: &Game) -> Vec<Transform> {
    if game.state != State::Play {
        return vec![];
    }
    let views = if is_split(game) { 0..2 } else { 0..1 };
    views
        .map(|view| {
            let p = &game.players[game.viewer(view)];
            let orbit = (2048 - p.view) as f32 * TAU / 4096.0;
            Transform::from_translation(in_metres(p.cam_x, p.cam_y, p.cam_z))
                .looking_to(Vec3::new(-orbit.sin(), 0.0, orbit.cos()), Vec3::Y)
        })
        .collect()
}

/// How a sound at a place comes across: where to put it around the listener, and
/// how loud it still is. "reach" is how many metres away it is half as loud
pub fn heard(game: &Game, at: Vec3, reach: f32) -> (Transform, f32) {
    let from = |ear: &Transform| ear.rotation.inverse() * (at - ear.translation);
    let nearest = ears(game).iter().map(from).min_by(|a, b| a.length().total_cmp(&b.length()));
    // (half the number sounds half as loud)
    let whole = (game.volume as f32 / 10.0).powi(2);
    let Some(way) = nearest else { return (Transform::default(), whole) };
    let far = way.length();
    // (what is right by the camera is in the middle)
    let around = way / far.max(2.5);
    (Transform::from_translation(around), whole / (1.0 + (far / reach).powi(2)))
}

/// A shot right by the ear, to hear how loud sounds are now
pub fn sample(commands: &mut Commands, sounds: &Sounds, game: &Game) {
    let p = &game.players[game.viewer(0)];
    play(commands, sounds, game, (Sound::Shot, [p.cam_x, p.cam_y, p.cam_z]));
}

pub fn play(commands: &mut Commands, sounds: &Sounds, game: &Game, (sound, at): (Sound, V3)) {
    let (source, reach) = match sound {
        Sound::Shot => (&sounds.shot, 24.0),
        Sound::Hurt => (&sounds.hurt, 13.0),
        Sound::Boom => (&sounds.boom, 40.0),
        Sound::Crash => (&sounds.crash, 16.0),
        Sound::Launch => (&sounds.launch, 26.0),
        Sound::Reload => (&sounds.reload, 7.0),
        Sound::Nuke => (&sounds.nuke, 250.0),
    };
    let (place, volume) = heard(game, in_metres(at[0], at[1], at[2]), reach);
    if volume < 0.005 {
        return;
    }
    commands.spawn((
        AudioPlayer::new(source.clone()),
        PlaybackSettings::DESPAWN.with_spatial(true).with_volume(Volume::Linear(volume)),
        place,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::GameData;

    #[test]
    fn sounds_come_from_where_they_are() {
        let mut g = Game::new(GameData::shared());
        g.state = State::Play;
        // looking along -x, as at the start
        (g.players[0].cam_x, g.players[0].cam_z) = (0, 0);
        g.players[0].view = 2048 - 1024;
        let (ahead, near) = heard(&g, Vec3::new(-10.0, 0.0, 0.0), 20.0);
        let (right, far) = heard(&g, Vec3::new(0.0, 0.0, -40.0), 20.0);
        let (left, _) = heard(&g, Vec3::new(0.0, 0.0, 40.0), 20.0);
        assert!(ahead.translation.z < -0.9 && ahead.translation.x.abs() < 0.01);
        assert!(right.translation.x > 0.9 && left.translation.x < -0.9);
        assert!(near > 0.7 && far < 0.25);
        for (volume, loud) in [(5, near / 4.0), (0, 0.0)] {
            g.volume = volume;
            assert!((heard(&g, Vec3::new(-10.0, 0.0, 0.0), 20.0).1 - loud).abs() < 0.001);
        }
    }
}
