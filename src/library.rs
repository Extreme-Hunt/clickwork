//! Setups that were given a name, and the files in which they are shared.

use crate::{model::Setup, store::VERSION};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Named {
    pub name: String,
    pub setup: Setup,
    /// How it was left, if that was with changes that weren't saved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft: Option<Setup>,
}

impl Named {
    /// How it looks when it is opened.
    pub fn latest(&self) -> &Setup {
        self.draft.as_ref().unwrap_or(&self.setup)
    }
}

/// The setup that is being edited is not in here, but passed as `current`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Library {
    pub setups: Vec<Named>,
    /// Which one is being edited. `None` for one without a name.
    pub open: Option<usize>,
}

pub const LONGEST_NAME: usize = 60;
const UNTITLED: &str = "Untitled";
/// Far more than anyone needs, but few enough to keep the window quick.
const MOST_SETUPS: usize = 500;
const MOST_STEPS: usize = 1000;
const MOST_STEPS_TOGETHER: usize = 20_000;
/// In bytes.
pub const LARGEST_FILE: u64 = 10_000_000;

impl Library {
    pub fn current(&self) -> Option<&Named> {
        self.setups.get(self.open?)
    }

    pub fn is_changed(&self, current: &Setup) -> bool {
        match self.current() {
            Some(named) => named.setup != *current,
            None => *current != Setup::default(),
        }
    }

    /// Whether another setup than the open one has this name.
    pub fn is_taken(&self, name: &str, except_open: bool) -> bool {
        let name = name.to_lowercase();
        self.setups.iter().enumerate().any(|(i, named)| {
            named.name.to_lowercase() == name && !(except_open && self.open == Some(i))
        })
    }

    /// This name, or with a number behind it if there is one already.
    pub fn free_name(&self, name: &str) -> String {
        free_name(name, &self.names())
    }

    fn names(&self) -> HashSet<String> {
        self.setups.iter().map(|named| named.name.to_lowercase()).collect()
    }

    /// Whether these can be added without making the window slow.
    pub fn check_room(&self, new: &[Named]) -> Result<(), String> {
        let steps = |setups: &[Named]| {
            let of = |named: &Named| {
                named.setup.steps().count() + named.draft.iter().flat_map(Setup::steps).count()
            };
            setups.iter().map(of).sum::<usize>()
        };
        if self.setups.len() + new.len() > MOST_SETUPS {
            return Err(format!(
                "Nothing was imported: Clickwork keeps {MOST_SETUPS} setups at most."
            ));
        }
        if steps(&self.setups) + steps(new) > MOST_STEPS_TOGETHER {
            return Err(format!(
                "Nothing was imported: together, all setups can have {MOST_STEPS_TOGETHER} steps at most."
            ));
        }
        Ok(())
    }

    /// Keeps the changes to the open setup for later.
    fn leave(&mut self, current: &Setup) {
        if !self.is_changed(current) {
            if let Some(named) = self.open.and_then(|open| self.setups.get_mut(open)) {
                named.draft = None;
            }
            return;
        }
        match self.open.and_then(|open| self.setups.get_mut(open)) {
            Some(named) => named.draft = Some(current.clone()),
            None => self.add(UNTITLED, current.clone()),
        }
    }

    fn add(&mut self, name: &str, setup: Setup) {
        let name = self.free_name(name);
        self.setups.push(Named { name, setup, draft: None });
    }

    pub fn open(&mut self, at: usize, current: &mut Setup) {
        self.leave(current);
        if let Some(named) = self.setups.get(at) {
            *current = named.latest().clone();
            self.open = Some(at);
        }
    }

    pub fn open_new(&mut self, current: &mut Setup) {
        self.leave(current);
        *current = Setup::default();
        self.open = None;
    }

    /// Returns false if it has no name yet.
    pub fn save(&mut self, current: &Setup) -> bool {
        let Some(named) = self.open.and_then(|open| self.setups.get_mut(open)) else {
            return false;
        };
        named.setup = current.clone();
        named.draft = None;
        true
    }

    /// The setup it came from goes back to how it was saved.
    pub fn save_as(&mut self, name: &str, current: &Setup) {
        if let Some(named) = self.open.and_then(|open| self.setups.get_mut(open)) {
            named.draft = None;
        }
        self.add(name, current.clone());
        self.open = Some(self.setups.len() - 1);
    }

    pub fn rename(&mut self, name: &str) {
        let taken = self.is_taken(&clean(name), true);
        if let Some(named) = self.open.and_then(|open| self.setups.get_mut(open))
            && !taken
        {
            named.name = clean(name);
        }
    }

    /// Opens a copy of the open setup as it is now.
    pub fn duplicate(&mut self, current: &Setup) {
        let name = self.current().map_or(UNTITLED, |named| &named.name).to_owned();
        self.leave(current);
        self.add(&name, current.clone());
        self.open = Some(self.setups.len() - 1);
    }

    /// Goes back to how it was saved.
    pub fn revert(&self, current: &mut Setup) {
        if let Some(named) = self.current() {
            *current = named.setup.clone();
        }
    }

    /// Takes the open setup out, and opens the one after it.
    pub fn delete(&mut self, current: &mut Setup) -> Option<Named> {
        self.leave(current);
        let at = self.open.take().filter(|at| *at < self.setups.len())?;
        let deleted = self.setups.remove(at);
        self.open = self.setups.len().checked_sub(1).map(|last| at.min(last));
        *current = self.current().map(|named| named.latest().clone()).unwrap_or_default();
        Some(deleted)
    }

    /// Adds setups, and opens the first one.
    pub fn insert(&mut self, setups: Vec<Named>, current: &mut Setup) {
        self.leave(current);
        let first = self.setups.len();
        let mut names = self.names();
        for named in setups {
            let name = free_name(&named.name, &names);
            names.insert(name.to_lowercase());
            self.setups.push(Named { name, ..named });
        }
        if let Some(named) = self.setups.get(first) {
            *current = named.latest().clone();
            self.open = Some(first);
        }
    }

    /// Makes a library from a file fit to be used.
    pub(crate) fn repair(&mut self) {
        let mut names = HashSet::new();
        for named in std::mem::take(&mut self.setups) {
            let name = free_name(&named.name, &names);
            names.insert(name.to_lowercase());
            self.setups.push(Named { name, ..named });
        }
        for named in &mut self.setups {
            named.setup.repair();
            named.draft.iter_mut().for_each(Setup::repair);
        }
        self.open = self.open.filter(|open| *open < self.setups.len());
    }
}

/// `taken` is in lower case.
fn free_name(name: &str, taken: &HashSet<String>) -> String {
    let name = clean(name);
    let numbered = (2..).map(|number| {
        let end = format!(" ({number})");
        let start: String = name.chars().take(LONGEST_NAME - end.len()).collect();
        start.trim_end().to_owned() + &end
    });
    std::iter::once(name.clone())
        .chain(numbered)
        .find(|name| !taken.contains(&name.to_lowercase()))
        .expect("there is always a next number")
}

/// A name without line breaks and spaces around it. Never empty.
pub fn clean(name: &str) -> String {
    let name: String = name.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let short: String = name.trim().chars().take(LONGEST_NAME).collect();
    if short.is_empty() { UNTITLED.into() } else { short.trim_end().into() }
}

/// What an exported file contains.
pub fn export(setups: &[(String, Setup)]) -> Vec<u8> {
    let setups: Vec<_> =
        setups.iter().map(|(name, setup)| json!({ "name": name, "setup": setup })).collect();
    let file = json!({ "app": "Clickwork", "version": VERSION, "setups": setups });
    serde_json::to_vec_pretty(&file).unwrap_or_default()
}

/// Reads an exported file. The error says what is wrong with it, to go behind its name.
pub fn import(bytes: &[u8]) -> Result<Vec<Named>, String> {
    #[derive(Deserialize)]
    struct Header {
        app: String,
        version: u32,
    }
    #[derive(Deserialize)]
    struct File {
        setups: Vec<Named>,
    }
    if bytes.len() as u64 > LARGEST_FILE {
        return Err("is too large for a Clickwork file.".into());
    }
    // Some editors put this in front of the text.
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let header = serde_json::from_slice::<Header>(bytes).ok().filter(|h| h.app == "Clickwork");
    let Some(header) = header else { return Err("isn't a Clickwork file, or is damaged.".into()) };
    if header.version > VERSION {
        return Err("was made by a newer Clickwork. Update Clickwork first.".into());
    }
    let file: File =
        serde_json::from_slice(bytes).map_err(|error| format!("can't be used: {error}."))?;
    if file.setups.is_empty() {
        return Err("has no setups in it.".into());
    }
    if file.setups.len() > MOST_SETUPS {
        return Err(format!("has more than {MOST_SETUPS} setups in it."));
    }
    let mut setups = file.setups;
    for named in &mut setups {
        named.name = clean(&named.name);
        if named.setup.steps().count() > MOST_STEPS {
            return Err(format!("has more than {MOST_STEPS} steps in “{}”.", named.name));
        }
        if let Some(problem) = named.setup.damage() {
            return Err(format!("has a step in “{}” that can't be there: {problem}.", named.name));
        }
        named.setup.repair();
        named.draft = None;
    }
    Ok(setups)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Kind, Step};

    fn setup(interval_ms: u32) -> Setup {
        let step = Step { interval_ms, ..Step::default() };
        Setup { order: vec![step], ..Setup::default() }
    }

    fn library(names: &[&str]) -> Library {
        let mut library = Library::default();
        for (i, name) in names.iter().enumerate() {
            library.save_as(name, &setup(i as u32 + 1));
        }
        library
    }

    fn names(library: &Library) -> Vec<&str> {
        library.setups.iter().map(|named| named.name.as_str()).collect()
    }

    #[test]
    fn changes_wait_until_the_setup_is_opened_again() {
        let mut library = library(&["A", "B"]);
        let mut current = setup(20);
        assert!(library.is_changed(&current));
        library.open(0, &mut current);
        assert_eq!(current, setup(1));
        assert!(!library.is_changed(&current));
        library.open(1, &mut current);
        assert_eq!(current, setup(20));
        assert!(library.is_changed(&current));
        library.revert(&mut current);
        assert_eq!(current, setup(2));
        // The draft may not come back now.
        library.open(0, &mut current);
        library.open(1, &mut current);
        assert_eq!(current, setup(2));
        current = setup(30);
        assert!(library.save(&current));
        assert_eq!(
            (library.setups[1].setup.clone(), library.is_changed(&current)),
            (setup(30), false)
        );
    }

    #[test]
    fn something_without_a_name_is_never_lost() {
        let mut library = Library::default();
        let mut current = setup(7);
        assert!(!library.save(&current), "it needs a name");
        library.open_new(&mut current);
        assert_eq!((names(&library), library.open), (vec!["Untitled"], None));
        assert_eq!(current, Setup::default());
        library.open(0, &mut current);
        assert_eq!((names(&library), current.clone()), (vec!["Untitled"], setup(7)));
        library.open_new(&mut current);
        current = setup(8);
        library.open(0, &mut current);
        assert_eq!(names(&library), ["Untitled", "Untitled (2)"]);
    }

    #[test]
    fn save_as_leaves_the_original_as_it_was() {
        let mut library = library(&["A"]);
        library.save_as("a", &setup(9));
        assert_eq!((names(&library), library.open), (vec!["A", "a (2)"], Some(1)));
        assert_eq!((&library.setups[0].setup, &library.setups[0].draft), (&setup(1), &None));
        library.duplicate(&setup(10));
        assert_eq!((names(&library), library.open), (vec!["A", "a (2)", "a (2) (2)"], Some(2)));
        assert_eq!(library.setups[1].draft, Some(setup(10)));
    }

    #[test]
    fn a_deleted_setup_comes_back_with_its_changes() {
        let mut library = library(&["A", "B", "C"]);
        let mut current = setup(3);
        library.open(1, &mut current);
        current = setup(20);
        let deleted = library.delete(&mut current).unwrap();
        assert_eq!((names(&library), library.open, &current), (vec!["A", "C"], Some(1), &setup(3)));
        library.insert(vec![deleted], &mut current);
        assert_eq!((names(&library), library.open), (vec!["A", "C", "B"], Some(2)));
        assert_eq!((&current, library.is_changed(&current)), (&setup(20), true));
        for _ in 0..3 {
            library.delete(&mut current).unwrap();
        }
        assert_eq!((library.clone(), &current), (Library::default(), &Setup::default()));
        assert_eq!(library.delete(&mut current), None);
    }

    #[test]
    fn names_are_kept_tidy() {
        let mut library = library(&["A", "B"]);
        library.rename("  New\nname ");
        library.rename("a");
        assert_eq!(names(&library), ["A", "New name"]);
        library.rename("NEW NAME");
        assert_eq!(names(&library), ["A", "NEW NAME"], "its own name isn't taken");
        let long = "é".repeat(200);
        library.save_as(&long, &setup(1));
        library.save_as(&long, &setup(1));
        assert_eq!(library.setups[3].name, format!("{} (2)", "é".repeat(LONGEST_NAME - 4)));
        library.save_as(" ", &setup(1));
        assert_eq!(library.setups[4].name, "Untitled");
    }

    #[test]
    fn exported_setups_come_back() {
        let setups = [("A".to_owned(), setup(5)), ("B".to_owned(), setup(6))];
        let bytes = export(&setups);
        let back = import(&bytes).unwrap();
        assert_eq!(back.len(), 2);
        assert_eq!((back[0].name.as_str(), &back[1].setup), ("A", &setup(6)));
        let with_mark = [b"\xEF\xBB\xBF", &bytes[..]].concat();
        assert_eq!(import(&with_mark).unwrap(), back);
        let mut library = library(&["B", "A"]);
        library.insert(back, &mut setup(2));
        assert_eq!((names(&library), library.open), (vec!["B", "A", "A (2)", "B (2)"], Some(2)));
    }

    #[test]
    fn many_setups_with_one_name_are_quick_and_limited() {
        let same = vec![("A".to_owned(), setup(5)); MOST_SETUPS];
        let found = import(&export(&same)).unwrap();
        let mut library = Library::default();
        library.check_room(&found).unwrap();
        let start = std::time::Instant::now();
        library.insert(found.clone(), &mut Setup::default());
        assert!(start.elapsed().as_millis() < 2000, "{:?}", start.elapsed());
        assert_eq!(library.setups[499].name, "A (500)");
        assert!(library.check_room(&found[..1]).unwrap_err().contains("500 setups"));
        let large = Setup { order: vec![Step::default(); MOST_STEPS], ..Setup::default() };
        let large = vec![Named { name: "B".into(), setup: large, draft: None }; 21];
        assert!(Library::default().check_room(&large[..20]).is_ok());
        assert!(Library::default().check_room(&large).unwrap_err().contains("20000 steps"));
    }

    #[test]
    fn a_file_that_cannot_be_used_says_why() {
        let good = String::from_utf8(export(&[("A".into(), setup(5))])).unwrap();
        let error = |text: &str| import(text.as_bytes()).unwrap_err();
        for text in ["", "[]", "{}", "\0\0", &good[..good.len() - 9], r#"{"app":"X","version":3}"#]
        {
            assert!(error(text).contains("isn't a Clickwork file"), "{text}");
        }
        let newer = good.replace(&format!("\"version\": {VERSION}"), "\"version\": 99");
        assert!(error(&newer).contains("newer Clickwork"));
        assert!(error(&good.replace("\"Mouse\"", "\"Fly\"")).contains("Fly"));
        assert!(error(r#"{"app":"Clickwork","version":3,"setups":[]}"#).contains("no setups"));
        let deep = "[".repeat(100_000);
        assert!(import(deep.as_bytes()).is_err());
        let many = Setup { order: vec![Step::default(); MOST_STEPS + 1], ..Setup::default() };
        let many = export(&[("A".into(), many)]);
        assert!(import(&many).unwrap_err().contains("1000 steps"));
        let group = |steps| Step { kind: Kind::Group, steps, ..Step::default() };
        let nested = Setup { order: vec![group(vec![group(vec![])])], ..Setup::default() };
        let nested = export(&[("A".into(), nested)]);
        assert!(import(&nested).unwrap_err().contains("group"));
        let large = vec![b' '; LARGEST_FILE as usize + 1];
        assert!(import(&large).unwrap_err().contains("too large"));
    }
}
