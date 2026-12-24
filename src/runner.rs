//! Runs a setup on a thread of its own. That thread is the only one that sends input, and it
//! releases everything it holds however the run ends.

use crate::{
    engine::{Command, Engine, Next},
    model::{Action, Device, Setup},
    platform::{Alarm, Blocked, Clock, Sender, Target, set_running},
};
use std::{
    fs,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering::SeqCst},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// How often to look again while something is in the way.
const LOOK_AGAIN: Duration = Duration::from_millis(50);
/// Presses from this length on are watched while they last.
const LONG_PRESS: Duration = Duration::from_millis(500);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Idle,
    /// Starts at this time.
    Countdown(Instant),
    Running,
    Waiting(Blocked),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Stopped,
    Finished,
    /// Windows was locked, went to sleep or shut down.
    Left,
    Crashed,
}

#[derive(Clone, Copy, Debug)]
pub struct Status {
    pub state: State,
    pub count: u64,
    /// How the last run ended. `None` before the first one, and during a run.
    pub end: Option<End>,
}

#[derive(Default)]
struct Order {
    start: Option<(Setup, Duration)>,
    active: bool,
    /// What the hotkey starts.
    armed: Option<Setup>,
    stop: Option<End>,
    quit: bool,
}

struct Shared {
    order: Mutex<Order>,
    stop: AtomicBool,
    status: Mutex<Status>,
    alarm: Alarm,
    /// Called when the state changes.
    changed: Box<dyn Fn() + Send + Sync>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The controls. They can be used from any thread and never wait for the run.
#[derive(Clone)]
pub struct Controls(Arc<Shared>);

impl Controls {
    /// What the hotkey starts from now on. `None` if the setup can't run.
    pub fn arm(&self, setup: Option<Setup>) {
        lock(&self.0.order).armed = setup;
    }

    /// Does nothing during a run.
    pub fn start(&self, setup: Setup, delay: Duration) {
        self.begin(&mut lock(&self.0.order), setup, delay);
    }

    pub fn stop(&self) {
        self.end(&mut lock(&self.0.order), End::Stopped);
    }

    /// Stops because Windows is being locked, goes to sleep or shuts down.
    pub fn leave(&self) {
        self.end(&mut lock(&self.0.order), End::Left);
    }

    /// What the hotkey does. It starts at once, or stops.
    pub fn toggle(&self) {
        let mut order = lock(&self.0.order);
        if order.active {
            self.end(&mut order, End::Stopped);
        } else if let Some(setup) = order.armed.clone() {
            self.begin(&mut order, setup, Duration::ZERO);
        }
    }

    pub fn status(&self) -> Status {
        *lock(&self.0.status)
    }

    fn begin(&self, order: &mut Order, setup: Setup, delay: Duration) {
        if order.active || order.quit {
            return;
        }
        order.active = true;
        order.stop = None;
        order.start = Some((setup, delay));
        self.0.stop.store(false, SeqCst);
        self.0.alarm.ring();
    }

    fn end(&self, order: &mut Order, end: End) {
        if order.active {
            order.stop.get_or_insert(end);
            self.0.stop.store(true, SeqCst);
            self.0.alarm.ring();
        }
    }
}

pub struct Runner {
    controls: Controls,
    thread: Option<JoinHandle<()>>,
}

impl Runner {
    /// `folder` is where a long press is noted, so that it can be released after a crash.
    pub fn new(
        folder: &Path,
        changed: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let note = folder.join("held.json");
        if let Ok(bytes) = fs::read(&note) {
            if let Ok(commands) = serde_json::from_slice::<Vec<Command>>(&bytes) {
                Sender::release_leftovers(&commands);
            }
            let _ = fs::remove_file(&note);
        }
        let clock = Clock::new()?;
        let shared = Arc::new(Shared {
            order: Mutex::default(),
            stop: AtomicBool::new(false),
            status: Mutex::new(Status { state: State::Idle, count: 0, end: None }),
            alarm: clock.alarm(),
            changed: Box::new(changed),
        });
        let mut worker = Worker {
            shared: shared.clone(),
            clock,
            sender: Sender::default(),
            target: Target::default(),
            note,
            noted: false,
        };
        let thread =
            std::thread::Builder::new().name("runner".into()).spawn(move || worker.work())?;
        Ok(Self { controls: Controls(shared), thread: Some(thread) })
    }

    pub fn controls(&self) -> Controls {
        self.controls.clone()
    }
}

impl Drop for Runner {
    fn drop(&mut self) {
        {
            let mut order = lock(&self.controls.0.order);
            self.controls.end(&mut order, End::Stopped);
            order.quit = true;
        }
        self.controls.0.alarm.ring();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct Worker {
    shared: Arc<Shared>,
    clock: Clock,
    sender: Sender,
    target: Target,
    note: PathBuf,
    noted: bool,
}

impl Worker {
    fn work(&mut self) {
        let mut last_setup = Setup::default();
        loop {
            let (start, quit) = {
                let mut order = lock(&self.shared.order);
                (order.start.take(), order.quit)
            };
            if let Some((setup, delay)) = start {
                last_setup = setup.clone();
                let end = catch_unwind(AssertUnwindSafe(|| self.run(setup, delay)))
                    .unwrap_or(End::Crashed);
                self.release(&last_setup);
                self.remove_note();
                set_running(false);
                // Idle has to be visible before the next run can begin.
                self.set_state(State::Idle, Some(end));
                lock(&self.shared.order).active = false;
                (self.shared.changed)();
            } else if quit {
                return;
            } else if self.sender.holds_anything() {
                self.release(&last_setup);
                self.remove_note();
                self.clock.wait(LOOK_AGAIN);
            } else {
                self.clock.wait_for_alarm();
            }
        }
    }

    fn run(&mut self, setup: Setup, delay: Duration) -> End {
        let start = Instant::now() + delay;
        lock(&self.shared.status).count = 0;
        set_running(true);
        if !delay.is_zero() {
            self.set_state(State::Countdown(start), None);
            while let Some(left) = start.checked_duration_since(Instant::now()) {
                if let Some(end) = self.stopped() {
                    return end;
                }
                self.clock.wait(left);
            }
        }
        self.write_note(&releases(&setup));
        self.set_state(State::Running, None);

        let hold = setup.action == Action::Hold;
        let long = hold || setup.press_length() >= LONG_PRESS;
        let mut engine = Engine::new(setup.clone());
        let mut waiting = false;
        loop {
            if let Some(end) = self.stopped() {
                engine.stop();
                return end;
            }
            let now = start.elapsed();
            let watching = long && self.sender.holds_anything();
            if waiting || watching || engine.press_is_due(now) {
                let in_use = || self.sender.in_use(&setup).then_some(Blocked::InUse);
                if let Some(blocked) = self.target.blocked(&setup).or_else(in_use) {
                    if !waiting {
                        waiting = true;
                        engine.pause(now);
                    }
                    self.release(&setup);
                    self.set_state(State::Waiting(blocked), None);
                    self.clock.wait(LOOK_AGAIN);
                    continue;
                }
                let lost = hold && !waiting && self.sender.lost();
                if lost {
                    engine.pause(now);
                }
                if waiting || lost {
                    waiting = false;
                    self.release(&setup);
                    engine.resume(now);
                    self.set_state(State::Running, None);
                }
            }
            match engine.next(now) {
                Next::Send(commands) => {
                    let presses = commands
                        .iter()
                        .any(|c| matches!(c, Command::MouseDown(_) | Command::KeyDown(_)));
                    if !presses {
                        self.send_releases(&setup, &commands);
                        continue;
                    }
                    if self.sender.send(&commands) {
                        lock(&self.shared.status).count = engine.count();
                    } else {
                        waiting = true;
                        engine.pause(now);
                    }
                }
                Next::WaitUntil(time) => {
                    let time = if watching { time.min(now + LOOK_AGAIN) } else { time };
                    self.clock.wait(time.saturating_sub(start.elapsed()));
                }
                Next::WaitForStop => self.clock.wait(LOOK_AGAIN),
                Next::Done => return End::Finished,
            }
        }
    }

    fn stopped(&self) -> Option<End> {
        self.shared.stop.load(SeqCst).then(|| lock(&self.shared.order).stop.unwrap_or(End::Stopped))
    }

    /// Releases everything that is still down.
    fn release(&mut self, setup: &Setup) {
        if self.sender.holds_anything() {
            self.send_releases(setup, &self.sender.releases());
        }
    }

    /// Releases these, or leaves them for later if Windows doesn't take them now. Windows doesn't
    /// report input that an administrator window ignored, so that has to be checked first.
    fn send_releases(&mut self, setup: &Setup, commands: &[Command]) {
        let ignored = matches!(self.target.blocked(setup), Some(Blocked::Admin | Blocked::Refused));
        if !ignored {
            self.sender.send(commands);
        }
    }

    fn remove_note(&mut self) {
        if self.noted && !self.sender.holds_anything() {
            let _ = fs::remove_file(&self.note);
            self.noted = false;
        }
    }

    /// Writes down what to release at the next start, in case Clickwork is killed now.
    fn write_note(&mut self, releases: &[Command]) {
        if let Ok(bytes) = serde_json::to_vec(releases) {
            self.noted = fs::write(&self.note, bytes).is_ok();
        }
    }

    fn set_state(&self, state: State, end: Option<End>) {
        let mut status = lock(&self.shared.status);
        if status.state != state || status.end != end {
            status.state = state;
            status.end = end;
            drop(status);
            (self.shared.changed)();
        }
    }
}

/// Everything that a run of this setup can leave down.
fn releases(setup: &Setup) -> Vec<Command> {
    match setup.device {
        Device::Mouse => vec![Command::MouseUp(setup.button)],
        Device::Key => setup.combo.keys().into_iter().rev().map(Command::KeyUp).collect(),
    }
}
