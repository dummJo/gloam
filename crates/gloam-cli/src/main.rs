// Copyright (c) 2026 dummJo / DummVinci. All rights reserved. See LICENSE and NOTICE.
//! Thin command line shell around `gloam-core`.

use anyhow::Result;
use clap::Parser;

/// Command line of gloam.
#[derive(Debug, Parser)]
#[command(version, about)]
struct Args {
    /// Name to greet.
    name: String,
}

fn main() -> Result<()> {
    let args = Args::parse();
    println!("{}", gloam_core::greet(&args.name)?);
    Ok(())
}
