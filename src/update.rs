//! Finds, checks and installs new versions. It knows nothing about setups or input.
//!
//! `latest.json` of the newest release says which version there is. The exe has a minisign signature
//! that also covers the version, so that an old one can't be passed off as new.

use minisign_verify::{PublicKey, Signature};
use semver::Version;
use serde::Deserialize;
use std::{
    collections::HashMap,
    fs,
    io::{BufRead, BufReader, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};
use ureq::{
    Agent,
    tls::{RootCerts, TlsConfig, TlsProvider},
};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const PAGE: &str = "https://github.com/Extreme-Hunt/clickwork/releases/latest";
const LATEST: &str =
    "https://github.com/Extreme-Hunt/clickwork/releases/latest/download/latest.json";
/// Without a key there are no updates.
const PUBLIC_KEY: &str = include_str!("../assets/updater.pub");
const SYSTEM: &str = "windows-x86_64";
/// In bytes.
const LARGEST_LIST: u64 = 1_000_000;
const LARGEST_EXE: u64 = 100_000_000;
/// In characters.
const MOST_NOTES: usize = 4000;
/// Given to the new version, which then says when its window is there.
pub const UPDATED: &str = "--updated";
pub const FAILED: &str = "--update-failed";
const STARTED: &str = "started";
const LONGEST_START: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Release {
    pub version: Version,
    /// What is new.
    pub notes: String,
    url: String,
    signature: String,
}

/// Whether this copy can update itself.
pub fn is_possible() -> bool {
    !PUBLIC_KEY.trim().is_empty()
}

fn agent(longest: Option<Duration>) -> Agent {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    let config = Agent::config_builder()
        .tls_config(tls)
        .https_only(LATEST.starts_with("https:"))
        .user_agent("Clickwork")
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_per_read(Some(Duration::from_secs(30)))
        .timeout_global(longest);
    config.build().into()
}

/// The newest version, if this one is older.
pub fn check() -> Result<Option<Release>, String> {
    let list = agent(Some(Duration::from_secs(60)))
        .get(LATEST)
        .call()
        .and_then(|mut answer| answer.body_mut().with_config().limit(LARGEST_LIST).read_to_string())
        .map_err(|error| format!("Could not look for a new version: {error}."))?;
    let this = Version::parse(VERSION).expect("the version is valid");
    newer(&list, &this).map_err(|error| format!("Could not look for a new version: {error}."))
}

fn newer(list: &str, this: &Version) -> Result<Option<Release>, String> {
    #[derive(Deserialize)]
    struct Latest {
        version: Version,
        #[serde(default)]
        notes: String,
        files: HashMap<String, File>,
    }
    #[derive(Deserialize)]
    struct File {
        url: String,
        signature: String,
    }
    let mut latest: Latest = serde_json::from_str(list).map_err(|error| error.to_string())?;
    if latest.version <= *this {
        return Ok(None);
    }
    let Some(file) = latest.files.remove(SYSTEM) else {
        return Err(format!("version {} isn't there for this system", latest.version));
    };
    let Latest { version, notes, .. } = latest;
    // They aren't signed, and very long ones would make the window slow.
    let notes = notes.chars().take(MOST_NOTES).collect();
    Ok(Some(Release { version, notes, url: file.url, signature: file.signature }))
}

/// An exe whose signature is good. Only `download` makes one.
#[derive(Debug)]
pub struct Verified(Vec<u8>);

/// `progress` gets the part that is there, from 0 to 1, and returns whether to go on.
pub fn download(
    release: &Release,
    mut progress: impl FnMut(f32) -> bool,
) -> Result<Verified, String> {
    let failed = |error: String| format!("The download failed: {error}.");
    let answer = agent(None).get(&release.url).call().map_err(|error| failed(error.to_string()))?;
    let total = answer.body().content_length();
    let mut body = answer.into_body().into_reader().take(LARGEST_EXE + 1);
    let (mut exe, mut part) = (vec![], vec![0; 64 * 1024]);
    loop {
        match body.read(&mut part).map_err(|error| failed(error.to_string()))? {
            0 => break,
            length => exe.extend_from_slice(&part[..length]),
        }
        if exe.len() as u64 > LARGEST_EXE {
            return Err(failed("the file is too large".into()));
        }
        if !progress(total.map_or(0.0, |total| exe.len() as f32 / total.max(1) as f32)) {
            return Err(failed("it was cancelled".into()));
        }
    }
    check_length(total, exe.len()).map_err(failed)?;
    verify(&exe, release, PUBLIC_KEY)
        .map_err(|error| format!("The download isn't used, because {error}."))?;
    Ok(Verified(exe))
}

/// `total` is how long the server said that it is.
fn check_length(total: Option<u64>, length: usize) -> Result<(), String> {
    if total.is_some_and(|total| total != length as u64) {
        return Err("it was cut off".into());
    }
    Ok(())
}

fn verify(exe: &[u8], release: &Release, key: &str) -> Result<(), String> {
    let key = PublicKey::decode(key.trim()).map_err(|_| "this copy has no valid key")?;
    let signature =
        Signature::decode(&release.signature).map_err(|_| "its signature can't be read")?;
    key.verify(exe, &signature, false).map_err(|_| "its signature is wrong")?;
    if signature.trusted_comment() != format!("clickwork {} {SYSTEM}", release.version) {
        return Err("it was signed for another version".into());
    }
    Ok(())
}

/// The exe, and the other two that are beside it during an update.
#[derive(Clone, Debug)]
pub struct Files {
    exe: PathBuf,
    new: PathBuf,
    old: PathBuf,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Started {
    New,
    /// The new version doesn't start, and the old exe is back in its place.
    Old,
    /// The same, but the old exe couldn't be put back.
    OldElsewhere,
}

impl Files {
    pub fn new(exe: PathBuf) -> Self {
        let name = exe.file_stem().unwrap_or_default().to_string_lossy();
        let beside = |what: &str| exe.with_file_name(format!("{name}.{what}.exe"));
        Self { new: beside("update"), old: beside("before-update"), exe }
    }

    /// Writes the new exe beside this one.
    pub fn prepare(&self, exe: &Verified) -> Result<(), String> {
        crate::store::write(&self.new, &exe.0).map_err(|error| {
            let _ = fs::remove_file(&self.new);
            format!(
                "The update can't be written beside Clickwork: {error}. You can get it at {PAGE}"
            )
        })
    }

    /// Puts the new exe in the place of this one, which goes on running.
    pub fn swap(&self) -> Result<(), String> {
        let failed = |error| format!("The update can't take the place of Clickwork: {error}");
        if let Err(error) = fs::remove_file(&self.old)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            return Err(failed(error));
        }
        fs::rename(&self.exe, &self.old).map_err(failed)?;
        fs::rename(&self.new, &self.exe).map_err(|error| {
            let _ = fs::rename(&self.old, &self.exe);
            failed(error)
        })
    }

    /// Starts the new version and waits for its window. If that doesn't come, the old exe is put back.
    pub fn start(&self) -> Started {
        self.start_within(LONGEST_START, &["--restarted", UPDATED])
    }

    fn start_within(&self, longest: Duration, arguments: &[&str]) -> Started {
        let started = Command::new(&self.exe)
            .args(arguments)
            .args(crate::store::folder_arguments())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        if let Ok(mut child) = started {
            let (sender, answer) = mpsc::channel();
            if let Some(output) = child.stdout.take() {
                thread::spawn(move || {
                    // Ends without a line if the new version ends.
                    let line = BufReader::new(output).lines().next();
                    let _ = sender.send(line.is_some_and(|line| line.is_ok_and(|l| l == STARTED)));
                });
            }
            if answer.recv_timeout(longest).unwrap_or(false) {
                return Started::New;
            }
            let _ = child.kill();
            let _ = child.wait();
        }
        // A virus scanner may still be looking at it.
        for _ in 0..50 {
            if fs::rename(&self.old, &self.exe).is_ok() {
                return Started::Old;
            }
            thread::sleep(Duration::from_millis(100));
        }
        Started::OldElsewhere
    }

    /// Starts the old version again, from where it is.
    pub fn go_back(&self, started: Started) {
        let exe = if started == Started::OldElsewhere { &self.old } else { &self.exe };
        let arguments = crate::store::folder_arguments();
        if let Err(error) = Command::new(exe).args(["--restarted", FAILED]).args(arguments).spawn()
        {
            crate::log::write(&format!("The old version doesn't start either: {error}"));
        }
    }

    /// If this copy still has the name that it got for the update.
    pub fn stuck_name(&self) -> Option<String> {
        let name = self.exe.file_name()?.to_string_lossy();
        name.ends_with(".before-update.exe").then(|| name.into_owned())
    }

    pub fn discard(&self) {
        let _ = fs::remove_file(&self.new);
    }

    /// The window is there: tells the old version, and removes what the update left.
    pub fn finish(self) {
        if is_awaited() {
            let mut output = std::io::stdout();
            let _ = writeln!(output, "{STARTED}").and_then(|()| output.flush());
        }
        thread::spawn(move || {
            for file in [&self.old, &self.new] {
                // The old version needs a moment to close.
                for _ in 0..50 {
                    if !file.exists() || fs::remove_file(file).is_ok() {
                        break;
                    }
                    thread::sleep(Duration::from_millis(200));
                }
            }
        });
    }
}

/// Whether an old version is waiting to hear that this one works.
pub fn is_awaited() -> bool {
    std::env::args().any(|argument| argument == UPDATED)
}

/// Whether this copy was started after an update that didn't work.
pub fn has_failed() -> bool {
    std::env::args().any(|argument| argument == FAILED)
}

/// The settings are kept, because a new version may write them in a way that this one can't read.
/// Returns what is needed to bring them back.
pub fn keep(settings: &Path) -> Option<Vec<u8>> {
    let bytes = fs::read(settings).ok()?;
    let _ = crate::store::write(&settings.with_extension("before-update.json"), &bytes);
    Some(bytes)
}

pub fn bring_back(settings: &Path, bytes: &[u8]) {
    if fs::read(settings).is_ok_and(|now| now == bytes) {
        return;
    }
    let new = settings.with_extension("new.json");
    let _ = crate::store::write(&new, bytes).and_then(|()| fs::rename(&new, settings));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{os::windows::fs::OpenOptionsExt, time::Instant};

    /// Made by `scripts/sign-test.sh`, with a key that was thrown away.
    const KEY: &str = include_str!("../tests/signing/test.pub");
    const EXE: &[u8] = include_bytes!("../tests/signing/file");
    const SIGNATURE: &str = include_str!("../tests/signing/file.sig");

    fn release(version: &str) -> Release {
        Release {
            version: Version::parse(version).unwrap(),
            notes: String::new(),
            url: String::new(),
            signature: SIGNATURE.into(),
        }
    }

    fn list(version: &str, system: &str) -> String {
        format!(
            r#"{{"version":"{version}","notes":"New","files":{{"{system}":{{"url":"https://a","signature":"b"}}}}}}"#
        )
    }

    #[test]
    fn only_a_newer_version_counts() {
        let this = Version::new(0, 2, 0);
        for (version, is_newer) in [
            ("0.1.9", false),
            ("0.2.0", false),
            ("0.2.0-beta", false),
            ("0.2.1", true),
            ("0.10.0", true),
        ] {
            let found = newer(&list(version, SYSTEM), &this).unwrap();
            assert_eq!(found.is_some(), is_newer, "{version}");
        }
        let long = list("0.3.0", SYSTEM).replace("New", &"é ".repeat(100_000));
        assert_eq!(newer(&long, &this).unwrap().unwrap().notes.chars().count(), MOST_NOTES);
        assert!(newer(&list("0.3.0", "linux"), &this).unwrap_err().contains("isn't there"));
        for damaged in ["", "{}", "<html>", r#"{"version":"x","files":{}}"#] {
            assert!(newer(damaged, &this).is_err(), "{damaged}");
        }
    }

    #[test]
    fn only_the_signed_file_for_this_version_is_good() {
        assert_eq!(verify(EXE, &release("9.8.7"), KEY), Ok(()));
        let error = |exe: &[u8], version, key| verify(exe, &release(version), key).unwrap_err();
        let mut changed = EXE.to_vec();
        changed[10] ^= 1;
        assert!(error(&changed, "9.8.7", KEY).contains("signature is wrong"));
        assert!(error(&EXE[..EXE.len() - 1], "9.8.7", KEY).contains("signature is wrong"));
        assert!(error(EXE, "9.9.9", KEY).contains("another version"));
        assert!(error(EXE, "9.8.7", "").contains("no valid key"));
        let other =
            "untrusted comment: x\nRWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3";
        assert!(error(EXE, "9.8.7", other).contains("signature is wrong"));
        // The version in the signature can't be changed either.
        let mut forged = release("9.9.9");
        forged.signature = SIGNATURE.replace("9.8.7", "9.9.9");
        assert!(verify(EXE, &forged, KEY).unwrap_err().contains("signature is wrong"));
    }

    #[test]
    fn a_download_that_was_cut_off_is_refused() {
        assert_eq!(check_length(Some(5), 5), Ok(()));
        assert_eq!(check_length(None, 5), Ok(()));
        assert!(check_length(Some(5), 4).is_err());
    }

    fn files(folder: &Path) -> Files {
        let files = Files::new(folder.join("My clicker.exe"));
        fs::write(&files.exe, "old").unwrap();
        files
    }

    #[test]
    fn a_failed_swap_leaves_the_old_exe() {
        let folder = crate::testing::folder("swap");
        let files = files(&folder);
        assert!(files.swap().is_err(), "there is no new one");
        assert_eq!(fs::read(&files.exe).unwrap(), b"old");
        fs::create_dir(&files.new).unwrap();
        assert!(files.prepare(&Verified(b"new".to_vec())).unwrap_err().contains(PAGE));
        fs::remove_dir(&files.new).unwrap();
        files.prepare(&Verified(b"new".to_vec())).unwrap();
        // Left by an update before.
        fs::write(&files.old, "older").unwrap();
        files.swap().unwrap();
        assert_eq!(fs::read(&files.exe).unwrap(), b"new");
        assert_eq!(fs::read(&files.old).unwrap(), b"old");
    }

    #[test]
    fn a_version_that_does_not_start_is_replaced_by_the_old_one() {
        let system = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32");
        let long = Duration::from_secs(20);
        // No program, one that ends, one that hangs, and one that says that it started.
        use Started::{New, Old, OldElsewhere};
        let cases: [(&str, Option<&str>, &[&str], Started); 5] = [
            ("broken", None, &[], Old),
            ("locked", Some("whoami.exe"), &[], OldElsewhere),
            ("ends", Some("whoami.exe"), &[], Old),
            ("hangs", Some("ping.exe"), &["-n", "60", "127.0.0.1"], Old),
            ("starts", Some("cmd.exe"), &["/c", "echo started"], New),
        ];
        for (name, program, arguments, works) in cases {
            let folder = crate::testing::folder(name);
            let files = files(&folder);
            fs::write(&files.new, "not a program").unwrap();
            if let Some(program) = program {
                fs::copy(system.join(program), &files.new).unwrap();
            }
            files.swap().unwrap();
            // As a virus scanner does: others may read and run it, but not replace it.
            let lock = (name == "locked")
                .then(|| fs::File::options().read(true).share_mode(1).open(&files.exe).unwrap());
            let start = Instant::now();
            let longest = if name == "hangs" { Duration::from_secs(1) } else { long };
            assert_eq!(files.start_within(longest, arguments), works, "{name}");
            assert!(start.elapsed() < long, "{name}");
            drop(lock);
            assert_eq!(fs::read(&files.exe).unwrap() == b"old", works == Old, "{name}");
            assert_eq!(files.old.exists(), works != Old, "{name}");
        }
    }
}
