// Copyright (c) 2026 dummJo / DummVinci. All rights reserved. See LICENSE and NOTICE.
//! Fights and the trained model on disk. Line-ups and results only; no names and no accounts.

use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::PathBuf;

use gloam_core::predict::Model;
use gloam_core::state::Fight;

use crate::Error;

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
        let path = self
            .folder
            .join("fights")
            .join(format!("{number:020}.jsonl"));
        let mut text = String::new();
        for fight in fights {
            text += &serde_json::to_string(fight).map_err(|e| Error::file(&path, &e))?;
            text.push('\n');
        }
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .and_then(|mut f| f.write_all(text.as_bytes()))
            .map_err(|e| Error::file(&path, &e))
    }

    /// Fights of the last `most` matches, oldest match first.
    ///
    /// # Errors
    ///
    /// Returns [`Error::File`] when a file cannot be read. A last line cut short by a crash is skipped.
    pub fn matches(&self, most: usize) -> Result<Vec<Vec<Fight>>, Error> {
        let folder = self.folder.join("fights");
        let mut files = fs::read_dir(&folder)
            .and_then(Iterator::collect::<Result<Vec<_>, _>>)
            .map_err(|e| Error::file(&folder, &e))?
            .into_iter()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "jsonl"))
            .collect::<Vec<_>>();
        files.sort();
        let skip = files.len().saturating_sub(most);
        files
            .into_iter()
            .skip(skip)
            .map(|path| {
                let text = fs::read_to_string(&path).map_err(|e| Error::file(&path, &e))?;
                let whole = text.ends_with('\n');
                let lines: Vec<_> = text.lines().collect();
                let keep = if whole {
                    lines.len()
                } else {
                    lines.len().saturating_sub(1)
                };
                lines
                    .into_iter()
                    .take(keep)
                    .map(|l| serde_json::from_str(l).map_err(|e| Error::file(&path, &e)))
                    .collect()
            })
            .collect()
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
        assert_eq!(store.matches(9).unwrap(), all);
        assert_eq!(store.matches(1).unwrap(), all[1..]);
        let file = dir.path().join("data/fights/00000000000000000009.jsonl");
        let mut text = fs::read_to_string(&file).unwrap();
        text += "{\"ours\":";
        fs::write(&file, text).unwrap();
        assert_eq!(store.matches(9).unwrap(), all);
        fs::write(&file, "nonsense\n").unwrap();
        assert!(store.matches(9).is_err());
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
