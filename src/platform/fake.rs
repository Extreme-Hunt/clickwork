//! A system for tests. Nothing is really pressed, and waiting takes no time.

use super::{Blocked, Raw, System};
use crate::model::{Input, Key, Step};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    time::{Duration, Instant},
};

type Happening = (Duration, Box<dyn Fn(&Fake)>);

pub struct Fake {
    begin: Instant,
    now: Cell<Duration>,
    /// What happens at which time, in order.
    script: RefCell<VecDeque<Happening>>,
    sent: RefCell<Vec<(Duration, Raw)>>,
    down: RefCell<Vec<Input>>,
    by_user: RefCell<Vec<Input>>,
    hidden: RefCell<Vec<Input>>,
    missed: RefCell<Vec<Input>>,
    cursor: Cell<(i32, i32)>,
    refuses: Cell<bool>,
    /// It doesn't take a press of this.
    refuses_press: Cell<Option<Input>>,
    ignores: Cell<bool>,
    blocked: Cell<Option<Blocked>>,
    /// The same for the steps that press this, and whether it is only for a moment.
    blocked_step: Cell<Option<(Input, Blocked, bool)>>,
    pub waits: Cell<u32>,
}

impl Default for Fake {
    fn default() -> Self {
        Self {
            begin: Instant::now(),
            now: Cell::default(),
            script: RefCell::default(),
            sent: RefCell::default(),
            down: RefCell::default(),
            by_user: RefCell::default(),
            hidden: RefCell::default(),
            missed: RefCell::default(),
            cursor: Cell::default(),
            refuses: Cell::default(),
            refuses_press: Cell::default(),
            ignores: Cell::default(),
            blocked: Cell::default(),
            blocked_step: Cell::default(),
            waits: Cell::default(),
        }
    }
}

impl Fake {
    /// Lets something happen at this time. Call it in the order of time.
    pub fn at(&self, ms: u64, action: impl Fn(&Fake) + 'static) {
        self.script.borrow_mut().push_back((Duration::from_millis(ms), Box::new(action)));
    }

    /// The user presses or releases something.
    pub fn user(&self, input: Input, down: bool) {
        for list in [&self.down, &self.by_user] {
            list.borrow_mut().retain(|i| *i != input);
            if down {
                list.borrow_mut().push(input);
            }
        }
    }

    /// The user lets go while nobody can see it.
    pub fn user_lets_go_unseen(&self, input: Input) {
        self.user(input, false);
        self.missed.borrow_mut().push(input);
    }

    pub fn left_down(&self, inputs: &[Input]) {
        self.down.borrow_mut().extend(inputs);
    }

    /// This one never looks down.
    pub fn hides(&self, input: Input) {
        self.hidden.borrow_mut().push(input);
    }

    pub fn move_cursor(&self, x: i32, y: i32) {
        self.cursor.set((x, y));
    }

    /// It takes no input at all.
    pub fn refuses(&self, refuses: bool) {
        self.refuses.set(refuses);
    }

    pub fn refuse_press(&self, input: Option<Input>) {
        self.refuses_press.set(input);
    }

    /// An administrator window is in front, which ignores releases.
    pub fn set_ignores(&self, ignores: bool) {
        self.ignores.set(ignores);
    }

    pub fn block(&self, blocked: Option<Blocked>) {
        self.blocked.set(blocked);
    }

    pub fn block_step(&self, input: Input, blocked: Blocked, once: bool) {
        self.blocked_step.set(Some((input, blocked, once)));
    }

    pub fn is_held(&self, input: Input) -> bool {
        self.down.borrow().contains(&input)
    }

    /// What was sent, without when.
    pub fn take_sent(&self) -> Vec<Raw> {
        self.sent.take().into_iter().map(|(_, raw)| raw).collect()
    }

    /// Presses and releases, and after how many milliseconds.
    pub fn take_presses(&self) -> Vec<(u64, Raw)> {
        let sent = self.sent.take().into_iter();
        let sent = sent.filter(|(_, raw)| !matches!(raw, Raw::Move(..)));
        sent.map(|(time, raw)| (time.as_millis() as u64, raw)).collect()
    }

    /// Goes to this time, or to the next thing that happens if that is sooner.
    fn go_on(&self, until: Option<Duration>) {
        self.waits.set(self.waits.get() + 1);
        assert!(self.waits.get() < 100_000, "waits again and again");
        let mut script = self.script.borrow_mut();
        let next = script.front().map(|(time, _)| *time);
        match (next, until) {
            (Some(next), until) if until.is_none_or(|until| next <= until) => {
                self.now.set(next.max(self.now.get()));
                let action = script.pop_front().map(|(_, action)| action);
                drop(script);
                if let Some(action) = action {
                    action(self);
                }
            }
            (_, Some(until)) => self.now.set(until),
            (_, None) => panic!("waits for ever"),
        }
    }
}

impl System for Fake {
    fn send(&self, events: &[Raw]) -> bool {
        let press = self.refuses_press.get().map(Raw::Press);
        if self.refuses.get() || events.iter().any(|event| Some(*event) == press) {
            return false;
        }
        assert!(self.sent.borrow().len() < 100_000, "presses again and again");
        for event in events {
            self.sent.borrow_mut().push((self.now.get(), *event));
            let mut down = self.down.borrow_mut();
            match *event {
                Raw::Move(x, y) => self.cursor.set((x, y)),
                Raw::Press(input) => down.push(input),
                Raw::Release(input) => down.retain(|i| *i != input),
            }
        }
        true
    }

    fn is_down(&self, input: Input) -> bool {
        self.is_held(input) && !self.hidden.borrow().contains(&input)
    }

    fn pressed_by_user(&self, key: Key) -> bool {
        self.by_user.borrow().contains(&Input::Key(key))
    }

    fn user_holds(&self, key: Key) -> bool {
        self.pressed_by_user(key) && self.is_down(Input::Key(key))
    }

    fn cursor(&self) -> Option<(i32, i32)> {
        Some(self.cursor.get())
    }

    fn blocked(&mut self, step: &Step) -> Option<Blocked> {
        if let Some((input, blocked, once)) = self.blocked_step.get()
            && input == step.input()
        {
            self.blocked_step.set(self.blocked_step.get().filter(|_| !once));
            return Some(blocked);
        }
        self.blocked.get()
    }

    fn ignores(&mut self, _: Option<(i32, i32)>) -> bool {
        self.ignores.get()
    }

    fn run_started(&self, _: Vec<Input>) {}

    fn run_ended(&self) {}

    fn missed_releases(&self) -> Vec<Input> {
        self.missed.take()
    }

    fn now(&self) -> Instant {
        self.begin + self.now.get()
    }

    fn wait(&self, time: Duration) {
        self.go_on(Some(self.now.get() + time));
    }

    fn wait_for_alarm(&self) {
        self.go_on(None);
    }
}
