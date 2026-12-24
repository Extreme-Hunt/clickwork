//! Turns a setup and a clock into input commands. All times are counted from the start of the run.

use crate::model::{Action, Button, Device, Key, Setup, StopRule};
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Command {
    /// Remember where the cursor is, then move it.
    MoveTo(i32, i32),
    /// Put the cursor back where it was before `MoveTo`.
    MoveBack,
    MouseDown(Button),
    MouseUp(Button),
    KeyDown(Key),
    KeyUp(Key),
}

/// The releases that belong to these presses, last one first.
pub fn releases_of(commands: &[Command]) -> Vec<Command> {
    let release = |command: &Command| match *command {
        Command::MouseDown(button) => Some(Command::MouseUp(button)),
        Command::KeyDown(key) => Some(Command::KeyUp(key)),
        _ => None,
    };
    commands.iter().rev().filter_map(release).collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    Send(Vec<Command>),
    /// Nothing to do before this time.
    WaitUntil(Duration),
    /// Nothing to do until someone stops the run.
    WaitForStop,
    Done,
}

pub struct Engine {
    setup: Setup,
    interval: Duration,
    press: Duration,
    /// What undoes everything that is down now, in the right order.
    releases: Vec<Command>,
    moved: bool,
    /// Downs and ups done in the current press. 0 between presses.
    step: u32,
    /// When the last down or up was due, or was sent if that was a lot later.
    last: Option<Duration>,
    /// When the next press is due. Always a whole number of intervals, so that a run never drifts.
    slot: Duration,
    count: u64,
    paused: Duration,
    paused_since: Option<Duration>,
    done: bool,
}

impl Engine {
    pub fn new(setup: Setup) -> Self {
        Self {
            interval: Duration::from_millis(setup.interval_ms.max(1).into()),
            press: setup.press_length(),
            setup,
            releases: vec![],
            moved: false,
            step: 0,
            last: None,
            slot: Duration::ZERO,
            count: 0,
            paused: Duration::ZERO,
            paused_since: None,
            done: false,
        }
    }

    /// What to do at `now`. Call it again right after a `Send`, and at the time of a `WaitUntil`.
    pub fn next(&mut self, now: Duration) -> Next {
        if self.done {
            return Next::Done;
        }
        if self.paused_since.is_some() {
            return Next::WaitForStop;
        }
        let now = now.saturating_sub(self.paused);
        let end = (self.setup.stop == StopRule::Time)
            .then(|| Duration::from_millis(self.setup.time_ms.into()));
        if end.is_some_and(|end| now >= end) {
            let releases = self.stop();
            return if releases.is_empty() { Next::Done } else { Next::Send(releases) };
        }
        if self.setup.action == Action::Hold {
            return if self.releases.is_empty() {
                self.count = 1;
                Next::Send(self.down())
            } else {
                end.map_or(Next::WaitForStop, |end| Next::WaitUntil(end + self.paused))
            };
        }
        if self.step == 0
            && self.setup.stop == StopRule::Times
            && self.count >= self.setup.times.into()
        {
            self.done = true;
            return Next::Done;
        }

        let due = self.next_due();
        if now < due {
            return Next::WaitUntil(end.map_or(due, |end| end.min(due)) + self.paused);
        }
        // A timer that is a little late must not push back the rest. After a real stall the
        // schedule starts again from now, so that nothing is pressed or released too soon.
        let at = if now - due < self.press / 2 { due } else { now };
        self.last = Some(at);
        if self.step == 0 {
            self.count += 1;
            self.slot = self.slot_after(at);
        }
        self.step += 1;
        if self.step % 2 == 1 {
            return Next::Send(self.down());
        }
        let mut commands = std::mem::take(&mut self.releases);
        if self.step == 2 * self.setup.clicks_per_press() {
            commands = self.end_press(commands);
        }
        Next::Send(commands)
    }

    /// Ends the run, and says what to release.
    pub fn stop(&mut self) -> Vec<Command> {
        self.done = true;
        self.release()
    }

    /// Releases everything and stops the clock.
    pub fn pause(&mut self, now: Duration) -> Vec<Command> {
        if self.done || self.paused_since.is_some() {
            return vec![];
        }
        self.paused_since = Some(now);
        if self.step > 0 {
            self.last = Some(now.saturating_sub(self.paused));
        }
        self.release()
    }

    pub fn resume(&mut self, now: Duration) {
        if let Some(since) = self.paused_since.take() {
            self.paused += now.saturating_sub(since);
        }
    }

    /// Whether `next` would press something now. That is the moment to check where it would land.
    pub fn press_is_due(&self, now: Duration) -> bool {
        let waiting = self.done || self.paused_since.is_some();
        !waiting && self.releases.is_empty() && now.saturating_sub(self.paused) >= self.next_due()
    }

    /// Presses so far. A double click is one press.
    pub fn count(&self) -> u64 {
        self.count
    }

    fn next_due(&self) -> Duration {
        let after_last = self.last.map_or(Duration::ZERO, |last| last + self.press);
        if self.step == 0 { after_last.max(self.slot) } else { after_last }
    }

    fn slot_after(&self, time: Duration) -> Duration {
        let nanos = self.interval.as_nanos();
        Duration::from_nanos(((time.as_nanos() / nanos + 1) * nanos) as u64)
    }

    fn down(&mut self) -> Vec<Command> {
        let mut commands = vec![];
        match self.setup.device {
            Device::Mouse => {
                if let Some((x, y)) = self.setup.place()
                    && !self.moved
                {
                    self.moved = true;
                    commands.push(Command::MoveTo(x, y));
                }
                commands.push(Command::MouseDown(self.setup.button));
                self.releases = vec![Command::MouseUp(self.setup.button)];
            }
            Device::Key => {
                let keys = self.setup.combo.keys();
                self.releases = keys.iter().rev().map(|key| Command::KeyUp(*key)).collect();
                commands.extend(keys.into_iter().map(Command::KeyDown));
            }
        }
        commands
    }

    fn release(&mut self) -> Vec<Command> {
        let releases = std::mem::take(&mut self.releases);
        self.end_press(releases)
    }

    fn end_press(&mut self, mut commands: Vec<Command>) -> Vec<Command> {
        self.step = 0;
        if std::mem::take(&mut self.moved) {
            commands.push(Command::MoveBack);
        }
        commands
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Combo;
    use Command::*;

    const E: Key = Key::new(0x12);
    const CTRL: Key = Key::new(0x1D);

    fn ms(ms: u64) -> Duration {
        Duration::from_millis(ms)
    }

    /// Runs with a perfect clock, and lists what was sent and when.
    fn play(engine: &mut Engine, from: u64, until: u64) -> Vec<(u64, Vec<Command>)> {
        let mut now = ms(from);
        let mut sent = vec![];
        loop {
            match engine.next(now) {
                Next::Send(commands) => sent.push((now.as_millis() as u64, commands)),
                Next::WaitUntil(time) if time > ms(until) => return sent,
                Next::WaitUntil(time) => {
                    assert!(time > now, "waits for a time in the past");
                    now = time;
                }
                Next::WaitForStop | Next::Done => return sent,
            }
        }
    }

    /// What is still down after these commands. Panics on a release of something that isn't down.
    fn held(sent: impl IntoIterator<Item = Command>) -> Vec<Command> {
        let mut down = vec![];
        for command in sent {
            match command {
                MouseDown(_) | KeyDown(_) | MoveTo(..) => down.push(command),
                MouseUp(b) => remove(&mut down, MouseDown(b)),
                KeyUp(k) => remove(&mut down, KeyDown(k)),
                MoveBack => down.retain(|c| !matches!(c, MoveTo(..))),
            }
        }
        down
    }

    fn remove(down: &mut Vec<Command>, command: Command) {
        let at = down.iter().position(|c| *c == command).expect("released what was not down");
        down.remove(at);
    }

    fn all(sent: Vec<(u64, Vec<Command>)>) -> Vec<Command> {
        sent.into_iter().flat_map(|(_, c)| c).collect()
    }

    fn setup() -> Setup {
        Setup::default()
    }

    fn left(at: u64, length: u64) -> [(u64, Vec<Command>); 2] {
        [(at, vec![MouseDown(Button::Left)]), (at + length, vec![MouseUp(Button::Left)])]
    }

    #[test]
    fn clicks_on_the_beat() {
        let mut engine = Engine::new(setup());
        assert!(engine.press_is_due(ms(0)));
        assert_eq!(play(&mut engine, 0, 250), [left(0, 20), left(100, 20), left(200, 20)].concat());
        assert!(!engine.press_is_due(ms(299)));
        assert!(engine.press_is_due(ms(300)));
        assert_eq!(engine.count(), 3);
    }

    #[test]
    fn stops_after_a_number_of_times() {
        let mut engine = Engine::new(Setup { stop: StopRule::Times, times: 2, ..setup() });
        assert_eq!(play(&mut engine, 0, 9999), [left(0, 20), left(100, 20)].concat());
        assert_eq!(engine.next(ms(9999)), Next::Done);
        assert_eq!(engine.count(), 2);
    }

    #[test]
    fn stops_after_a_time_even_in_the_middle_of_a_press() {
        let mut engine = Engine::new(Setup { stop: StopRule::Time, time_ms: 110, ..setup() });
        assert_eq!(play(&mut engine, 0, 9999), [left(0, 20), left(100, 10)].concat());
        assert_eq!(engine.next(ms(110)), Next::Done);
    }

    #[test]
    fn double_clicks_fit_in_their_interval() {
        let mut engine =
            Engine::new(Setup { clicks: 2, stop: StopRule::Times, times: 2, ..setup() });
        let expected = [left(0, 20), left(40, 20), left(100, 20), left(140, 20)].concat();
        assert_eq!(play(&mut engine, 0, 9999), expected);
        assert_eq!(engine.count(), 2);
        let mut fast = Engine::new(Setup { clicks: 3, interval_ms: 1, ..setup() });
        assert!(held(all(play(&mut fast, 0, 50))).len() <= 1);
        assert!((50..=51).contains(&fast.count()), "{}", fast.count());
    }

    #[test]
    fn every_click_of_a_double_click_can_be_checked() {
        let mut engine = Engine::new(Setup { clicks: 2, ..setup() });
        play(&mut engine, 0, 30);
        assert!(!engine.press_is_due(ms(39)));
        assert!(engine.press_is_due(ms(40)));
    }

    #[test]
    fn a_combination_is_released_in_reverse() {
        let combo = Combo { ctrl: true, ..Combo::plain(E) };
        let mut engine = Engine::new(Setup {
            device: Device::Key,
            combo,
            stop: StopRule::Times,
            times: 1,
            ..setup()
        });
        let expected = [(0, vec![KeyDown(CTRL), KeyDown(E)]), (20, vec![KeyUp(E), KeyUp(CTRL)])];
        assert_eq!(play(&mut engine, 0, 9999), expected);
    }

    #[test]
    fn a_fixed_spot_is_visited_and_left_again() {
        let mut engine =
            Engine::new(Setup { fixed_spot: true, spot: Some((-5, 7)), clicks: 2, ..setup() });
        let expected = [
            (0, vec![MoveTo(-5, 7), MouseDown(Button::Left)]),
            (20, vec![MouseUp(Button::Left)]),
            (40, vec![MouseDown(Button::Left)]),
            (60, vec![MouseUp(Button::Left), MoveBack]),
        ];
        assert_eq!(play(&mut engine, 0, 99), expected);
    }

    #[test]
    fn a_fixed_spot_is_for_the_mouse_only() {
        let mut engine = Engine::new(Setup { device: Device::Key, fixed_spot: true, ..setup() });
        assert_eq!(engine.next(ms(0)), Next::Send(vec![KeyDown(E)]));
    }

    #[test]
    fn holds_until_stopped() {
        let mut engine =
            Engine::new(Setup { device: Device::Key, action: Action::Hold, ..setup() });
        assert_eq!(engine.next(ms(0)), Next::Send(vec![KeyDown(E)]));
        assert_eq!(engine.next(ms(0)), Next::WaitForStop);
        assert_eq!(engine.stop(), [KeyUp(E)]);
        assert_eq!(engine.stop(), []);
        assert_eq!(engine.next(ms(1)), Next::Done);
    }

    #[test]
    fn holds_for_a_time() {
        let mut engine = Engine::new(Setup {
            action: Action::Hold,
            stop: StopRule::Time,
            time_ms: 500,
            ..setup()
        });
        assert_eq!(play(&mut engine, 0, 9999), left(0, 500));
        assert_eq!(engine.next(ms(500)), Next::Done);
    }

    #[test]
    fn presses_missed_in_a_stall_are_skipped() {
        let mut engine = Engine::new(setup());
        play(&mut engine, 0, 50);
        let late = play(&mut engine, 1034, 1250);
        assert_eq!(late, [left(1034, 20), left(1100, 20), left(1200, 20)].concat());
        assert_eq!(engine.count(), 4);
    }

    #[test]
    fn skipped_presses_do_not_count_as_done() {
        let mut engine = Engine::new(Setup { stop: StopRule::Times, times: 3, ..setup() });
        play(&mut engine, 0, 50);
        assert_eq!(play(&mut engine, 5000, 9999).len(), 4);
        assert_eq!(engine.count(), 3);
    }

    #[test]
    fn a_late_release_still_leaves_a_gap_before_the_next_press() {
        let mut engine = Engine::new(setup());
        engine.next(ms(0));
        assert_eq!(engine.next(ms(100)), Next::Send(vec![MouseUp(Button::Left)]));
        assert_eq!(engine.next(ms(100)), Next::WaitUntil(ms(120)));
    }

    #[test]
    fn a_pause_keeps_the_count_and_the_time_left() {
        let mut engine = Engine::new(Setup { stop: StopRule::Time, time_ms: 150, ..setup() });
        play(&mut engine, 0, 90);
        assert_eq!(engine.pause(ms(90)), []);
        engine.resume(ms(1090));
        assert_eq!(play(&mut engine, 1090, 9999), left(1100, 20));
        assert_eq!(engine.next(ms(1150)), Next::Done);
        assert_eq!(engine.count(), 2);
    }

    #[test]
    fn a_pause_releases_and_a_hold_goes_down_again() {
        let mut engine = Engine::new(Setup {
            action: Action::Hold,
            stop: StopRule::Time,
            time_ms: 500,
            ..setup()
        });
        engine.next(ms(0));
        assert_eq!(engine.pause(ms(200)), [MouseUp(Button::Left)]);
        engine.resume(ms(1000));
        assert_eq!(play(&mut engine, 1000, 9999), left(1000, 300));
    }

    #[test]
    fn nothing_stays_down_however_a_run_ends() {
        let modifiers = Combo { ctrl: true, shift: true, alt: true, win: true, key: E };
        for device in [Device::Mouse, Device::Key] {
            for action in [Action::Repeat, Action::Hold] {
                for clicks in 1..=3 {
                    for interval_ms in [1, 7, 100] {
                        for end in 0..130 {
                            for paused in [false, true] {
                                let mut engine = Engine::new(Setup {
                                    device,
                                    action,
                                    clicks,
                                    interval_ms,
                                    combo: modifiers,
                                    fixed_spot: true,
                                    spot: Some((1, 2)),
                                    ..setup()
                                });
                                let mut sent = all(play(&mut engine, 0, end));
                                if paused {
                                    sent.extend(engine.pause(ms(end)));
                                    assert_eq!(held(sent.clone()), []);
                                    engine.resume(ms(end + 5));
                                    sent.extend(all(play(&mut engine, end + 5, end + 9)));
                                }
                                sent.extend(engine.stop());
                                assert_eq!(held(sent), []);
                            }
                        }
                    }
                }
            }
        }
    }
}
