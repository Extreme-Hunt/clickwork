//! What a run does: the steps, and what is wrong with them.

use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Button {
    Left,
    Middle,
    Right,
    Back,
    Forward,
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

/// Something that can be pressed and released.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Input {
    Button(Button),
    Key(Key),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Edge {
    Press,
    Release,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    /// The user's own input.
    Me,
    /// Input by the steps in order.
    Sequence,
    /// The moment that one of the steps in order starts.
    StepStart,
    StepEnd,
}

/// Something that starts or ends a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trigger {
    pub source: Source,
    pub edge: Edge,
    pub input: Option<Input>,
    /// For `StepStart` and `StepEnd`.
    pub step: Option<u32>,
}

impl Default for Trigger {
    fn default() -> Self {
        Self { source: Source::Me, edge: Edge::Press, input: None, step: None }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Mouse,
    Key,
    Wait,
    /// Repeats the steps inside it.
    Group,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Action {
    /// Single, double or triple presses, again and again.
    Repeat,
    Hold,
}

/// When a step in order ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum End {
    Times,
    Time,
    Trigger,
}

/// When a step at the same time starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Begin {
    Run,
    Round,
    Trigger,
}

/// Values of the choices that are not in use are kept too, so switching back and forth loses nothing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Step {
    /// Other steps refer to it by this number. No two steps have the same one.
    pub id: u32,
    pub kind: Kind,
    pub button: Button,
    /// 1, 2 or 3 clicks for each press of the mouse.
    pub clicks: u8,
    pub combo: Combo,
    pub action: Action,
    pub interval_ms: u32,
    pub press_ms: u32,
    pub fixed_spot: bool,
    /// `None` until one has been picked.
    pub spot: Option<(i32, i32)>,
    pub end: End,
    pub times: u32,
    pub time_ms: u32,
    /// For a step at the same time: until this trigger, instead of until everything stops.
    pub until_trigger: bool,
    pub end_on: Trigger,
    pub begin: Begin,
    pub begin_on: Trigger,
    /// How often a group does its steps.
    pub repeats: u32,
    pub steps: Vec<Step>,
}

impl Default for Step {
    fn default() -> Self {
        Self {
            id: 1,
            kind: Kind::Mouse,
            button: Button::Left,
            clicks: 1,
            combo: Combo::plain(Key::new(0x12)),
            action: Action::Repeat,
            interval_ms: 100,
            press_ms: 20,
            fixed_spot: false,
            spot: None,
            end: End::Times,
            times: 1,
            time_ms: 1000,
            until_trigger: false,
            end_on: Trigger::default(),
            begin: Begin::Run,
            begin_on: Trigger::default(),
            repeats: 2,
            steps: vec![],
        }
    }
}

impl Step {
    /// Whether it clicks or presses something.
    pub fn presses(&self) -> bool {
        matches!(self.kind, Kind::Mouse | Kind::Key)
    }

    pub fn holds(&self) -> bool {
        self.presses() && self.action == Action::Hold
    }

    /// What it presses, without the modifiers.
    pub fn input(&self) -> Input {
        if self.kind == Kind::Mouse {
            Input::Button(self.button)
        } else {
            Input::Key(self.combo.key)
        }
    }

    /// Everything it presses, in the order in which it goes down.
    pub fn inputs(&self) -> Vec<Input> {
        match self.kind {
            Kind::Mouse => vec![Input::Button(self.button)],
            Kind::Key => self.combo.keys().into_iter().map(Input::Key).collect(),
            Kind::Wait | Kind::Group => vec![],
        }
    }

    /// The end that is in use. Waiting and holding can't be counted.
    pub fn ends(&self) -> End {
        match self.end {
            End::Times if self.holds() || self.kind == Kind::Wait => End::Time,
            end => end,
        }
    }

    /// The fixed spot, if the clicks go to one.
    pub fn place(&self) -> Option<(i32, i32)> {
        self.spot.filter(|_| self.fixed_spot && self.kind == Kind::Mouse)
    }

    pub fn clicks_per_press(&self) -> u32 {
        if self.kind == Kind::Mouse { u32::from(self.clicks).max(1) } else { 1 }
    }

    pub fn interval(&self) -> Duration {
        Duration::from_millis(self.interval_ms.max(1).into())
    }

    /// How long each press is down: the chosen length, or half the time available if that is shorter.
    pub fn press_length(&self) -> Duration {
        let longest =
            Duration::from_millis(self.interval_ms.into()) / (2 * self.clicks_per_press());
        Duration::from_millis(self.press_ms.into()).min(longest)
    }

    /// How long it takes as a step in order. `None` if that depends on a trigger.
    pub fn length_ms(&self) -> Option<u64> {
        if self.kind == Kind::Group {
            let lengths = self.steps.iter().map(Step::length_ms);
            let once = lengths.reduce(|a, b| Some(a?.saturating_add(b?))).unwrap_or(Some(0));
            return once.map(|ms| ms.saturating_mul(self.repeats.into()));
        }
        match self.ends() {
            End::Times => Some(u64::from(self.times) * u64::from(self.interval_ms)),
            End::Time => Some(self.time_ms.into()),
            End::Trigger => None,
        }
    }

    /// Whether the user's own press of the same key or button starts or ends it.
    pub fn follows_its_own_input(&self, beside: bool) -> bool {
        let own =
            |trigger: &Trigger| trigger.source == Source::Me && trigger.input == Some(self.input());
        self.presses() && self.triggers(beside).into_iter().any(own)
    }

    /// The triggers that are in use.
    pub fn triggers(&self, beside: bool) -> Vec<&Trigger> {
        let (begin, end) = if beside {
            (self.begin == Begin::Trigger, self.until_trigger)
        } else {
            (false, self.kind != Kind::Group && self.ends() == End::Trigger)
        };
        begin.then_some(&self.begin_on).into_iter().chain(end.then_some(&self.end_on)).collect()
    }
}

/// When the whole run stops, apart from the hotkey.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StopRule {
    Hotkey,
    Rounds,
    Time,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Setup {
    /// One after the other, and then again.
    pub order: Vec<Step>,
    /// All at the same time, beside the others.
    pub beside: Vec<Step>,
    pub stop: StopRule,
    pub rounds: u32,
    pub time_ms: u32,
}

impl Default for Setup {
    fn default() -> Self {
        let step = Step { times: 100, ..Step::default() };
        Self {
            order: vec![step],
            beside: vec![],
            stop: StopRule::Hotkey,
            rounds: 1,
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
    /// A trigger without a key or button.
    BeginTrigger,
    EndTrigger,
    BeginTriggerIsHotkey,
    EndTriggerIsHotkey,
    /// The step that a trigger refers to is gone.
    BeginStep,
    EndStep,
    Repeats,
    EmptyGroup,
    Rounds,
    TotalTime,
    NoRounds,
    NoSteps,
    /// Only in a damaged file: a group in a group, or a wait at the same time.
    Misplaced,
}

impl Problem {
    pub fn text(self) -> &'static str {
        match self {
            Problem::Interval | Problem::PressLength | Problem::Time | Problem::TotalTime => {
                "Enter a whole number of ms, from 1 to 4,294,967,295."
            }
            Problem::Times | Problem::Repeats | Problem::Rounds => {
                "Enter a whole number, from 1 to 4,294,967,295."
            }
            Problem::Clicks => "Choose single, double or triple.",
            Problem::HoldTimes => "Holding happens once. Stop it with the hotkey or after a time.",
            Problem::HotkeyInUse => "This key starts and stops Clickwork. Choose another key.",
            Problem::NoSpot => "Pick a spot first, or type where it is.",
            Problem::BeginTrigger | Problem::EndTrigger => "Choose the key or button first.",
            Problem::BeginTriggerIsHotkey | Problem::EndTriggerIsHotkey => {
                "This key starts and stops Clickwork. Choose another one."
            }
            Problem::BeginStep | Problem::EndStep => "Choose a step first.",
            Problem::EmptyGroup => "This group is empty. Add a step to it.",
            Problem::NoRounds => "Without steps in order there are no rounds.",
            Problem::NoSteps => "Add a step first.",
            Problem::Misplaced => "This step can't be here. Remove it.",
        }
    }
}

impl Setup {
    /// What the window can't show or change, so only in a file that was made by hand.
    pub fn damage(&self) -> Option<&'static str> {
        let nested = |step: &Step| step.kind == Kind::Group || !step.steps.is_empty();
        if self.order.iter().any(|step| step.steps.iter().any(nested)) {
            Some("a group in a group")
        } else if self.beside.iter().any(|step| !step.presses() || !step.steps.is_empty()) {
            Some("a wait or group at the same time as the others")
        } else if self.steps().any(|(step, _)| !(1..=3).contains(&step.clicks)) {
            Some("a number of clicks other than 1, 2 or 3")
        } else {
            None
        }
    }

    /// The only step, if there is nothing more to it than what the simple window shows.
    pub fn simple(&self) -> Option<&Step> {
        match self.order.as_slice() {
            [step] if self.beside.is_empty() && step.presses() && step.end != End::Trigger => {
                let once = self.rounds == 1 && step.end == End::Times;
                (self.stop != StopRule::Rounds || once).then_some(step)
            }
            _ => None,
        }
    }

    /// Whether the only step just goes on until the run stops.
    pub fn is_endless(&self) -> bool {
        self.simple().is_some() && self.stop != StopRule::Rounds
    }

    /// Every step, also those in groups, and whether it runs at the same time.
    pub fn steps(&self) -> impl Iterator<Item = (&Step, bool)> {
        let order = self.order.iter().flat_map(|step| std::iter::once(step).chain(&step.steps));
        order.map(|step| (step, false)).chain(self.beside.iter().map(|step| (step, true)))
    }

    pub fn step(&self, id: u32) -> Option<&Step> {
        self.steps().map(|(step, _)| step).find(|step| step.id == id)
    }

    pub fn step_mut(&mut self, id: u32) -> Option<&mut Step> {
        let is_it = |step: &&mut Step| step.id == id;
        if let Some(at) = self.beside.iter().position(|step| step.id == id) {
            return self.beside.get_mut(at);
        }
        for step in &mut self.order {
            if step.id == id {
                return Some(step);
            }
            if let Some(found) = step.steps.iter_mut().find(is_it) {
                return Some(found);
            }
        }
        None
    }

    pub fn next_id(&self) -> u32 {
        self.steps().map(|(step, _)| step.id).max().unwrap_or(0) + 1
    }

    /// The keys and buttons of the user that this run has to know about.
    pub fn watched(&self) -> Vec<Input> {
        self.steps()
            .flat_map(|(step, beside)| step.triggers(beside))
            .filter(|trigger| trigger.source == Source::Me)
            .filter_map(|trigger| trigger.input)
            .collect()
    }

    /// Whether another step holds what this one presses, so that its presses have no effect.
    pub fn is_held_elsewhere(&self, step: &Step) -> bool {
        step.presses()
            && self.steps().any(|(other, _)| {
                other.id != step.id && other.holds() && other.inputs().contains(&step.input())
            })
    }

    /// Whether this click at a spot waits because another step keeps a mouse button down.
    pub fn waits_for_a_button(&self, step: &Step) -> bool {
        let holds = |other: &Step| other.id != step.id && other.kind == Kind::Mouse;
        step.kind == Kind::Mouse
            && self
                .beside
                .iter()
                .any(|other| holds(other) && other.holds() && (step.fixed_spot || other.fixed_spot))
    }

    /// Everything that keeps this from running, and the step it is about. Choices that are not in
    /// use are not checked.
    pub fn problems(&self, hotkey: Key) -> Vec<(Option<u32>, Problem)> {
        let mut problems = vec![];
        if self.order.is_empty() && self.beside.is_empty() {
            problems.push((None, Problem::NoSteps));
        }
        match self.stop {
            StopRule::Hotkey => {}
            StopRule::Rounds if self.order.is_empty() => problems.push((None, Problem::NoRounds)),
            StopRule::Rounds if self.rounds == 0 => problems.push((None, Problem::Rounds)),
            StopRule::Rounds => {}
            StopRule::Time if self.time_ms == 0 => problems.push((None, Problem::TotalTime)),
            StopRule::Time => {}
        }
        for (step, beside) in self.steps() {
            let found = self.step_problems(step, beside, hotkey);
            problems.extend(found.into_iter().map(|problem| (Some(step.id), problem)));
        }
        problems
    }

    fn step_problems(&self, step: &Step, beside: bool, hotkey: Key) -> Vec<Problem> {
        let mut problems = vec![];
        let mut check = |ok: bool, problem| {
            if !ok {
                problems.push(problem);
            }
        };
        let in_group = !beside && self.order.iter().all(|top| top.id != step.id);
        check(!beside || step.presses(), Problem::Misplaced);
        check(!in_group || step.kind != Kind::Group, Problem::Misplaced);
        if step.kind == Kind::Group {
            check(step.repeats > 0, Problem::Repeats);
            check(!step.steps.is_empty(), Problem::EmptyGroup);
            return problems;
        }
        if step.presses() {
            let repeats = !step.holds();
            let is_mouse = step.kind == Kind::Mouse;
            check(!repeats || step.interval_ms > 0, Problem::Interval);
            check(!repeats || step.press_ms > 0, Problem::PressLength);
            check(!is_mouse || (1..=3).contains(&step.clicks), Problem::Clicks);
            check(!is_mouse || !step.fixed_spot || step.spot.is_some(), Problem::NoSpot);
            check(is_mouse || step.combo.key != hotkey, Problem::HotkeyInUse);
        }
        if beside {
            check(step.begin != Begin::Round || !self.order.is_empty(), Problem::NoRounds);
        } else if !self.is_endless() {
            let uncounted = step.holds() && step.end == End::Times;
            if self.simple().is_some() && uncounted {
                check(false, Problem::HoldTimes);
            } else {
                match step.ends() {
                    End::Times => check(step.times > 0, Problem::Times),
                    End::Time => check(step.time_ms > 0, Problem::Time),
                    End::Trigger => {}
                }
            }
        }
        for trigger in step.triggers(beside) {
            let is_end = std::ptr::eq(trigger, &step.end_on);
            let pick = |begin, end| if is_end { end } else { begin };
            match trigger.source {
                Source::Me | Source::Sequence => {
                    // A step in order would only be waiting for itself.
                    let chosen =
                        trigger.input.is_some() && (beside || trigger.source == Source::Me);
                    check(chosen, pick(Problem::BeginTrigger, Problem::EndTrigger));
                    let free = trigger.input != Some(Input::Key(hotkey));
                    check(free, pick(Problem::BeginTriggerIsHotkey, Problem::EndTriggerIsHotkey));
                }
                Source::StepStart | Source::StepEnd => {
                    let is_in_order = |id| {
                        self.steps()
                            .any(|(s, beside)| s.id == id && !beside && s.kind != Kind::Group)
                    };
                    let exists = beside && trigger.step.is_some_and(is_in_order);
                    check(exists, pick(Problem::BeginStep, Problem::EndStep));
                }
            }
        }
        problems
    }
}

/// Whether a key can start and stop Clickwork. It is taken from all other apps, so keys that
/// people type with are refused.
pub fn fits_hotkey(key: Key) -> bool {
    // F1 to F24, Pause, Scroll Lock. Not Home and the like: Windows mixes them up with the numpad.
    !key.extended && matches!(key.scan, 0x3B..=0x46 | 0x57 | 0x58 | 0x64..=0x6E | 0x76)
}

#[cfg(test)]
mod tests {
    use super::*;

    const F6: Key = Key::new(0x40);

    fn one(step: Step) -> Setup {
        Setup { order: vec![step], ..Setup::default() }
    }

    fn step() -> Step {
        Step::default()
    }

    fn found(setup: &Setup) -> Vec<Problem> {
        setup.problems(F6).into_iter().map(|(_, problem)| problem).collect()
    }

    #[test]
    fn the_defaults_can_run() {
        assert_eq!(found(&Setup::default()), []);
        assert!(Setup::default().is_endless());
    }

    #[test]
    fn zero_is_refused_and_one_millisecond_allowed() {
        assert_eq!(found(&one(Step { interval_ms: 0, ..step() })), [Problem::Interval]);
        assert_eq!(found(&one(Step { interval_ms: 1, ..step() })), []);
        assert_eq!(found(&one(Step { press_ms: 0, ..step() })), [Problem::PressLength]);
    }

    #[test]
    fn only_choices_in_use_are_checked() {
        let setup = Setup {
            time_ms: 0,
            rounds: 0,
            ..one(Step { times: 0, time_ms: 0, combo: Combo::plain(F6), ..step() })
        };
        assert_eq!(found(&setup), []);
        assert_eq!(
            found(&Setup { stop: StopRule::Rounds, ..setup.clone() }),
            [Problem::Rounds, Problem::Times]
        );
        assert_eq!(found(&Setup { stop: StopRule::Time, ..setup }), [Problem::TotalTime]);
        let key = Step { kind: Kind::Key, combo: Combo::plain(F6), ..step() };
        assert_eq!(found(&one(key)), [Problem::HotkeyInUse]);
    }

    #[test]
    fn holding_needs_no_interval_but_cannot_be_counted() {
        let setup = one(Step { action: Action::Hold, interval_ms: 0, press_ms: 0, ..step() });
        assert_eq!(found(&setup), []);
        assert_eq!(found(&Setup { stop: StopRule::Rounds, ..setup }), [Problem::HoldTimes]);
    }

    #[test]
    fn a_fixed_spot_has_to_be_picked_first() {
        let spot = Step { fixed_spot: true, ..step() };
        assert_eq!(found(&one(spot.clone())), [Problem::NoSpot]);
        assert_eq!(found(&one(Step { kind: Kind::Key, ..spot.clone() })), []);
        assert_eq!(found(&one(Step { spot: Some((0, 0)), ..spot })), []);
    }

    #[test]
    fn a_damaged_click_count_is_refused() {
        assert_eq!(found(&one(Step { clicks: 0, ..step() })), [Problem::Clicks]);
        assert_eq!(found(&one(Step { clicks: 9, ..step() })), [Problem::Clicks]);
    }

    #[test]
    fn steps_in_a_list_need_an_end() {
        let wait = Step { id: 2, kind: Kind::Wait, time_ms: 0, ..step() };
        let mut setup =
            Setup { order: vec![Step { times: 0, ..step() }, wait], ..Setup::default() };
        assert_eq!(setup.problems(F6), [(Some(1), Problem::Times), (Some(2), Problem::Time)]);
        setup.order[0].action = Action::Hold;
        setup.order[1].time_ms = 5;
        assert_eq!(found(&setup), [], "a hold uses its time");
    }

    #[test]
    fn groups_need_steps() {
        let mut group = Step { id: 2, kind: Kind::Group, repeats: 0, ..step() };
        assert_eq!(found(&one(group.clone())), [Problem::Repeats, Problem::EmptyGroup]);
        group.repeats = 3;
        group.steps = vec![Step { id: 3, interval_ms: 0, ..step() }];
        assert_eq!(one(group.clone()).problems(F6), [(Some(3), Problem::Interval)]);
        group.steps[0].interval_ms = 50;
        assert_eq!(group.length_ms(), Some(150));
    }

    #[test]
    fn triggers_need_something_to_wait_for() {
        let mut beside = Step { id: 2, begin: Begin::Trigger, until_trigger: true, ..step() };
        let mut setup = Setup { beside: vec![beside.clone()], ..Setup::default() };
        assert_eq!(found(&setup), [Problem::BeginTrigger, Problem::EndTrigger]);
        beside.begin_on.input = Some(Input::Key(F6));
        beside.end_on = Trigger { source: Source::StepEnd, step: Some(9), ..Trigger::default() };
        setup.beside = vec![beside.clone()];
        assert_eq!(found(&setup), [Problem::BeginTriggerIsHotkey, Problem::EndStep]);
        beside.begin_on.input = Some(Input::Button(Button::Left));
        beside.end_on.step = Some(1);
        setup.beside = vec![beside];
        assert_eq!(found(&setup), []);
        assert_eq!(setup.watched(), [Input::Button(Button::Left)]);
        assert!(setup.beside[0].follows_its_own_input(true));
    }

    #[test]
    fn rounds_need_steps_in_order() {
        let beside = vec![Step { begin: Begin::Round, ..step() }];
        let setup = Setup { order: vec![], beside, stop: StopRule::Rounds, ..Setup::default() };
        assert_eq!(found(&setup), [Problem::NoRounds, Problem::NoRounds]);
        let empty = Setup { order: vec![], ..Setup::default() };
        assert_eq!(found(&empty), [Problem::NoSteps]);
    }

    #[test]
    fn the_simple_window_shows_all_there_is() {
        let hotkey = one(step());
        assert!(hotkey.simple().is_some());
        let rounds =
            |rounds, end| Setup { stop: StopRule::Rounds, rounds, ..one(Step { end, ..step() }) };
        assert!(rounds(1, End::Times).simple().is_some());
        assert!(rounds(2, End::Times).simple().is_none());
        assert!(rounds(1, End::Time).simple().is_none());
        let two = Setup { order: vec![step(), Step { id: 2, ..step() }], ..Setup::default() };
        assert!(two.simple().is_none());
    }

    #[test]
    fn steps_in_the_wrong_place_are_refused() {
        let group = |steps| Step { id: 1, kind: Kind::Group, steps, ..step() };
        let inner = Step { id: 2, ..group(vec![Step { id: 3, ..step() }]) };
        assert_eq!(one(group(vec![inner])).problems(F6), [(Some(2), Problem::Misplaced)]);
        let beside = vec![Step { id: 2, kind: Kind::Wait, ..step() }];
        assert_eq!(found(&Setup { beside, ..Setup::default() }), [Problem::Misplaced]);
        let sequence =
            Trigger { source: Source::Sequence, input: Some(step().input()), ..Trigger::default() };
        let waits = Step { end: End::Trigger, end_on: sequence, ..step() };
        assert_eq!(found(&one(waits)), [Problem::EndTrigger]);
    }

    #[test]
    fn a_press_never_takes_more_than_half_its_interval() {
        let press = |interval_ms, clicks| Step { interval_ms, clicks, ..step() }.press_length();
        assert_eq!(press(100, 1), Duration::from_millis(20));
        assert_eq!(press(10, 1), Duration::from_millis(5));
        assert_eq!(press(1, 1), Duration::from_micros(500));
        assert_eq!(press(60, 3), Duration::from_millis(10));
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
