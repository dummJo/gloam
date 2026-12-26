// Copyright (c) 2026 dummJo / DummVinci. MIT licensed, see LICENSE and NOTICE.
//! Puts gloam where a program belongs: a copy of `gloam.exe` in the app folder of the player, and a shortcut with the
//! icon on the desktop. Nothing else is touched: no registry, no other file on the desktop.
//!
//! The shortcut is a `.lnk` file written directly (format MS-SHLLINK), so no script, no COM and no `unsafe` is needed.
//! The shell finds the target through the list of item identifiers, not through the plain path, so the file carries
//! both: a list as the shell itself writes it for a file on a local disk, and the path as the fallback.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

use crate::Error;

/// Name of the program file in the app folder.
pub const EXE: &str = "gloam.exe";
/// Name of the shortcut on the desktop.
pub const SHORTCUT: &str = "Gloam.lnk";
const DESCRIPTION: &str = "gloam: advice for Dota Underlords matches against bots";

/// What [`install`] made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    /// The program in the app folder.
    pub exe: PathBuf,
    /// The shortcut on the desktop.
    pub shortcut: PathBuf,
}

/// Folders where the desktop of the player may be, best first: the profile, then the one `OneDrive` keeps.
#[must_use]
pub fn desktop_candidates(profile: Option<OsString>, onedrive: Option<OsString>) -> Vec<PathBuf> {
    [profile, onedrive]
        .into_iter()
        .flatten()
        .map(|home| PathBuf::from(home).join("Desktop"))
        .collect()
}

/// The desktop folder, from the environment of this user.
///
/// # Errors
///
/// Returns [`Error::File`] when none of the usual places exists. Name the folder yourself then.
pub fn desktop() -> Result<PathBuf, Error> {
    let found = desktop_candidates(
        std::env::var_os("USERPROFILE"),
        std::env::var_os("OneDrive"),
    );
    found
        .iter()
        .find(|dir| dir.is_dir())
        .cloned()
        .ok_or_else(|| {
            let tried = found.first().cloned().unwrap_or_default();
            Error::file(&tried, &"no desktop folder found; name one with --desktop")
        })
}

/// Copy `from` (the running program) to `folder`, and make the shortcut in `desktop`. Running it again is safe: the
/// copy and the shortcut are replaced, and only those two files are written.
///
/// # Errors
///
/// Returns [`Error::File`] when a folder is missing or a file cannot be written, for example because the installed
/// gloam is open.
pub fn install(from: &Path, folder: &Path, desktop: &Path) -> Result<Installed, Error> {
    if !desktop.is_dir() {
        return Err(Error::file(desktop, &"the desktop folder does not exist"));
    }
    fs::create_dir_all(folder).map_err(|e| Error::file(folder, &e))?;
    let exe = folder.join(EXE);
    let same = matches!((fs::canonicalize(from), fs::canonicalize(&exe)), (Ok(a), Ok(b)) if a == b);
    if !same {
        let part = folder.join(format!("{EXE}.new"));
        let copied = fs::copy(from, &part).and_then(|_| fs::rename(&part, &exe));
        if let Err(e) = copied {
            let _ = fs::remove_file(&part);
            let reason = format!("{e}. Is gloam open? Close it and try again");
            return Err(Error::file(&exe, &reason));
        }
    }
    let shortcut = desktop.join(SHORTCUT);
    fs::write(&shortcut, link(&exe, DESCRIPTION)).map_err(|e| Error::file(&shortcut, &e))?;
    Ok(Installed { exe, shortcut })
}

fn units(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

/// A counted string of the link: the number of characters, then the characters.
fn counted(out: &mut Vec<u8>, text: &str) {
    let chars = u16::try_from(text.encode_utf16().count()).unwrap_or(u16::MAX);
    out.extend_from_slice(&chars.to_le_bytes());
    out.extend_from_slice(&units(text));
}

/// The item identifiers that lead to a file on a local disk: This PC, the drive, then each folder and the file.
/// `None` for a path that is not `X:\folder\file` or has a character outside ASCII, which these plain entries cannot
/// hold.
fn identifiers(path: &str) -> Option<Vec<u8>> {
    let mut parts = path.split('\\');
    let drive = parts.next()?;
    let letter = drive.strip_suffix(':').filter(|l| l.len() == 1)?;
    if !letter.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let names: Vec<&str> = parts.collect();
    if names.is_empty() || names.iter().any(|n| n.is_empty() || !n.is_ascii()) {
        return None;
    }
    let item = |data: &[u8], out: &mut Vec<u8>| {
        let size = u16::try_from(data.len() + 2).unwrap_or(u16::MAX);
        out.extend_from_slice(&size.to_le_bytes());
        out.extend_from_slice(data);
    };
    let mut out = Vec::new();
    // This PC: sort index, flags, and the class that stands for it.
    item(
        &[
            0x1F, 0x50, 0xE0, 0x4F, 0xD0, 0x20, 0xEA, 0x3A, 0x69, 0x10, 0xA2, 0xD8, 0x08, 0x00,
            0x2B, 0x30, 0x30, 0x9D,
        ],
        &mut out,
    );
    // The drive: its name, padded to 21 bytes.
    let mut drive_item = vec![0x2F];
    drive_item.extend_from_slice(format!("{}:\\", letter.to_ascii_uppercase()).as_bytes());
    drive_item.resize(23, 0);
    item(&drive_item, &mut out);
    for (i, name) in names.iter().enumerate() {
        let last = i + 1 == names.len();
        // Kind (folder or file), a spare byte, size, date and time of the file system (these are hints, the shell
        // looks the file up by name), attributes, then the name.
        let mut data = vec![if last { 0x32 } else { 0x31 }, 0];
        data.extend_from_slice(&[0; 4]);
        data.extend_from_slice(&0x5D9B_u16.to_le_bytes()); // 2026-12-27
        data.extend_from_slice(&[0; 2]);
        data.extend_from_slice(&(if last { 0x20_u16 } else { 0x10_u16 }).to_le_bytes());
        data.extend_from_slice(name.as_bytes());
        data.push(0);
        if data.len() % 2 != 0 {
            data.push(0);
        }
        item(&data, &mut out);
    }
    out.extend_from_slice(&[0, 0]); // end of the list
    Some(out)
}

fn put(out: &mut Vec<u8>, value: usize) {
    out.extend_from_slice(&u32::try_from(value).unwrap_or(u32::MAX).to_le_bytes());
}

/// A shortcut to `target` that starts in its folder and shows its first icon.
#[must_use]
pub fn link(target: &Path, description: &str) -> Vec<u8> {
    let path = target.to_string_lossy();
    let folder = target.parent().map(|p| p.to_string_lossy().into_owned());
    // Header: size, the class of a link, flags, then times, size and icon number that stay empty.
    let mut out = Vec::new();
    put(&mut out, 0x4C);
    out.extend_from_slice(&[
        0x01, 0x14, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x46,
    ]);
    // Has an identifier list (when the path allows one), link info, a name, a working folder, an icon; the strings
    // are Unicode.
    let list = identifiers(&path);
    put(
        &mut out,
        usize::from(list.is_some()) | 0x02 | 0x04 | 0x10 | 0x40 | 0x80,
    );
    put(&mut out, 0); // attributes of the target
    out.extend_from_slice(&[0; 24]); // creation, access, write time
    put(&mut out, 0); // size of the target
    put(&mut out, 0); // icon number
    put(&mut out, 1); // show the window normally
    out.extend_from_slice(&[0; 12]); // hot key and reserved fields
    if let Some(list) = list {
        out.extend_from_slice(&u16::try_from(list.len()).unwrap_or(u16::MAX).to_le_bytes());
        out.extend_from_slice(&list);
    }
    // Link info: where the target is, as an ANSI and a Unicode path. Windows reads the Unicode one.
    let ansi: Vec<u8> = path
        .chars()
        .map(|c| if c.is_ascii() { c as u8 } else { b'?' })
        .chain([0])
        .collect();
    let wide: Vec<u8> = units(&path).into_iter().chain([0, 0]).collect();
    let header = 0x24;
    let volume = 0x11;
    let base = header + volume;
    let suffix = base + ansi.len();
    let base_wide = suffix + 1;
    let suffix_wide = base_wide + wide.len();
    put(&mut out, suffix_wide + 2); // size of the link info
    put(&mut out, header);
    put(&mut out, 1); // local volume and path
    put(&mut out, header);
    put(&mut out, base);
    put(&mut out, 0); // no network location
    put(&mut out, suffix);
    put(&mut out, base_wide);
    put(&mut out, suffix_wide);
    put(&mut out, volume);
    put(&mut out, 3); // a fixed disk
    put(&mut out, 0); // serial number unknown
    put(&mut out, 0x10); // the label starts after this record
    out.push(0); // empty label
    out.extend_from_slice(&ansi);
    out.push(0); // empty rest of the path
    out.extend_from_slice(&wide);
    out.extend_from_slice(&[0, 0]);
    // Strings: name, working folder, icon.
    counted(&mut out, description);
    counted(&mut out, folder.as_deref().unwrap_or_default());
    counted(&mut out, &path);
    put(&mut out, 0); // end of the extra data
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(bytes: &[u8], at: usize) -> usize {
        usize::from(u16::from_le_bytes([bytes[at], bytes[at + 1]]))
    }

    fn dword(bytes: &[u8], at: usize) -> usize {
        u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize
    }

    /// Read a link back the way the format describes it: header, link info, then the counted strings.
    fn strings(bytes: &[u8]) -> (usize, Vec<String>) {
        assert_eq!(dword(bytes, 0), 0x4C, "header size");
        let flags = dword(bytes, 20);
        let mut at = 0x4C;
        if flags & 1 != 0 {
            at += 2 + word(bytes, at); // the identifier list
        }
        at += dword(bytes, at); // link info
        let mut found = Vec::new();
        for bit in [0x04, 0x08, 0x10, 0x20, 0x40] {
            if flags & bit != 0 {
                let chars = word(bytes, at);
                let text: Vec<u16> = (0..chars)
                    .map(|i| u16::from_le_bytes([bytes[at + 2 + 2 * i], bytes[at + 3 + 2 * i]]))
                    .collect();
                found.push(String::from_utf16(&text).unwrap());
                at += 2 + 2 * chars;
            }
        }
        assert_eq!(dword(bytes, at), 0, "the extra data ends at once");
        assert_eq!(at + 4, bytes.len(), "nothing follows");
        (flags, found)
    }

    #[test]
    fn the_link_names_its_target_folder_and_icon() {
        let exe = Path::new(r"C:\Users\Zoë\AppData\Local\gloam\app\gloam.exe");
        let bytes = link(exe, "desc");
        assert_eq!(
            bytes[4..20],
            [1, 0x14, 2, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46]
        );
        let (flags, found) = strings(&bytes);
        // No identifier list for a name outside ASCII.
        assert_eq!(flags, 0xD6);
        assert_eq!(
            found,
            [
                "desc",
                r"C:\Users\Zoë\AppData\Local\gloam\app",
                r"C:\Users\Zoë\AppData\Local\gloam\app\gloam.exe"
            ]
        );
        // The Unicode path of the link info is there, and the plain one has a mark for the letter it cannot hold.
        let wide = units(&exe.to_string_lossy());
        assert!(bytes.windows(wide.len()).any(|w| w == wide));
        let ansi = br"C:\Users\Zo?\AppData\Local\gloam\app\gloam.exe";
        assert!(bytes.windows(ansi.len()).any(|w| w == ansi));
    }

    #[test]
    fn a_plain_path_gets_the_identifiers_the_shell_needs() {
        let bytes = link(Path::new(r"C:\Users\a\gloam.exe"), "d");
        let (flags, found) = strings(&bytes);
        assert_eq!(flags, 0xD7);
        assert_eq!(found[2], r"C:\Users\a\gloam.exe");
        let list = identifiers(r"c:\Users\a\gloam.exe").unwrap();
        // This PC, the drive, two folders and the file, then the end.
        let mut at = 0;
        let mut kinds = Vec::new();
        loop {
            let size = word(&list, at);
            if size == 0 {
                break;
            }
            kinds.push(list[at + 2]);
            at += size;
        }
        assert_eq!(kinds, [0x1F, 0x2F, 0x31, 0x31, 0x32]);
        assert_eq!(at + 2, list.len());
        assert_eq!(&list[23..26], b"C:\\", "the drive letter is upper case");
        assert_eq!(identifiers(r"\\server\share\gloam.exe"), None);
        assert_eq!(identifiers(r"C:\Zoë\gloam.exe"), None);
        assert_eq!(identifiers("C:"), None);
    }

    #[test]
    fn the_link_info_ends_where_it_says() {
        let bytes = link(Path::new(r"C:\a\gloam.exe"), "d");
        let info = 0x4C + 2 + word(&bytes, 0x4C);
        let size = dword(&bytes, info);
        // The last offset points at the empty rest of the Unicode path, 2 bytes before the end.
        assert_eq!(info + dword(&bytes, info + 0x20) + 2, info + size);
    }

    #[test]
    fn install_copies_the_program_and_adds_only_the_shortcut() {
        let root = tempfile::tempdir().unwrap();
        let from = root.path().join("download").join("gloam-any-name.exe");
        fs::create_dir_all(from.parent().unwrap()).unwrap();
        fs::write(&from, b"program").unwrap();
        let desktop = root.path().join("Desktop");
        fs::create_dir_all(&desktop).unwrap();
        fs::write(desktop.join("notes.txt"), b"mine").unwrap();
        let folder = root.path().join("gloam").join("app");

        let done = install(&from, &folder, &desktop).unwrap();
        assert_eq!(done.exe, folder.join(EXE));
        assert_eq!(fs::read(&done.exe).unwrap(), b"program");
        assert_eq!(done.shortcut, desktop.join(SHORTCUT));
        let (_, found) = strings(&fs::read(&done.shortcut).unwrap());
        assert!(found[2].ends_with("gloam.exe"));
        assert_eq!(fs::read(desktop.join("notes.txt")).unwrap(), b"mine");
        let mut names: Vec<_> = fs::read_dir(&desktop)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        assert_eq!(names, ["Gloam.lnk", "notes.txt"]);

        // Again, with a new program, and from the installed one itself.
        fs::write(&from, b"newer").unwrap();
        install(&from, &folder, &desktop).unwrap();
        assert_eq!(fs::read(&done.exe).unwrap(), b"newer");
        install(&done.exe, &folder, &desktop).unwrap();
        assert_eq!(fs::read(&done.exe).unwrap(), b"newer");
        assert!(!folder.join("gloam.exe.new").exists());
    }

    #[test]
    fn a_missing_desktop_is_an_error_and_nothing_is_made() {
        let root = tempfile::tempdir().unwrap();
        let from = root.path().join("gloam.exe");
        fs::write(&from, b"program").unwrap();
        let folder = root.path().join("app");
        let wrong = install(&from, &folder, &root.path().join("Desktop"));
        assert!(wrong.is_err());
        assert!(!folder.exists());
    }

    #[test]
    fn the_desktop_is_looked_for_in_the_profile_and_in_onedrive() {
        let found = desktop_candidates(
            Some(r"C:\Users\a".into()),
            Some(r"C:\Users\a\OneDrive".into()),
        );
        assert_eq!(
            found,
            [
                PathBuf::from(r"C:\Users\a").join("Desktop"),
                PathBuf::from(r"C:\Users\a\OneDrive").join("Desktop")
            ]
        );
        assert_eq!(desktop_candidates(None, None).len(), 0);
    }
}
