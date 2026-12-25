//! A small file with errors and when runs start and stop. Never keys, text or places, so that it can be
//! shown to someone else.

use crate::platform::local_time;
use std::{
    fs::{self, File},
    io::Write,
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

pub const FILE: &str = "clickwork.log";
const OLD: &str = "clickwork.old.log";
/// In bytes. Then it becomes the old one, and a new one is started.
const LARGEST: u64 = 200_000;

static FOLDER: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Before this, nothing is written.
pub fn start(folder: &Path) {
    *FOLDER.lock().unwrap_or_else(PoisonError::into_inner) = Some(folder.into());
    let usual = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        write(&format!("Error: {panic}"));
        usual(panic);
    }));
}

/// Adds a line. A log that can't be written is no reason to bother anyone.
pub fn write(text: &str) {
    let folder = FOLDER.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(folder) = &*folder {
        let _ = add(folder, &format!("{}  {}\n", local_time(), text.replace('\n', " ")));
    }
}

fn add(folder: &Path, line: &str) -> std::io::Result<()> {
    let path = folder.join(FILE);
    if fs::metadata(&path).is_ok_and(|file| file.len() > LARGEST) {
        fs::rename(&path, folder.join(OLD))?;
    }
    File::options().append(true).create(true).open(path)?.write_all(line.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_log_stays_small() {
        let folder = std::env::temp_dir().join("clickwork-log");
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let line = "x".repeat(1000);
        for _ in 0..500 {
            add(&folder, &line).unwrap();
        }
        for name in [FILE, OLD] {
            assert!(fs::metadata(folder.join(name)).unwrap().len() <= LARGEST + 1000, "{name}");
        }
    }
}
