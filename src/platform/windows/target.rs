//! What a press would land on.

use super::send;
use crate::{
    model::{Device, Setup},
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

/// Remembers the last program it looked at, because looking it up for every click is slow.
pub struct Target {
    own: u32,
    own_admin: bool,
    last: Option<(u32, bool)>,
}

impl Default for Target {
    fn default() -> Self {
        let own = unsafe { GetCurrentProcessId() };
        Self { own, own_admin: is_admin(own), last: None }
    }
}

impl Target {
    /// What is in the way of a press by this setup, at this moment.
    pub fn blocked(&mut self, setup: &Setup) -> Option<Blocked> {
        if !input_allowed() {
            return Some(Blocked::Refused);
        }
        let window = match setup.device {
            Device::Key => unsafe { GetForegroundWindow() },
            Device::Mouse if setup.fixed_spot && !on_screen(setup.spot) => {
                return Some(Blocked::NoScreen);
            }
            Device::Mouse => {
                let (x, y) = if setup.fixed_spot { setup.spot } else { send::cursor()? };
                unsafe { WindowFromPoint(POINT { x, y }) }
            }
        };
        let process = process_of(window)?;
        if process == self.own {
            Some(Blocked::OwnWindow)
        } else if !self.own_admin && self.runs_as_admin(process) {
            Some(Blocked::Admin)
        } else {
            None
        }
    }

    fn runs_as_admin(&mut self, process: u32) -> bool {
        match self.last {
            Some((last, admin)) if last == process => admin,
            _ => {
                let admin = is_admin(process);
                self.last = Some((process, admin));
                admin
            }
        }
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
