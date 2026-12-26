// Copyright (c) 2026 dummJo / DummVinci. MIT licensed, see LICENSE and NOTICE.
//! Match state, the AI-only gate and the recommendations. No GPU, no network and no window.
//!
//! The game itself sends its state (Game State Integration). [`feed`] reads it, [`state`] keeps it, [`advise`] turns it
//! into cards and [`coach`] puts everything together for a window.

pub mod advise;
pub mod board;
pub mod catalog;
pub mod coach;
pub mod feed;
pub mod predict;
pub mod review;
pub mod sample;
pub mod state;

use thiserror::Error;

/// Errors of this library.
#[derive(Debug, Error)]
pub enum Error {
    /// The game sent something gloam does not understand.
    #[error("the game sent data gloam cannot read: {0}")]
    Payload(String),
    /// The game data file is wrong.
    #[error("game data: {0}")]
    Catalog(String),
}
