// Copyright (c) 2026 dummJo / DummVinci. MIT licensed, see LICENSE and NOTICE.
//! Puts the icon and the version information into `gloam.exe`, so that Explorer, the taskbar, a shortcut and the
//! Task Manager show gloam and not a blank program.
//!
//! A Windows program carries its icon as a resource. This script writes a `.res` file (the binary the resource
//! compiler would make) in plain Rust and hands it to the MSVC linker, which reads it as it is. It needs no resource
//! compiler (`rc.exe`, `windres`), no `unsafe` and no extra crate. Other targets are left alone: the window icon is also
//! set when the program runs, see `gloam-desktop`.
//!
//! The icon is `crates/gloam-desktop/assets/gloam.ico`, drawn by `cargo xtask icon`.

use std::env;
use std::error::Error;
use std::fs;
use std::path::PathBuf;

const ICON: &str = "../gloam-desktop/assets/gloam.ico";
const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const RT_VERSION: u16 = 16;
/// English (United States).
const LANGUAGE: u16 = 0x0409;
/// Resource memory flags: moveable, pure, discardable (icons); moveable, pure (the rest).
const MEMORY_ICON: u16 = 0x1030;
const MEMORY: u16 = 0x0030;

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed={ICON}");
    let msvc_windows = env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows")
        && env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|e| e == "msvc");
    if !msvc_windows {
        return Ok(());
    }
    let ico = fs::read(ICON).map_err(|e| format!("cannot read {ICON}: {e}"))?;
    let out = PathBuf::from(env::var("OUT_DIR")?).join("gloam.res");
    fs::write(&out, resources(&ico, &version())?)?;
    println!("cargo::rustc-link-arg-bins={}", out.display());
    Ok(())
}

fn word(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn dword(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn align(out: &mut Vec<u8>) {
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
}

fn wide(out: &mut Vec<u8>, text: &str) {
    for unit in text.encode_utf16().chain([0]) {
        word(out, unit);
    }
}

/// One resource of the `.res` file: header, then data, padded to 4 bytes.
fn resource(
    out: &mut Vec<u8>,
    kind: u16,
    name: u16,
    memory: u16,
    data: &[u8],
) -> Result<(), Box<dyn Error>> {
    dword(out, u32::try_from(data.len())?);
    dword(out, 32); // size of this header
    for ordinal in [kind, name] {
        word(out, 0xFFFF);
        word(out, ordinal);
    }
    dword(out, 0); // data version
    word(out, memory);
    word(out, if kind == 0 { 0 } else { LANGUAGE });
    dword(out, 0); // version
    dword(out, 0); // characteristics
    out.extend_from_slice(data);
    align(out);
    Ok(())
}

/// The `.res` file: the images of the `.ico`, the group that names them, and the version information.
fn resources(ico: &[u8], version: &Version) -> Result<Vec<u8>, Box<dyn Error>> {
    if ico.len() < 6 || ico[..4] != [0, 0, 1, 0] {
        return Err("the icon file is not an .ico".into());
    }
    let count = usize::from(u16::from_le_bytes([ico[4], ico[5]]));
    let mut out = Vec::new();
    // A `.res` file starts with an empty resource.
    resource(&mut out, 0, 0, 0, &[])?;
    let mut group = vec![0, 0, 1, 0];
    word(&mut group, u16::try_from(count)?);
    for i in 0..count {
        let entry = ico
            .get(6 + 16 * i..6 + 16 * (i + 1))
            .ok_or("the icon file ends inside its list")?;
        let size = usize::try_from(u32::from_le_bytes([
            entry[8], entry[9], entry[10], entry[11],
        ]))?;
        let at = usize::try_from(u32::from_le_bytes([
            entry[12], entry[13], entry[14], entry[15],
        ]))?;
        let image = ico
            .get(at..at + size)
            .ok_or("an image lies outside the icon file")?;
        let id = u16::try_from(i + 1)?;
        resource(&mut out, RT_ICON, id, MEMORY_ICON, image)?;
        // The list entry of the group: the same, with the number of the image in place of its offset.
        group.extend_from_slice(&entry[..12]);
        word(&mut group, id);
    }
    // Number 1 is the lowest, which is the icon Explorer takes for the program.
    resource(&mut out, RT_GROUP_ICON, 1, MEMORY, &group)?;
    resource(&mut out, RT_VERSION, 1, MEMORY, &version_info(version))?;
    Ok(out)
}

struct Version {
    major: u16,
    minor: u16,
    patch: u16,
    text: String,
}

fn version() -> Version {
    let part = |key: &str| env::var(key).ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    Version {
        major: part("CARGO_PKG_VERSION_MAJOR"),
        minor: part("CARGO_PKG_VERSION_MINOR"),
        patch: part("CARGO_PKG_VERSION_PATCH"),
        text: env::var("CARGO_PKG_VERSION").unwrap_or_default(),
    }
}

/// A block of version information: length, value length, type, key, value, children. Lengths do not count the padding
/// after the block, which the parent adds.
fn block(key: &str, value_length: u16, text: bool, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let mut out = vec![0, 0]; // length, filled in below
    word(&mut out, value_length);
    word(&mut out, u16::from(text));
    wide(&mut out, key);
    align(&mut out);
    out.extend_from_slice(value);
    for child in children {
        align(&mut out);
        out.extend_from_slice(child);
    }
    let length = u16::try_from(out.len()).unwrap_or(u16::MAX);
    out[..2].copy_from_slice(&length.to_le_bytes());
    out
}

fn string(key: &str, value: &str) -> Vec<u8> {
    let mut text = Vec::new();
    wide(&mut text, value);
    let units = u16::try_from(text.len() / 2).unwrap_or(u16::MAX);
    block(key, units, true, &text, &[])
}

fn version_info(v: &Version) -> Vec<u8> {
    let (ms, ls) = (
        u32::from(v.major) << 16 | u32::from(v.minor),
        u32::from(v.patch) << 16,
    );
    let mut fixed = Vec::new();
    for value in [
        0xFEEF_04BD, // signature
        0x0001_0000, // structure version
        ms,
        ls,
        ms,
        ls,
        0x3F,        // flags that are valid
        0,           // none set
        0x0004_0004, // Windows NT, 32 bit
        1,           // an application
        0,
        0,
        0,
    ] {
        dword(&mut fixed, value);
    }
    let text = |key, value: &str| string(key, value);
    let table = block(
        "040904B0",
        0,
        true,
        &[],
        &[
            text(
                "FileDescription",
                "gloam, advice for Dota Underlords matches against bots",
            ),
            text("FileVersion", &v.text),
            text("InternalName", "gloam"),
            text(
                "LegalCopyright",
                "Copyright (c) 2026 dummJo / DummVinci. MIT licensed.",
            ),
            text("OriginalFilename", "gloam.exe"),
            text("ProductName", "gloam"),
            text("ProductVersion", &v.text),
        ],
    );
    let strings = block("StringFileInfo", 0, true, &[], &[table]);
    // Language and code page: English (United States), Unicode.
    let mut pair = Vec::new();
    word(&mut pair, LANGUAGE);
    word(&mut pair, 0x04B0);
    let translation = block("Translation", 4, false, &pair, &[]);
    let vars = block("VarFileInfo", 0, true, &[], &[translation]);
    block("VS_VERSION_INFO", 52, false, &fixed, &[strings, vars])
}
