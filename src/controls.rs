//! Which keys and mouse buttons do what in the world, as chosen in the options.
//! In the menus the arrows, Space, Enter, Esc and Backspace always work as well, so
//! that no choice can lock anybody out.

use bevy::prelude::{KeyCode, MouseButton};

use crate::game::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Input {
    Key(KeyCode),
    Mouse(MouseButton),
}

use Input::{Key, Mouse};
use KeyCode::*;

/// What can be done, in the order of the menu
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Do {
    Forward,
    Backward,
    Left,
    Right,
    Jump,
    Run,
    Fire,
    Aim,
    Reload,
    Drop,
    Down,
    Items,
    Door,
    Use,
    View,
    Behind,
    Noclip,
    Hud,
    Legend,
    Spawn,
    No,
    Menu,
    Console,
    Full,
}

/// How many keys each can have
pub const SLOTS: usize = 3;
pub const COUNT: usize = 24;

/// Its name in the menu, the button it is for the game (0 if it is not the game's),
/// and its keys at first
const ACTIONS: [(Do, &str, u32, [Option<Input>; SLOTS]); COUNT] = [
    (Do::Forward, "FORWARD", UP, [Some(Key(KeyW)), Some(Key(ArrowUp)), None]),
    (Do::Backward, "BACKWARD", DOWN, [Some(Key(KeyS)), Some(Key(ArrowDown)), None]),
    (Do::Left, "LEFT", LEFT, [Some(Key(KeyA)), Some(Key(ArrowLeft)), None]),
    (Do::Right, "RIGHT", RIGHT, [Some(Key(KeyD)), Some(Key(ArrowRight)), None]),
    // the handbrake in a car, nitro, and the truck's guns are these too
    (Do::Jump, "JUMP/BRAKE", JUMP, [Some(Key(Space)), None, None]),
    (Do::Run, "RUN/NITRO", RUN, [Some(Key(ShiftLeft)), Some(Key(ShiftRight)), None]),
    (Do::Fire, "FIRE", FIRE, [Some(Mouse(MouseButton::Left)), Some(Key(Enter)), None]),
    (Do::Aim, "AIM/WHEELIE", AIM, [Some(Mouse(MouseButton::Right)), None, None]),
    (Do::Reload, "RELOAD", REFILL, [Some(Key(KeyR)), None, None]),
    (Do::Drop, "DROP WEAPON", DROP, [Some(Key(KeyG)), None, None]),
    (Do::Down, "FLY DOWN/AIM", DUCK, [Some(Key(ControlLeft)), Some(Key(ControlRight)), None]),
    (Do::Items, "ITEMS", ITEMS, [Some(Key(Tab)), None, None]),
    (Do::Door, "CAR DOOR", DOOR, [Some(Key(KeyF)), None, None]),
    (Do::Use, "USE", USE, [Some(Key(KeyE)), None, None]),
    (Do::View, "VIEW", VIEW, [Some(Key(KeyC)), None, None]),
    (Do::Behind, "LOOK BACK", L1, [Some(Key(KeyQ)), None, None]),
    (Do::Noclip, "NOCLIP", NOCLIP, [Some(Key(KeyV)), None, None]),
    (Do::Hud, "HUD", INFO, [Some(Key(KeyH)), None, None]),
    (Do::Legend, "KEY HELP", LEGEND, [Some(Key(KeyL)), None, None]),
    // (F1 is yes too, while there is a vote)
    (Do::Spawn, "SPAWN/YES", SPAWN, [Some(Key(F1)), None, None]),
    (Do::No, "VOTE NO", NO, [Some(Key(F2)), None, None]),
    (Do::Menu, "MENU", BACK, [Some(Key(Backspace)), None, None]),
    (Do::Console, "CONSOLE", 0, [Some(Key(Backquote)), None, None]),
    (Do::Full, "FULL SCREEN", 0, [Some(Key(F11)), None, None]),
];

/// What always works in the menus
const IN_MENUS: [(KeyCode, u32); 8] = [
    (ArrowUp, UP),
    (ArrowDown, DOWN),
    (ArrowLeft, LEFT),
    (ArrowRight, RIGHT),
    (Space, JUMP),
    (Enter, FIRE),
    (Escape, BACK),
    (Backspace, BACK),
];

/// Every key that can be chosen, as it is shown and saved. Esc is not one: it always
/// opens the menu. Nor is Delete, which takes a key away
const NAMES: [(Input, &str); 107] = [
    (Key(KeyA), "A"),
    (Key(KeyB), "B"),
    (Key(KeyC), "C"),
    (Key(KeyD), "D"),
    (Key(KeyE), "E"),
    (Key(KeyF), "F"),
    (Key(KeyG), "G"),
    (Key(KeyH), "H"),
    (Key(KeyI), "I"),
    (Key(KeyJ), "J"),
    (Key(KeyK), "K"),
    (Key(KeyL), "L"),
    (Key(KeyM), "M"),
    (Key(KeyN), "N"),
    (Key(KeyO), "O"),
    (Key(KeyP), "P"),
    (Key(KeyQ), "Q"),
    (Key(KeyR), "R"),
    (Key(KeyS), "S"),
    (Key(KeyT), "T"),
    (Key(KeyU), "U"),
    (Key(KeyV), "V"),
    (Key(KeyW), "W"),
    (Key(KeyX), "X"),
    (Key(KeyY), "Y"),
    (Key(KeyZ), "Z"),
    (Key(Digit0), "0"),
    (Key(Digit1), "1"),
    (Key(Digit2), "2"),
    (Key(Digit3), "3"),
    (Key(Digit4), "4"),
    (Key(Digit5), "5"),
    (Key(Digit6), "6"),
    (Key(Digit7), "7"),
    (Key(Digit8), "8"),
    (Key(Digit9), "9"),
    (Key(F1), "F1"),
    (Key(F2), "F2"),
    (Key(F3), "F3"),
    (Key(F4), "F4"),
    (Key(F5), "F5"),
    (Key(F6), "F6"),
    (Key(F7), "F7"),
    (Key(F8), "F8"),
    (Key(F9), "F9"),
    (Key(F10), "F10"),
    (Key(F11), "F11"),
    (Key(F12), "F12"),
    (Key(ArrowUp), "UP"),
    (Key(ArrowDown), "DOWN"),
    (Key(ArrowLeft), "LEFT"),
    (Key(ArrowRight), "RIGHT"),
    (Key(Space), "SPACE"),
    (Key(Enter), "ENTER"),
    (Key(Tab), "TAB"),
    (Key(Backspace), "BACKSP"),
    (Key(ShiftLeft), "L SHIFT"),
    (Key(ShiftRight), "R SHIFT"),
    (Key(ControlLeft), "L CTRL"),
    (Key(ControlRight), "R CTRL"),
    (Key(AltLeft), "L ALT"),
    (Key(AltRight), "R ALT"),
    (Key(SuperLeft), "L WIN"),
    (Key(SuperRight), "R WIN"),
    (Key(ContextMenu), "APP"),
    (Key(CapsLock), "CAPS"),
    (Key(Insert), "INS"),
    (Key(Home), "HOME"),
    (Key(End), "END"),
    (Key(PageUp), "PG UP"),
    (Key(PageDown), "PG DOWN"),
    (Key(Pause), "PAUSE"),
    (Key(ScrollLock), "SCROLL"),
    (Key(Backquote), "`"),
    (Key(Minus), "MINUS"),
    (Key(Equal), "="),
    (Key(BracketLeft), "["),
    (Key(BracketRight), "]"),
    (Key(Backslash), "BACKSL"),
    (Key(IntlBackslash), "BACKSL2"),
    (Key(Semicolon), ";"),
    (Key(Quote), "'"),
    (Key(Comma), ","),
    (Key(Period), "."),
    (Key(Slash), "/"),
    (Key(NumLock), "NUMLOCK"),
    (Key(Numpad0), "NUM 0"),
    (Key(Numpad1), "NUM 1"),
    (Key(Numpad2), "NUM 2"),
    (Key(Numpad3), "NUM 3"),
    (Key(Numpad4), "NUM 4"),
    (Key(Numpad5), "NUM 5"),
    (Key(Numpad6), "NUM 6"),
    (Key(Numpad7), "NUM 7"),
    (Key(Numpad8), "NUM 8"),
    (Key(Numpad9), "NUM 9"),
    (Key(NumpadAdd), "NUM +"),
    (Key(NumpadSubtract), "NUM -"),
    (Key(NumpadMultiply), "NUM *"),
    (Key(NumpadDivide), "NUM /"),
    (Key(NumpadDecimal), "NUM ."),
    (Key(NumpadEnter), "NUM ENT"),
    (Mouse(MouseButton::Left), "L MOUSE"),
    (Mouse(MouseButton::Right), "R MOUSE"),
    (Mouse(MouseButton::Middle), "M MOUSE"),
    (Mouse(MouseButton::Back), "MOUSE 4"),
    (Mouse(MouseButton::Forward), "MOUSE 5"),
];

fn name_of(input: Input) -> Option<&'static str> {
    NAMES.iter().find(|n| n.0 == input).map(|n| n.1)
}

/// F1 and so on, which type nothing
pub fn types_nothing(code: KeyCode) -> bool {
    name_of(Key(code)).is_some_and(|name| name.len() > 1 && name.starts_with('F'))
}

#[derive(Clone, PartialEq, Debug)]
pub struct Controls {
    keys: [[Option<Input>; SLOTS]; COUNT],
}

impl Default for Controls {
    fn default() -> Controls {
        Controls { keys: ACTIONS.map(|a| a.3) }
    }
}

impl Controls {
    pub fn action(row: usize) -> &'static str {
        ACTIONS[row].1
    }

    /// What is in a slot, as it is shown
    pub fn shown(&self, row: usize, slot: usize) -> &'static str {
        self.keys[row][slot].and_then(name_of).unwrap_or("-")
    }

    /// Whether a key does something
    pub fn is(&self, what: Do, code: KeyCode) -> bool {
        self.keys[what as usize].contains(&Some(Key(code)))
    }

    /// The first key for something, short, for the help on the screen
    pub fn key(&self, what: Do) -> &'static str {
        let first = self.keys[what as usize].into_iter().flatten().next();
        let name = first.and_then(name_of).unwrap_or("-");
        match name.get(2..) {
            // (left or right does not matter there)
            Some(rest @ ("SHIFT" | "CTRL" | "ALT")) => rest,
            _ => name,
        }
    }

    /// The four to walk with, together
    pub fn walk(&self) -> String {
        let all = [Do::Forward, Do::Left, Do::Backward, Do::Right].map(|what| self.key(what));
        if all.iter().all(|name| name.len() == 1) {
            all.concat()
        } else if all == ["UP", "LEFT", "DOWN", "RIGHT"] {
            "ARROWS".into()
        } else {
            "KEYS".into()
        }
    }

    /// Put a key in a slot, or nothing. No other can have it then. False if it cannot
    /// be chosen for that
    pub fn set(&mut self, row: usize, slot: usize, input: Option<Input>) -> bool {
        if let Some(input) = input {
            // (those two are not the game's, and only listen to the keyboard)
            let keyboard_only = ACTIONS[row].2 == 0 && matches!(input, Mouse(_));
            if name_of(input).is_none() || keyboard_only {
                return false;
            }
            for other in self.keys.iter_mut().flatten().filter(|other| **other == Some(input)) {
                *other = None;
            }
        }
        self.keys[row][slot] = input;
        true
    }

    /// The game's buttons that a key or mouse button is, in a menu or in the world
    pub fn buttons(&self, input: Input, menu: bool) -> u32 {
        if let Some(fixed) = IN_MENUS.iter().find(|fixed| Key(fixed.0) == input) {
            if menu || fixed.0 == Escape {
                return fixed.1;
            }
        }
        let has = |row: &usize| self.keys[*row].contains(&Some(input));
        (0..COUNT).filter(has).fold(0, |all, row| all | ACTIONS[row].2)
    }

    /// As lines of the settings, if anything has been changed
    pub fn save(&self) -> String {
        if *self == Controls::default() {
            return String::new();
        }
        let line = |row: usize| {
            let keys = [0, 1, 2].map(|slot| self.shown(row, slot)).join(" | ");
            format!("key {}={keys}\n", ACTIONS[row].1.to_lowercase())
        };
        (0..COUNT).map(line).collect()
    }

    /// Read one of those lines. What it does not know stays empty
    pub fn load(&mut self, action: &str, keys: &str) {
        // (that one had a shorter name at first)
        let action = if action == "aim" { "aim/wheelie" } else { action };
        let Some(row) = ACTIONS.iter().position(|a| a.1.to_lowercase() == action) else { return };
        self.keys[row] = [None; SLOTS];
        for (slot, name) in keys.split('|').take(SLOTS).enumerate() {
            if let Some((input, _)) = NAMES.into_iter().find(|n| n.1 == name.trim()) {
                self.set(row, slot, Some(input));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hud::can_draw;

    #[test]
    fn the_tables_are_sound() {
        for (row, action) in ACTIONS.iter().enumerate() {
            assert!(action.0 as usize == row && action.1.len() <= 12, "{}", action.1);
            assert!(action.3.iter().flatten().all(|&input| name_of(input).is_some()));
        }
        let all = NAMES;
        for (i, (input, name)) in all.iter().enumerate() {
            assert!(name.len() <= 7 && name.chars().all(can_draw) && !name.contains('|'), "{name}");
            assert!(all[..i].iter().all(|other| other.0 != *input && other.1 != *name), "{name}");
        }
        assert!(name_of(Key(Escape)).is_none() && name_of(Key(Delete)).is_none());
        assert!(types_nothing(F11) && !types_nothing(KeyF) && !types_nothing(Backquote));
    }

    #[test]
    fn three_keys_can_do_the_same() {
        let mut c = Controls::default();
        assert!(c.set(Do::Jump as usize, 1, Some(Key(KeyJ))));
        assert!(c.set(Do::Jump as usize, 2, Some(Mouse(MouseButton::Middle))));
        for input in [Key(Space), Key(KeyJ), Mouse(MouseButton::Middle)] {
            assert_eq!(c.buttons(input, false), JUMP);
        }
        // a key has one thing to do
        assert!(c.set(Do::Door as usize, 0, Some(Key(Space))));
        assert!(c.buttons(Key(Space), false) == DOOR && c.buttons(Key(KeyF), false) == 0);
        assert!(c.key(Do::Jump) == "J" && c.key(Do::Door) == "SPACE");
        // the menus still work
        assert!(c.buttons(Key(Space), true) == JUMP && c.buttons(Key(Escape), false) == BACK);
        assert!(!c.set(Do::Jump as usize, 0, Some(Key(Escape))));
        assert!(!c.set(Do::Console as usize, 0, Some(Mouse(MouseButton::Left))));
        assert!(c.set(Do::Jump as usize, 1, None) && c.buttons(Key(KeyJ), false) == 0);
        assert!(c.walk() == "WASD" && c.key(Do::Run) == "SHIFT");
    }

    #[test]
    fn they_are_saved_as_text() {
        let mut c = Controls::default();
        assert!(c.save().is_empty());
        c.set(Do::Jump as usize, 2, Some(Key(Equal)));
        c.set(Do::Items as usize, 0, None);
        let text = c.save();
        let mut again = Controls::default();
        for line in text.lines() {
            let (key, value) = line.split_once('=').unwrap();
            again.load(key.strip_prefix("key ").unwrap(), value);
        }
        assert_eq!(again, c, "{text}");
        again.load("jump/brake", "nonsense | K | | L | M");
        assert!(again.key(Do::Jump) == "K" && again.buttons(Key(KeyM), false) == 0);
        again.load("nothing", "K");
    }
}
