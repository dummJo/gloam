// Copyright (c) 2026 dummJo / DummVinci. MIT licensed, see LICENSE and NOTICE.
//! Manual companion window for player-written notes, checklists and links. Never reads the game.

pub mod book;
pub mod text;
pub mod window;

use std::fmt;
use std::path::{Path, PathBuf};

use thiserror::Error;

pub use book::{Book, Item, Problem, Reference};

/// File name of the companion book inside the data folder.
pub const FILE_NAME: &str = "companion.toml";

/// Errors from loading or saving the companion book or opening its window.
#[derive(Debug, Error)]
pub enum Error {
    /// A companion file could not be read, parsed, validated or written.
    #[error("{}: {reason}", path.display())]
    File {
        /// Path of the companion file.
        path: PathBuf,
        /// What went wrong.
        reason: String,
    },
    /// The companion window could not be opened.
    #[error("window: {0}")]
    Window(String),
}

impl Error {
    pub(crate) fn file(path: &Path, reason: &(impl fmt::Display + ?Sized)) -> Self {
        Self::File {
            path: path.to_owned(),
            reason: reason.to_string(),
        }
    }
}
