//! What a run does: the settings of the simple window, and what is wrong with them.

use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Button {
    Left,
    Middle,
    Right,
}

/// A physical key: its scan code, and whether it is one of the "extended" keys such as the arrows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Key {
    pub scan: u16,
    pub extended: bool,
}

impl Key {
    pub const fn new(scan: u16) -> Self {
        Self { scan, extended: false }
    }
}

/// A key with the modifiers held around it, such as Ctrl+C.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Combo {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub win: bool,
    pub key: Key,
}

impl Combo {
    pub const fn plain(key: Key) -> Self {
        Self { ctrl: false, shift: false, alt: false, win: false, key }
    }

    /// Every key of the combination, in the order in which they go down.
    pub fn keys(&self) -> Vec<Key> {
        let modifiers = [
            (self.ctrl, Key::new(0x1D)),
            (self.shift, Key::new(0x2A)),
            (self.alt, Key::new(0x38)),
            (self.win, Key { scan: 0x5B, extended: true }),
        ];
        let mut keys: Vec<Key> = modifiers.iter().filter(|(on, _)| *on).map(|(_, k)| *k).collect();
        keys.push(self.key);
        keys
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Device {
    Mouse,
    Key,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    /// Single, double or triple presses, again and again.
    Repeat,
    Hold,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StopRule {
    Hotkey,
    Times,
    Time,
}

/// Values of the choices that are not in use are kept too, so switching back and forth loses nothing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Setup {
    pub device: Device,
    pub button: Button,
    /// 1, 2 or 3 clicks for each press of the mouse.
    pub clicks: u8,
    pub combo: Combo,
    pub action: Action,
    pub interval_ms: u32,
    pub press_ms: u32,
    pub fixed_spot: bool,
    pub spot: Option<(i32, i32)>,
    pub stop: StopRule,
    pub times: u32,
    pub time_ms: u32,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            device: Device::Mouse,
            button: Button::Left,
            clicks: 1,
            combo: Combo::plain(Key::new(0x12)),
            action: Action::Repeat,
            interval_ms: 100,
            press_ms: 20,
            fixed_spot: false,
            spot: None,
            stop: StopRule::Hotkey,
            times: 100,
            time_ms: 60_000,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    Interval,
    PressLength,
    Times,
    Time,
    Clicks,
    /// "A number of times" says nothing about something that is held down once.
    HoldTimes,
    HotkeyInUse,
    NoSpot,
}

impl Problem {
    pub fn text(self) -> &'static str {
        match self {
            Problem::Interval => "Enter a whole number of ms, 1 or more.",
            Problem::PressLength => "Enter a whole number of ms, 1 or more.",
            Problem::Times => "Enter a whole number, 1 or more.",
            Problem::Time => "Enter a whole number of ms, 1 or more.",
            Problem::Clicks => "Choose single, double or triple.",
            Problem::HoldTimes => "Holding happens once. Stop it with the hotkey or after a time.",
            Problem::HotkeyInUse => "This key starts and stops Clickwork. Choose another key.",
            Problem::NoSpot => "Pick a spot first.",
        }
    }
}

impl Setup {
    /// Everything that keeps this from running. Choices that are not in use are not checked.
    pub fn problems(&self, hotkey: Key) -> Vec<Problem> {
        let mut problems = vec![];
        let mut check = |ok: bool, problem| {
            if !ok {
                problems.push(problem);
            }
        };
        let repeats = self.action == Action::Repeat;
        check(!repeats || self.interval_ms > 0, Problem::Interval);
        check(!repeats || self.press_ms > 0, Problem::PressLength);
        check(self.device != Device::Mouse || (1..=3).contains(&self.clicks), Problem::Clicks);
        let is_mouse = self.device == Device::Mouse;
        check(!is_mouse || !self.fixed_spot || self.spot.is_some(), Problem::NoSpot);
        check(self.device != Device::Key || self.combo.key != hotkey, Problem::HotkeyInUse);
        match self.stop {
            StopRule::Hotkey => {}
            StopRule::Times if !repeats => check(false, Problem::HoldTimes),
            StopRule::Times => check(self.times > 0, Problem::Times),
            StopRule::Time => check(self.time_ms > 0, Problem::Time),
        }
        problems
    }

    /// The fixed spot, if the clicks go to one.
    pub fn place(&self) -> Option<(i32, i32)> {
        self.spot.filter(|_| self.fixed_spot && self.device == Device::Mouse)
    }

    pub fn clicks_per_press(&self) -> u32 {
        if self.device == Device::Mouse { u32::from(self.clicks) } else { 1 }
    }

    /// How long each press is down: the chosen length, or half the time available if that is shorter.
    pub fn press_length(&self) -> Duration {
        let longest =
            Duration::from_millis(self.interval_ms.into()) / (2 * self.clicks_per_press().max(1));
        Duration::from_millis(self.press_ms.into()).min(longest)
    }
}

/// A number typed by hand. An empty field and anything that isn't a whole number from 1 up is `None`.
pub fn parse_number(text: &str) -> Option<u32> {
    let digits: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    // Commas only between thousands: "2,5" is not 25.
    if digits.split(',').skip(1).any(|group| group.len() != 3) || digits.starts_with(',') {
        return None;
    }
    let digits = digits.replace(',', "");
    digits.parse().ok().filter(|number| *number > 0)
}

/// "300,000" for 300000.
pub fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

/// "10 per second", "every 2.5 s" or "every 5 min": the interval in words.
pub fn rate(interval_ms: u32) -> String {
    match interval_ms {
        0..=1000 => format!("{} per second", one_decimal(1000.0 / f64::from(interval_ms.max(1)))),
        _ => format!("every {}", time(interval_ms.into())),
    }
}

/// "500 ms", "2.5 s", "5 min" or "1.5 h".
pub fn time(ms: u64) -> String {
    let long = ms as f64;
    match ms {
        0..1000 => format!("{ms} ms"),
        1000..60_000 => format!("{} s", one_decimal(long / 1000.0)),
        60_000..3_600_000 => format!("{} min", one_decimal(long / 60_000.0)),
        _ => format!("{} h", one_decimal(long / 3_600_000.0)),
    }
}

/// Whether a key can start and stop Clickwork. It is taken from all other apps, so keys that
/// people type with are refused.
pub fn fits_hotkey(key: Key) -> bool {
    // F1 to F24, Pause, Scroll Lock. Not Home and the like: Windows mixes them up with the numpad.
    !key.extended && matches!(key.scan, 0x3B..=0x46 | 0x57 | 0x58 | 0x64..=0x6E | 0x76)
}

fn one_decimal(number: f64) -> String {
    let tenths = (number * 10.0).round() as u64;
    let whole = grouped(tenths / 10);
    if tenths.is_multiple_of(10) { whole } else { format!("{whole}.{}", tenths % 10) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const F6: Key = Key::new(0x40);

    #[test]
    fn the_defaults_can_run() {
        assert_eq!(Setup::default().problems(F6), []);
    }

    #[test]
    fn zero_is_refused_and_one_millisecond_allowed() {
        let mut setup = Setup { interval_ms: 0, ..Setup::default() };
        assert_eq!(setup.problems(F6), [Problem::Interval]);
        setup.interval_ms = 1;
        assert_eq!(setup.problems(F6), []);
        setup.press_ms = 0;
        assert_eq!(setup.problems(F6), [Problem::PressLength]);
    }

    #[test]
    fn only_choices_in_use_are_checked() {
        let setup = Setup { times: 0, time_ms: 0, combo: Combo::plain(F6), ..Setup::default() };
        assert_eq!(setup.problems(F6), []);
        assert_eq!(Setup { stop: StopRule::Times, ..setup.clone() }.problems(F6), [Problem::Times]);
        assert_eq!(Setup { stop: StopRule::Time, ..setup.clone() }.problems(F6), [Problem::Time]);
        assert_eq!(Setup { device: Device::Key, ..setup }.problems(F6), [Problem::HotkeyInUse]);
    }

    #[test]
    fn holding_needs_no_interval_but_cannot_be_counted() {
        let setup = Setup { action: Action::Hold, interval_ms: 0, press_ms: 0, ..Setup::default() };
        assert_eq!(setup.problems(F6), []);
        assert_eq!(Setup { stop: StopRule::Times, ..setup }.problems(F6), [Problem::HoldTimes]);
    }

    #[test]
    fn a_fixed_spot_has_to_be_picked_first() {
        let setup = Setup { fixed_spot: true, ..Setup::default() };
        assert_eq!(setup.problems(F6), [Problem::NoSpot]);
        assert_eq!(Setup { device: Device::Key, ..setup.clone() }.problems(F6), []);
        assert_eq!(Setup { spot: Some((0, 0)), ..setup }.problems(F6), []);
    }

    #[test]
    fn a_damaged_click_count_is_refused() {
        assert_eq!(Setup { clicks: 0, ..Setup::default() }.problems(F6), [Problem::Clicks]);
        assert_eq!(Setup { clicks: 9, ..Setup::default() }.problems(F6), [Problem::Clicks]);
    }

    #[test]
    fn a_press_never_takes_more_than_half_its_interval() {
        let press =
            |interval_ms, clicks| Setup { interval_ms, clicks, ..Setup::default() }.press_length();
        assert_eq!(press(100, 1), Duration::from_millis(20));
        assert_eq!(press(10, 1), Duration::from_millis(5));
        assert_eq!(press(1, 1), Duration::from_micros(500));
        assert_eq!(press(60, 3), Duration::from_millis(10));
    }

    #[test]
    fn typed_numbers() {
        assert_eq!(parse_number(" 300,000 "), Some(300_000));
        assert_eq!(parse_number("300 000"), Some(300_000));
        for bad in
            ["", " ", "0", "-5", "1.5", "2,5", "1,00", ",5", "1,0000", "abc", "99999999999", ","]
        {
            assert_eq!(parse_number(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn numbers_in_words() {
        assert_eq!(grouped(0), "0");
        assert_eq!(grouped(1284), "1,284");
        assert_eq!(grouped(300_000), "300,000");
        assert_eq!(rate(100), "10 per second");
        assert_eq!(rate(1), "1,000 per second");
        assert_eq!(rate(300), "3.3 per second");
        assert_eq!(rate(1000), "1 per second");
        assert_eq!(rate(2500), "every 2.5 s");
        assert_eq!(rate(300_000), "every 5 min");
        assert_eq!(rate(5_400_000), "every 1.5 h");
    }

    #[test]
    fn keys_for_typing_are_no_hotkey() {
        // Windows can't tell Home from the 7 on the numpad here.
        let home = Key { scan: 0x47, extended: true };
        for typing in [Key::new(0x12), Key::new(0x39), Key::new(0x1C), Key::new(0x1D), home] {
            assert!(!fits_hotkey(typing), "{typing:?}");
        }
        assert!(fits_hotkey(F6) && fits_hotkey(Key::new(0x58)));
    }

    #[test]
    fn modifiers_go_down_before_the_key() {
        let copy = Combo { ctrl: true, shift: true, ..Combo::plain(Key::new(0x2E)) };
        assert_eq!(copy.keys(), [Key::new(0x1D), Key::new(0x2A), Key::new(0x2E)]);
    }
}
