//! Looks for updates and gets them on a thread of its own, and tells the window what happens.

use crate::{
    log,
    ui::Update,
    update::{self, Files, Release},
};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::SeqCst},
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{SystemTime, UNIX_EPOCH},
};

const DAY: u64 = 24 * 60 * 60;

pub enum News {
    /// `None` if this is the newest version.
    Checked(Result<Option<Release>, String>),
    Loading(f32),
    /// The new exe is beside this one.
    Prepared(Result<(), String>),
}

pub struct Updater {
    pub files: Files,
    sender: Sender<News>,
    pub news: Receiver<News>,
    repaint: Arc<dyn Fn() + Send + Sync>,
    cancel: Arc<AtomicBool>,
    /// The user asked for the check that is going on, and wants to hear how it went.
    pub asked: bool,
    busy: bool,
}

impl Updater {
    pub fn new(exe: PathBuf, repaint: impl Fn() + Send + Sync + 'static) -> Self {
        let (sender, news) = mpsc::channel();
        Self {
            files: Files::new(exe),
            sender,
            news,
            repaint: Arc::new(repaint),
            cancel: Arc::default(),
            asked: false,
            busy: false,
        }
    }

    pub fn check(&mut self, asked: bool) {
        self.asked |= asked;
        self.work(|_, _| News::Checked(update::check()));
    }

    pub fn get(&mut self, release: Release) {
        let files = self.files.clone();
        self.work(move |cancel, tell| {
            let mut shown = 0.0;
            let exe = update::download(&release, |part| {
                // Not for every few bytes.
                if part - shown > 0.01 {
                    shown = part;
                    tell(News::Loading(part));
                }
                !cancel.load(SeqCst)
            });
            News::Prepared(exe.and_then(|exe| files.prepare(&exe)))
        });
    }

    pub fn cancel(&self) {
        self.cancel.store(true, SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(SeqCst)
    }

    /// After `Checked` and `Prepared`.
    pub fn done(&mut self) {
        self.busy = false;
    }

    fn work(&mut self, job: impl FnOnce(&AtomicBool, &dyn Fn(News)) -> News + Send + 'static) {
        if self.busy {
            return;
        }
        self.busy = true;
        self.cancel = Arc::default();
        let (cancel, sender, repaint) =
            (self.cancel.clone(), self.sender.clone(), self.repaint.clone());
        thread::spawn(move || {
            let tell = |news| {
                let _ = sender.send(news);
                repaint();
            };
            let news = job(&cancel, &tell);
            if let News::Checked(Err(error)) | News::Prepared(Err(error)) = &news {
                log::write(error);
            }
            tell(news);
        });
    }
}

/// In seconds since 1970.
pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs())
}

/// Once a day. Also if the clock was wrong before.
pub fn is_due(last: u64, now: u64) -> bool {
    now < last || now - last >= DAY
}

/// What the window shows, from what it showed before.
pub fn found(
    result: Result<Option<Release>, String>,
    asked: bool,
) -> (Update, Option<String>, Option<String>) {
    match result {
        Ok(Some(release)) => (Update::Found(release), None, None),
        Ok(None) if asked => (Update::None, Some("You have the newest version.".into()), None),
        Err(error) if asked => (Update::None, None, Some(error)),
        Ok(None) | Err(_) => (Update::None, None, None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_once_a_day() {
        assert!(is_due(0, 1_800_000_000));
        assert!(!is_due(1_800_000_000, 1_800_000_000 + DAY - 1));
        assert!(is_due(1_800_000_000, 1_800_000_000 + DAY));
        assert!(is_due(1_900_000_000, 1_800_000_000), "the clock was wrong");
    }
}
