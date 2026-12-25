//! The window as a panel that stays on top without ever taking the keyboard from another app.

use windows::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{
        FindWindowW, GWL_EXSTYLE, GetForegroundWindow, GetWindowLongPtrW, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOSIZE, SetWindowLongPtrW, SetWindowPos, WS_EX_NOACTIVATE,
    },
};
use windows::core::HSTRING;

pub struct Panel(HWND);

impl Panel {
    /// A click on the window with this title doesn't bring it to the front while `keep` is called.
    pub fn open(title: &str) -> Option<Self> {
        let window = unsafe { FindWindowW(None, &HSTRING::from(title)) }.ok()?;
        Some(Self(window))
    }

    /// winit forgets the setting whenever it changes something about the window, so call this often.
    pub fn keep(&self) {
        set_passive(self.0, true);
    }

    /// Makes it a normal window again, behind the app that is in use.
    pub fn close(self) {
        set_passive(self.0, false);
        unsafe {
            let front = GetForegroundWindow();
            if front != self.0 && !front.is_invalid() {
                let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
                let _ = SetWindowPos(self.0, Some(front), 0, 0, 0, 0, flags);
            }
        }
    }
}

fn set_passive(window: HWND, passive: bool) {
    unsafe {
        let style = GetWindowLongPtrW(window, GWL_EXSTYLE);
        let bit = WS_EX_NOACTIVATE.0 as isize;
        let wanted = if passive { style | bit } else { style & !bit };
        if wanted != style {
            SetWindowLongPtrW(window, GWL_EXSTYLE, wanted);
        }
    }
}
