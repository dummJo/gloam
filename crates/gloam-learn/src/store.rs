// Copyright (c) 2026 dummJo / DummVinci. All rights reserved. See LICENSE and NOTICE.
//! Fights and the trained model on disk. Line-ups and results only; no names and no accounts.

use std::fs::{self, OpenOptions};
use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
use std::path::PathBuf;

use gloam_core::predict::Model;
use gloam_core::state::Fight;

use crate::Error;

/// Matches read from disk.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Saved {
    /// Fights of every match, oldest match first.
    pub matches: Vec<Vec<Fight>>,
    /// Lines that could not be read, such as one cut short by a full disk.
    pub damaged: usize,
}

/// Folder with one file per match, and the model.
#[derive(Debug, Clone)]
pub struct Store {
    folder: PathBuf,
}

impl Store {
    /// Use a folder, creating it if needed.
    ///
    /// # Errors
    ///
    /// Returns [`Error::File`] when it cannot be created.
    pub fn open(folder: PathBuf) -> Result<Self, Error> {
        let store = Self { folder };
        let fights = store.folder.join("fights");
        fs::create_dir_all(&fights).map_err(|e| Error::file(&fights, &e))?;
        Ok(store)
    }

    /// Add fights to a match. Later matches need larger numbers.
    ///
    /// # Errors
    ///
    /// Returns [`Error::File`] when they cannot be written.
    pub fn add(&self, number: u128, fights: &[Fight]) -> Result<(), Error> {
        let path = self.match_path(number);
        let mut text = String::new();
        for fight in fights {
            text += &serde_json::to_string(fight).map_err(|e| Error::file(&path, &e))?;
            text.push('\n');
        }
        let mut write = || {
            let mut file = OpenOptions::new()
                .create(true)
                .read(true)
                .append(true)
                .open(&path)?;
            // A write that broke off leaves half a line, which must not swallow the next one.
            let mut last = *b"\n";
            if file.seek(SeekFrom::End(0))? > 0 {
                file.seek(SeekFrom::End(-1))?;
                file.read_exact(&mut last)?;
            }
            if last != *b"\n" {
                text.insert(0, '\n');
            }
            file.write_all(text.as_bytes())
        };
        write().map_err(|e| Error::file(&path, &e))
    }

    /// Fights of the last `most` matches, without the one that is still `running`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::File`] when a file cannot be read at all. Damaged lines are skipped and counted.
    pub fn matches(&self, most: usize, running: Option<u128>) -> Result<Saved, Error> {
        let folder = self.folder.join("fights");
        let mut files = fs::read_dir(&folder)
            .and_then(Iterator::collect::<Result<Vec<_>, _>>)
            .map_err(|e| Error::file(&folder, &e))?
            .into_iter()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
            .filter(|p| running.is_none_or(|n| *p != self.match_path(n)))
            .collect::<Vec<_>>();
        files.sort();
        let skip = files.len().saturating_sub(most);
        let mut saved = Saved::default();
        for path in files.into_iter().skip(skip) {
            let bytes = fs::read(&path).map_err(|e| Error::file(&path, &e))?;
            let text = String::from_utf8_lossy(&bytes);
            let mut fights = Vec::new();
            for line in text.lines().filter(|l| !l.trim().is_empty()) {
                match serde_json::from_str(line) {
                    Ok(fight) => fights.push(fight),
                    Err(_) => saved.damaged += 1,
                }
            }
            saved.matches.push(fights);
        }
        Ok(saved)
    }

    fn match_path(&self, number: u128) -> PathBuf {
        let name = format!("{number:020}.jsonl");
        self.folder.join("fights").join(name)
    }

    fn model_path(&self) -> PathBuf {
        self.folder.join("model.json")
    }

    /// The saved model, if there is one.
    ///
    /// # Errors
    ///
    /// Returns [`Error::File`] when it cannot be read.
    pub fn model(&self) -> Result<Option<Model>, Error> {
        let path = self.model_path();
        match fs::read(&path) {
            Ok(text) => serde_json::from_slice(&text)
                .map(Some)
                .map_err(|e| Error::file(&path, &e)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(Error::file(&path, &e)),
        }
    }

    /// Save a model, or remove the saved one.
    ///
    /// # Errors
    ///
    /// Returns [`Error::File`] when that fails.
    pub fn save(&self, model: Option<&Model>) -> Result<(), Error> {
        let path = self.model_path();
        let done = match model {
            Some(model) => {
                let text = serde_json::to_vec(model).map_err(|e| Error::file(&path, &e))?;
                let part = path.with_extension("part");
                fs::write(&part, text).and_then(|()| fs::rename(&part, &path))
            }
            None => match fs::remove_file(&path) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                other => other,
            },
        };
        done.map_err(|e| Error::file(&path, &e))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gloam_core::state::Lineup;

    #[test]
    fn fights_come_back_in_order_and_a_cut_line_is_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().join("data")).unwrap();
        let fight = |level| Fight {
            ours: Lineup {
                level,
                ..Lineup::default()
            },
            theirs: Lineup::default(),
            won: true,
        };
        store.add(10, &[fight(1)]).unwrap();
        store.add(9, &[fight(2)]).unwrap();
        store.add(10, &[fight(3)]).unwrap();
        let all = vec![vec![fight(2)], vec![fight(1), fight(3)]];
        let read = |most, running| store.matches(most, running).unwrap();
        assert_eq!(read(9, None).matches, all);
        assert_eq!(read(1, None).matches, all[1..]);
        assert_eq!(read(9, Some(10)).matches, all[..1]);

        // A line cut in half, even inside a letter, costs that line only: not the next one and not the other matches.
        let file = dir.path().join("data/fights/00000000000000000009.jsonl");
        let mut text = fs::read(&file).unwrap();
        text.extend(b"{\"ours\":\xe2");
        fs::write(&file, text).unwrap();
        store.add(9, &[fight(4)]).unwrap();
        let saved = read(9, None);
        assert_eq!(saved.matches[0], [fight(2), fight(4)]);
        assert_eq!((saved.matches.len(), saved.damaged), (2, 1));
    }

    #[test]
    fn a_model_is_saved_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path().to_owned()).unwrap();
        assert_eq!(store.model().unwrap(), None);
        let model = Model {
            build: "x".into(),
            weights: vec![0.5],
            matches: 3,
            fights: 9,
            right: 0.7,
            simple: 0.6,
        };
        store.save(Some(&model)).unwrap();
        assert_eq!(store.model().unwrap(), Some(model));
        store.save(None).unwrap();
        store.save(None).unwrap();
        assert_eq!(store.model().unwrap(), None);
    }
}
