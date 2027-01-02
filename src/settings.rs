//! What is kept from one run to the next, in a small text file:
//! `~/.config/kologang/settings.txt` on Linux.

use std::path::{Path, PathBuf};

use crate::controls::Controls;
use crate::game::clean_name;
use crate::hud::Crosshair;

const COLORS: [&str; 3] = ["blue", "red", "green"]; // in the order of the menu
/// What the background is at first
pub const GREEN: usize = 2;
const PLAYERS: [&str; 2] = ["gamepad1", "gamepad2"];

#[derive(Clone, PartialEq, Debug)]
pub struct Settings {
    /// the background colour
    pub color: usize,
    /// from 0 to 10
    pub volume: usize,
    pub crosshair: Crosshair,
    pub controls: Controls,
    /// whether the screen names the buttons
    pub legend: bool,
    /// the gamepad each player was given in the menu (see pads.rs for its name)
    pub pads: [Option<String>; 2],
    /// the character and shirt, from 0
    pub skin: (usize, usize),
    /// what others see over one's head, empty until it is asked for
    pub name: String,
    /// the server last joined
    pub address: String,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            color: GREEN,
            volume: 10,
            crosshair: Crosshair::default(),
            controls: Controls::default(),
            legend: false,
            pads: [None, None],
            skin: (0, 0),
            name: String::new(),
            address: String::new(),
        }
    }
}

/// Where the file belongs, if the system says where settings go
pub fn path() -> Option<PathBuf> {
    let var = |name| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let folder =
        var("XDG_CONFIG_HOME").or_else(|| var("APPDATA")).or_else(|| Some(var("HOME")?.join(".config")))?;
    Some(folder.join("kologang").join("settings.txt"))
}

/// The game was called fnak3 once: what it kept under that name goes under the new one,
/// unless there is something already
pub fn move_old(old: &Path, new: &Path) {
    if old.exists() && !new.exists() {
        if let Err(error) = std::fs::rename(old, new) {
            eprintln!("could not move {} to {}: {error}", old.display(), new.display());
        }
    }
}

impl Settings {
    /// What was saved. Anything missing, or that makes no sense, is as at first
    pub fn load(path: &Path) -> Settings {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let mut out = Settings::default();
        for (key, value) in text.lines().filter_map(|line| line.split_once('=')) {
            let (key, value) = (key.trim(), value.trim());
            if key == "background" {
                out.color = COLORS.iter().position(|&c| c == value).unwrap_or(GREEN);
            } else if key == "volume" {
                out.volume = value.parse().map_or(10, |v: usize| v.min(10));
            } else if key == "crosshair" {
                let numbers: Vec<i32> = value.split(',').filter_map(|n| n.trim().parse().ok()).collect();
                out.crosshair = numbers.try_into().map(Crosshair::from_numbers).unwrap_or_default();
            } else if let Some(action) = key.strip_prefix("key ") {
                out.controls.load(action, value);
            } else if key == "legend" {
                out.legend = value == "on";
            } else if key == "character" {
                out.skin.0 = value.parse().unwrap_or(0);
            } else if key == "shirt" {
                out.skin.1 = value.parse().unwrap_or(0);
            } else if key == "nickname" {
                out.name = clean_name(value);
            } else if key == "address" {
                out.address = value.to_string();
            } else if let Some(player) = PLAYERS.iter().position(|&p| p == key) {
                out.pads[player] = (!value.is_empty()).then(|| value.to_string());
            }
        }
        out
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        let mut text = format!("background={}\n", COLORS[self.color]);
        for (name, pad) in PLAYERS.iter().zip(&self.pads) {
            if let Some(pad) = pad {
                text += &format!("{name}={pad}\n");
            }
        }
        text += &format!("character={}\nshirt={}\n", self.skin.0, self.skin.1);
        let cross = self.crosshair.numbers().map(|n| n.to_string()).join(",");
        text += &format!("volume={}\ncrosshair={cross}\n", self.volume);
        if self.legend {
            text += "legend=on\n";
        }
        text += &self.controls.save();
        if !self.name.is_empty() {
            text += &format!("nickname={}\n", self.name);
        }
        if !self.address.is_empty() {
            text += &format!("address={}\n", self.address);
        }
        std::fs::write(path, text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_from_the_old_name_are_kept() {
        let folder = std::env::temp_dir().join(format!("kologang-old-{}", std::process::id()));
        let (old, new) = (folder.join("fnak3"), folder.join("kologang"));
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("settings.txt"), "volume=3\n").unwrap();
        move_old(&old, &new);
        assert!(!old.exists() && Settings::load(&new.join("settings.txt")).volume == 3);
        // but never over newer ones
        std::fs::create_dir_all(&old).unwrap();
        move_old(&old, &new);
        assert!(old.exists() && Settings::load(&new.join("settings.txt")).volume == 3);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn settings_are_kept() {
        let folder = std::env::temp_dir().join(format!("kologang-test-{}", std::process::id()));
        let file = folder.join("new").join("settings.txt");
        assert_eq!(Settings::load(&file), Settings::default());
        let mut controls = Controls::default();
        controls.set(4, 1, Some(crate::controls::Input::Key(bevy::prelude::KeyCode::KeyJ)));
        let set = Settings {
            controls,
            legend: true,
            color: 1,
            volume: 3,
            crosshair: Crosshair::from_numbers([9, 0, 2, 4, 0, 1]),
            pads: [None, Some("054c:09cc#1".into())],
            skin: (3, 11),
            name: "xX_Zosia-9_Xx".into(),
            address: "10.0.0.5".into(),
        };
        set.save(&file).unwrap();
        assert_eq!(Settings::load(&file), set);
        std::fs::write(&file, "background=purple\nvolume=x\ncrosshair=1,2\n").unwrap();
        assert_eq!(Settings::load(&file), Settings::default());
        std::fs::remove_file(&file).unwrap();
    }
}
