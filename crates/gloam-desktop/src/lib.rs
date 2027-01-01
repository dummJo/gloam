// Copyright (c) 2026 dummJo / DummVinci. MIT licensed, see LICENSE and NOTICE.
//! The popout window, the local listener for the game, and the set-up that makes the game send its state.

pub mod engine;
pub mod icons;
pub mod install;
pub mod listen;
pub mod popout;
pub mod screens;
pub mod settings;
pub mod setup;
pub mod updates;

use std::path::{Path, PathBuf};

use thiserror::Error;

/// Errors of the window, the listener and the set-up.
#[derive(Debug, Error)]
pub enum Error {
    /// The local port is taken or not allowed.
    #[error("cannot listen on 127.0.0.1:{port}: {reason}. Is gloam already open?")]
    Port {
        /// Port.
        port: u16,
        /// What the system says.
        reason: String,
    },
    /// The game folder was not found or is another folder.
    #[error("{0}")]
    Game(String),
    /// A file could not be read or written.
    #[error("{}: {reason}", path.display())]
    File {
        /// The file.
        path: PathBuf,
        /// What went wrong.
        reason: String,
    },
    /// The window could not be opened.
    #[error("window: {0}")]
    Window(String),
}

impl Error {
    fn file(path: &Path, reason: &dyn std::fmt::Display) -> Self {
        Self::File {
            path: path.to_owned(),
            reason: reason.to_string(),
        }
    }
}
