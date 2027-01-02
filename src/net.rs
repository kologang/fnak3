//! Playing over a network. The host runs the game, with the one who joins as its
//! player 3, and a second one at either computer: they send which buttons they hold, and get the whole state of the game
//! back every tick. So as not to feel the delay, they also run the game themselves
//! from there on, with the buttons the host has not had yet.

use std::{
    collections::VecDeque,
    io::{ErrorKind, Read, Write},
    net::{Ipv4Addr, Shutdown, TcpListener, TcpStream, ToSocketAddrs, UdpSocket},
    sync::{
        mpsc::{sync_channel, Receiver, SyncSender, TryRecvError},
        Mutex,
    },
    thread,
    time::Duration,
};

use bevy::prelude::Resource;

use crate::console::{self, Console, Ink};
use crate::data::V3;
use crate::game::{clean_name, Game, Request, Sound, State, BACK, CIRCLE, GUEST, PLAYERS, START};
use crate::wire::{wire_enum, Wire};

pub const PORT: u16 = 6969;
/// Sent first, so that other programs and versions are told apart
const HELLO: &str = concat!("kologang ", env!("CARGO_PKG_VERSION"));
const PATIENCE: Duration = Duration::from_secs(8);
/// The longest message from the host, and from who joins
const MOST: [usize; 2] = [1 << 18, 1 << 10];
/// Ticks of buttons the host lets wait before it hurries, and that the other
/// side plays ahead at most
const QUEUE: usize = 3;
const AHEAD: usize = 20;

/// How far the aim turned in a tick, to the right and up
type Turn = [i32; 2];
/// A tick's buttons, numbered, and how the aims turned, of both players at a computer
type Step = (u32, [u32; 2], [Turn; 2]);

enum Message {
    /// what the other side is, and their character, shirt and nickname
    Hello(String, (usize, usize), String),
    /// not letting them in, and why
    Refuse(String),
    /// nothing to show yet
    Wait,
    Buttons(Step),
    /// typed in the console (0), or chosen in the menu of either player there (1 or 2),
    /// and what came of it
    Command(u8, String),
    Reply(u8, bool, String),
    /// the number of the last buttons that went into it, sounds, and the game
    World(u32, Vec<(Sound, V3)>, Vec<u8>),
    /// another character and shirt
    Skin((usize, usize)),
    /// another nickname
    Name(String),
}

wire_enum!(Sound { Shot, Hurt, Boom, Crash, Launch, Reload, Nuke });

impl Wire for Message {
    fn put(&self, out: &mut Vec<u8>) {
        match self {
            Message::Hello(text, skin, name) => {
                (0u8, text.clone(), *skin).put(out);
                name.put(out);
            }
            Message::Name(name) => (8u8, name.clone()).put(out),
            Message::Refuse(text) => (1u8, text.clone()).put(out),
            Message::Wait => 2u8.put(out),
            Message::Skin(skin) => (7u8, *skin).put(out),
            Message::Buttons(step) => (3u8, *step).put(out),
            Message::Command(from, text) => (4u8, *from, text.clone()).put(out),
            Message::Reply(to, good, text) => {
                (5u8, *to).put(out);
                (*good, text.clone()).put(out);
            }
            Message::World(number, sounds, state) => {
                (6u8, *number).put(out);
                sounds.put(out);
                state.put(out);
            }
        }
    }

    fn get(from: &mut &[u8]) -> Option<Self> {
        Some(match u8::get(from)? {
            // (older versions said no more than what they are)
            0 => Message::Hello(
                Wire::get(from)?,
                Wire::get(from).unwrap_or_default(),
                Wire::get(from).unwrap_or_default(),
            ),
            8 => Message::Name(Wire::get(from)?),
            1 => Message::Refuse(Wire::get(from)?),
            2 => Message::Wait,
            7 => Message::Skin(Wire::get(from)?),
            3 => Message::Buttons(Wire::get(from)?),
            4 => Message::Command(Wire::get(from)?, Wire::get(from)?),
            5 => Message::Reply(Wire::get(from)?, Wire::get(from)?, Wire::get(from)?),
            6 => Message::World(Wire::get(from)?, Wire::get(from)?, Wire::get(from)?),
            _ => return None,
        })
    }
}

/// A connection, with a thread for each direction. Dropping it sends what is
/// still waiting and hangs up
struct Link {
    out: SyncSender<Message>,
    incoming: Mutex<Receiver<Message>>,
}

impl Link {
    fn new(stream: TcpStream, most: usize) -> std::io::Result<Link> {
        stream.set_nonblocking(false)?;
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(PATIENCE))?;
        stream.set_write_timeout(Some(PATIENCE))?;
        let (mut reader, mut writer) = (stream.try_clone()?, stream);
        let (out, outgoing) = sync_channel::<Message>(16);
        let (received, incoming) = sync_channel(256);
        thread::spawn(move || {
            for message in outgoing {
                let mut bytes = vec![0; 4];
                message.put(&mut bytes);
                let length = (bytes.len() - 4) as u32;
                bytes[..4].copy_from_slice(&length.to_le_bytes());
                if writer.write_all(&bytes).is_err() {
                    break;
                }
            }
            let _ = writer.shutdown(Shutdown::Both);
        });
        thread::spawn(move || {
            let mut read = || {
                let mut length = [0; 4];
                reader.read_exact(&mut length).ok()?;
                let length = u32::from_le_bytes(length) as usize;
                if length > most {
                    return None;
                }
                let mut bytes = vec![0; length];
                reader.read_exact(&mut bytes).ok()?;
                Message::get(&mut &bytes[..])
            };
            while let Some(message) = read() {
                if received.send(message).is_err() {
                    break;
                }
            }
        });
        Ok(Link { out, incoming: Mutex::new(incoming) })
    }

    /// False if it did not go: the other side is not keeping up, or has gone
    fn send(&self, message: Message) -> bool {
        self.out.try_send(message).is_ok()
    }

    /// The next message, if there is one. An error when they have hung up
    fn next(&mut self) -> Result<Option<Message>, ()> {
        match self.incoming.get_mut().unwrap().try_recv() {
            Ok(message) => Ok(Some(message)),
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err(()),
        }
    }
}

/// The one who has joined a host
struct Guest {
    link: Link,
    /// whether they have said what they are
    known: bool,
    skin: (usize, usize),
    name: String,
    queue: VecDeque<Step>,
    /// the last buttons used
    last: (u32, [u32; 2]),
    /// sounds they have not been sent
    sounds: Vec<(Sound, V3)>,
}

enum Side {
    Off,
    Host {
        listener: TcpListener,
        guest: Option<Guest>,
    },
    Connecting(Mutex<Receiver<Result<TcpStream, String>>>),
    Joined {
        link: Link,
        number: u32,
        /// buttons the host has not had yet, as far as is known
        ahead: VecDeque<Step>,
        before: u32,
        /// the character and nickname the host knows of
        skin: (usize, usize),
        name: String,
        sounds: Vec<(Sound, V3)>,
    },
}

#[derive(Resource)]
pub struct Net {
    side: Side,
    port: u16,
}

impl Default for Net {
    fn default() -> Net {
        Net { side: Side::Off, port: PORT }
    }
}

/// This computer's address on its own network. (Nothing is sent: it only asks
/// which way out there is)
fn own_address() -> Option<String> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect(("192.0.2.1", 9)).ok()?;
    Some(socket.local_addr().ok()?.ip().to_string())
}

fn waiting_notice() -> String {
    match own_address() {
        Some(address) => format!("WAITING FOR OTHERS AT {address}"),
        None => "WAITING FOR OTHERS".into(),
    }
}

/// Look a host up and connect to it, which can take a while
fn connect(address: &str, port: u16) -> Result<TcpStream, String> {
    // (the port may be typed, but need not be)
    let name = address.strip_suffix(&format!(":{port}")).unwrap_or(address);
    let found = (name, port).to_socket_addrs().map_err(|_| format!("NO SUCH ADDRESS: {name}"))?;
    let mut why = format!("NO SUCH ADDRESS: {name}");
    for address in found {
        match TcpStream::connect_timeout(&address, Duration::from_secs(5)) {
            Ok(stream) => return Ok(stream),
            Err(error) if error.kind() == ErrorKind::ConnectionRefused => why = "NO SERVER THERE".into(),
            Err(_) => why = "NO ANSWER".into(),
        }
    }
    Err(why)
}

/// Move the game on by a tick at the guest's computer. The others go on as they did
fn follow(game: &mut Game, [first, second]: [u32; 2], turns: [Turn; 2]) {
    game.turned[GUEST..].copy_from_slice(&turns);
    game.simulate([game.last_held(0), game.last_held(1), first, second]);
}

impl Net {
    /// Whether the game goes on even if this player's menus are open
    pub fn is_on(&self) -> bool {
        !matches!(self.side, Side::Off)
    }

    /// Back to the menu, saying why
    fn stop(&mut self, game: &mut Game, state: State, why: &str) {
        self.side = Side::Off;
        game.leave_online(state);
        game.notice = why.into();
    }

    fn host(&mut self, game: &mut Game) {
        let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, self.port));
        match listener.and_then(|l| l.set_nonblocking(true).map(|_| l)) {
            Ok(listener) => {
                self.port = listener.local_addr().map_or(self.port, |a| a.port());
                self.side = Side::Host { listener, guest: None };
                game.online = Some(0);
                game.notice = waiting_notice();
            }
            Err(error) if error.kind() == ErrorKind::AddrInUse => {
                let why = format!("PORT {} IS ALREADY IN USE", self.port);
                self.stop(game, State::Multiplayer, &why);
            }
            Err(_) => self.stop(game, State::Multiplayer, "CANNOT HOST A SERVER"),
        }
    }

    fn join(&mut self, game: &mut Game, address: &str) {
        let (address, port) = (address.trim().to_string(), self.port);
        if address.is_empty() {
            return;
        }
        let (done, result) = sync_channel(1);
        game.notice = format!("CONNECTING TO {address}");
        game.state = State::Waiting;
        thread::spawn(move || done.send(connect(&address, port)));
        self.side = Side::Connecting(Mutex::new(result));
    }

    /// Everything that has come in since the last frame
    pub fn poll(&mut self, game: &mut Game, console: &mut Console) {
        match game.request.take() {
            Some(Request::Host) => self.host(game),
            Some(Request::Join) => self.join(game, &console.address.text),
            Some(Request::Leave) => self.stop(game, State::Multiplayer, ""),
            Some(Request::Quit) => self.stop(game, State::Menu, ""),
            None => {}
        }
        match &mut self.side {
            Side::Off => {}
            Side::Host { .. } => self.poll_host(game),
            Side::Connecting(result) => match result.get_mut().unwrap().try_recv() {
                Ok(Ok(stream)) => match Link::new(stream, MOST[0]) {
                    Ok(link) => {
                        link.send(Message::Hello(HELLO.into(), game.skin, game.name.clone()));
                        self.side = Side::Joined {
                            link,
                            number: 0,
                            ahead: VecDeque::new(),
                            before: u32::MAX,
                            skin: game.skin,
                            name: game.name.clone(),
                            sounds: Vec::new(),
                        };
                        game.notice = "WAITING FOR THE HOST".into();
                    }
                    Err(_) => self.stop(game, State::Join, "CANNOT CONNECT"),
                },
                Ok(Err(why)) => self.stop(game, State::Join, &why),
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => self.stop(game, State::Join, "CANNOT CONNECT"),
            },
            Side::Joined { .. } => self.poll_joined(game, console),
        }
        console.remote = matches!(self.side, Side::Joined { .. });
    }

    fn poll_host(&mut self, game: &mut Game) {
        if matches!(game.state, State::Menu | State::Multiplayer) {
            return self.stop(game, game.state, "");
        }
        let Side::Host { listener, guest } = &mut self.side else { return };
        while let Ok((stream, _)) = listener.accept() {
            let Ok(link) = Link::new(stream, MOST[1]) else { continue };
            if guest.is_some() {
                link.send(Message::Refuse("THE SERVER IS FULL".into()));
            } else {
                *guest = Some(Guest {
                    link,
                    known: false,
                    skin: (0, 0),
                    name: String::new(),
                    queue: default(),
                    last: (0, [0; 2]),
                    sounds: Vec::new(),
                });
            }
        }
        let Some(them) = guest else { return };
        let gone = loop {
            match them.link.next() {
                Err(()) => break true,
                Ok(None) => break false,
                Ok(Some(Message::Hello(hello, skin, name))) if !them.known => {
                    if hello != HELLO {
                        them.link.send(Message::Refuse(format!("THE HOST HAS {HELLO}")));
                        break true;
                    }
                    (them.known, them.skin, them.name) = (true, skin, name);
                }
                Ok(Some(Message::Buttons((number, held, turns)))) if them.known => {
                    // (at most a whole turn)
                    let turns = turns.map(|turn| turn.map(|t| t.clamp(-4096, 4096)));
                    them.queue.push_back((number, held, turns));
                }
                Ok(Some(Message::Skin(skin))) if them.known => {
                    them.skin = skin;
                    if game.players[GUEST].active {
                        game.change(GUEST, skin);
                    }
                }
                Ok(Some(Message::Name(name))) if them.known => {
                    if game.players[GUEST].active {
                        game.players[GUEST].name = clean_name(&name);
                    }
                    them.name = name;
                }
                Ok(Some(Message::Command(from, line))) if them.known && from <= 2 => {
                    let who = if from == 2 { GUEST + 1 } else { GUEST };
                    let (good, text) = match console::run(game, who, &line) {
                        Ok(text) => (true, text),
                        Err(text) => (false, text),
                    };
                    them.link.send(Message::Reply(from, good, text));
                }
                // (not one of ours)
                Ok(Some(_)) => break true,
            }
        };
        if gone {
            *guest = None;
            (GUEST..PLAYERS).for_each(|i| game.part(i));
            game.notice = waiting_notice();
        } else if them.known && game.state == State::Play && !game.players[GUEST].active {
            game.arrive(them.skin, &them.name);
            game.notice.clear();
        }
    }

    fn poll_joined(&mut self, game: &mut Game, console: &mut Console) {
        let Side::Joined { link, ahead, sounds, before, .. } = &mut self.side else { return };
        for line in console.outgoing.drain(..) {
            link.send(Message::Command(0, line));
        }
        for (view, line) in game.orders.drain(..) {
            link.send(Message::Command(view as u8 + 1, line));
        }
        let mut latest = None;
        let mut why = None;
        loop {
            match link.next() {
                Ok(None) => break,
                Ok(Some(Message::World(number, heard, state))) => {
                    sounds.extend(heard);
                    latest = Some((number, state));
                }
                Ok(Some(Message::Reply(to, good, text))) => match to {
                    1 | 2 => game.spawn_menus[to as usize - 1].say(good, text),
                    _ => console.say(if good { Ink::Plain } else { Ink::Error }, text),
                },
                Ok(Some(Message::Wait)) => {}
                Ok(Some(Message::Refuse(text))) => {
                    why = Some(text);
                    break;
                }
                Ok(Some(_)) => {
                    why = Some("THAT IS NOT A SERVER".into());
                    break;
                }
                Err(()) => {
                    why = Some("THE HOST HAS GONE".into());
                    break;
                }
            }
        }
        if let Some((number, state)) = latest.filter(|_| why.is_none()) {
            if game.restore(&state) {
                game.online = Some(GUEST);
                game.state = State::Play;
                game.notice.clear();
                // Catch up with what this player has done since
                ahead.retain(|buttons| buttons.0 > number);
                for &(_, held, turns) in ahead.iter() {
                    follow(game, held, turns);
                }
            } else {
                why = Some("THAT IS NOT A SERVER".into());
            }
        }
        if let Some(why) = why {
            game.ignore_held(*before);
            self.stop(game, State::Join, &why);
        }
    }

    /// Move the game on by a tick, here or there. Gives the sounds to play
    pub fn tick(&mut self, game: &mut Game, held: [u32; 2], turns: [Turn; 2]) -> Vec<(Sound, V3)> {
        // (player 1's menus are for them only)
        let own_turns = [if game.over.is_none() { turns[0] } else { [0; 2] }, turns[1]];
        match &mut self.side {
            Side::Off => {
                game.turned[..GUEST].copy_from_slice(&turns);
                game.tick(held);
            }
            Side::Connecting(_) => game.tick(held),
            Side::Host { guest, .. } => {
                let mut theirs = [0; 2];
                if let Some(them) = guest {
                    // Hurry if they have piled up, without losing a press
                    while them.queue.len() > QUEUE {
                        let skipped = them.queue.pop_front().unwrap();
                        for (i, k) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                            them.queue[0].1[i] |= skipped.1[i];
                            them.queue[0].2[i][k] += skipped.2[i][k];
                        }
                    }
                    if let Some((number, held, turns)) = them.queue.pop_front() {
                        them.last = (number, held);
                        game.turned[GUEST..].copy_from_slice(&turns);
                    }
                    theirs = them.last.1;
                }
                game.turned[..GUEST].copy_from_slice(&own_turns);
                game.tick([held[0], held[1], theirs[0], theirs[1]]);
                if let Some(them) = guest.as_mut().filter(|them| them.known) {
                    if game.state == State::Play && game.players[GUEST].active {
                        them.sounds.extend(&game.sounds);
                        let sounds = them.sounds.clone();
                        if them.link.send(Message::World(them.last.0, sounds, game.snapshot())) {
                            them.sounds.clear();
                        }
                        them.sounds.truncate(32);
                    } else {
                        them.link.send(Message::Wait);
                    }
                }
            }
            Side::Joined { link, number, ahead, before, skin, name, sounds } => {
                let buttons = game.pause(held);
                let hit = held[0] & !*before;
                *before = held[0];
                if game.state != State::Play && hit & (BACK | START | CIRCLE) != 0 {
                    game.ignore_held(held[0]);
                    self.stop(game, State::Multiplayer, "");
                    return Vec::new();
                }
                if *skin != game.skin {
                    *skin = game.skin;
                    link.send(Message::Skin(*skin));
                }
                if *name != game.name {
                    *name = game.name.clone();
                    link.send(Message::Name(name.clone()));
                }
                *number += 1;
                let step = (*number, buttons, own_turns);
                link.send(Message::Buttons(step));
                if game.state == State::Play {
                    // (without news for long, wait for it)
                    if ahead.len() < AHEAD {
                        ahead.push_back(step);
                        follow(game, buttons, own_turns);
                    }
                }
                // The host says what is to be heard
                return std::mem::take(sounds);
            }
        }
        game.sounds.clone()
    }
}

fn default<T: Default>() -> T {
    T::default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::GameData;
    use crate::game::{CROSS, DOWN, JUMP, LEFT, NO, R2, RIGHT, SPAWN, UP};

    struct Computer {
        net: Net,
        game: Game,
        console: Console,
        turn: [Turn; 2],
    }

    impl Computer {
        fn new(port: u16) -> Computer {
            let game = Game::new(GameData::shared());
            Computer {
                net: Net { side: Side::Off, port },
                game,
                console: Console::default(),
                turn: [[0; 2]; 2],
            }
        }

        fn frame(&mut self, held: u32) -> Vec<(Sound, V3)> {
            self.net.poll(&mut self.game, &mut self.console);
            self.net.tick(&mut self.game, [held, 0], self.turn)
        }

        /// with the second player's buttons
        fn both(&mut self, held: [u32; 2]) {
            self.net.poll(&mut self.game, &mut self.console);
            self.net.tick(&mut self.game, held, self.turn);
        }

        fn join(port: u16) -> Computer {
            let mut c = Computer::new(port);
            c.game.state = State::Join;
            c.console.address.text = "127.0.0.1".into();
            c.game.request = Some(Request::Join);
            c
        }
    }

    /// Run both until "done", with these buttons held
    fn run(a: &mut Computer, b: &mut Computer, held: [u32; 2], done: impl Fn(&Game, &Game) -> bool) {
        for _ in 0..600 {
            a.frame(held[0]);
            b.frame(held[1]);
            if done(&a.game, &b.game) {
                return;
            }
            thread::sleep(Duration::from_millis(3));
        }
        panic!("never happened: {:?} {:?} {}", a.game.state, b.game.state, b.game.notice);
    }

    fn run_for(a: &mut Computer, b: &mut Computer, held: [u32; 2], ticks: i32) {
        for _ in 0..ticks {
            a.frame(held[0]);
            b.frame(held[1]);
            thread::sleep(Duration::from_millis(3));
        }
    }

    /// A host in the world, on any free port
    fn hosting() -> Computer {
        let mut host = Computer::new(0);
        host.game.host();
        host.frame(0);
        assert!(host.game.online == Some(0) && host.game.state == State::Play, "{}", host.game.notice);
        host
    }

    fn playing() -> (Computer, Computer) {
        let mut host = hosting();
        let mut guest = Computer::join(host.net.port);
        guest.game.skin = (3, 7);
        run(&mut host, &mut guest, [0, 0], |h, g| h.players[2].is_playing() && g.players[2].is_playing());
        for g in [&host.game, &guest.game] {
            assert_eq!((g.players[2].model, g.players[2].shirt), (3, 7));
        }
        run_for(&mut host, &mut guest, [0, 0], 10);
        (host, guest)
    }

    #[test]
    fn the_guest_goes_to_the_same_map() {
        let map = std::sync::Arc::new(crate::load::load_map(2).unwrap());
        let (mut host, mut guest) = playing();
        host.game.enter_map(2, map.clone());
        // it goes on in the old one until the new one has been read
        run(&mut host, &mut guest, [0, 0], |_, g| g.wanted == Some(2));
        run_for(&mut host, &mut guest, [0, UP], 10);
        assert!(guest.game.place == 0 && guest.game.state == State::Play);
        guest.game.enter_map(2, map.clone());
        run_for(&mut host, &mut guest, [0, 0], 20);
        let at = |c: &Computer| c.game.players.each_ref().map(|p| (p.px, p.py, p.pz));
        assert!(guest.game.wanted.is_none() && at(&host) == at(&guest));
        // and whoever joins there later
        drop(guest);
        for _ in 0..300 {
            if !host.game.players[2].active {
                break;
            }
            host.frame(0);
            thread::sleep(Duration::from_millis(3));
        }
        let mut next = Computer::join(host.net.port);
        run(&mut host, &mut next, [0, 0], |_, g| g.wanted == Some(2));
        run_for(&mut host, &mut next, [0, 0], 10);
        next.game.enter_map(2, map);
        run(&mut host, &mut next, [0, 0], |h, g| h.players[2].is_playing() && g.players[2].is_playing());
        run_for(&mut host, &mut next, [0, 0], 10);
        assert!(at(&host) == at(&next) && next.game.state == State::Play);
    }

    #[test]
    fn they_know_each_others_names() {
        let mut host = Computer::new(0);
        host.game.name = "Zosia".into();
        host.game.host();
        host.frame(0);
        let mut guest = Computer::join(host.net.port);
        // (nobody can send more than a nickname)
        guest.game.name = format!("  Big\n{}", "x".repeat(300));
        run(&mut host, &mut guest, [0, 0], |h, g| h.players[2].is_playing() && g.players[2].is_playing());
        let names = |c: &Computer| c.game.players.each_ref().map(|p| p.name.clone());
        assert_eq!(names(&host), ["Zosia", "", "Bigxxxxxxxxxxxxx", ""]);
        assert_eq!(names(&guest), names(&host));
        // and both can change them in the middle of it
        for c in [&mut host, &mut guest] {
            let online = c.game.online.unwrap();
            c.game.name_box = crate::console::Line::new(["Ala", "", "Ola"][online]);
            c.game.take_name();
            c.game.over = None;
        }
        run(&mut host, &mut guest, [0, 0], |h, g| {
            [h, g].iter().all(|g| g.players[0].name == "Ala" && g.players[2].name == "Ola")
        });
        assert!(guest.game.state == State::Play);
    }

    #[test]
    fn the_guest_hears_everything() {
        let (mut host, mut guest) = playing();
        for sound in [Sound::Launch, Sound::Reload, Sound::Nuke] {
            let Side::Host { guest: Some(them), .. } = &mut host.net.side else { panic!("nobody there") };
            them.sounds.push((sound, [0; 3]));
            let heard = (0..200).any(|_| {
                host.frame(0);
                thread::sleep(Duration::from_millis(3));
                guest.frame(0).iter().any(|s| s.0 == sound)
            });
            assert!(heard && guest.game.state == State::Play, "{sound:?}: {}", guest.game.notice);
        }
    }

    #[test]
    fn plays_together() {
        let (mut host, mut guest) = playing();
        let before = (host.game.players[0].px, host.game.players[2].px);
        run_for(&mut host, &mut guest, [0, UP], 15);
        run_for(&mut host, &mut guest, [0, 0], 15);
        assert!(before.1 - host.game.players[2].px > 150, "the guest did not walk");
        assert_eq!(host.game.players[0].px, before.0);
        run_for(&mut host, &mut guest, [UP, 0], 10);
        run_for(&mut host, &mut guest, [0, 0], 15);
        for i in [0, 2] {
            let (a, b) = (&host.game.players[i], &guest.game.players[i]);
            assert_eq!((a.px, a.pz, a.py, a.yaw, a.hearts), (b.px, b.pz, b.py, b.yaw, b.hearts));
        }
        assert!(before.0 > guest.game.players[0].px, "the host did not walk there");
        // a tap is not lost
        guest.frame(JUMP);
        run(&mut host, &mut guest, [0, 0], |h, _| h.players[2].py < 0);
    }

    #[test]
    fn the_guest_has_the_menu_too_and_votes() {
        let (mut host, mut guest) = playing();
        host.game.set_party(true);
        run(&mut host, &mut guest, [0, 0], |_, g| g.party);
        run_for(&mut host, &mut guest, [0, SPAWN], 2);
        run_for(&mut host, &mut guest, [0, 0], 2);
        assert!(guest.game.spawn_menus[0].open && !host.game.spawn_menus[0].open);
        // what they choose is there for both, and they hear what came of it
        let px = host.game.players[2].px;
        run_for(&mut host, &mut guest, [0, RIGHT], 2);
        run_for(&mut host, &mut guest, [0, CROSS], 2);
        run(&mut host, &mut guest, [0, 0], |h, g| h.cars.len() == 1 && g.cars.len() == 1);
        assert!(guest.game.cars[0].kind == 1 && host.game.players[2].px == px);
        run(&mut host, &mut guest, [0, 0], |_, g| g.spawn_menus[0].answer.as_ref().is_some_and(|a| a.0));
        assert!(guest.console.lines.is_empty());
        // another map is a vote, and the host says no to it
        for answer in [NO, SPAWN] {
            (guest.game.spawn_menus[0].open, guest.game.spawn_menus[0].tab) = (true, 3);
            guest.game.spawn_menus[0].item = 2;
            run_for(&mut host, &mut guest, [0, CROSS], 2);
            run(&mut host, &mut guest, [0, 0], |h, g| h.vote.is_some() && g.vote.is_some());
            assert!(host.game.wanted.is_none() && guest.game.vote.unwrap().by == 2);
            run_for(&mut host, &mut guest, [answer, 0], 2);
            let yes = answer == SPAWN;
            run(&mut host, &mut guest, [0, 0], |_, g| g.vote.is_some_and(|v| v.result == Some(yes)));
            run(&mut host, &mut guest, [0, 0], |h, g| h.vote.is_none() && g.vote.is_none());
            assert!(host.game.wanted == yes.then_some(2) && guest.game.wanted.is_none());
        }
    }

    #[test]
    fn two_can_play_at_each_computer() {
        let (mut host, mut guest) = playing();
        let mut both = |ours: [u32; 2], theirs: [u32; 2], ticks: i32| {
            for _ in 0..ticks {
                host.both(ours);
                guest.both(theirs);
                thread::sleep(Duration::from_millis(3));
            }
            [&host, &guest].map(|c| c.game.players.clone())
        };
        let active = |p: &[crate::game::Player; PLAYERS]| p.each_ref().map(|p| p.is_playing());
        // Start, a character, another shirt than none, and in they are
        for button in [START, 0, CROSS, 0, RIGHT, 0, CROSS, 0] {
            both([0, button], [0, 0], 2);
        }
        let [h, g] = both([0; 2], [0; 2], 15);
        assert!(active(&h) == [true, true, true, false] && active(&g) == active(&h));
        for button in [START, 0, CROSS, 0, RIGHT, 0, CROSS, 0] {
            both([0, 0], [0, button], 2);
        }
        let [h, g] = both([0; 2], [0; 2], 15);
        assert!(active(&h) == [true; 4] && active(&g) == [true; 4]);
        assert!(h[1].shirt == 1 && g[1].shirt == 1 && h[3].shirt == 1 && g[3].shirt == 1);
        // each has their own buttons
        let before = h.each_ref().map(|p| p.px);
        both([0, 0], [0, UP], 20);
        let [h, g] = both([0; 2], [0; 2], 25);
        let moved: Vec<bool> = (0..4).map(|i| h[i].px != before[i]).collect();
        assert_eq!(moved, [false, false, false, true]);
        both([0, UP], [0, 0], 20);
        let [h2, g2] = both([0; 2], [0; 2], 25);
        assert!(h2[1].px != h[1].px && h2[3].px == h[3].px);
        assert!((0..4).all(|i| h2[i].px == g2[i].px) && g[3].px == h[3].px);
        // and goes alone
        both([0, 0], [0, START], 2);
        let [h, g] = both([0; 2], [0; 2], 15);
        assert!(active(&h) == [true, true, true, false] && active(&g) == active(&h));
        assert!(crate::scene::is_split(&host.game) && !crate::scene::is_split(&guest.game));
        // or with the other at their computer
        drop(guest);
        for _ in 0..300 {
            host.frame(0);
            thread::sleep(Duration::from_millis(3));
            if !host.game.players[GUEST].active {
                break;
            }
        }
        assert_eq!(active(&host.game.players), [true, true, false, false]);
    }

    #[test]
    fn the_guest_aims_with_the_mouse() {
        use crate::game::TRIANGLE;
        let (mut host, mut guest) = playing();
        run_for(&mut host, &mut guest, [0, TRIANGLE], 3);
        run_for(&mut host, &mut guest, [0, 0], 8);
        run_for(&mut host, &mut guest, [0, CROSS], 3);
        run_for(&mut host, &mut guest, [0, 0], 50);
        run_for(&mut host, &mut guest, [0, R2], 20);
        let (yaw, pitch) = (host.game.players[2].yaw, host.game.players[2].pitch);
        guest.turn[0] = [20, 10];
        run_for(&mut host, &mut guest, [0, R2], 10);
        guest.turn[0] = [0, 0];
        run_for(&mut host, &mut guest, [0, R2], 15);
        for g in [&host.game, &guest.game] {
            assert_eq!((g.players[2].yaw, g.players[2].pitch), ((yaw + 200) & 4095, pitch + 100));
        }
    }

    #[test]
    fn the_guest_feels_no_delay() {
        let (_host, mut guest) = playing();
        // with no word from the host, one's own buttons still work at once
        let before = guest.game.players[2].px;
        guest.frame(UP);
        guest.frame(UP);
        assert!(guest.game.players[2].px < before);
        for _ in 0..100 {
            guest.net.tick(&mut guest.game, [UP, 0], [[0; 2]; 2]);
        }
        let Side::Joined { ahead, .. } = &guest.net.side else { panic!() };
        assert_eq!(ahead.len(), AHEAD);
    }

    #[test]
    fn the_guest_has_a_console_with_their_own_rights() {
        let (mut host, mut guest) = playing();
        let mut ask = |host: &mut Computer, line: &str| {
            guest.console.outgoing.push(line.into());
            let before = guest.console.lines.len();
            for _ in 0..600 {
                host.frame(0);
                guest.frame(0);
                if guest.console.lines.len() > before {
                    break;
                }
                thread::sleep(Duration::from_millis(3));
            }
            let noclip = host.game.players.each_ref().map(|p| p.noclip);
            (guest.console.lines.last().expect("an answer").0, noclip)
        };
        assert_eq!(ask(&mut host, "noclip"), (Ink::Error, [false; 4]));
        assert_eq!(ask(&mut host, "sv_cheats 1"), (Ink::Error, [false; 4]));
        host.game.set_cheats(true, false);
        assert_eq!(ask(&mut host, "noclip p1"), (Ink::Error, [false; 4]));
        assert_eq!(ask(&mut host, "noclip"), (Ink::Plain, [false, false, true, false]));
        assert_eq!(ask(&mut host, "spawn renault").0, Ink::Plain);
        assert_eq!(host.game.cars.len(), 1);
    }

    /// Down to the last item of the menu over the world
    fn quit(host: &mut Computer, guest: &mut Computer, who: usize) {
        for _ in 0..3 {
            for held in [0, DOWN, 0] {
                run_for(host, guest, if who == 0 { [held, 0] } else { [0, held] }, 1);
            }
        }
    }

    #[test]
    fn the_guest_changes_clothes() {
        let (mut host, mut guest) = playing();
        run_for(&mut host, &mut guest, [0, START], 2);
        for button in [0, DOWN, 0, DOWN, 0, CROSS, 0, RIGHT, 0, DOWN, 0, LEFT, 0] {
            run_for(&mut host, &mut guest, [0, button], 1);
        }
        assert_eq!(guest.game.skin, (4, 6));
        run(&mut host, &mut guest, [0, 0], |h, g| {
            [h, g].iter().all(|g| (g.players[2].model, g.players[2].shirt) == (4, 6))
        });
        run_for(&mut host, &mut guest, [0, 0], 5);
        for g in [&host.game, &guest.game] {
            assert_eq!(g.poses[2].body.len(), g.data.look(4, 6).num_verts);
        }
    }

    #[test]
    fn leaving_ends_it_for_the_other() {
        let (mut host, mut guest) = playing();
        // the menu is over the world, which goes on
        run_for(&mut host, &mut guest, [0, BACK], 2);
        run_for(&mut host, &mut guest, [0, 0], 2);
        let before = host.game.players[2].px;
        run_for(&mut host, &mut guest, [0, UP], 8);
        assert!(guest.game.over == Some(State::Paused) && host.game.players[2].px == before);
        quit(&mut host, &mut guest, 1);
        run(&mut host, &mut guest, [0, CROSS], |h, g| g.state == State::Menu && !h.players[2].active);
        assert!(host.game.state == State::Play && guest.game.online.is_none());
        // and the host is ready for the next
        let mut next = Computer::join(host.net.port);
        run(&mut host, &mut next, [0, 0], |h, g| h.players[2].is_playing() && g.state == State::Play);
        // the host goes back to the menu
        run_for(&mut host, &mut next, [BACK, 0], 2);
        quit(&mut host, &mut next, 0);
        run(&mut host, &mut next, [CROSS, 0], |h, g| h.state == State::Menu && g.state == State::Join);
        assert_eq!(next.game.notice, "THE HOST HAS GONE");
        assert!(!host.net.is_on() && !next.net.is_on());
    }

    #[test]
    fn strangers_are_refused() {
        let (mut host, mut guest) = playing();
        let mut third = Computer::join(host.net.port);
        run(&mut host, &mut third, [0, 0], |_, g| g.notice == "THE SERVER IS FULL");
        guest.frame(0);
        assert!(guest.game.state == State::Play);

        // nobody there, and something that is no game at all
        let mut host = hosting();
        let mut nonsense = TcpStream::connect(("127.0.0.1", host.net.port)).unwrap();
        nonsense.write_all(b"GET / HTTP/1.1\r\n\r\n").unwrap();
        for _ in 0..30 {
            host.frame(0);
            thread::sleep(Duration::from_millis(3));
        }
        let Side::Host { guest, .. } = &host.net.side else { panic!() };
        assert!(guest.is_none() && host.game.state == State::Play);
        let port = host.net.port;
        drop(host);
        let mut alone = Computer::join(port);
        let mut other = Computer::new(0);
        run(&mut other, &mut alone, [0, 0], |_, g| g.notice == "NO SERVER THERE" && g.state == State::Join);
    }

    #[test]
    fn a_taken_port_is_reported() {
        let host = hosting();
        let mut second = Computer::new(host.net.port);
        second.game.host();
        second.frame(0);
        assert!(second.game.state == State::Multiplayer && second.game.notice.contains("IN USE"));
    }

    #[test]
    fn broken_states_are_refused() {
        let (host, mut guest) = playing();
        let good = host.game.snapshot();
        println!("{} bytes a tick", good.len());
        assert!(good.len() < 4000 && guest.game.restore(&good));
        assert!(!guest.game.restore(&good[..good.len() - 1]) && !guest.game.restore(&[]));
        for i in 0..good.len() {
            let mut bad = good.clone();
            bad[i] ^= 0xff;
            guest.game.restore(&bad); // (refused or not, it must not crash)
        }
    }

    #[test]
    fn every_real_state_is_accepted() {
        use crate::game::{DOOR, DROP, FIRE, ITEMS, NOCLIP, R1, R2, REFILL, RUN, SQUARE, VIEW};
        let mut random = 99u32;
        let mut next = |below: usize| {
            random = random.wrapping_mul(1664525).wrapping_add(1013904223);
            (random >> 16) as usize % below
        };
        let (mut a, mut b) = (Game::new(GameData::shared()), Game::new(GameData::shared()));
        for _ in 0..2 {
            a.tick([CROSS, 0]);
            a.tick([0, 0]);
        }
        a.join(1);
        a.set_cheats(true, false);
        let choices = [
            UP,
            UP,
            UP | RUN,
            DOWN,
            LEFT,
            RIGHT,
            CROSS,
            JUMP,
            R2,
            R2 | FIRE,
            DOOR,
            ITEMS,
            NOCLIP,
            R1,
            UP | JUMP,
            VIEW,
            REFILL,
            R2 | SQUARE,
            DROP,
        ];
        let mut held = [0; 2];
        for tick in 0..9000 {
            if tick % 7 == 0 {
                held = [0, 1].map(|_| choices[next(choices.len())] | choices[next(choices.len())]);
            }
            if tick % 300 == 0 {
                let _ = a.spawn_car(tick / 300 % 2, tick / 300 % 3);
                let _ = a.spawn_enemy(tick / 300 % 2);
                let _ = a.players[tick / 300 % 2].give(tick / 600 % 2);
            }
            if tick % 400 == 0 {
                (0..2).for_each(|i| a.players[i].equipped = true);
            }
            if tick % 700 == 0 {
                let _ = a.flip_car(0);
            }
            a.turned = [(); 4].map(|_| [next(300) as i32 - 150, next(300) as i32 - 150]);
            a.tick(held);
            assert!(b.restore(&a.snapshot()), "tick {tick}: {}", a.nonsense());
        }
    }
}
