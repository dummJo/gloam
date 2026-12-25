// Copyright (c) 2026 dummJo / DummVinci. All rights reserved. See LICENSE and NOTICE.
//! Finds the best GPU and trains the win predictor on it, from the fights gloam has recorded.

pub mod gpu;
pub mod store;
pub mod train;

use std::path::{Path, PathBuf};

use thiserror::Error;

/// Errors of the GPU, the records and the training.
#[derive(Debug, Error)]
pub enum Error {
    /// No usable GPU, or not the one asked for.
    #[error("{0}")]
    NoGpu(String),
    /// The GPU refused or lost the work.
    #[error("GPU: {0}")]
    Gpu(String),
    /// A file could not be read or written.
    #[error("{}: {reason}", path.display())]
    File {
        /// The file.
        path: PathBuf,
        /// What went wrong.
        reason: String,
    },
    /// Data that does not fit together.
    #[error("{0}")]
    Data(String),
}

impl Error {
    fn file(path: &Path, reason: &dyn std::fmt::Display) -> Self {
        Self::File {
            path: path.to_owned(),
            reason: reason.to_string(),
        }
    }
}
