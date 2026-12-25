// Copyright (c) 2026 dummJo / DummVinci. All rights reserved. See LICENSE and NOTICE.
//! End to end check of the compiled binary.

use std::fs;
use std::process::{Command, Output};

#[allow(clippy::unwrap_used, reason = "a failed start fails the test")]
fn gloam(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_gloam"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn setup_adds_and_removes_one_file() {
    let dir = tempfile::tempdir().unwrap();
    let game = dir.path().to_str().unwrap();
    let wrong = gloam(&["setup", "--game", game]);
    assert!(!wrong.status.success());
    assert!(String::from_utf8_lossy(&wrong.stderr).contains("not the Underlords folder"));

    fs::create_dir_all(dir.path().join("game/dac/cfg")).unwrap();
    assert!(
        gloam(&["setup", "--game", game, "--port", "4001"])
            .status
            .success()
    );
    let file = dir
        .path()
        .join("game/dac/cfg/gamestate_integration/gamestate_integration_gloam.cfg");
    assert!(fs::read_to_string(&file).unwrap().contains(":4001/"));
    assert!(
        gloam(&["setup", "--game", game, "--remove"])
            .status
            .success()
    );
    assert!(!file.exists());
}

#[test]
fn a_taken_port_is_reported() {
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port().to_string();
    let data = tempfile::tempdir().unwrap();
    let out = gloam(&["--port", &port, "--data", data.path().to_str().unwrap()]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("already open"));
}
