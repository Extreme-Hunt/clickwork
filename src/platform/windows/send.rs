//! Sends clicks and keys. Everything carries `TAG`, so that Clickwork recognizes its own input.

use super::{NUM_LOCK, PAUSE, key_is_down, listen, virtual_key};
use crate::{
    engine::{Command, releases_of},
    model::{Button, Device, Key, Setup},
};
use windows::Win32::{
    Foundation::POINT,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

/// "CLWK".
pub const TAG: usize = 0x434C_574B;

/// A fixed spot, and where the cursor was before.
#[derive(Clone, Copy)]
struct Visit {
    spot: (i32, i32),
    before: (i32, i32),
}

/// Releases whatever it still holds when it is dropped, also in a panic.
#[derive(Default)]
pub struct Sender {
    visit: Option<Visit>,
    /// What is down because of us.
    down: Vec<Command>,
}

impl Sender {
    /// Sends everything at once, in order. Returns false if Windows took nothing.
    ///
    /// A key or button that the user holds is left alone: it isn't pressed, and never released.
    pub fn send(&mut self, commands: &[Command]) -> bool {
        let mut down = self.down.clone();
        let mut visit = self.visit;
        let mut inputs = vec![];
        for command in commands {
            match *command {
                Command::MoveTo(x, y) => {
                    let before = visit.map(|v| v.before).or_else(cursor).unwrap_or((x, y));
                    visit = Some(Visit { spot: (x, y), before });
                    inputs.push(move_to(x, y));
                }
                Command::MoveBack => {
                    if let Some(visit) = visit.take() {
                        inputs.push(move_to(visit.before.0, visit.before.1));
                    }
                }
                Command::MouseDown(button) => {
                    if !is_down(button_key(button)) {
                        inputs.extend(visit.map(|v| move_to(v.spot.0, v.spot.1)));
                        inputs.push(mouse(button, true));
                        down.push(*command);
                    }
                }
                Command::KeyDown(key) => {
                    if !listen::user_holds(key) {
                        inputs.push(keyboard(key, true));
                        down.push(*command);
                    }
                }
                Command::MouseUp(button) => {
                    if take(&mut down, Command::MouseDown(button)) {
                        // The user may have moved the mouse meanwhile.
                        inputs.extend(visit.map(|v| move_to(v.spot.0, v.spot.1)));
                        inputs.push(mouse(button, false));
                    }
                }
                Command::KeyUp(key) => {
                    if take(&mut down, Command::KeyDown(key)) && !listen::pressed_by_user(key) {
                        inputs.push(keyboard(key, false));
                    }
                }
            }
        }
        if !inputs.is_empty() && unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) } == 0 {
            return false;
        }
        self.down = down;
        self.visit = visit;
        true
    }

    /// Whether the user is holding what this setup presses.
    pub fn in_use(&self, setup: &Setup) -> bool {
        match setup.device {
            Device::Mouse => {
                let ours = self.down.contains(&Command::MouseDown(setup.button));
                !ours && is_down(button_key(setup.button))
            }
            Device::Key => {
                let ours = self.down.contains(&Command::KeyDown(setup.combo.key));
                !ours && listen::user_holds(setup.combo.key)
            }
        }
    }

    /// Whether something that we hold was let go by a tap of the user.
    pub fn lost(&self) -> bool {
        self.down.iter().any(|command| match *command {
            Command::MouseDown(button) => !is_down(button_key(button)),
            Command::KeyDown(key) => !key_is_down(key),
            _ => false,
        })
    }

    /// Whether something is still down because of us.
    pub fn holds_anything(&self) -> bool {
        !self.down.is_empty() || self.visit.is_some()
    }

    /// What releases everything that is down because of us.
    pub fn releases(&self) -> Vec<Command> {
        let mut releases = releases_of(&self.down);
        releases.push(Command::MoveBack);
        releases
    }

    /// Releases these if they are still down. They were left behind by a run that was cut off.
    pub fn release_leftovers(commands: &[Command]) {
        let inputs: Vec<INPUT> = commands
            .iter()
            .filter_map(|command| match *command {
                Command::MouseUp(b) if is_down(button_key(b)) => Some(mouse(b, false)),
                Command::KeyUp(k) if key_is_down(k) && !listen::pressed_by_user(k) => {
                    Some(keyboard(k, false))
                }
                _ => None,
            })
            .collect();
        if !inputs.is_empty() {
            unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
        }
    }
}

impl Drop for Sender {
    fn drop(&mut self) {
        self.send(&self.releases());
    }
}

fn take(down: &mut Vec<Command>, command: Command) -> bool {
    let at = down.iter().position(|c| *c == command);
    at.map(|at| down.remove(at)).is_some()
}

pub fn cursor() -> Option<(i32, i32)> {
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point) }.ok().map(|()| (point.x, point.y))
}

pub fn is_down(virtual_key: u16) -> bool {
    unsafe { GetAsyncKeyState(virtual_key.into()) < 0 }
}

/// Left is the main button, also for people who swapped the two in Windows.
fn physical(button: Button) -> Button {
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    match button {
        Button::Left if swapped => Button::Right,
        Button::Right if swapped => Button::Left,
        _ => button,
    }
}

fn button_key(button: Button) -> u16 {
    match physical(button) {
        Button::Left => VK_LBUTTON.0,
        Button::Middle => VK_MBUTTON.0,
        Button::Right => VK_RBUTTON.0,
    }
}

fn mouse(button: Button, down: bool) -> INPUT {
    let flags = match (physical(button), down) {
        (Button::Left, true) => MOUSEEVENTF_LEFTDOWN,
        (Button::Left, false) => MOUSEEVENTF_LEFTUP,
        (Button::Middle, true) => MOUSEEVENTF_MIDDLEDOWN,
        (Button::Middle, false) => MOUSEEVENTF_MIDDLEUP,
        (Button::Right, true) => MOUSEEVENTF_RIGHTDOWN,
        (Button::Right, false) => MOUSEEVENTF_RIGHTUP,
    };
    mouse_input(0, 0, flags)
}

fn move_to(x: i32, y: i32) -> INPUT {
    let screens = |start, size| unsafe { (GetSystemMetrics(start), GetSystemMetrics(size)) };
    let (left, width) = screens(SM_XVIRTUALSCREEN, SM_CXVIRTUALSCREEN);
    let (top, height) = screens(SM_YVIRTUALSCREEN, SM_CYVIRTUALSCREEN);
    mouse_input(
        absolute(x - left, width),
        absolute(y - top, height),
        MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
    )
}

/// Windows divides the screens into 65536 steps and rounds down, so this rounds up.
fn absolute(position: i32, size: i32) -> i32 {
    let size = i64::from(size.max(1));
    ((i64::from(position) * 65536 + size - 1).div_euclid(size)) as i32
}

fn mouse_input(dx: i32, dy: i32, flags: MOUSE_EVENT_FLAGS) -> INPUT {
    let mi = MOUSEINPUT { dx, dy, dwFlags: flags, dwExtraInfo: TAG, ..Default::default() };
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } }
}

fn keyboard(key: Key, down: bool) -> INPUT {
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if !down {
        flags |= KEYEVENTF_KEYUP;
    }
    if key.extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    let by_name = key == PAUSE || key == NUM_LOCK;
    if !by_name {
        flags |= KEYEVENTF_SCANCODE;
    }
    let ki = KEYBDINPUT {
        wVk: VIRTUAL_KEY(if by_name { virtual_key(key) } else { 0 }),
        wScan: key.scan,
        dwFlags: flags,
        dwExtraInfo: TAG,
        ..Default::default()
    };
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pixel_survives_the_conversion() {
        for size in [800, 1366, 1920, 2560, 3840, 5760, 7680] {
            for position in 0..size {
                let back = i64::from(absolute(position, size)) * i64::from(size) / 65536;
                assert_eq!(back, i64::from(position), "{position} of {size}");
            }
        }
    }
}
