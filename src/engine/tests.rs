use super::*;
use crate::model::{Action, Combo};
use Command::*;

const E: Key = Key::new(0x12);
const F: Key = Key::new(0x21);
const CTRL: Key = Key::new(0x1D);
const LEFT: Button = Button::Left;
const RIGHT: Button = Button::Right;

fn ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

fn yes(_: &Step) -> bool {
    true
}

type Sent = Vec<(u64, Vec<Command>)>;

/// Runs with a perfect clock, and lists what was sent and when.
fn play(engine: &mut Engine, from: u64, until: u64) -> Sent {
    let mut now = ms(from);
    let mut sent = vec![];
    loop {
        match engine.next(now, &mut yes) {
            Next::Send(commands) => sent.push((now.as_millis() as u64, commands)),
            Next::WaitUntil(time) if time > ms(until) => return sent,
            Next::WaitUntil(time) => {
                assert!(time > now, "waits for a time in the past");
                now = time;
            }
            Next::Refused => panic!("nothing is refused here"),
            Next::WaitForUser | Next::Done => return sent,
        }
    }
}

fn play_all(setup: Setup) -> Sent {
    let mut engine = Engine::new(setup);
    let sent = play(&mut engine, 0, 99_999);
    assert_eq!(engine.next(ms(99_999), &mut yes), Next::Done);
    sent
}

/// What is still down after these commands. Panics on a release of something that isn't down, a
/// second press, and a click while the cursor belongs to another one.
fn held(sent: impl IntoIterator<Item = Command>) -> Vec<Command> {
    let mut down: Vec<Command> = vec![];
    for command in sent {
        match command {
            MouseDown(_) | KeyDown(_) => {
                assert!(!down.contains(&command), "{command:?} twice");
                down.push(command);
            }
            MoveTo(..) => {
                let busy = |c: &Command| matches!(c, MoveTo(..) | MouseDown(_));
                assert!(!down.iter().any(busy), "the cursor is in use: {down:?}");
                down.push(command);
            }
            MouseUp(b) => remove(&mut down, MouseDown(b)),
            KeyUp(k) => remove(&mut down, KeyDown(k)),
            MoveBack => {
                let before = down.len();
                down.retain(|c| !matches!(c, MoveTo(..)));
                assert_eq!(down.len() + 1, before, "moved back without a move");
            }
        }
    }
    down
}

fn remove(down: &mut Vec<Command>, command: Command) {
    let at = down.iter().position(|c| *c == command);
    down.remove(at.unwrap_or_else(|| panic!("released {command:?}, which was not down")));
}

fn all(sent: Sent) -> Vec<Command> {
    sent.into_iter().flat_map(|(_, c)| c).collect()
}

fn step() -> Step {
    Step::default()
}

fn key(id: u32, key: Key) -> Step {
    Step { id, kind: Kind::Key, combo: Combo::plain(key), ..step() }
}

fn wait(id: u32, time_ms: u32) -> Step {
    Step { id, kind: Kind::Wait, time_ms, ..step() }
}

/// The only step, until the run stops.
fn endless(step: Step) -> Setup {
    Setup { order: vec![step], ..Setup::default() }
}

fn rounds(rounds: u32, order: Vec<Step>) -> Setup {
    Setup { order, stop: StopRule::Rounds, rounds, ..Setup::default() }
}

fn times(times: u32, step: Step) -> Setup {
    rounds(1, vec![Step { times, ..step }])
}

fn for_ms(time_ms: u32, step: Step) -> Setup {
    Setup { stop: StopRule::Time, time_ms, ..endless(step) }
}

fn click(button: Button, at: u64, length: u64) -> [(u64, Vec<Command>); 2] {
    [(at, vec![MouseDown(button)]), (at + length, vec![MouseUp(button)])]
}

fn left(at: u64, length: u64) -> [(u64, Vec<Command>); 2] {
    click(LEFT, at, length)
}

fn tap(key: Key, at: u64, length: u64) -> [(u64, Vec<Command>); 2] {
    [(at, vec![KeyDown(key)]), (at + length, vec![KeyUp(key)])]
}

fn on(input: Input, edge: Edge) -> Trigger {
    Trigger { edge, input: Some(input), ..Trigger::default() }
}

// ---- One step ----

#[test]
fn clicks_on_the_beat() {
    let mut engine = Engine::new(endless(step()));
    assert_eq!(play(&mut engine, 0, 250), [left(0, 20), left(100, 20), left(200, 20)].concat());
    assert_eq!(engine.progress().count, 3);
    assert_eq!(engine.progress().round, 1);
}

#[test]
fn stops_after_a_number_of_times() {
    assert_eq!(play_all(times(2, step())), [left(0, 20), left(100, 20)].concat());
}

#[test]
fn stops_after_a_time_even_in_the_middle_of_a_press() {
    assert_eq!(play_all(for_ms(110, step())), [left(0, 20), left(100, 10)].concat());
}

#[test]
fn double_clicks_fit_in_their_interval() {
    let mut engine = Engine::new(times(2, Step { clicks: 2, ..step() }));
    let expected = [left(0, 20), left(40, 20), left(100, 20), left(140, 20)].concat();
    assert_eq!(play(&mut engine, 0, 9999), expected);
    assert_eq!(engine.progress().total, 2);
    let mut fast = Engine::new(endless(Step { clicks: 3, interval_ms: 1, ..step() }));
    assert!(held(all(play(&mut fast, 0, 50))).len() <= 1);
    assert!((50..=51).contains(&fast.progress().total), "{}", fast.progress().total);
}

#[test]
fn every_press_is_checked_first_also_those_of_a_double_click() {
    let mut engine = Engine::new(endless(Step { clicks: 2, ..step() }));
    play(&mut engine, 0, 30);
    let mut asked = 0;
    let mut no = |step: &Step| {
        asked += 1;
        assert_eq!(step.id, 1);
        false
    };
    assert_eq!(engine.next(ms(40), &mut no), Next::Refused);
    assert_eq!(engine.next(ms(40), &mut no), Next::Refused);
    assert_eq!(asked, 2);
    assert_eq!(engine.next(ms(41), &mut yes), Next::Send(vec![MouseDown(LEFT)]));
    // A release never is.
    let mut never = |_: &Step| panic!("asked about a release");
    assert_eq!(engine.next(ms(61), &mut never), Next::Send(vec![MouseUp(LEFT)]));
}

#[test]
fn a_combination_is_released_in_reverse() {
    let combo = Combo { ctrl: true, ..Combo::plain(E) };
    let expected = [(0, vec![KeyDown(CTRL), KeyDown(E)]), (20, vec![KeyUp(E), KeyUp(CTRL)])];
    assert_eq!(play_all(times(1, Step { combo, ..key(1, E) })), expected);
}

#[test]
fn a_fixed_spot_is_visited_and_left_again() {
    let spot = Step { fixed_spot: true, spot: Some((-5, 7)), clicks: 2, ..step() };
    let expected = [
        (0, vec![MoveTo(-5, 7), MouseDown(LEFT)]),
        (20, vec![MouseUp(LEFT)]),
        (40, vec![MouseDown(LEFT)]),
        (60, vec![MouseUp(LEFT), MoveBack]),
    ];
    assert_eq!(play_all(times(1, spot.clone())), expected);
    let keys = Step { kind: Kind::Key, ..spot };
    assert_eq!(play_all(times(1, keys)), tap(E, 0, 20), "a spot is for the mouse only");
}

#[test]
fn holds_until_stopped() {
    let mut engine = Engine::new(endless(Step { action: Action::Hold, ..key(1, E) }));
    assert_eq!(engine.next(ms(0), &mut yes), Next::Send(vec![KeyDown(E)]));
    assert_eq!(engine.next(ms(0), &mut yes), Next::WaitForUser);
    assert_eq!(engine.stop(), [KeyUp(E)]);
    assert_eq!(engine.stop(), []);
    assert_eq!(engine.next(ms(1), &mut yes), Next::Done);
}

#[test]
fn holds_for_a_time() {
    assert_eq!(play_all(for_ms(500, Step { action: Action::Hold, ..step() })), left(0, 500));
}

#[test]
fn presses_missed_in_a_stall_are_skipped() {
    let mut engine = Engine::new(endless(step()));
    play(&mut engine, 0, 50);
    let late = play(&mut engine, 1034, 1250);
    assert_eq!(late, [left(1034, 20), left(1100, 20), left(1200, 20)].concat());
    assert_eq!(engine.progress().count, 4);
}

#[test]
fn skipped_presses_do_not_count_as_done() {
    let mut engine = Engine::new(times(3, step()));
    play(&mut engine, 0, 50);
    assert_eq!(play(&mut engine, 5000, 9999).len(), 4);
    assert_eq!(engine.progress().total, 3);
}

#[test]
fn a_late_release_still_leaves_a_gap_before_the_next_press() {
    let mut engine = Engine::new(endless(step()));
    engine.next(ms(0), &mut yes);
    assert_eq!(engine.next(ms(100), &mut yes), Next::Send(vec![MouseUp(LEFT)]));
    assert_eq!(engine.next(ms(100), &mut yes), Next::WaitUntil(ms(120)));
}

#[test]
fn a_pause_keeps_the_count_and_the_time_left() {
    let mut engine = Engine::new(for_ms(150, step()));
    play(&mut engine, 0, 90);
    assert_eq!(engine.pause(ms(90)), []);
    assert_eq!(engine.next(ms(500), &mut yes), Next::WaitForUser);
    engine.resume(ms(1090));
    assert_eq!(play(&mut engine, 1090, 9999), left(1100, 20));
    assert_eq!(engine.next(ms(1150), &mut yes), Next::Done);
    assert_eq!(engine.progress().total, 2);
}

#[test]
fn a_pause_releases_and_a_hold_goes_down_again() {
    let mut engine = Engine::new(for_ms(500, Step { action: Action::Hold, ..step() }));
    engine.next(ms(0), &mut yes);
    assert_eq!(engine.pause(ms(200)), [MouseUp(LEFT)]);
    engine.resume(ms(1000));
    assert_eq!(play(&mut engine, 1000, 9999), left(1000, 300));
}

// ---- Steps in order ----

#[test]
fn steps_follow_each_other_on_the_beat() {
    let order = vec![Step { times: 2, ..step() }, wait(2, 50), key(3, E)];
    let mut engine = Engine::new(Setup { order, ..Setup::default() });
    let round = |at| [left(at, 20), left(at + 100, 20), tap(E, at + 250, 20)].concat();
    assert_eq!(play(&mut engine, 0, 690), [round(0), round(350)].concat());
    let progress = engine.progress();
    assert_eq!((progress.round, progress.step, progress.total), (2, Some(3), 6));
}

#[test]
fn a_run_ends_after_its_rounds_without_waiting_for_the_last_interval() {
    let sent = play_all(rounds(2, vec![key(1, E), Step { id: 2, interval_ms: 5000, ..step() }]));
    assert_eq!(sent, [tap(E, 0, 20), left(100, 20), tap(E, 5100, 20), left(5200, 20)].concat());
}

#[test]
fn a_hold_in_the_list_lasts_its_time() {
    let hold = Step { action: Action::Hold, time_ms: 70, ..key(1, E) };
    let sent = play_all(rounds(1, vec![hold, Step { id: 2, ..step() }]));
    assert_eq!(sent, [tap(E, 0, 70), left(70, 20)].concat());
}

#[test]
fn a_step_can_repeat_for_a_time() {
    let fast = Step { interval_ms: 40, end: End::Time, time_ms: 100, ..step() };
    let sent = play_all(rounds(1, vec![fast, key(2, E)]));
    assert_eq!(sent, [left(0, 20), left(40, 20), left(80, 20), tap(E, 100, 20)].concat());
}

#[test]
fn a_group_repeats_its_steps() {
    let group =
        Step { id: 1, kind: Kind::Group, repeats: 2, steps: vec![key(2, E), key(3, F)], ..step() };
    let sent = play_all(rounds(1, vec![group, Step { id: 4, ..step() }]));
    let expected =
        [tap(E, 0, 20), tap(F, 100, 20), tap(E, 200, 20), tap(F, 300, 20), left(400, 20)].concat();
    assert_eq!(sent, expected);
    let last = Step { id: 1, kind: Kind::Group, repeats: 3, steps: vec![key(2, E)], ..step() };
    assert_eq!(play_all(rounds(2, vec![last])).len(), 12);
}

#[test]
fn a_wait_can_last_until_the_user_presses_something() {
    let until = Step { end: End::Trigger, end_on: on(Input::Key(F), Edge::Release), ..wait(1, 5) };
    let mut engine = Engine::new(rounds(1, vec![until, step()]));
    assert_eq!(play(&mut engine, 0, 9999), []);
    engine.input(Input::Key(F), Edge::Press);
    engine.input(Input::Key(E), Edge::Release);
    assert_eq!(play(&mut engine, 500, 9999), []);
    engine.input(Input::Key(F), Edge::Release);
    assert_eq!(play(&mut engine, 700, 9999), left(700, 20));
}

#[test]
fn a_trigger_ends_a_step_in_the_middle_of_a_press() {
    let clicks = Step { end: End::Trigger, end_on: on(Input::Key(F), Edge::Press), ..step() };
    let mut engine = Engine::new(rounds(1, vec![clicks, key(2, E)]));
    play(&mut engine, 0, 110);
    engine.input(Input::Key(F), Edge::Press);
    let sent = play(&mut engine, 110, 9999);
    assert_eq!(sent, [vec![(110, vec![MouseUp(LEFT)])], tap(E, 110, 20).to_vec()].concat());
}

// ---- Steps at the same time ----

fn beside(step: Step) -> Setup {
    Setup { order: vec![wait(9, 200)], beside: vec![step], ..rounds(2, vec![]) }
}

#[test]
fn steps_at_the_same_time_go_on_during_waits_and_rounds() {
    let sent = play_all(beside(Step { interval_ms: 150, ..key(1, E) }));
    assert_eq!(sent, [tap(E, 0, 20), tap(E, 150, 20), tap(E, 300, 20)].concat());
}

#[test]
fn they_can_do_without_steps_in_order() {
    let setup = Setup { order: vec![], stop: StopRule::Time, time_ms: 130, ..beside(key(1, E)) };
    assert_eq!(play_all(setup), [tap(E, 0, 20), tap(E, 100, 20)].concat());
}

#[test]
fn one_can_start_at_each_round_and_end_with_a_step() {
    let ends = Trigger { source: Source::StepEnd, step: Some(8), ..Trigger::default() };
    let hold = Step {
        action: Action::Hold,
        begin: Begin::Round,
        until_trigger: true,
        end_on: ends,
        ..key(1, E)
    };
    let setup = Setup { order: vec![wait(8, 50), wait(9, 50)], ..beside(hold) };
    assert_eq!(play_all(setup), [tap(E, 0, 50), tap(E, 100, 50)].concat());
}

#[test]
fn one_can_follow_what_the_sequence_presses() {
    let follow = |edge| Trigger { source: Source::Sequence, ..on(Input::Key(F), edge) };
    let hold = Step {
        action: Action::Hold,
        begin: Begin::Trigger,
        begin_on: follow(Edge::Press),
        until_trigger: true,
        end_on: follow(Edge::Release),
        ..step()
    };
    let setup = Setup { order: vec![wait(8, 50), key(9, F)], ..beside(hold) };
    let sent = play_all(setup);
    assert_eq!(
        sent[..4],
        [
            tap(F, 50, 20)[0].clone(),
            left(50, 20)[0].clone(),
            tap(F, 50, 20)[1].clone(),
            left(50, 20)[1].clone()
        ]
    );
}

#[test]
fn one_trigger_for_both_works_as_a_switch() {
    let switch = on(Input::Button(Button::Back), Edge::Press);
    let step = Step {
        begin: Begin::Trigger,
        begin_on: switch,
        until_trigger: true,
        end_on: switch,
        ..key(1, E)
    };
    let mut engine = Engine::new(Setup { order: vec![], beside: vec![step], ..Setup::default() });
    assert_eq!(play(&mut engine, 0, 99), []);
    engine.input(Input::Button(Button::Back), Edge::Press);
    assert_eq!(play(&mut engine, 100, 250), [tap(E, 100, 20), tap(E, 200, 20)].concat());
    engine.input(Input::Button(Button::Back), Edge::Press);
    assert_eq!(play(&mut engine, 260, 999), []);
    engine.input(Input::Button(Button::Back), Edge::Press);
    assert_eq!(play(&mut engine, 1000, 1050), tap(E, 1000, 20));
}

#[test]
fn a_shared_key_is_released_when_nobody_needs_it() {
    let hold = Step { action: Action::Hold, ..key(1, E) };
    let mut engine = Engine::new(Setup {
        order: vec![key(2, E), key(3, F)],
        beside: vec![hold],
        ..Setup::default()
    });
    let sent = play(&mut engine, 0, 390);
    // Presses of a key that is held already do nothing.
    assert_eq!(all(sent), [KeyDown(E), KeyDown(F), KeyUp(F), KeyDown(F), KeyUp(F)]);
    assert_eq!(engine.stop(), [KeyUp(E)]);
}

#[test]
fn one_click_at_a_time_uses_the_cursor() {
    let at = |id, x, button| Step { id, button, fixed_spot: true, spot: Some((x, 0)), ..step() };
    let mut engine = Engine::new(Setup {
        order: vec![],
        beside: vec![at(1, 1, LEFT), at(2, 2, RIGHT), key(3, E)],
        ..Setup::default()
    });
    let sent = play(&mut engine, 0, 99);
    let expected = vec![
        (0, vec![MoveTo(1, 0), MouseDown(LEFT)]),
        (0, vec![KeyDown(E)]),
        (20, vec![MouseUp(LEFT), MoveBack]),
        (20, vec![MoveTo(2, 0), MouseDown(RIGHT)]),
        (20, vec![KeyUp(E)]),
        (40, vec![MouseUp(RIGHT), MoveBack]),
    ];
    let sorted = |mut sent: Sent| {
        sent.sort_by_key(|(time, commands)| (*time, format!("{commands:?}")));
        sent
    };
    assert_eq!(sorted(sent), sorted(expected));
}

#[test]
fn a_pause_ends_steps_but_starts_none() {
    let begin_on = on(Input::Key(F), Edge::Press);
    let end_on = on(Input::Key(F), Edge::Release);
    let step = Step { begin: Begin::Trigger, begin_on, until_trigger: true, end_on, ..step() };
    let setup = Setup { order: vec![], beside: vec![step], ..Setup::default() };
    let mut engine = Engine::new(setup);
    play(&mut engine, 0, 10);
    engine.input(Input::Key(F), Edge::Press);
    assert_eq!(play(&mut engine, 10, 50), left(10, 20));
    engine.pause(ms(60));
    engine.input(Input::Key(F), Edge::Release);
    engine.input(Input::Key(F), Edge::Press);
    engine.resume(ms(500));
    assert_eq!(play(&mut engine, 500, 999), []);
}

#[test]
fn a_pause_ends_what_lasts_until_the_sequence_lets_go() {
    let follow = |edge| Trigger { source: Source::Sequence, ..on(Input::Key(F), edge) };
    let hold = Step {
        action: Action::Hold,
        begin: Begin::Trigger,
        begin_on: follow(Edge::Press),
        until_trigger: true,
        end_on: follow(Edge::Release),
        ..key(1, E)
    };
    let slow = Step { interval_ms: 5000, press_ms: 100, ..key(9, F) };
    let mut engine = Engine::new(Setup { order: vec![slow], ..beside(hold) });
    let mut sent = all(play(&mut engine, 0, 50));
    assert_eq!(sent, [KeyDown(F), KeyDown(E)]);
    sent.extend(engine.pause(ms(60)));
    engine.resume(ms(500));
    sent.extend(all(play(&mut engine, 500, 1000)));
    assert_eq!(held(sent), [], "E doesn't stay down until F is pressed again");
}

#[test]
fn a_step_can_start_with_another_one() {
    let start = Trigger { source: Source::StepStart, step: Some(8), ..Trigger::default() };
    let step = Step { begin: Begin::Trigger, begin_on: start, ..key(1, E) };
    let setup = Setup { order: vec![wait(7, 50), wait(8, 50)], ..beside(step) };
    assert_eq!(play_all(Setup { rounds: 1, ..setup }), tap(E, 50, 20));
}

#[test]
fn a_step_that_ends_releases_for_the_triggers_too() {
    let release = Trigger { source: Source::Sequence, ..on(Input::Key(F), Edge::Release) };
    let step = Step { begin: Begin::Trigger, begin_on: release, ..key(1, E) };
    let hold = Step { action: Action::Hold, end: End::Time, time_ms: 50, ..key(8, F) };
    let sent = play_all(Setup { order: vec![hold, wait(9, 60)], rounds: 1, ..beside(step) });
    assert_eq!(all(sent), [KeyDown(F), KeyUp(F), KeyDown(E), KeyUp(E)]);
}

#[test]
fn a_late_timer_does_not_push_back_the_rest() {
    let mut engine = Engine::new(endless(key(1, E)));
    play(&mut engine, 0, 90);
    // 9 ms late is less than half a press.
    assert_eq!(engine.next(ms(109), &mut yes), Next::Send(vec![KeyDown(E)]));
    assert_eq!(engine.next(ms(109), &mut yes), Next::WaitUntil(ms(120)));
}

#[test]
fn a_step_in_order_that_ends_late_is_not_caught_up() {
    let mut engine = Engine::new(rounds(1, vec![wait(1, 100), key(2, E), wait(3, 100)]));
    play(&mut engine, 0, 90);
    assert_eq!(engine.next(ms(900), &mut yes), Next::Send(vec![KeyDown(E)]));
    assert_eq!(play(&mut engine, 900, 999), [(920, vec![KeyUp(E)])]);
    assert_eq!(engine.next(ms(999), &mut yes), Next::WaitUntil(ms(1000)));
}

#[test]
fn a_press_that_was_cut_off_leaves_a_gap_before_the_next() {
    let mut engine = Engine::new(endless(Step { press_ms: 50, ..key(1, E) }));
    play(&mut engine, 0, 10);
    assert_eq!(engine.pause(ms(99)), [KeyUp(E)]);
    engine.resume(ms(99));
    assert_eq!(engine.next(ms(100), &mut yes), Next::WaitUntil(ms(149)));
}

#[test]
fn a_press_that_was_not_sent_is_taken_back() {
    let follow = Trigger { source: Source::Sequence, ..on(Input::Button(LEFT), Edge::Press) };
    let step = Step { begin: Begin::Trigger, begin_on: follow, ..key(1, E) };
    let double = Step { id: 2, clicks: 2, times: 2, interval_ms: 60_000, ..Step::default() };
    let mut engine = Engine::new(Setup { order: vec![double], ..beside(step) });
    assert_eq!(engine.next(ms(0), &mut yes), Next::Send(vec![MouseDown(LEFT)]));
    engine.refuse(ms(0));
    assert_eq!(engine.progress().total, 0);
    engine.resume(ms(50));
    // Not a whole interval later, and nothing was triggered by it.
    let mut sent = play(&mut engine, 100, 109);
    assert_eq!(sent[0], (100, vec![MouseDown(LEFT)]));
    assert_eq!(sent[1].1, [KeyDown(E)]);
    // The second click of a double click is refused, so both are done again.
    sent.extend(play(&mut engine, 120, 139));
    assert_eq!(engine.next(ms(140), &mut yes), Next::Send(vec![MouseDown(LEFT)]));
    engine.refuse(ms(140));
    assert_eq!(engine.progress().count, 0);
}

#[test]
fn a_press_that_was_not_sent_starts_nothing() {
    let follow = Trigger { source: Source::Sequence, ..on(Input::Key(F), Edge::Press) };
    let step = Step { begin: Begin::Trigger, begin_on: follow, ..key(1, E) };
    let mut engine = Engine::new(Setup { order: vec![key(9, F)], ..beside(step) });
    assert_eq!(engine.next(ms(0), &mut yes), Next::Send(vec![KeyDown(F)]));
    engine.refuse(ms(0));
    engine.resume(ms(50));
    // Something is in the way of F now, but not of E.
    for time in 50..200 {
        let next = engine.next(ms(time), &mut |step| step.id == 1);
        assert!(!matches!(next, Next::Send(_)), "{next:?} at {time}");
    }
}

#[test]
fn a_hold_that_is_refused_after_a_pause_still_counts() {
    let mut engine = Engine::new(endless(Step { action: Action::Hold, ..key(1, E) }));
    assert_eq!(engine.next(ms(0), &mut yes), Next::Send(vec![KeyDown(E)]));
    engine.pause(ms(100));
    engine.resume(ms(200));
    assert_eq!(engine.next(ms(200), &mut yes), Next::Send(vec![KeyDown(E)]));
    engine.refuse(ms(200));
    assert_eq!(engine.progress().total, 1);
}

#[test]
fn a_pause_is_not_a_release_that_starts_a_step() {
    let follow = Trigger { source: Source::Sequence, ..on(Input::Key(F), Edge::Release) };
    let step = Step { begin: Begin::Trigger, begin_on: follow, ..key(1, E) };
    let slow = Step { interval_ms: 5000, press_ms: 100, ..key(9, F) };
    let mut engine = Engine::new(Setup { order: vec![slow], ..beside(step) });
    play(&mut engine, 0, 50);
    engine.pause(ms(60));
    engine.resume(ms(500));
    assert!(!all(play(&mut engine, 500, 550)).contains(&KeyDown(E)));
}

// ---- Any setup ----

/// Simple random numbers, the same ones every time.
struct Random(u64);

impl Random {
    fn below(&mut self, end: u64) -> u64 {
        self.0 =
            self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % end
    }

    fn one<T: Copy>(&mut self, options: &[T]) -> T {
        options[self.below(options.len() as u64) as usize]
    }

    fn trigger(&mut self, beside: bool) -> Trigger {
        let sources = [Source::Me, Source::Sequence, Source::StepStart, Source::StepEnd];
        Trigger {
            source: if beside { self.one(&sources) } else { Source::Me },
            edge: self.one(&[Edge::Press, Edge::Release]),
            input: Some(self.one(&[Input::Key(E), Input::Key(F), Input::Button(LEFT)])),
            step: Some(1 + self.below(4) as u32),
        }
    }

    fn step(&mut self, id: u32, beside: bool) -> Step {
        let kinds = [Kind::Mouse, Kind::Mouse, Kind::Key, Kind::Key, Kind::Wait];
        let combo = Combo { ctrl: self.below(3) == 0, ..Combo::plain(self.one(&[E, F, CTRL])) };
        Step {
            id,
            kind: self.one(if beside { &kinds[..4] } else { &kinds }),
            button: self.one(&[LEFT, RIGHT]),
            clicks: self.one(&[1, 1, 2, 3]),
            combo,
            action: self.one(&[Action::Repeat, Action::Repeat, Action::Hold]),
            interval_ms: self.one(&[1, 7, 20, 30]),
            fixed_spot: self.below(3) == 0,
            spot: Some((id as i32, 0)),
            end: self.one(&[End::Times, End::Times, End::Time, End::Trigger]),
            times: 1 + self.below(4) as u32,
            time_ms: 1 + self.below(50) as u32,
            until_trigger: self.below(2) == 0,
            end_on: self.trigger(beside),
            begin: self.one(&[Begin::Run, Begin::Round, Begin::Trigger]),
            begin_on: self.trigger(beside),
            ..Step::default()
        }
    }

    fn setup(&mut self) -> Setup {
        let mut order: Vec<Step> =
            (0..self.below(4)).map(|i| self.step(i as u32 + 1, false)).collect();
        if self.below(2) == 0 {
            let steps = (0..=self.below(2)).map(|i| self.step(i as u32 + 11, false)).collect();
            order.push(Step {
                id: 10,
                kind: Kind::Group,
                repeats: 1 + self.below(3) as u32,
                steps,
                ..Step::default()
            });
        }
        let beside = (0..self.below(4)).map(|i| self.step(i as u32 + 21, true)).collect();
        Setup {
            order,
            beside,
            stop: self.one(&[StopRule::Hotkey, StopRule::Rounds, StopRule::Time]),
            rounds: 1 + self.below(3) as u32,
            time_ms: 1 + self.below(300) as u32,
        }
    }
}

/// Late timers, pauses, refusals and the user's own input at any moment.
#[test]
fn nothing_stays_down_however_a_run_ends() {
    for seed in 0..20_000 {
        let mut random = Random(seed);
        let setup = random.setup();
        let mut engine = Engine::new(setup.clone());
        let mut down = vec![];
        let end = random.below(400);
        let mut now = Duration::ZERO;
        let mut without_a_wait = 0;
        while now < ms(end) {
            without_a_wait += 1;
            assert!(without_a_wait < 200, "goes on forever: {setup:?}");
            if random.below(40) == 0 {
                let input = random.one(&[Input::Key(E), Input::Key(F), Input::Button(LEFT)]);
                engine.input(input, random.one(&[Edge::Press, Edge::Release]));
            }
            let refuse = random.below(60) == 0;
            let sent = match engine.next(now, &mut |_| !refuse) {
                Next::Send(commands) => {
                    assert!(!commands.is_empty());
                    let presses = commands.iter().any(|c| matches!(c, MouseDown(_) | KeyDown(_)));
                    if presses && random.below(60) == 0 {
                        // Nothing of it was sent, and the runner then releases the rest.
                        let before = engine.progress().total;
                        engine.refuse(now);
                        assert!(engine.progress().total <= before);
                        assert_eq!((&engine.hands.held, engine.hands.cursor), (&vec![], None));
                        down.clear();
                        vec![]
                    } else {
                        commands
                    }
                }
                Next::Refused => engine.pause(now),
                Next::WaitUntil(time) => {
                    assert!(time > now, "waits for the past: {setup:?}");
                    now = time + Duration::from_micros(random.one(&[0, 0, 300, 9000]));
                    without_a_wait = 0;
                    vec![]
                }
                Next::WaitForUser => {
                    now += ms(5);
                    engine.resume(now);
                    without_a_wait = 0;
                    vec![]
                }
                Next::Done => break,
            };
            down = held(down.into_iter().chain(sent));
        }
        down = held(down.into_iter().chain(engine.stop()));
        assert_eq!(down, [], "{setup:?}");
        assert_eq!(engine.next(now, &mut yes), Next::Done);
    }
}
