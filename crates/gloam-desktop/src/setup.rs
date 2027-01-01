// Copyright (c) 2026 dummJo / DummVinci. MIT licensed, see LICENSE and NOTICE.
//! Finds Underlords and adds the one file that makes it send its state. No file of the game is changed.

use std::fs;
use std::path::{Path, PathBuf};

use crate::Error;

const FILE: &str = "gamestate_integration_gloam.cfg";
const CONFIG: &str = "game/dac/cfg";

/// Contents of the file.
///
/// Names and layout follow `gamestate_integration_sample.cfg` in the game's own package: a name, then its version.
#[must_use]
pub fn config(port: u16) -> String {
    format!(
        "\"gloam\"\n{{\n\t\"uri\"\t\"http://127.0.0.1:{port}/\"\n\t\"timeout\"\t\"5.0\"\n\t\"buffer\"\t\"0.1\"\n\t\
         \"throttle\"\t\"0.1\"\n\t\"heartbeat\"\t\"10.0\"\n\t\"data\"\n\t{{\n\t\t\"public_player_state\"\t\"1\"\n\t\t\
         \"private_player_state\"\t\"1\"\n\t}}\n}}\n"
    )
}

/// Folders of the game in the Steam libraries of this computer.
#[must_use]
pub fn find() -> Vec<PathBuf> {
    let mut steam = Vec::new();
    for name in ["ProgramFiles(x86)", "ProgramFiles"] {
        steam.extend(std::env::var_os(name).map(|p| PathBuf::from(p).join("Steam")));
    }
    #[cfg(windows)]
    steam.extend(registered());
    steam.extend(std::env::home_dir().map(|h| h.join(".local/share/Steam")));
    once(steam.iter().flat_map(|s| games(s)).collect())
}

/// One entry per folder, however its path is written: Steam lists its own folder again, often in other letter case.
fn once(mut found: Vec<PathBuf>) -> Vec<PathBuf> {
    let real = |p: &PathBuf| fs::canonicalize(p).unwrap_or_else(|_| p.clone());
    found.sort_by_key(real);
    found.dedup_by_key(|p| real(p));
    found
}

/// Folder that Steam has written to the registry, for a Steam outside of Program Files.
#[cfg(windows)]
fn registered() -> Option<PathBuf> {
    // By its full path, because Windows looks for programs next to gloam.exe first.
    let tool = PathBuf::from(std::env::var_os("SystemRoot")?).join(r"System32\reg.exe");
    let answer = std::process::Command::new(tool)
        .args(["query", r"HKCU\Software\Valve\Steam", "/v", "SteamPath"])
        .output()
        .ok()?;
    value(&String::from_utf8_lossy(&answer.stdout))
}

/// Folder in the answer of `reg query`, like `    SteamPath    REG_SZ    d:/steam`.
#[cfg(any(windows, test))]
fn value(answer: &str) -> Option<PathBuf> {
    let path = answer
        .lines()
        .find_map(|l| l.split_once("REG_SZ"))?
        .1
        .trim();
    (!path.is_empty()).then(|| path.into())
}

/// Game folders in a Steam folder and the libraries it lists.
fn games(steam: &Path) -> Vec<PathBuf> {
    let list = fs::read_to_string(steam.join("steamapps/libraryfolders.vdf")).unwrap_or_default();
    let mut libraries = vec![steam.to_owned()];
    libraries.extend(list.lines().filter_map(library));
    libraries
        .into_iter()
        .map(|l| l.join("steamapps/common/Underlords"))
        .filter(|g| g.join(CONFIG).is_dir())
        .collect()
}

/// Folder in a line like `"path"  "D:\\Games"`.
fn library(line: &str) -> Option<PathBuf> {
    let value = line.trim().strip_prefix("\"path\"")?.trim();
    let value = value.strip_prefix('"')?.strip_suffix('"')?;
    Some(PathBuf::from(value.replace("\\\\", "\\")))
}

/// Path of the file in a game folder.
///
/// # Errors
///
/// Returns [`Error::Game`] when the folder is not Underlords.
pub fn target(game: &Path) -> Result<PathBuf, Error> {
    let config = game.join(CONFIG);
    if !config.is_dir() {
        return Err(Error::Game(format!(
            "{} is not the Underlords folder: it has no {CONFIG}",
            game.display()
        )));
    }
    Ok(config.join("gamestate_integration").join(FILE))
}

/// Write the file. Returns its path.
///
/// # Errors
///
/// Returns [`Error::Game`] for another folder and [`Error::File`] when writing fails.
pub fn install(game: &Path, port: u16) -> Result<PathBuf, Error> {
    let path = target(game)?;
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|e| Error::file(folder, &e))?;
    }
    fs::write(&path, config(port)).map_err(|e| Error::file(&path, &e))?;
    Ok(path)
}

/// Remove the file again. Returns its path if there was one.
///
/// # Errors
///
/// Returns [`Error::Game`] for another folder and [`Error::File`] when removing fails.
pub fn remove(game: &Path) -> Result<Option<PathBuf>, Error> {
    let path = target(game)?;
    match fs::remove_file(&path) {
        Ok(()) => Ok(Some(path)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Error::file(&path, &e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_is_added_next_to_the_others_and_removed_again() {
        let dir = tempfile::tempdir().unwrap();
        let game = dir.path();
        assert!(install(game, 1).is_err());
        let folder = game.join("game/dac/cfg/gamestate_integration");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("gamestate_integration_other.cfg"), "other").unwrap();
        let path = install(game, 4000).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("http://127.0.0.1:4000/"));
        assert_eq!(text.matches('{').count(), text.matches('}').count());
        // The game adds the version to the name itself; with it in both, it answers "cannot be provided".
        for name in ["public_player_state", "private_player_state"] {
            assert!(text.contains(&format!("\"{name}\"\t\"1\"")));
        }
        assert_eq!(remove(game).unwrap(), Some(path));
        assert_eq!(remove(game).unwrap(), None);
        assert!(folder.join("gamestate_integration_other.cfg").is_file());
    }

    #[test]
    fn the_answer_of_the_registry_is_read() {
        let answer = "\r\nHKEY_CURRENT_USER\\Software\\Valve\\Steam\r\n    SteamPath    REG_SZ    d:/my games/steam\r\n\r\n";
        assert_eq!(value(answer), Some("d:/my games/steam".into()));
        assert_eq!(value("ERROR: not found"), None);
        assert_eq!(value("    SteamPath    REG_SZ    \r\n"), None);
    }

    #[test]
    fn a_folder_with_two_spellings_is_one_folder() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        fs::create_dir(&a).unwrap();
        fs::create_dir(&b).unwrap();
        let found = once(vec![a.clone(), b.clone(), b.join("../a"), a.clone()]);
        assert_eq!(found.len(), 2);
        assert!(found.contains(&b));
    }

    #[test]
    fn other_libraries_are_searched() {
        let dir = tempfile::tempdir().unwrap();
        let (steam, other) = (dir.path().join("steam"), dir.path().join("other"));
        fs::create_dir_all(steam.join("steamapps")).unwrap();
        fs::create_dir_all(other.join("steamapps/common/Underlords/game/dac/cfg")).unwrap();
        let path = other.display().to_string().replace('\\', "\\\\");
        let list = format!(
            "\"libraryfolders\"\n{{\n\t\"1\"\n\t{{\n\t\t\"path\"\t\t\"{path}\"\n\t}}\n}}\n"
        );
        fs::write(steam.join("steamapps/libraryfolders.vdf"), list).unwrap();
        assert_eq!(games(&steam), [other.join("steamapps/common/Underlords")]);
        assert_eq!(
            library(r#" "path"  "D:\\Games" "#),
            Some(r"D:\Games".into())
        );
    }
}
