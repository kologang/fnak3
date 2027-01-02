//! Player 1's console: typing in it, sliding it in and out, and its commands.
//! hud.rs draws it.

use bevy::{
    clipboard::{Clipboard, ClipboardRead},
    input::{
        keyboard::{Key, KeyboardInput},
        mouse::{MouseScrollUnit, MouseWheel},
        ButtonState,
    },
    prelude::*,
};
use bevy_psx::prelude::PsxRenderSettings;

use crate::car::{CAR_NAMES, FOUR_WHEELED};
use crate::controls::{types_nothing, Do};
use crate::game::{in_name, Game, Player, State, MAX_NAME, PISTOL, PLAYERS, RPG};
use crate::hud::{can_draw, console_rows};
use crate::paint::{colour, COLOURS};
use crate::Running;

/// After the name of the player who types
pub const PROMPT: &str = "@kologang:~$ ";
const SLIDE: f32 = 0.25; // seconds to open or close
const MAX_LINES: usize = 500;
/// Rows for each step of the mouse wheel
const WHEEL: f32 = 3.0;
/// The credits' pixels for each of those rows
const CREDITS_WHEEL: f32 = 8.0;
const MAX_INPUT: usize = 200;
const MAX_ADDRESS: usize = 40;
/// The player who types here, and hosts
const HOST: usize = 0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ink {
    Plain,
    /// a command, after the prompt
    Typed,
    Error,
}

/// A line of text being typed
#[derive(Default)]
pub struct Line {
    pub text: String,
    /// where in it one types, in letters from the start
    pub cursor: usize,
}

impl Line {
    pub fn new(text: &str) -> Line {
        Line { text: text.into(), cursor: text.chars().count() }
    }

    /// Where the letter at the cursor, or "before" letters earlier, starts
    fn byte(&self, before: usize) -> usize {
        let letter = self.text.char_indices().nth(self.cursor - before);
        letter.map_or(self.text.len(), |(i, _)| i)
    }

    fn end(&self) -> usize {
        self.text.chars().count()
    }

    /// Put some text in at the cursor, without what is not "allowed"
    pub fn insert(&mut self, text: &str, most: usize, allowed: fn(char) -> bool) {
        for c in text.chars().filter(|&c| allowed(c)).take(most.saturating_sub(self.end())) {
            self.text.insert(self.byte(0), c);
            self.cursor += 1;
        }
    }

    /// Type a key's letters, those "allowed", or move about
    pub fn edit(&mut self, event: &KeyboardInput, ctrl: bool, most: usize, allowed: fn(char) -> bool) {
        match &event.logical_key {
            Key::Backspace if self.cursor > 0 => {
                self.text.remove(self.byte(1));
                self.cursor -= 1;
            }
            Key::Delete if self.cursor < self.end() => {
                self.text.remove(self.byte(0));
            }
            Key::ArrowLeft => self.cursor = self.cursor.saturating_sub(1),
            Key::ArrowRight => self.cursor = (self.cursor + 1).min(self.end()),
            Key::Home => self.cursor = 0,
            Key::End => self.cursor = self.end(),
            _ if !ctrl => self.insert(event.text.as_deref().unwrap_or_default(), most, allowed),
            _ => {}
        }
    }
}

#[derive(Resource, Default)]
pub struct Console {
    pub open: bool,
    /// how far down it is, from 0 to 1, before easing
    slide: f32,
    blink: f32,
    pub input: Line,
    /// the nickname of whoever types here, if there is one
    name: String,
    /// the host to join, typed in the menu for it
    pub address: Line,
    typing: bool,
    /// whether commands are for the host's computer, and those to send there
    pub remote: bool,
    pub outgoing: Vec<String>,
    pub lines: Vec<(Ink, String)>,
    /// how many rows up from the last one is looking
    scroll: f32,
    history: Vec<String>,
    /// which of them is being looked at; their number for none
    at: usize,
    /// keys pressed while it was open, and not let go since: not for the game
    taken: Vec<KeyCode>,
    /// the keyboard is for the PC in the world, all but Esc
    lent: bool,
}

impl Console {
    /// With the address that was joined last time
    pub fn with_address(address: &str) -> Console {
        Console { address: Line::new(address), ..default() }
    }

    /// How much of it is on screen, 0 to 1
    pub fn shown(&self) -> f32 {
        self.slide * self.slide * (3.0 - 2.0 * self.slide)
    }

    pub fn scrolled(&self) -> usize {
        self.scroll as usize
    }

    pub fn cursor_lit(&self) -> bool {
        self.blink % 1.0 < 0.5
    }

    /// What is before the line one types
    pub fn prompt(&self) -> String {
        let number = if self.remote { "p3" } else { "p1" };
        format!("{}{PROMPT}", if self.name.is_empty() { number } else { &self.name })
    }

    /// Whether the keyboard is for typing now
    pub fn has_keyboard(&self) -> bool {
        self.open || self.typing
    }

    /// Whether a key is the console's rather than the game's
    pub fn took(&self, code: KeyCode) -> bool {
        self.has_keyboard() || self.lent && code != KeyCode::Escape || self.taken.contains(&code)
    }

    /// A key is not for the game until it is let go
    pub fn take(&mut self, code: KeyCode) {
        if !self.taken.contains(&code) {
            self.taken.push(code);
        }
    }

    /// The keyboard goes to the PC, or comes back from it
    pub fn lend(&mut self, on: bool, keys: &ButtonInput<KeyCode>) {
        if self.lent && !on {
            let held = keys.get_pressed().filter(|&&code| code != KeyCode::Escape);
            self.taken.extend(held);
        }
        self.lent = on;
    }

    fn submit(&mut self, game: &mut Game) {
        let line = std::mem::take(&mut self.input).text;
        self.say(Ink::Typed, format!("{}{line}", self.prompt()));
        if line.trim().eq_ignore_ascii_case("clear") {
            self.lines.clear();
        } else if !line.trim().is_empty() {
            if self.remote {
                self.outgoing.push(line.clone());
            } else {
                match run(game, HOST, &line) {
                    Ok(answer) => self.say(Ink::Plain, answer),
                    Err(answer) => self.say(Ink::Error, answer),
                }
            }
            if self.history.last() != Some(&line) {
                self.history.push(line);
            }
        }
        self.at = self.history.len();
    }

    pub fn say(&mut self, ink: Ink, line: String) {
        self.lines.extend(line.split('\n').map(|line| (ink, line.to_string())));
        let extra = self.lines.len().saturating_sub(MAX_LINES);
        self.lines.drain(..extra);
        // (to what is new)
        self.scroll = 0.0;
    }

    /// Bring back the command before or after the one shown
    fn recall(&mut self, back: bool) {
        self.at = if back { self.at.saturating_sub(1) } else { (self.at + 1).min(self.history.len()) };
        self.input.text = self.history.get(self.at).cloned().unwrap_or_default();
        self.input.cursor = self.input.end();
    }

    /// What was copied elsewhere goes where one types
    fn paste(&mut self, text: &str, game: &mut Game) {
        self.blink = 0.0;
        // (only the first line of it)
        let line = text.trim().lines().next().unwrap_or_default();
        if self.open {
            self.input.insert(line, MAX_INPUT, can_draw);
        } else if game.shown() == State::Name {
            game.name_box.insert(line, MAX_NAME, in_name);
        } else if self.typing {
            self.address.insert(line, MAX_ADDRESS, in_address);
        }
    }

    fn key(&mut self, event: &KeyboardInput, ctrl: bool, game: &mut Game) {
        if game.binding.is_some() {
            return; // (it is for the controls' menu)
        }
        // Where one can type, only a key that types nothing opens or closes it, or the
        // one that does it at first
        let code = event.key_code;
        let typing = self.has_keyboard() || self.lent;
        let free = !typing || types_nothing(code) || code == KeyCode::Backquote && !self.lent;
        if game.controls.is(Do::Console, code) && (free || code == KeyCode::Backquote && self.open) {
            if !event.repeat {
                self.open = !self.open;
            }
            return;
        }
        self.blink = 0.0;
        if !self.open {
            if game.shown() == State::Name {
                match &event.logical_key {
                    Key::Escape => game.leave_name(),
                    Key::Enter => game.take_name(),
                    _ => game.name_box.edit(event, ctrl, MAX_NAME, in_name),
                }
            } else if game.state == State::Join {
                match &event.logical_key {
                    Key::Escape => {
                        game.state = State::Multiplayer;
                        game.notice.clear();
                    }
                    Key::Enter => game.connect(),
                    _ => self.address.edit(event, ctrl, MAX_ADDRESS, in_address),
                }
            }
            return;
        }
        match &event.logical_key {
            Key::Escape => self.open = false,
            Key::Enter => self.submit(game),
            Key::ArrowUp => self.recall(true),
            Key::ArrowDown => self.recall(false),
            _ => self.input.edit(event, ctrl, MAX_INPUT, can_draw),
        }
    }
}

/// Whether a menu with something to type is open
fn typing(game: &Game) -> bool {
    matches!(game.shown(), State::Join | State::Name)
}

/// What an address can have in it
fn in_address(c: char) -> bool {
    c.is_ascii_alphanumeric() || ".:-".contains(c)
}

/// Take the keyboard while the console is open, and move it along
pub fn update(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mut events: MessageReader<KeyboardInput>,
    mut wheels: MessageReader<MouseWheel>,
    render: Option<Res<PsxRenderSettings>>,
    clipboard: Option<ResMut<Clipboard>>,
    mut pasting: Local<Option<ClipboardRead>>,
    mut console: ResMut<Console>,
    mut game: ResMut<Running>,
) {
    console.taken.retain(|&code| keys.pressed(code));
    if console.name != game.0.name {
        console.name = game.0.name.clone();
    }
    let turned = wheels.read().map(|wheel| match wheel.unit {
        MouseScrollUnit::Line => wheel.y * WHEEL,
        MouseScrollUnit::Pixel => wheel.y / 16.0,
    });
    let turned: f32 = turned.sum();
    if let Some(render) = render.filter(|_| console.open && turned != 0.0) {
        let (rows, fit) = console_rows(&console, render.render_resolution);
        console.scroll = (console.scroll + turned).clamp(0.0, rows.saturating_sub(fit) as f32);
    }
    if !console.open && turned != 0.0 && game.0.shown() == State::Credits {
        game.0.scroll_credits(-turned * CREDITS_WHEEL);
    }
    let ctrl = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
    let mut paste = false;
    for event in events.read().filter(|event| event.state == ButtonState::Pressed) {
        console.typing = typing(&game.0);
        let was_open = console.has_keyboard();
        paste |= ctrl && !event.repeat && event.key_code == KeyCode::KeyV && was_open;
        console.key(event, ctrl, &mut game.0);
        if was_open && !console.taken.contains(&event.key_code) {
            console.taken.push(event.key_code);
        }
    }
    console.typing = typing(&game.0);
    if let Some(mut clipboard) = clipboard.filter(|_| paste) {
        *pasting = Some(clipboard.fetch_text());
    }
    if let Some(result) = pasting.as_mut().and_then(|read| read.poll_result()) {
        *pasting = None;
        match result {
            Ok(text) => console.paste(&text, &mut game.0),
            Err(error) => warn!("nothing to paste: {error}"),
        }
    }
    let step = time.delta_secs() / SLIDE;
    console.slide = (console.slide + if console.open { step } else { -step }).clamp(0.0, 1.0);
    console.blink += time.delta_secs();
}

/// Every command: how it is used, and what it does
const HELP: [(&str, &str); 14] = [
    ("help", "this list. \"help spawn\" for one command"),
    ("sv_cheats 0/1", "host: cheats for everybody"),
    ("host_cheats 0/1", "host: cheats for the host only"),
    ("party 0/1", "host: everybody can use all commands but noclip, map and these three"),
    ("noclip [player]", "cheat: fly through walls. A player is a nickname, or p1 to p4"),
    (
        "spawn <what>",
        "cheat: car 1-4, renault, lambo, bmw, truck, motor 1, cross, weapon 1-2, usp, rpg, npc 1-2, enemy, monster, pc or skibidi-virus",
    ),
    ("ai 0/1", "cheat: 0 and no enemy or monster does anything, 1 and they do again"),
    ("map <name>", "host: change the map: deathmatch (or dm), city or city2"),
    ("callvote <map>", "ask everybody for another map, if there are cheats or a party"),
    ("vote yes/no", "what you say to that. So do F1 and F2"),
    ("flip", "cheat: turn your car over"),
    ("wheelie 0/1", "cheat: 1 keeps your motorbike on its rear wheel, 0 lets you balance it"),
    ("respray <colour>", "paint your vehicle: a name, #ff8000 or default. \"respray\" lists them"),
    ("clear", "empty the console"),
];

/// What can be spawned with wheels, in the words it is asked for
fn vehicle(words: &[&str]) -> Option<usize> {
    let name = words.join(" ").to_ascii_lowercase().replace('-', " ");
    let numbered = |rest: &str, first: usize, end: usize| {
        let number: usize = rest.trim().parse().ok()?;
        (first..end).nth(number.checked_sub(1)?)
    };
    let (car, motor) = (name.strip_prefix("car "), name.strip_prefix("motor "));
    if let Some(kind) = car.and_then(|rest| numbered(rest, 0, FOUR_WHEELED)) {
        return Some(kind);
    }
    if let Some(kind) = motor.and_then(|rest| numbered(rest, FOUR_WHEELED, CAR_NAMES.len())) {
        return Some(kind);
    }
    let kind = match motor.or(car).unwrap_or(&name) {
        "truck" | "guntruck" | "gun truck" => "gun-truck",
        "cross" | "motocross" | "motorcross" | "moto cross" | "motor cross" | "motor" | "dirt bike" => {
            "cross"
        }
        other => other,
    };
    CAR_NAMES.iter().position(|name| *name == kind)
}

/// Which weapon is asked for: "usp", "weapon usp" or "weapon 1"
fn weapon(words: &[&str]) -> Option<usize> {
    let name = words.join(" ").to_ascii_lowercase();
    match name.strip_prefix("weapon ").unwrap_or(&name) {
        "usp" | "pistol" | "handgun" => Some(PISTOL),
        "rpg" => Some(RPG),
        "1" if name != "1" => Some(PISTOL),
        "2" if name != "2" => Some(RPG),
        _ => None,
    }
}

/// Which of those who are not players is asked for: 1 for an enemy, 2 for a monster
fn npc(words: &[&str]) -> Option<usize> {
    match words.join(" ").to_ascii_lowercase().as_str() {
        "enemy" | "enemy 1" | "npc enemy" | "npc 1" => Some(1),
        "monster" | "npc monster" | "npc 2" => Some(2),
        _ => None,
    }
}

/// The player called "name", by number or nickname
fn find_player(game: &Game, name: &str) -> Option<usize> {
    let called = |p: &Player| !p.name.is_empty() && p.name.to_lowercase() == name.to_lowercase();
    let number = (1..=PLAYERS).position(|n| format!("p{n}").eq_ignore_ascii_case(name));
    number.or_else(|| game.players.iter().position(called))
}

/// Whether a player may use a cheat for themselves, and what is missing if not
fn may_use(game: &Game, who: usize, name: &str) -> Result<(), String> {
    if game.may_use(who) {
        return Ok(());
    }
    let which = if who == HOST { "sv_cheats, host_cheats or party" } else { "sv_cheats or party" };
    Err(format!("Can't use {name} unless {which} is 1"))
}

/// Carry out a command from player "who": what it answers, or what is wrong
pub fn run(game: &mut Game, who: usize, line: &str) -> Result<String, String> {
    let line = line.replace('"', " "); // (sv_cheats "1" works too)
    let words: Vec<&str> = line.split_whitespace().collect();
    let Some((&name, args)) = words.split_first() else { return Ok(String::new()) };
    let name = name.to_ascii_lowercase();
    match name.as_str() {
        "sv_cheats" | "host_cheats" | "party" => {
            let on = match args {
                [] => {
                    let now = match name.as_str() {
                        "sv_cheats" => game.sv_cheats,
                        "host_cheats" => game.host_cheats,
                        _ => game.party,
                    };
                    return Ok(format!("{name} = {}", now as i32));
                }
                ["0"] => false,
                ["1"] => true,
                _ => return Err(format!("Usage: {name} 0 or {name} 1")),
            };
            if who != HOST {
                return Err(format!("Only the host can change {name}"));
            }
            match name.as_str() {
                "sv_cheats" => game.set_cheats(on, game.host_cheats),
                "host_cheats" => game.set_cheats(game.sv_cheats, on),
                _ => game.set_party(on),
            }
            Ok(format!("{name} = {}", on as i32))
        }
        "help" | "?" => {
            let shown = |(usage, what): &(&str, &str)| format!("{usage} - {what}");
            match args {
                [] => Ok(HELP.iter().map(shown).collect::<Vec<_>>().join("\n")),
                [what, ..] => HELP
                    .iter()
                    .find(|h| h.0.split(' ').next().is_some_and(|name| name.eq_ignore_ascii_case(what)))
                    .map(shown)
                    .ok_or_else(|| format!("No command called {what}")),
            }
        }
        "respray" => {
            if args.is_empty() {
                let names: Vec<&str> = COLOURS.iter().map(|c| c.0).collect();
                return Ok(format!("Usage: respray <colour>. Colours: {}, default", names.join(", ")));
            }
            let wanted = args.join(" ").to_ascii_lowercase();
            let paint =
                match wanted.as_str() {
                    "default" | "original" | "reset" | "none" => None,
                    name => Some(colour(name).ok_or_else(|| {
                        format!("No colour called {name}. Type \"respray\" to see them all")
                    })?),
                };
            if game.state != State::Play {
                return Err("Can't use respray outside a game".into());
            }
            game.respray(who, paint)?;
            Ok(format!("Resprayed your vehicle: {wanted}"))
        }
        "noclip" => {
            let target = match args {
                [] => who,
                [player] => find_player(game, player)
                    .ok_or_else(|| format!("No player called {player}. Usage: noclip or noclip p2"))?,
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
            let player = &game.players[target];
            let label = if player.name.is_empty() { format!("p{}", target + 1) } else { player.name.clone() };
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
        "wheelie" => {
            let now = game.players[who].steady;
            let on = match args {
                [] => return Ok(format!("wheelie = {}", now as i32)),
                ["0"] => false,
                ["1"] => true,
                _ => return Err("Usage: wheelie 0 or wheelie 1".into()),
            };
            may_use(game, who, "wheelie")?;
            game.players[who].steady = on;
            Ok(format!("wheelie = {}", on as i32))
        }
        "ai" => {
            let on = match args {
                [] => return Ok(format!("ai = {}", game.ai as i32)),
                ["0"] => false,
                ["1"] => true,
                _ => return Err("Usage: ai 0 or ai 1".into()),
            };
            may_use(game, who, "ai")?;
            game.ai = on;
            Ok(format!("ai = {}", on as i32))
        }
        // (from the PC of whoever plays at another computer: see pc.rs)
        "redroom" if game.players[who].using && game.story.connect(&args.join(" ")) => Ok(String::new()),
        "flip" => {
            if !args.is_empty() {
                return Err("Usage: flip".into());
            }
            may_use(game, who, "flip")?;
            if game.state != State::Play {
                return Err("Can't use flip outside a game".into());
            }
            game.flip_car(who)?;
            Ok("Flipped your car".into())
        }
        "vote" => {
            let yes = match args.first().map(|word| word.to_lowercase()).as_deref() {
                Some("yes" | "y" | "1") => true,
                Some("no" | "n" | "0") => false,
                _ => return Err("Usage: vote yes or vote no".into()),
            };
            game.cast_vote(who, yes)?;
            Ok(format!("You voted {}", if yes { "yes" } else { "no" }))
        }
        "map" | "callvote" => {
            let vote = name == "callvote";
            let names = "deathmatch (or dm), city or city2";
            if args.is_empty() {
                let (now, _) = crate::maps::MAPS[game.place];
                return Ok(format!("The map is {}. Usage: {name} {names}", now.to_lowercase()));
            }
            let wanted = args.join(" ");
            let which = crate::maps::find(&wanted)
                .ok_or_else(|| format!("There is no map {wanted}. Usage: {name} {names}"))?;
            let map = crate::maps::MAPS[which].0.to_lowercase();
            if vote {
                if !game.has_spawn_menu() {
                    return Err("Can't start a vote unless sv_cheats, host_cheats or party is 1".into());
                }
                if game.state != State::Play {
                    return Err("Can't start a vote outside a game".into());
                }
                game.call_vote(who, which)?;
                return Ok(format!("Started a vote for {map}"));
            }
            if who != HOST {
                return Err("Only the host can change the map. Ask for it with callvote".into());
            }
            if matches!(game.state, State::Join | State::Waiting | State::Name) {
                return Err("Can't change the map while joining a server".into());
            }
            (game.wanted, game.vote) = (Some(which), None);
            Ok(format!("Going to {map}"))
        }
        "spawn" => {
            // "spawn car 2", "spawn car lambo", "spawn lambo" or "spawn motor 1", and
            // "spawn enemy", "spawn npc enemy" or "spawn npc 1"
            let npc = npc(args);
            let computer =
                matches!(args, [what] if ["pc", "computer"].contains(&what.to_lowercase().as_str()));
            let virus = ["skibidi-virus", "skibidi virus", "skibidivirus", "skibidi", "virus"]
                .contains(&args.join(" ").to_lowercase().as_str());
            let usage = "spawn car 1-4, renault, lambo, bmw, truck, motor 1, cross, weapon 1-2, usp, rpg, npc 1-2, enemy, monster, pc or skibidi-virus";
            let kind = match args {
                [] => return Err(format!("Usage: {usage}")),
                _ if npc.is_some() || computer || virus || weapon(args).is_some() => 0,
                _ => vehicle(args)
                    .ok_or_else(|| format!("Nothing called {} to spawn. Usage: {usage}", args.join(" ")))?,
            };
            may_use(game, who, "spawn")?;
            if game.state != State::Play || !game.players[who].is_playing() {
                return Err("Can't use spawn outside a game".into());
            }
            if game.players[who].hearts <= 0 {
                return Err("The dead can't spawn anything".into());
            }
            if let Some(weapon) = weapon(args) {
                return game.players[who].give(weapon);
            }
            if npc == Some(1) {
                game.spawn_enemy(who)?;
                return Ok("Spawned an enemy".into());
            }
            if npc == Some(2) {
                game.spawn_monster(who)?;
                return Ok("Spawned a monster. Run".into());
            }
            if virus {
                game.spawn_virus(who)?;
                return Ok("Spawned a skibidi virus. Don't touch it".into());
            }
            if computer {
                game.spawn_desk(who)?;
                return Ok("Spawned a PC".into());
            }
            game.spawn_car(who, kind)?;
            Ok(format!("Spawned {}", CAR_NAMES[kind]))
        }
        _ => Err(format!("Unknown command: {name}. Type \"help\" to see all commands")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::GameData;
    use crate::game::{Request, CROSS, START};

    /// Both players in the world
    fn playing() -> Game {
        let mut g = Game::new(GameData::shared());
        for held in [[CROSS, 0], [0, START], [0, CROSS], [0, CROSS]] {
            g.tick(held);
            g.tick([0; 2]);
        }
        assert!(g.players[..2].iter().all(|p| p.is_playing()));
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
    fn a_party_is_for_everything_but_flying() {
        let mut g = playing();
        assert!(run(&mut g, 1, "party 1").is_err() && !g.party);
        run(&mut g, 0, "party 1").unwrap();
        assert_eq!(run(&mut g, 1, "party").unwrap(), "party = 1");
        for who in [0, 1] {
            for line in ["spawn bmw", "spawn enemy", "wheelie 1"] {
                run(&mut g, who, line).unwrap();
            }
            assert!(run(&mut g, who, "flip").unwrap_err().contains("not in a car"));
            assert!(run(&mut g, who, "noclip").is_err());
        }
        for line in ["sv_cheats 1", "host_cheats 1", "party 0", "map city", "noclip p1"] {
            assert!(run(&mut g, 1, line).is_err(), "{line}");
        }
        assert!(flying(&g) == [false; 2] && g.cars.len() == 2 && g.wanted.is_none());
        // the other rules going does not end it, and with it all of that is over
        run(&mut g, 0, "sv_cheats 1").unwrap();
        run(&mut g, 0, "sv_cheats 0").unwrap();
        assert!(g.players[1].steady && run(&mut g, 1, "spawn bmw").is_ok());
        run(&mut g, 0, "party 0").unwrap();
        assert!(!g.players[1].steady && run(&mut g, 1, "spawn bmw").unwrap_err().contains("party"));
        assert!(run(&mut g, 1, "callvote city").is_err() && g.vote.is_none());
    }

    #[test]
    fn wheelies_are_perfect_for_who_cheats() {
        let mut g = playing();
        assert_eq!(run(&mut g, 0, "wheelie").unwrap(), "wheelie = 0");
        assert!(run(&mut g, 0, "wheelie 1").is_err() && !g.players[0].steady);
        run(&mut g, 0, "host_cheats 1").unwrap();
        assert_eq!(run(&mut g, 0, "wheelie 1").unwrap(), "wheelie = 1");
        assert!(run(&mut g, 1, "wheelie 1").is_err() && run(&mut g, 0, "wheelie 2").is_err());
        assert!(g.players[0].steady && !g.players[1].steady);
        run(&mut g, 0, "host_cheats 0").unwrap();
        assert!(!g.players[0].steady, "it ends with the cheats");
        run(&mut g, 0, "sv_cheats 1").unwrap();
        assert!(run(&mut g, 1, "wheelie 1").is_ok() && g.players[1].steady);
        run(&mut g, 1, "wheelie 0").unwrap();
        assert!(!g.players[1].steady);
    }

    #[test]
    fn spawn_makes_a_car() {
        let mut g = playing();
        assert!(run(&mut g, 0, "spawn car 1").is_err());
        assert!(run(&mut g, 0, "spawn enemy").is_err() && g.enemies.is_empty());
        run(&mut g, 0, "sv_cheats 1").unwrap();
        run(&mut g, 0, "spawn enemy").unwrap();
        assert_eq!(g.enemies.len(), 1);
        g.enemies.clear();
        run(&mut g, 0, "spawn car 1").unwrap();
        run(&mut g, 0, "spawn Renault").unwrap();
        run(&mut g, 0, "spawn car renault").unwrap();
        assert_eq!(g.cars.len(), 3);
        for line in ["spawn", "spawn car bike", "spawn car", "spawn car 0", "spawn car 5", "spawn motor 2"] {
            assert!(run(&mut g, 0, line).is_err(), "{line}");
        }
        assert_eq!(g.cars.len(), 3);
        for (line, kind) in [
            ("spawn lambo", 1),
            ("spawn car 2", 1),
            ("spawn car bmw", 2),
            ("spawn car 3", 2),
            ("spawn car 4", 3),
            ("spawn truck", 3),
            ("spawn gun-truck", 3),
            ("spawn cross", 4),
            ("spawn motor 1", 4),
            ("spawn motor cross", 4),
            ("spawn motocross", 4),
        ] {
            g.cars.clear();
            run(&mut g, 0, line).unwrap();
            assert_eq!(g.cars[0].kind, kind);
        }
    }

    #[test]
    fn spawn_gives_weapons_and_ammo() {
        let mut g = playing();
        assert!(run(&mut g, 0, "spawn rpg").is_err() && !g.players[0].has[RPG]);
        run(&mut g, 0, "party 1").unwrap();
        for (i, line) in ["spawn rpg", "spawn weapon RPG", "spawn weapon 2"].iter().enumerate() {
            run(&mut g, 0, line).unwrap();
            assert!(g.players[0].has[RPG] && g.players[0].ammo(RPG) == format!("1/{}", 2 + 3 * i));
        }
        for (i, line) in ["spawn usp", "spawn weapon usp", "spawn weapon 1"].iter().enumerate() {
            let text = run(&mut g, 0, line).unwrap();
            assert!(text.contains(["12/60", "12/96", "12/100"][i]), "{text}");
        }
        assert!(run(&mut g, 0, "spawn usp").is_err());
        for line in ["spawn weapon", "spawn weapon 3", "spawn 1", "spawn 2"] {
            assert!(run(&mut g, 0, line).unwrap_err().contains("Nothing"), "{line}");
        }
    }

    #[test]
    fn flip_needs_cheats_and_a_car() {
        let mut g = playing();
        assert!(run(&mut g, 0, "flip").unwrap_err().contains("sv_cheats"));
        run(&mut g, 0, "sv_cheats 1").unwrap();
        assert!(run(&mut g, 0, "flip").unwrap_err().contains("not in a car"));
        run(&mut g, 0, "spawn car 1").unwrap();
        g.cars[0].seats[0] = Some(0);
        let id = g.cars[0].id;
        g.players[0].sit(id);
        run(&mut g, 0, "flip").unwrap();
        assert!(g.cars[0].up().y < -0.9);
    }

    #[test]
    fn help_knows_every_command() {
        let mut g = playing();
        let all = run(&mut g, 1, "help").unwrap();
        for name in [
            "sv_cheats",
            "host_cheats",
            "party",
            "noclip",
            "spawn",
            "ai",
            "flip",
            "respray",
            "map",
            "callvote",
            "vote",
        ] {
            assert!(all.contains(name), "{name}");
            assert!(run(&mut g, 0, &format!("help {name}")).unwrap().starts_with(name));
            let answer = run(&mut g, 0, name);
            assert!(!answer.is_err_and(|e| e.contains("Unknown")), "{name}");
        }
        assert!(run(&mut g, 0, "help nothing").is_err());
        assert!(all.chars().all(|c| can_draw(c) || c == '\n'));
    }

    #[test]
    fn respraying_needs_no_cheats_but_a_vehicle() {
        let mut g = playing();
        assert!(run(&mut g, 1, "respray purple").unwrap_err().contains("not in a vehicle"));
        g.spawn_car(1, 4).unwrap();
        g.cars[0].seats[0] = Some(1);
        let id = g.cars[0].id;
        g.players[1].sit(id);
        assert!(run(&mut g, 0, "respray purple").is_err());
        run(&mut g, 1, "respray purple").unwrap();
        assert_eq!(g.cars[0].colour, Some(0x7a1ec8));
        run(&mut g, 1, "respray Light Blue").unwrap();
        assert_eq!(g.cars[0].colour, Some(0x70b8ff));
        assert!(run(&mut g, 1, "respray nothing").is_err());
        assert!(run(&mut g, 1, "respray").unwrap().contains("purple"));
        let mut other = Game::new(g.data.clone());
        assert!(other.restore(&g.snapshot()) && other.cars[0].colour == g.cars[0].colour);
        run(&mut g, 1, "respray default").unwrap();
        assert_eq!(g.cars[0].colour, None);
    }

    #[test]
    fn nonsense_is_refused() {
        let mut g = playing();
        run(&mut g, 0, "sv_cheats 1").unwrap();
        for line in ["fly", "sv_cheats 2", "noclip bob", "noclip p1 p2"] {
            assert!(run(&mut g, 0, line).is_err(), "{line}");
        }
        assert_eq!(run(&mut g, 0, "sv_cheats").unwrap(), "sv_cheats = 1");
        assert!(run(&mut g, 0, "fly").unwrap_err().contains("\"help\""));
    }

    #[test]
    fn players_go_by_their_nicknames() {
        let mut g = playing();
        run(&mut g, 0, "sv_cheats 1").unwrap();
        assert_eq!(run(&mut g, 0, "noclip").unwrap(), "noclip ON for p1");
        g.players[0].name = "Big-Zosia_1".into();
        assert_eq!(run(&mut g, 0, "noclip big-zosia_1").unwrap(), "noclip OFF for Big-Zosia_1");
        assert!(run(&mut g, 0, "noclip p1").is_ok() && run(&mut g, 0, "noclip zosia").is_err());
        let mut console = Console::default();
        assert_eq!(console.prompt(), "p1@kologang:~$ ");
        console.name = "Big-Zosia_1".into();
        assert_eq!(console.prompt(), "Big-Zosia_1@kologang:~$ ");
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
            .add_message::<MouseWheel>()
            .insert_resource(Running(playing()))
            .add_systems(Update, update);
        type_in(&mut app, "x"); // (closed: not for it)
        tap(&mut app, KeyCode::Backquote, Key::Character("`".into()), Some("`"));
        assert!(app.world().resource::<Console>().open);
        type_in(&mut app, "sv_cheats 12");
        tap(&mut app, KeyCode::Backspace, Key::Backspace, Some("\u{8}"));
        assert_eq!(app.world().resource::<Console>().input.text, "sv_cheats 1");
        tap(&mut app, KeyCode::Enter, Key::Enter, Some("\r"));
        assert!(app.world().resource::<Running>().0.sv_cheats);
        tap(&mut app, KeyCode::ArrowUp, Key::ArrowUp, None);
        assert_eq!(app.world().resource::<Console>().input.text, "sv_cheats 1");

        // typing in the middle
        let left = |app: &mut App| tap(app, KeyCode::ArrowLeft, Key::ArrowLeft, None);
        left(&mut app);
        left(&mut app);
        type_in(&mut app, "xy");
        assert_eq!(app.world().resource::<Console>().input.text, "sv_cheatsxy 1");
        tap(&mut app, KeyCode::Backspace, Key::Backspace, None);
        tap(&mut app, KeyCode::Delete, Key::Delete, None);
        assert_eq!(app.world().resource::<Console>().input.text, "sv_cheatsx1");
        for _ in 0..20 {
            left(&mut app);
        }
        tap(&mut app, KeyCode::Backspace, Key::Backspace, None); // (nothing there)
        tap(&mut app, KeyCode::ArrowRight, Key::ArrowRight, None);
        type_in(&mut app, "-");
        assert_eq!(app.world().resource::<Console>().input.text, "s-v_cheatsx1");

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

    #[test]
    fn the_wheel_scrolls_what_was_said() {
        let mut app = App::new();
        app.init_resource::<Time>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Console>()
            .insert_resource(PsxRenderSettings { render_resolution: UVec2::new(320, 240), ..default() })
            .add_message::<KeyboardInput>()
            .add_message::<MouseWheel>()
            .insert_resource(Running(playing()))
            .add_systems(Update, update);
        // (that key is free for others)
        tap(&mut app, KeyCode::F12, Key::F12, None);
        assert!(!app.world().resource::<Console>().open);
        tap(&mut app, KeyCode::Backquote, Key::Character("`".into()), Some("`"));
        for i in 0..40 {
            app.world_mut().resource_mut::<Console>().say(Ink::Plain, format!("line {i}"));
        }
        let turn = |app: &mut App, y: f32| {
            app.world_mut().write_message(MouseWheel {
                unit: MouseScrollUnit::Line,
                x: 0.0,
                y,
                window: Entity::PLACEHOLDER,
                phase: bevy::input::touch::TouchPhase::Moved,
            });
            app.update();
            app.world().resource::<Console>().scrolled()
        };
        assert_eq!([turn(&mut app, 1.0), turn(&mut app, 2.0), turn(&mut app, -1.0)], [3, 9, 6]);
        // as far as the first line and the last
        let (rows, fit) = console_rows(app.world().resource::<Console>(), UVec2::new(320, 240));
        assert!(rows == 40 && turn(&mut app, 99.0) == rows - fit && turn(&mut app, -99.0) == 0);
        // something new is shown at once
        turn(&mut app, 3.0);
        app.world_mut().resource_mut::<Console>().say(Ink::Plain, "new".into());
        assert_eq!(app.world().resource::<Console>().scrolled(), 0);
        // the credits only without the console over them
        for (open, way) in [(true, 0.0), (false, 48.0)] {
            app.world_mut().resource_mut::<Console>().open = open;
            let mut running = app.world_mut().resource_mut::<Running>();
            (running.0.state, running.0.credits) = (State::Credits, 90.0);
            turn(&mut app, -2.0);
            assert_eq!(app.world().resource::<Running>().0.credits, 90.0 + way);
        }
    }

    #[test]
    fn a_nickname_is_typed_in_its_menu() {
        let mut app = App::new();
        let mut game = Game::new(GameData::shared());
        game.state = State::Join;
        game.connect();
        assert!(game.state == State::Name && game.request.is_none());
        app.init_resource::<Time>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Console>()
            .add_message::<KeyboardInput>()
            .add_message::<MouseWheel>()
            .insert_resource(Running(game))
            .add_systems(Update, update);
        type_in(&mut app, "Kuba_2137 and-so on for ever");
        tap(&mut app, KeyCode::Enter, Key::Enter, Some("\r"));
        let game = &app.world().resource::<Running>().0;
        assert_eq!(game.name, "Kuba_2137and-soo");
        assert!(game.state == State::Join && game.request == Some(Request::Join));
    }

    #[test]
    fn an_address_is_typed_in_its_menu() {
        let mut app = App::new();
        let mut game = Game::new(GameData::shared());
        game.state = State::Join;
        game.name = "Zosia".into();
        app.init_resource::<Time>()
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<Console>()
            .add_message::<KeyboardInput>()
            .add_message::<MouseWheel>()
            .insert_resource(Running(game))
            .add_systems(Update, update);
        type_in(&mut app, "192.168 .1.70!");
        tap(&mut app, KeyCode::Backspace, Key::Backspace, None);
        let console = app.world().resource::<Console>();
        assert_eq!(console.address.text, "192.168.1.7");
        // Backspace does not leave the menu, nor do the letters steer
        assert!(console.took(KeyCode::KeyW) && console.input.text.is_empty());
        // and it can be pasted, with what does not belong left out
        app.world_mut().resource_mut::<Console>().address = Line::default();
        app.world_mut().resource_scope(|world, mut console: Mut<Console>| {
            console.paste(" 10.0.0.5:6969\nmore", &mut world.resource_mut::<Running>().0);
        });
        assert_eq!(app.world().resource::<Console>().address.text, "10.0.0.5:6969");
        tap(&mut app, KeyCode::Enter, Key::Enter, Some("\r"));
        assert_eq!(app.world().resource::<Running>().0.request, Some(Request::Join));
        tap(&mut app, KeyCode::Escape, Key::Escape, None);
        assert!(app.world().resource::<Running>().0.state == State::Multiplayer);
        assert!(!app.world().resource::<Console>().has_keyboard());
    }
}
