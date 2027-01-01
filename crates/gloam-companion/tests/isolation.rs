// Copyright (c) 2026 dummJo / DummVinci. MIT licensed, see LICENSE and NOTICE.
//! Guard tests proving `gloam-companion` stays isolated from game state, networking and process launch.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use toml::{Table, Value};

fn collect_rs_files(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            collect_rs_files(&path, out)?;
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
    Ok(())
}

#[test]
fn manifest_dependencies_are_strictly_isolated() {
    let manifest_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let text = fs::read_to_string(&manifest_path).unwrap();
    let doc: Table = toml::from_str(&text).unwrap();

    let allowed = ["eframe", "serde", "thiserror", "toml"];
    let deps = doc
        .get("dependencies")
        .and_then(Value::as_table)
        .expect("[dependencies] table missing");

    for key in deps.keys() {
        assert!(
            allowed.contains(&key.as_str()),
            "unexpected dependency in [dependencies]: {key}"
        );
        assert!(
            !key.starts_with("gloam"),
            "companion crate must not depend on `{key}`"
        );
    }

    if let Some(targets) = doc.get("target").and_then(Value::as_table) {
        for (target_name, target_body) in targets {
            if let Some(target_deps) = target_body.get("dependencies").and_then(Value::as_table) {
                for key in target_deps.keys() {
                    assert!(
                        allowed.contains(&key.as_str()),
                        "unexpected dependency in [target.{target_name}.dependencies]: {key}"
                    );
                    assert!(
                        !key.starts_with("gloam"),
                        "companion crate must not depend on `{key}`"
                    );
                }
            }
        }
    }

    if let Some(dev_deps) = doc.get("dev-dependencies").and_then(Value::as_table) {
        for key in dev_deps.keys() {
            assert!(
                !key.starts_with("gloam"),
                "companion crate dev-dependencies must not include `{key}`"
            );
        }
    }
}

#[test]
fn source_files_contain_no_network_game_or_process_tokens() {
    let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    collect_rs_files(&src_dir, &mut files).unwrap();
    assert!(!files.is_empty(), "expected Rust source files under src/");

    let forbidden = [
        ["Tcp", "Listener"].concat(),
        ["Tcp", "Stream"].concat(),
        ["Udp", "Socket"].concat(),
        ["std::", "net"].concat(),
        ["127.", "0.0.1"].concat(),
        ["gloam_", "core"].concat(),
        ["gloam_", "desktop"].concat(),
        ["gloam_", "learn"].concat(),
        ["Command::", "new"].concat(),
        ["process::", "Command"].concat(),
        ["read_process_", "memory"].concat(),
        ["Send", "Input"].concat(),
    ];

    for file in files {
        let source = fs::read_to_string(&file).unwrap();
        for token in &forbidden {
            assert!(
                !source.contains(token.as_str()),
                "{} must not contain `{token}`",
                file.display()
            );
        }
    }
}
