//! KOLO GANG: the PS1 game, ported to Bevy and drawn with bevy_psx.

mod browser;
mod car;
mod carview;
mod console;
mod controls;
mod data;
mod desk;
mod drop;
mod enemy;
mod enemyview;
mod fence;
mod game;
mod guns;
mod hud;
mod load;
mod maps;
mod math;
mod monster;
mod monsterview;
mod nav;
mod net;
mod pads;
mod paint;
mod pc;
mod pose;
mod radar;
mod rocket;
mod scene;
mod settings;
mod sound;
mod spawnmenu;
mod story;
mod virus;
mod virusview;
mod vote;
mod wire;

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    input::mouse::AccumulatedMouseMotion,
    prelude::*,
    render::{
        render_resource::{Extent3d, PipelineCache, TextureDimension, TextureFormat},
        Render, RenderApp,
    },
    window::{CursorGrabMode, CursorOptions, MonitorSelection, PrimaryWindow, WindowMode, WindowResolution},
};
use bevy_psx::prelude::*;

use crate::console::Console;
use crate::controls::{types_nothing, Controls, Do, Input};
use crate::game::{State, *};
use crate::hud::Touch;
use crate::net::Net;
use crate::pads::Pads;
use crate::settings::Settings;

/// Seconds per tick: the PS1 version ran at 30 frames a second
const TICK: f32 = 1.0 / 30.0;
/// The window's size when not in full screen
const WINDOW: UVec2 = UVec2::new(960, 720);

#[derive(Resource)]
pub struct Running(pub Game);

/// The settings as they are in the file
#[derive(Resource)]
struct Saved(Settings);

#[derive(Resource, Default)]
struct Clock {
    owed: f32,
    /// buttons pressed since the last tick, so that a quick tap is not lost
    tapped: [u32; 2],
    /// how far each player has looked round since then, to the right and up
    turn: [Vec2; 2],
    frames: u32,
    second: f32,
    fps: u32,
    /// what each gamepad's stick was last doing
    sticks: std::collections::HashMap<Entity, u32>,
    /// the mouse's buttons that were pressed in the world, and are still down
    grabbed: Vec<MouseButton>,
    /// whether the keys were for a menu in the last frame
    menu: bool,
    /// whether player 1 last pressed something on a gamepad rather than the
    /// keyboard or mouse: the button names on screen follow it
    pad_last: Option<bool>,
}

/// The game's angles for each pixel the mouse moves, and for each second the right
/// stick is all the way over
const MOUSE_SPEED: f32 = 0.7;
const STICK_SPEED: f32 = 1300.0;

/// The mouse in the menus. In the world it is caught, to look around with
#[derive(Resource, Default)]
struct Pointer {
    caught: bool,
    /// where it is on the overlay, and what can be clicked there
    at: Option<IVec2>,
    over: Option<hud::Zone>,
    moved: bool,
}

/// Find what the mouse is over, and hide it in the world
fn point(
    game: Res<Running>,
    console: Res<Console>,
    pads: Res<Pads>,
    render: Res<PsxRenderSettings>,
    mut windows: Query<(&Window, &mut CursorOptions), With<PrimaryWindow>>,
    pc: Res<pc::Pc>,
    mut pointer: ResMut<Pointer>,
) {
    let Ok((window, mut cursor)) = windows.single_mut() else { return };
    let game = &game.0;
    let me = &game.players[game.viewer(0)];
    let in_world = game.shown() == State::Play
        && !me.inventory
        && !me.choosing
        && !me.using
        && !game.spawn_menus[0].open;
    pointer.caught = in_world && !console.open && pads.menu().is_none() && window.focused;
    let mode = if pointer.caught { CursorGrabMode::Locked } else { CursorGrabMode::None };
    // (the PC has an arrow of its own)
    let visible = !pointer.caught && !pc.used;
    if cursor.grab_mode != mode || cursor.visible != visible {
        cursor.grab_mode = mode;
        cursor.visible = visible;
    }
    let size = render.render_resolution;
    let at = window.cursor_position().filter(|_| !pointer.caught).map(|at| {
        let scale = upscale(window.size(), size);
        ((at - window.size() / 2.0) / scale + size.as_vec2() / 2.0).floor().as_ivec2()
    });
    pointer.moved = at != pointer.at;
    pointer.at = at;
    pointer.over = at.and_then(|at| hud::touched(&hud::zones(size, game, &pads), at));
}

#[derive(Component)]
struct Overlay(Handle<Image>);

/// Whether the graphics card is still being told how to draw something
#[derive(Resource, Clone, Default)]
struct Preparing(Arc<AtomicBool>);

/// That takes a moment when the world shows for the first time, which stays black until
/// then. The first look waits for it
fn wait_to_look(
    time: Res<Time>,
    preparing: Res<Preparing>,
    mut game: ResMut<Running>,
    mut ready: Local<u32>,
    mut waited: Local<f32>,
) {
    const FRAMES: u32 = 8;
    let game = &mut game.0;
    if game.state != State::Play || *ready >= FRAMES || game.is_guest() {
        return;
    }
    *waited += time.delta_secs();
    *ready = if preparing.0.load(Ordering::Relaxed) { 0 } else { *ready + 1 };
    if *waited > 5.0 {
        *ready = FRAMES;
    }
    if game.players[0].intro > 0 {
        game.players[0].intro = story::INTRO;
    }
}

fn main() {
    if let Some(new) = settings::path().as_deref().and_then(std::path::Path::parent) {
        settings::move_old(&new.with_file_name("fnak3"), new);
    }
    let settings = settings::path().map(|path| Settings::load(&path)).unwrap_or_default();
    let mut game = Game::new(Arc::new(data::GameData::load()));
    game.with_story = true;
    game.color = settings.color;
    game.volume = settings.volume;
    game.crosshair = settings.crosshair;
    game.controls = settings.controls.clone();
    game.legend = settings.legend;
    game.name = settings.name.clone();
    // (the file may have been changed by hand)
    let (models, shirts) = (game.data.models.len(), game.data.wardrobe.shirts() + 1);
    game.skin = (settings.skin.0 % models, settings.skin.1 % shirts);
    let preparing = Preparing::default();
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "KOLO GANG".into(),
                    mode: WindowMode::BorderlessFullscreen(MonitorSelection::Primary),
                    resolution: WindowResolution::new(WINDOW.x, WINDOW.y),
                    ..default()
                }),
                ..default()
            })
            .set(AssetPlugin {
                // (the same folder as the models come from, however the game was started)
                file_path: load::asset_dir().to_string_lossy().into_owned(),
                ..default()
            }),
    )
    // set before the plugin, which keeps what is already there
    .insert_resource(PsxRenderSettings {
        render_resolution: UVec2::new(320, 240),
        base_resolution: UVec2::new(320, 240),
        aspect_ratio_matching: false,
        pixelated: true,
    })
    .insert_resource(PsxSettings {
        snap_amount: 160.0, // whole pixels across 320, as on the PS1
        snap_enabled: true,
        quantize_enabled: false,
        use_palette: false,
        dither_enabled: false,
        ..default()
    })
    .add_plugins(PsxCameraPlugin)
    .insert_resource(ClearColor(Color::BLACK))
    .insert_resource(Running(game))
    .init_resource::<Clock>()
    .insert_resource(preparing.clone())
    .add_systems(First, wait_to_look)
    .init_resource::<Pointer>()
    .init_resource::<maps::Maps>()
    .insert_resource(Console::with_address(&settings.address))
    .init_resource::<Net>()
    .init_resource::<pc::Pc>()
    .insert_resource(Pads::new(settings.pads.clone()))
    .insert_resource(Saved(settings))
    .add_systems(
        Startup,
        (
            scene::setup,
            carview::setup,
            virusview::setup,
            enemyview::setup,
            monsterview::setup,
            pc::setup,
            sound::setup,
            setup_overlay,
        ),
    )
    .add_systems(PreUpdate, fit_resolution)
    .add_systems(
        Update,
        (
            // (before a key that is being chosen for it is)
            fullscreen,
            console::update,
            pc::input,
            (point, maps::update, run_game, scene::show_map).chain(),
            save_settings,
            quit,
            (
                (scene::update_views, scene::leave_out_far).chain(),
                scene::update_world,
                scene::draw_fences,
                (enemyview::update, monsterview::update_monsters, monsterview::update_notes),
                scene::update_stage,
                draw_overlay,
            ),
            (
                carview::update_cars,
                carview::update_fire,
                carview::update_tracers,
                carview::update_rockets,
                scene::update_drops,
                carview::update_jets,
                carview::update_engines,
                virusview::update_viruses,
                virusview::update_nukes,
            ),
            (pc::show, pc::place),
        )
            .chain(),
    )
    .add_systems(Last, pc::close);
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.insert_resource(preparing).add_systems(
            Render,
            |cache: Res<PipelineCache>, preparing: Res<Preparing>| {
                preparing.0.store(cache.waiting_pipelines().next().is_some(), Ordering::Relaxed);
            },
        );
    }
    app.run();
}

fn overlay_image(size: UVec2) -> Image {
    let mut image = Image::new_fill(
        Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 },
        TextureDimension::D2,
        &[0, 0, 0, 0],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::nearest();
    image
}

fn setup_overlay(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    let image = images.add(overlay_image(UVec2::new(320, 240)));
    // in front of bevy_psx's picture of the world
    commands.spawn((Sprite::from_image(image.clone()), Transform::from_xyz(0.0, 0.0, 1.0), Overlay(image)));
}

/// Buttons down and just pressed on the keyboard and, in the world, the mouse, of which
/// those in "grabbed" have been down since they were pressed there
fn keyboard(
    keys: &ButtonInput<KeyCode>,
    mouse: &ButtonInput<MouseButton>,
    console: &Console,
    controls: &Controls,
    menu: bool,
    grabbed: &[MouseButton],
    in_world: bool,
) -> (u32, u32) {
    let free = |code: &&KeyCode| !console.took(**code);
    let all = |bits: u32, &code: &KeyCode| bits | controls.buttons(Input::Key(code), menu);
    let mut held = keys.get_pressed().filter(free).fold(0, all);
    let mut tapped = keys.get_just_pressed().filter(free).fold(0, all);
    if in_world {
        let all = |bits: u32, &button: &MouseButton| bits | controls.buttons(Input::Mouse(button), false);
        held |= grabbed.iter().fold(0, all);
        tapped |= mouse.get_just_pressed().fold(0, all);
    }
    (held, tapped)
}

/// The controls' menu waits for a key: take the one that is pressed
fn choose_key(
    game: &mut Game,
    keys: &ButtonInput<KeyCode>,
    mouse: &ButtonInput<MouseButton>,
    console: &mut Console,
) {
    let Some((row, slot)) = game.binding else { return };
    let code = keys.get_just_pressed().next().copied();
    // (what it does now is not for the menu)
    keys.get_just_pressed().for_each(|&code| console.take(code));
    let button = mouse.get_just_pressed().next().copied();
    let done = match code {
        Some(KeyCode::Escape) => true,
        Some(KeyCode::Delete) => game.controls.set(row, slot, None),
        _ => {
            let pressed = code.map(Input::Key).or(button.map(Input::Mouse));
            pressed.is_some_and(|input| game.controls.set(row, slot, Some(input)))
        }
    };
    if done || game.shown() != State::Controls {
        game.binding = None;
    }
}

fn gamepad(pad: &Gamepad) -> (u32, u32) {
    use GamepadButton::*;
    let map = [
        (DPadUp, UP),
        (DPadDown, DOWN | BACKWARD),
        (DPadLeft, LEFT),
        (DPadRight, RIGHT),
        (South, CROSS),
        (East, CIRCLE),
        (West, SQUARE),
        (North, TRIANGLE),
        (RightTrigger2, R2),
        (LeftThumb, BACKWARD),
        (LeftTrigger, L1),
        (RightTrigger, R1),
        (Select, SELECT),
        (Start, START),
    ];
    let mut held = 0;
    let mut tapped = 0;
    for (button, bit) in map {
        if pad.pressed(button) {
            held |= bit;
        }
        if pad.just_pressed(button) {
            tapped |= bit;
        }
    }
    // (both sticks pressed in together)
    let both = [LeftThumb, RightThumb];
    if pad.all_pressed(both) {
        held |= VIEW;
        if pad.any_just_pressed(both) {
            tapped |= VIEW;
        }
    }
    (held, tapped)
}

/// What a gamepad is, the same by cable or wireless and in every run
fn kind_of(pad: &Gamepad, name: Option<&Name>) -> String {
    match (pad.vendor_id(), pad.product_id()) {
        (Some(vendor), Some(product)) => format!("{vendor:04x}:{product:04x}"),
        _ => name.map_or("gamepad".into(), |name| name.as_str().replace(['\n', '='], " ").trim().to_string()),
    }
}

/// As chosen in the main menu. (pc.rs closes its browser then)
fn quit(game: Res<Running>, mut exits: MessageWriter<AppExit>) {
    if game.0.closing {
        exits.write(AppExit::Success);
    }
}

/// Write the settings down when one has changed
fn save_settings(
    game: Res<Running>,
    console: Res<Console>,
    mut pads: ResMut<Pads>,
    mut saved: ResMut<Saved>,
) {
    let chosen = pads.bypass_change_detection().changes().unwrap_or_else(|| saved.0.pads.clone());
    // (an address once it is used, not while it is being typed)
    let used = game.0.state == State::Waiting;
    let address = if used { console.address.text.clone() } else { saved.0.address.clone() };
    let g = &game.0;
    let now = Settings {
        color: g.color,
        volume: g.volume,
        crosshair: g.crosshair,
        controls: g.controls.clone(),
        legend: g.legend,
        pads: chosen,
        skin: g.skin,
        name: g.name.clone(),
        address,
    };
    if now == saved.0 {
        return;
    }
    saved.0 = now;
    if let Some(path) = settings::path() {
        if let Err(error) = saved.0.save(&path) {
            warn!("cannot save {}: {error}", path.display());
        }
    }
}

/// The left stick as the D-pad, diagonals too
fn stick(pad: &Gamepad) -> u32 {
    let at = pad.left_stick();
    if at.length() < 0.5 {
        return 0;
    }
    // (an eighth of a turn for each direction)
    let way = at.normalize();
    let mut held = 0;
    for (along, more, less) in [(way.x, RIGHT, LEFT), (way.y, UP, DOWN)] {
        if along > 0.38 {
            held |= more;
        } else if along < -0.38 {
            held |= less;
        }
    }
    if held & DOWN != 0 {
        held |= BACKWARD;
    }
    held
}

fn run_game(
    mut commands: Commands,
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    gamepads: Query<(Entity, &Gamepad, Option<&Name>)>,
    mut pads: ResMut<Pads>,
    sounds: Res<sound::Sounds>,
    motion: Res<AccumulatedMouseMotion>,
    pointer: Res<Pointer>,
    mut console: ResMut<Console>,
    mut net: ResMut<Net>,
    mut clock: ResMut<Clock>,
    mut pc: ResMut<pc::Pc>,
    mut game: ResMut<Running>,
) {
    // The keyboard is player 1's, and the gamepads whose "pads" says
    let mut now: Vec<_> = gamepads.iter().map(|(id, pad, _)| (id, gamepad(pad))).collect();
    now.sort_by_key(|n| n.0);
    let mut sticks = std::collections::HashMap::new();
    for (id, (held, tapped)) in &mut now {
        let way = gamepads.get(*id).map_or(0, |(_, pad, _)| stick(pad));
        *held |= way;
        *tapped |= way & !clock.sticks.get(id).unwrap_or(&0);
        sticks.insert(*id, way);
    }
    clock.sticks = sticks;
    pads.connect(&now, |id| gamepads.get(id).map_or_else(|_| default(), |(_, pad, name)| kind_of(pad, name)));
    let in_world = pointer.caught && !console.has_keyboard();
    clock.grabbed.retain(|&button| in_world && mouse.pressed(button));
    if in_world {
        clock.grabbed.extend(mouse.get_just_pressed());
    }
    let menu = {
        let me = &game.0.players[game.0.viewer(0)];
        let open = me.inventory || me.choosing || game.0.spawn_menus[0].open;
        open || game.0.shown() != State::Play || pads.menu().is_some()
    };
    if std::mem::replace(&mut clock.menu, menu) != menu {
        // (one that does something else from here on has to be pressed again)
        let changes = |code: &&KeyCode| {
            let does = |menu| game.0.controls.buttons(Input::Key(**code), menu);
            does(menu) != does(!menu)
        };
        keys.get_pressed().filter(changes).for_each(|&code| console.take(code));
    }
    let binding = game.0.binding.is_some();
    let typed = if binding {
        choose_key(&mut game.0, &keys, &mouse, &mut console);
        (0, 0)
    } else {
        keyboard(&keys, &mouse, &console, &game.0.controls, menu, &clock.grabbed, in_world)
    };
    let buttons = pads.update(time.delta_secs(), &now, typed);
    let mut held = [0u32; 2];
    if let Some(buttons) = buttons {
        for (i, (h, t)) in buttons.into_iter().enumerate() {
            held[i] = h;
            clock.tapped[i] |= t;
        }
    }

    // (the red cross on the PC's screen)
    if let Some(view) = pc.leave.take() {
        clock.tapped[view] |= BACK;
    }

    // Player 1 looks around with the mouse, and owners of gamepads with the right stick
    if pointer.caught && buttons.is_some() {
        clock.turn[0] += motion.delta * Vec2::new(1.0, -1.0) * MOUSE_SPEED;
    }
    for player in 0..2 {
        if let Some((_, pad, _)) = pads.of_player(player).and_then(|id| gamepads.get(id).ok()) {
            let tilt = pad.right_stick();
            if tilt.length() > 0.15 && buttons.is_some() {
                clock.turn[player] += tilt * tilt.length() * STICK_SPEED * time.delta_secs();
            }
        }
    }
    // and clicks on what is in the menus
    if let Some((_, touch)) = pointer.over.filter(|_| !console.open && !binding) {
        if let (Touch::Item(item) | Touch::Row(item, _) | Touch::Key(item, _), true) = (touch, pointer.moved)
        {
            game.0.menu_item = item;
        }
        if let (Touch::Key(_, slot), true) = (touch, pointer.moved) {
            game.0.slot = slot;
        }
        let clicked = mouse.just_pressed(MouseButton::Left);
        if (pointer.moved || clicked) && game.0.touch_spawn_menu(touch, clicked) {
            clock.tapped[0] |= CROSS;
        }
        if clicked {
            match touch {
                Touch::Tile(_) | Touch::Tab(_) | Touch::Group(_) => {}
                Touch::Item(item) => {
                    game.0.menu_item = item;
                    clock.tapped[0] |= CROSS;
                }
                Touch::Row(row, buttons) => {
                    game.0.menu_item = row;
                    clock.tapped[0] |= buttons;
                }
                Touch::Key(row, slot) => {
                    (game.0.menu_item, game.0.slot) = (row, slot);
                    clock.tapped[0] |= CROSS;
                }
                Touch::Press(buttons) => clock.tapped[0] |= buttons,
                Touch::Pad(row, player) => pads.click(row, player),
                Touch::Pads => pads.toggle_menu(),
            }
        }
    }

    // (player 2's gamepad does not count)
    if keys.get_just_pressed().next().is_some() || mouse.get_just_pressed().next().is_some() {
        clock.pad_last = Some(false);
    }
    let first = pads.of_player(0).and_then(|id| gamepads.get(id).ok());
    let moved = first.is_some_and(|(id, _, _)| now.iter().any(|n| n.0 == id && n.1 .1 != 0));
    if moved || first.is_some_and(|(_, pad, _)| pad.get_just_pressed().next().is_some()) {
        clock.pad_last = Some(true);
    }

    net.poll(&mut game.0, &mut console);
    if buttons.is_some() || net.is_on() {
        clock.owed = (clock.owed + time.delta_secs()).min(4.0 * TICK);
    } else {
        // the gamepad menu is open, and the game waits
        clock.owed = 0.0;
        clock.tapped = [0; 2];
    }
    while clock.owed >= TICK {
        clock.owed -= TICK;
        let tapped = std::mem::take(&mut clock.tapped);
        // (what is less than a whole step is kept for the next tick)
        let turns = clock.turn.map(|t| [t.x as i32, t.y as i32]);
        for (left, [x, y]) in clock.turn.iter_mut().zip(turns) {
            *left -= Vec2::new(x as f32, y as f32);
        }
        for sound in net.tick(&mut game.0, [held[0] | tapped[0], held[1] | tapped[1]], turns) {
            sound::play(&mut commands, &sounds, &game.0, sound);
        }
    }
    if std::mem::take(&mut game.0.sample) {
        sound::sample(&mut commands, &sounds, &game.0);
    }

    clock.frames += 1;
    clock.second += time.delta_secs();
    if clock.second >= 0.5 {
        clock.fps = (clock.frames as f32 / clock.second).round() as u32;
        clock.frames = 0;
        clock.second = 0.0;
    }
}

/// The picture's size for a window's: the PS1's 320x240, made wider or taller to
/// the window's shape. Very long windows stop at 960, and get black bars.
fn resolution_for(width: f32, height: f32) -> UVec2 {
    let aspect = width / height;
    if aspect > 320.0 / 240.0 {
        UVec2::new(((240.0 * aspect).round() as u32).min(960), 240)
    } else {
        UVec2::new(320, ((320.0 / aspect).round() as u32).min(960))
    }
}

/// Follow the window when it is resized or goes full screen
fn fit_resolution(
    windows: Query<&Window>,
    mut render: ResMut<PsxRenderSettings>,
    mut psx: ResMut<PsxSettings>,
) {
    let Ok(window) = windows.single() else { return };
    // (a minimised window has no size)
    if window.width() < 1.0 || window.height() < 1.0 {
        return;
    }
    let size = resolution_for(window.width(), window.height());
    if render.render_resolution != size {
        render.render_resolution = size;
        psx.snap_amount = size.x as f32 / 2.0; // still whole pixels across
    }
}

fn draw_overlay(
    game: Res<Running>,
    console: Res<Console>,
    render: Res<PsxRenderSettings>,
    clock: Res<Clock>,
    pads: Res<Pads>,
    pointer: Res<Pointer>,
    windows: Query<&Window>,
    mut images: ResMut<Assets<Image>>,
    mut drawing: Local<Vec<u8>>,
    mut overlay: Query<(&mut Overlay, &mut Sprite, &mut Transform)>,
) {
    let Ok((mut overlay, mut sprite, mut transform)) = overlay.single_mut() else { return };
    let size = render.render_resolution;
    // A new image for a new size: one that is resized stops updating on screen
    if images.get(&overlay.0).is_none_or(|image| image.size() != size) {
        overlay.0 = images.add(overlay_image(size));
        sprite.image = overlay.0.clone();
    }
    // before anything is pressed, go by whether player 1 has a gamepad
    let pad = pads.of_player(0).is_some() && clock.pad_last.unwrap_or(true);
    drawing.resize((size.x * size.y * 4) as usize, 0);
    hud::draw(&mut drawing, size, &game.0, &console, &pads, clock.fps, pad, pointer.at);
    // (most often it is as it was, and need not go to the graphics card again)
    let same = images.get(&overlay.0).is_some_and(|image| image.data.as_ref() == Some(&*drawing));
    if let Some(mut image) = images.get_mut(&overlay.0).filter(|_| !same) {
        image.data = Some(drawing.clone());
    }
    // Fill the window the way bevy_psx fits the picture underneath
    if let Ok(window) = windows.single() {
        let scale = upscale(window.size(), size).extend(1.0);
        if transform.scale != scale {
            transform.scale = scale;
        }
    }
}

/// A key, F11 at first, goes to a window and back, which keeps the size it last had
fn fullscreen(
    keys: Res<ButtonInput<KeyCode>>,
    game: Res<Running>,
    console: Res<Console>,
    mut windows: Query<&mut Window>,
    mut windowed: Local<Option<Vec2>>,
) {
    // (not a letter that somebody is typing, nor one that is being chosen)
    let pressed =
        |&code: &KeyCode| game.0.controls.is(Do::Full, code) && (types_nothing(code) || !console.took(code));
    if game.0.binding.is_none() && keys.get_just_pressed().any(pressed) {
        for mut window in &mut windows {
            if window.mode == WindowMode::Windowed {
                *windowed = Some(window.size());
                window.mode = WindowMode::BorderlessFullscreen(MonitorSelection::Current);
            } else {
                let size = windowed.unwrap_or(WINDOW.as_vec2());
                window.mode = WindowMode::Windowed;
                window.resolution.set(size.x, size.y);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::audio::Decodable;

    #[test]
    fn picture_takes_the_shape_of_the_window() {
        assert_eq!(resolution_for(960.0, 720.0), UVec2::new(320, 240));
        assert_eq!(resolution_for(1920.0, 1080.0), UVec2::new(427, 240));
        assert_eq!(resolution_for(600.0, 900.0), UVec2::new(320, 480));
        assert_eq!(resolution_for(5000.0, 10.0), UVec2::new(960, 240));
        // and fills it to the edges
        let window = Vec2::new(1920.0, 1080.0);
        let shown = upscale(window, UVec2::new(427, 240)) * Vec2::new(427.0, 240.0);
        assert!((shown - window).abs().max_element() < 0.01);
    }

    #[test]
    fn quit_closes_the_game() {
        let mut app = App::new();
        let mut game = Game::new(data::GameData::shared());
        game.go(State::Menu, 5);
        app.add_message::<AppExit>().insert_resource(Running(game)).add_systems(Update, quit);
        app.update();
        assert!(app.should_exit().is_none());
        let game = &mut app.world_mut().resource_mut::<Running>().0;
        game.state = State::Menu;
        game.tick([0; 2]);
        game.tick([CROSS, 0]);
        app.update();
        assert_eq!(app.should_exit(), Some(AppExit::Success));
    }

    #[test]
    fn a_pressed_key_is_chosen() {
        let mut game = Game::new(data::GameData::shared());
        let (mut keys, mut mouse) =
            (ButtonInput::<KeyCode>::default(), ButtonInput::<MouseButton>::default());
        let mut console = Console::default();
        game.state = State::Options;
        let press = |game: &mut Game, button: u32| {
            game.tick([button, 0]);
            game.tick([0; 2]);
        };
        (0..4).for_each(|_| press(&mut game, DOWN));
        press(&mut game, CROSS);
        assert!(game.state == State::Controls);
        // the third key to jump
        (0..4).for_each(|_| press(&mut game, DOWN));
        press(&mut game, RIGHT);
        press(&mut game, RIGHT);
        press(&mut game, CROSS);
        assert_eq!(game.binding, Some((Do::Jump as usize, 2)));
        choose_key(&mut game, &keys, &mouse, &mut console);
        assert!(game.binding.is_some(), "nothing has been pressed yet");
        keys.press(KeyCode::KeyJ);
        choose_key(&mut game, &keys, &mouse, &mut console);
        assert!(game.binding.is_none() && game.state == State::Controls);
        let typed = |game: &Game, keys: &_, mouse: &_, console: &_| {
            keyboard(keys, mouse, console, &game.controls, false, &[], true)
        };
        // it does nothing until it is let go, and then it jumps
        assert_eq!(typed(&game, &keys, &mouse, &console).0, 0);
        console = Console::default();
        assert_eq!(typed(&game, &keys, &mouse, &console), (JUMP, JUMP));
        // a button of the mouse, Esc to leave it, and Delete for none
        keys = default();
        game.binding = Some((Do::Jump as usize, 1));
        mouse.press(MouseButton::Middle);
        choose_key(&mut game, &keys, &mouse, &mut console);
        assert_eq!(typed(&game, &keys, &mouse, &console), (0, JUMP));
        for (code, left) in [(KeyCode::Escape, JUMP), (KeyCode::Delete, 0)] {
            (keys, mouse) = default();
            game.binding = Some((Do::Jump as usize, 1));
            keys.press(code);
            choose_key(&mut game, &keys, &mouse, &mut console);
            assert!(game.binding.is_none());
            assert_eq!(game.controls.buttons(Input::Mouse(MouseButton::Middle), false), left);
        }
    }

    #[test]
    fn the_stick_is_a_d_pad() {
        let tilt = |x: f32, y: f32| {
            let mut pad = Gamepad::default();
            pad.analog_mut().set(GamepadAxis::LeftStickX, x);
            pad.analog_mut().set(GamepadAxis::LeftStickY, y);
            stick(&pad)
        };
        assert_eq!(tilt(0.2, -0.3), 0);
        assert_eq!(tilt(0.1, 0.9), UP);
        assert_eq!(tilt(-0.8, 0.2), LEFT);
        assert_eq!(tilt(0.7, -0.7), RIGHT | DOWN | BACKWARD);
        // (on the motocross bike the D-pad does wheelies too)
        let mut pad = Gamepad::default();
        pad.digital_mut().press(GamepadButton::DPadDown);
        assert_eq!(gamepad(&pad).0, DOWN | BACKWARD);
    }

    #[test]
    fn sounds_decode() {
        for name in ["shot.wav", "hurt.wav", "boom.wav", "crash.wav", "engine.wav", "nuke.wav"] {
            let bytes = std::fs::read(crate::load::asset_dir().join("sounds").join(name)).unwrap();
            let source = AudioSource { bytes: bytes.into() };
            assert!(source.decoder().count() > 2000, "{name}");
        }
    }
}
