//! The menu under F1, after the one in Garry's Mod: everything that can be spawned, the
//! colours for one's vehicle, what else the cheats do with it, and the maps. All it does
//! is done by the console's commands, which the host's computer carries out.

use std::sync::OnceLock;

use bevy::math::{Quat, UVec2, Vec2, Vec3};

use crate::car::{CAR_NAMES, FOUR_WHEELED};
use crate::console;
use crate::data::{CarPart, GameData, Texture, UNITS};
use crate::game::{Game, BACK, CIRCLE, CROSS, DOWN, ITEMS, L1, LEFT, R1, RIGHT, SELECT, SPAWN};
use crate::game::{ITEM_NAMES, START, UP, USE};
use crate::hud::{Canvas, Touch};
use crate::maps::MAPS;
use crate::paint::COLOURS;
use crate::virus::rainbow;

pub const TABS: [&str; 4] = ["SPAWN", "RESPRAY", "VEHICLE", "MAPS"];
/// What they are called there, and for the "spawn" command
const THINGS: [(&str, &str); 11] = [
    ("RENAULT", CAR_NAMES[0]),
    ("LAMBO", CAR_NAMES[1]),
    ("BMW", CAR_NAMES[2]),
    ("TRUCK", CAR_NAMES[3]),
    ("CROSS", CAR_NAMES[4]),
    ("USP", "usp"),
    ("RPG", "rpg"),
    ("ENEMY", "enemy"),
    ("MONSTER", "monster"),
    ("PC", "pc"),
    ("VIRUS", "skibidi-virus"),
];
/// The kinds of them, each on a page of its own, and how many of those there are
const GROUPS: [(&str, usize); 5] =
    [("CARS", FOUR_WHEELED), ("MOTORCYCLES", 1), ("WEAPONS", ITEM_NAMES.len()), ("NPC", 2), ("OTHERS", 2)];
/// 60ths of a second that an answer can be read
const ANSWER: i32 = 210;
/// Letters that fit next to each other in the menu
const LETTERS: usize = 36;

/// A player's, one for each of the two at a computer
#[derive(Default)]
pub struct SpawnMenu {
    pub open: bool,
    pub tab: usize,
    /// which of GROUPS the first page shows
    pub group: usize,
    pub item: usize,
    /// what came of the last command, whether that is good, and for how long it is shown
    pub answer: Option<(bool, String)>,
    left: i32,
}

impl SpawnMenu {
    pub fn say(&mut self, good: bool, text: String) {
        // (some of what the PC asks the host has no answer)
        if text.is_empty() {
            return;
        }
        (self.answer, self.left) = (Some((good, text)), ANSWER);
    }

    fn go(&mut self, tab: usize) {
        (self.tab, self.item, self.answer) = (tab, 0, None);
    }

    fn show(&mut self, group: usize) {
        (self.group, self.item, self.answer) = (group, 0, None);
    }

    /// Which of THINGS is at a place of the group that is shown
    fn thing(&self, item: usize) -> usize {
        GROUPS[..self.group].iter().map(|group| group.1).sum::<usize>() + item
    }

    /// How many things there are on its page, and in a row
    fn size(&self) -> (usize, usize) {
        match self.tab {
            0 => (GROUPS[self.group].1, 4),
            1 => (COLOURS.len() + 1, 13),
            2 => (2, 2),
            _ => (MAPS.len(), 3),
        }
    }
}

impl Game {
    /// Whether the menu can be opened at all
    pub fn has_spawn_menu(&self) -> bool {
        self.sv_cheats || self.host_cheats || self.party
    }

    /// Open, use and close them, with what the two at this computer hold and have just
    /// pressed. True for those whose buttons are not for the world now
    pub fn use_spawn_menus(&mut self, held: [u32; 2], hit: [u32; 2]) -> [bool; 2] {
        let mut taken = [false; 2];
        for view in 0..2 {
            let menu = &mut self.spawn_menus[view];
            menu.left = (menu.left - crate::game::DT).max(0);
            if menu.left == 0 {
                menu.answer = None;
            }
            let who = self.viewer(view);
            let p = &self.players[who];
            let free = p.is_playing() && !p.inventory && !p.using && p.intro == 0;
            if !free || !self.has_spawn_menu() {
                self.spawn_menus[view].open = false;
            }
            if self.spawn_menus[view].open {
                taken[view] = true;
                // (under the menu of the pause it waits)
                if self.over.is_none() {
                    self.use_spawn_menu(view, hit[view]);
                }
                continue;
            }
            let pad = hit[view] & SELECT != 0 && held[view] & L1 != 0;
            // (during a vote those are for that)
            if !free || self.over.is_some() || self.may_vote(who) || hit[view] & SPAWN == 0 && !pad {
                continue;
            }
            if self.has_spawn_menu() {
                taken[view] = true;
                let menu = &mut self.spawn_menus[view];
                (menu.open, menu.answer) = (true, None);
            } else if hit[view] & SPAWN != 0 {
                let why = "The menu needs sv_cheats 1, host_cheats 1 or party 1";
                self.spawn_menus[view].say(false, why.into());
            }
        }
        taken
    }

    fn use_spawn_menu(&mut self, view: usize, hit: u32) {
        let menu = &mut self.spawn_menus[view];
        if hit & (BACK | START | CIRCLE | SPAWN | SELECT) != 0 {
            menu.open = false;
            return;
        }
        let tabs = TABS.len();
        if hit & (R1 | USE | ITEMS) != 0 {
            menu.go((menu.tab + 1) % tabs);
        } else if hit & L1 != 0 {
            menu.go((menu.tab + tabs - 1) % tabs);
        }
        if menu.tab == 0 && hit & (UP | DOWN) != 0 {
            // (there is only one row of things: these go through the kinds)
            let step = if hit & DOWN != 0 { 1 } else { GROUPS.len() - 1 };
            menu.show((menu.group + step) % GROUPS.len());
        }
        let (count, row) = menu.size();
        let before = menu.item;
        let to = match hit {
            _ if hit & LEFT != 0 => before.saturating_sub(1),
            _ if hit & RIGHT != 0 => before + 1,
            _ if hit & UP != 0 => before.checked_sub(row).unwrap_or(before),
            _ if hit & DOWN != 0 && before + row < count => before + row,
            _ => before,
        };
        menu.item = to.min(count - 1);
        if menu.item != before {
            menu.answer = None;
        }
        if Game::in_menus(hit) & CROSS != 0 {
            self.press_spawn_menu(view);
        }
    }

    /// Do what is chosen
    fn press_spawn_menu(&mut self, view: usize) {
        let who = self.viewer(view);
        let (tab, item) = (self.spawn_menus[view].tab, self.spawn_menus[view].item);
        let line = match tab {
            0 => format!("spawn {}", THINGS[self.spawn_menus[view].thing(item)].1),
            1 => format!("respray {}", item.checked_sub(1).map_or("default", |i| COLOURS[i].0)),
            2 if item == 0 => "flip".into(),
            2 => format!("wheelie {}", !self.players[who].steady as i32),
            _ => {
                // (to see the vote, or the other map)
                self.spawn_menus[view].open = false;
                let command = if who == 0 { "map" } else { "callvote" };
                format!("{command} {}", MAPS[item].1[0])
            }
        };
        if self.is_guest() {
            // (net.rs sends it, and brings the answer)
            self.orders.push((view, line));
        } else {
            let (good, text) = match console::run(self, who, &line) {
                Ok(text) => (true, text),
                Err(text) => (false, text),
            };
            self.spawn_menus[view].say(good, text);
        }
    }

    /// What the mouse is over, or has clicked. True if that is to be pressed
    pub fn touch_spawn_menu(&mut self, touch: Touch, clicked: bool) -> bool {
        let menu = &mut self.spawn_menus[0];
        match touch {
            Touch::Tile(item) => {
                if menu.item != item {
                    (menu.item, menu.answer) = (item, None);
                }
                clicked
            }
            Touch::Tab(tab) if clicked => {
                menu.go(tab);
                false
            }
            Touch::Group(group) if clicked => {
                menu.show(group);
                false
            }
            _ => false,
        }
    }
}

/* What it looks like */

/// On the PS1's screen, or half of it: where the menu starts, how high it is, and where
/// the line under everything is
fn panel(split: bool) -> [i32; 3] {
    if split {
        [1, 118, 97]
    } else {
        [18, 204, 176]
    }
}

fn tab_at(i: usize, split: bool) -> [i32; 4] {
    [12 + i as i32 * 74, panel(split)[0] + 2, 72, 13]
}

/// Where the name of a kind of things is, as wide as that is
fn group_at(i: usize, split: bool) -> [i32; 4] {
    let wide = |i: usize| GROUPS[i].0.len() as i32 * 8 + 6;
    [12 + (0..i).map(|i| wide(i) + 2).sum::<i32>(), panel(split)[0] + 18, wide(i), 12]
}

/// Where something on a page is
fn tile_at(tab: usize, i: usize, split: bool) -> [i32; 4] {
    let pick = |full: i32, half: i32| if split { half } else { full };
    // (across, down, and how large they are)
    let (row, [left, x, y, w, h]) = match tab {
        0 => (4, [12, 74, pick(76, 38), 72, pick(74, 36)]),
        1 => (13, [17, 22, pick(29, 15), 21, pick(28, 14)]),
        2 => (2, [12, 148, 0, 146, pick(60, 40)]),
        _ => (3, [12, 99, 0, 97, pick(100, 60)]),
    };
    let (col, line) = (i as i32 % row, i as i32 / row);
    // (the first has the kinds of things over them)
    let top = panel(split)[0] + if tab == 0 { 34 } else { 18 };
    [left + col * x, top + line * y, w, h]
}

/// What can be clicked in player 1's
pub fn places(menu: &SpawnMenu, split: bool) -> Vec<([i32; 4], Touch)> {
    let tabs = (0..TABS.len()).map(|i| (tab_at(i, split), Touch::Tab(i)));
    let tiles = (0..menu.size().0).map(|i| (tile_at(menu.tab, i, split), Touch::Tile(i)));
    let groups =
        (0..if menu.tab == 0 { GROUPS.len() } else { 0 }).map(|i| (group_at(i, split), Touch::Group(i)));
    tabs.chain(groups).chain(tiles).collect()
}

/// A text in rows of so many letters, cut between its words
pub fn wrap(text: &str, most: usize) -> Vec<String> {
    let mut rows: Vec<String> = vec![String::new()];
    for word in text.split_whitespace() {
        let last = rows.last_mut().expect("there is one");
        if last.is_empty() {
            last.push_str(word);
        } else if last.chars().count() + 1 + word.chars().count() <= most {
            last.push(' ');
            last.push_str(word);
        } else {
            rows.push(word.into());
        }
    }
    rows
}

/// "keys" are those to use, to go through the tabs and to close it
pub fn draw(c: &mut Canvas, game: &Game, view: usize, split: bool, keys: [&str; 3]) {
    const LIT: [u8; 3] = [61, 130, 205];
    let menu = &game.spawn_menus[view];
    let who = game.viewer(view);
    let [top, high, foot] = panel(split);
    c.rect(8, top, 304, high, [24, 27, 33], 225);
    c.frame(8, top, 304, high, 90);
    for (i, name) in TABS.iter().enumerate() {
        let [x, y, w, h] = tab_at(i, split);
        c.solid(x, y, w, h, if i == menu.tab { LIT } else { [52, 57, 66] });
        c.text_in(x + w / 2 - name.len() as i32 * 4, y + 3, name, [if i == menu.tab { 255 } else { 180 }; 3]);
    }
    for (i, (name, _)) in GROUPS.iter().enumerate().filter(|_| menu.tab == 0) {
        let [x, y, w, h] = group_at(i, split);
        let here = i == menu.group;
        c.solid(x, y, w, h, if here { [70, 92, 122] } else { [36, 40, 48] });
        c.text_in(x + 3, y + 3, name, [if here { 255 } else { 160 }; 3]);
    }
    let middle = |c: &mut Canvas, [x, _, w, _]: [i32; 4], y: i32, text: &str, grey: u8| {
        c.text_in(x + w / 2 - text.len() as i32 * 4, y, text, [grey; 3]);
    };
    let name = match menu.tab {
        0 => {
            let name = THINGS[menu.thing(menu.item)].1;
            // (and what one has of it)
            match ITEM_NAMES.iter().position(|item| item.eq_ignore_ascii_case(name)) {
                Some(weapon) if game.players[who].has[weapon] => {
                    format!("SPAWN: {name} {}", game.players[who].ammo(weapon))
                }
                _ => format!("SPAWN: {name}"),
            }
        }
        1 => format!("RESPRAY: {}", menu.item.checked_sub(1).map_or("default", |i| COLOURS[i].0)),
        2 if menu.item == 0 => "TURNS YOUR VEHICLE OVER".into(),
        2 => "1: NO BALANCING ON THE CROSS".into(),
        _ if who == 0 => format!("GO TO {}", MAPS[menu.item].0),
        _ => format!("START A VOTE FOR {}", MAPS[menu.item].0),
    };
    for i in 0..menu.size().0 {
        let at = tile_at(menu.tab, i, split);
        let [x, y, w, h] = at;
        let chosen = i == menu.item;
        match menu.tab {
            0 => {
                c.solid(x, y, w, h, if chosen { [70, 92, 122] } else { [44, 49, 58] });
                let thing = menu.thing(i);
                let icon = &icons(&game.data)[split as usize][thing];
                icon.draw(c, x + 2, y + 1);
                c.rect(x, y + h - 10, w, 10, [0; 3], 130);
                middle(c, at, y + h - 9, THINGS[thing].0, if chosen { 255 } else { 205 });
            }
            1 => {
                let colour = i.checked_sub(1).map_or(0x2c313a, |i| COLOURS[i].1);
                let [_, r, g, b] = colour.to_be_bytes();
                c.solid(x + 1, y + 1, w - 2, h - 2, [r, g, b]);
                if i == 0 {
                    // (its own colour)
                    c.text_in(x + 7, y + h / 2 - 3, "-", [230; 3]);
                }
            }
            2 => {
                c.solid(x, y, w, h, if chosen { [70, 92, 122] } else { [44, 49, 58] });
                let steady = game.players[who].steady as i32;
                let text = if i == 0 { "FLIP".into() } else { format!("WHEELIE {steady}") };
                middle(c, at, y + h / 2 - 3, &text, 255);
            }
            _ => {
                c.solid(x, y, w, h, if chosen { [70, 92, 122] } else { [44, 49, 58] });
                middle(c, at, y + h / 2 - 9, MAPS[i].0, 255);
                if i == game.place {
                    middle(c, at, y + h / 2 + 5, "(HERE)", 170);
                }
            }
        }
        if chosen {
            c.frame(x - 1, y - 1, w + 2, h + 2, 255);
        }
    }
    let foot = top + foot;
    match &menu.answer {
        Some((good, text)) => {
            let colour = if *good { [130, 235, 140] } else { [255, 120, 110] };
            for (i, row) in wrap(text, LETTERS).iter().take(2).enumerate() {
                c.text_in(14, foot + i as i32 * 10, row, colour);
            }
        }
        None => {
            c.text_in(14, foot, &name, [255; 3]);
            if menu.tab == 0 {
                c.text_in(210, foot, "UP/DOWN:KIND", [150; 3]);
            }
            let [press, tabs, close] = keys;
            c.text_in(14, foot + 10, &format!("{press}:USE {tabs}:TABS {close}:CLOSE"), [150; 3]);
        }
    }
}

/// An answer that came after the menu was closed, over the middle of the lower edge
pub fn draw_answer(c: &mut Canvas, menu: &SpawnMenu, y: i32) {
    let Some((good, text)) = menu.answer.as_ref().filter(|_| !menu.open) else { return };
    let rows = wrap(text, LETTERS);
    for (i, row) in rows.iter().take(2).enumerate() {
        let (wide, y) = (row.chars().count() as i32 * 8, y + i as i32 * 11);
        c.rect(160 - wide / 2 - 3, y - 2, wide + 6, 11, [0; 3], 150);
        c.text_in(160 - wide / 2, y, row, if *good { [255; 3] } else { [255, 120, 110] });
    }
}

/// A small picture of something that can be spawned
pub struct Icon {
    size: UVec2,
    /// none where one sees past it
    pixels: Vec<Option<[u8; 3]>>,
}

/// Of the whole screen's menu, and half a screen's
const ICONS: [UVec2; 2] = [UVec2::new(68, 62), UVec2::new(68, 25)];

/// A triangle in metres, its place on its texture, and which one that is
type Side = ([Vec3; 3], [Vec2; 3], usize);

impl Icon {
    fn draw(&self, c: &mut Canvas, x: i32, y: i32) {
        for (i, colour) in self.pixels.iter().enumerate() {
            if let Some(colour) = colour {
                let (i, wide) = (i as i32, self.size.x as i32);
                c.solid(x + i % wide, y + i / wide, 1, 1, *colour);
            }
        }
    }

    /// Look at it from the front, a little from the side and above, as large as fits
    fn of(sides: &[Side], textures: &[&Texture], facing: f32, size: UVec2) -> Icon {
        /// (that much finer at first)
        const FINE: usize = 3;
        let turn = Quat::from_rotation_x(0.32) * Quat::from_rotation_y(facing);
        let seen: Vec<[Vec3; 3]> = sides.iter().map(|s| s.0.map(|p| turn * p)).collect();
        let low = seen.iter().flatten().fold(Vec3::MAX, |a, &b| a.min(b));
        let high = seen.iter().flatten().fold(Vec3::MIN, |a, &b| a.max(b));
        let (wide, tall) = (size.x as usize * FINE, size.y as usize * FINE);
        let room = Vec2::new(wide as f32, tall as f32) - 2.0 * FINE as f32;
        let scale = (room / (high - low).truncate()).min_element();
        let middle = ((low + high) / 2.0).truncate();
        let half = Vec2::new(wide as f32, tall as f32) / 2.0;
        let mut fine: Vec<(f32, Option<[u8; 3]>)> = vec![(f32::MIN, None); wide * tall];
        let light = Vec3::new(-0.4, 0.8, 0.5).normalize();
        for (p, (_, uv, tex)) in seen.iter().zip(sides) {
            let flat = p.map(|p| (p.truncate() - middle) * Vec2::new(scale, -scale) + half - 0.5);
            let area = (flat[1] - flat[0]).perp_dot(flat[2] - flat[0]);
            if area.abs() < 1e-4 {
                continue;
            }
            let normal = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or(Vec3::Y);
            // (from whichever side one sees it)
            let normal = if normal.z < 0.0 { -normal } else { normal };
            let shade = 0.75 + 0.6 * normal.dot(light).max(0.0);
            let texture = textures[*tex];
            let from = flat[0].min(flat[1]).min(flat[2]).ceil().max(Vec2::ZERO);
            let to = flat[0].max(flat[1]).max(flat[2]).floor().min(2.0 * half - 1.0);
            for y in from.y as i32..=to.y as i32 {
                for x in from.x as i32..=to.x as i32 {
                    let at = Vec2::new(x as f32, y as f32);
                    let part = |i: usize, j: usize| (flat[i] - at).perp_dot(flat[j] - at) / area;
                    let (a, b, c) = (part(1, 2), part(2, 0), part(0, 1));
                    let pixel = &mut fine[y as usize * wide + x as usize];
                    let near = p[0].z * a + p[1].z * b + p[2].z * c;
                    if a < 0.0 || b < 0.0 || c < 0.0 || near <= pixel.0 {
                        continue;
                    }
                    let at = uv[0] * a + uv[1] * b + uv[2] * c;
                    let texel = |u: f32| {
                        ((u.rem_euclid(1.0) * texture.size as f32) as usize).min(texture.size as usize - 1)
                    };
                    let i = (texel(at.y) * texture.size as usize + texel(at.x)) * 4;
                    let rgba = &texture.rgba[i..i + 4];
                    if rgba[3] > 127 {
                        let lit = |k: usize| (rgba[k] as f32 * shade).min(255.0) as u8;
                        *pixel = (near, Some([lit(0), lit(1), lit(2)]));
                    }
                }
            }
        }
        let pixels = (0..(size.x * size.y) as usize).map(|i| {
            let (x, y) = (i % size.x as usize * FINE, i / size.x as usize * FINE);
            let all = (0..FINE * FINE).filter_map(|k| fine[(y + k / FINE) * wide + x + k % FINE].1);
            let (sum, count) = all.fold(([0u32; 3], 0), |(sum, count), c| {
                (std::array::from_fn(|k| sum[k] + c[k] as u32), count + 1)
            });
            (count * 2 > FINE * FINE).then(|| sum.map(|s| (s / count as u32) as u8))
        });
        Icon { size, pixels: pixels.collect() }
    }
}

fn sides(part: &CarPart, at: Vec3) -> impl Iterator<Item = Side> + '_ {
    part.tris.iter().map(move |t| (t.map(|i| part.pos[i] + at), t.map(|i| part.uv[i]), part.tex))
}

/// All of them, in both sizes, made the first time they are seen
fn icons(data: &GameData) -> &'static [Vec<Icon>; 2] {
    static MADE: OnceLock<[Vec<Icon>; 2]> = OnceLock::new();
    MADE.get_or_init(|| ICONS.map(|size| make_icons(data, size)))
}

fn make_icons(data: &GameData, size: UVec2) -> Vec<Icon> {
    const FACING: f32 = -0.75;
    let mut out: Vec<Icon> = Vec::new();
    for car in &data.cars {
        let mut all: Vec<Side> = car.body.iter().flat_map(|part| sides(part, Vec3::ZERO)).collect();
        all.extend(car.flaps.iter().flat_map(|flap| sides(&flap.part, flap.hinge)));
        all.extend(car.wheels.iter().zip(car.hubs).flat_map(|(wheel, hub)| sides(wheel, hub)));
        out.push(Icon::of(&all, &car.textures.iter().collect::<Vec<_>>(), FACING, size));
    }
    for weapon in 0..ITEM_NAMES.len() {
        let gun = data.weapon(weapon);
        let at = |i: usize| Vec3::from(gun.verts[i].map(|v| v as f32)) * Vec3::new(1.0, -1.0, -1.0);
        let uv = |i: usize| (Vec2::from(gun.uvs[i].map(|v| v as f32)) + 0.5) / 128.0;
        let all: Vec<Side> = gun.tris.iter().map(|t| (t.map(at), t.map(uv), 0)).collect();
        out.push(Icon::of(&all, &[&gun.tex], FACING * 1.6, size));
    }
    let enemy = &data.enemy;
    let verts = &enemy.frames[crate::data::ENEMY_AIM];
    let mut all: Vec<Side> = Vec::new();
    for (tex, part) in enemy.parts.iter().enumerate() {
        for (i, uv) in part.verts.chunks_exact(3).zip(part.uvs.chunks_exact(3)) {
            let at = |k: usize| {
                let [x, y, z] = verts[i[k]];
                Vec3::new(x as f32, -y as f32, -z as f32) / UNITS
            };
            all.push(([at(0), at(1), at(2)], [0, 1, 2].map(|k| Vec2::from_array(uv[k])), tex));
        }
    }
    out.push(Icon::of(&all, &[&enemy.parts[0].tex, &enemy.parts[1].tex], FACING, size));
    let monster = &data.monster;
    let all: Vec<Side> = sides(&monster.part, Vec3::ZERO).collect();
    out.push(Icon::of(&all, &[&monster.texture], FACING, size));
    let pc = &data.pc;
    let all: Vec<Side> = pc.parts.iter().flat_map(|part| sides(part, -pc.table)).collect();
    out.push(Icon::of(&all, &pc.textures.iter().collect::<Vec<_>>(), FACING / 2.0 - pc.turn, size));
    // (all the colours it goes through)
    let colours = (0..32).flat_map(|i| {
        let [r, g, b] = rainbow(i as f32 / 32.0).map(|v| (60.0 + 170.0 * v) as u8);
        [r, g, b, 255]
    });
    let colours = Texture { size: 32, rgba: colours.collect::<Vec<u8>>().repeat(32) };
    let all: Vec<Side> =
        data.virus.iter().map(|t| (*t, t.map(|p| Vec2::new(0.5 + (p.x + p.y) * 0.33, 0.5)), 0)).collect();
    out.push(Icon::of(&all, &[&colours], FACING, size));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::GameData;

    fn playing() -> Game {
        let mut g = Game::new(GameData::shared());
        press(&mut g, [CROSS, 0]);
        g
    }

    fn press(g: &mut Game, held: [u32; 2]) {
        g.tick(held);
        g.tick([0; 2]);
    }

    fn answer(g: &Game, view: usize) -> (bool, &str) {
        g.spawn_menus[view].answer.as_ref().map(|a| (a.0, a.1.as_str())).expect("an answer")
    }

    #[test]
    fn it_opens_only_when_it_may() {
        let mut g = playing();
        press(&mut g, [SPAWN, 0]);
        assert!(!g.spawn_menus[0].open && !answer(&g, 0).0);
        for rule in ["sv_cheats", "host_cheats", "party"] {
            console::run(&mut g, 0, &format!("{rule} 1")).unwrap();
            for buttons in [SPAWN, L1 | SELECT] {
                press(&mut g, [buttons, 0]);
                assert!(g.spawn_menus[0].open && g.over.is_none() && !g.players[0].noclip, "{rule}");
                press(&mut g, [BACK, 0]);
                assert!(!g.spawn_menus[0].open && g.over.is_none());
            }
            press(&mut g, [SPAWN, 0]);
            console::run(&mut g, 0, &format!("{rule} 0")).unwrap();
            g.tick([0; 2]);
            assert!(!g.spawn_menus[0].open);
        }
    }

    #[test]
    fn everything_can_be_spawned_while_the_world_goes_on() {
        let mut g = playing();
        (g.party, g.ai) = (true, false);
        press(&mut g, [SPAWN, 0]);
        let x = g.players[0].px;
        for (i, thing) in THINGS.iter().enumerate() {
            (g.cars.clear(), g.viruses.clear());
            let menu = &mut g.spawn_menus[0];
            while menu.thing(menu.size().0) <= i {
                menu.show(menu.group + 1);
            }
            menu.item = i - menu.thing(0);
            press(&mut g, [CROSS, 0]);
            assert!(answer(&g, 0).0 && g.spawn_menus[0].open, "{}: {:?}", thing.1, answer(&g, 0));
            assert_eq!(g.cars.first().map(|car| car.kind), (i < CAR_NAMES.len()).then_some(i));
        }
        assert!(g.enemies.len() == 1 && g.monsters.len() == 1 && g.desks.len() == 2 && g.viruses.len() == 1);
        assert!(g.players[0].ammo(0) == "12/60" && g.players[0].ammo(1) == "1/2");
        // (the arrows choose there, and nobody walks)
        g.spawn_menus[0].show(0);
        for (button, thing) in
            [(RIGHT, 1), (RIGHT, 2), (RIGHT, 3), (RIGHT, 3), (LEFT, 2), (DOWN, 4), (RIGHT, 4), (DOWN, 5)]
                .into_iter()
                .chain([
                    (RIGHT, 6),
                    (DOWN, 7),
                    (RIGHT, 8),
                    (DOWN, 9),
                    (DOWN, 0),
                    (LEFT, 0),
                    (UP, 9),
                    (UP, 7),
                    (UP, 5),
                ])
        {
            press(&mut g, [button, 0]);
            let menu = &g.spawn_menus[0];
            assert_eq!(menu.thing(menu.item), thing);
        }
        // (or the mouse)
        g.touch_spawn_menu(Touch::Group(2), true);
        assert!(g.spawn_menus[0].group == 2 && g.touch_spawn_menu(Touch::Tile(1), true));
        assert_eq!(GROUPS.iter().map(|group| group.1).sum::<usize>(), THINGS.len());
        assert!(g.players[0].px == x && !g.players[0].jump_is_on());
    }

    #[test]
    fn a_vehicle_is_sprayed_flipped_and_kept_up() {
        let mut g = playing();
        g.party = true;
        g.spawn_car(0, 4).unwrap();
        g.cars[0].seats[0] = Some(0);
        let id = g.cars[0].id;
        g.players[0].sit(id);
        press(&mut g, [SPAWN, 0]);
        press(&mut g, [USE, 0]);
        assert_eq!(g.spawn_menus[0].tab, 1);
        for (item, colour) in [(1, Some(COLOURS[0].1)), (64, Some(COLOURS[63].1)), (0, None)] {
            g.spawn_menus[0].item = item;
            press(&mut g, [CROSS, 0]);
            assert!(answer(&g, 0).0 && g.cars[0].colour == colour);
        }
        press(&mut g, [R1, 0]);
        press(&mut g, [CROSS, 0]);
        assert!(g.cars[0].up().y < 0.0);
        press(&mut g, [RIGHT, 0]);
        for on in [true, false] {
            press(&mut g, [CROSS, 0]);
            assert_eq!(g.players[0].steady, on);
        }
        press(&mut g, [L1, 0]);
        press(&mut g, [L1, 0]);
        press(&mut g, [L1, 0]);
        assert_eq!(g.spawn_menus[0].tab, 3);
    }

    #[test]
    fn the_host_changes_the_map_and_others_ask() {
        let mut g = playing();
        g.join(1);
        g.players[1].choosing = false;
        g.party = true;
        for view in 0..2 {
            let mut buttons = [0; 2];
            buttons[view] = L1 | SELECT;
            press(&mut g, buttons);
            assert!(g.spawn_menus[view].open && !g.spawn_menus[1 - view].open);
            (g.spawn_menus[view].tab, g.spawn_menus[view].item) = (3, 1);
            buttons[view] = CROSS;
            press(&mut g, buttons);
            assert!(!g.spawn_menus[view].open && answer(&g, view).0);
            if view == 0 {
                assert!(g.wanted.take() == Some(1) && g.vote.is_none());
            } else {
                assert!(g.wanted.is_none() && g.vote.is_some_and(|v| v.map == 1 && v.by == 1));
            }
        }
        // F1 is yes now, and not the menu
        press(&mut g, [SPAWN, 0]);
        assert!(!g.spawn_menus[0].open && g.vote.unwrap().result == Some(true));
    }

    #[test]
    fn its_places_do_not_cover_each_other() {
        for split in [false, true] {
            for (tab, group) in [(0, 0), (0, 1), (0, 2), (0, 3), (0, 4), (1, 0), (2, 0), (3, 0)] {
                let all = places(&SpawnMenu { tab, group, ..Default::default() }, split);
                let [top, _, foot] = panel(split);
                for (i, ([x, y, w, h], _)) in all.iter().enumerate() {
                    assert!(*x >= 9 && x + w <= 311 && *y > top && y + h <= top + foot, "{split} {tab} {i}");
                    for ([x2, y2, w2, h2], _) in &all[..i] {
                        assert!(x + w <= *x2 || x2 + w2 <= *x || y + h <= *y2 || y2 + h2 <= *y);
                    }
                }
            }
        }
    }

    #[test]
    fn there_is_a_picture_of_everything() {
        for (i, icon) in make_icons(&GameData::shared(), ICONS[0]).iter().enumerate() {
            let filled = icon.pixels.iter().filter(|p| p.is_some()).count();
            // (the RPG is long and thin)
            assert!(filled > if THINGS[i].1 == "rpg" { 200 } else { 400 }, "{}: {filled}", THINGS[i].1);
        }
        assert_eq!(wrap("one two three", 7), ["one two", "three"]);
    }
}
