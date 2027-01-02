//! Text, hearts, frames and titles, drawn pixel by pixel on a picture laid over
//! the 3D view and as large as it. Things are placed as on the PS1's 320x240, and
//! moved to the middle or the edges of whatever size there really is. Letters sit
//! on an 8x8 pixel grid like the PS1's.

use bevy::prelude::*;

use crate::car::in_metres;
use crate::console::{Console, Ink, Line, PROMPT};
use crate::controls::{self, Controls, Do};
use crate::game::{Game, Player, State, CIRCLE, CROSS, ITEM_NAMES, LEFT, MAX_HEARTS, RIGHT, ZOOM};
use crate::pads::Pads;
use crate::scene::{focal, is_split};
use crate::spawnmenu;
use crate::story::Phase;
use crate::vote::VOTING;

/// The PS1's screen, which positions are given in
const W: i32 = 320;
const H: i32 = 240;

/// How the crosshair looks, as chosen in the options
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Crosshair {
    /// length of the four lines, and how far they are from the middle
    pub size: i32,
    pub gap: i32,
    pub thickness: i32,
    /// one of CROSS_COLOURS
    pub colour: i32,
    /// in the middle
    pub dot: i32,
    pub outline: i32,
}

const CROSS_COLOURS: [(&str, [u8; 3]); 7] = [
    ("GREEN", [90, 255, 110]),
    ("WHITE", [255, 255, 255]),
    ("RED", [255, 50, 50]),
    ("YELLOW", [255, 235, 60]),
    ("CYAN", [70, 235, 255]),
    ("PINK", [255, 90, 220]),
    ("BLUE", [80, 120, 255]),
];

impl Default for Crosshair {
    fn default() -> Crosshair {
        Crosshair { size: 5, gap: 3, thickness: 1, colour: 0, dot: 1, outline: 1 }
    }
}

impl Crosshair {
    /// Its menu: a row each, and one to have it as it was
    pub const ROWS: [&str; 7] = ["SIZE", "GAP", "THICKNESS", "COLOUR", "DOT", "OUTLINE", "RESET"];
    /// The least and most of each
    const RANGES: [(i32, i32); 6] =
        [(0, 15), (0, 15), (1, 6), (0, CROSS_COLOURS.len() as i32 - 1), (0, 1), (0, 1)];

    pub fn numbers(&self) -> [i32; 6] {
        [self.size, self.gap, self.thickness, self.colour, self.dot, self.outline]
    }

    /// From its numbers, each at least in its range
    pub fn from_numbers(numbers: [i32; 6]) -> Crosshair {
        let within = |i: usize| numbers[i].clamp(Self::RANGES[i].0, Self::RANGES[i].1);
        let [size, gap, thickness, colour, dot, outline] = std::array::from_fn(within);
        Crosshair { size, gap, thickness, colour, dot, outline }
    }

    /// Left or right on a row of the menu
    pub fn change(&mut self, row: usize, step: i32) {
        let mut numbers = self.numbers();
        if let Some(number) = numbers.get_mut(row) {
            *number += step;
            if row >= 3 {
                // (colours go round, and so do yes and no)
                *number = number.rem_euclid(Self::RANGES[row].1 + 1);
            }
            *self = Self::from_numbers(numbers);
        }
    }

    fn value(&self, row: usize) -> Option<String> {
        let number = *self.numbers().get(row)?;
        Some(match row {
            3 => CROSS_COLOURS[number as usize].0.into(),
            4 | 5 => ["OFF", "ON"][number as usize].into(),
            _ => number.to_string(),
        })
    }

    /// Around the canvas's origin
    fn draw(&self, c: &mut Canvas) {
        let (long, gap, thick) = (self.size, self.gap, self.thickness);
        // the middle is a square as wide as the lines
        let near = -(thick - 1) / 2;
        let far = near + thick;
        let lines = [
            [near - gap - long, near, long, thick],
            [far + gap, near, long, thick],
            [near, near - gap - long, thick, long],
            [near, far + gap, thick, long],
            [near, near, thick * self.dot, thick],
        ];
        for outline in [true, false] {
            if outline && self.outline == 0 {
                continue;
            }
            let grow = outline as i32;
            let (colour, alpha) =
                if outline { ([10; 3], 110) } else { (CROSS_COLOURS[self.colour as usize].1, 255) };
            for [x, y, w, h] in lines.into_iter().filter(|l| l[2] > 0 && l[3] > 0) {
                c.rect(x - grow, y - grow, w + 2 * grow, h + 2 * grow, colour, alpha);
            }
        }
    }
}

/// The rows of a menu of settings: their names, and what they are set to now
fn rows(game: &Game) -> Vec<(&'static str, Option<String>)> {
    match game.shown() {
        State::Options => vec![
            ("BACKGROUND", Some(["BLUE", "RED", "GREEN"][game.color].into())),
            ("VOLUME", Some(format!("{}%", game.volume * 10))),
            ("CROSSHAIR", None),
            ("NICKNAME", None),
            ("CONTROLS", None),
        ],
        State::Crosshair => {
            Crosshair::ROWS.iter().enumerate().map(|(i, &name)| (name, game.crosshair.value(i))).collect()
        }
        _ => vec![],
    }
}

/// Where they start, and how far apart they are
fn rows_at(game: &Game) -> (i32, i32) {
    if game.shown() == State::Crosshair {
        (100, 13)
    } else {
        (92, 20)
    }
}

fn settings(c: &mut Canvas, game: &Game) {
    let (top, step) = rows_at(game);
    for (i, (name, value)) in rows(game).into_iter().enumerate() {
        let y = top + i as i32 * step;
        let chosen = i == game.menu_item;
        let grey = [if chosen { 255 } else { 205 }; 3];
        if chosen {
            c.solid(64, y - 3, 192, 13, [45, 65, 110]);
        }
        c.text_in(72, y, name, grey);
        if let Some(value) = value {
            c.text_in(168, y, "<", grey);
            c.text_in(212 - value.len() as i32 * 4, y, &value, grey);
            c.text_in(244, y, ">", grey);
        } else if game.shown() == State::Options {
            c.text_in(244, y, ">", grey);
        }
    }
}

pub struct Canvas<'a> {
    pixels: &'a mut [u8],
    /// the picture's real size
    width: i32,
    height: i32,
    /// added to every x and y
    left: i32,
    top: i32,
}

impl Canvas<'_> {
    /// All of a picture
    pub fn on(pixels: &mut [u8], width: i32, height: i32) -> Canvas<'_> {
        Canvas { pixels, width, height, left: 0, top: 0 }
    }

    /// Big letters, close together
    pub fn big(&mut self, x: i32, y: i32, text: &str, colour: [u8; 3], scale: i32) {
        for (i, letter) in text.chars().enumerate() {
            let letter = if can_draw(letter) { letter } else { '?' };
            let drop = if "gjpqy".contains(letter) { 2 } else { 0 };
            for (row, bits) in glyph(letter).iter().enumerate() {
                for col in (0..5).filter(|col| bits & (16 >> col) != 0) {
                    let at = (x + (i as i32 * 6 + col) * scale, y + (drop + row as i32) * scale);
                    self.solid(at.0, at.1, scale, scale, colour);
                }
            }
        }
    }

    /// A picture at its own size, as much of it as fits
    pub fn picture(&mut self, x: i32, y: i32, picture: &image::RgbaImage) {
        let wide = (picture.width() as i32).min(self.width - x).max(0) as usize * 4;
        let rows = picture.as_raw().chunks_exact(picture.width() as usize * 4);
        for (row, from) in rows.enumerate().take((self.height - y).max(0) as usize) {
            let at = ((y as usize + row) * self.width as usize + x as usize) * 4;
            self.pixels[at..at + wide].copy_from_slice(&from[..wide]);
        }
    }

    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: [u8; 3], alpha: u8) {
        let (x, y) = (x + self.left, y + self.top);
        let a = alpha as u32;
        for py in y.max(0)..(y + h).min(self.height) {
            for px in x.max(0)..(x + w).min(self.width) {
                let at = ((py * self.width + px) * 4) as usize;
                let dst = &mut self.pixels[at..at + 4];
                let under = dst[3] as u32 * (255 - a) / 255;
                let out = a + under;
                if out == 0 {
                    continue;
                }
                for k in 0..3 {
                    dst[k] = ((c[k] as u32 * a + dst[k] as u32 * under) / out) as u8;
                }
                dst[3] = out as u8;
            }
        }
    }

    pub fn solid(&mut self, x: i32, y: i32, w: i32, h: i32, c: [u8; 3]) {
        self.rect(x, y, w, h, c, 255);
    }

    pub fn frame(&mut self, x: i32, y: i32, w: i32, h: i32, grey: u8) {
        let c = [grey; 3];
        self.solid(x, y, w, 1, c);
        self.solid(x, y + h - 1, w, 1, c);
        self.solid(x, y, 1, h, c);
        self.solid(x + w - 1, y, 1, h, c);
    }

    /// One that what is behind shows through
    fn frame_in(&mut self, x: i32, y: i32, w: i32, h: i32, grey: u8, alpha: u8) {
        for [x, y, w, h] in
            [[x, y, w, 1], [x, y + h - 1, w, 1], [x, y + 1, 1, h - 2], [x + w - 1, y + 1, 1, h - 2]]
        {
            self.rect(x, y, w, h, [grey; 3], alpha);
        }
    }

    fn text(&mut self, x: i32, y: i32, text: &str) {
        self.text_in(x, y, text, [255; 3]);
    }

    pub fn text_in(&mut self, x: i32, y: i32, text: &str, colour: [u8; 3]) {
        self.text_cut(x, y, text, colour, i32::MIN..i32::MAX);
    }

    /// Only what is in those rows
    fn text_cut(&mut self, x: i32, y: i32, text: &str, colour: [u8; 3], seen: std::ops::Range<i32>) {
        for (i, letter) in text.chars().enumerate() {
            let rows = glyph(letter);
            // the tails of these hang below the line
            let drop = if "gjpqy".contains(letter) { 2 } else { 0 };
            for (row, bits) in rows.iter().enumerate() {
                for col in 0..5 {
                    let y = y + drop + row as i32;
                    if bits & (16 >> col) != 0 && seen.contains(&y) {
                        self.solid(x + i as i32 * 8 + col + 1, y, 1, 1, colour);
                    }
                }
            }
        }
    }

    /// Text being typed, the part around the cursor if it is too long
    fn line(&mut self, x: i32, y: i32, line: &Line, room: usize, lit: bool) {
        let skipped = line.cursor.saturating_sub(room);
        let typed: String = line.text.chars().skip(skipped).take(room + 1).collect();
        self.text(x, y, &typed);
        if lit {
            let at = line.cursor - skipped;
            let x = x + at as i32 * 8;
            self.solid(x, y - 1, 7, 10, [210; 3]);
            // the letter under it, dark
            if let Some(letter) = typed.chars().nth(at) {
                self.text_in(x, y, &letter.to_string(), [12, 14, 18]);
            }
        }
    }

    /// A small picture made of rows of bits, each drawn "scale" big
    fn bits(&mut self, x: i32, y: i32, rows: &[u16], width: i32, scale: i32, c: [u8; 3], alpha: u8) {
        for (row, bits) in rows.iter().enumerate() {
            for col in 0..width {
                if bits & (1 << (width - 1 - col)) != 0 {
                    self.rect(x + col * scale, y + row as i32 * scale, scale, scale, c, alpha);
                }
            }
        }
    }

    /// Five of them: red ones are left, dark ones are lost
    fn hearts(&mut self, y: i32, hearts: i32) {
        const SHAPE: [u16; 8] = [0x0c6, 0x1ef, 0x1ff, 0x1ff, 0x0fe, 0x07c, 0x038, 0x010];
        for i in 0..MAX_HEARTS {
            let x = 8 + i * 12;
            if i < hearts {
                self.bits(x, y, &SHAPE, 9, 1, [225, 20, 35], 255);
                self.solid(x + 2, y + 1, 1, 2, [255, 170, 170]);
            } else {
                self.bits(x, y, &SHAPE, 9, 1, [55, 40, 45], 255);
            }
        }
    }

    /// What whoever dies gets to read, as large as fits, "alpha" from 0 to 255
    fn title(&mut self, mid: i32, alpha: u8) {
        let (text, colour) = ("Masz zero helfa :(", [235, 30, 30]);
        let long = text.len() as i32 * 6 - 1;
        let scale = ((self.width - 8) / long).clamp(1, 5);
        let start = 160 - long * scale / 2;
        // the shadow first, then the letters
        for (offset, colour) in [(scale.min(3), [0, 0, 0]), (0, colour)] {
            for (i, letter) in text.chars().enumerate() {
                let rows = glyph(letter).map(u16::from);
                let (x, y) = (start + i as i32 * 6 * scale, mid - 7 * scale / 2);
                self.bits(x + offset, y + offset, &rows, 5, scale, colour, alpha);
            }
        }
    }
}

/// Whether there is a picture for it
pub fn can_draw(c: char) -> bool {
    c == ' ' || glyph(c) != [0; 7]
}

fn glyph(c: char) -> [u8; 7] {
    match c {
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'B' => [30, 17, 17, 30, 17, 17, 30],
        'C' => [14, 17, 16, 16, 16, 17, 14],
        'D' => [30, 17, 17, 17, 17, 17, 30],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'F' => [31, 16, 16, 30, 16, 16, 16],
        'G' => [14, 17, 16, 23, 17, 17, 15],
        'H' => [17, 17, 17, 31, 17, 17, 17],
        'I' => [14, 4, 4, 4, 4, 4, 14],
        'J' => [7, 2, 2, 2, 2, 18, 12],
        'K' => [17, 18, 20, 24, 20, 18, 17],
        'L' => [16, 16, 16, 16, 16, 16, 31],
        'M' => [17, 27, 21, 21, 17, 17, 17],
        'N' => [17, 25, 25, 21, 19, 19, 17],
        'O' => [14, 17, 17, 17, 17, 17, 14],
        'P' => [30, 17, 17, 30, 16, 16, 16],
        'Q' => [14, 17, 17, 17, 21, 18, 13],
        'R' => [30, 17, 17, 30, 20, 18, 17],
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'T' => [31, 4, 4, 4, 4, 4, 4],
        'U' => [17, 17, 17, 17, 17, 17, 14],
        'Ü' => [10, 0, 17, 17, 17, 17, 14],
        'V' => [17, 17, 17, 17, 17, 10, 4],
        'W' => [17, 17, 17, 21, 21, 27, 17],
        'X' => [17, 17, 10, 4, 10, 17, 17],
        'Y' => [17, 17, 10, 4, 4, 4, 4],
        'Z' => [31, 1, 2, 4, 8, 16, 31],
        'a' => [0, 0, 14, 1, 15, 17, 15],
        'b' => [16, 16, 30, 17, 17, 17, 30],
        'c' => [0, 0, 14, 16, 16, 17, 14],
        'd' => [1, 1, 15, 17, 17, 17, 15],
        'e' => [0, 0, 14, 17, 31, 16, 14],
        'f' => [6, 9, 8, 28, 8, 8, 8],
        'g' => [15, 17, 17, 15, 1, 17, 14],
        'h' => [16, 16, 22, 25, 17, 17, 17],
        'i' => [4, 0, 12, 4, 4, 4, 14],
        'j' => [2, 0, 6, 2, 2, 18, 12],
        'k' => [16, 16, 18, 20, 24, 20, 18],
        'l' => [12, 4, 4, 4, 4, 4, 14],
        'm' => [0, 0, 26, 21, 21, 21, 21],
        'n' => [0, 0, 22, 25, 17, 17, 17],
        'o' => [0, 0, 14, 17, 17, 17, 14],
        'p' => [30, 17, 17, 17, 30, 16, 16],
        'q' => [15, 17, 17, 17, 15, 1, 1],
        'r' => [0, 0, 22, 25, 16, 16, 16],
        's' => [0, 0, 15, 16, 14, 1, 30],
        't' => [8, 8, 28, 8, 8, 9, 6],
        'u' => [0, 0, 17, 17, 17, 19, 13],
        'v' => [0, 0, 17, 17, 17, 10, 4],
        'w' => [0, 0, 17, 17, 21, 21, 10],
        'x' => [0, 0, 17, 10, 4, 10, 17],
        'y' => [17, 17, 17, 15, 1, 17, 14],
        'z' => [0, 0, 31, 2, 4, 8, 31],
        '!' => [4, 4, 4, 4, 4, 0, 4],
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 2, 4, 8, 31],
        '3' => [30, 1, 1, 14, 1, 1, 30],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 30, 1, 1, 17, 14],
        '6' => [6, 8, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 2, 12],
        '%' => [24, 25, 2, 4, 8, 19, 3],
        ':' => [0, 4, 4, 0, 4, 4, 0],
        '.' => [0, 0, 0, 0, 0, 12, 12],
        ',' => [0, 0, 0, 0, 4, 4, 8],
        '/' => [1, 1, 2, 4, 8, 16, 16],
        '-' => [0, 0, 0, 31, 0, 0, 0],
        '+' => [0, 4, 4, 31, 4, 4, 0],
        '<' => [2, 4, 8, 16, 8, 4, 2],
        '>' => [8, 4, 2, 1, 2, 4, 8],
        '_' => [0, 0, 0, 0, 0, 0, 31],
        '"' => [10, 10, 10, 0, 0, 0, 0],
        '\'' => [4, 4, 4, 0, 0, 0, 0],
        '(' => [2, 4, 8, 8, 8, 4, 2],
        ')' => [8, 4, 2, 2, 2, 4, 8],
        '[' => [14, 8, 8, 8, 8, 8, 14],
        ']' => [14, 2, 2, 2, 2, 2, 14],
        '?' => [14, 17, 1, 2, 4, 0, 4],
        '=' => [0, 0, 31, 0, 31, 0, 0],
        '*' => [0, 4, 21, 14, 21, 4, 0],
        ';' => [0, 4, 4, 0, 4, 4, 8],
        '#' => [10, 10, 31, 10, 31, 10, 10],
        '$' => [4, 15, 20, 14, 5, 30, 4],
        '@' => [14, 17, 23, 21, 23, 16, 14],
        '~' => [0, 0, 8, 21, 2, 0, 0],
        '&' => [12, 18, 20, 8, 21, 18, 13],
        '`' => [8, 4, 2, 0, 0, 0, 0],
        _ => [0; 7],
    }
}

/// Button names, for whatever the first player is holding
struct Names<'a> {
    pad: bool,
    controls: &'a Controls,
}

impl Names<'_> {
    /// A button of the gamepad, or the key that has been chosen for it
    fn key(&self, pad: &'static str, what: Do) -> &'static str {
        if self.pad {
            pad
        } else {
            self.controls.key(what)
        }
    }

    fn pick(&self, pad: &'static str, keys: &'static str) -> &'static str {
        if self.pad {
            pad
        } else {
            keys
        }
    }
}

/// Up to the right edge
fn right_to(c: &mut Canvas, y: i32, text: &str) {
    c.text(312 - text.chars().count() as i32 * 8, y, text);
}

const KEY_WIDTH: i32 = 66;

/// Where a key is in the controls' menu
fn key_at(row: usize, slot: usize) -> [i32; 2] {
    [110 + slot as i32 * 69, 15 + row as i32 * 9]
}

fn controls_menu(c: &mut Canvas, game: &Game, names: &Names) {
    centred(c, 5, if game.binding.is_some() { "PRESS A KEY OR BUTTON" } else { "CONTROLS" });
    for row in 0..=controls::COUNT {
        let y = key_at(row, 0)[1];
        let chosen = row == game.menu_item;
        let grey = [if chosen { 255 } else { 195 }; 3];
        if chosen {
            c.solid(6, y - 1, 308, 9, [45, 65, 110]);
        }
        if row == controls::COUNT {
            c.text_in(10, y, "RESET ALL", grey);
            continue;
        }
        c.text_in(10, y, Controls::action(row), grey);
        for slot in 0..controls::SLOTS {
            let [x, y] = key_at(row, slot);
            let waits = game.binding == Some((row, slot));
            if waits || chosen && slot == game.slot {
                c.solid(x, y - 1, KEY_WIDTH, 9, if waits { [150, 40, 30] } else { [90, 120, 190] });
            }
            let text = if waits { "..." } else { game.controls.shown(row, slot) };
            c.text_in(x + KEY_WIDTH / 2 - text.len() as i32 * 4, y, text, grey);
        }
    }
    // (next to the last line: there is no room for another)
    let y = key_at(controls::COUNT, 0)[1];
    if game.binding.is_some() {
        right_to(c, y, names.pick("DELETE:NONE O:CANCEL", "DELETE:NONE ESC:CANCEL"));
    } else {
        right_to(c, y, names.pick("X:CHANGE O:BACK", "SPACE:CHANGE ESC:BACK"));
    }
}

fn centred(c: &mut Canvas, y: i32, text: &str) {
    c.text(160 - text.chars().count() as i32 * 4, y, text);
}

const CREDITS: [&str; 23] = [
    "MADE WITH BEVY",
    "",
    "AUTHOR - XAR",
    "",
    "PSX Shader - tajo48",
    "",
    "Player Models - Shazly",
    "DeathMatch Map - Elbolillo",
    "City - RegionChaos",
    "City2 - Riyan",
    "USP Gun - Iron Minecart2",
    "RPG - dohnjoe/raydev",
    "Renault Car - korkskrew2000",
    "Lambo Car - Namahoi",
    "BMW Car - shinpansen",
    "MotoCross - Res1n",
    "Gun Truck - mrroblinx1",
    "T-Shirt - OldTÜRK34",
    "Enemy 1 - Jellypack",
    "PC - Tomitos",
    "Skibidi Virus - medusa",
    "",
    "THANKS FOR PLAYING!",
];

/// Between two lines of the credits
const CREDITS_STEP: i32 = 14;
/// The rows they can be seen in
const CREDITS_ROWS: std::ops::Range<i32> = 30..210;
/// How far they go, from below those rows until the last line has left at the top
pub const CREDITS_WAY: i32 = CREDITS.len() as i32 * CREDITS_STEP + CREDITS_ROWS.end - CREDITS_ROWS.start;

/// Where one of a menu's items is. A long menu starts higher
fn item_y(items: &[&str], i: usize) -> i32 {
    (if items.len() > 5 { 78 } else { 92 }) + i as i32 * 20
}

/// A menu's items, one under the other, with an arrow at the chosen one
fn items(c: &mut Canvas, items: &[&str], chosen: usize) {
    for (i, item) in items.iter().enumerate() {
        let y = item_y(items, i);
        centred(c, y, item);
        if i == chosen {
            c.text(160 - item.len() as i32 * 4 - 16, y, ">");
        }
    }
}

/// What a click of the mouse does
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Touch {
    /// choose a menu's item and press it
    Item(usize),
    /// as these buttons, on a row of the menu
    Row(usize, u32),
    /// choose another key, by its row and place there
    Key(usize, usize),
    /// as these buttons
    Press(u32),
    /// give the gamepad of a row to a player
    Pad(usize, usize),
    /// open or close the gamepads' menu
    Pads,
    /// something in the menu under F1, and one of its pages
    Tile(usize),
    Tab(usize),
    /// and the kinds of things on the first
    Group(usize),
}

/// A place to click: x, y, width and height on the overlay
pub type Zone = ([i32; 4], Touch);

/// Everything one can click now
pub fn zones(size: UVec2, game: &Game, pads: &Pads) -> Vec<Zone> {
    let (width, height) = (size.x as i32, size.y as i32);
    let mut out = Vec::new();
    let mut add =
        |left: i32, top: i32, [x, y, w, h]: [i32; 4], touch| out.push(([left + x, top + y, w, h], touch));
    if pads.menu().is_some() {
        let rows = pads.owners().count() as i32;
        let high = 84 + rows * 20;
        let (left, top) = ((width - W) / 2, (height - high) / 2);
        for row in 0..rows {
            for player in 0..2 {
                let at = [150 + player * 66, 33 + row * 20, 62, 13];
                add(left, top, at, Touch::Pad(row as usize, player as usize));
            }
        }
        add(left, top, [184, high - 24, 64, 14], Touch::Pads);
        return out;
    }
    let (left, top) = ((width - W) / 2, (height - H) / 2);
    let mut here = |at, touch| add(left, top, at, touch);
    let mut items = |items: &[&str]| {
        for (i, item) in items.iter().enumerate() {
            let w = item.len() as i32 * 8 + 16;
            here([160 - w / 2, item_y(items, i) - 6, w, 19], Touch::Item(i));
        }
    };
    match game.shown() {
        State::Paused => items(&PAUSED),
        State::Menu => {
            items(&MAIN_MENU);
            if pads.owners().next().is_some() {
                here([72, 210, 176, 14], Touch::Pads);
            }
        }
        State::Multiplayer => items(&MULTIPLAYER),
        State::Join | State::Name => here([128, 124, 64, 14], Touch::Press(CROSS)),
        State::Options | State::Crosshair => {
            let (first, step) = rows_at(game);
            for (i, (_, value)) in rows(game).into_iter().enumerate() {
                let y = first - 3 + i as i32 * step;
                if value.is_some() {
                    here([162, y, 20, 13], Touch::Row(i, LEFT));
                    here([184, y, 72, 13], Touch::Row(i, RIGHT));
                } else {
                    here([64, y, 192, 13], Touch::Row(i, CROSS));
                }
            }
        }
        State::Controls => {
            for row in 0..controls::COUNT {
                for slot in 0..controls::SLOTS {
                    let [x, y] = key_at(row, slot);
                    here([x, y - 1, KEY_WIDTH, 9], Touch::Key(row, slot));
                }
            }
            here([8, key_at(controls::COUNT, 0)[1] - 1, 304, 9], Touch::Item(controls::COUNT));
        }
        State::Skin => {
            for row in 0..2 {
                let y = 178 + row as i32 * 14;
                here([84, y, 24, 13], Touch::Row(row, LEFT));
                here([212, y, 24, 13], Touch::Row(row, RIGHT));
            }
            here([124, 206, 72, 12], Touch::Press(CIRCLE));
        }
        State::Play => {
            let me = game.viewer(0);
            let p = &game.players[me];
            let menu = &game.spawn_menus[0];
            if menu.open {
                let split = is_split(game);
                let top = if split { (height / 2 - H / 2) / 2 } else { top };
                for (at, touch) in spawnmenu::places(menu, split) {
                    add(left, top, at, touch);
                }
            } else if is_split(game) {
                let top = (height / 2 - H / 2) / 2;
                if p.inventory {
                    add(left, top, [116, 94, 88, 12], Touch::Press(CROSS));
                    add(left, top, [100, 84, 40, 11], Touch::Press(LEFT));
                    add(left, top, [180, 84, 40, 11], Touch::Press(RIGHT));
                }
            } else if p.inventory {
                here([116, 188, 88, 14], Touch::Press(CROSS));
                here([40, 96, 56, 56], Touch::Press(LEFT));
                here([222, 96, 56, 56], Touch::Press(RIGHT));
            }
        }
        _ => {}
    }
    if has_back(game) {
        add(left, top, back_at(game), Touch::Press(CIRCLE));
    }
    out
}

/// The zone at a place
pub fn touched(zones: &[Zone], at: IVec2) -> Option<Zone> {
    let inside = |[x, y, w, h]: [i32; 4]| at.x >= x && at.x < x + w && at.y >= y && at.y < y + h;
    zones.iter().find(|zone| inside(zone.0)).copied()
}

/// Where that is: the keys need all the room below it
fn back_at(game: &Game) -> [i32; 4] {
    if game.shown() == State::Controls {
        [246, 1, 60, 12]
    } else {
        [246, 8, 60, 16]
    }
}

/// Whether there is a button to go back, in the top right corner
fn has_back(game: &Game) -> bool {
    match game.shown() {
        State::Menu | State::Paused => false,
        State::Play => {
            let p = &game.players[game.viewer(0)];
            p.inventory && !is_split(game)
        }
        _ => true,
    }
}

const MAIN_MENU: [&str; 6] =
    ["SINGLE PLAYER / SPLIT SCREEN", "MULTIPLAYER", "OPTIONS", "SKIN", "CREDITS", "QUIT"];
const PAUSED: [&str; 4] = ["RESUME GAME", "OPTIONS", "SKIN", "QUIT TO MAIN MENU"];
const MULTIPLAYER: [&str; 2] = ["JOIN SERVER", "HOST SERVER"];

fn menu(c: &mut Canvas, game: &Game, console: &Console, names: &Names) {
    let change = names.pick("LEFT/RIGHT: CHANGE  O: BACK", "LEFT/RIGHT: CHANGE  ESC: BACK");
    match game.shown() {
        State::Paused => {
            centred(c, 50, "PAUSED");
            if game.online.is_some() {
                centred(c, 66, "(THE GAME GOES ON ONLINE)");
            }
            items(c, &PAUSED, game.menu_item);
            centred(c, 200, names.pick("X: SELECT   START: RESUME", "SPACE: SELECT   ESC: RESUME"));
        }
        State::Menu => {
            centred(c, 50, "KOLO GANG");
            items(c, &MAIN_MENU, game.menu_item);
            centred(c, 200, names.pick("D-PAD: MOVE   X: SELECT", "ARROWS: MOVE   SPACE: SELECT"));
            if names.pad {
                centred(c, 214, "HOLD SELECT: GAMEPADS");
            }
            // in the window's own corner, however wide it is
            let middle = (c.left, c.top);
            (c.left, c.top) = (0, c.height - 240);
            c.text_in(8, 226, concat!("v", env!("CARGO_PKG_VERSION")), [150; 3]);
            (c.left, c.top) = middle;
        }
        State::Multiplayer => {
            centred(c, 50, "MULTIPLAYER");
            items(c, &MULTIPLAYER, game.menu_item);
            centred(c, 150, &game.notice);
            centred(c, 200, names.pick("X: SELECT   O: BACK", "SPACE: SELECT   ESC: BACK"));
        }
        State::Join => {
            centred(c, 50, "JOIN SERVER");
            centred(c, 84, "IP ADDRESS OF THE HOST:");
            c.solid(64, 98, 192, 18, [10, 12, 18]);
            c.frame(64, 98, 192, 18, 150);
            c.line(70, 103, &console.address, 21, console.cursor_lit());
            c.solid(128, 124, 64, 14, [60, 0, 0]);
            centred(c, 128, "JOIN");
            centred(c, 150, &game.notice);
            centred(c, 186, "CTRL+V: PASTE");
            centred(c, 200, names.pick("X: JOIN   O: BACK", "ENTER: JOIN   ESC: BACK"));
        }
        State::Name => {
            centred(c, 50, "NICKNAME");
            centred(c, 84, "OTHERS SEE IT OVER YOUR HEAD:");
            c.solid(64, 98, 192, 18, [10, 12, 18]);
            c.frame(64, 98, 192, 18, 150);
            c.line(70, 103, &game.name_box, 21, console.cursor_lit());
            c.solid(128, 124, 64, 14, [60, 0, 0]);
            centred(c, 128, "DONE");
            centred(c, 200, names.pick("X: DONE   O: BACK", "ENTER: DONE   ESC: BACK"));
        }
        State::Waiting => {
            centred(c, 100, &game.notice);
            centred(c, 200, names.pick("O: BACK", "ESC: BACK"));
        }
        State::Options => {
            centred(c, 50, "OPTIONS");
            settings(c, game);
            centred(c, 200, change);
        }
        State::Controls => controls_menu(c, game, names),
        State::Crosshair => {
            centred(c, 10, "CROSSHAIR");
            // on something dark and something light
            c.solid(120, 22, 40, 70, [38, 42, 36]);
            c.solid(160, 22, 40, 70, [125, 118, 100]);
            c.frame(119, 21, 82, 72, 150);
            let (left, top) = (c.left, c.top);
            (c.left, c.top) = (left + 160, top + 57);
            game.crosshair.draw(c);
            (c.left, c.top) = (left, top);
            settings(c, game);
            centred(c, 206, change);
        }
        State::Credits => {
            centred(c, 12, "CREDITS");
            for (i, line) in CREDITS.iter().enumerate() {
                let y = CREDITS_ROWS.end + i as i32 * CREDITS_STEP - game.credits as i32;
                let x = 160 - line.chars().count() as i32 * 4;
                c.text_cut(x, y, line, [255; 3], CREDITS_ROWS);
            }
            centred(c, 222, names.pick("D-PAD: SCROLL   O: BACK", "ARROWS/WHEEL: SCROLL   ESC: BACK"));
        }
        _ => {}
    }
}

/// What a character or shirt is called in the menus
fn skin_name(model: usize, shirt: Option<usize>) -> String {
    match shirt {
        None => format!("PLAYER {}", model + 1),
        Some(0) => "NO SHIRT".into(),
        Some(shirt) => format!("SHIRT {shirt}"),
    }
}

fn skin(c: &mut Canvas, game: &Game, names: &Names) {
    let (model, shirt) = game.skin;
    c.text(16, 12, "SKIN");
    for (row, name) in [skin_name(model, None), skin_name(model, Some(shirt))].iter().enumerate() {
        let y = 181 + row as i32 * 14;
        let chosen = row == game.menu_item;
        if chosen {
            c.solid(84, y - 3, 152, 13, [45, 65, 110]);
        }
        let grey = [if chosen { 255 } else { 150 }; 3];
        c.text_in(160 - name.len() as i32 * 4, y, name, grey);
        c.text_in(92, y, "<", grey);
        c.text_in(220, y, ">", grey);
    }
    c.solid(124, 206, 72, 12, [60, 0, 0]);
    centred(c, 208, "DONE");
    centred(c, 224, names.pick("D-PAD: CHANGE   O: BACK", "ARROWS: CHANGE   ESC: BACK"));
}

/// Silent Hill style: the items in a row across the middle, with the name of the
/// chosen one and what you can do with it underneath
fn inventory(c: &mut Canvas, p: &Player, names: &Names) {
    let equipped = p.equipped && p.weapon == p.item;
    c.text(16, 12, "ITEMS");
    // (the frames are behind the items, and so in scene.rs)
    c.text(232, 30, "EQUIPPED");
    if !p.equipped {
        c.text(248, 48, "NONE");
    }
    // (the other one is on both sides, as there are only two)
    let several = p.items().len() > 1;
    if let Some(other) = p.item_at(1).filter(|_| several) {
        for x in [64, 256] {
            let name = ITEM_NAMES[other];
            c.text_in(x - name.len() as i32 * 4, 142, name, [110; 3]);
        }
        c.text(88, 115, "<");
        c.text(226, 115, ">");
    }
    if !p.has[p.item] {
        centred(c, 168, "NOTHING");
        centred(c, 222, &format!("{}: EXIT", names.key("TRIANGLE", Do::Items)));
        return;
    }
    centred(c, 168, ITEM_NAMES[p.item]);
    centred(c, 178, &p.ammo(p.item));
    centred(c, 208, &format!("{}: DROP", names.key("SQUARE", Do::Drop)));
    c.solid(116, 188, 88, 14, [60, 0, 0]);
    c.text(if equipped { 132 } else { 140 }, 192, if equipped { "UNEQUIP" } else { "EQUIP" });
    centred(
        c,
        222,
        &format!(
            "{}{}: SELECT  {}: EXIT",
            if several { "L/R: ITEM  " } else { "" },
            names.pick("X", "SPACE"),
            names.key("TRIANGLE", Do::Items)
        ),
    );
}

/// The inventory squeezed into half the screen
fn small_inventory(c: &mut Canvas, p: &Player, view: usize, names: &Names) {
    let equipped = p.equipped && p.weapon == p.item;
    let top = if view == 1 { 4 } else { 12 };
    c.text(8, top, "ITEMS");
    if equipped {
        c.text(232, top, "EQUIPPED");
    }
    if !p.has[p.item] {
        centred(c, top + 72, "NOTHING");
        return;
    }
    let pad = Names { pad: view == 1 || names.pad, controls: names.controls };
    right_to(c, top + 84, &format!("{}: DROP", pad.key("SQUARE", Do::Drop)));
    let name = format!("{} {}", ITEM_NAMES[p.item], p.ammo(p.item));
    centred(c, top + 72, &if p.items().len() > 1 { format!("< {name} >") } else { name });
    c.solid(116, top + 82, 88, 12, [60, 0, 0]);
    c.text(if equipped { 132 } else { 140 }, top + 84, if equipped { "UNEQUIP" } else { "EQUIP" });
    c.text(8, top + 84, if view == 1 { "X: SELECT" } else { names.pick("X: SELECT", "SPACE") });
}

/// Where a place in the world is in a player's view, from the middle of it in the
/// game's pixels, unless it is behind them
fn seen_at(p: &Player, at: Vec3, focal: f32) -> Option<(i32, i32)> {
    let orbit = (2048 - p.view) as f32 * std::f32::consts::TAU / 4096.0;
    let (cos, sin) = (p.tilt_c as f32 / 4096.0, p.tilt_s as f32 / 4096.0);
    let ahead = Vec3::new(-orbit.sin() * cos, -sin, orbit.cos() * cos).normalize_or(Vec3::Z);
    let right = ahead.cross(Vec3::Y).normalize_or(Vec3::X);
    let to = at - in_metres(p.cam_x, p.cam_y, p.cam_z);
    let far = to.dot(ahead);
    let (x, y) = (to.dot(right) * focal / far, -to.dot(right.cross(ahead)) * focal / far);
    (far > 0.5 && x.abs() < 4000.0 && y.abs() < 4000.0).then_some((x as i32, y as i32))
}

/// How many pixels the radar is from its middle to its edge
const RADAR: i32 = 27;

/// A little monitor over an arrow that points down at where it is
fn marker(c: &mut Canvas) {
    let colour = [255, 214, 90];
    c.solid(-7, -13, 15, 10, [20, 22, 30]);
    c.solid(-6, -12, 13, 8, colour);
    c.solid(-4, -10, 9, 4, [30, 60, 110]);
    for (i, half) in [2, 1, 0].into_iter().enumerate() {
        c.solid(-half, -2 + i as i32, half * 2 + 1, 1, colour);
    }
}

/// Where somebody's nickname goes, in one's view: over their head, if that can be seen
fn nametag(game: &Game, me: &Player, them: &Player, split: bool) -> Option<(i32, i32)> {
    if !them.is_playing() {
        return None;
    }
    let feet = in_metres(them.px, them.py, them.pz);
    let head = match game.car_of(them) {
        // (over the roof)
        Some(car) if !car.handling().two_wheels => feet.with_y(car.pos.y + 1.35),
        _ if them.hearts <= 0 || them.down.is_some() => feet + Vec3::Y * 0.8,
        _ => feet + Vec3::Y * 2.0,
    };
    let eye = in_metres(me.cam_x, me.cam_y, me.cam_z);
    // (no further than one sees them)
    let near = eye.distance(head) < game.map.fog[split as usize].1 / crate::data::UNITS;
    let at = seen_at(me, head, focal(split)).filter(|_| near)?;
    game.trace_clear(eye, head - Vec3::Y * 0.3).then_some(at)
}

/// What the buttons do, bottom right, with the whole screen for one player
fn legend(c: &mut Canvas, game: &Game, index: usize, names: &Names) {
    let p = &game.players[index];
    let driving = p.car.is_some();
    let key = |what: Do| names.controls.key(what);
    let armed = game.car_of(p).is_some_and(|car| !car.handling().guns.is_empty() && !car.wreck);
    if armed {
        right_to(c, 188, &format!("{}:GUNS", names.key("O", Do::Fire)));
    }
    if driving && names.pad {
        c.text(64, 200, "UP/R2:GAS X:NITRO SQUARE:BRAKE");
        c.text(72, 212, "R1:HANDBRAKE TRI:OUT L1:BEHIND");
    } else if driving {
        right_to(c, 200, &format!("{}:DRIVE {}:HANDBRAKE", names.controls.walk(), key(Do::Jump)));
        let [run, door, behind] = [Do::Run, Do::Door, Do::Behind].map(key);
        right_to(c, 212, &format!("{run}:NITRO {door}:OUT {behind}:BEHIND"));
    }
    if game.has_spawn_menu() {
        let y = if names.pad { 176 } else { 164 };
        right_to(c, y, &format!("{}:SPAWN MENU", names.key("L1+SEL", Do::Spawn)));
    }
    if names.pad {
        if driving {
        } else if p.noclip {
            c.text(144, 200, "X:UP O:DOWN TRI:ITEMS");
        } else {
            let reload = if p.equipped { "R2+SQUARE:RELOAD " } else { "" };
            right_to(c, 200, &format!("{reload}X:JUMP TRI:ITEMS"));
        }
        if p.equipped && !driving {
            right_to(c, 188, "R2:AIM R1:FIRE R2+X:DIVE");
        }
        if !driving {
            c.text(80, 212, "L.STICK:MOVE R:LOOK SQUARE:RUN");
        }
        if game.may_cheat(index, index) {
            c.text(80, 224, "L3+R3:VIEW SEL:NOCLIP ST:MENU");
        } else {
            c.text(96, 224, "L3+R3:VIEW SEL:HELP ST:MENU");
        }
    } else {
        if driving {
        } else if p.noclip {
            let [up, down, items] = [Do::Jump, Do::Down, Do::Items].map(key);
            right_to(c, 200, &format!("{up}:UP {down}:DOWN  {items}:ITEMS"));
        } else {
            let reload = if p.equipped {
                format!("{}:RELOAD {}:DROP ", key(Do::Reload), key(Do::Drop))
            } else {
                String::new()
            };
            right_to(c, 200, &format!("{reload}{}:JUMP {}:ITEMS", key(Do::Jump), key(Do::Items)));
        }
        if p.equipped && !driving {
            let [aim, fire, jump] = [Do::Aim, Do::Fire, Do::Jump].map(key);
            right_to(c, 188, &format!("{aim}:AIM {fire}:FIRE {aim}+{jump}:DIVE"));
        }
        if !driving {
            right_to(c, 212, &format!("{}:MOVE {}:RUN", names.controls.walk(), key(Do::Run)));
        }
        if game.may_cheat(index, index) {
            right_to(c, 176, &format!("{}:NOCLIP", key(Do::Noclip)));
        }
        let text = format!("{}:VIEW {}:HUD ESC:MENU", key(Do::View), key(Do::Hud));
        let full = format!("{text} {}:FULL", key(Do::Full));
        // (as much as there is room for next to the hearts)
        right_to(c, 224, if full.len() > 30 { &text } else { &full });
    }
}

/// The same for half a screen, by its upper right corner
fn small_legend(c: &mut Canvas, game: &Game, index: usize, names: &Names) {
    let p = &game.players[index];
    let key = |pad: &'static str, what: Do| names.key(pad, what);
    let mut lines = if p.car.is_some() {
        vec![
            format!("{}:NITRO {}:OUT", key("X", Do::Run), key("TRI", Do::Door)),
            format!("{}:HANDBRAKE", key("R1", Do::Jump)),
        ]
    } else if p.noclip {
        vec![format!("{}:UP {}:DOWN", key("X", Do::Jump), key("O", Do::Down))]
    } else {
        vec![
            format!("{}:JUMP {}:ITEMS", key("X", Do::Jump), key("TRI", Do::Items)),
            format!("{}:RUN {}:VIEW", key("SQUARE", Do::Run), key("L3+R3", Do::View)),
        ]
    };
    if p.equipped && p.car.is_none() {
        lines.push(format!("{}:AIM {}:FIRE", key("R2", Do::Aim), key("R1", Do::Fire)));
        lines.push(format!("{}:RELOAD", key("R2+SQUARE", Do::Reload)));
    }
    if game.may_cheat(index, index) {
        lines.push(format!("{}:NOCLIP", key("SELECT", Do::Noclip)));
    }
    if game.has_spawn_menu() {
        lines.push(format!("{}:SPAWN MENU", key("L1+SEL", Do::Spawn)));
    }
    for (i, line) in lines.iter().enumerate() {
        right_to(c, 25 + i as i32 * 10, line);
    }
}

/// The vote for another map, on the left: who asked for it, what one can say, and a box
/// for everybody who plays. "index" is who looks
fn vote(c: &mut Canvas, game: &Game, index: usize, names: &Names) {
    const YES: [u8; 3] = [80, 200, 90];
    const NO: [u8; 3] = [225, 70, 60];
    let Some(vote) = &game.vote else { return };
    let map = crate::maps::MAPS[vote.map].0;
    let by = &game.players[vote.by].name;
    let by = if by.is_empty() { format!("PLAYER {}", vote.by + 1) } else { by.clone() };
    let [yes, no, _] = game.count_votes();
    let keys = [names.key("SELECT", Do::Spawn), names.key("L1+SELECT", Do::No)];
    let (colour, lines) = match vote.result {
        Some(true) => {
            (YES, [format!("VOTE PASSED: {yes} TO {no}"), format!("NEXT MAP: {map}"), String::new()])
        }
        Some(false) => (NO, [format!("VOTE FAILED: {yes} TO {no}"), "THE MAP STAYS".into(), String::new()]),
        None => {
            let said = match vote.votes[index] {
                Some(true) => "YOU SAID YES".into(),
                Some(false) => "YOU SAID NO".into(),
                None => format!("{}:YES {}:NO", keys[0], keys[1]),
            };
            ([235, 190, 60], [format!("VOTE BY {by}"), format!("CHANGE MAP TO {map}?"), said])
        }
    };
    let wide = lines.iter().map(|l| l.chars().count() as i32 * 8).max().unwrap_or(0) + 12;
    let high = if vote.result.is_none() { 48 } else { 27 };
    c.rect(0, 0, wide, high, [16, 18, 24], 215);
    c.solid(0, 0, 3, high, colour);
    for (i, line) in lines.iter().enumerate() {
        c.text_in(8, 4 + i as i32 * 11, line, if i == 0 { colour } else { [255; 3] });
    }
    if vote.result.is_some() {
        return;
    }
    let boxes = (0..game.players.len()).filter(|&i| game.players[i].is_playing());
    for (place, i) in boxes.enumerate() {
        let colour = vote.votes[i].map_or([75; 3], |yes| if yes { YES } else { NO });
        c.solid(8 + place as i32 * 11, 37, 8, 5, colour);
    }
    // what time is left
    c.solid(3, 45, (wide - 3) * (VOTING - vote.time).clamp(0, VOTING) / VOTING, 3, [150; 3]);
}

/// What is in the weapon, large, and what there is besides, as in Counter-Strike. Up to
/// the right edge
fn ammo(c: &mut Canvas, p: &Player, right: i32, y: i32) {
    let (mag, spare) = (p.mags[p.weapon], format!("/ {}", p.spare[p.weapon]));
    let low = mag * 4 <= if p.weapon == 0 { 12 } else { 0 };
    c.rect(right - 76, y, 76, 20, [10, 12, 18], 130);
    let text = mag.to_string();
    let colour = if low { [255, 90, 80] } else { [255; 3] };
    c.big(right - 46 - text.len() as i32 * 12, y + 3, &text, colour, 2);
    c.text_in(right - 42, y + 10, &spare, [190; 3]);
}

/// Where that starts, from the top of a view, and how high it is
const OBJECTIVE: i32 = 14;
/// How many letters fit next to the radar, with the same room on the other side
fn objective_letters(c: &Canvas) -> usize {
    ((c.width - 2 * 74) / 6).clamp(28, 44) as usize
}

fn objective_height(c: &Canvas, game: &Game) -> i32 {
    let most = objective_letters(c);
    let rows = game.story.objective().map_or(0, |(text, _)| spawnmenu::wrap(text, most).len() as i32);
    rows * 11 + if rows > 0 && game.story.found().is_some() { 11 } else { 0 }
}

/// What everybody is to do, and the numbers they have found
fn objective(c: &mut Canvas, game: &Game) {
    let Some((text, alpha)) = game.story.objective() else { return };
    let y = OBJECTIVE;
    let most = objective_letters(c);
    let wide = most as i32 * 6 + 8;
    c.rect(
        160 - wide / 2,
        y - 4,
        wide,
        objective_height(c, game) + 5,
        [0; 3],
        (alpha as i32 * 120 / 255) as u8,
    );
    let mut y = y;
    let mut row = |text: &str, colour: [u8; 3], alpha: u8| {
        let x = 160 - text.chars().count() as i32 * 3;
        for (off, colour) in [(1, [0; 3]), (0, colour)] {
            for (i, letter) in text.chars().enumerate() {
                let drop = if "gjpqy".contains(letter) { 2 } else { 0 };
                let rows = glyph(letter).map(u16::from);
                c.bits(x + i as i32 * 6 + off, y + drop + off, &rows, 5, 1, colour, alpha);
            }
        }
        y += 11;
    };
    for line in spawnmenu::wrap(text, most) {
        row(&line, [255, 236, 190], alpha);
    }
    if let Some(found) = game.story.found() {
        // (they stay while the one text makes way for the other)
        let alpha = if game.story.phase == Phase::Search { alpha } else { 255 };
        row(&found, [255, 214, 90], alpha);
    }
}

/// The address from the notes, in the corner that the PC's screen leaves free: "room" wide,
/// and down to "bottom". In as many rows as that takes
fn address(c: &mut Canvas, text: &str, room: i32, bottom: i32) {
    let most = ((room - 4) / 6).max(4) as usize;
    let mut rows = vec![String::new()];
    for part in text.split_inclusive('.') {
        let last = rows.last_mut().expect("there is one");
        if last.is_empty() || last.len() + part.len() <= most {
            last.push_str(part);
        } else {
            rows.push(part.into());
        }
    }
    let y = bottom - 4 - rows.len() as i32 * 10;
    for (i, row) in rows.iter().enumerate() {
        let x = c.width - 3 - row.len() as i32 * 6;
        c.big(x, y + i as i32 * 10, row, [255, 214, 90], 1);
    }
}

/// Over one player's view of the world
fn world(c: &mut Canvas, game: &Game, index: usize, split: bool, fps: u32, names: &Names) {
    // which half of the screen it is, if there are two
    let second = split && index % 2 == 1;
    // where this view starts and how high it is, and what to add to stay in the
    // middle or by the right and bottom edges
    let real_h = if split { c.height / 2 } else { c.height };
    let top = if second { real_h } else { 0 };
    let bottom = top + real_h - if split { H / 2 } else { H };
    let right = c.width - W;
    let middle = right / 2;
    let p = &game.players[index];
    let alpha = p.title_alpha();
    if alpha > 0 {
        (c.left, c.top) = (middle, top);
        c.title(real_h / 3 + 2, alpha as u8);
    }
    // the flash of a virus
    for nuke in &game.nukes {
        let near = (1.0 - in_metres(p.px, p.py, p.pz).distance(nuke.pos) / 300.0).max(0.0);
        let alpha = 255.0 * near.sqrt() * (1.0 - (nuke.age - 0.15) / 1.1).clamp(0.0, 1.0);
        (c.left, c.top) = (0, top);
        c.rect(0, 0, c.width, real_h, [255, 252, 235], alpha as u8);
    }
    let heart_y = if !split {
        222
    } else if second {
        100
    } else {
        108
    };
    if p.intro > 0 {
        return;
    }
    if p.zoom > 0 {
        // at the PC only its screen shows, and that somebody is hurting them
        if p.zoom == ZOOM && game.story.phase >= Phase::Typing {
            (c.left, c.top) = (0, 0);
            let seen =
                crate::pc::close_up(&game.data, Vec2::new(c.width as f32, real_h as f32), focal(split));
            address(c, &game.story.address(), (c.width - seen.1.x as i32) / 2, top + real_h);
        }
        if p.hearts < MAX_HEARTS {
            (c.left, c.top) = (0, bottom);
            c.hearts(heart_y, p.hearts);
        }
        return;
    }
    if p.sighting() {
        // the middle of the view is where the shot goes
        (c.left, c.top) = (c.width / 2, top + real_h / 2);
        game.crosshair.draw(c);
    }
    // the radar, upper left
    let radius = if split { RADAR - 8 } else { RADAR };
    let radar = radius * 2 + 12;
    (c.left, c.top) = (radius + 8, top + radius + 8);
    crate::radar::draw(c, game, p, radius);
    // where the PC is that was there from the start, also behind walls
    let wide = c.width;
    for (at, x, y) in game.markers().filter_map(|at| {
        let at = at + Vec3::Y * 0.55;
        let (x, y) = seen_at(p, at, focal(split))?;
        Some((at, wide / 2 + x, top + real_h / 2 + y))
    }) {
        let away = in_metres(p.px, p.py, p.pz).distance(at) as i32;
        if away >= 4 {
            // (at the edge when it is past that, clear of what is written there)
            let low = top + real_h - if split { 30 } else { 84 };
            let x = x.clamp(36, c.width - 36);
            // (and below the radar)
            let high = if x < radar + 30 { radar + 26 } else { 26 };
            // (and what is to be done)
            let told = objective_height(c, game);
            let high = if told > 0 { high.max(OBJECTIVE + told + 26) } else { high };
            (c.left, c.top) = (x, y.clamp(top + high.min(low - top), low));
            marker(c);
            let text = format!("PC {away}M");
            c.text_in(-(text.len() as i32) * 4, -23, &text, [255, 214, 90]);
        }
    }
    let mut tags: Vec<(i32, i32, i32)> = Vec::new();
    for (number, other) in game.players.iter().enumerate().filter(|&(i, _)| i != index) {
        let Some((x, y)) = nametag(game, p, other, split) else { continue };
        let number = format!("PLAYER {}", number + 1);
        let name = if other.name.is_empty() { &number } else { &other.name };
        let wide = name.chars().count() as i32 * 8;
        let (x, y) = (c.width / 2 + x - wide / 2, top + real_h / 2 + y - 10);
        // (at the top when it would be over that, as one looks down from behind, but
        // not into the other half of the screen)
        let mut y = y.max(top + 4);
        // (under those it would be written over)
        while tags.iter().any(|t| (t.1 - y).abs() < 12 && x < t.0 + t.2 + 8 && t.0 < x + wide + 8) {
            y += 1;
        }
        if y + 10 <= top + real_h && (0..c.width).contains(&(x + wide / 2)) {
            (c.left, c.top) = (x, y);
            c.rect(-3, -2, wide + 6, 12, [0; 3], 110);
            c.text(0, 0, name);
            tags.push((x, y, wide));
        }
    }
    (c.left, c.top) = (0, bottom);
    c.hearts(heart_y, p.hearts);
    if p.equipped && p.car.is_none() {
        // (next to the player's number, if there is one)
        (c.left, c.top) = (right, bottom);
        ammo(c, p, if split { 290 } else { 316 }, if split { heart_y - 9 } else { 217 });
    }
    let own = Names { pad: second || names.pad, controls: names.controls };
    (c.left, c.top) = (middle, bottom);
    spawnmenu::draw_answer(c, &game.spawn_menus[index % 2], if split { 74 } else { 146 });
    (c.left, c.top) = (if split { radar } else { 0 }, top + if split { 2 } else { radar + 4 });
    vote(c, game, index, &own);

    (c.left, c.top) = (middle, top);
    objective(c, game);
    let at_gate = game.can_open_gate(p);
    if game.note_at(p).is_some() {
        let pad = second || names.pad;
        (c.left, c.top) = (middle, bottom);
        let text = format!("{}: TAKE NOTE", if pad { "X" } else { names.controls.key(Do::Use) });
        centred(c, if split { 96 } else { 180 }, &text);
    }
    if game.desk_at(p).is_some() {
        let pad = second || names.pad;
        (c.left, c.top) = (middle, bottom);
        centred(
            c,
            if split { 96 } else { 180 },
            &format!("{}: USE PC", if pad { "X" } else { names.controls.key(Do::Use) }),
        );
    }
    let door = if let Some(car) = game.car_of(p) {
        // (rolling is for whoever drives)
        let over = car.up().y < 0.35 && car.driver() == Some(index);
        over.then(|| "LEFT/RIGHT: ROLL OVER".to_string())
    } else {
        let pad = second || names.pad;
        let key = if pad { "TRIANGLE" } else { names.controls.key(Do::Door) };
        game.can_enter(p).map(|_| format!("{key}: GET IN"))
    };
    if let Some(text) = door {
        (c.left, c.top) = (middle, bottom);
        centred(c, if split { 85 } else { 168 }, &text);
    }
    (c.left, c.top) = (0, bottom);
    if let Some(car) = game.car_of(p).filter(|car| !car.wreck) {
        // what nitro is left
        c.solid(8, heart_y - 9, 59, 5, [20, 24, 34]);
        let colour = if car.burning { [150, 215, 255] } else { [40, 120, 235] };
        c.solid(9, heart_y - 8, (car.tank * 57.0) as i32, 3, colour);
        // and how well the car is, over that: on fire it flashes
        c.solid(8, heart_y - 15, 59, 5, [20, 24, 34]);
        let part = car.health / crate::car::HEALTH;
        let lit = !car.on_fire() || (car.age * 6.0) as i32 % 2 == 0;
        let colour = match part {
            p if p > 0.65 => [90, 200, 90],
            _ if !car.on_fire() => [225, 180, 50],
            _ => [235, 60, 30],
        };
        if lit {
            c.solid(9, heart_y - 14, ((part * 57.0) as i32).max(2), 3, colour);
        }
    }
    // position in game units, from where player 1 starts; Y is the height, upwards
    let map = &game.map;
    let (x, y, z) = (p.px - map.spawn_x, -p.py, p.pz - map.spawn_z);
    if split {
        c.left = right;
        if game.legend {
            c.top = top;
            small_legend(c, game, index, &Names { pad: second || names.pad, controls: names.controls });
            c.top = bottom;
        }
        if at_gate {
            c.left = middle;
            let key = if second { "X" } else { names.key("X", Do::Use) };
            centred(c, 96, &format!("{key}: OPEN GATE"));
        }
        c.left = right;
        c.text(296, heart_y, &format!("P{}", index + 1));
        if p.show_info {
            c.top = top;
            c.text(248, 14, &format!("FPS:{fps:3}"));
            c.left = radar;
            c.text(0, 14, &format!("X:{x} Y:{y} Z:{z}"));
        }
        return;
    }

    // (out of the way of the aim)
    if p.sighting() && !p.show_info {
        return;
    }
    if game.legend {
        c.left = right;
        // (over the ammo)
        let room = if p.equipped && p.car.is_none() { 20 } else { 0 };
        c.top -= room;
        legend(c, game, index, names);
        c.top += room;
    }
    if at_gate {
        c.left = middle;
        centred(c, 180, &format!("{}: OPEN GATE", names.key("X", Do::Use)));
    }
    if p.show_info {
        (c.left, c.top) = (0, top);
        c.top += radar;
        c.text(8, 4, &format!("X: {x}"));
        c.text(8, 14, &format!("Y: {y}"));
        c.text(8, 24, &format!("Z: {z}"));
        (c.left, c.top) = (right, top);
        c.text(256, 16, &format!("FPS:{fps:3}"));
    }
}

/// The gamepads, a row each, with the player that has it lit up
fn gamepads(c: &mut Canvas, pads: &Pads) {
    let Some(chosen) = pads.menu() else { return };
    (c.left, c.top) = (0, 0);
    c.rect(0, 0, c.width, c.height, [0; 3], 150);

    let rows = pads.owners().count() as i32;
    let height = 84 + rows * 20;
    (c.left, c.top) = ((c.width - W) / 2, (c.height - height) / 2);
    c.rect(28, 0, 264, height, [14, 18, 30], 240);
    c.frame(28, 0, 264, height, 120);
    centred(c, 10, "GAMEPAD SETTINGS");
    c.solid(40, 24, 240, 1, [70; 3]);
    for (i, owner) in pads.owners().enumerate() {
        let y = 36 + i as i32 * 20;
        if i == chosen {
            c.solid(36, y - 5, 248, 17, [45, 65, 110]);
            c.text(42, y, ">");
        }
        c.text(56, y, &format!("GAMEPAD {}", i + 1));
        for player in 0..2 {
            let x = 152 + player as i32 * 66;
            let ours = owner == Some(player);
            if ours {
                c.solid(x - 2, y - 3, 62, 13, [30, 125, 70]);
            }
            let grey = if ours { 255 } else { 110 };
            c.text_in(x + 1, y, ["PLAYER1", "PLAYER2"][player], [grey; 3]);
        }
    }
    centred(c, height - 34, "UP/DOWN: GAMEPAD");
    centred(c, height - 20, "L/R: PLAYER   O: CLOSE");
}

/// How many rows of output there are in the console, and how many of them fit
pub fn console_rows(console: &Console, size: UVec2) -> (usize, usize) {
    let columns = (size.x as usize - 8) / 8;
    let rows = console.lines.iter().map(|(_, line)| line.chars().count().div_ceil(columns)).sum();
    (rows, (size.y as usize / 2 - 13 - 12 - 2) / 10)
}

/// The console over the top half, as Yakuake looks: the terminal, with its tabs and
/// title along the bottom edge, all of it sliding down from above the screen
fn terminal(c: &mut Canvas, console: &Console) {
    const LINE: i32 = 10;
    const BAR: i32 = 13;
    const GREEN: [u8; 3] = [85, 230, 110];
    let shown = console.shown();
    if shown <= 0.0 {
        return;
    }
    let (w, h) = (c.width, c.height / 2);
    (c.left, c.top) = (0, ((shown - 1.0) * h as f32).round() as i32);
    let bar = h - BAR;
    c.rect(0, 0, w, bar, [12, 14, 18], 225);

    // What is being typed, its end if it is too long, and the output above it
    let columns = ((w - 8) / 8) as usize;
    let y = bar - LINE - 2;
    let prompt = console.prompt();
    let long = prompt.chars().count();
    c.text_in(4, y, &prompt, GREEN);
    let room = columns - long - 1;
    c.line(4 + long as i32 * 8, y, &console.input, room, console.cursor_lit());
    let (rows, fit) = console_rows(console, UVec2::new(c.width as u32, c.height as u32));
    if rows > fit {
        // where in all of it one is
        let high = bar - LINE - 4;
        let part = (high * fit as i32 / rows as i32).max(6);
        let up = (high - part) * console.scrolled() as i32 / (rows - fit) as i32;
        c.solid(w - 3, 1, 2, high, [40, 44, 50]);
        c.solid(w - 3, 1 + high - part - up, 2, part, [61, 174, 233]);
    }
    let mut skip = console.scrolled();
    let mut y = y;
    'lines: for (ink, line) in console.lines.iter().rev() {
        let letters: Vec<char> = line.chars().collect();
        for (i, row) in letters.chunks(columns).enumerate().collect::<Vec<_>>().into_iter().rev() {
            if skip > 0 {
                skip -= 1;
                continue;
            }
            y -= LINE;
            if y < 2 {
                break 'lines;
            }
            let row: String = row.iter().collect();
            let colour = match ink {
                Ink::Plain | Ink::Typed => [215; 3],
                Ink::Error => [255, 110, 100],
            };
            c.text_in(4, y, &row, colour);
            if *ink == Ink::Typed && i == 0 {
                let prompt = row.find(PROMPT).map_or(0, |at| at + PROMPT.len());
                c.text_in(4, y, &row[..prompt], GREEN);
            }
        }
    }

    c.solid(0, bar, w, BAR, [42, 46, 50]);
    c.solid(0, bar, w, 1, [61, 174, 233]);
    c.solid(4, bar + 1, 56, BAR - 2, [70, 76, 82]);
    c.text(12, bar + 3, "Shell");
    c.text_in(w - 19 * 8 - 4, bar + 3, "KOLO GANG - console", [170; 3]);
    c.solid(0, h - 1, w, 1, [20, 22, 24]);
}

/// The menu under F1 over somebody's view, if it is open, from "at" on
fn spawn_menu(c: &mut Canvas, game: &Game, view: usize, at: (i32, i32), names: &Names) {
    if !game.spawn_menus[view].open {
        return;
    }
    (c.left, c.top) = at;
    let key = |what: Do| names.controls.key(what);
    let tabs = format!("{}/{}", key(Do::Behind), key(Do::Use));
    let keys = if view == 1 || names.pad { ["X", "L1/R1", "O"] } else { ["SPACE", &tabs, key(Do::Spawn)] };
    spawnmenu::draw(c, game, view, is_split(game), keys);
}

/// Draw the whole overlay
pub fn draw(
    pixels: &mut [u8],
    size: UVec2,
    game: &Game,
    console: &Console,
    pads: &Pads,
    fps: u32,
    pad: bool,
    pointer: Option<IVec2>,
) {
    pixels.fill(0);
    let names = Names { pad, controls: &game.controls };
    let (width, height) = (size.x as i32, size.y as i32);
    // menus and the like stay together in the middle
    let left = (width - W) / 2;
    let c = &mut Canvas { pixels, width, height, left, top: (height - H) / 2 };

    match game.state {
        _ if game.shown() == State::Skin => {
            if game.over.is_some() {
                // (the world is behind it, under the names)
                c.rect(68, 172, 184, 64, [8, 12, 24], 130);
            }
            skin(c, game, &names);
        }
        // over the world, which shows through
        State::Play if game.over.is_some() => {
            (c.left, c.top) = (0, 0);
            c.rect(0, 0, width, height, [0; 3], 70);
            (c.left, c.top) = (left, (height - H) / 2);
            if game.shown() == State::Controls {
                // (all of it is full of small letters)
                c.rect(2, 2, 316, 236, [8, 12, 24], 205);
            } else {
                c.rect(40, 36, 240, 184, [8, 12, 24], 110);
                c.frame_in(40, 36, 240, 184, 150, 90);
            }
            menu(c, game, console, &names);
        }
        State::Play if !is_split(game) => {
            let me = game.viewer(0);
            let p = &game.players[me];
            if p.inventory {
                inventory(c, p, &names);
            } else {
                world(c, game, me, false, fps, &names);
                spawn_menu(c, game, 0, (left, (height - H) / 2), &names);
                // (while hosting: where the other player can come)
                (c.left, c.top) = (left, 0);
                centred(c, 4, &game.notice);
            }
        }
        State::Play => {
            for view in 0..2 {
                c.left = left;
                c.top = view as i32 * (height / 2) + (height / 2 - H / 2) / 2;
                let index = game.viewer(view);
                let p = &game.players[index];
                if p.choosing {
                    c.text(8, 6, &format!("PLAYER {} JOINS", index + 1));
                    c.text(8, 20, if p.dressing { "CHOOSE A SHIRT" } else { "CHOOSE A PLAYER" });
                    let name = skin_name(p.model, p.dressing.then_some(p.shirt));
                    c.text(208, 56, &format!("< {name} >"));
                    let keys =
                        if p.dressing { "L/R: CHANGE  X: JOIN  O: BACK" } else { "L/R: CHANGE  X: NEXT" };
                    c.text(8, 88, keys);
                    c.text(8, 100, "START: LEAVE");
                } else if p.inventory {
                    small_inventory(c, p, view, &names);
                } else {
                    let at = (c.left, c.top);
                    world(c, game, index, true, fps, &names);
                    spawn_menu(c, game, view, at, &names);
                }
            }
            (c.left, c.top) = (left, 0);
            centred(c, 4, &game.notice);
            // The line between the two halves
            (c.left, c.top) = (0, 0);
            c.solid(0, height / 2, width, 1, [90; 3]);
        }
        _ => menu(c, game, console, &names),
    }
    if let Some(which) = game.wanted {
        (c.left, c.top) = (left, (height - H) / 2);
        let text = format!("LOADING {}...", crate::maps::MAPS[which].0);
        let wide = text.len() as i32 * 8 + 16;
        c.rect(160 - wide / 2, 104, wide, 18, [0; 3], 190);
        centred(c, 109, &text);
    }
    if has_back(game) && pads.menu().is_none() {
        (c.left, c.top) = (left, (height - H) / 2);
        c.text(252, back_at(game)[1] + 4 - (game.shown() == State::Controls) as i32, "< BACK");
    }
    gamepads(c, pads);
    // what the mouse is over
    (c.left, c.top) = (0, 0);
    if let Some(([x, y, w, h], touch)) = pointer.and_then(|at| touched(&zones(size, game, pads), at)) {
        if !matches!(touch, Touch::Item(_)) {
            c.frame(x - 1, y - 1, w + 2, h + 2, 170);
        }
    }
    terminal(c, console);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pc_is_marked_where_it_is() {
        let mut g = Game::new(crate::data::GameData::shared());
        g.tick([CROSS, 0]);
        g.tick([0, 0]);
        let at = g.desks[0].at;
        let to = at - in_metres(g.players[0].px, g.players[0].py, g.players[0].pz);
        let yaw = ((-to.x).atan2(to.z) * 4096.0 / std::f32::consts::TAU) as i32;
        for (turned, side) in [(0, 0), (300, -1), (-300, 1)] {
            g.players[0].face(yaw + turned);
            g.tick([0, 0]);
            // (larger yaws are further to the right)
            let (x, _) = seen_at(&g.players[0], at, 320.0).expect("in front of them");
            assert!(if side == 0 { x.abs() < 12 } else { x * side > 60 }, "{turned}: {x}");
        }
        g.players[0].face(yaw + 2048);
        g.tick([0, 0]);
        assert_eq!(seen_at(&g.players[0], at, 320.0), None);
    }
    use crate::data::GameData;

    #[test]
    fn menus_can_be_clicked() {
        let mut g = Game::new(GameData::shared());
        let pads = Pads::default();
        for size in [UVec2::new(320, 240), UVec2::new(427, 240), UVec2::new(320, 480)] {
            g.state = State::Menu;
            let middle = size.as_ivec2() / 2;
            let at = |x: i32, y: i32| middle + IVec2::new(x - 160, y - 120);
            let touch = |g: &Game, x, y| touched(&zones(size, g, &pads), at(x, y)).map(|z| z.1);
            assert_eq!(touch(&g, 160, 82), Some(Touch::Item(0)));
            assert_eq!(touch(&g, 160, 182), Some(Touch::Item(5)));
            assert_eq!(touch(&g, 10, 82), None);
            assert_eq!(touch(&g, 270, 14), None);
            g.state = State::Join;
            assert_eq!(touch(&g, 160, 130), Some(Touch::Press(CROSS)));
            assert_eq!(touch(&g, 270, 14), Some(Touch::Press(CIRCLE)));
            // over the world too
            (g.state, g.over) = (State::Play, Some(State::Paused));
            assert_eq!(touch(&g, 160, 156), Some(Touch::Item(3)));
            g.over = Some(State::Options);
            assert_eq!(touch(&g, 170, 115), Some(Touch::Row(1, LEFT)));
            assert_eq!(touch(&g, 210, 135), Some(Touch::Row(2, CROSS)));
            assert_eq!(touch(&g, 270, 14), Some(Touch::Press(CIRCLE)));
            g.over = None;
        }
    }

    #[test]
    fn crosshairs_stay_in_their_ranges() {
        for row in 0..Crosshair::ROWS.len() {
            for step in [-1, 1] {
                let mut cross = Crosshair::default();
                for _ in 0..40 {
                    cross.change(row, step);
                    assert_eq!(cross, Crosshair::from_numbers(cross.numbers()));
                }
                // (they stop at the ends, or come round)
                let mut pixels = vec![0; 64 * 64 * 4];
                let c = &mut Canvas { pixels: &mut pixels, width: 64, height: 64, left: 32, top: 32 };
                cross.draw(c);
            }
        }
        assert_eq!(Crosshair::from_numbers([-9, 999, 0, 70, 5, -1]).numbers(), [0, 15, 1, 6, 1, 0]);
    }
}
