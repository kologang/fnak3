//! Voting for another map, as in Counter-Strike: who is not the host asks for one, and
//! everybody who plays says yes or no. The host's computer counts.

use crate::game::{Game, L1, NO, PLAYERS, SELECT, SPAWN};
use crate::maps::MAPS;
use crate::wire::wire;

/// 60ths of a second one has to vote, and that the result stays on the screen
pub const VOTING: i32 = 15 * 60;
pub const RESULT: i32 = 150;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Vote {
    /// the map, its number in `MAPS`, and the player who asked
    pub map: usize,
    pub by: usize,
    /// how long it has been going on, or is over
    pub time: i32,
    pub votes: [Option<bool>; PLAYERS],
    pub result: Option<bool>,
}

wire!(Vote { map, by, time, votes, result });

impl Vote {
    pub fn makes_sense(&self) -> bool {
        self.map < MAPS.len() && self.by < PLAYERS && (0..100_000).contains(&self.time)
    }
}

impl Game {
    /// Ask everybody for another map. Whoever does is for it
    pub fn call_vote(&mut self, by: usize, map: usize) -> Result<(), String> {
        if !self.players[by].is_playing() {
            return Err("Can't start a vote outside a game".into());
        }
        if self.vote.is_some() {
            return Err("There is a vote already".into());
        }
        if self.wanted.is_some() {
            return Err("The map is changing already".into());
        }
        let mut votes = [None; PLAYERS];
        votes[by] = Some(true);
        self.vote = Some(Vote { map, by, time: 0, votes, result: None });
        Ok(())
    }

    /// Whether a player has still to vote
    pub fn may_vote(&self, index: usize) -> bool {
        self.players[index].is_playing()
            && self.vote.is_some_and(|v| v.result.is_none() && v.votes[index].is_none())
    }

    pub fn cast_vote(&mut self, index: usize, yes: bool) -> Result<(), String> {
        if !self.may_vote(index) {
            return Err("There is nothing for you to vote on".into());
        }
        if let Some(vote) = &mut self.vote {
            vote.votes[index] = Some(yes);
        }
        Ok(())
    }

    /// How many said yes and no, and how many there are
    pub fn count_votes(&self) -> [usize; 3] {
        let Some(vote) = self.vote else { return [0; 3] };
        let count = |said: fn(Option<bool>) -> bool| {
            (0..PLAYERS).filter(|&i| self.players[i].is_playing() && said(vote.votes[i])).count()
        };
        [count(|v| v == Some(true)), count(|v| v == Some(false)), count(|_| true)]
    }

    /// Take the votes of those who press a button for it, which does nothing else then
    pub fn take_votes(&mut self) {
        for i in 0..PLAYERS {
            if !self.may_vote(i) {
                continue;
            }
            let p = &mut self.players[i];
            let select = p.hit & SELECT != 0;
            let against = p.hit & NO != 0 || select && p.held & L1 != 0;
            let yes = p.hit & SPAWN != 0 || select;
            p.hit &= !(SELECT | SPAWN | NO);
            if against || yes {
                let _ = self.cast_vote(i, !against);
            }
        }
    }

    /// It passes with more than half of all players, and fails once that cannot be
    pub fn update_vote(&mut self, dt: i32) {
        let [yes, no, all] = self.count_votes();
        let guest = self.is_guest();
        let Some(vote) = &mut self.vote else { return };
        vote.time += dt;
        // (the host decides)
        if guest {
            return;
        }
        match vote.result {
            None => {
                let result = if yes * 2 > all {
                    Some(true)
                } else if (all - no) * 2 <= all || vote.time >= VOTING {
                    Some(false)
                } else {
                    None
                };
                if result.is_some() {
                    (vote.result, vote.time) = (result, 0);
                }
            }
            Some(passed) if vote.time >= RESULT => {
                if passed {
                    self.wanted = Some(vote.map);
                }
                self.vote = None;
            }
            Some(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::console::run;
    use crate::data::GameData;
    use crate::game::CROSS;

    /// So many in the world, under "party 1"
    fn playing(count: usize) -> Game {
        let mut g = Game::new(GameData::shared());
        g.tick([CROSS, 0]);
        g.tick([0; 2]);
        for i in 1..count {
            g.join(i);
            g.players[i].choosing = false;
            g.stand(i, (g.map.spawn_x, g.map.spawn_z, 0));
        }
        g.tick([0; 4]);
        run(&mut g, 0, "party 1").unwrap();
        g
    }

    fn press(g: &mut Game, buttons: [u32; 4]) {
        g.tick(buttons);
        g.tick([0; 4]);
    }

    fn wait(g: &mut Game, time: i32) {
        (0..time / 2).for_each(|_| g.tick([0; 4]));
    }

    #[test]
    fn it_takes_more_than_half() {
        // (how many there are, who says what, and what comes of it)
        for (count, buttons, result) in [
            (2, [SPAWN, 0, 0, 0], Some(true)),
            (2, [NO, 0, 0, 0], Some(false)),
            (2, [0; 4], None),
            (3, [0, 0, SPAWN, 0], Some(true)),
            (3, [NO, 0, 0, 0], None),
            (3, [NO, 0, NO, 0], Some(false)),
            (4, [SPAWN, 0, 0, 0], None),
            (4, [SPAWN, 0, 0, SELECT], Some(true)),
            (4, [NO, 0, L1 | SELECT, 0], Some(false)),
        ] {
            let mut g = playing(count);
            run(&mut g, 1, "callvote city").unwrap();
            press(&mut g, buttons);
            assert_eq!(g.vote.unwrap().result, result, "{count} {buttons:?}");
            assert!(g.wanted.is_none() && !g.spawn_menus[0].open);
            wait(&mut g, RESULT + 4);
            assert_eq!(g.wanted, if result == Some(true) { Some(1) } else { None });
            assert_eq!(g.vote.is_some(), result.is_none());
        }
    }

    #[test]
    fn it_ends_by_itself_and_with_those_who_go() {
        let mut g = playing(2);
        run(&mut g, 1, "callvote city2").unwrap();
        assert!(run(&mut g, 1, "callvote city").is_err() && run(&mut g, 1, "vote no").is_err());
        wait(&mut g, VOTING + 4);
        assert_eq!(g.vote.unwrap().result, Some(false));
        wait(&mut g, RESULT + 4);
        assert!(g.vote.is_none() && g.wanted.is_none());
        // once half of them have gone the others are enough
        let mut g = playing(4);
        run(&mut g, 1, "callvote city2").unwrap();
        run(&mut g, 2, "vote yes").unwrap();
        g.part(3);
        g.tick([0; 4]);
        assert_eq!(g.vote.unwrap().result, Some(true));
        // and the host need not wait for it
        let home = g.map.clone();
        g.enter_map(0, home);
        assert!(g.vote.is_none());
    }

    #[test]
    fn a_vote_reaches_the_other_computer_but_is_not_decided_there() {
        let mut g = playing(3);
        run(&mut g, 2, "callvote city").unwrap();
        let mut there = Game::new(g.data.clone());
        assert!(there.restore(&g.snapshot()) && there.vote == g.vote && there.party);
        there.online = Some(crate::game::GUEST);
        there.state = crate::game::State::Play;
        there.simulate([SPAWN, SPAWN, 0, 0]);
        assert!(there.count_votes() == [3, 0, 3] && there.vote.unwrap().result.is_none());
        (0..200).for_each(|_| there.simulate([0; 4]));
        assert!(there.wanted.is_none());
        g.vote.as_mut().unwrap().map = 9;
        assert!(!there.restore(&g.snapshot()));
    }
}
