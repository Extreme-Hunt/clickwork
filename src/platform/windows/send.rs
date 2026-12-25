//! Sends clicks and keys. Everything carries `TAG`, so that Clickwork recognizes its own input.

use super::{NUM_LOCK, PAUSE, key_is_down, listen, virtual_key};
use crate::{
    engine::{Command, releases_of},
    model::{Button, Input, Key, Step},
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
    /// Keys and buttons to press and release although the user holds them.
    shared: Vec<Input>,
}

impl Sender {
    /// Steps that go on while the user holds a key may press that key as well.
    pub fn share(&mut self, inputs: Vec<Input>) {
        self.shared = inputs;
    }

    /// Sends everything at once, in order. Returns false if Windows took nothing.
    ///
    /// A key or button that the user holds is left alone: it isn't pressed, and never released.
    /// Except those of `share`.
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
                    let shared = self.shared.contains(&Input::Button(button));
                    let in_use = is_down(button_key(button));
                    if in_use && shared {
                        inputs.push(mouse(button, false));
                    }
                    if !in_use || shared {
                        inputs.extend(visit.map(|v| move_to(v.spot.0, v.spot.1)));
                        inputs.push(mouse(button, true));
                        down.push(*command);
                    }
                }
                Command::KeyDown(key) => {
                    let shared = self.shared.contains(&Input::Key(key));
                    if shared && key_is_down(key) {
                        inputs.push(keyboard(key, false));
                    }
                    if shared || !listen::user_holds(key) {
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
                    let shared = self.shared.contains(&Input::Key(key));
                    if take(&mut down, Command::KeyDown(key))
                        && (shared || !listen::pressed_by_user(key))
                    {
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

    /// Whether the user is holding what this step presses.
    pub fn in_use(&self, step: &Step) -> bool {
        let input = step.input();
        if self.shared.contains(&input) || self.down.contains(&Command::press(input)) {
            return false;
        }
        match input {
            Input::Button(button) => is_down(button_key(button)),
            Input::Key(key) => listen::user_holds(key),
        }
    }

    /// Whether what this step holds was let go by a tap of the user.
    pub fn lost(&self, step: &Step) -> bool {
        step.inputs()
            .into_iter()
            .any(|input| self.down.contains(&Command::press(input)) && !input_is_down(input))
    }

    /// The fixed spot that is being clicked now.
    pub fn spot(&self) -> Option<(i32, i32)> {
        self.visit.map(|visit| visit.spot)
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

    /// The same without what `keep` holds, and without moving the cursor away from it.
    pub fn releases_except(&self, keep: &[Input]) -> Vec<Command> {
        let mut releases = self.releases();
        releases.retain(|command| match command {
            Command::MoveBack => !keep.iter().any(|input| matches!(input, Input::Button(_))),
            _ => !keep.iter().any(|input| Command::release(*input) == *command),
        });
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

pub fn input_is_down(input: Input) -> bool {
    match input {
        Input::Button(button) => is_down(button_key(button)),
        Input::Key(key) => key_is_down(key),
    }
}

fn button_key(button: Button) -> u16 {
    match physical(button) {
        Button::Left => VK_LBUTTON.0,
        Button::Middle => VK_MBUTTON.0,
        Button::Right => VK_RBUTTON.0,
        Button::Back => VK_XBUTTON1.0,
        Button::Forward => VK_XBUTTON2.0,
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
        (Button::Back | Button::Forward, true) => MOUSEEVENTF_XDOWN,
        (Button::Back | Button::Forward, false) => MOUSEEVENTF_XUP,
    };
    let side = match button {
        Button::Back => XBUTTON1,
        Button::Forward => XBUTTON2,
        _ => 0,
    };
    mouse_input(0, 0, flags, side.into())
}

fn move_to(x: i32, y: i32) -> INPUT {
    let screens = |start, size| unsafe { (GetSystemMetrics(start), GetSystemMetrics(size)) };
    let (left, width) = screens(SM_XVIRTUALSCREEN, SM_CXVIRTUALSCREEN);
    let (top, height) = screens(SM_YVIRTUALSCREEN, SM_CYVIRTUALSCREEN);
    mouse_input(
        absolute(x - left, width),
        absolute(y - top, height),
        MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        0,
    )
}

/// Windows divides the screens into 65536 steps and rounds down, so this rounds up.
fn absolute(position: i32, size: i32) -> i32 {
    let size = i64::from(size.max(1));
    ((i64::from(position) * 65536 + size - 1).div_euclid(size)) as i32
}

fn mouse_input(dx: i32, dy: i32, flags: MOUSE_EVENT_FLAGS, data: u32) -> INPUT {
    let mi = MOUSEINPUT {
        dx,
        dy,
        mouseData: data,
        dwFlags: flags,
        dwExtraInfo: TAG,
        ..Default::default()
    };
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
    fn a_release_that_was_refused_is_told_from_what_is_still_held() {
        let (a, b) = (Key::new(0x1E), Key::new(0x30));
        let mut sender = Sender::default();
        sender.down = vec![Command::KeyDown(a), Command::KeyDown(b)];
        assert_eq!(
            sender.releases_except(&[]),
            [Command::KeyUp(b), Command::KeyUp(a), Command::MoveBack]
        );
        assert_eq!(
            sender.releases_except(&[Input::Key(a), Input::Button(Button::Left)]),
            [Command::KeyUp(b)]
        );
        // Nothing was really pressed, so nothing has to be released.
        sender.down.clear();
    }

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
