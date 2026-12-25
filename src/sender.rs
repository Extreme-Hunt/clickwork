//! What is down because of Clickwork, and what may be pressed and released. It never releases a key
//! that the user holds.

use crate::{
    engine::{Command, releases_of},
    model::{Input, Key, Step},
    platform::{Raw, System},
};

/// A fixed spot, and where the cursor was before.
#[derive(Clone, Copy)]
struct Visit {
    spot: (i32, i32),
    before: (i32, i32),
}

/// Releases whatever it still holds when it is dropped, also in a panic.
pub struct Sender<S: System> {
    pub system: S,
    visit: Option<Visit>,
    /// What is down because of us.
    down: Vec<Command>,
    /// The part of `down` that the system has reported as down since we pressed it.
    seen: Vec<Input>,
    /// Keys and buttons to press and release although the user holds them.
    shared: Vec<Input>,
}

impl<S: System> Sender<S> {
    pub fn new(system: S) -> Self {
        Self { system, visit: None, down: vec![], seen: vec![], shared: vec![] }
    }

    /// Steps that go on while the user holds a key may press that key as well.
    pub fn share(&mut self, inputs: Vec<Input>) {
        self.shared = inputs;
    }

    /// Sends everything at once, in order. Returns false if the system took nothing.
    ///
    /// A key or button that the user holds is left alone: it isn't pressed, and never released.
    /// Except those of `share`.
    pub fn send(&mut self, commands: &[Command]) -> bool {
        let system = &self.system;
        let mut down = self.down.clone();
        let mut visit = self.visit;
        let mut events = vec![];
        for command in commands {
            match *command {
                Command::MoveTo(x, y) => {
                    let before = visit.map(|v| v.before).or_else(|| system.cursor());
                    visit = Some(Visit { spot: (x, y), before: before.unwrap_or((x, y)) });
                    events.push(Raw::Move(x, y));
                }
                Command::MoveBack => {
                    if let Some(visit) = visit.take() {
                        events.push(Raw::Move(visit.before.0, visit.before.1));
                    }
                }
                Command::MouseDown(button) => {
                    let input = Input::Button(button);
                    let shared = self.shared.contains(&input);
                    let in_use = system.is_down(input);
                    if in_use && shared {
                        events.push(Raw::Release(input));
                    }
                    if !in_use || shared {
                        events.extend(visit.map(|v| Raw::Move(v.spot.0, v.spot.1)));
                        events.push(Raw::Press(input));
                        down.push(*command);
                    }
                }
                Command::KeyDown(key) => {
                    let input = Input::Key(key);
                    let shared = self.shared.contains(&input);
                    if shared && system.is_down(input) {
                        events.push(Raw::Release(input));
                    }
                    if shared || !self.user_holds(key) {
                        events.push(Raw::Press(input));
                        down.push(*command);
                    }
                }
                Command::MouseUp(button) => {
                    if take(&mut down, Command::MouseDown(button)) {
                        // The user may have moved the mouse meanwhile.
                        events.extend(visit.map(|v| Raw::Move(v.spot.0, v.spot.1)));
                        events.push(Raw::Release(Input::Button(button)));
                    }
                }
                Command::KeyUp(key) => {
                    let input = Input::Key(key);
                    let shared = self.shared.contains(&input);
                    if take(&mut down, Command::KeyDown(key))
                        && (shared || !system.pressed_by_user(key))
                    {
                        events.push(Raw::Release(input));
                    }
                }
            }
        }
        if !events.is_empty() && !system.send(&events) {
            return false;
        }
        self.down = down;
        self.visit = visit;
        let changed = |input: &Input| {
            events
                .iter()
                .any(|event| matches!(event, Raw::Press(i) | Raw::Release(i) if i == input))
        };
        self.seen.retain(|input| !changed(input));
        true
    }

    fn user_holds(&self, key: Key) -> bool {
        self.system.user_holds(key)
    }

    /// Whether the user is holding what this step presses.
    pub fn in_use(&self, step: &Step) -> bool {
        let input = step.input();
        if self.shared.contains(&input) || self.down.contains(&Command::press(input)) {
            return false;
        }
        match input {
            Input::Button(_) => self.system.is_down(input),
            Input::Key(key) => self.user_holds(key),
        }
    }

    /// Whether what this step holds was let go by a tap of the user.
    ///
    /// Only what has been seen down can be lost. The system may never report some keys as down, for
    /// example when another program remaps them, and those would be pressed again and again.
    pub fn lost(&mut self, step: &Step) -> bool {
        let mut lost = false;
        for input in step.inputs() {
            if !self.down.contains(&Command::press(input)) {
                continue;
            }
            let seen = self.seen.contains(&input);
            if !self.system.is_down(input) {
                lost |= seen;
            } else if !seen {
                self.seen.push(input);
            }
        }
        lost
    }

    /// The fixed spot that is being clicked now.
    pub fn spot(&self) -> Option<(i32, i32)> {
        self.visit.map(|visit| visit.spot)
    }

    /// Whether something is still down because of us.
    pub fn holds_anything(&self) -> bool {
        !self.down.is_empty() || self.visit.is_some()
    }

    /// What releases everything that is down because of us.
    pub fn releases(&self) -> Vec<Command> {
        let mut releases = releases_of(&self.down);
        releases.push(Command::MoveBack);
        releases
    }

    /// The same without what `keep` holds, and without moving the cursor away from it.
    pub fn releases_except(&self, keep: &[Input]) -> Vec<Command> {
        let mut releases = self.releases();
        releases.retain(|command| match command {
            Command::MoveBack => !keep.iter().any(|input| matches!(input, Input::Button(_))),
            _ => !keep.iter().any(|input| Command::release(*input) == *command),
        });
        releases
    }

    /// Takes over what a run that was cut off left down, given what would have released it.
    pub fn adopt(&mut self, releases: &[Command]) {
        for command in releases.iter().rev() {
            let (input, by_user) = match *command {
                Command::MouseUp(button) => (Input::Button(button), false),
                Command::KeyUp(key) => (Input::Key(key), self.system.pressed_by_user(key)),
                _ => continue,
            };
            let press = Command::press(input);
            if !by_user && self.system.is_down(input) && !self.down.contains(&press) {
                self.down.push(press);
            }
        }
    }
}

impl<S: System> Drop for Sender<S> {
    fn drop(&mut self) {
        self.send(&self.releases());
    }
}

fn take(down: &mut Vec<Command>, command: Command) -> bool {
    let at = down.iter().position(|c| *c == command);
    at.map(|at| down.remove(at)).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        model::{Action, Button, Combo, Kind},
        platform::fake::Fake,
    };
    use Command::*;

    const A: Key = Key::new(0x1E);
    const B: Key = Key::new(0x30);
    const LEFT: Input = Input::Button(Button::Left);

    fn hold(key: Key) -> Step {
        Step { kind: Kind::Key, action: Action::Hold, combo: Combo::plain(key), ..Step::default() }
    }

    #[test]
    fn a_release_that_was_refused_is_told_from_what_is_still_held() {
        let mut sender = Sender::new(Fake::default());
        assert!(sender.send(&[KeyDown(A), KeyDown(B)]));
        assert_eq!(sender.releases_except(&[]), [KeyUp(B), KeyUp(A), MoveBack]);
        assert_eq!(sender.releases_except(&[Input::Key(A), LEFT]), [KeyUp(B)]);
        sender.system.refuses(true);
        assert!(!sender.send(&[KeyUp(A)]));
        assert!(sender.holds_anything(), "it is still down");
        sender.system.refuses(false);
        assert!(sender.send(&sender.releases()));
        assert!(!sender.holds_anything());
    }

    #[test]
    fn what_the_user_holds_is_never_pressed_or_released() {
        let mut sender = Sender::new(Fake::default());
        sender.system.user(Input::Key(A), true);
        assert!(sender.in_use(&hold(A)) && !sender.in_use(&hold(B)));
        sender.send(&[KeyDown(A), KeyUp(A)]);
        assert_eq!(sender.system.take_sent(), []);
        // The user takes hold of a key that was down already.
        sender.send(&[KeyDown(B)]);
        sender.system.user(Input::Key(B), true);
        sender.send(&[KeyUp(B)]);
        assert_eq!(sender.system.take_sent(), [Raw::Press(Input::Key(B))]);
        assert!(!sender.holds_anything());
        // Unless a step goes on while the user holds that same key.
        sender.share(vec![Input::Key(A)]);
        sender.send(&[KeyDown(A), KeyUp(A)]);
        let a = Input::Key(A);
        assert_eq!(sender.system.take_sent(), [Raw::Release(a), Raw::Press(a), Raw::Release(a)]);
    }

    #[test]
    fn a_click_ends_at_its_spot_and_the_cursor_goes_back() {
        let mut sender = Sender::new(Fake::default());
        sender.system.move_cursor(5, 6);
        sender.send(&[MoveTo(100, 100), MouseDown(Button::Left)]);
        sender.system.move_cursor(40, 40);
        sender.send(&[MouseUp(Button::Left), MoveBack]);
        let expected = [
            Raw::Move(100, 100),
            Raw::Move(100, 100),
            Raw::Press(LEFT),
            Raw::Move(100, 100),
            Raw::Release(LEFT),
            Raw::Move(5, 6),
        ];
        assert_eq!(sender.system.take_sent(), expected);
    }

    #[test]
    fn only_a_hold_that_was_seen_down_can_be_lost() {
        let mut sender = Sender::new(Fake::default());
        sender.send(&[KeyDown(A)]);
        assert!(!sender.lost(&hold(A)));
        // The user taps it.
        sender.system.user(Input::Key(A), true);
        sender.system.user(Input::Key(A), false);
        assert!(sender.lost(&hold(A)));
        // Another keyboard layout or a tool that remaps keys: it never looks down.
        sender.system.hides(Input::Key(B));
        sender.send(&[KeyDown(B)]);
        for _ in 0..3 {
            assert!(!sender.lost(&hold(B)));
        }
    }

    #[test]
    fn a_new_hold_has_to_be_seen_down_again() {
        let mut sender = Sender::new(Fake::default());
        sender.send(&[KeyDown(A)]);
        assert!(!sender.lost(&hold(A)));
        sender.send(&[KeyUp(A)]);
        // Another app comes to the front, with another keyboard layout.
        sender.system.hides(Input::Key(A));
        sender.send(&[KeyDown(A)]);
        assert!(!sender.lost(&hold(A)));
    }

    #[test]
    fn only_what_is_really_down_is_taken_over_after_a_crash() {
        let fake = Fake::default();
        fake.left_down(&[Input::Key(A), LEFT]);
        fake.user(Input::Key(B), true);
        let mut sender = Sender::new(fake);
        let nothing = KeyUp(Key::new(0x2E));
        sender.adopt(&[MouseUp(Button::Left), KeyUp(A), KeyUp(B), nothing]);
        assert_eq!(sender.releases(), [MouseUp(Button::Left), KeyUp(A), MoveBack]);
    }
}
