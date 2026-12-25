//! Turns a setup, a clock and the user's input into input commands. All times are counted from the
//! start of the run.

use crate::model::{
    Begin, Button, Edge, End, Input, Key, Kind, Setup, Source, Step, StopRule, Trigger,
};
use serde::{Deserialize, Serialize};
use std::{collections::VecDeque, time::Duration};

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

impl Command {
    pub fn press(input: Input) -> Self {
        match input {
            Input::Button(button) => Command::MouseDown(button),
            Input::Key(key) => Command::KeyDown(key),
        }
    }

    pub fn release(input: Input) -> Self {
        match input {
            Input::Button(button) => Command::MouseUp(button),
            Input::Key(key) => Command::KeyUp(key),
        }
    }

    fn change(self) -> Option<(Input, Edge)> {
        match self {
            Command::MouseDown(button) => Some((Input::Button(button), Edge::Press)),
            Command::MouseUp(button) => Some((Input::Button(button), Edge::Release)),
            Command::KeyDown(key) => Some((Input::Key(key), Edge::Press)),
            Command::KeyUp(key) => Some((Input::Key(key), Edge::Release)),
            Command::MoveTo(..) | Command::MoveBack => None,
        }
    }
}

/// The releases that belong to these presses, last one first.
pub fn releases_of(commands: &[Command]) -> Vec<Command> {
    let pressed = |command: &Command| match command.change() {
        Some((input, Edge::Press)) => Some(Command::release(input)),
        _ => None,
    };
    commands.iter().rev().filter_map(pressed).collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    Send(Vec<Command>),
    /// A press was due, but it wasn't allowed.
    Refused,
    /// Nothing to do before this time.
    WaitUntil(Duration),
    /// Nothing to do until the user does something.
    WaitForUser,
    Done,
}

/// How far a run is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    /// The first round is 1.
    pub round: u64,
    /// The step in order that is busy, and how often it has pressed. A double click is one press.
    pub step: Option<u32>,
    pub count: u64,
    /// The steps at the same time that are busy, and how often they have pressed.
    pub beside: Vec<(u32, u64)>,
    /// Presses by all steps together, since the start.
    pub total: u64,
}

/// Something that a trigger can wait for.
#[derive(Clone, Copy, Debug)]
enum Happening {
    Mine(Input, Edge),
    Sequence(Input, Edge),
    StepStart(u32),
    StepEnd(u32),
}

fn fits(trigger: &Trigger, happening: Happening) -> bool {
    let same = |input, edge| trigger.input == Some(input) && trigger.edge == edge;
    match (trigger.source, happening) {
        (Source::Me, Happening::Mine(input, edge)) => same(input, edge),
        (Source::Sequence, Happening::Sequence(input, edge)) => same(input, edge),
        (Source::StepStart, Happening::StepStart(id)) => trigger.step == Some(id),
        (Source::StepEnd, Happening::StepEnd(id)) => trigger.step == Some(id),
        _ => false,
    }
}

/// The presses of one step, from its start to its end.
#[derive(Clone)]
struct Player {
    step: Step,
    interval: Duration,
    press: Duration,
    start: Duration,
    /// Stops by itself after this many presses.
    limit: Option<u64>,
    down: bool,
    /// Downs and ups done in the current press. 0 between presses.
    edges: u32,
    /// When the last down or up was due, or was done if that was a lot later.
    last: Option<Duration>,
    /// When the next press is due. Always a whole number of intervals from the start, so that a
    /// run never drifts.
    slot: Duration,
    count: u64,
}

impl Player {
    fn new(step: Step, start: Duration, limit: Option<u64>) -> Self {
        Self {
            interval: step.interval(),
            press: step.press_length(),
            step,
            start,
            limit,
            down: false,
            edges: 0,
            last: None,
            slot: start,
            count: 0,
        }
    }

    fn is_complete(&self) -> bool {
        self.edges == 0 && self.limit.is_some_and(|limit| self.count >= limit)
    }

    fn due(&self) -> Option<Duration> {
        if self.step.holds() {
            return (!self.down).then_some(self.start);
        }
        let after_last = self.last.map_or(self.start, |last| last + self.press);
        match self.edges {
            0 if self.is_complete() => None,
            0 => Some(after_last.max(self.slot)),
            _ => Some(after_last),
        }
    }

    /// Does what is due.
    fn act(&mut self, now: Duration) -> Vec<Command> {
        if self.step.holds() {
            // Also when it goes down again after a pause.
            self.count = 1;
            return self.go_down();
        }
        let due = self.due().unwrap_or(now);
        // A timer that is a little late must not push back the rest. After a real stall the
        // schedule starts again from now, so that nothing is pressed or released too soon.
        let at = if now.saturating_sub(due) < self.press / 2 { due } else { now };
        self.last = Some(at);
        if self.edges == 0 {
            self.count += 1;
            let nanos = self.interval.as_nanos();
            let slots = at.saturating_sub(self.start).as_nanos() / nanos + 1;
            self.slot = self.start + Duration::from_nanos((slots * nanos) as u64);
        }
        self.edges += 1;
        if !self.down {
            return self.go_down();
        }
        if self.edges == 2 * self.step.clicks_per_press() {
            return self.abort(at);
        }
        self.down = false;
        self.ups()
    }

    /// Ends the current press, and returns what releases it.
    fn abort(&mut self, now: Duration) -> Vec<Command> {
        let mut commands = if self.down { self.ups() } else { vec![] };
        if self.step.place().is_some() && (self.down || self.edges > 0) {
            commands.push(Command::MoveBack);
        }
        if self.edges > 0 {
            self.last = Some(now);
        }
        self.down = false;
        self.edges = 0;
        commands
    }

    fn go_down(&mut self) -> Vec<Command> {
        self.down = true;
        let first = self.edges <= 1;
        let place = self.step.place().filter(|_| first).map(|(x, y)| Command::MoveTo(x, y));
        place.into_iter().chain(self.step.inputs().into_iter().map(Command::press)).collect()
    }

    fn ups(&self) -> Vec<Command> {
        self.step.inputs().into_iter().rev().map(Command::release).collect()
    }
}

/// Who holds what. The steps in order are player 0, the others come after it.
#[derive(Default)]
struct Hands {
    held: Vec<(Input, usize)>,
    /// Who has the cursor at a spot.
    cursor: Option<usize>,
}

impl Hands {
    /// One player at a time uses the cursor at a spot. Clicks where the cursor is go together.
    fn allow(&self, player: usize, step: &Step) -> bool {
        if step.kind != Kind::Mouse {
            return true;
        }
        let others_click =
            self.held.iter().any(|(i, by)| *by != player && matches!(i, Input::Button(_)));
        self.cursor.is_none_or(|by| by == player) && (step.place().is_none() || !others_click)
    }

    /// Leaves out presses of what is already held, and releases of what someone else still holds.
    fn pass(&mut self, player: usize, commands: Vec<Command>) -> Vec<Command> {
        commands.into_iter().filter(|command| self.pass_one(player, *command)).collect()
    }

    fn pass_one(&mut self, player: usize, command: Command) -> bool {
        match command.change() {
            None => {
                let moves = matches!(command, Command::MoveTo(..));
                self.cursor = moves.then_some(player);
                true
            }
            Some((input, Edge::Press)) => {
                self.held.push((input, player));
                self.held.iter().filter(|(held, _)| *held == input).count() == 1
            }
            Some((input, Edge::Release)) => {
                if let Some(at) = self.held.iter().position(|held| *held == (input, player)) {
                    self.held.remove(at);
                }
                !self.held.iter().any(|(held, _)| *held == input)
            }
        }
    }
}

/// The step in order that is busy.
struct Current {
    step: Step,
    start: Duration,
    player: Option<Player>,
}

struct Beside {
    step: Step,
    player: Option<Player>,
}

enum Act {
    /// The step in order is over.
    Finish,
    Play(usize),
}

pub struct Engine {
    setup: Setup,
    hands: Hands,
    current: Option<Current>,
    beside: Vec<Beside>,
    /// Which step is busy, which one in it if it is a group, and how often the group is done.
    at: (usize, usize, u32),
    round: u64,
    total: u64,
    happened: VecDeque<(Happening, bool)>,
    begun: bool,
    paused: Duration,
    paused_since: Option<Duration>,
    /// The last press that `next` returned, until it is called again.
    pressed: Option<Pressed>,
    done: bool,
}

/// What a press changed, for when it turns out not to have been sent.
struct Pressed {
    who: usize,
    /// It was counted when it went down first, not when it went down again after a pause.
    counted: bool,
    /// How many triggers were told about it.
    told: usize,
}

impl Engine {
    pub fn new(setup: Setup) -> Self {
        let beside = setup.beside.iter().map(|s| Beside { step: s.clone(), player: None });
        Self {
            beside: beside.collect(),
            setup,
            hands: Hands::default(),
            current: None,
            at: (0, 0, 0),
            round: 0,
            total: 0,
            happened: VecDeque::new(),
            begun: false,
            paused: Duration::ZERO,
            paused_since: None,
            pressed: None,
            done: false,
        }
    }

    /// The user pressed or released something.
    pub fn input(&mut self, input: Input, edge: Edge) {
        let paused = self.paused_since.is_some();
        self.happened.push_back((Happening::Mine(input, edge), paused));
    }

    /// What to do at `now`. Call it again right after a `Send`, at the time of a `WaitUntil`, and
    /// after `input`. `allow` is asked right before each press.
    pub fn next(&mut self, now: Duration, allow: &mut dyn FnMut(&Step) -> bool) -> Next {
        self.pressed = None;
        loop {
            if self.done {
                return Next::Done;
            }
            if self.paused_since.is_some() {
                return Next::WaitForUser;
            }
            let now = now.saturating_sub(self.paused);
            let end = (self.setup.stop == StopRule::Time)
                .then(|| Duration::from_millis(self.setup.time_ms.into()));
            if end.is_some_and(|end| now >= end) {
                return self.finish();
            }
            if !self.begun {
                self.begun = true;
                self.start_beside(Begin::Run, Duration::ZERO);
                self.start_round(Duration::ZERO);
            }
            if let Some((happening, was_paused)) = self.happened.pop_front() {
                let commands = self.react(happening, was_paused, now);
                if !commands.is_empty() {
                    return Next::Send(commands);
                }
                continue;
            }
            let commands = match self.soonest() {
                Some((due, act)) if due <= now => match act {
                    Act::Finish => {
                        // On time, or a little late: the next step starts on the beat.
                        let late = now - due > Duration::from_millis(5);
                        self.next_step(if late { now } else { due })
                    }
                    Act::Play(who) => {
                        let Some(player) = self.player(who) else { continue };
                        let presses = !player.down;
                        if presses && !allow(&player.step) {
                            return Next::Refused;
                        }
                        let before = player.count;
                        let commands = player.act(now);
                        // Also for the second click of a double click, which starts again.
                        let counted = player.count > before || player.edges > 0;
                        self.total += player.count - before;
                        let told = if who == 0 { self.tell(&commands, false) } else { 0 };
                        self.pressed = presses.then_some(Pressed { who, counted, told });
                        self.hands.pass(who, commands)
                    }
                },
                soonest => {
                    let due = soonest.map(|(due, _)| due);
                    let next = end.map_or(due, |end| Some(due.map_or(end, |due| due.min(end))));
                    return next.map_or(Next::WaitForUser, |t| Next::WaitUntil(t + self.paused));
                }
            };
            if !commands.is_empty() {
                return Next::Send(commands);
            }
        }
    }

    /// Ends the run, and says what to release.
    pub fn stop(&mut self) -> Vec<Command> {
        self.done = true;
        self.release(Duration::ZERO)
    }

    /// The press that `next` just returned was not sent. It is taken back, and everything pauses.
    pub fn refuse(&mut self, now: Duration) {
        if let Some(Pressed { who, counted, told }) = self.pressed.take() {
            self.happened.truncate(self.happened.len().saturating_sub(told));
            let at = now.saturating_sub(self.paused);
            if let Some(player) = self.player(who) {
                let releases = player.abort(at);
                player.slot = at;
                if counted {
                    player.count -= 1;
                    self.total -= 1;
                }
                self.hands.pass(who, releases);
            }
        }
        self.pause(now);
    }

    /// Releases everything and stops the clock.
    pub fn pause(&mut self, now: Duration) -> Vec<Command> {
        if self.done || self.paused_since.is_some() {
            return vec![];
        }
        self.paused_since = Some(now);
        self.release(now.saturating_sub(self.paused))
    }

    pub fn resume(&mut self, now: Duration) {
        if let Some(since) = self.paused_since.take() {
            self.paused += now.saturating_sub(since);
        }
    }

    pub fn is_paused(&self) -> bool {
        self.paused_since.is_some()
    }

    pub fn progress(&self) -> Progress {
        let count = |player: &Player| player.count;
        Progress {
            total: self.total,
            round: self.round,
            step: self.current.as_ref().map(|current| current.step.id),
            count: self.current.as_ref().and_then(|c| c.player.as_ref()).map_or(0, count),
            beside: self
                .beside
                .iter()
                .filter_map(|b| b.player.as_ref().map(|player| (b.step.id, player.count)))
                .collect(),
        }
    }

    /// The steps that hold something down now.
    pub fn holding(&self) -> impl Iterator<Item = &Step> {
        let order = self.current.iter().filter_map(|current| current.player.as_ref());
        let beside = self.beside.iter().filter_map(|beside| beside.player.as_ref());
        order.chain(beside).filter(|player| player.down).map(|player| &player.step)
    }

    fn finish(&mut self) -> Next {
        let releases = self.stop();
        if releases.is_empty() { Next::Done } else { Next::Send(releases) }
    }

    fn player(&mut self, who: usize) -> Option<&mut Player> {
        match who {
            0 => self.current.as_mut()?.player.as_mut(),
            _ => self.beside.get_mut(who - 1)?.player.as_mut(),
        }
    }

    fn release(&mut self, now: Duration) -> Vec<Command> {
        let mut commands = vec![];
        for who in 0..=self.beside.len() {
            if let Some(player) = self.player(who) {
                let releases = player.abort(now);
                if who == 0 {
                    // Steps that go on until this release have to end, but none starts.
                    self.tell(&releases, true);
                }
                commands.extend(self.hands.pass(who, releases));
            }
        }
        commands
    }

    /// Triggers can wait for what the steps in order press. Returns how many things were told.
    fn tell(&mut self, commands: &[Command], paused: bool) -> usize {
        let before = self.happened.len();
        for (input, edge) in commands.iter().filter_map(|command| command.change()) {
            self.happened.push_back((Happening::Sequence(input, edge), paused));
        }
        self.happened.len() - before
    }

    /// Starts and ends the steps that wait for this. Nothing starts because of something that
    /// happened during a pause.
    fn react(&mut self, happening: Happening, paused: bool, now: Duration) -> Vec<Command> {
        let mut commands = vec![];
        for (i, beside) in self.beside.iter_mut().enumerate() {
            let step = &beside.step;
            if let Some(player) = &mut beside.player {
                if step.until_trigger && fits(&step.end_on, happening) {
                    let releases = player.abort(now);
                    commands.extend(self.hands.pass(i + 1, releases));
                    beside.player = None;
                }
            } else if !paused && step.begin == Begin::Trigger && fits(&step.begin_on, happening) {
                beside.player = Some(Player::new(step.clone(), now, None));
            }
        }
        // Only the user can end a step in order. It would be ending itself otherwise.
        let ends = |current: &Current| {
            matches!(happening, Happening::Mine(..))
                && current.step.ends() == End::Trigger
                && fits(&current.step.end_on, happening)
        };
        if self.current.as_ref().is_some_and(ends) {
            commands.extend(self.next_step(now));
        }
        commands
    }

    fn start_beside(&mut self, begin: Begin, now: Duration) {
        for beside in &mut self.beside {
            if beside.step.begin == begin && beside.player.is_none() {
                beside.player = Some(Player::new(beside.step.clone(), now, None));
            }
        }
    }

    fn start_round(&mut self, now: Duration) {
        if !self.setup.order.is_empty() {
            self.round += 1;
            self.start_beside(Begin::Round, now);
            self.start_step(now);
        }
    }

    fn start_step(&mut self, now: Duration) {
        let step = &self.setup.order[self.at.0];
        let step = if step.kind == Kind::Group { &step.steps[self.at.1] } else { step }.clone();
        let limit = (step.ends() == End::Times && !self.setup.is_endless())
            .then_some(u64::from(step.times));
        self.happened.push_back((Happening::StepStart(step.id), false));
        let player = step.presses().then(|| Player::new(step.clone(), now, limit));
        self.current = Some(Current { step, start: now, player });
    }

    /// Ends the step in order and starts the one after it.
    fn next_step(&mut self, now: Duration) -> Vec<Command> {
        let Some(mut current) = self.current.take() else { return vec![] };
        let mut commands = vec![];
        if let Some(player) = &mut current.player {
            let releases = player.abort(now);
            self.tell(&releases, false);
            commands = self.hands.pass(0, releases);
        }
        self.happened.push_back((Happening::StepEnd(current.step.id), false));
        if self.is_last() {
            commands.extend(self.stop());
            return commands;
        }
        let step = &self.setup.order[self.at.0];
        let (step_at, inner, done) = self.at;
        self.at = if step.kind != Kind::Group {
            (step_at + 1, 0, 0)
        } else if inner + 1 < step.steps.len() {
            (step_at, inner + 1, done)
        } else if done + 1 < step.repeats {
            (step_at, 0, done + 1)
        } else {
            (step_at + 1, 0, 0)
        };
        if self.at.0 == self.setup.order.len() {
            self.at = (0, 0, 0);
            self.start_round(now);
        } else {
            self.start_step(now);
        }
        commands
    }

    /// Whether the run is over after the current step.
    fn is_last(&self) -> bool {
        let (step_at, inner, done) = self.at;
        let step = &self.setup.order[step_at];
        let group_ends =
            step.kind != Kind::Group || inner + 1 == step.steps.len() && done + 1 >= step.repeats;
        self.setup.stop == StopRule::Rounds
            && self.round >= self.setup.rounds.into()
            && step_at + 1 == self.setup.order.len()
            && group_ends
    }

    /// What has to be done first, and when. Clicks that have to wait for the cursor are left out.
    fn soonest(&self) -> Option<(Duration, Act)> {
        let mut soonest: Option<(Duration, Act)> = None;
        let mut offer = |due: Option<Duration>, act: Act| {
            if let Some(due) = due
                && soonest.as_ref().is_none_or(|(first, _)| due < *first)
            {
                soonest = Some((due, act));
            }
        };
        if let Some(current) = &self.current {
            offer(self.end_of(current), Act::Finish);
        }
        let order = self.current.as_ref().and_then(|current| current.player.as_ref());
        let beside = self.beside.iter().map(|beside| beside.player.as_ref());
        for (who, player) in std::iter::once(order).chain(beside).enumerate() {
            if let Some(player) = player
                && (player.down || self.hands.allow(who, &player.step))
            {
                offer(player.due(), Act::Play(who));
            }
        }
        soonest
    }

    fn end_of(&self, current: &Current) -> Option<Duration> {
        if self.setup.is_endless() {
            return None;
        }
        match current.step.ends() {
            End::Trigger => None,
            End::Time => Some(current.start + Duration::from_millis(current.step.time_ms.into())),
            End::Times => {
                let player = current.player.as_ref().filter(|player| player.is_complete())?;
                let released = player.last.unwrap_or(current.start);
                // Nothing comes after the last step, so it doesn't wait for its interval to pass.
                let whole = current.start + player.interval * current.step.times;
                Some(if self.is_last() { released } else { whole.max(released) })
            }
        }
    }
}

#[cfg(test)]
mod tests;
