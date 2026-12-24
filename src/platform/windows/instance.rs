//! One Clickwork at a time, because two would share the hotkey and the settings.

use std::{env, os::windows::ffi::OsStrExt, thread::sleep, time::Duration};
use windows::Win32::{
    Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0},
    System::Threading::{
        CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SetEvent,
        WaitForSingleObject,
    },
    UI::{
        Shell::ShellExecuteW,
        WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow, SW_SHOWNORMAL},
    },
};
use windows::core::{HSTRING, PCWSTR, Result, w};

/// Tells the new copy that the old one is about to close.
const RESTARTED: &str = "--restarted";

/// Held for as long as this copy runs.
pub struct Instance {
    _mutex: HANDLE,
    show: HANDLE,
}

impl Instance {
    /// `None` if Clickwork is open already. That window is then asked to come to the front.
    pub fn claim(name: &str) -> Option<Self> {
        let restarted = env::args().any(|argument| argument == RESTARTED);
        let mutex = HSTRING::from(format!("Local\\{name}"));
        let event = HSTRING::from(format!("Local\\{name} show"));
        for _ in 0..if restarted { 100 } else { 1 } {
            if let Ok(mutex) = first(&mutex) {
                let show = unsafe { CreateEventW(None, false, false, &event) }.ok()?;
                return Some(Self { _mutex: mutex, show });
            }
            if restarted {
                sleep(Duration::from_millis(100));
            }
        }
        unsafe {
            if let Ok(show) = OpenEventW(EVENT_MODIFY_STATE, false, &event) {
                let _ = AllowSetForegroundWindow(ASFW_ANY);
                let _ = SetEvent(show);
                let _ = CloseHandle(show);
            }
        }
        None
    }

    /// Calls this whenever another copy was started.
    pub fn on_show(&self, show: impl Fn() + Send + 'static) {
        let event = self.show.0 as usize;
        std::thread::spawn(move || {
            while unsafe { WaitForSingleObject(HANDLE(event as _), INFINITE) } == WAIT_OBJECT_0 {
                show();
            }
        });
    }
}

fn first(name: &HSTRING) -> Result<HANDLE> {
    unsafe {
        let mutex = CreateMutexW(None, false, name)?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(mutex);
            return Err(ERROR_ALREADY_EXISTS.into());
        }
        Ok(mutex)
    }
}

/// Asks Windows to start a copy as administrator. Returns false if the user said no.
/// This copy has to close afterwards.
pub fn restart_as_admin() -> bool {
    let Ok(exe) = env::current_exe() else { return false };
    let exe: Vec<u16> = exe.as_os_str().encode_wide().chain([0]).collect();
    let arguments = HSTRING::from(RESTARTED);
    let result = unsafe {
        ShellExecuteW(
            None,
            w!("runas"),
            PCWSTR(exe.as_ptr()),
            &arguments,
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // Up to 32 is an error, for historical reasons.
    result.0 as usize > 32
}
