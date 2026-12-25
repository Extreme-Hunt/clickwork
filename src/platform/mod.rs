//! Everything that differs from one operating system to the next.

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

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
