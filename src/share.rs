//! Asks for files and reads and writes them on a thread of their own, so that the window goes on.

use crate::{
    library::{self, LARGEST_FILE, Named},
    model::Setup,
    store::write,
};
use rfd::FileDialog;
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    thread,
};

#[derive(Debug, PartialEq)]
pub enum Shared {
    /// What could be used, and what is wrong with the rest.
    Imported(Vec<Named>, Option<String>),
    Exported(String),
    Failed(String),
    Cancelled,
}

pub fn import_with(dialog: FileDialog, done: impl FnOnce(Shared) + Send + 'static) {
    let dialog = dialog.set_title("Import setups").add_filter("Clickwork setups", &["json"]);
    thread::spawn(move || {
        done(dialog.pick_files().map_or(Shared::Cancelled, |paths| import(&paths)))
    });
}

/// For files that were dropped on the window.
pub fn import_files(paths: Vec<PathBuf>, done: impl FnOnce(Shared) + Send + 'static) {
    thread::spawn(move || done(import(&paths)));
}

pub fn export_with(
    dialog: FileDialog,
    setups: Vec<(String, Setup)>,
    all: bool,
    done: impl FnOnce(Shared) + Send + 'static,
) {
    let name = if all { "Clickwork setups" } else { &setups[0].0 };
    let dialog = dialog
        .set_title("Export")
        .add_filter("Clickwork setups", &["json"])
        .set_file_name(file_name(name));
    thread::spawn(move || {
        done(dialog.save_file().map_or(Shared::Cancelled, |path| export(&path, &setups)));
    });
}

fn import(paths: &[PathBuf]) -> Shared {
    let (mut setups, mut wrong) = (vec![], vec![]);
    for path in paths {
        match read(path).and_then(|bytes| library::import(&bytes)) {
            Ok(found) => setups.extend(found),
            Err(error) => wrong.push(format!("“{}” {error}", shown(path))),
        }
    }
    Shared::Imported(setups, (!wrong.is_empty()).then(|| wrong.join("\n")))
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    let mut bytes = vec![];
    // One byte more than allowed is enough to see that it is too large.
    File::open(path)
        .and_then(|file| file.take(LARGEST_FILE + 1).read_to_end(&mut bytes))
        .map_err(|error| format!("can't be read: {error}"))?;
    Ok(bytes)
}

fn export(path: &Path, setups: &[(String, Setup)]) -> Shared {
    let bytes = library::export(setups);
    if let Err(error) = library::import(&bytes) {
        return Shared::Failed(format!(
            "Not exported, because the file couldn't be imported: it {error}"
        ));
    }
    let mut new = path.as_os_str().to_owned();
    new.push(".new");
    let new = PathBuf::from(new);
    let written = write(&new, &bytes).and_then(|()| std::fs::rename(&new, path));
    match written {
        Ok(()) => Shared::Exported(format!("Exported to “{}”.", shown(path))),
        Err(error) => {
            let _ = std::fs::remove_file(&new);
            Shared::Failed(format!("“{}” can't be written: {error}", shown(path)))
        }
    }
}

fn shown(path: &Path) -> String {
    path.file_name().unwrap_or(path.as_os_str()).to_string_lossy().into_owned()
}

/// A setup can have any name, a file can't.
fn file_name(name: &str) -> String {
    let allowed = |c: char| if "<>:\"/\\|?*".contains(c) || c.is_control() { '-' } else { c };
    format!("{}.json", name.chars().map(allowed).collect::<String>().trim_end_matches(['.', ' ']))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn files_go_out_and_come_back() {
        let folder = std::env::temp_dir().join("clickwork-share");
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let (good, bad) = (folder.join("good.json"), folder.join("bad.json"));
        let setups = [("A".to_owned(), Setup::default())];
        fs::write(&good, "something older").unwrap();
        assert_eq!(export(&good, &setups), Shared::Exported("Exported to “good.json”.".into()));
        fs::write(&bad, "{").unwrap();
        let files = [bad.clone(), good.clone(), folder.join("missing.json"), folder.clone()];
        let Shared::Imported(found, Some(wrong)) = import(&files) else { panic!() };
        assert_eq!((found.len(), wrong.lines().count()), (1, 3));
        assert!(wrong.starts_with("“bad.json” isn't a Clickwork file"), "{wrong}");
        let many = vec![setups[0].clone(); 501];
        assert!(matches!(export(&good, &many), Shared::Failed(_)));
        assert_eq!(import(std::slice::from_ref(&good)), Shared::Imported(found, None));
        // A folder is in the way, so the export fails and leaves nothing behind.
        assert!(matches!(export(&folder, &setups), Shared::Failed(_)));
        assert!(!folder.with_extension("new").exists());
    }

    #[test]
    fn any_name_becomes_a_file_name() {
        assert_eq!(file_name("Mining: 1/2?"), "Mining- 1-2-.json");
        assert_eq!(file_name("End..."), "End.json");
    }
}
