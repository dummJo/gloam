// Copyright (c) 2027 dummJo / DummVinci. MIT licensed, see LICENSE and NOTICE.
//! Record the GitHub channel and revision used by this build; never fetch during compilation.
use std::{path::Path, process::Command};

fn git(args: &[&str]) -> Option<String> {
    let result = Command::new("git").args(args).output().ok()?;
    if !result.status.success() {
        return None;
    }
    String::from_utf8(result.stdout)
        .ok()
        .map(|s| s.trim().to_owned())
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // Watching refs/ also catches a loose ref created after a previously packed ref.
    for entry in ["HEAD", "packed-refs", "refs", "config", "config.worktree"] {
        if let Some(path) = git(&["rev-parse", "--git-path", entry])
            && Path::new(&path).exists()
        {
            println!("cargo:rerun-if-changed={path}");
        }
    }
    let origin = git(&["remote", "get-url", "origin"]);
    let is_our_repo = origin.as_deref().is_some_and(|url| {
        [
            "https://github.com/dummJo/gloam.git",
            "https://github.com/dummJo/gloam",
            "git@github.com:dummJo/gloam.git",
        ]
        .iter()
        .any(|expected| url.eq_ignore_ascii_case(expected))
    });
    let upstream = git(&[
        "rev-parse",
        "--abbrev-ref",
        "--symbolic-full-name",
        "@{upstream}",
    ]);
    // No fallback to a different branch; a detached or foreign checkout has unknown update provenance.
    let channel = upstream
        .as_deref()
        .filter(|_| is_our_repo)
        .and_then(|s| s.strip_prefix("origin/"))
        .unwrap_or_default();
    let base = if channel.is_empty() {
        String::new()
    } else {
        git(&["merge-base", "HEAD", &format!("origin/{channel}")]).unwrap_or_default()
    };
    println!("cargo:rustc-env=GLOAM_UPDATE_CHANNEL={channel}");
    println!("cargo:rustc-env=GLOAM_UPDATE_BASE={base}");
    let head = git(&["rev-parse", "HEAD"]).unwrap_or_default();
    println!("cargo:rustc-env=GLOAM_UPDATE_HEAD={head}");
}
