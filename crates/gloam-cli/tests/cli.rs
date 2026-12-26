// Copyright (c) 2026 dummJo / DummVinci. MIT licensed, see LICENSE and NOTICE.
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

#[test]
fn review_reads_the_log_and_leaves_it_alone() {
    let dir = tempfile::tempdir().unwrap();
    let game = dir.path().to_str().unwrap();
    let folder = dir.path().join("game/dac");
    fs::create_dir_all(&folder).unwrap();
    assert!(!gloam(&["review", "--game", game]).status.success());

    let log = [
        "----------------- CMsgIndividualPostMatchStats:",
        "  rounds {",
        "    victory: 2",
        "    gold: 9",
        "  }",
        "  position: 5",
        "  match_mode: k_EDACMatchMode_Ranked",
    ]
    .map(|l| format!("01/02 03:04:05 [Client] {l}\n"))
    .concat();
    fs::write(folder.join("console.log"), &log).unwrap();
    let out = gloam(&["review", "--game", game]);
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("place 5"), "{text}");
    assert!(text.contains("Gold not used"), "{text}");
    assert_eq!(fs::read_to_string(folder.join("console.log")).unwrap(), log);
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
}
