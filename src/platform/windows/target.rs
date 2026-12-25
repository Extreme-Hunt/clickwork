//! What a press would land on.

use super::send;
use crate::{
    model::{Kind, Step},
    platform::Blocked,
};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE, HWND, POINT, RECT},
    Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL, MONITORINFO,
        MonitorFromPoint, MonitorFromRect,
    },
    Security::{
        GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL,
        TOKEN_QUERY, TokenIntegrityLevel,
    },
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
    own_rights: u32,
    /// For the window in front, and for the one that is clicked.
    last: [Option<(u32, bool)>; 2],
}

impl Default for Target {
    fn default() -> Self {
        let own = unsafe { GetCurrentProcessId() };
        Self { own, own_rights: rights(own).unwrap_or(NORMAL), last: [None; 2] }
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
                let admin = outranks(rights(process), self.own_rights);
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

/// The rights of a program that wasn't started as administrator, and of one that was.
const NORMAL: u32 = 0x2000;
const ADMIN: u32 = 0x3000;

/// How much a program may do. Windows keeps input away from programs that may do more than the
/// sender. Those are mostly administrator programs, but also some screen readers and keyboards.
fn rights(process: u32) -> Option<u32> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let mut token = HANDLE::default();
        let opened = OpenProcessToken(handle, TOKEN_QUERY, &mut token);
        let _ = CloseHandle(handle);
        opened.ok()?;
        // Room for the label and the identifier that it points to, which is 12 bytes. In whole
        // words, because the label has to be aligned.
        let mut label = [0_u64; 8];
        let mut length = 0;
        let result = GetTokenInformation(
            token,
            TokenIntegrityLevel,
            Some(label.as_mut_ptr().cast()),
            size_of_val(&label) as u32,
            &mut length,
        );
        let _ = CloseHandle(token);
        result.ok()?;
        let sid = (*label.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()).Label.Sid;
        let last = u32::from(*GetSidSubAuthorityCount(sid)).checked_sub(1)?;
        Some(*GetSidSubAuthority(sid, last))
    }
}

/// Whether a program may do more than we may. One that doesn't say so does, unless we are the
/// administrator: then it can be a normal program of another account.
fn outranks(theirs: Option<u32>, own: u32) -> bool {
    theirs.map_or(own < ADMIN, |theirs| theirs > own)
}

/// Whether Clickwork itself runs as administrator.
pub fn is_admin() -> bool {
    rights(std::process::id()).is_some_and(|rights| rights >= ADMIN)
}

/// The part of the screen that the taskbar leaves free, of the screen with most of this area. Both are
/// left, top, right and bottom, in pixels.
pub fn free_area((left, top, right, bottom): (i32, i32, i32, i32)) -> Option<(i32, i32, i32, i32)> {
    let area = RECT { left, top, right, bottom };
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(MonitorFromRect(&area, MONITOR_DEFAULTTONEAREST), &mut info) }
        .ok()
        .ok()?;
    let free = info.rcWork;
    Some((free.left, free.top, free.right, free.bottom))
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
    fn rights_are_compared() {
        assert!(rights(std::process::id()).is_some_and(|rights| rights >= NORMAL));
        assert!(outranks(Some(ADMIN), NORMAL) && outranks(None, NORMAL));
        assert!(!outranks(Some(NORMAL), NORMAL) && !outranks(Some(NORMAL), ADMIN));
        assert!(!outranks(None, ADMIN), "or no run could go on there");
    }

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
