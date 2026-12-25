//! Everything that differs from one operating system to the next.

#[cfg(test)]
pub mod fake;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

use crate::model::{Input, Key, Step};
use std::time::{Duration, Instant};

/// Why a press can't be sent right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blocked {
    /// The click would land on Clickwork itself.
    OwnWindow,
    /// The keys would go to Clickwork itself, because it is in front.
    OwnFocus,
    /// It would land in a program that runs as administrator, and Clickwork doesn't.
    Admin,
    /// The fixed spot isn't on any screen.
    NoScreen,
    /// The user is holding that key or button.
    InUse,
    /// Windows takes no input now, for example while it asks for permission.
    Refused,
}

/// A single thing to send.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Raw {
    /// To this pixel.
    Move(i32, i32),
    Press(Input),
    Release(Input),
}

/// What a run needs from the operating system.
pub trait System {
    /// Sends everything at once, in order. Returns false if nothing was taken.
    fn send(&self, events: &[Raw]) -> bool;
    /// Whether it is down, whoever pressed it.
    fn is_down(&self, input: Input) -> bool;
    /// Whether the user pressed this key, and hasn't let go of it as far as we know.
    fn pressed_by_user(&self, key: Key) -> bool;
    /// The same, but also asks the system, for a release that nobody told us about.
    fn user_holds(&self, key: Key) -> bool;
    fn cursor(&self) -> Option<(i32, i32)>;

    /// What is in the way of a press by this step, at this moment.
    fn blocked(&mut self, step: &Step) -> Option<Blocked>;
    /// Whether a release would be ignored now. `mouse` is where a button is released, if any.
    fn ignores(&mut self, mouse: Option<(i32, i32)>) -> bool;

    /// A run begins, for which the user's own presses of `watched` have to be reported.
    fn run_started(&self, watched: Vec<Input>);
    fn run_ended(&self);
    /// What of that the user let go without anyone telling us.
    fn missed_releases(&self) -> Vec<Input>;

    fn now(&self) -> Instant {
        Instant::now()
    }
    /// Returns after this time, or as soon as the alarm rings.
    fn wait(&self, time: Duration);
    fn wait_for_alarm(&self);
}
