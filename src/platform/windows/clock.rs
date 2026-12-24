//! Waiting with less than a millisecond of delay, and being woken early.

use std::{sync::Arc, time::Duration};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE},
    System::Threading::{
        CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateEventW, CreateWaitableTimerExW, INFINITE,
        SetEvent, SetWaitableTimer, TIMER_ALL_ACCESS, WaitForMultipleObjects, WaitForSingleObject,
    },
};
use windows::core::{PCWSTR, Result};

struct Handle(HANDLE);

// Events and timers may be used from any thread.
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Wakes a `Clock` from another thread.
#[derive(Clone)]
pub struct Alarm(Arc<Handle>);

impl Alarm {
    pub fn ring(&self) {
        let _ = unsafe { SetEvent(self.0.0) };
    }
}

pub struct Clock {
    alarm: Alarm,
    timer: Handle,
}

impl Clock {
    pub fn new() -> Result<Self> {
        unsafe {
            let event = Handle(CreateEventW(None, false, false, PCWSTR::null())?);
            let timer = CreateWaitableTimerExW(
                None,
                PCWSTR::null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )?;
            Ok(Self { alarm: Alarm(Arc::new(event)), timer: Handle(timer) })
        }
    }

    pub fn alarm(&self) -> Alarm {
        self.alarm.clone()
    }

    /// Returns after this time, at most about half a millisecond late, or as soon as the alarm rings.
    pub fn wait(&self, time: Duration) {
        let due = -(time.as_nanos().div_ceil(100).min(i64::MAX as u128) as i64);
        unsafe {
            if SetWaitableTimer(self.timer.0, &due, 0, None, None, false).is_ok() {
                WaitForMultipleObjects(&[self.alarm.0.0, self.timer.0], false, INFINITE);
            } else {
                WaitForSingleObject(self.alarm.0.0, time.as_millis().clamp(1, 1000) as u32);
            }
        }
    }

    pub fn wait_for_alarm(&self) {
        unsafe { WaitForSingleObject(self.alarm.0.0, INFINITE) };
    }
}
