//! Waiting with less than a millisecond of delay, and being woken early.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0},
    System::Threading::{
        CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateEventW, CreateWaitableTimerExW, INFINITE,
        SetEvent, SetWaitableTimer, TIMER_ALL_ACCESS, WaitForMultipleObjects, WaitForSingleObject,
    },
};
use windows::core::{PCWSTR, Result};

/// Timers only go off every half a millisecond, so they can be this much late.
const TICK: Duration = Duration::from_micros(600);
/// Waits below this end exactly in time. That keeps the processor busy for at most a `TICK`.
const SHORT: Duration = Duration::from_millis(3);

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

    /// Returns after this time, at most about half a millisecond late, or as soon as the alarm
    /// rings. Short waits are exact, because there half a millisecond is a large part.
    pub fn wait(&self, time: Duration) {
        if time >= SHORT {
            self.rest(time);
            return;
        }
        let end = Instant::now() + time;
        if let Some(most) = time.checked_sub(TICK)
            && self.rest(most)
        {
            return;
        }
        while Instant::now() < end {
            std::hint::spin_loop();
        }
    }

    /// Leaves the processor to others meanwhile. Returns whether the alarm rang.
    fn rest(&self, time: Duration) -> bool {
        let due = -(time.as_nanos().div_ceil(100).min(i64::MAX as u128) as i64);
        unsafe {
            if SetWaitableTimer(self.timer.0, &due, 0, None, None, false).is_ok() {
                WaitForMultipleObjects(&[self.alarm.0.0, self.timer.0], false, INFINITE)
                    == WAIT_OBJECT_0
            } else {
                WaitForSingleObject(self.alarm.0.0, time.as_millis().clamp(1, 1000) as u32)
                    == WAIT_OBJECT_0
            }
        }
    }

    pub fn wait_for_alarm(&self) {
        unsafe { WaitForSingleObject(self.alarm.0.0, INFINITE) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_waits_are_exact() {
        let clock = Clock::new().unwrap();
        for micros in [200, 500, 1000, 2000] {
            let time = Duration::from_micros(micros);
            let mut took: Vec<_> = (0..51)
                .map(|_| {
                    let start = Instant::now();
                    clock.wait(time);
                    start.elapsed()
                })
                .collect();
            took.sort();
            assert!(took[0] >= time, "{time:?} took {:?}", took[0]);
            // The middle one, as another program can always come in between.
            assert!(took[25] < time + Duration::from_micros(200), "{time:?} took {:?}", took[25]);
        }
    }

    #[test]
    fn the_alarm_ends_a_wait() {
        let clock = Clock::new().unwrap();
        for time in [Duration::from_secs(5), Duration::from_micros(2900)] {
            clock.alarm().ring();
            let start = Instant::now();
            clock.wait(time);
            assert!(start.elapsed() < Duration::from_millis(1).max(time / 2), "{time:?}");
        }
    }
}
