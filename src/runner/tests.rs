use super::*;
use crate::{
    model::{Action, Begin, Button, Combo, Key, Kind, Source, StopRule, Trigger},
    platform::{Raw, fake::Fake},
    testing::{Folder, folder},
};
use Raw::{Press, Release};

const E: Input = Input::Key(Key::new(0x12));
const F: Input = Input::Key(Key::new(0x21));
const LEFT: Input = Input::Button(Button::Left);

fn key(input: Input) -> Step {
    let Input::Key(key) = input else { panic!("not a key") };
    Step { kind: Kind::Key, combo: Combo::plain(key), ..Step::default() }
}

fn hold(input: Input) -> Step {
    Step { action: Action::Hold, ..key(input) }
}

fn endless(step: Step) -> Setup {
    Setup { order: vec![step], ..Setup::default() }
}

fn times(times: u32, step: Step) -> Setup {
    Setup { stop: StopRule::Rounds, ..endless(Step { times, ..step }) }
}

fn worker(name: &str, fake: Fake) -> (Worker<Fake>, Controls, Folder) {
    let shared = Arc::new(Shared::new(Box::new(|| {}), Box::new(|| {})));
    let folder = folder(name);
    (Worker::new(fake, shared.clone(), folder.join("held.json")), Controls(shared), folder)
}

/// Does a whole run, during which `script` lets things happen. It has to stop the run, unless that
/// ends by itself.
fn run(name: &str, setup: Setup, script: impl FnOnce(&Fake, &Controls)) -> (Worker<Fake>, Status) {
    let (mut worker, controls, _folder) = worker(name, Fake::default());
    script(&worker.sender.system, &controls);
    go(&mut worker, &controls, setup);
    assert!(!worker.sender.holds_anything(), "everything is released");
    assert!(!worker.note.exists(), "so there is nothing to remember");
    let status = controls.status();
    (worker, status)
}

fn go(worker: &mut Worker<Fake>, controls: &Controls, setup: Setup) {
    controls.start(setup, Duration::ZERO);
    lock(&controls.0.order).quit = true;
    worker.work();
    // The runner catches a panic, and so also what a script asserts.
    assert_ne!(controls.status().end, Some(End::Crashed), "a script failed, see above");
}

fn stop_at(fake: &Fake, controls: &Controls, ms: u64) {
    let controls = controls.clone();
    fake.at(ms, move |_| controls.stop());
}

fn tap(input: Input, at: u64) -> [(u64, Raw); 2] {
    [(at, Press(input)), (at + 20, Release(input))]
}

#[test]
fn a_run_presses_on_time_and_then_ends() {
    let (worker, status) = run("times", times(3, key(E)), |_, _| {});
    let expected = [tap(E, 0), tap(E, 100), tap(E, 200)].concat();
    assert_eq!(worker.sender.system.take_presses(), expected);
    assert_eq!((status.end, status.progress.total), (Some(End::Finished), 3));
}

#[test]
fn stopping_releases_what_is_held() {
    let (worker, status) = run("stop", endless(hold(E)), |fake, controls| {
        fake.at(500, |fake| assert!(fake.is_held(E)));
        stop_at(fake, controls, 1000);
    });
    assert_eq!(worker.sender.system.take_presses(), [(0, Press(E)), (1000, Release(E))]);
    assert_eq!(status.end, Some(End::Stopped));
}

#[test]
fn a_refused_press_does_not_count_and_is_tried_again() {
    let (worker, status) = run("refused", times(3, key(E)), |fake, controls| {
        fake.refuses(true);
        let controls = controls.clone();
        fake.at(990, move |fake| {
            let status = controls.status();
            assert_eq!(status.state, State::Waiting(Blocked::Refused));
            assert_eq!(status.progress.total, 0);
            assert!(fake.waits.get() < 30, "it doesn't try all the time");
            fake.refuses(false);
        });
    });
    let sent = worker.sender.system.take_presses();
    assert_eq!(sent.iter().filter(|(_, raw)| *raw == Press(E)).count(), 3);
    assert!((990..=1050).contains(&sent[0].0), "{sent:?}");
    assert_eq!((status.end, status.progress.total), (Some(End::Finished), 3));
}

#[test]
fn a_refused_press_releases_the_rest_at_once() {
    let beside = vec![Step { id: 2, ..hold(F) }];
    let setup = Setup { beside, ..endless(key(E)) };
    let (worker, _) = run("rest", setup, |fake, controls| {
        fake.at(150, |fake| fake.refuse_press(Some(E)));
        stop_at(fake, controls, 1000);
    });
    let sent = worker.sender.system.take_presses();
    let released = sent.iter().find(|(_, raw)| *raw == Release(F));
    assert_eq!(released, Some(&(200, Release(F))), "{sent:?}");
}

#[test]
fn a_hold_comes_back_after_a_tap_of_the_user() {
    let (worker, _) = run("tap", endless(hold(E)), |fake, controls| {
        fake.at(300, |fake| fake.user(E, true));
        fake.at(400, |fake| fake.user(E, false));
        fake.at(600, |fake| assert!(fake.is_held(E)));
        stop_at(fake, controls, 1000);
    });
    let sent = worker.sender.system.take_presses();
    assert_eq!(sent.iter().filter(|(_, raw)| *raw == Press(E)).count(), 2, "{sent:?}");
}

/// As with two keyboard layouts that disagree about this key.
#[test]
fn a_hold_that_never_looks_down_is_not_pressed_again_and_again() {
    let (worker, _) = run("hidden", endless(hold(E)), |fake, controls| {
        fake.hides(E);
        stop_at(fake, controls, 5000);
    });
    assert_eq!(worker.sender.system.take_presses(), [(0, Press(E)), (5000, Release(E))]);
    assert!(worker.sender.system.waits.get() < 200);
}

#[test]
fn it_waits_for_what_is_in_the_way() {
    let (worker, status) = run("blocked", times(2, key(E)), |fake, controls| {
        fake.block(Some(Blocked::OwnWindow));
        let waiting = controls.clone();
        fake.at(500, move |fake| {
            assert_eq!(waiting.status().state, State::Waiting(Blocked::OwnWindow));
            fake.block(None);
        });
    });
    let sent = worker.sender.system.take_presses();
    assert!((500..=550).contains(&sent[0].0), "{sent:?}");
    assert_eq!((sent.len(), status.end), (4, Some(End::Finished)));
}

#[test]
fn something_in_the_way_for_a_moment_does_not_hide_what_comes_later() {
    let beside = vec![Step { id: 2, ..hold(F) }];
    let setup = Setup { beside, ..endless(Step { interval_ms: 60_000, ..key(E) }) };
    run("moment", setup, |fake, controls| {
        // Gone again when it is looked at for the second time.
        fake.block_step(E, Blocked::NoScreen, true);
        let waiting = controls.clone();
        fake.at(500, |fake| {
            assert!(fake.is_held(F));
            fake.block_step(F, Blocked::Admin, false);
        });
        fake.at(700, move |fake| {
            assert_eq!(waiting.status().state, State::Waiting(Blocked::Admin));
            assert!(!fake.is_held(F));
        });
        stop_at(fake, controls, 800);
    });
}

#[test]
fn the_users_own_key_is_waited_for_and_never_released() {
    let (worker, _) = run("own", times(1, key(E)), |fake, _| {
        fake.user(E, true);
        fake.at(700, |fake| {
            assert_eq!(fake.take_presses(), []);
            assert!(fake.is_held(E));
            fake.user(E, false);
        });
    });
    assert_eq!(worker.sender.system.take_presses().len(), 2);
}

#[test]
fn a_release_that_is_ignored_is_sent_later() {
    let (mut worker, controls, _folder) = worker("ignored", Fake::default());
    let fake = &worker.sender.system;
    fake.at(300, |fake| fake.set_ignores(true));
    stop_at(fake, &controls, 500);
    go(&mut worker, &controls, endless(hold(E)));
    assert!(worker.sender.system.is_held(E));
    assert!(worker.note.exists(), "in case Clickwork is closed now");
    worker.sender.system.set_ignores(false);
    worker.release();
    assert!(!worker.sender.system.is_held(E));
}

#[test]
fn a_release_that_works_does_not_hide_one_that_did_not() {
    let (mut worker, _, _folder) = worker("two", Fake::default());
    let commands = |input| [Command::press(input), Command::release(input)];
    let ([e_down, e_up], [f_down, f_up]) = (commands(E), commands(F));
    assert!(worker.sender.send(&[e_down, f_down]));
    worker.sender.system.set_ignores(true);
    worker.send_releases(&[e_up]);
    worker.sender.system.set_ignores(false);
    worker.send_releases(&[f_up]);
    assert!(worker.unsent && worker.sender.system.is_held(E));
}

#[test]
fn what_a_crash_left_down_is_released_once_that_is_possible() {
    let folder = folder("crash");
    let path = folder.join("held.json");
    let up = Command::release(E);
    fs::write(&path, serde_json::to_vec(&[up]).unwrap()).unwrap();
    let fake = Fake::default();
    fake.left_down(&[E]);
    fake.set_ignores(true);
    let shared = Arc::new(Shared::new(Box::new(|| {}), Box::new(|| {})));
    let controls = Controls(shared.clone());
    fake.at(1000, |fake| {
        assert!(fake.is_held(E));
        fake.set_ignores(false);
    });
    fake.at(2000, move |fake| {
        assert!(!fake.is_held(E));
        lock(&controls.0.order).quit = true;
    });
    let mut worker = Worker::new(fake, shared, path.clone());
    assert!(path.exists(), "it isn't forgotten");
    worker.work();
    assert!(!path.exists());
}

#[test]
fn what_is_still_down_after_a_crash_is_noted_in_the_next_run_too() {
    let folder = folder("again");
    let path = folder.join("held.json");
    fs::write(&path, serde_json::to_vec(&[Command::release(E)]).unwrap()).unwrap();
    let fake = Fake::default();
    fake.left_down(&[E]);
    fake.set_ignores(true);
    let shared = Arc::new(Shared::new(Box::new(|| {}), Box::new(|| {})));
    let controls = Controls(shared.clone());
    let note = path.clone();
    fake.at(150, move |fake| {
        let noted: Vec<Command> = serde_json::from_slice(&fs::read(&note).unwrap()).unwrap();
        assert!(noted.contains(&Command::release(E)) && noted.contains(&Command::release(F)));
        fake.set_ignores(false);
    });
    stop_at(&fake, &controls, 1000);
    let mut worker = Worker::new(fake, shared, path.clone());
    go(&mut worker, &controls, endless(key(F)));
    assert!(!worker.sender.holds_anything() && !path.exists());
}

#[test]
fn a_pause_releases_and_goes_on_from_the_same_place() {
    let (worker, status) = run("pause", times(3, key(E)), |fake, controls| {
        let (pause, resume) = (controls.clone(), controls.clone());
        fake.at(110, move |_| pause.toggle_pause());
        fake.at(5000, move |fake| {
            assert_eq!(resume.status().state, State::Paused);
            assert!(!fake.is_held(E));
            resume.toggle_pause();
        });
    });
    let sent = worker.sender.system.take_presses();
    assert!(sent.iter().all(|(time, _)| *time <= 110 || *time >= 5000), "{sent:?}");
    assert_eq!((status.end, status.progress.total), (Some(End::Finished), 3));
}

#[test]
fn a_trigger_that_was_let_go_unseen_still_ends_its_step() {
    let on = |edge| Trigger { source: Source::Me, edge, input: Some(F), ..Trigger::default() };
    let step = Step {
        begin: Begin::Trigger,
        begin_on: on(Edge::Press),
        until_trigger: true,
        end_on: on(Edge::Release),
        ..key(E)
    };
    let setup = Setup { order: vec![], beside: vec![step], ..Setup::default() };
    let (worker, _) = run("unseen", setup, |fake, controls| {
        let press = controls.clone();
        fake.at(100, move |fake| {
            fake.user(F, true);
            press.input(F, Edge::Press);
        });
        fake.at(350, |fake| fake.block(Some(Blocked::Admin)));
        fake.at(450, |fake| fake.user_lets_go_unseen(F));
        fake.at(600, |fake| {
            fake.take_presses();
            fake.block(None);
        });
        stop_at(fake, controls, 3000);
    });
    assert_eq!(worker.sender.system.take_presses(), []);
}

#[test]
fn a_countdown_waits_and_can_be_cancelled() {
    let (mut worker, controls, _folder) = worker("countdown", Fake::default());
    stop_at(&worker.sender.system, &controls, 2900);
    controls.start(times(1, key(E)), Duration::from_secs(3));
    lock(&controls.0.order).quit = true;
    worker.work();
    assert_eq!(worker.sender.system.take_presses(), []);
    assert_eq!(controls.status().end, Some(End::Stopped));
}

#[test]
fn the_pause_key_does_nothing_during_a_countdown() {
    let (mut worker, controls, _folder) = worker("pause-countdown", Fake::default());
    let pause = controls.clone();
    worker.sender.system.at(1000, move |_| pause.toggle_pause());
    // Only if it is paused, or it would wait for ever.
    stop_at(&worker.sender.system, &controls, 9000);
    controls.start(times(1, key(E)), Duration::from_secs(3));
    lock(&controls.0.order).quit = true;
    worker.work();
    assert_eq!(worker.sender.system.take_presses(), tap(E, 3000));
    assert_eq!(controls.status().end, Some(End::Finished));
}

#[test]
fn the_hotkey_starts_what_is_armed_and_says_if_there_is_nothing() {
    let (_worker, controls, _folder) = worker("armed", Fake::default());
    assert!(!controls.toggle());
    controls.arm(Some(endless(key(E))));
    assert!(controls.toggle());
    assert_eq!(controls.status().state, State::Running);
    assert!(controls.toggle(), "and stops it");
    assert_eq!(lock(&controls.0.order).stop, Some(End::Stopped));
}

/// A click has both a place and a button, so it goes through everything.
#[test]
fn a_click_that_is_cut_off_is_finished() {
    let click = Step { fixed_spot: true, spot: Some((70, 80)), press_ms: 50, ..Step::default() };
    let (worker, _) = run("click", endless(click), |fake, controls| {
        fake.move_cursor(1, 2);
        stop_at(fake, controls, 130);
    });
    let system = &worker.sender.system;
    assert_eq!(system.cursor(), Some((1, 2)));
    let expected =
        [(0, Press(LEFT)), (50, Release(LEFT)), (100, Press(LEFT)), (130, Release(LEFT))];
    assert_eq!(system.take_presses(), expected);
}
