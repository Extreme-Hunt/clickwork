//! What a press would land on.

use super::send;
use crate::{
    model::{Kind, Step},
    platform::Blocked,
};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE, HWND, POINT},
    Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromPoint},
    Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
    System::StationsAndDesktops::{
        CloseDesktop, DESKTOP_CONTROL_FLAGS, DESKTOP_READOBJECTS, OpenInputDesktop,
    },
    System::Threading::{
        GetCurrentProcessId, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
    },
    UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId, WindowFromPoint},
};

/// Remembers the last programs it looked at, because looking them up for every click is slow.
pub struct Target {
    own: u32,
    own_admin: bool,
    /// For the window in front, and for the one that is clicked.
    last: [Option<(u32, bool)>; 2],
}

impl Default for Target {
    fn default() -> Self {
        let own = unsafe { GetCurrentProcessId() };
        Self { own, own_admin: is_admin(own), last: [None; 2] }
    }
}

impl Target {
    /// What is in the way of a press by this step, at this moment.
    pub fn blocked(&mut self, step: &Step) -> Option<Blocked> {
        match (step.kind, step.place()) {
            (Kind::Mouse, Some(spot)) if !on_screen(spot) => Some(Blocked::NoScreen),
            (Kind::Mouse, spot) => self.check(spot.or_else(send::cursor)),
            _ => self.check(None),
        }
    }

    /// Whether Windows would ignore a release now. `mouse` is where a button is released, if any.
    pub fn ignores(&mut self, mouse: Option<(i32, i32)>) -> bool {
        matches!(self.check(mouse), Some(Blocked::Admin | Blocked::Refused))
    }

    /// Looks at the window in front, and at the one at `mouse`.
    fn check(&mut self, mouse: Option<(i32, i32)>) -> Option<Blocked> {
        if !input_allowed() {
            return Some(Blocked::Refused);
        }
        let front = unsafe { GetForegroundWindow() };
        let under = mouse.map_or(front, |(x, y)| unsafe { WindowFromPoint(POINT { x, y }) });
        let front = self.program(0, front);
        let blocked = verdict(front, self.program(1, under));
        let keys = mouse.is_none() && blocked == Some(Blocked::OwnWindow);
        if keys { Some(Blocked::OwnFocus) } else { blocked }
    }

    fn program(&mut self, place: usize, window: HWND) -> Option<Program> {
        let process = process_of(window)?;
        if process == self.own {
            return Some(Program::Own);
        }
        let admin = match self.last[place] {
            Some((last, admin)) if last == process => admin,
            _ => {
                let admin = !self.own_admin && is_admin(process);
                self.last[place] = Some((process, admin));
                admin
            }
        };
        Some(if admin { Program::Admin } else { Program::Normal })
    }
}

/// Not on the lock screen, nor while Windows asks for permission.
fn input_allowed() -> bool {
    unsafe {
        match OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS) {
            Ok(desktop) => {
                let _ = CloseDesktop(desktop);
                true
            }
            Err(_) => false,
        }
    }
}

pub fn on_screen((x, y): (i32, i32)) -> bool {
    !unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONULL) }.is_invalid()
}

pub fn process_of(window: HWND) -> Option<u32> {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    (process != 0).then_some(process)
}

/// A program that refuses to say so is one with more rights than ours.
fn is_admin(process: u32) -> bool {
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process) else {
            return true;
        };
        let mut token = HANDLE::default();
        let opened = OpenProcessToken(handle, TOKEN_QUERY, &mut token);
        let _ = CloseHandle(handle);
        if opened.is_err() {
            return true;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut length = 0;
        let result = GetTokenInformation(
            token,
            TokenElevation,
            Some((&raw mut elevation).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut length,
        );
        let _ = CloseHandle(token);
        result.is_err() || elevation.TokenIsElevated != 0
    }
}

/// `front` and `under` are the program in front and the one that the press would reach.
fn verdict(front: Option<Program>, under: Option<Program>) -> Option<Blocked> {
    // Windows keeps the hotkey from us there, so a run could not be stopped.
    if front == Some(Program::Admin) {
        return Some(Blocked::Admin);
    }
    match under? {
        Program::Own => Some(Blocked::OwnWindow),
        Program::Admin => Some(Blocked::Admin),
        Program::Normal => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Program {
    Own,
    Admin,
    Normal,
}

#[cfg(test)]
mod tests {
    use super::{Program::*, *};

    #[test]
    fn nothing_is_sent_while_the_hotkey_cannot_be_heard() {
        for under in [Some(Own), Some(Normal), Some(Admin), None] {
            assert_eq!(verdict(Some(Admin), under), Some(Blocked::Admin), "{under:?}");
        }
        assert_eq!(verdict(Some(Normal), Some(Admin)), Some(Blocked::Admin));
        assert_eq!(verdict(Some(Normal), Some(Own)), Some(Blocked::OwnWindow));
        assert_eq!(verdict(Some(Own), Some(Normal)), None);
        assert_eq!(verdict(None, None), None);
    }
}
