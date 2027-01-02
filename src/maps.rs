//! Changing the map. Another one is read in the background, which takes a moment, and
//! the game goes on in the old one until it is there.

use std::collections::HashMap;
use std::sync::{mpsc, Arc, Mutex};

use bevy::prelude::*;

use crate::console::{Console, Ink};
use crate::data::Map;
use crate::load::load_map;
use crate::Running;

/// What they are called on the screen, and in the console
pub const MAPS: [(&str, &[&str]); 3] = [
    ("DEATHMATCH", &["deathmatch", "dm"]),
    ("CITY", &["city", "city1", "city 1"]),
    ("CITY 2", &["city2", "city 2"]),
];

/// The map that is meant by a name
pub fn find(name: &str) -> Option<usize> {
    let name = name.trim().to_lowercase();
    let name = name.strip_suffix(".glb").unwrap_or(&name);
    MAPS.iter().position(|(_, names)| names.contains(&name))
}

type Read = Result<Arc<Map>, String>;

#[derive(Resource, Default)]
pub struct Maps {
    /// those that have been read, which are kept
    here: HashMap<usize, Arc<Map>>,
    coming: Option<(usize, Mutex<mpsc::Receiver<Read>>)>,
}

/// Read the map that is asked for, and go there
pub fn update(mut game: ResMut<Running>, mut maps: ResMut<Maps>, mut console: ResMut<Console>) {
    let maps = &mut *maps;
    if let Some((which, from)) = &maps.coming {
        let read = match from.lock().expect("nobody else has it").try_recv() {
            Ok(read) => read,
            Err(mpsc::TryRecvError::Empty) => return,
            // (it stopped half way)
            Err(mpsc::TryRecvError::Disconnected) => Err(format!("Can't read the map {}", MAPS[*which].0)),
        };
        let which = *which;
        maps.coming = None;
        match read {
            Ok(map) => {
                maps.here.insert(which, map);
            }
            Err(problem) => {
                console.say(Ink::Error, problem);
                // (a guest without the host's map cannot go on there)
                if game.0.wanted == Some(which) {
                    game.0.map_is_missing();
                }
            }
        }
    }
    let game = &mut game.0;
    let Some(which) = game.wanted else { return };
    if which == 0 {
        maps.here.entry(0).or_insert_with(|| game.data.map.clone());
    }
    if let Some(map) = maps.here.get(&which) {
        game.enter_map(which, map.clone());
        return;
    }
    let (to, from) = mpsc::channel();
    maps.coming = Some((which, Mutex::new(from)));
    std::thread::spawn(move || {
        let _ = to.send(load_map(which).map(Arc::new));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::run;
    use crate::data::GameData;
    use crate::game::{Game, State, RUN, UP};

    fn hold(g: &mut Game, ticks: usize, held: u32) {
        for _ in 0..ticks {
            g.tick([held, 0]);
        }
    }

    #[test]
    fn maps_are_found_by_their_names() {
        for (name, which) in
            [("dm", 0), ("deathmatch", 0), ("City", 1), ("city2", 2), ("CITY 2", 2), ("city2.glb", 2)]
        {
            assert_eq!(find(name), Some(which), "{name}");
        }
        assert!(find("moon").is_none() && find("").is_none());
    }

    #[test]
    fn the_console_changes_the_map() {
        let mut g = Game::new(GameData::shared());
        assert!(run(&mut g, 0, "map moon").is_err() && run(&mut g, 0, "map").unwrap().contains("city2"));
        run(&mut g, 0, "map city 2").unwrap();
        assert_eq!(g.wanted, Some(2));
        // nobody else, whatever they may
        g.wanted = None;
        (g.sv_cheats, g.party) = (true, true);
        for who in 1..crate::game::PLAYERS {
            assert!(run(&mut g, who, "map city").is_err() && g.wanted.is_none());
        }
        run(&mut g, 0, "map city").unwrap();
        assert_eq!(g.wanted, Some(1));
        g.map_is_missing();
        assert!(g.wanted.is_none() && g.place == 0);
    }

    /// Everything works in a city: walking, driving, enemies, PCs, and going back
    fn city(which: usize) {
        let map = Arc::new(load_map(which).unwrap());
        println!("{} triangles, {} floors", map.tris.len(), map.ground.len());
        let mut g = Game::new(GameData::shared());
        g.sv_cheats = true;
        g.enter_map(which, map.clone());
        assert!(g.state == State::Play && g.place == which && g.desks.is_empty());
        hold(&mut g, 30, 0);
        let p = &g.players[0];
        assert!(p.py.abs() < 60 && (p.px, p.pz) == (map.spawn_x, map.spawn_z), "{}", p.py);
        // one gets somewhere from there, along at least one street
        let mut furthest = 0;
        for yaw in [0, 1024, 2048, 3072] {
            g.stand(0, (map.spawn_x, map.spawn_z, 0));
            g.players[0].face(yaw);
            hold(&mut g, 300, UP | RUN);
            let p = &g.players[0];
            furthest = furthest.max((p.px - map.spawn_x).abs().max((p.pz - map.spawn_z).abs()));
        }
        assert!(furthest > 30 * 229, "{furthest}");
        g.stand(0, (map.spawn_x, map.spawn_z, 0));
        for what in ["spawn bmw", "spawn cross", "spawn enemy", "spawn pc"] {
            run(&mut g, 0, what).unwrap_or_else(|e| panic!("{what}: {e}"));
        }
        hold(&mut g, 120, 0);
        assert!(g.desks.len() == 1 && g.cars.iter().all(|car| car.vel.length() < 1.0 && car.pos.y < 3.0));
        // and another computer that has the map too knows all of it
        let mut there = Game::new(GameData::shared());
        let old = there.players[0].px;
        assert!(there.restore(&g.snapshot()) && there.wanted == Some(which) && there.players[0].px == old);
        there.enter_map(which, map);
        assert!(there.restore(&g.snapshot()) && there.cars.len() == 2 && there.wanted.is_none());
        let home = g.data.map.clone();
        g.enter_map(0, home);
        assert!(g.place == 0 && g.desks.len() == 1 && !g.desks[0].own && g.cars.is_empty());
    }

    #[test]
    fn the_first_city_can_be_played() {
        city(1);
    }

    #[test]
    fn the_second_city_can_be_played() {
        city(2);
    }
}
