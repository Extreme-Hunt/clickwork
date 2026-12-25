//! Keeps the settings on disk. A save writes a new file and then swaps it in, so that a crash or a
//! full disk can't damage the old one.

use crate::{
    library::Library,
    model::{Key, Setup},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    env,
    ffi::OsString,
    fs, io,
    io::Write,
    path::{Path, PathBuf},
    sync::mpsc::{self, Sender},
    thread::{JoinHandle, sleep},
    time::Duration,
};

/// 1 had a single step, with everything in `setup` itself. 2 had one setup.
pub const VERSION: u32 = 3;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    /// The setup as it is now, saved under a name or not.
    pub setup: Setup,
    pub library: Library,
    pub hotkey: Key,
    /// Seconds between clicking Start and the first press.
    pub countdown: u32,
    pub look_for_updates: bool,
    /// When it last looked, in seconds since 1970.
    pub looked_at: u64,
    /// Where the window was, in points.
    pub window: Option<(f32, f32)>,
    /// Where the panel was that shows a run.
    pub panel: Option<(f32, f32)>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: VERSION,
            setup: Setup::default(),
            library: Library::default(),
            hotkey: Key::new(0x40),
            countdown: 3,
            look_for_updates: true,
            looked_at: 0,
            window: None,
            panel: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// The file was damaged, so the copy from the save before it is used. The damaged one is kept.
    Backup,
    /// Both were damaged. They are kept beside the new file.
    Reset,
    /// Saved by a newer version. Nothing is overwritten.
    Newer,
}

const FOLDER: &str = "--settings";

/// `CLICKWORK_DIR` if set, for tests; what `--settings` says; beside the exe if there is a file
/// called `portable`; or `%APPDATA%\Clickwork`.
pub fn folder() -> PathBuf {
    let given = env::var_os("CLICKWORK_DIR").or_else(given_folder);
    folder_for(given, env::current_exe().ok().as_deref(), env::var_os("APPDATA"))
}

fn given_folder() -> Option<OsString> {
    env::args_os().skip_while(|argument| argument != FOLDER).nth(1)
}

/// Makes another copy use the same folder, also one that is started by another person, as happens
/// with the password of an administrator.
pub fn folder_argument() -> String {
    let folder = folder();
    // A folder ends with a backslash only at the top of a drive, where it would hide the quote.
    let folder = folder.to_string_lossy();
    let end = if folder.ends_with('\\') { "\\" } else { "" };
    format!("{FOLDER} \"{folder}{end}\"")
}

/// The same for a copy that takes the place of this one after an update.
pub fn folder_arguments() -> Vec<OsString> {
    given_folder().map_or(vec![], |folder| vec![FOLDER.into(), folder])
}

fn folder_for(given: Option<OsString>, exe: Option<&Path>, appdata: Option<OsString>) -> PathBuf {
    if let Some(given) = given {
        return given.into();
    }
    // Explorer hides the ".txt" that Notepad puts behind the name.
    let is_portable =
        |app: &&Path| ["portable", "portable.txt"].iter().any(|name| app.join(name).exists());
    match exe.and_then(Path::parent) {
        Some(app) if is_portable(&app) => app.into(),
        _ => PathBuf::from(appdata.unwrap_or_default()).join("Clickwork"),
    }
}

pub const FILE: &str = "settings.json";
const BACKUP: &str = "settings.old.json";

enum File {
    Missing,
    Damaged,
    Newer,
    Good(Box<Settings>),
}

fn read(path: &Path) -> File {
    #[derive(Deserialize)]
    struct Header {
        version: u32,
    }
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return File::Missing,
        Err(_) => return File::Damaged,
    };
    match serde_json::from_slice::<Header>(&bytes) {
        Ok(header) if header.version > VERSION => File::Newer,
        Ok(header) => serde_json::from_slice(&bytes)
            .and_then(|value| {
                serde_json::from_value(if header.version < 2 { with_steps(value) } else { value })
            })
            .map_or(File::Damaged, |mut settings: Settings| {
                settings.version = VERSION;
                settings.setup.repair();
                settings.library.repair();
                File::Good(Box::new(settings))
            }),
        Err(_) => File::Damaged,
    }
}

/// Turns version 1 into version 2.
fn with_steps(mut settings: Value) -> Value {
    settings["version"] = json!(VERSION);
    let Some(old) = settings["setup"].as_object() else { return settings };
    let mut step = old.clone();
    step.entry("times").or_insert(json!(100));
    let time = step.remove("time_ms");
    if let Some(device) = step.remove("device") {
        step.insert("kind".into(), device);
    }
    let stop = match step.remove("stop") {
        Some(stop) if stop == "Times" => json!("Rounds"),
        Some(stop) => stop,
        None => json!("Hotkey"),
    };
    settings["setup"] = json!({ "order": [step], "stop": stop, "rounds": 1 });
    if let Some(time) = time {
        settings["setup"]["time_ms"] = time;
    }
    settings
}

/// Reads the settings. Without a file it returns the defaults.
pub fn load(folder: &Path) -> (Settings, Option<Notice>) {
    let kept = |name: &str, copy: &str| {
        let _ = fs::copy(folder.join(name), folder.join(copy));
    };
    match read(&folder.join(FILE)) {
        File::Good(settings) => return (*settings, None),
        File::Newer => {
            // Whether to look for updates is in there too, so don't.
            let settings = Settings { look_for_updates: false, ..Settings::default() };
            return (settings, Some(Notice::Newer));
        }
        File::Missing if !folder.join(BACKUP).exists() => return (Settings::default(), None),
        File::Missing => {}
        File::Damaged => kept(FILE, "settings.damaged.json"),
    }
    if let File::Good(settings) = read(&folder.join(BACKUP)) {
        return (*settings, Some(Notice::Backup));
    }
    kept(BACKUP, "settings.old.damaged.json");
    (Settings::default(), Some(Notice::Reset))
}

/// Writes a file and waits until it is really on the disk.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut output = fs::File::create(path)?;
    output.write_all(bytes)?;
    output.sync_all()
}

/// Writes the settings, and keeps the previous file as a backup.
pub fn save(folder: &Path, settings: &Settings) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let (file, new) = (folder.join(FILE), folder.join("settings.new.json"));
    let current = read(&file);
    if matches!(current, File::Newer) {
        return Err(io::Error::other("the settings were saved by a newer version of Clickwork"));
    }
    write(&new, &serde_json::to_vec_pretty(settings)?)?;
    if matches!(current, File::Good(_)) {
        fs::rename(&file, folder.join(BACKUP))?;
    }
    fs::rename(&new, &file)
}

/// How long to wait before trying again. Virus scanners and programs that copy files to a cloud hold on
/// to a file for a moment.
const AGAIN: [Duration; 4] = [
    Duration::from_millis(50),
    Duration::from_millis(150),
    Duration::from_millis(300),
    Duration::from_millis(600),
];

fn save_patiently(folder: &Path, settings: &Settings) -> io::Result<()> {
    for wait in AGAIN {
        match save(folder, settings) {
            // Only Windows changes its mind.
            Err(error) if error.raw_os_error().is_some() => sleep(wait),
            result => return result,
        }
    }
    save(folder, settings)
}

/// Saves on a thread of its own, so that a slow disk never freezes the window.
pub struct Saver {
    sender: Option<Sender<Settings>>,
    thread: Option<JoinHandle<()>>,
}

impl Saver {
    /// `done` is called after every save, with the error if it failed.
    pub fn start(folder: PathBuf, done: impl Fn(Option<io::Error>) + Send + 'static) -> Self {
        let (sender, receiver) = mpsc::channel::<Settings>();
        let thread = std::thread::spawn(move || {
            let mut unsaved = None;
            while let Ok(mut settings) = receiver.recv() {
                // Only the newest matters.
                while let Ok(newer) = receiver.try_recv() {
                    settings = newer;
                }
                let error = save_patiently(&folder, &settings).err();
                unsaved = error.is_some().then_some(settings);
                done(error);
            }
            // Clickwork is closing, so this is the last chance.
            if let Some(settings) = unsaved {
                done(save_patiently(&folder, &settings).err());
            }
        });
        Self { sender: Some(sender), thread: Some(thread) }
    }

    pub fn save(&self, settings: Settings) {
        if let Some(sender) = &self.sender {
            let _ = sender.send(settings);
        }
    }
}

/// Finishes the last save.
impl Drop for Saver {
    fn drop(&mut self) {
        self.sender = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Action, Button, Combo, Kind, Step, StopRule};
    use crate::testing::folder;

    fn with_interval(interval_ms: u32) -> Settings {
        let mut setup = Setup::default();
        setup.order[0].interval_ms = interval_ms;
        Settings { setup, window: Some((-40.0, 12.5)), ..Settings::default() }
    }

    #[test]
    fn the_first_start_uses_the_defaults() {
        assert_eq!(load(&folder("first")), (Settings::default(), None));
    }

    #[test]
    fn everything_comes_back() {
        let folder = folder("round-trip");
        save(&folder, &with_interval(1)).unwrap();
        save(&folder, &with_interval(2)).unwrap();
        assert_eq!(load(&folder), (with_interval(2), None));
    }

    #[test]
    fn a_damaged_file_falls_back_to_the_one_before() {
        let folder = folder("damaged");
        save(&folder, &with_interval(1)).unwrap();
        save(&folder, &with_interval(2)).unwrap();
        for damage in [&b""[..], b"{\"version\":1,\"setup\":{\"inter", b"\0\0\0\0", b"[]", b"5"] {
            fs::write(folder.join("settings.json"), damage).unwrap();
            assert_eq!(load(&folder), (with_interval(1), Some(Notice::Backup)));
            assert_eq!(fs::read(folder.join("settings.damaged.json")).unwrap(), damage);
        }
        fs::remove_file(folder.join("settings.json")).unwrap();
        assert_eq!(load(&folder), (with_interval(1), Some(Notice::Backup)));
    }

    #[test]
    fn saving_after_damage_does_not_replace_the_good_backup() {
        let folder = folder("keep-backup");
        save(&folder, &with_interval(1)).unwrap();
        save(&folder, &with_interval(2)).unwrap();
        fs::write(folder.join("settings.json"), b"broken").unwrap();
        save(&folder, &with_interval(3)).unwrap();
        assert_eq!(load(&folder), (with_interval(3), None));
        fs::write(folder.join("settings.json"), b"broken").unwrap();
        assert_eq!(load(&folder), (with_interval(1), Some(Notice::Backup)));
    }

    #[test]
    fn two_damaged_files_are_kept_and_reported() {
        let folder = folder("both");
        fs::write(folder.join("settings.json"), b"one").unwrap();
        fs::write(folder.join("settings.old.json"), b"two").unwrap();
        assert_eq!(load(&folder), (Settings::default(), Some(Notice::Reset)));
        assert_eq!(fs::read(folder.join("settings.damaged.json")).unwrap(), b"one");
        assert_eq!(fs::read(folder.join("settings.old.damaged.json")).unwrap(), b"two");
    }

    #[test]
    fn a_newer_file_is_never_overwritten() {
        let folder = folder("newer");
        let newer = br#"{"version":4,"setup":{"steps":[]}}"#;
        fs::write(folder.join("settings.json"), newer).unwrap();
        let (settings, notice) = load(&folder);
        assert_eq!(notice, Some(Notice::Newer));
        assert!(!settings.look_for_updates, "that may have been turned off");
        assert!(save(&folder, &with_interval(1)).is_err());
        assert_eq!(fs::read(folder.join("settings.json")).unwrap(), newer);
    }

    #[test]
    fn missing_fields_get_their_default() {
        let folder = folder("missing");
        fs::write(folder.join("settings.json"), br#"{"version":1,"setup":{"interval_ms":7}}"#)
            .unwrap();
        let expected = Settings { window: None, ..with_interval(7) };
        assert_eq!(load(&folder), (expected, None));
    }

    #[test]
    fn settings_from_before_there_were_steps_are_converted() {
        let folder = folder("version-1");
        let old = br#"{"version":1,"hotkey":{"scan":65,"extended":false},"countdown":5,"setup":{
            "device":"Key","button":"Right","clicks":2,"combo":{"ctrl":true,"shift":false,
            "alt":false,"win":false,"key":{"scan":33,"extended":false}},"action":"Hold",
            "interval_ms":250,"press_ms":30,"fixed_spot":true,"spot":[5,-6],"stop":"Times",
            "times":7,"time_ms":900}}"#;
        fs::write(folder.join("settings.json"), old).unwrap();
        let step = Step {
            kind: Kind::Key,
            button: Button::Right,
            clicks: 2,
            combo: Combo { ctrl: true, ..Combo::plain(Key::new(33)) },
            action: Action::Hold,
            interval_ms: 250,
            press_ms: 30,
            fixed_spot: true,
            spot: Some((5, -6)),
            times: 7,
            ..Step::default()
        };
        let setup =
            Setup { order: vec![step], stop: StopRule::Rounds, time_ms: 900, ..Setup::default() };
        let expected =
            Settings { setup, hotkey: Key::new(65), countdown: 5, ..Settings::default() };
        assert_eq!(load(&folder), (expected.clone(), None));
        save(&folder, &expected).unwrap();
        assert_eq!(fs::read(folder.join("settings.old.json")).unwrap(), old, "the old one is kept");
        assert_eq!(load(&folder), (expected, None));
    }

    #[test]
    fn a_file_from_before_there_were_names_is_kept() {
        let folder = folder("version-2");
        let old = br#"{"version":2,"setup":{"order":[{"id":1,"interval_ms":7,"times":100}]}}"#;
        fs::write(folder.join("settings.json"), old).unwrap();
        assert_eq!(load(&folder), (Settings { window: None, ..with_interval(7) }, None));
    }

    #[test]
    fn named_setups_and_their_drafts_come_back() {
        let folder = folder("names");
        let mut settings = with_interval(1);
        settings.library.save_as("Mining", &settings.setup);
        settings.setup.order[0].interval_ms = 2;
        settings.library.open_new(&mut settings.setup);
        save(&folder, &settings).unwrap();
        let (loaded, notice) = load(&folder);
        assert_eq!((&loaded, notice), (&settings, None));
        assert_eq!(loaded.library.setups[0].latest().order[0].interval_ms, 2);
        settings.library.open = Some(9);
        save(&folder, &settings).unwrap();
        assert_eq!(load(&folder).0.library.open, None);
    }

    #[test]
    fn a_save_that_fails_keeps_the_old_file() {
        let folder = folder("fails");
        save(&folder, &with_interval(1)).unwrap();
        // The new file can't be written, as on a full disk: a folder is in its place.
        fs::create_dir(folder.join("settings.new.json")).unwrap();
        assert!(save(&folder, &with_interval(2)).is_err());
        assert_eq!(load(&folder), (with_interval(1), None));
    }

    #[test]
    fn a_portable_file_keeps_the_settings_beside_the_app() {
        let app = folder("portable");
        let exe = app.join("clickwork.exe");
        let appdata = Some("C:\\AppData".into());
        let usual = PathBuf::from("C:\\AppData").join("Clickwork");
        assert_eq!(folder_for(None, Some(&exe), appdata.clone()), usual);
        for name in ["portable", "portable.txt"] {
            fs::write(app.join(name), b"").unwrap();
            assert_eq!(folder_for(None, Some(&exe), appdata.clone()), &*app, "{name}");
            fs::remove_file(app.join(name)).unwrap();
        }
        assert_eq!(folder_for(Some("X:\\test".into()), Some(&exe), appdata), Path::new("X:\\test"));
    }

    #[test]
    fn closing_finishes_the_last_save() {
        let folder = folder("saver");
        let saver = Saver::start(folder.to_path_buf(), |error| assert!(error.is_none()));
        for interval in 1..=50 {
            saver.save(with_interval(interval));
        }
        drop(saver);
        assert_eq!(load(&folder), (with_interval(50), None));
    }

    #[test]
    fn a_file_that_is_in_use_for_a_moment_is_saved_later() {
        use std::os::windows::fs::OpenOptionsExt;
        let folder = folder("busy");
        save(&folder, &with_interval(1)).unwrap();
        let (sender, results) = mpsc::channel();
        let saver = Saver::start(folder.to_path_buf(), move |error| {
            sender.send(error.is_some()).unwrap();
        });
        // As a virus scanner does: nobody may move it.
        let hold = || fs::File::options().read(true).share_mode(1).open(folder.join(FILE)).unwrap();
        let file = hold();
        saver.save(with_interval(2));
        sleep(Duration::from_millis(200));
        drop(file);
        assert_eq!(results.recv(), Ok(false));
        assert_eq!(load(&folder).0, with_interval(2));

        // Longer than that, but not until Clickwork closes.
        let file = hold();
        saver.save(with_interval(3));
        assert_eq!(results.recv(), Ok(true));
        drop(file);
        drop(saver);
        assert_eq!(results.recv(), Ok(false));
        assert_eq!(load(&folder).0, with_interval(3));
    }
}
