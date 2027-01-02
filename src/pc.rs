//! The PC in the world: its screen, with "Windows XD" and a browser on it, the mouse
//! and keyboard of whoever sits at it, and its sound. Each computer that plays has
//! a browser of its own for it (see browser.rs).

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::RenderLayers,
    clipboard::{Clipboard, ClipboardRead},
    image::ImageSampler,
    input::{
        keyboard::{Key, KeyboardInput},
        mouse::{MouseScrollUnit, MouseWheel},
        ButtonState,
    },
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use bevy_psx::prelude::*;

use crate::browser::{self, address_of, Browser, Page, Shape, PAGE};
use crate::console::{Console, Line};
use crate::controls::{types_nothing, Do};
use crate::data::{CarPart, GameData, Texture};
use crate::desk::{MAX_DESKS, TABLE};
use crate::game::{Game, State, ZOOM};
use crate::hud::Canvas;
use crate::pads::Pads;
use crate::scene::{self, is_split, material, WORLD};
use crate::sound::heard;
use crate::story::{Phase, Story};
use crate::Running;

/// Over the page: the window's title, and the buttons and address under it
const BAR: i32 = 68;
const WIDE: i32 = PAGE[0] as i32;
const HIGH: i32 = PAGE[1] as i32 + BAR;
/// The screen in the world is this many times smaller
const LESS: i32 = 4;

/// Seconds the PC takes to start, the first time
const LOGO: f32 = 5.5;
const WELCOME: f32 = 7.5;
/// How many metres away its sound is half as loud, and is gone
const REACH: f32 = 14.0;
const SILENT: f32 = 90.0;
/// and from how far one may look at the screen
const WATCHED: f32 = 14.0;
/// Pixels a second, with the stick all the way over
const STICK_MOUSE: f32 = 900.0;
const STICK_WHEEL: f32 = 2200.0;
const MOST_TYPED: usize = 2000;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    Close,
    Back,
    Forward,
    Reload,
    Home,
    Address,
    Go,
}

const PLACES: [(Place, [i32; 4]); 7] = [
    (Place::Close, [996, 3, 23, 22]),
    (Place::Back, [6, 33, 36, 30]),
    (Place::Forward, [46, 33, 36, 30]),
    (Place::Reload, [86, 33, 36, 30]),
    (Place::Home, [126, 33, 36, 30]),
    (Place::Address, [170, 33, 800, 30]),
    (Place::Go, [976, 33, 42, 30]),
];

/// What the screen shows, to draw it again only when that changes
#[derive(Clone, PartialEq, Default, Debug)]
struct Look {
    /// tenths of a second since it was turned on, until it has started
    boot: i32,
    page: Page,
    typed: Option<(String, usize, bool)>,
    /// how many dots there are, while it connects to where the notes said
    redroom: Option<i32>,
    hover: Option<Place>,
    dots: i32,
}

#[derive(Resource, Default)]
pub struct Pc {
    browser: Option<Browser>,
    on: bool,
    /// it has started once, and does not show how again
    booted: bool,
    /// seconds since it was turned on
    time: f32,
    /// what is typed in the address bar, and whether the next letter replaces it all
    address: Option<Line>,
    all: bool,
    /// the arrow, on the whole screen
    cursor: Vec2,
    window_cursor: Option<Vec2>,
    /// pressed on the page, and not let go yet
    dragging: bool,
    clicked: (f32, Vec2, u32),
    asked: f32,
    told: f32,
    shown_small: f32,
    /// the keys that are down for the page
    keys: Vec<KeyCode>,
    /// whoever sits at it wants to leave: the view they see the world in
    pub leave: Option<usize>,
    /// somebody here sits at it, and has the mouse
    pub used: bool,
    /// what the notes say, while the PC waits for that, and whether it was typed
    secret: Option<Story>,
    found: bool,
    pixels: Vec<u8>,
    look: Option<Look>,
    fresh: bool,
    small: Handle<Image>,
    glass: Handle<PsxMaterial>,
    large: Handle<Image>,
}

/// The screen as whoever sits at it sees it, as sharp as the window is
#[derive(Component)]
pub struct Sharp;

/// Who here sits at the PC: the view they have, and which player that is
fn user(game: &Game) -> Option<(usize, usize)> {
    if game.state != State::Play {
        return None;
    }
    let views = if is_split(game) { 2 } else { 1 };
    (0..views).map(|view| (view, game.viewer(view))).find(|&(_, i)| game.players[i].using)
}

/// How the screen is seen from right in front of it, in a view of some size in the
/// game's pixels: how many metres away from it, and how big it is then
pub fn close_up(data: &GameData, view: Vec2, focal: f32) -> (f32, Vec2) {
    let [a, b, _, d] = data.pc.screen;
    let glass = Vec2::new(a.distance(b), a.distance(d));
    let scale = (view * Vec2::new(0.94, 0.92) / glass).min_element();
    (focal / scale, glass * scale)
}

/// Where the camera goes for that
pub fn in_front(game: &Game, desk: usize, view: Vec2, focal: f32) -> Transform {
    let data = &game.data;
    let Some((middle, out)) = game.desks.get(desk).map(|desk| desk.screen(&data.pc)) else {
        return default();
    };
    let (away, _) = close_up(data, view, focal);
    Transform::from_translation(middle + out * away).looking_to(-out, Vec3::Y)
}

/// Where the screen is in the window then: its middle, from the window's, with y
/// down, and its size
fn in_window(game: &Game, render: UVec2, window: Vec2, view: usize) -> (Vec2, Vec2) {
    let (size, split) = (render.as_vec2(), is_split(game));
    let high = if split { size.y / 2.0 } else { size.y };
    let (_, seen) = close_up(&game.data, Vec2::new(size.x, high), scene::focal(split));
    let middle = if split { (view as f32 - 0.5) * high } else { 0.0 };
    let scale = crate::upscale(window, render);
    (Vec2::new(0.0, middle) * scale, seen * scale)
}

fn blank(width: i32, height: i32) -> Image {
    let mut image = Image::new_fill(
        Extent3d { width: width as u32, height: height as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        &[6, 7, 9, 255],
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::linear();
    image
}

/// One of the PCs, and the table that comes with those that were put there
#[derive(Component)]
pub struct DeskView(usize);
#[derive(Component)]
pub struct DeskTable(usize);

/// Put every PC where it is
pub fn place(
    game: Res<Running>,
    mut desks: Query<(&DeskView, &mut Transform, &mut Visibility), Without<DeskTable>>,
    mut tables: Query<(&DeskTable, &mut Visibility)>,
) {
    let game = &game.0;
    for (view, mut transform, mut visibility) in &mut desks {
        let desk = game.desks.get(view.0).filter(|_| game.state == State::Play);
        visibility.set_if_neq(if desk.is_some() { Visibility::Inherited } else { Visibility::Hidden });
        if let Some(desk) = desk {
            transform.set_if_neq(desk.moved(&game.data.pc));
        }
    }
    for (view, mut visibility) in &mut tables {
        let own = game.desks.get(view.0).is_some_and(|desk| desk.own);
        visibility.set_if_neq(if own { Visibility::Inherited } else { Visibility::Hidden });
    }
}

/// Planks
fn wood() -> Texture {
    let mut rgba = Vec::new();
    for y in 0..32u32 {
        for x in 0..32u32 {
            let grain = (x * 7 + y * 131 + (x / 5) * (y * 3 + 11)) % 13;
            let gap = if y % 8 == 0 { 0.55 } else { 1.0 };
            let light = gap * (0.8 + grain as f32 * 0.02 + ((y / 8) * 5 % 3) as f32 * 0.06);
            rgba.extend([104.0, 70.0, 42.0].map(|c: f32| (c * light) as u8 & 0xf8));
            rgba.push(255);
        }
    }
    Texture { size: 32, rgba }
}

/// A table around the middle of its top
fn table_mesh() -> Mesh {
    let board =
        Cuboid::new(TABLE.x * 2.0, 0.045, TABLE.z * 2.0).mesh().build().translated_by(Vec3::Y * -0.0225);
    let mut mesh = board;
    for (x, z) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let at = Vec3::new(x * (TABLE.x - 0.05), -TABLE.y / 2.0 - 0.02, z * (TABLE.z - 0.05));
        let leg = Cuboid::new(0.055, TABLE.y - 0.04, 0.055).mesh().build().translated_by(at);
        mesh.merge(&leg).expect("the same kind of mesh");
    }
    mesh
}

pub fn part_mesh(part: &CarPart) -> Mesh {
    let indices = part.tris.iter().flatten().map(|&i| i as u32).collect();
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, part.pos.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, part.uv.clone())
        .with_inserted_indices(Indices::U32(indices));
    mesh.compute_smooth_normals();
    mesh
}

pub fn setup(
    mut commands: Commands,
    game: Res<Running>,
    settings: Res<PsxSettings>,
    mut pc: ResMut<Pc>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<PsxMaterial>>,
) {
    let model = &game.0.data.pc;
    let looks: Vec<_> = model
        .textures
        .iter()
        .map(|t| {
            let texture = images.add(scene::image(t, bevy::image::ImageSamplerDescriptor::nearest()));
            materials.add(material(&settings, texture, false, true))
        })
        .collect();
    let glass = CarPart {
        pos: model.screen.to_vec(),
        uv: vec![Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y],
        tris: vec![[0, 2, 1], [0, 3, 2]],
        tex: 0,
    };
    pc.small = images.add(blank(WIDE / LESS, HIGH / LESS));
    pc.large = images.add(blank(WIDE, HIGH));
    pc.glass = materials.add(material(&settings, pc.small.clone(), false, true));
    pc.pixels = [6, 7, 9, 255].repeat((WIDE * HIGH) as usize);
    pc.cursor = Vec2::new(WIDE as f32, HIGH as f32) / 2.0;
    let mut pieces: Vec<_> =
        model.parts.iter().map(|part| (meshes.add(part_mesh(part)), looks[part.tex].clone())).collect();
    pieces.push((meshes.add(part_mesh(&glass)), pc.glass.clone()));
    let wood = images.add(scene::image(&wood(), bevy::image::ImageSamplerDescriptor::nearest()));
    let wood = materials.add(material(&settings, wood, false, true));
    let table = meshes.add(table_mesh());
    let stands = Transform::from_translation(model.table).with_rotation(Quat::from_rotation_y(model.turn));
    for i in 0..MAX_DESKS {
        commands.spawn((DeskView(i), Transform::default(), Visibility::Hidden)).with_children(|desk| {
            for (mesh, look) in &pieces {
                desk.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(look.clone()), RenderLayers::layer(WORLD)));
            }
            desk.spawn((
                DeskTable(i),
                Mesh3d(table.clone()),
                MeshMaterial3d(wood.clone()),
                stands,
                Visibility::Hidden,
                RenderLayers::layer(WORLD),
            ));
        });
    }
    // between the world and what is written over it
    commands.spawn((
        Sprite::from_image(pc.large.clone()),
        Transform::from_xyz(0.0, 0.0, 0.5),
        Visibility::Hidden,
        Sharp,
    ));
}

/// Where on the page a place on the screen is
fn on_page(at: Vec2) -> [f32; 2] {
    [at.x, (at.y - BAR as f32).max(0.0)]
}

fn place_at(at: Vec2) -> Option<Place> {
    let inside = |r: &[i32; 4]| {
        let at = at.as_ivec2();
        at.x >= r[0] && at.x < r[0] + r[2] && at.y >= r[1] && at.y < r[1] + r[3]
    };
    PLACES.iter().find(|(_, r)| inside(r)).map(|p| p.0)
}

/// The number Windows has for a key, which pages get
fn number_of(name: &str) -> u32 {
    let last = || name.as_bytes()[name.len() - 1] as u32;
    match name {
        _ if name.len() == 4 && name.starts_with("Key") => last(),
        _ if name.len() == 6 && name.starts_with("Digit") => last(),
        _ if name.len() == 7 && name.starts_with("Numpad") && name.as_bytes()[6].is_ascii_digit() => {
            last() + 48
        }
        _ if name.starts_with('F') && name[1..].parse::<u32>().is_ok() => {
            111 + name[1..].parse::<u32>().unwrap()
        }
        "Backspace" => 8,
        "Tab" => 9,
        "Enter" | "NumpadEnter" => 13,
        "ShiftLeft" | "ShiftRight" => 16,
        "ControlLeft" | "ControlRight" => 17,
        "AltLeft" | "AltRight" => 18,
        "CapsLock" => 20,
        "Space" => 32,
        "PageUp" => 33,
        "PageDown" => 34,
        "End" => 35,
        "Home" => 36,
        "ArrowLeft" => 37,
        "ArrowUp" => 38,
        "ArrowRight" => 39,
        "ArrowDown" => 40,
        "Insert" => 45,
        "Delete" => 46,
        "NumpadMultiply" => 106,
        "NumpadAdd" => 107,
        "NumpadSubtract" => 109,
        "NumpadDecimal" => 110,
        "NumpadDivide" => 111,
        "Semicolon" => 186,
        "Equal" => 187,
        "Comma" => 188,
        "Minus" => 189,
        "Period" => 190,
        "Slash" => 191,
        "Backquote" => 192,
        "BracketLeft" => 219,
        "Backslash" => 220,
        "BracketRight" => 221,
        "Quote" => 222,
        _ => 0,
    }
}

fn name_of(key: &Key) -> String {
    match key {
        Key::Character(letter) => letter.to_string(),
        Key::Space => " ".into(),
        Key::Dead(_) => "Dead".into(),
        Key::Unidentified(_) => "Unidentified".into(),
        other => format!("{other:?}"),
    }
}

impl Pc {
    fn turn_on(&mut self) {
        self.on = true;
        self.time = if self.booted { WELCOME } else { 0.0 };
        self.browser = Some(Browser::open(browser::HOME));
    }

    /// Whether the browser is on the screen, and can be used
    fn running(&self) -> bool {
        self.on && self.time >= WELCOME
    }

    fn page(&self) -> Page {
        self.browser.as_ref().map(Browser::page).unwrap_or_default()
    }

    fn go(&mut self, address: &str) {
        self.address = None;
        if let Some(browser) = &self.browser {
            browser.go(address);
        }
    }

    fn open_address(&mut self) {
        let url = self.page().url;
        self.address = Some(Line::new(if url == "about:blank" { "" } else { &url }));
        self.all = true;
    }

    /// The left button, or the gamepad's, goes down
    fn press(&mut self, view: usize) {
        let Some(place) = place_at(self.cursor) else {
            self.address = None;
            if self.cursor.y >= BAR as f32 {
                let (time, at, count) = self.clicked;
                let again = self.time - time < 0.45 && at.distance(self.cursor) < 5.0;
                let count = if again { count % 3 + 1 } else { 1 };
                self.clicked = (self.time, self.cursor, count);
                self.dragging = true;
                if let Some(browser) = &self.browser {
                    browser.mouse("mousePressed", on_page(self.cursor), "left", 1, count);
                }
            }
            return;
        };
        if place != Place::Address && place != Place::Go {
            self.address = None;
        }
        let page = self.page();
        match place {
            Place::Close => self.leave = Some(view),
            // (after it has stopped or was not found, this tries again)
            Place::Reload if page.problem.is_some() => self.browser = Some(Browser::open(browser::HOME)),
            Place::Address => match &mut self.address {
                Some(line) => {
                    self.all = false;
                    let first = first_shown(line);
                    let letter = (self.cursor.x as i32 - ADDRESS_TEXT).max(0) / 12;
                    line.cursor = (first + letter as usize).min(line.text.chars().count());
                }
                None => self.open_address(),
            },
            Place::Go => self.enter(),
            Place::Home => self.go(browser::HOME),
            Place::Back | Place::Forward | Place::Reload => {
                let Some(browser) = &self.browser else { return };
                match place {
                    Place::Back => browser.back(),
                    Place::Forward => browser.forward(),
                    _ if page.loading => browser.stop_loading(),
                    _ => browser.reload(),
                }
            }
        }
    }

    fn release(&mut self) {
        if std::mem::take(&mut self.dragging) {
            if let Some(browser) = &self.browser {
                browser.mouse("mouseReleased", on_page(self.cursor), "left", 0, self.clicked.2);
            }
        }
    }

    /// To what is in the address bar
    fn enter(&mut self) {
        let typed = self.address.as_ref().map(|line| line.text.trim().to_string());
        if let (Some(typed), Some(story)) = (&typed, &self.secret) {
            if story.is_address(typed) {
                // (nobody else is to hear of it)
                (self.address, self.found) = (None, true);
                return;
            }
        }
        if let Some(address) = self.address.take().and_then(|line| address_of(&line.text)) {
            self.go(&address);
        }
    }

    /// Words from the clipboard
    fn paste(&mut self, text: &str) {
        if let Some(line) = &mut self.address {
            if std::mem::take(&mut self.all) {
                *line = Line::default();
            }
            line.insert(text.lines().next().unwrap_or_default(), MOST_TYPED, |c| !c.is_control());
        } else if let Some(browser) = &self.browser {
            browser.insert(text);
        }
    }

    /// A key goes down or up. Whether something is to be pasted
    fn key(&mut self, event: &KeyboardInput, held: u32, clipboard: Option<&mut Clipboard>) -> bool {
        let down = event.state == ButtonState::Pressed;
        let code = event.key_code;
        let known = self.keys.contains(&code);
        // (one that was down before they sat down, or its end, is not for here)
        if !known && (!down || event.repeat) || matches!(code, KeyCode::Escape | KeyCode::F11 | KeyCode::F12)
        {
            return false;
        }
        self.keys.retain(|&k| k != code);
        if down {
            self.keys.push(code);
        }
        let ctrl = held & browser::CTRL != 0;
        // (by what it means, too, as keys can be swapped)
        let enter = matches!(code, KeyCode::Enter | KeyCode::NumpadEnter) || event.logical_key == Key::Enter;
        if down && ctrl && code == KeyCode::KeyV {
            return !event.repeat;
        }
        if down && ctrl && code == KeyCode::KeyL {
            self.open_address();
            return false;
        }
        if let Some(line) = &mut self.address {
            if !down {
                return false;
            }
            if enter {
                self.enter();
            } else if ctrl && code == KeyCode::KeyA {
                self.all = true;
            } else if ctrl && matches!(code, KeyCode::KeyC | KeyCode::KeyX) {
                if let Some(clipboard) = clipboard {
                    let _ = clipboard.set_text(line.text.clone());
                }
            } else {
                let typed = event.text.as_deref().is_some_and(|t| t.chars().any(|c| !c.is_control()));
                let erases = matches!(code, KeyCode::Backspace | KeyCode::Delete);
                let moves =
                    matches!(code, KeyCode::ArrowLeft | KeyCode::ArrowRight | KeyCode::Home | KeyCode::End);
                if self.all && (typed && !ctrl || erases) {
                    *line = Line::default();
                }
                if typed || erases || moves {
                    self.all = false;
                }
                line.edit(event, ctrl, MOST_TYPED, |c| !c.is_control());
            }
            return false;
        }
        // With the arrow on the address or its button, Enter is that button as well
        if down && enter && matches!(place_at(self.cursor), Some(Place::Address | Place::Go)) {
            self.go(&self.page().url);
            return false;
        }
        let Some(browser) = &self.browser else { return false };
        if down && ctrl && matches!(code, KeyCode::KeyC | KeyCode::KeyX) {
            browser.ask_selection();
        }
        let name = format!("{code:?}");
        let text = match code {
            KeyCode::Enter | KeyCode::NumpadEnter => "\r",
            _ if ctrl => "",
            _ => event.text.as_deref().filter(|t| !t.chars().any(char::is_control)).unwrap_or_default(),
        };
        browser.key(down, &name_of(&event.logical_key), &name, number_of(&name), text, held);
        false
    }
}

/// The mouse, keyboard and gamepad of whoever sits at it
pub fn input(
    time: Res<Time<Real>>,
    mut game: ResMut<Running>,
    mut pc: ResMut<Pc>,
    mut console: ResMut<Console>,
    pads: Res<Pads>,
    render: Res<PsxRenderSettings>,
    windows: Query<&Window>,
    gamepads: Query<&Gamepad>,
    buttons: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    mut typed: MessageReader<KeyboardInput>,
    mut wheels: MessageReader<MouseWheel>,
    clipboard: Option<ResMut<Clipboard>>,
    mut pasting: Local<Option<ClipboardRead>>,
) {
    let pc = &mut *pc;
    let game = &mut game.0;
    let step = time.delta_secs();
    let mut clipboard = clipboard;
    if let (Some(text), Some(clipboard)) =
        (pc.browser.as_ref().and_then(Browser::selection), clipboard.as_deref_mut())
    {
        let _ = clipboard.set_text(text);
    }

    // Back in the main menu it is off
    if game.state == State::Menu && pc.on {
        pc.on = false;
        pc.look = None;
        // (it takes a moment to close)
        let browser = pc.browser.take();
        std::thread::spawn(move || drop(browser));
    }
    let user = user(game);
    if user.is_some() && !pc.on {
        pc.turn_on();
    }
    if pc.on {
        pc.time += step;
        pc.booted |= pc.time >= WELCOME;
    }
    let at_it = user.filter(|&(_, i)| game.players[i].zoom == ZOOM);
    // (the keyboard and mouse are player 1's)
    pc.used = user.is_some_and(|(view, _)| view == 0) && !console.open;
    console.lend(pc.used, &keys);
    let Some((view, _)) = at_it.filter(|_| pc.running() && !console.open && pads.menu().is_none()) else {
        pc.release();
        for code in std::mem::take(&mut pc.keys) {
            let name = format!("{code:?}");
            if let Some(browser) = &pc.browser {
                browser.key(false, "", &name, number_of(&name), "", 0);
            }
        }
        typed.clear();
        wheels.clear();
        if user.is_none() {
            pc.address = None;
        }
        return;
    };

    pc.secret = (game.story.phase == Phase::Typing).then(|| game.story.clone());
    let before = pc.cursor;
    let (mut across, mut down) = (0.0, 0.0);
    let (mut press, mut release) = (false, false);
    if view == 0 {
        if let Ok(window) = windows.single() {
            let (middle, size) = in_window(game, render.render_resolution, window.size(), view);
            let at = window.cursor_position();
            if let Some(at) = at.filter(|_| at != pc.window_cursor) {
                let on = (at - window.size() / 2.0 - middle) / size + 0.5;
                pc.cursor = on * Vec2::new(WIDE as f32, HIGH as f32);
            }
            pc.window_cursor = at;
        }
        press = buttons.just_pressed(MouseButton::Left);
        release = buttons.just_released(MouseButton::Left);
        if let Some(browser) = &pc.browser {
            if buttons.just_pressed(MouseButton::Back) {
                browser.back();
            }
            if buttons.just_pressed(MouseButton::Forward) {
                browser.forward();
            }
        }
        for wheel in wheels.read() {
            let scale = if wheel.unit == MouseScrollUnit::Line { 100.0 } else { 1.0 };
            across -= wheel.x * scale;
            down -= wheel.y * scale;
        }
        let mut held = 0;
        for (codes, bit) in [
            ([KeyCode::ShiftLeft, KeyCode::ShiftRight], browser::SHIFT),
            ([KeyCode::ControlLeft, KeyCode::ControlRight], browser::CTRL),
            // (the right one makes letters, in many languages)
            ([KeyCode::AltLeft, KeyCode::AltLeft], browser::ALT),
        ] {
            if keys.any_pressed(codes) {
                held |= bit;
            }
        }
        // (those of the console and the window are not for the browser, if they type nothing)
        let controls = &game.controls;
        let ours = |code: KeyCode| {
            types_nothing(code) && (controls.is(Do::Console, code) || controls.is(Do::Full, code))
        };
        for event in typed.read().filter(|event| !ours(event.key_code)) {
            if pc.key(event, held, clipboard.as_deref_mut()) {
                *pasting = clipboard.as_deref_mut().map(|c| c.fetch_text());
            }
        }
        if let Some(result) = pasting.as_mut().and_then(|read| read.poll_result()) {
            *pasting = None;
            match result {
                Ok(text) => pc.paste(&text),
                Err(error) => warn!("nothing to paste: {error}"),
            }
        }
    } else {
        typed.clear();
        wheels.clear();
    }
    if let Some(pad) = pads.of_player(view).and_then(|id| gamepads.get(id).ok()) {
        let (left, right) = (pad.left_stick(), pad.right_stick());
        if left.length() > 0.12 {
            pc.cursor += left * left.length() * Vec2::new(1.0, -1.0) * STICK_MOUSE * step;
        }
        if right.length() > 0.2 {
            across += right.x * STICK_WHEEL * step;
            down -= right.y * STICK_WHEEL * step;
        }
        press |= pad.just_pressed(GamepadButton::South);
        release |= pad.just_released(GamepadButton::South);
        if let Some(browser) = &pc.browser {
            if pad.just_pressed(GamepadButton::LeftTrigger) {
                browser.back();
            }
            if pad.just_pressed(GamepadButton::RightTrigger) {
                browser.forward();
            }
        }
    }
    pc.cursor = pc.cursor.clamp(Vec2::ZERO, Vec2::new(WIDE as f32, HIGH as f32) - 1.0);

    let on = pc.cursor.y >= BAR as f32;
    let moved = pc.cursor != before;
    if let Some(browser) = &pc.browser {
        if moved && (on || pc.dragging) {
            let (button, held) = if pc.dragging { ("left", 1) } else { ("none", 0) };
            browser.mouse("mouseMoved", on_page(pc.cursor), button, held, 0);
        }
        if on && (across != 0.0 || down != 0.0) {
            browser.wheel(on_page(pc.cursor), across, down);
        }
        // (what is under it also changes by itself)
        if on && pc.time - pc.asked > if moved { 0.06 } else { 0.4 } {
            pc.asked = pc.time;
            browser.ask_cursor(on_page(pc.cursor));
        }
    }
    if press {
        pc.press(view);
    }
    if std::mem::take(&mut pc.found) {
        let address = game.story.address();
        if game.is_guest() {
            game.orders.push((view, format!("redroom {address}")));
        } else {
            game.story.connect(&address);
        }
    }
    if release {
        pc.release();
    }
}

/// Show what is on the screen, and let it be heard from where it is
pub fn show(
    game: Res<Running>,
    mut pc: ResMut<Pc>,
    render: Res<PsxRenderSettings>,
    windows: Query<&Window>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<PsxMaterial>>,
    mut sharp: Query<(&mut Transform, &mut Sprite, &mut Visibility), With<Sharp>>,
) {
    let pc = &mut *pc;
    let game = &game.0;
    let Ok((mut transform, mut sprite, mut visible)) = sharp.single_mut() else { return };
    let user = user(game);
    let at_it = user.filter(|&(_, i)| game.players[i].zoom == ZOOM);
    let shown = at_it.is_some() && game.over.is_none();
    let wanted = if shown { Visibility::Visible } else { Visibility::Hidden };
    if *visible != wanted {
        *visible = wanted;
    }
    if let (Some((view, _)), Ok(window)) = (at_it, windows.single()) {
        let (middle, size) = in_window(game, render.render_resolution, window.size(), view);
        transform.translation = Vec3::new(middle.x, -middle.y, 0.5);
        sprite.custom_size = Some(size);
    }

    // (all of them show the same, and the nearest is heard)
    let (mut away, mut middle) = (f32::MAX, Vec3::ZERO);
    for view in 0..if is_split(game) { 2 } else { 1 } {
        let p = &game.players[game.viewer(view)];
        let eye = crate::car::in_metres(p.cam_x, p.cam_y, p.cam_z);
        for desk in &game.desks {
            let screen = desk.screen(&game.data.pc).0;
            if eye.distance(screen) < away {
                (away, middle) = (eye.distance(screen), screen);
            }
        }
    }
    let in_world = game.state == State::Play;
    let running = pc.running();
    let redroom = running && game.story.phase == Phase::Connected;
    let was = pc.look.as_ref().is_some_and(|look| look.redroom.is_some());
    if let (true, Some(browser)) = (redroom != was, &pc.browser) {
        // (what was there before is to be quiet, and starts again after)
        browser.go(if redroom { "about:blank" } else { browser::HOME });
    }
    if let Some(browser) = &pc.browser {
        browser.watch(in_world && running && away < WATCHED);
        if pc.time - pc.told > 0.05 {
            pc.told = pc.time;
            // from all around when one sits at it, and from its place otherwise
            let near = user.map_or(0.0, |(_, i)| game.players[i].zoom as f32 / ZOOM as f32);
            let (way, loud) = heard(game, middle, REACH);
            let whole = (game.volume as f32 / 10.0).powi(2);
            let on = (in_world && running) as i32 as f32;
            let far = loud * (1.0 - away / SILENT).clamp(0.0, 1.0) * (1.0 - near);
            browser.hear(near * whole * on, far * on, way.translation.into());
        }
    }

    if !pc.on {
        if pc.look.is_none() {
            return;
        }
        // (turned off: dark again)
    }
    let page = pc.page();
    let waits = page.loading || !page.ready;
    let look = Look {
        boot: if running { -1 } else { (pc.time * 20.0) as i32 },
        typed: pc.address.as_ref().map(|line| (line.text.clone(), line.cursor, pc.all)),
        hover: place_at(pc.cursor).filter(|_| at_it.is_some()),
        dots: if waits { (pc.time * 3.0) as i32 % 4 } else { 0 },
        redroom: redroom.then_some((pc.time * 2.0) as i32 % 4),
        page: if redroom {
            Page { url: game.story.address(), title: "REDROOM".into(), ready: true, ..page }
        } else {
            page
        },
    };
    let fresh = pc.browser.as_ref().and_then(Browser::picture).filter(|_| running);
    let changed = pc.look.as_ref() != Some(&look) || fresh.is_some();
    if changed {
        let mut c = Canvas::on(&mut pc.pixels, WIDE, HIGH);
        if !running {
            boot(&mut c, pc.time);
        } else {
            if pc.look.as_ref().is_none_or(|l| l.boot >= 0) || !look.page.ready || was && !redroom {
                starting(&mut c, &look);
            }
            bar(&mut c, &look);
            if let Some(dots) = look.redroom {
                connecting(&mut c, dots);
            } else if let Some(picture) = fresh {
                c.picture(0, BAR, &picture);
            }
        }
        pc.look = Some(look);
        pc.fresh = true;
    }

    if shown && (changed || running) {
        if let Some(mut image) = images.get_mut(&pc.large) {
            if let Some(data) = image.data.as_mut() {
                data.copy_from_slice(&pc.pixels);
                if running {
                    let shape = match place_at(pc.cursor) {
                        Some(Place::Address) => Shape::Text,
                        None if pc.cursor.y >= BAR as f32 => pc.page().cursor,
                        _ => Shape::Arrow,
                    };
                    draw_cursor(&mut Canvas::on(data, WIDE, HIGH), pc.cursor.as_ivec2(), shape);
                }
            }
        }
    } else if !shown && pc.fresh && (pc.time - pc.shown_small).abs() > 0.08 && in_world {
        pc.fresh = false;
        pc.shown_small = pc.time;
        if let Some(mut image) = images.get_mut(&pc.small) {
            if let Some(data) = image.data.as_mut() {
                shrink(&pc.pixels, data);
            }
        }
        // (or it would go on showing the old picture)
        let _ = materials.get_mut(&pc.glass).map(|mut m| m.base.emissive = LinearRgba::WHITE);
    }
}

/// The browser must not outlive the game
pub fn close(mut exits: MessageReader<AppExit>, mut pc: ResMut<Pc>) {
    if exits.read().next().is_some() {
        pc.browser = None;
    }
}

fn shrink(from: &[u8], to: &mut [u8]) {
    let (wide, less) = (WIDE as usize, LESS as usize);
    for (i, out) in to.chunks_exact_mut(4).enumerate() {
        let (x, y) = (i % (wide / less) * less, i / (wide / less) * less);
        for (k, channel) in out.iter_mut().enumerate().take(3) {
            let all = (0..less * less).map(|n| from[((y + n / less) * wide + x + n % less) * 4 + k] as u32);
            *channel = (all.sum::<u32>() / (LESS * LESS) as u32) as u8;
        }
        out[3] = 255;
    }
}

/// "Windows XD" starting
fn boot(c: &mut Canvas, time: f32) {
    if time >= LOGO {
        c.solid(0, 0, WIDE, HIGH, [90, 126, 220]);
        c.solid(0, 0, WIDE, 100, [0, 48, 156]);
        c.solid(0, HIGH - 100, WIDE, 100, [0, 48, 156]);
        c.solid(0, 100, WIDE, 3, [200, 215, 250]);
        c.solid(0, HIGH - 103, WIDE, 3, [235, 150, 60]);
        c.big(WIDE / 2 - 7 * 30 + 4, HIGH / 2 - 30, "welcome", [0, 40, 120], 10);
        c.big(WIDE / 2 - 7 * 30, HIGH / 2 - 34, "welcome", [255; 3], 10);
        return;
    }
    c.solid(0, 0, WIDE, HIGH, [0; 3]);
    if time < 0.5 {
        return;
    }
    // a flag in the wind
    let colours = [[240, 80, 35], [125, 185, 40], [0, 160, 235], [250, 185, 20]];
    for x in 0..180 {
        let wave = ((x as f32 / 28.0 - time * 2.0).sin() * 9.0) as i32 - x / 9;
        let shade = (x as f32 / 28.0 - time * 2.0).cos() * 0.15 + 0.85;
        if (86..94).contains(&x) {
            continue;
        }
        for (row, y) in [(0, 0), (1, 82)] {
            let colour = colours[row * 2 + (x > 90) as usize].map(|k: i32| (k as f32 * shade) as u8);
            c.solid(WIDE / 2 - 90 + x, 190 + y + wave, 1, 74, colour);
        }
    }
    c.big(WIDE / 2 - 7 * 36 - 50, 420, "Windows", [255; 3], 12);
    c.big(WIDE / 2 + 7 * 36 - 40, 404, "XD", [245, 110, 30], 8);
    // and blocks that go past
    let (left, top) = (WIDE / 2 - 130, 620);
    for (grow, grey) in [(3, 120), (1, 0)] {
        c.solid(left - grow, top - grow, 260 + 2 * grow, 22 + 2 * grow, [grey; 3]);
    }
    let first = (time * 190.0) as i32 % 330 - 60;
    for i in 0..3 {
        let x = first + i * 18;
        let (from, to) = (x.max(0), (x + 14).min(260));
        if from < to {
            c.solid(left + from, top + 2, to - from, 18, [45, 90, 210]);
            c.solid(left + from, top + 5, to - from, 5, [140, 175, 255]);
        }
    }
    c.big(40, HIGH - 50, "Copyleft (c) Macrohard", [150; 3], 2);
}

/// Before there is a page
fn starting(c: &mut Canvas, look: &Look) {
    c.solid(0, BAR, WIDE, HIGH - BAR, [255; 3]);
    let text = match &look.page.problem {
        Some(problem) => problem.clone(),
        None => format!("Starting{}", ".".repeat(look.dots as usize)),
    };
    let x = (WIDE / 2 - text.len() as i32 * 9).max(20);
    c.big(x, HIGH / 2, &text, [60, 60, 70], 3);
}

/// Where the address from the notes leads
fn connecting(c: &mut Canvas, dots: i32) {
    const TEXT: &str = "CONNECTING TO REDROOM";
    c.solid(0, BAR, WIDE, HIGH - BAR, [0; 3]);
    let wide = (TEXT.len() as i32 + 3) * 6 * 6;
    let text = format!("{TEXT}{}", ".".repeat(dots as usize));
    c.big((WIDE - wide) / 2, BAR + (HIGH - BAR) / 2 - 21, &text, [225, 10, 10], 6);
}

const ADDRESS_TEXT: i32 = 180;
const ADDRESS_ROOM: usize = 64;

/// The first letter that fits, with the one being typed on the right
fn first_shown(line: &Line) -> usize {
    line.cursor.saturating_sub(ADDRESS_ROOM)
}

/// The window's title, its buttons and the address
fn bar(c: &mut Canvas, look: &Look) {
    for y in 0..28 {
        let light = 1.0 - (y as f32 / 27.0 - 0.15).abs() * 0.45;
        c.solid(0, y, WIDE, 1, [(10.0 * light) as u8, (95.0 * light) as u8, (235.0 * light) as u8]);
    }
    let page = &look.page;
    let title = if page.title.is_empty() { "Internet Exploder" } else { &page.title };
    let title: String = title.chars().take(64).collect();
    c.big(11, 9, &title, [0, 30, 100], 2);
    c.big(10, 7, &title, [255; 3], 2);
    c.big(850, 7, "ESC: LEAVE", [190, 215, 255], 2);

    c.solid(0, 28, WIDE, BAR - 28, [236, 233, 216]);
    c.solid(0, BAR - 1, WIDE, 1, [150, 148, 136]);
    for (place, [x, y, w, h]) in PLACES {
        let able = match place {
            Place::Back => page.back.is_some(),
            Place::Forward => page.forward.is_some(),
            _ => true,
        };
        let lit = able && look.hover == Some(place);
        if place == Place::Close {
            c.solid(x, y, w, h, [255; 3]);
            c.solid(x + 1, y + 1, w - 2, h - 2, if lit { [255, 110, 80] } else { [220, 65, 35] });
            c.big(x + 7, y + 4, "x", [255; 3], 2);
            continue;
        }
        if place == Place::Address {
            c.solid(x, y, w, h, [120, 150, 190]);
            c.solid(x + 1, y + 1, w - 2, h - 2, [255; 3]);
            let plain = (page.url.clone(), 0, false);
            let (text, at, all) = look.typed.as_ref().unwrap_or(&plain);
            let first = at.saturating_sub(ADDRESS_ROOM);
            let seen: String = text.chars().skip(first).take(ADDRESS_ROOM + 1).collect();
            let typing = look.typed.is_some();
            if typing && *all && !seen.is_empty() {
                c.solid(ADDRESS_TEXT - 2, y + 4, seen.chars().count() as i32 * 12 + 2, 22, [49, 106, 197]);
            }
            let ink = if typing && *all { [255; 3] } else { [20; 3] };
            c.big(ADDRESS_TEXT, y + 8, &seen, ink, 2);
            if text.is_empty() && !typing {
                c.big(ADDRESS_TEXT, y + 8, "Search or type an address", [150; 3], 2);
            }
            if typing && !all {
                c.solid(ADDRESS_TEXT + (at - first) as i32 * 12 - 2, y + 5, 2, 20, [0; 3]);
            }
            continue;
        }
        if lit {
            c.solid(x, y, w, h, [170, 168, 150]);
            c.solid(x + 1, y + 1, w - 2, h - 2, [252, 251, 244]);
        }
        let green = if able { [50, 150, 45] } else { [190, 188, 175] };
        let (mx, my) = (x + w / 2, y + h / 2);
        match place {
            Place::Back | Place::Forward => {
                let way = if place == Place::Back { 1 } else { -1 };
                for i in 0..10 {
                    c.solid(mx + way * (i - 9), my - i, 2, 2 * i + 1, green);
                }
                c.solid(if way > 0 { mx } else { mx - 9 }, my - 3, 10, 7, green);
            }
            Place::Reload if page.loading && page.problem.is_none() => {
                c.big(x + 11, y + 6, "x", [200, 50, 35], 3);
            }
            Place::Reload => {
                // most of a ring, with an arrow's head at its end
                for (dx, dy) in (-9..=9).flat_map(|dy| (-9..=9).map(move |dx| (dx, dy))) {
                    let far = dx * dx + dy * dy;
                    if (36..=90).contains(&far) && !(dx > 0 && dy < 0 && dx > -dy) {
                        c.solid(mx + dx, my + dy, 1, 1, [50, 150, 45]);
                    }
                }
                for i in 0..6 {
                    c.solid(mx + 2 + i, my - 9 + i, 12 - 2 * i, 1, [50, 150, 45]);
                }
            }
            Place::Home => {
                for i in 0..10 {
                    c.solid(mx - i, my - 11 + i, 2 * i + 1, 1, [190, 70, 40]);
                }
                c.solid(mx - 7, my - 1, 15, 11, [225, 195, 130]);
                c.solid(mx - 2, my + 3, 5, 7, [110, 70, 40]);
            }
            _ => c.big(x + 9, y + 8, "GO", [30, 110, 30], 2),
        }
    }
}

const ARROW: [&str; 19] = [
    "#",
    "##",
    "#.#",
    "#..#",
    "#...#",
    "#....#",
    "#.....#",
    "#......#",
    "#.......#",
    "#........#",
    "#.........#",
    "#......#####",
    "#...#..#",
    "#..##..#",
    "#.#  #..#",
    "##   #..#",
    "#     #..#",
    "      #..#",
    "       ##",
];
const HAND: [&str; 20] = [
    "     ##",
    "    #..#",
    "    #..#",
    "    #..#",
    "    #..###",
    "    #..#..###",
    "    #..#..#..##",
    "    #..#..#..#.#",
    "##  #..#..#..#.#",
    "#.###..........#",
    "#...#..........#",
    " #.............#",
    "  #............#",
    "  #...........#",
    "   #..........#",
    "   #..........#",
    "    #........#",
    "    #........#",
    "    ##########",
    "",
];
const BEAM: [&str; 17] = [
    "### ###", "   #", "   #", "   #", "   #", "   #", "   #", "   #", "   #", "   #", "   #", "   #",
    "   #", "   #", "   #", "   #", "### ###",
];

fn draw_cursor(c: &mut Canvas, at: IVec2, shape: Shape) {
    // (where the tip is)
    let (rows, tip): (&[&str], IVec2) = match shape {
        Shape::Arrow => (&ARROW, IVec2::ZERO),
        Shape::Hand => (&HAND, IVec2::new(5, 0)),
        Shape::Text => (&BEAM, IVec2::new(3, 8)),
    };
    for (y, row) in rows.iter().enumerate() {
        for (x, dot) in row.bytes().enumerate().filter(|d| d.1 != b' ') {
            let colour = if dot == b'#' { [0; 3] } else { [255; 3] };
            let at = at - tip + IVec2::new(x as i32, y as i32);
            c.solid(at.x, at.y, 1, 1, colour);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typing(code: KeyCode, key: Key, text: &str) -> KeyboardInput {
        KeyboardInput {
            key_code: code,
            logical_key: key,
            state: ButtonState::Pressed,
            text: (!text.is_empty()).then(|| text.into()),
            repeat: false,
            window: Entity::PLACEHOLDER,
        }
    }

    #[test]
    fn addresses_are_typed() {
        let mut pc = Pc { cursor: Vec2::new(300.0, 45.0), ..default() };
        pc.press(0);
        assert!(pc.address.is_some() && pc.all);
        for letter in ["a", "ż", "c"] {
            pc.key(&typing(KeyCode::KeyA, Key::Character(letter.into()), letter), 0, None);
        }
        pc.key(&typing(KeyCode::ArrowLeft, Key::ArrowLeft, ""), 0, None);
        pc.key(&typing(KeyCode::Backspace, Key::Backspace, "\u{8}"), 0, None);
        pc.paste("b b\nrest");
        assert_eq!(pc.address.as_ref().unwrap().text, "ab bc");
        // all of it, and then another
        pc.key(&typing(KeyCode::KeyA, Key::Character("a".into()), "a"), browser::CTRL, None);
        pc.key(&typing(KeyCode::KeyX, Key::Character("x".into()), "x"), 0, None);
        assert_eq!(pc.address.as_ref().unwrap().text, "x");
        // Enter is the button next to it, whichever key that is
        for code in [KeyCode::Enter, KeyCode::NumpadEnter, KeyCode::CapsLock] {
            assert!(pc.address.is_some());
            pc.key(&typing(code, Key::Enter, "\r"), 0, None);
            assert!(pc.address.is_none(), "{code:?}");
            pc.press(0);
        }
        // and elsewhere it is left
        pc.cursor = Vec2::new(300.0, 500.0);
        pc.press(0);
        assert!(pc.address.is_none() && pc.dragging);
        pc.release();
        pc.cursor = Vec2::new(1005.0, 10.0);
        pc.press(1);
        assert_eq!(pc.leave, Some(1));
    }

    #[test]
    fn keys_have_their_numbers() {
        for (code, number) in [
            (KeyCode::KeyA, 65),
            (KeyCode::Digit7, 55),
            (KeyCode::Numpad3, 99),
            (KeyCode::F5, 116),
            (KeyCode::Enter, 13),
            (KeyCode::ArrowDown, 40),
            (KeyCode::Fn, 0),
        ] {
            assert_eq!(number_of(&format!("{code:?}")), number, "{code:?}");
        }
        assert_eq!(name_of(&Key::ArrowDown), "ArrowDown");
        assert_eq!(name_of(&Key::Space), " ");
    }

    #[test]
    fn everything_it_shows_can_be_drawn() {
        let mut pixels = vec![0; (WIDE * HIGH * 4) as usize];
        for i in 0..80 {
            boot(&mut Canvas::on(&mut pixels, WIDE, HIGH), i as f32 * 0.1);
        }
        let mut c = Canvas::on(&mut pixels, WIDE, HIGH);
        let typed = Some(("x".repeat(300), 299, false));
        for look in [Look::default(), Look { typed, ..default() }] {
            starting(&mut c, &look);
            bar(&mut c, &look);
        }
        for shape in [Shape::Arrow, Shape::Hand, Shape::Text] {
            draw_cursor(&mut c, IVec2::new(WIDE - 1, HIGH - 1), shape);
            draw_cursor(&mut c, IVec2::ZERO, shape);
        }
        // a page of another size than it should be
        for size in [[10, 10], [2000, 2000]] {
            c.picture(0, BAR, &image::RgbaImage::new(size[0], size[1]));
        }
        let mut small = vec![0; (WIDE / LESS * (HIGH / LESS) * 4) as usize];
        shrink(&pixels, &mut small);
        assert!(small.chunks(4).all(|p| p[3] == 255));
    }
}
