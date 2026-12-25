mod clock;
mod instance;
mod listen;
mod panel;
mod send;
mod target;

pub use clock::Alarm;
pub use instance::{Instance, alert, beep, open, restart_as_admin};
pub use listen::{Event, Listener, hear_own_window};
pub use panel::Panel;
pub use send::TAG;
pub use target::{free_area, is_admin, on_screen};

use super::{Blocked, Raw, System};
use crate::model::{Input, Key, Step};
use clock::Clock;
use std::time::Duration;
use target::Target;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::{
    HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext},
    Input::KeyboardAndMouse::{
        GetKeyNameTextW, GetKeyboardLayout, MAPVK_VSC_TO_VK_EX, MapVirtualKeyExW,
    },
    WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId},
};

/// Windows, as a run sees it.
pub struct Desktop {
    clock: Clock,
    target: Target,
}

impl Desktop {
    pub fn new() -> windows::core::Result<Self> {
        Ok(Self { clock: Clock::new()?, target: Target::default() })
    }

    /// Ends its waits from another thread.
    pub fn alarm(&self) -> Alarm {
        self.clock.alarm()
    }
}

impl System for Desktop {
    fn send(&self, events: &[Raw]) -> bool {
        send::send(events)
    }

    fn is_down(&self, input: Input) -> bool {
        send::input_is_down(input)
    }

    fn pressed_by_user(&self, key: Key) -> bool {
        listen::pressed_by_user(key)
    }

    fn user_holds(&self, key: Key) -> bool {
        listen::user_holds(key)
    }

    fn cursor(&self) -> Option<(i32, i32)> {
        send::cursor()
    }

    fn blocked(&mut self, step: &Step) -> Option<Blocked> {
        self.target.blocked(step)
    }

    fn ignores(&mut self, mouse: Option<(i32, i32)>) -> bool {
        self.target.ignores(mouse)
    }

    fn run_started(&self, watched: Vec<Input>) {
        listen::run_started(watched);
    }

    fn run_ended(&self) {
        listen::run_ended();
    }

    fn missed_releases(&self) -> Vec<Input> {
        listen::missed_releases()
    }

    fn wait(&self, time: Duration) {
        self.clock.wait(time);
    }

    fn wait_for_alarm(&self) {
        self.clock.wait_for_alarm();
    }
}

/// Makes all positions real pixels, on every screen. Call it before anything else.
pub fn init() {
    // Fails if it has been set already, which is fine.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

/// The date and time here, such as 2026-12-31 23:59:59.
pub fn local_time() -> String {
    let t = unsafe { GetLocalTime() };
    let (date, time) = ((t.wYear, t.wMonth, t.wDay), (t.wHour, t.wMinute, t.wSecond));
    format!("{}-{:02}-{:02} {:02}:{:02}:{:02}", date.0, date.1, date.2, time.0, time.1, time.2)
}

/// The name of a key on the current keyboard layout.
pub fn key_name(key: Key) -> String {
    // Windows has no names for these.
    match key.scan {
        0x64..=0x6E if !key.extended => return format!("F{}", key.scan - 0x64 + 13),
        0x76 if !key.extended => return "F24".into(),
        _ => {}
    }
    let mut name = [0; 64];
    let code = i32::from(key.scan) << 16 | i32::from(key.extended) << 24;
    match unsafe { GetKeyNameTextW(code, &mut name) } {
        length if length > 0 => String::from_utf16_lossy(&name[..length as usize]),
        _ => format!("Key {}", key.scan),
    }
}

/// Windows reports Pause and Num Lock with scan codes that it doesn't accept back.
const PAUSE: Key = Key::new(0x45);
const NUM_LOCK: Key = Key { scan: 0x45, extended: true };

/// Whether a key is down, whoever pressed it.
fn key_is_down(key: Key) -> bool {
    // With Num Lock on, Windows has another code for the numpad keys.
    let digits = [0x67, 0x68, 0x69, 0, 0x64, 0x65, 0x66, 0, 0x61, 0x62, 0x63, 0x60, 0x6E];
    let digit = match key.scan {
        0x47..=0x53 if !key.extended => digits[usize::from(key.scan - 0x47)],
        _ => 0,
    };
    send::is_down(virtual_key(key)) || digit != 0 && send::is_down(digit)
}

/// Which key this is on the keyboard layout of the app in front. Windows keeps the state of a key
/// under that name, and every app can have a layout of its own.
fn virtual_key(key: Key) -> u16 {
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_NUMLOCK, VK_PAUSE};
    match key {
        PAUSE => VK_PAUSE.0,
        NUM_LOCK => VK_NUMLOCK.0,
        _ => {
            let scan = u32::from(key.scan) | if key.extended { 0xE000 } else { 0 };
            unsafe {
                let thread = GetWindowThreadProcessId(GetForegroundWindow(), None);
                MapVirtualKeyExW(scan, MAPVK_VSC_TO_VK_EX, Some(GetKeyboardLayout(thread))) as u16
            }
        }
    }
}
