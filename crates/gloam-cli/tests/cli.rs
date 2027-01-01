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
fn companion_check_is_read_only_and_does_not_bind_a_port() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_str().unwrap();
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port().to_string();
    let out = gloam(&[
        "--data",
        path,
        "--port",
        &port,
        "--no-window",
        "companion",
        "--check",
    ]);
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("opens no port"), "{text}");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    let file = dir.path().join("companion.toml");
    fs::write(&file, "invalid TOML !").unwrap();
    let bad = gloam(&["--data", path, "--port", &port, "companion", "--check"]);
    assert!(!bad.status.success());
    assert_eq!(fs::read_to_string(file).unwrap(), "invalid TOML !");
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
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
    let data_dir = data.path().to_str().unwrap();
    // `--no-window`: a program with a window would otherwise show the error in a window and wait for it to be closed.
    let out = gloam(&["--port", &port, "--data", data_dir, "--no-window"]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("already open"));
    // The error stays in a file too, for the player who had no console to read it in.
    let kept = fs::read_to_string(data.path().join("last-error.txt")).unwrap();
    assert!(kept.contains("already open"), "{kept}");
}

#[test]
fn install_adds_the_program_and_one_shortcut() {
    let root = tempfile::tempdir().unwrap();
    let data = root.path().join("data");
    let desktop = root.path().join("Desktop");
    fs::create_dir_all(&desktop).unwrap();
    fs::write(desktop.join("keep.txt"), "mine").unwrap();
    let args = |extra: &str| {
        gloam(&[
            "--data",
            data.to_str().unwrap(),
            "--no-window",
            "install",
            "--desktop",
            extra,
        ])
    };
    let done = args(desktop.to_str().unwrap());
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
    assert!(data.join("app/gloam.exe").is_file());
    assert!(desktop.join("Gloam.lnk").is_file());
    assert_eq!(
        fs::read_to_string(desktop.join("keep.txt")).unwrap(),
        "mine"
    );
    // The installed copy is the same program.
    assert_eq!(
        fs::read(data.join("app/gloam.exe")).unwrap(),
        fs::read(env!("CARGO_BIN_EXE_gloam")).unwrap()
    );
    let wrong = args(root.path().join("missing").to_str().unwrap());
    assert!(!wrong.status.success());
    assert!(String::from_utf8_lossy(&wrong.stderr).contains("does not exist"));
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
        "  game_mode: k_EDACGameMode_Turbo",
        "  match_mode: k_EDACMatchMode_Ranked",
    ]
    .map(|l| format!("01/02 03:04:05 [Client] {l}\n"))
    .concat();
    fs::write(folder.join("console.log"), &log).unwrap();
    let out = gloam(&["review", "--game", game]);
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("place 5"), "{text}");
    assert!(text.contains("Gold left"), "{text}");
    assert!(text.contains("logged level score unavailable"), "{text}");
    assert!(text.contains("MMR unavailable"), "{text}");
    assert_eq!(fs::read_to_string(folder.join("console.log")).unwrap(), log);
    assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
}
