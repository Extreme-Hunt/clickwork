//! Runs a setup on a thread of its own. That thread is the only one that sends input, and it
//! releases everything it holds however the run ends.

use crate::{
    engine::{Command, Engine, Next, Progress},
    log,
    model::{Edge, Input, Setup, Step},
    platform::{Blocked, Desktop, System},
    sender::Sender,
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
    /// By the user.
    Paused,
    /// Until this is out of the way.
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

#[derive(Clone, Debug)]
pub struct Status {
    pub state: State,
    pub progress: Progress,
    /// How the last run ended. `None` before the first one, and during a run.
    pub end: Option<End>,
}

impl Default for Status {
    fn default() -> Self {
        Self { state: State::Idle, progress: Progress::default(), end: None }
    }
}

#[derive(Default)]
struct Order {
    start: Option<(Setup, Duration)>,
    active: bool,
    /// What the hotkey starts.
    armed: Option<Setup>,
    /// What the user pressed and released since the run last looked.
    inputs: Vec<(Input, Edge)>,
    paused: bool,
    stop: Option<End>,
    quit: bool,
}

struct Shared {
    order: Mutex<Order>,
    stop: AtomicBool,
    status: Mutex<Status>,
    /// Ends the wait of the run.
    alarm: Box<dyn Fn() + Send + Sync>,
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

    /// What the hotkey does. It starts at once, or stops. Returns false if there is nothing to start.
    pub fn toggle(&self) -> bool {
        let mut order = lock(&self.0.order);
        if order.active {
            self.end(&mut order, End::Stopped);
        } else if let Some(setup) = order.armed.clone() {
            self.begin(&mut order, setup, Duration::ZERO);
        } else {
            return false;
        }
        true
    }

    /// What the Pause key does. There is nothing to pause during the countdown.
    pub fn toggle_pause(&self) {
        let mut order = lock(&self.0.order);
        if matches!(lock(&self.0.status).state, State::Countdown(_)) {
            return;
        }
        order.paused = !order.paused;
        self.wake();
    }

    /// Releases everything, and goes on from the same place after `pause(false)`.
    pub fn pause(&self, paused: bool) {
        lock(&self.0.order).paused = paused;
        self.wake();
    }

    /// The user pressed or released something that the run waits for.
    pub fn input(&self, input: Input, edge: Edge) {
        let mut order = lock(&self.0.order);
        if order.active {
            order.inputs.push((input, edge));
            self.wake();
        }
    }

    fn wake(&self) {
        (self.0.alarm)();
    }

    pub fn status(&self) -> Status {
        lock(&self.0.status).clone()
    }

    fn begin(&self, order: &mut Order, setup: Setup, delay: Duration) {
        if order.active || order.quit {
            return;
        }
        order.active = true;
        order.stop = None;
        order.paused = false;
        order.start = Some((setup, delay));
        // At once, so that nobody sees the end of the run before in between.
        let state =
            if delay.is_zero() { State::Running } else { State::Countdown(Instant::now() + delay) };
        *lock(&self.0.status) = Status { state, ..Status::default() };
        self.0.stop.store(false, SeqCst);
        self.wake();
    }

    fn end(&self, order: &mut Order, end: End) {
        if order.active {
            order.stop.get_or_insert(end);
            self.0.stop.store(true, SeqCst);
            self.wake();
        }
    }
}

pub struct Runner {
    controls: Controls,
    thread: Option<JoinHandle<()>>,
}

impl Runner {
    /// `folder` is where a run notes what it presses, so that it can be released after a crash.
    pub fn new(
        folder: &Path,
        changed: impl Fn() + Send + Sync + 'static,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let system = Desktop::new()?;
        let alarm = system.alarm();
        let shared = Arc::new(Shared::new(Box::new(move || alarm.ring()), Box::new(changed)));
        let mut worker = Worker::new(system, shared.clone(), folder.join("held.json"));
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
        self.controls.wake();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Shared {
    fn new(alarm: Box<dyn Fn() + Send + Sync>, changed: Box<dyn Fn() + Send + Sync>) -> Self {
        Self {
            order: Mutex::default(),
            stop: AtomicBool::new(false),
            status: Mutex::default(),
            alarm,
            changed,
        }
    }
}

struct Worker<S: System> {
    shared: Arc<Shared>,
    sender: Sender<S>,
    note: PathBuf,
    noted: bool,
    /// Windows didn't take a release, so it has to be sent again.
    unsent: bool,
    /// The last thing in the way that is in the log. Not every time, as that can be often.
    logged: Option<Blocked>,
}

impl<S: System> Worker<S> {
    /// Takes over what a run left down that was cut off, according to the note.
    fn new(system: S, shared: Arc<Shared>, note: PathBuf) -> Self {
        let mut sender = Sender::new(system);
        let left = fs::read(&note);
        if let Ok(commands) = left.as_deref().map(serde_json::from_slice::<Vec<Command>>) {
            sender.adopt(&commands.unwrap_or_default());
        }
        let mut worker =
            Self { shared, sender, note, noted: left.is_ok(), unsent: false, logged: None };
        if worker.sender.holds_anything() {
            log::write("The last run was cut off. What it held is released");
            worker.unsent = true;
        }
        worker.remove_note();
        worker
    }

    fn work(&mut self) {
        loop {
            let (start, quit) = {
                let mut order = lock(&self.shared.order);
                (order.start.take(), order.quit)
            };
            if let Some((setup, delay)) = start {
                let end = catch_unwind(AssertUnwindSafe(|| self.run(setup, delay)))
                    .unwrap_or(End::Crashed);
                self.release();
                self.remove_note();
                self.sender.system.run_ended();
                let presses = lock(&self.shared.status).progress.total;
                log::write(&format!("Run ended: {end:?}, after {presses} presses"));
                // Idle has to be visible before the next run can begin.
                self.set_state(State::Idle, Some(end));
                lock(&self.shared.order).active = false;
                (self.shared.changed)();
            } else if quit {
                return;
            } else if self.sender.holds_anything() {
                self.release();
                self.remove_note();
                self.sender.system.wait(LOOK_AGAIN);
            } else {
                self.sender.system.wait_for_alarm();
            }
        }
    }

    fn run(&mut self, setup: Setup, delay: Duration) -> End {
        let start = self.sender.system.now() + delay;
        lock(&self.shared.status).progress = Progress::default();
        self.logged = None;
        self.sender.system.run_started(setup.watched());
        let (order, beside) = (setup.order.len(), setup.beside.len());
        log::write(&format!("Run started: {order} steps in order, {beside} at the same time"));
        if !delay.is_zero() {
            self.set_state(State::Countdown(start), None);
            loop {
                let left = start.saturating_duration_since(self.sender.system.now());
                if left.is_zero() {
                    break;
                }
                if let Some(end) = self.stopped() {
                    return end;
                }
                self.sender.system.wait(left);
            }
        }
        let shared = setup.steps().filter(|(step, beside)| step.follows_its_own_input(*beside));
        self.sender.share(shared.map(|(step, _)| step.input()).collect());
        let left = self.sender.releases();
        self.write_note(&[left, releases(&setup)].concat());
        // A trigger only counts from the first press on.
        lock(&self.shared.order).inputs.clear();

        let mut engine = Engine::new(setup);
        // The step that something is in the way of.
        let mut waiting: Option<Step> = None;
        let mut deaf = false;
        loop {
            if let Some(end) = self.stopped() {
                engine.stop();
                return end;
            }
            let paused = {
                let mut order = lock(&self.shared.order);
                for (input, edge) in order.inputs.drain(..) {
                    engine.input(input, edge);
                }
                order.paused
            };
            let now = self.since(start);
            if self.unsent {
                self.unsent = false;
                let held: Vec<Input> = engine.holding().flat_map(Step::inputs).collect();
                self.send_releases(&self.sender.releases_except(&held));
            }
            if paused {
                engine.pause(now);
                self.release();
                self.set_state(State::Paused, None);
                self.rest(LOOK_AGAIN);
                continue;
            }
            // A long press can get in someone's way while it lasts.
            let long = |step: &&Step| step.holds() || step.press_length() >= LONG_PRESS;
            let held: Vec<Step> = engine.holding().filter(long).cloned().collect();
            let blocked = match &waiting {
                Some(step) => self.blocked(step),
                None => held.iter().find_map(|step| {
                    let blocked = self.blocked(step)?;
                    waiting = Some(step.clone());
                    Some(blocked)
                }),
            };
            if let Some(blocked) = blocked {
                engine.pause(now);
                // Windows tells us nothing about the user's keys meanwhile.
                deaf |= matches!(blocked, Blocked::Admin | Blocked::Refused);
                self.release();
                self.set_progress(engine.progress());
                self.wait_out(blocked);
                continue;
            }
            waiting = None;
            // Does nothing unless something was paused or lost.
            if held.iter().any(|step| step.holds() && self.sender.lost(step)) {
                engine.pause(now);
            }
            if std::mem::take(&mut deaf) {
                for input in self.sender.system.missed_releases() {
                    engine.input(input, Edge::Release);
                }
            }
            if engine.is_paused() {
                self.release();
                engine.resume(now);
            }
            self.set_state(State::Running, None);

            let next = engine.next(now, &mut |step| {
                let free = self.blocked(step).is_none();
                if !free {
                    waiting = Some(step.clone());
                }
                free
            });
            match next {
                Next::Send(commands) => {
                    let press =
                        |c: &Command| matches!(c, Command::MouseDown(_) | Command::KeyDown(_));
                    if !commands.iter().any(press) {
                        self.send_releases(&commands);
                    } else if !self.sender.send(&commands) {
                        engine.refuse(now);
                        self.release();
                        self.wait_out(Blocked::Refused);
                    }
                }
                Next::Refused => continue,
                Next::WaitUntil(time) => {
                    let look = !held.is_empty() || self.unsent;
                    let time = if look { time.min(now + LOOK_AGAIN) } else { time };
                    self.set_progress(engine.progress());
                    self.sender.system.wait(time.saturating_sub(self.since(start)));
                }
                Next::WaitForUser => {
                    self.set_progress(engine.progress());
                    let look = !held.is_empty() || self.unsent;
                    self.rest(if look { LOOK_AGAIN } else { Duration::MAX });
                }
                Next::Done => {
                    self.set_progress(engine.progress());
                    return End::Finished;
                }
            }
        }
    }

    /// What is in the way of a press by this step.
    fn blocked(&mut self, step: &Step) -> Option<Blocked> {
        let in_use = |sender: &Sender<S>| sender.in_use(step).then_some(Blocked::InUse);
        self.sender.system.blocked(step).or_else(|| in_use(&self.sender))
    }

    /// Says what is in the way, and gives it a moment.
    fn wait_out(&mut self, blocked: Blocked) {
        if self.logged != Some(blocked) {
            self.logged = Some(blocked);
            log::write(&format!("Run waits: {blocked:?}"));
        }
        self.set_state(State::Waiting(blocked), None);
        self.sender.system.wait(LOOK_AGAIN);
    }

    fn since(&self, start: Instant) -> Duration {
        self.sender.system.now().saturating_duration_since(start)
    }

    /// Waits for the user, or for a release that Windows didn't take yet.
    fn rest(&mut self, longest: Duration) {
        if self.sender.holds_anything() && longest < Duration::MAX {
            self.sender.system.wait(longest);
        } else {
            self.sender.system.wait_for_alarm();
        }
    }

    fn set_progress(&self, progress: Progress) {
        lock(&self.shared.status).progress = progress;
    }

    fn stopped(&self) -> Option<End> {
        self.shared.stop.load(SeqCst).then(|| lock(&self.shared.order).stop.unwrap_or(End::Stopped))
    }

    /// Releases everything that is still down.
    fn release(&mut self) {
        self.unsent = false;
        if self.sender.holds_anything() {
            self.send_releases(&self.sender.releases());
        }
    }

    /// Releases these, or leaves them for later if Windows doesn't take them now. Windows doesn't
    /// report input that an administrator window ignored, so that has to be checked first.
    fn send_releases(&mut self, commands: &[Command]) {
        let button = commands.iter().any(|c| matches!(c, Command::MouseUp(_)));
        let sender = &mut self.sender;
        let mouse = button.then(|| sender.spot().or_else(|| sender.system.cursor())).flatten();
        // One that works says nothing about one before it that didn't.
        self.unsent |= sender.system.ignores(mouse) || !sender.send(commands);
    }

    fn remove_note(&mut self) {
        if self.noted && !self.sender.holds_anything() {
            let _ = fs::remove_file(&self.note);
            self.noted = false;
        }
    }

    /// Writes down what to release at the next start, in case Clickwork is killed now.
    fn write_note(&mut self, releases: &[Command]) {
        let bytes = serde_json::to_vec(releases).unwrap_or_default();
        let written = fs::write(&self.note, bytes);
        self.noted = written.is_ok();
        if let Err(error) = written {
            log::write(&format!("What the run holds can't be noted: {error}"));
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
    let steps = setup.steps().map(|(step, _)| step);
    steps.flat_map(|step| step.inputs().into_iter().rev().map(Command::release)).collect()
}

#[cfg(test)]
mod tests;
