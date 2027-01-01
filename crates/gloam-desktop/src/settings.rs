// Copyright (c) 2026 dummJo / DummVinci. MIT licensed, see LICENSE and NOTICE.
//! What the player set in the window, kept between runs.

use std::fs;
use std::path::Path;

use gloam_core::advise::Strategy;
use serde::{Deserialize, Serialize};

use crate::Error;

/// Smallest and largest zoom.
pub const ZOOM: (f32, f32) = (0.7, 2.0);

/// Where the window was, in logical points. Kept so that the window comes back where the player put it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    /// Left edge of the window, with its frame.
    pub x: f32,
    /// Top edge of the window, with its frame.
    pub y: f32,
    /// Width of the area inside the frame.
    pub width: f32,
    /// Height of the area inside the frame.
    pub height: f32,
}

impl Placement {
    /// Sizes and positions that can be real. Anything else (a damaged file, a window that was minimized, a screen that
    /// is gone) is dropped, so that the window never opens somewhere nobody can reach it.
    #[must_use]
    pub fn plausible(self) -> Option<Self> {
        let fits = |value: f32, range: std::ops::RangeInclusive<f32>| range.contains(&value);
        (fits(self.width, 300.0..=4000.0)
            && fits(self.height, 200.0..=4000.0)
            && fits(self.x, -4000.0..=8000.0)
            && fits(self.y, -1000.0..=4000.0))
        .then_some(self)
    }
}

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
    /// Place and size of the window when it was last closed; none until it has been moved or closed once.
    pub window: Option<Placement>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            on_top: true,
            dark: true,
            zoom: 1.0,
            strategy: Strategy::default().name().into(),
            window: None,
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
        let known = std::iter::once(Strategy::Auto)
            .chain(Strategy::ALL)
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
            window: Some(Placement {
                x: 120.0,
                y: 80.0,
                width: 500.0,
                height: 700.0,
            }),
        };
        mine.save(&path).unwrap();
        let back = Settings::load(&path).unwrap();
        assert_eq!((back.strategy(), back), (Strategy::Tempo, mine));

        fs::write(&path, "zoom = 900.0\nstrategy = \"?\"").unwrap();
        let odd = Settings::load(&path).unwrap();
        assert_eq!((odd.strategy(), odd.on_top), (Strategy::Auto, true));
        assert!(odd.zoom <= ZOOM.1);

        fs::write(&path, "zoom = [").unwrap();
        assert!(Settings::load(&path).is_err());
    }

    #[test]
    fn a_window_place_that_cannot_be_real_is_not_used() {
        let here = |x, y, width, height| Placement {
            x,
            y,
            width,
            height,
        };
        assert!(here(100.0, 50.0, 460.0, 800.0).plausible().is_some());
        // A second screen to the left and above is real.
        assert!(here(-1500.0, -200.0, 460.0, 800.0).plausible().is_some());
        // Windows puts a minimized window at -32000.
        assert!(here(-32000.0, -32000.0, 160.0, 28.0).plausible().is_none());
        assert!(here(f32::NAN, 0.0, 460.0, 800.0).plausible().is_none());
        assert!(here(0.0, 0.0, 10.0, 10.0).plausible().is_none());
        assert!(here(9000.0, 0.0, 460.0, 800.0).plausible().is_none());
    }

    #[test]
    fn an_old_file_without_a_window_place_still_loads() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("window.toml");
        fs::write(
            &path,
            "on_top = false\ndark = true\nzoom = 1.0\nstrategy = \"Tempo\"\n",
        )
        .unwrap();
        let old = Settings::load(&path).unwrap();
        assert_eq!((old.on_top, old.window), (false, None));
    }
}
