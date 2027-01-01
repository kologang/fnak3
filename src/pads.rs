//! Which gamepad is whose, and the menu to change it, which holding Select opens.
//! main.rs reads the buttons and hud.rs draws the menu.

use bevy::prelude::*;

use crate::game::{BACK, CIRCLE, CROSS, DOWN, LEFT, RIGHT, SELECT, UP};

/// Seconds to hold Select for the menu. Let go sooner, it is an ordinary press
const HOLD: f32 = 0.6;

/// Buttons down, and those pressed since the last frame
pub type Buttons = (u32, u32);

struct Pad {
    id: Entity,
    /// what kind it is, and which of that kind: "054c:09cc#0"
    name: String,
    /// how long Select has been down
    select: f32,
    /// buttons that were down when the menu closed, until they are let go
    blocked: u32,
}

#[derive(Resource, Default)]
pub struct Pads {
    /// the gamepad of each player
    slots: [Option<Entity>; 2],
    /// all that are connected, in the order they came
    pads: Vec<Pad>,
    /// the row chosen in the menu, while it is open
    menu: Option<usize>,
    keys_blocked: u32,
    /// the names of those chosen for the players in the menu, now or in an
    /// earlier run
    chosen: [Option<String>; 2],
    changed: bool,
}

impl Pads {
    /// With the gamepads that were chosen in an earlier run
    pub fn new(chosen: [Option<String>; 2]) -> Pads {
        Pads { chosen, ..default() }
    }

    /// The gamepads chosen for the players, if that has changed since last asked
    pub fn changes(&mut self) -> Option<[Option<String>; 2]> {
        std::mem::take(&mut self.changed).then(|| self.chosen.clone())
    }

    pub fn of_player(&self, player: usize) -> Option<Entity> {
        self.slots[player]
    }

    pub fn menu(&self) -> Option<usize> {
        self.menu
    }

    /// The player each gamepad belongs to, in the order of the menu's rows
    pub fn owners(&self) -> impl Iterator<Item = Option<usize>> + '_ {
        self.pads.iter().map(|pad| self.owner(pad.id))
    }

    fn owner(&self, id: Entity) -> Option<usize> {
        self.slots.iter().position(|&slot| slot == Some(id))
    }

    /// Give a gamepad to a player. The one they had goes where this one was
    fn assign(&mut self, id: Entity, player: usize) {
        if let Some(old) = self.owner(id) {
            self.slots.swap(old, player);
        } else {
            self.slots[player] = Some(id);
        }
    }

    /// The same, by hand: to be remembered
    fn choose(&mut self, id: Entity, player: usize) {
        self.assign(id, player);
        let name = |id| self.pads.iter().find(|pad| Some(pad.id) == id).map(|pad| pad.name.clone());
        self.chosen = self.slots.map(name);
        self.changed = true;
    }

    /// Forget the gamepads that have gone, and give new ones to the player they
    /// were chosen for, or to whoever has none. "kind" tells what a gamepad is
    pub fn connect(&mut self, now: &[(Entity, Buttons)], kind: impl Fn(Entity) -> String) {
        let here = |id: Entity| now.iter().any(|n| n.0 == id);
        let chosen = self.menu.and_then(|row| self.pads.get(row)).map(|pad| pad.id);
        self.pads.retain(|pad| here(pad.id));
        for slot in &mut self.slots {
            *slot = slot.filter(|&id| here(id));
        }
        for &(id, _) in now {
            if self.pads.iter().all(|pad| pad.id != id) {
                // (gamepads of one kind are told apart only by their order)
                let kind = kind(id);
                let name = (0..)
                    .map(|n| format!("{kind}#{n}"))
                    .find(|name| self.pads.iter().all(|pad| pad.name != *name))
                    .unwrap();
                let wanted = self.chosen.iter().position(|c| c.as_ref() == Some(&name));
                self.pads.push(Pad { id, name, select: 0.0, blocked: 0 });
                if let Some(player) = wanted {
                    // somebody else's that had filled in moves over
                    let other = self.slots[player].replace(id);
                    self.slots[1 - player] = self.slots[1 - player].or(other);
                } else if let Some(free) = self.slots.iter_mut().find(|slot| slot.is_none()) {
                    *free = Some(id);
                }
            }
        }
        if self.menu.is_some() {
            let row = self.pads.iter().position(|pad| Some(pad.id) == chosen).unwrap_or(0);
            self.menu = (!self.pads.is_empty()).then_some(row);
        }
    }

    /// Take a frame's buttons, from the gamepads and from the keyboard: each
    /// player's, or None while the menu has them
    pub fn update(&mut self, dt: f32, now: &[(Entity, Buttons)], keys: Buttons) -> Option<[Buttons; 2]> {
        self.keys_blocked &= keys.0;
        let keys = (keys.0 & !self.keys_blocked, keys.1 & !self.keys_blocked);

        let was_open = self.menu.is_some();
        let mut players = [keys, (0, 0)];
        let mut pressed = keys.1; // by anybody, for the menu
        for row in 0..self.pads.len() {
            let pad = &mut self.pads[row];
            let (held, tapped) = now.iter().find(|n| n.0 == pad.id).map_or((0, 0), |n| n.1);
            pad.blocked &= held;
            let (held, mut tapped) = (held & !pad.blocked, tapped & !pad.blocked);
            pressed |= tapped;

            // Only letting go of Select tells a press from holding it
            let select = (held | tapped) & SELECT != 0;
            if select {
                pad.select += dt;
            }
            let long = pad.select >= HOLD;
            let short = pad.select > 0.0 && !long && held & SELECT == 0;
            if held & SELECT == 0 {
                pad.select = 0.0;
            }
            tapped = tapped & !SELECT | if short { SELECT } else { 0 };
            let id = pad.id;
            if long && held & SELECT != 0 && self.menu.is_none() {
                self.menu = Some(row);
            }
            if let Some(player) = self.owner(id) {
                players[player].0 |= held & !SELECT;
                players[player].1 |= tapped;
            }
        }

        if was_open {
            self.use_menu(pressed);
            if self.menu.is_none() {
                // What closed it is not for the game
                self.keys_blocked = keys.0;
                for pad in &mut self.pads {
                    pad.blocked = now.iter().find(|n| n.0 == pad.id).map_or(0, |n| n.1 .0);
                    pad.select = 0.0;
                }
                return Some([(0, 0); 2]);
            }
        }
        self.menu.is_none().then_some(players)
    }

    /// Open the menu without holding Select, or close it
    pub fn toggle_menu(&mut self) {
        self.menu = if self.menu.is_none() && !self.pads.is_empty() { Some(0) } else { None };
    }

    /// Give the gamepad of a row to a player
    pub fn click(&mut self, row: usize, player: usize) {
        if let Some(id) = self.pads.get(row).map(|pad| pad.id) {
            self.menu = Some(row);
            self.choose(id, player);
        }
    }

    fn use_menu(&mut self, pressed: u32) {
        let (Some(row), count) = (self.menu, self.pads.len()) else { return };
        if pressed & (CROSS | CIRCLE | SELECT | BACK) != 0 {
            self.menu = None;
        } else if pressed & UP != 0 {
            self.menu = Some(row.saturating_sub(1));
        } else if pressed & DOWN != 0 {
            self.menu = Some((row + 1).min(count - 1));
        } else if pressed & LEFT != 0 {
            self.choose(self.pads[row].id, 0);
        } else if pressed & RIGHT != 0 {
            self.choose(self.pads[row].id, 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Buttons = (0, 0);
    const FRAME: f32 = 0.1;

    fn ids() -> [Entity; 3] {
        [1, 2, 3].map(|i| Entity::from_raw_u32(i).unwrap())
    }

    fn frame(p: &mut Pads, now: &[(Entity, Buttons)], keys: Buttons) -> Option<[Buttons; 2]> {
        p.connect(now, |_| "pad".into());
        p.update(FRAME, now, keys)
    }

    /// A frame with "buttons" newly pressed on one of "count" gamepads
    fn press(p: &mut Pads, count: usize, pad: usize, buttons: u32) -> Option<[Buttons; 2]> {
        let mut now: Vec<_> = ids()[..count].iter().map(|&id| (id, NONE)).collect();
        now[pad].1 = (buttons, buttons);
        frame(p, &now, NONE)
    }

    fn rest(p: &mut Pads, count: usize) -> Option<[Buttons; 2]> {
        press(p, count, 0, 0)
    }

    fn open(p: &mut Pads, count: usize, pad: usize) {
        press(p, count, pad, SELECT);
        let mut now: Vec<_> = ids()[..count].iter().map(|&id| (id, NONE)).collect();
        now[pad].1 = (SELECT, 0); // (pressed once, and kept down)
        for _ in 0..8 {
            frame(p, &now, NONE);
        }
        assert_eq!(p.menu(), Some(pad));
        assert!(rest(p, count).is_none());
    }

    fn owners(p: &Pads) -> Vec<Option<usize>> {
        p.owners().collect()
    }

    #[test]
    fn changing_one_gamepad_moves_the_other() {
        let mut p = Pads::default();
        rest(&mut p, 2);
        assert_eq!(owners(&p), [Some(0), Some(1)]);
        open(&mut p, 2, 1);
        press(&mut p, 2, 1, LEFT);
        assert_eq!(owners(&p), [Some(1), Some(0)]);
        press(&mut p, 2, 1, LEFT); // (already there)
        assert_eq!(owners(&p), [Some(1), Some(0)]);

        // the button that closes it does nothing in the game until pressed again
        assert_eq!(press(&mut p, 2, 1, CIRCLE), Some([NONE; 2]));
        assert!(p.menu().is_none());
        assert_eq!(press(&mut p, 2, 1, CIRCLE), Some([NONE; 2]));
        rest(&mut p, 2);
        assert_eq!(press(&mut p, 2, 1, CIRCLE), Some([(CIRCLE, CIRCLE), NONE]));
        assert_eq!(press(&mut p, 2, 0, CROSS), Some([NONE, (CROSS, CROSS)]));
    }

    #[test]
    fn a_short_select_still_reaches_the_game() {
        let mut p = Pads::default();
        rest(&mut p, 2);
        assert_eq!(press(&mut p, 2, 1, SELECT), Some([NONE; 2]));
        assert_eq!(rest(&mut p, 2), Some([NONE, (0, SELECT)]));
        assert_eq!(rest(&mut p, 2), Some([NONE; 2]));
        // but not the one that opens the menu, nor the one that closes it
        open(&mut p, 2, 0);
        assert_eq!(press(&mut p, 2, 0, SELECT), Some([NONE; 2]));
        assert_eq!(rest(&mut p, 2), Some([NONE; 2]));
        assert!(p.menu().is_none());
    }

    #[test]
    fn a_lone_gamepad_can_be_player_2s() {
        let mut p = Pads::default();
        rest(&mut p, 1);
        open(&mut p, 1, 0);
        press(&mut p, 1, 0, RIGHT);
        assert_eq!((p.of_player(0), p.of_player(1)), (None, Some(ids()[0])));
        // the keyboard's Esc closes the menu, without leaving the game
        let now = [(ids()[0], NONE)];
        assert_eq!(frame(&mut p, &now, (BACK, BACK)), Some([NONE; 2]));
        assert_eq!(frame(&mut p, &now, (BACK, 0)), Some([NONE; 2]));
        // the next one to come is player 1's
        rest(&mut p, 2);
        assert_eq!(owners(&p), [Some(1), Some(0)]);
    }

    #[test]
    fn the_choice_is_remembered() {
        let [a, b, c] = ids();
        let kind = |id| if id == a { "a" } else { "b" }.to_string();
        let mut p = Pads::default();
        let both = [(a, NONE), (b, NONE)];
        p.connect(&both, kind);
        assert!(p.changes().is_none());
        p.menu = Some(0);
        p.use_menu(RIGHT);
        let chosen = p.changes().unwrap();
        assert_eq!(chosen, [Some("b#0".into()), Some("a#0".into())]);
        assert!(p.changes().is_none());

        // the next run, whichever comes first
        for order in [[0, 1], [1, 0]] {
            let mut p = Pads::new(chosen.clone());
            p.connect(&[both[order[0]]], kind);
            p.connect(&[both[order[0]], both[order[1]]], kind);
            assert_eq!(p.slots, [Some(b), Some(a)]);
        }
        // one that filled in makes way
        let mut p = Pads::new(chosen);
        let other = |id| if id == c { "c".into() } else { kind(id) };
        p.connect(&[(c, NONE)], other);
        assert_eq!(p.slots, [Some(c), None]);
        p.connect(&[(c, NONE), (b, NONE)], other);
        assert_eq!(p.slots, [Some(b), Some(c)]);
    }

    #[test]
    fn a_third_gamepad_takes_a_place() {
        let mut p = Pads::default();
        rest(&mut p, 3);
        assert_eq!(owners(&p), [Some(0), Some(1), None]);
        open(&mut p, 3, 2);
        press(&mut p, 3, 2, RIGHT);
        assert_eq!(owners(&p), [Some(0), None, Some(1)]);
        // unplugging them all closes the menu
        assert!(frame(&mut p, &[], NONE).is_some());
    }
}
