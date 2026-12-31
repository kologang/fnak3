//! The options that are kept from one run to the next, in a small text file:
//! `~/.config/fnak3/settings.txt` on Linux.

use std::path::{Path, PathBuf};

const COLORS: [&str; 3] = ["blue", "red", "green"]; // in the order of the menu

/// Where the file belongs, if the system says where settings go
pub fn path() -> Option<PathBuf> {
    let var = |name| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let folder =
        var("XDG_CONFIG_HOME").or_else(|| var("APPDATA")).or_else(|| Some(var("HOME")?.join(".config")))?;
    Some(folder.join("fnak3").join("settings.txt"))
}

/// The saved background colour: the first one if there is none yet, or if the
/// file makes no sense
pub fn load_color(path: &Path) -> usize {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    text.lines()
        .filter_map(|line| line.split_once('='))
        .filter(|(key, _)| key.trim() == "background")
        .find_map(|(_, value)| COLORS.iter().position(|&c| c == value.trim()))
        .unwrap_or(0)
}

pub fn save_color(path: &Path, color: usize) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::write(path, format!("background={}\n", COLORS[color]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_is_kept() {
        let folder = std::env::temp_dir().join(format!("fnak3-test-{}", std::process::id()));
        let file = folder.join("new").join("settings.txt");
        assert_eq!(load_color(&file), 0);
        save_color(&file, 2).unwrap();
        assert_eq!(load_color(&file), 2);
        std::fs::write(&file, "background=purple\n").unwrap();
        assert_eq!(load_color(&file), 0);
        std::fs::remove_file(&file).unwrap();
    }
}
