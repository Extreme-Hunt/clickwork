//! Sends clicks and keys. Everything carries `TAG`, so that Clickwork recognizes its own input.

use super::{NUM_LOCK, PAUSE, key_is_down, virtual_key};
use crate::{
    model::{Button, Input, Key},
    platform::Raw,
};
use windows::Win32::{
    Foundation::POINT,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

/// "CLWK".
pub const TAG: usize = 0x434C_574B;

/// Sends everything at once, in order. Returns false if Windows took nothing.
pub fn send(events: &[Raw]) -> bool {
    let inputs: Vec<INPUT> = events
        .iter()
        .map(|event| match *event {
            Raw::Move(x, y) => move_to(x, y),
            Raw::Press(Input::Button(button)) => mouse(button, true),
            Raw::Release(Input::Button(button)) => mouse(button, false),
            Raw::Press(Input::Key(key)) => keyboard(key, true),
            Raw::Release(Input::Key(key)) => keyboard(key, false),
        })
        .collect();
    inputs.is_empty() || unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) } != 0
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
    fn every_pixel_survives_the_conversion() {
        for size in [800, 1366, 1920, 2560, 3840, 5760, 7680] {
            for position in 0..size {
                let back = i64::from(absolute(position, size)) * i64::from(size) / 65536;
                assert_eq!(back, i64::from(position), "{position} of {size}");
            }
        }
    }
}
