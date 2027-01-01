//! Player 1's console: typing in it, sliding it in and out, and its commands.
//! hud.rs draws it.

use bevy::{
    input::{
        keyboard::{Key, KeyboardInput},
        ButtonState,
    },
    prelude::*,
};

use crate::car::CAR_NAMES;
use crate::game::{Game, State};
use crate::hud::can_draw;
use crate::Running;

pub const PROMPT: &str = "p1@fnak3:~$ ";
const SLIDE: f32 = 0.25; // seconds to open or close
const MAX_LINES: usize = 100;
const MAX_INPUT: usize = 200;
/// The player who types here, and hosts
const HOST: usize = 0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ink {
    Plain,
    /// a command, after the prompt
    Typed,
    Error,
}

#[derive(Resource, Default)]
pub struct Console {
    pub open: bool,
    /// how far down it is, from 0 to 1, before easing
    slide: f32,
    blink: f32,
    pub input: String,
    /// where in it one types, in letters from the start
    pub cursor: usize,
    pub lines: Vec<(Ink, String)>,
    history: Vec<String>,
    /// which of them is being looked at; their number for none
    at: usize,
    /// keys pressed while it was open, and not let go since: not for the game
    taken: Vec<KeyCode>,
}

impl Console {
    /// How much of it is on screen, 0 to 1
    pub fn shown(&self) -> f32 {
        self.slide * self.slide * (3.0 - 2.0 * self.slide)
    }

    pub fn cursor_lit(&self) -> bool {
        self.blink % 1.0 < 0.5
    }

    /// Whether a key is the console's rather than the game's
    pub fn took(&self, code: KeyCode) -> bool {
        self.open || self.taken.contains(&code)
    }

    fn submit(&mut self, game: &mut Game) {
        let line = std::mem::take(&mut self.input);
        self.lines.push((Ink::Typed, format!("{PROMPT}{line}")));
        if !line.trim().is_empty() {
            match run(game, HOST, &line) {
                Ok(answer) => self.lines.push((Ink::Plain, answer)),
                Err(answer) => self.lines.push((Ink::Error, answer)),
            }
            if self.history.last() != Some(&line) {
                self.history.push(line);
            }
        }
        self.at = self.history.len();
        self.cursor = 0;
        let extra = self.lines.len().saturating_sub(MAX_LINES);
        self.lines.drain(..extra);
    }

    /// Where the letter at the cursor, or "before" letters earlier, starts
    fn byte(&self, before: usize) -> usize {
        let letter = self.input.char_indices().nth(self.cursor - before);
        letter.map_or(self.input.len(), |(i, _)| i)
    }

    /// Bring back the command before or after the one shown
    fn recall(&mut self, back: bool) {
        self.at = if back { self.at.saturating_sub(1) } else { (self.at + 1).min(self.history.len()) };
        self.input = self.history.get(self.at).cloned().unwrap_or_default();
        self.cursor = self.input.chars().count();
    }

    fn key(&mut self, event: &KeyboardInput, ctrl: bool, game: &mut Game) {
        // (F12 is Yakuake's, and the other one Counter-Strike's)
        if matches!(event.key_code, KeyCode::F12 | KeyCode::Backquote) {
            if !event.repeat {
                self.open = !self.open;
            }
            return;
        }
        if !self.open {
            return;
        }
        self.blink = 0.0;
        match &event.logical_key {
            Key::Escape => self.open = false,
            Key::Enter => self.submit(game),
            Key::Backspace if self.cursor > 0 => {
                self.input.remove(self.byte(1));
                self.cursor -= 1;
            }
            Key::Delete if self.cursor < self.input.chars().count() => {
                self.input.remove(self.byte(0));
            }
            Key::ArrowLeft => self.cursor = self.cursor.saturating_sub(1),
            Key::ArrowRight => self.cursor = (self.cursor + 1).min(self.input.chars().count()),
            Key::Home => self.cursor = 0,
            Key::End => self.cursor = self.input.chars().count(),
            Key::ArrowUp => self.recall(true),
            Key::ArrowDown => self.recall(false),
            _ if !ctrl => {
                let text = event.text.as_deref().unwrap_or_default();
                let room = MAX_INPUT.saturating_sub(self.input.chars().count());
                for c in text.chars().filter(|&c| can_draw(c)).take(room) {
                    self.input.insert(self.byte(0), c);
                    self.cursor += 1;
                }
            }
            _ => {}
        }
    }
}

/// Take the keyboard while the console is open, and move it along
pub fn update(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut events: MessageReader<KeyboardInput>,
    mut console: ResMut<Console>,
    mut game: ResMut<Running>,
) {
    console.taken.retain(|&code| keys.pressed(code));
    let ctrl = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
    for event in events.read().filter(|event| event.state == ButtonState::Pressed) {
        let was_open = console.open;
        console.key(event, ctrl, &mut game.0);
        if was_open && !console.taken.contains(&event.key_code) {
            console.taken.push(event.key_code);
        }
    }
    let step = time.delta_secs() / SLIDE;
    console.slide = (console.slide + if console.open { step } else { -step }).clamp(0.0, 1.0);
    console.blink += time.delta_secs();
}

/// The player called "name"
fn find_player(name: &str) -> Option<usize> {
    ["p1", "p2"].iter().position(|p| p.eq_ignore_ascii_case(name))
}

/// Carry out a command from player "who": what it answers, or what is wrong
pub fn run(game: &mut Game, who: usize, line: &str) -> Result<String, String> {
    let line = line.replace('"', " "); // (sv_cheats "1" works too)
    let words: Vec<&str> = line.split_whitespace().collect();
    let Some((&name, args)) = words.split_first() else { return Ok(String::new()) };
    let name = name.to_ascii_lowercase();
    match name.as_str() {
        "sv_cheats" | "host_cheats" => {
            let sv = name == "sv_cheats";
            let on = match args {
                [] => {
                    let now = if sv { game.sv_cheats } else { game.host_cheats };
                    return Ok(format!("{name} = {}", now as i32));
                }
                ["0"] => false,
                ["1"] => true,
                _ => return Err(format!("Usage: {name} 0 or {name} 1")),
            };
            if who != HOST {
                return Err(format!("Only the host can change {name}"));
            }
            if sv {
                game.set_cheats(on, game.host_cheats);
            } else {
                game.set_cheats(game.sv_cheats, on);
            }
            Ok(format!("{name} = {}", on as i32))
        }
        "noclip" => {
            let target = match args {
                [] => who,
                [player] => find_player(player).ok_or_else(|| format!("No player called {player}"))?,
                _ => return Err("Usage: noclip or noclip p2".into()),
            };
            if !game.may_cheat(who, target) {
                return Err(if who == HOST {
                    "Can't use cheat command noclip unless sv_cheats or host_cheats is 1".into()
                } else if target != who {
                    "Only the host can use noclip on others".into()
                } else {
                    "Can't use cheat command noclip unless sv_cheats is 1".into()
                });
            }
            let label = format!("p{}", target + 1);
            let player = &game.players[target];
            if game.state != State::Play {
                return Err("Can't use noclip outside a game".into());
            }
            if !player.is_playing() {
                return Err(format!("{label} is not playing"));
            }
            if player.hearts <= 0 {
                return Err(format!("{label} is dead"));
            }
            let on = !player.noclip;
            game.set_noclip(target, on);
            Ok(format!("noclip {} for {label}", if on { "ON" } else { "OFF" }))
        }
        "spawn" => {
            // "spawn car 1", "spawn car renault" or "spawn renault"
            let known = |name: &str| CAR_NAMES.iter().position(|car| car.eq_ignore_ascii_case(name));
            let kind = match args {
                [car, name] if car.eq_ignore_ascii_case("car") && known(name).is_some() => {
                    known(name).unwrap_or_default()
                }
                [car, number] if car.eq_ignore_ascii_case("car") => {
                    let number: Option<usize> = number.parse().ok();
                    number
                        .and_then(|n| n.checked_sub(1))
                        .filter(|&n| n < CAR_NAMES.len())
                        .ok_or_else(|| format!("No such car: there are 1 to {}", CAR_NAMES.len()))?
                }
                [car] if !car.eq_ignore_ascii_case("car") => {
                    known(car).ok_or_else(|| format!("Nothing called {car} to spawn"))?
                }
                _ => return Err("Usage: spawn car 1 or spawn renault".into()),
            };
            if !game.may_cheat(who, who) {
                return Err("Can't use cheat command spawn unless sv_cheats is 1".into());
            }
            if game.state != State::Play || !game.players[who].is_playing() {
                return Err("Can't use spawn outside a game".into());
            }
            if game.players[who].hearts <= 0 {
                return Err("The dead can't spawn cars".into());
            }
            game.spawn_car(who, kind)?;
            Ok(format!("Spawned {}", CAR_NAMES[kind]))
        }
        _ => Err(format!("Unknown command: {name}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::GameData;
    use crate::game::{CROSS, START};

    /// Both players in the world
    fn playing() -> Game {
        let mut g = Game::new(GameData::shared());
        for held in [[CROSS, 0], [CROSS, 0], [0, START], [0, CROSS]] {
            g.tick(held);
            g.tick([0; 2]);
        }
        assert!(g.players.iter().all(|p| p.is_playing()));
        g
    }

    fn flying(g: &Game) -> [bool; 2] {
        [g.players[0].noclip, g.players[1].noclip]
    }

    #[test]
    fn noclip_needs_cheats() {
        let mut g = playing();
        for (who, line) in [(0, "noclip"), (0, "noclip p2"), (1, "noclip"), (1, "sv_cheats 1")] {
            assert!(run(&mut g, who, line).is_err(), "{who} {line}");
        }
        assert_eq!(flying(&g), [false; 2]);
    }

    #[test]
    fn sv_cheats_is_for_everybody() {
        let mut g = playing();
        run(&mut g, 0, "sv_cheats 1").unwrap();
        run(&mut g, 0, "noclip").unwrap();
        run(&mut g, 1, "noclip").unwrap();
        assert_eq!(flying(&g), [true; 2]);
        // only the host does it for others
        assert!(run(&mut g, 1, "noclip p1").is_err());
        run(&mut g, 0, "noclip P2").unwrap();
        assert_eq!(flying(&g), [true, false]);
        run(&mut g, 0, "sv_cheats \"0\"").unwrap();
        assert_eq!(flying(&g), [false; 2]);
        assert!(run(&mut g, 0, "noclip").is_err());
    }

    #[test]
    fn host_cheats_is_for_the_host() {
        let mut g = playing();
        run(&mut g, 0, "host_cheats 1").unwrap();
        assert!(run(&mut g, 1, "noclip").is_err());
        run(&mut g, 0, "noclip").unwrap();
        run(&mut g, 0, "noclip p2").unwrap();
        assert_eq!(flying(&g), [true; 2]);
        assert!(run(&mut g, 1, "noclip").is_err());
    }

    #[test]
    fn spawn_makes_a_car() {
        let mut g = playing();
        assert!(run(&mut g, 0, "spawn car 1").is_err());
        run(&mut g, 0, "sv_cheats 1").unwrap();
        run(&mut g, 0, "spawn car 1").unwrap();
        run(&mut g, 0, "spawn Renault").unwrap();
        run(&mut g, 0, "spawn car renault").unwrap();
        assert_eq!(g.cars.len(), 3);
        for line in ["spawn", "spawn car bike", "spawn car", "spawn car 0", "spawn car 2", "spawn bike"] {
            assert!(run(&mut g, 0, line).is_err(), "{line}");
        }
        assert_eq!(g.cars.len(), 3);
    }

    #[test]
    fn nonsense_is_refused() {
        let mut g = playing();
        run(&mut g, 0, "sv_cheats 1").unwrap();
        for line in ["fly", "sv_cheats 2", "noclip bob", "noclip p1 p2"] {
            assert!(run(&mut g, 0, line).is_err(), "{line}");
        }
        assert_eq!(run(&mut g, 0, "sv_cheats").unwrap(), "sv_cheats = 1");
    }

    /// Press a key and let it go again, as the keyboard would
    fn tap(app: &mut App, key_code: KeyCode, logical_key: Key, text: Option<&str>) {
        for state in [ButtonState::Pressed, ButtonState::Released] {
            app.world_mut().write_message(KeyboardInput {
                key_code,
                logical_key: logical_key.clone(),
                state,
                text: text.map(Into::into),
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            match state {
                ButtonState::Pressed => keys.press(key_code),
                ButtonState::Released => keys.release(key_code),
            }
            app.update();
        }
    }

    fn type_in(app: &mut App, text: &str) {
        for c in text.chars() {
            let c = c.to_string();
            tap(app, KeyCode::KeyA, Key::Character(c.as_str().into()), Some(&c));
        }
    }

    #[test]
    fn keys_open_type_and_close() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Console>()
            .add_message::<KeyboardInput>()
            .insert_resource(Running(playing()))
            .add_systems(Update, update);
        type_in(&mut app, "x"); // (closed: not for it)
        tap(&mut app, KeyCode::Backquote, Key::Character("`".into()), Some("`"));
        assert!(app.world().resource::<Console>().open);
        type_in(&mut app, "sv_cheats 12");
        tap(&mut app, KeyCode::Backspace, Key::Backspace, Some("\u{8}"));
        assert_eq!(app.world().resource::<Console>().input, "sv_cheats 1");
        tap(&mut app, KeyCode::Enter, Key::Enter, Some("\r"));
        assert!(app.world().resource::<Running>().0.sv_cheats);
        tap(&mut app, KeyCode::ArrowUp, Key::ArrowUp, None);
        assert_eq!(app.world().resource::<Console>().input, "sv_cheats 1");

        // typing in the middle
        let left = |app: &mut App| tap(app, KeyCode::ArrowLeft, Key::ArrowLeft, None);
        left(&mut app);
        left(&mut app);
        type_in(&mut app, "xy");
        assert_eq!(app.world().resource::<Console>().input, "sv_cheatsxy 1");
        tap(&mut app, KeyCode::Backspace, Key::Backspace, None);
        tap(&mut app, KeyCode::Delete, Key::Delete, None);
        assert_eq!(app.world().resource::<Console>().input, "sv_cheatsx1");
        for _ in 0..20 {
            left(&mut app);
        }
        tap(&mut app, KeyCode::Backspace, Key::Backspace, None); // (nothing there)
        tap(&mut app, KeyCode::ArrowRight, Key::ArrowRight, None);
        type_in(&mut app, "-");
        assert_eq!(app.world().resource::<Console>().input, "s-v_cheatsx1");

        // the Esc that closes it does not reach the game until pressed again
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Escape);
        app.world_mut().write_message(KeyboardInput {
            key_code: KeyCode::Escape,
            logical_key: Key::Escape,
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        app.update();
        app.update();
        let console = app.world().resource::<Console>();
        assert!(!console.open && console.took(KeyCode::Escape) && !console.took(KeyCode::KeyW));
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::Escape);
        app.update();
        assert!(!app.world().resource::<Console>().took(KeyCode::Escape));
    }
}
