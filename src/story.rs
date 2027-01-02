//! What there is to do on the first map: four sticky notes to find while something hunts
//! everybody, and then the PC, which wants the address that is on them. The computer that
//! runs the game decides what happens, and the others are told.

use bevy::math::Vec3;

use crate::data::{Map, V3};
use crate::game::*;
use crate::wire::{wire, wire_enum};

/// 60ths of a second that the first look at the player takes
pub const INTRO: i32 = 240;
/// and from being caught until everything starts again
const CAUGHT: i32 = TITLE_END;
/// Where the monster comes from: from where the first player starts, as on the screen
const LAIR: (i32, i32) = (-29000, -6500);
/// The houses, in metres on the map: from and to along x, and then z
const HOUSES: [[f32; 4]; 3] = [[31.0, 88.0, -8.0, 2.0], [-36.0, 21.0, -8.0, 2.0], [-4.0, 21.0, 25.0, 35.0]];
/// How high over the floor the middle of a note is, and half of how large one is, in units
const EYE: i32 = 330;
pub const NOTE: i32 = 40;
/// How far from a wall one stands at most in front of a note, and how near to take it
const WALL: f32 = 230.0;
const TAKE: f32 = 420.0;
/// How far apart they are, if there is room
const APART: f32 = 2400.0;
/// Until a text is there, and until it has gone
const COMES: i32 = 60;
const GOES: i32 = 45;

const FIND: &str = "OBJECTIVE: Find Sticky Notes";
const TYPE: &str = "Congratulations! Now go to the PC and type in the IP address";

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub enum Phase {
    /// a map without any of this
    #[default]
    None,
    /// until the gate opens
    Locked,
    Search,
    /// all notes are found
    Found,
    /// somebody is at the PC
    Typing,
    Connected,
}

/// One of the sticky notes. Its place in the address is that in the list
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Note {
    /// its middle
    pub at: V3,
    /// which way the wall is: a number in WAYS
    pub wall: i32,
    pub number: i32,
    pub taken: bool,
}

/// Along x and z
const WAYS: [(i32, i32); 4] = [(1, 0), (-1, 0), (0, 1), (0, -1)];

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Story {
    pub phase: Phase,
    /// how long that has gone on
    pub since: i32,
    pub notes: Vec<Note>,
    /// how long ago the monster got somebody, or 0
    pub caught: i32,
}

wire_enum!(Phase { None, Locked, Search, Found, Typing, Connected });
wire!(Note { at, wall, number, taken });
wire!(Story { phase, since, notes, caught });

/// Numbers by chance
struct Dice(u64);

impl Dice {
    /// One below "sides"
    fn roll(&mut self, sides: usize) -> usize {
        // (splitmix64)
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        ((z ^ (z >> 31)) % sides as u64) as usize
    }
}

/// Something that is different every time
pub fn chance() -> u64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    now.map_or(1, |t| t.as_nanos() as u64)
}

/// The floors in each of the houses that one can walk to, and from there to the PC
pub fn rooms(map: &Map, pc: Vec3) -> Vec<Vec<usize>> {
    let nav = &map.nav;
    let mut shut = vec![false; nav.squares()];
    for panel in &map.fences {
        for k in -12..=12 {
            let (x, _, z) = crate::car::in_units(panel.base + panel.along * panel.half * k as f32 / 12.0);
            if let Some(square) = nav.square(x, z) {
                shut[square] = true;
            }
        }
    }
    let (x, y, z) = crate::car::in_units(pc);
    let start = nav.nearest(map.spawn_x, map.spawn_z, 0);
    let end = nav.nearest(x, z, (-y).div_euclid(map.height_unit) - 7);
    let (Some(start), Some(end)) = (start, end) else { return Vec::new() };
    let (there, back) = (nav.walkable(start, false, &shut), nav.walkable(end, true, &shut));
    let good: Vec<usize> = (0..there.len()).filter(|&n| there[n] && back[n] && nav.is_inside(n)).collect();
    let within = |n: usize, house: &[f32; 4]| {
        let (x, z, _) = nav.spot(n);
        let at = crate::car::in_metres(x, 0, z);
        (house[0]..house[1]).contains(&at.x) && (house[2]..house[3]).contains(&at.z)
    };
    HOUSES.iter().map(|house| good.iter().copied().filter(|&n| within(n, house)).collect()).collect()
}

/// How far away the wall is from a place, straight along one of WAYS, if that is a wall
fn wall_from(map: &Map, from: Vec3, way: Vec3) -> Option<f32> {
    let mut nearest: Option<(f32, bool)> = None;
    for tri in &map.tris {
        let [a, b, c] = tri.pos.map(|p| Vec3::from(p.map(|v| v as f32)));
        let (low, high) = (a.min(b).min(c) - from, a.max(b).max(c) - from);
        let reach = way * WALL;
        if low.cmpgt(reach.max(Vec3::ZERO)).any() || high.cmplt(reach.min(Vec3::ZERO)).any() {
            continue;
        }
        let normal = (b - a).cross(c - a);
        let along = normal.dot(way);
        if along.abs() < 1e-3 {
            continue;
        }
        let far = normal.dot(a - from) / along;
        let at = from + way * far;
        let side = |p: Vec3, q: Vec3| (q - p).cross(at - p).dot(normal) >= 0.0;
        if far > 0.0 && side(a, b) && side(b, c) && side(c, a) && nearest.is_none_or(|n| far < n.0) {
            // (plants and the like are no wall)
            let flat = along.abs() > 0.98 * normal.length() && tri.flags & 1 == 0;
            nearest = Some((far, flat));
        }
    }
    nearest.filter(|n| n.1 && n.0 > 25.0 && n.0 < WALL).map(|n| n.0)
}

impl Note {
    /// Which way it faces, in Bevy's axes
    pub fn out(&self) -> Vec3 {
        let (x, z) = WAYS[self.wall as usize];
        Vec3::new(-x as f32, 0.0, z as f32)
    }

    /// On a wall by the middle of a square, if there is one that is flat and wide enough
    fn by(map: &Map, node: usize, wall: usize, number: i32) -> Option<Note> {
        let (x, z, floor) = map.nav.spot(node);
        let (a, b) = WAYS[wall];
        let way = Vec3::new(a as f32, 0.0, b as f32);
        let eye = Vec3::new(x as f32, (-floor * map.height_unit - EYE) as f32, z as f32);
        let far = wall_from(map, eye, way)?;
        let side = Vec3::new(way.z, 0.0, way.x) * NOTE as f32;
        let up = Vec3::Y * NOTE as f32;
        let flat = [side + up, side - up, -side + up, -side - up]
            .iter()
            .all(|&corner| wall_from(map, eye + corner, way).is_some_and(|f| (f - far).abs() < 3.0));
        let at = eye + way * (far - 6.0);
        flat.then(|| Note {
            at: [at.x, at.y, at.z].map(|v| v as i32),
            wall: wall as i32,
            number,
            taken: false,
        })
    }
}

impl Story {
    /// Another four notes, somewhere else
    pub fn new(map: &Map, rooms: &[Vec<usize>], seed: u64) -> Story {
        let mut dice = Dice(seed);
        let mut numbers: Vec<i32> = Vec::new();
        while numbers.len() < 4 {
            // (one of them is no part of any address there is)
            let number = if numbers.is_empty() { 256 + dice.roll(744) } else { 1 + dice.roll(254) } as i32;
            if !numbers.contains(&number) {
                numbers.push(number);
            }
        }
        let place = dice.roll(4);
        numbers.swap(0, place);
        let rooms: Vec<&Vec<usize>> = rooms.iter().filter(|room| !room.is_empty()).collect();
        let mut notes: Vec<Note> = Vec::new();
        for tries in 0..4000 {
            if notes.len() == 4 || rooms.is_empty() {
                break;
            }
            let room = rooms[dice.roll(rooms.len())];
            let (node, wall) = (room[dice.roll(room.len())], dice.roll(4));
            let Some(note) = Note::by(map, node, wall, numbers[notes.len()]) else { continue };
            let apart = if tries < 2000 { APART } else { 300.0 };
            let at = |note: &Note| Vec3::from(note.at.map(|v| v as f32));
            if notes.iter().all(|other| at(other).distance(at(&note)) > apart) {
                notes.push(note);
            }
        }
        if notes.len() < 4 {
            return Story::default();
        }
        Story { phase: Phase::Locked, since: 0, notes, caught: 0 }
    }

    pub fn makes_sense(&self) -> bool {
        let place = |v: &i32| (-(1 << 20)..1 << 20).contains(v);
        (0..=10000).contains(&self.since)
            && (0..=CAUGHT * 2).contains(&self.caught)
            && self.notes.len() == if self.phase == Phase::None { 0 } else { 4 }
            && self.notes.iter().all(|note| {
                note.at.iter().all(place) && (0..4).contains(&note.wall) && (0..1000).contains(&note.number)
            })
    }

    fn go(&mut self, phase: Phase) {
        (self.phase, self.since) = (phase, 0);
    }

    /// What is on the notes, put together
    pub fn address(&self) -> String {
        self.notes.iter().map(|note| note.number.to_string()).collect::<Vec<_>>().join(".")
    }

    /// Whether that is what was typed, now that the PC waits for it
    pub fn is_address(&self, typed: &str) -> bool {
        let typed = typed.trim().to_ascii_lowercase();
        let typed = typed.strip_prefix("http://").or(typed.strip_prefix("https://")).unwrap_or(&typed);
        self.phase == Phase::Typing && typed.trim_end_matches('/') == self.address()
    }

    /// The PC goes there. False if that is not where it is
    pub fn connect(&mut self, typed: &str) -> bool {
        let right = self.is_address(typed);
        if right {
            self.go(Phase::Connected);
        }
        right
    }

    /// What everybody is to do, and how solid that is, 0-255
    pub fn objective(&self) -> Option<(&'static str, u8)> {
        let t = self.since;
        let comes = |start: i32| (crate::math::ramp(t, start, start + COMES)).min(255) as u8;
        let goes = || (256 - crate::math::ramp(t, 0, GOES)).min(255) as u8;
        let (text, alpha) = match self.phase {
            Phase::None | Phase::Locked => return None,
            Phase::Search => (FIND, comes(0)),
            Phase::Found if t < GOES => (FIND, goes()),
            Phase::Found => (TYPE, comes(GOES)),
            Phase::Typing => (TYPE, 255),
            Phase::Connected => (TYPE, goes()),
        };
        (alpha > 0).then_some((text, alpha))
    }

    /// The numbers that have been found, and those that have not
    pub fn found(&self) -> Option<String> {
        if !matches!(self.phase, Phase::Search | Phase::Found | Phase::Typing) {
            return None;
        }
        let shown = |(i, note): (usize, &Note)| {
            format!("{}:{}", i + 1, if note.taken { note.number.to_string() } else { "?".into() })
        };
        Some(self.notes.iter().enumerate().map(shown).collect::<Vec<_>>().join("  "))
    }
}

impl Game {
    /// Everything about this from the start, if the map has it
    pub fn reset_story(&mut self) {
        self.monsters.clear();
        self.story = Story::default();
        if self.with_story && self.place == 0 {
            let data = self.data.clone();
            let rooms = data.rooms.get_or_init(|| rooms(&self.map, data.pc.table));
            self.story = Story::new(&self.map, rooms, chance());
        }
    }

    /// Show somebody who comes to the map where they are
    pub fn start_intro(&mut self, index: usize) {
        if self.with_story && self.place == 0 {
            (self.players[index].intro, self.players[index].first) = (INTRO, false);
        }
    }

    /// The note somebody could take: they are near it, and look at it
    pub fn note_at(&self, p: &Player) -> Option<usize> {
        if self.story.phase != Phase::Search || p.hearts <= 0 || p.car.is_some() || p.down.is_some() {
            return None;
        }
        let near = |note: &Note| {
            let (dx, dz) = ((note.at[0] - p.px) as f32, (note.at[2] - p.pz) as f32);
            let away = dx.hypot(dz);
            let (s, c) = (crate::math::isin(p.cam_yaw) as f32, crate::math::icos(p.cam_yaw) as f32);
            let ahead = -(s * dx + c * dz) / 4096.0;
            let (x, z) = WAYS[note.wall as usize];
            // (on this side of the wall, and on this floor)
            let in_front = dx * x as f32 + dz * z as f32;
            let level = (100..600).contains(&(p.py - note.at[1]));
            (!note.taken && away < TAKE && ahead > away * 0.5 && in_front > 0.0 && level).then_some(away)
        };
        let all = self.story.notes.iter().enumerate().filter_map(|(i, note)| Some((i, near(note)?)));
        all.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
    }

    pub fn update_story(&mut self, dt: i32) {
        // (another computer does this for a guest)
        if self.is_guest() {
            return;
        }
        if self.story.caught > 0 {
            self.story.caught += dt;
            if self.story.caught >= CAUGHT {
                self.restart();
            }
            return;
        }
        self.story.since = (self.story.since + dt).min(10000);
        match self.story.phase {
            Phase::Locked if self.gate != Gate::Closed || self.is_past_gate() => {
                self.story.go(Phase::Search);
                self.monster_from(self.map.spawn_x + LAIR.0, self.map.spawn_z + LAIR.1);
            }
            Phase::Search if self.story.notes.iter().all(|note| note.taken) => self.story.go(Phase::Found),
            Phase::Found if self.players.iter().any(|p| p.is_playing() && p.using) => {
                self.story.go(Phase::Typing);
                self.monsters.clear();
            }
            _ => {}
        }
    }

    /// Whether somebody is behind the gate without having opened it: the fence has an end
    fn is_past_gate(&self) -> bool {
        let inside = self.map.gate_x0 - 1200;
        self.players.iter().any(|p| p.is_playing() && p.intro == 0 && !p.noclip && p.px < inside)
    }

    /// The whole level again, for everybody
    fn restart(&mut self) {
        self.reset_world();
        for i in 0..PLAYERS {
            if self.players[i].is_playing() {
                let show = self.players[i].show_info;
                self.spawn(i);
                self.players[i].show_info = show;
                self.start_intro(i);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::run;
    use crate::data::GameData;

    fn hold(g: &mut Game, ticks: usize, held: u32) {
        for _ in 0..ticks {
            g.tick([held, 0]);
        }
    }

    /// The game as it is played, once the first look is over
    fn playing() -> Game {
        let mut g = Game::new(GameData::shared());
        g.with_story = true;
        g.tick([CROSS, 0]);
        g.tick([0; 2]);
        g
    }

    /// The same with the gate open, and nobody who hunts
    fn searching() -> Game {
        let mut g = playing();
        hold(&mut g, INTRO as usize, 0);
        g.ai = false;
        g.gate = Gate::Opening;
        hold(&mut g, 1, 0);
        assert!(g.story.phase == Phase::Search && g.monsters.len() == 1);
        g
    }

    /// Put somebody in front of a note, looking at it
    fn go_to_note(g: &mut Game, who: usize, i: usize) {
        let note = g.story.notes[i];
        let (a, b) = WAYS[note.wall as usize];
        let height = (-note.at[1]).div_euclid(g.map.height_unit) - 13;
        // (the note is by the middle of a square)
        let spot = (20..WALL as i32).step_by(10).find_map(|far| {
            let (x, z) = (note.at[0] - a * far, note.at[2] - b * far);
            let floor = g.floor_from(x, z, height);
            (floor != BLOCKED && (floor - height).abs() < 6).then_some((x, z, floor))
        });
        g.stand(who, spot.expect("a floor in front of it"));
        g.players[who].face(crate::enemy::towards(a, b));
    }

    fn find_all(g: &mut Game) {
        for i in 0..4 {
            go_to_note(g, 0, i);
            hold(g, 1, 0);
            assert_eq!(g.note_at(&g.players[0]), Some(i));
            hold(g, 1, USE);
        }
        hold(g, 2, 0);
        assert!(g.story.phase == Phase::Found && g.monsters.len() == 1);
    }

    #[test]
    fn notes_are_in_the_houses_and_lead_nowhere() {
        let data = GameData::shared();
        let all = rooms(&data.map, data.pc.table);
        println!("{:?} places", all.iter().map(Vec::len).collect::<Vec<_>>());
        assert!(all.iter().all(|room| room.len() > 50));
        let began = std::time::Instant::now();
        let mut first: Vec<V3> = Vec::new();
        for seed in 0..60 {
            let story = Story::new(&data.map, &all, seed * 77);
            assert!(story.phase == Phase::Locked && story.makes_sense(), "{seed}");
            let numbers: Vec<i32> = story.notes.iter().map(|n| n.number).collect();
            assert_eq!(numbers.iter().filter(|&&n| n > 255).count(), 1);
            assert!((0..4).all(|i| !numbers[..i].contains(&numbers[i])));
            assert!(story.address().parse::<std::net::Ipv4Addr>().is_err());
            for note in &story.notes {
                let at = crate::car::in_metres(note.at[0], note.at[1], note.at[2]);
                let inside = |h: &[f32; 4]| {
                    (h[0] - 1.0..h[1] + 1.0).contains(&at.x) && (h[2] - 1.0..h[3] + 1.0).contains(&at.z)
                };
                assert!(HOUSES.iter().any(inside), "{at}");
            }
            first.push(story.notes[0].at);
        }
        println!("60 times in {:?}", began.elapsed());
        first.sort();
        first.dedup();
        assert!(first.len() > 50);
    }

    #[test]
    fn nobody_moves_during_the_first_look() {
        let mut g = playing();
        let at = (g.players[0].px, g.players[0].pz);
        g.turned[0] = [500, 100];
        let yaw = g.players[0].cam_yaw;
        for _ in 0..INTRO / DT - 2 {
            g.tick([UP | JUMP | RIGHT, 0]);
        }
        let p = &g.players[0];
        assert!(p.intro > 0 && (p.px, p.pz) == at && !p.jump_is_on() && p.cam_yaw == yaw);
        hold(&mut g, 30, UP);
        assert!(g.players[0].intro == 0 && (g.players[0].px, g.players[0].pz) != at);
        // others have one of their own
        g.arrive((0, 0), "Bob");
        assert!(g.players[GUEST].intro == INTRO && g.players[0].intro == 0);
    }

    #[test]
    fn the_gate_starts_the_search() {
        let mut g = playing();
        hold(&mut g, INTRO as usize, 0);
        assert!(g.story.objective().is_none() && g.monsters.is_empty() && !g.has_spawn_menu());
        let mut g = searching();
        hold(&mut g, 20, 0);
        let m = &g.monsters[0];
        let (x, z) = (m.x() - g.map.spawn_x, m.z() - g.map.spawn_z);
        assert!((x + 29000).abs() < 100 && (z + 6500).abs() < 100, "{x} {z}");
        assert_eq!(g.story.objective().unwrap().0, "OBJECTIVE: Find Sticky Notes");
    }

    #[test]
    fn who_walks_round_the_fence_starts_it_too() {
        let mut g = playing();
        hold(&mut g, INTRO as usize, 0);
        g.stand(0, (g.map.gate_x0 - 1300, 8000, 0));
        hold(&mut g, 2, 0);
        assert!(g.gate == Gate::Closed && g.story.phase == Phase::Search && g.monsters.len() == 1);
    }

    #[test]
    fn notes_lead_to_the_pc_and_from_there_to_the_redroom() {
        let mut g = searching();
        let address = g.story.address();
        assert!(!g.story.connect(&address), "too early");
        find_all(&mut g);
        hold(&mut g, 60, 0);
        assert!(g.story.objective().unwrap().0.starts_with("Congratulations!"));
        assert!(run(&mut g, 0, &format!("redroom {address}")).is_err());
        // at the PC
        g.players[0].using = true;
        hold(&mut g, 1, 0);
        assert!(g.story.phase == Phase::Typing && g.monsters.is_empty());
        for wrong in ["", "1.2.3.4", "youtube.com", &address[1..]] {
            assert!(!g.story.is_address(wrong), "{wrong}");
        }
        assert!(g.story.is_address(&format!(" http://{address}/ ")));
        let mut there = Game::new(GameData::shared());
        assert!(there.restore(&g.snapshot()) && there.story == g.story);
        // somebody from elsewhere types it in
        g.players[0].using = false;
        g.arrive((0, 0), "Bob");
        assert!(run(&mut g, GUEST, &format!("redroom {address}")).is_err(), "not at the PC");
        g.players[GUEST].using = true;
        run(&mut g, GUEST, &format!("redroom {address}")).unwrap();
        assert_eq!(g.story.phase, Phase::Connected);
        assert!(run(&mut g, 0, &format!("redroom {address}")).unwrap_err().contains("Unknown"));
    }

    #[test]
    fn whoever_is_caught_starts_it_again_for_everybody() {
        let mut g = searching();
        g.arrive((0, 0), "Bob");
        hold(&mut g, INTRO as usize, 0);
        g.ai = true;
        go_to_note(&mut g, GUEST, 2);
        hold(&mut g, 1, 0);
        g.tick([0, 0, USE]);
        assert!(g.story.notes[2].taken);
        let before = g.story.address();
        let (x, _, z) = (g.monsters[0].x(), 0, g.monsters[0].z());
        let floor = g.monsters[0].floor;
        g.stand(GUEST, (x + 100, z, floor));
        hold(&mut g, 2, 0);
        assert!(g.players[GUEST].hearts == 0 && g.story.caught > 0 && g.players[0].hearts == MAX_HEARTS);
        let mut there = Game::new(GameData::shared());
        assert!(there.restore(&g.snapshot()) && there.monsters.len() == 1);
        hold(&mut g, CAUGHT as usize / 2 + 1, 0);
        assert!(g.story.phase == Phase::Locked && g.story.address() != before && g.monsters.is_empty());
        for i in [0, GUEST] {
            let p = &g.players[i];
            assert!(p.hearts == MAX_HEARTS && p.intro > INTRO - 10 && p.px == g.map.spawn_x);
        }
    }

    #[test]
    fn other_maps_have_none_of_it() {
        let mut g = playing();
        let map = g.data.map.clone();
        g.enter_map(1, map);
        assert!(g.story.phase == Phase::None && g.players[0].intro == 0);
        g.gate = Gate::Opening;
        hold(&mut g, 5, 0);
        assert!(g.monsters.is_empty());
    }
}
