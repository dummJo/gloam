// Copyright (c) 2027 dummJo / DummVinci. MIT licensed, see LICENSE and NOTICE.
//! Read-only GitHub revision check. No game data, credentials, downloads or installation.
use std::{
    path::PathBuf,
    process::{Command, Stdio},
    sync::mpsc,
    thread,
};

const CHANNEL: &str = env!("GLOAM_UPDATE_CHANNEL");
const BASE: &str = env!("GLOAM_UPDATE_BASE");
const HEAD: &str = env!("GLOAM_UPDATE_HEAD");

/// Outcome of one non-blocking startup check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// Checking the published channel.
    Checking,
    /// Remote matches the upstream revision already included in the executable.
    Current,
    /// Remote revision differs; review before installing.
    Different(String),
    /// This build has no verifiable update channel.
    NoChannel,
    /// No valid response.
    Unavailable,
}

impl Status {
    /// Human-readable status; comparison is about the configured branch, not every release.
    #[must_use]
    pub fn message(&self, channel: &str) -> String {
        match self {
            Self::Checking => "Checking GitHub in background".into(),
            Self::Current => format!("Published revision included: {channel}"),
            Self::Different(revision) => format!(
                "Published revision differs: {channel} ({})",
                revision.get(..7).unwrap_or(revision)
            ),
            Self::NoChannel => "This build has no configured update channel".into(),
            Self::Unavailable => format!("GitHub check unavailable: {channel}"),
        }
    }
}

fn sha(value: &str) -> bool {
    value.len() == 40 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

fn valid_channel(value: &str) -> bool {
    !value.is_empty()
        && value.split('/').all(|part| {
            !part.is_empty()
                && part != "."
                && part != ".."
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        })
}

fn classify(base: &str, head: &str, response: &str) -> Status {
    let remote = response.trim();
    if !sha(base) || !sha(head) {
        return Status::NoChannel;
    }
    if !sha(remote) {
        return Status::Unavailable;
    }
    if remote.eq_ignore_ascii_case(base) || remote.eq_ignore_ascii_case(head) {
        Status::Current
    } else {
        Status::Different(remote.to_ascii_lowercase())
    }
}

fn curl_path() -> PathBuf {
    #[cfg(windows)]
    {
        // Use Windows' own curl rather than an arbitrary executable in the working directory.
        std::env::var_os("SystemRoot").map_or_else(
            || PathBuf::from(r"C:\Windows\System32\curl.exe"),
            |root| PathBuf::from(root).join("System32").join("curl.exe"),
        )
    }
    #[cfg(not(windows))]
    {
        PathBuf::from("curl")
    }
}

// Parse the public Git smart-HTTP ref advertisement, not a pack or repository file.
fn parse_git_ref(mut bytes: &[u8], reference: &str) -> Option<String> {
    const HEADER: &[u8] = b"001e# service=git-upload-pack\n0000";
    bytes = bytes.strip_prefix(HEADER)?;
    let mut found = None;
    while !bytes.is_empty() {
        let length = usize::from_str_radix(std::str::from_utf8(bytes.get(..4)?).ok()?, 16).ok()?;
        if length == 0 {
            return bytes.len().eq(&4).then_some(found).flatten();
        }
        if length < 4 {
            return None;
        }
        let packet = std::str::from_utf8(bytes.get(4..length)?).ok()?;
        let line = packet.split('\0').next()?.trim_end_matches('\n');
        let (revision, name) = line.split_once(' ')?;
        if name == reference {
            if found.is_some() || !sha(revision) {
                return None;
            }
            found = Some(revision.to_owned());
        }
        bytes = bytes.get(length..)?;
    }
    None
}

fn request(url: &str, accept: &str, limit: &str) -> Option<Vec<u8>> {
    let mut request = Command::new(curl_path());
    request
        .args([
            "-q",
            "--proto",
            "=https",
            "--connect-timeout",
            "3",
            "--max-time",
            "8",
            "--max-filesize",
            limit,
            "--fail",
            "--silent",
            "--show-error",
            "--header",
            accept,
            url,
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        request.creation_flags(0x0800_0000);
    }
    let output = request.output().ok()?;
    output.status.success().then_some(output.stdout)
}

/// Check the public GitHub channel once, with bounded requests.
#[must_use]
pub fn check() -> Status {
    if !sha(BASE) || !sha(HEAD) || !valid_channel(CHANNEL) {
        return Status::NoChannel;
    }
    if let Some(revision) = request(
        "https://github.com/dummJo/gloam.git/info/refs?service=git-upload-pack",
        "Accept: application/x-git-upload-pack-advertisement",
        "1048576",
    )
    .and_then(|bytes| parse_git_ref(&bytes, &format!("refs/heads/{CHANNEL}")))
    {
        return classify(BASE, HEAD, &revision);
    }
    let url = format!("https://api.github.com/repos/dummJo/gloam/commits/{CHANNEL}");
    request(&url, "Accept: application/vnd.github.sha", "4096")
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .map_or(Status::Unavailable, |body| classify(BASE, HEAD, &body))
}

/// Name of the branch used for the check.
#[must_use]
pub fn channel() -> &'static str {
    CHANNEL
}

/// Link to the current branch, opened only by the user's click.
#[must_use]
pub fn link() -> String {
    format!("https://github.com/dummJo/gloam/commits/{CHANNEL}")
}

/// A startup worker isolated from the game-data path.
pub struct Startup {
    receiver: mpsc::Receiver<Status>,
    status: Status,
}
impl Startup {
    /// Spawn the read-only check; the UI is immediately usable.
    #[must_use]
    pub fn start(repaint: impl FnOnce() + Send + 'static) -> Self {
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            let _ = sender.send(check());
            repaint();
        });
        Self {
            receiver,
            status: Status::Checking,
        }
    }

    /// Poll without blocking the UI.
    pub fn poll(&mut self) -> &Status {
        if self.status == Status::Checking {
            match self.receiver.try_recv() {
                Ok(status) => self.status = status,
                Err(mpsc::TryRecvError::Disconnected) => self.status = Status::Unavailable,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        &self.status
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const OLD: &str = "033c9f51e6ff51efe1fba12e6bb2f2359da8aa9a";
    const NEW: &str = "b74e1684aee04b1c0825dc1d0dbd57d371f21a12";
    #[test]
    fn matching_sha_is_current() {
        assert_eq!(classify(OLD, OLD, &format!("{OLD}\n")), Status::Current);
        assert_eq!(classify(OLD, NEW, NEW), Status::Current);
    }
    #[test]
    fn differing_sha_is_not_automatically_installable() {
        assert_eq!(classify(OLD, OLD, NEW), Status::Different(NEW.into()));
    }
    #[test]
    fn invalid_or_missing_data_fails_closed() {
        assert_eq!(classify(OLD, OLD, "rate limited"), Status::Unavailable);
        assert_eq!(classify("", NEW, NEW), Status::NoChannel);
        assert_eq!(classify(OLD, OLD, ""), Status::Unavailable);
    }
    #[test]
    fn git_ref_must_match_exactly() {
        let reference = "refs/heads/main";
        let packet = |line: &str| format!("{:04x}{line}", line.len() + 4);
        let advertisement =
            |lines: &[String]| format!("001e# service=git-upload-pack\n0000{}0000", lines.concat());
        let exact = packet(&format!("{OLD} {reference}\n"));
        let other = packet(&format!("{NEW} refs/heads/other\n"));
        assert_eq!(
            parse_git_ref(
                advertisement(&[other.clone(), exact.clone()]).as_bytes(),
                reference
            ),
            Some(OLD.into())
        );
        assert_eq!(
            parse_git_ref(advertisement(&[other]).as_bytes(), reference),
            None
        );
        assert_eq!(
            parse_git_ref(advertisement(&[exact.clone(), exact]).as_bytes(), reference),
            None
        );
        assert_eq!(
            parse_git_ref(b"001e# service=git-upload-pack\n0000ffff", reference),
            None
        );
    }

    #[test]
    fn status_names_channel_and_no_channel_truthfully() {
        assert!(
            Status::Current
                .message("feature/test")
                .contains("feature/test")
        );
        assert!(
            Status::Different(NEW.into())
                .message("feature/test")
                .contains("feature/test")
        );
        assert!(!Status::NoChannel.message("").contains("unavailable"));
    }
    #[test]
    fn only_safe_channel_names() {
        assert!(valid_channel("dooge/gloam-polish-20270101"));
        assert!(!valid_channel("../main"));
        assert!(!valid_channel("main?x=1"));
    }
}
