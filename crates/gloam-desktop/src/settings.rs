// Copyright (c) 2026 dummJo / DummVinci. All rights reserved. See LICENSE and NOTICE.
//! What the player set in the window, kept between runs.

use std::fs;
use std::path::Path;

use gloam_core::advise::Strategy;
use serde::{Deserialize, Serialize};

use crate::Error;

/// Smallest and largest zoom.
pub const ZOOM: (f32, f32) = (0.7, 2.0);

/// Choices of the player.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Stay above other windows.
    pub on_top: bool,
    /// Dark theme.
    pub dark: bool,
    /// Size of everything, 1 is normal.
    pub zoom: f32,
    /// Strategy, by its name on the button.
    pub strategy: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            on_top: true,
            dark: true,
            zoom: 1.0,
            strategy: Strategy::default().name().into(),
        }
    }
}

impl Settings {
    /// Read the file. A missing file gives the defaults.
    ///
    /// # Errors
    ///
    /// Returns [`Error::File`] if the file cannot be read or is not understood.
    pub fn load(path: &Path) -> Result<Self, Error> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(Error::file(path, &e)),
        };
        let mut settings: Self = toml::from_str(&text).map_err(|e| Error::file(path, &e))?;
        settings.zoom = if settings.zoom.is_finite() {
            settings.zoom.clamp(ZOOM.0, ZOOM.1)
        } else {
            1.0
        };
        Ok(settings)
    }

    /// Write the file.
    ///
    /// # Errors
    ///
    /// Returns [`Error::File`] if it cannot be written.
    pub fn save(&self, path: &Path) -> Result<(), Error> {
        let text = toml::to_string(self).map_err(|e| Error::file(path, &e))?;
        fs::write(path, text).map_err(|e| Error::file(path, &e))
    }

    /// The strategy; an unknown name gives the default one.
    #[must_use]
    pub fn strategy(&self) -> Strategy {
        let known = Strategy::ALL
            .into_iter()
            .find(|s| s.name() == self.strategy);
        known.unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_survive_a_restart_and_a_broken_file_is_reported() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("window.toml");
        assert_eq!(Settings::load(&path).unwrap(), Settings::default());

        let mine = Settings {
            on_top: false,
            dark: false,
            zoom: 1.3,
            strategy: Strategy::Tempo.name().into(),
        };
        mine.save(&path).unwrap();
        let back = Settings::load(&path).unwrap();
        assert_eq!((back.strategy(), back), (Strategy::Tempo, mine));

        fs::write(&path, "zoom = 900.0\nstrategy = \"?\"").unwrap();
        let odd = Settings::load(&path).unwrap();
        assert_eq!((odd.strategy(), odd.on_top), (Strategy::Balanced, true));
        assert!(odd.zoom <= ZOOM.1);

        fs::write(&path, "zoom = [").unwrap();
        assert!(Settings::load(&path).is_err());
    }
}
