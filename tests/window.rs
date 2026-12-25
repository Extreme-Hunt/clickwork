//! Uses the window as a person with a keyboard or a screen reader does.

use clickwork::{
    model::{Action, Button, Device, Key, Setup, StopRule},
    platform::Blocked,
    runner::{End, State, Status},
    store::Settings,
    ui::{Act, Choosing, View, WIDTH, theme},
};
use eframe::egui::{self, vec2};
use egui_kittest::{
    Harness,
    kittest::{NodeT, Queryable},
};
use std::time::{Duration, Instant};

struct Test {
    view: View,
    acts: Vec<Act>,
}

fn open_with(settings: Settings) -> Harness<'static, Test> {
    let mut ready = false;
    let test = Test { view: View::new(settings), acts: vec![] };
    let mut harness = Harness::new_ui_state(
        move |ui, test: &mut Test| {
            if ready {
                let acts = test.view.show(ui);
                test.acts.extend(acts);
            } else {
                theme::set_up(ui.ctx());
                ready = true;
            }
        },
        test,
    );
    harness.set_size(vec2(WIDTH, 800.0));
    harness.run_steps(3);
    harness
}

fn open() -> Harness<'static, Test> {
    open_with(Settings::default())
}

fn click(harness: &mut Harness<Test>, label: &str) {
    harness.get_by_label(label).click();
    harness.run_steps(3);
}

fn setup<'a>(harness: &'a Harness<Test>) -> &'a Setup {
    &harness.state().view.settings.setup
}

fn type_into(harness: &mut Harness<Test>, label: &str, text: &str) {
    harness.get_by_label(label).focus();
    harness.run_steps(2);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness.key_press(egui::Key::Backspace);
    harness.run_steps(2);
    if !text.is_empty() {
        harness.get_by_label(label).type_text(text);
    }
    harness.run_steps(3);
}

#[test]
fn every_choice_reaches_the_setup() {
    let mut harness = open();
    click(&mut harness, "Right button");
    click(&mut harness, "Double");
    click(&mut harness, "After times");
    type_into(&mut harness, "Every, in milliseconds", "2500");
    type_into(&mut harness, "Held for, in milliseconds", "30");
    type_into(&mut harness, "Number of times", "12");
    let expected = Setup {
        button: Button::Right,
        clicks: 2,
        interval_ms: 2500,
        press_ms: 30,
        stop: StopRule::Times,
        times: 12,
        ..Setup::default()
    };
    assert_eq!(*setup(&harness), expected);
    harness.get_by_label("every 2.5 s");
    click(&mut harness, "Start");
    assert_eq!(harness.state().acts, [Act::Start]);

    click(&mut harness, "Key");
    click(&mut harness, "Hold down");
    assert_eq!((setup(&harness).device, setup(&harness).action), (Device::Key, Action::Hold));
    assert!(harness.query_by_label("Every, in milliseconds").is_none());
}

#[test]
fn a_wrong_number_is_explained_and_cannot_start() {
    let mut harness = open();
    for wrong in ["", "0", "abc"] {
        type_into(&mut harness, "Every, in milliseconds", wrong);
        harness.get_by_label("Enter a whole number of ms, 1 or more.");
        assert!(harness.state().view.ready().is_none(), "{wrong:?}");
        click(&mut harness, "Start");
        assert_eq!(harness.state().acts, []);
    }
    type_into(&mut harness, "Every, in milliseconds", "1");
    assert!(harness.query_by_label("Enter a whole number of ms, 1 or more.").is_none());
    assert!(harness.state().view.ready().is_some());
}

#[test]
fn a_spot_is_asked_for_and_a_missing_one_refused() {
    let mut harness = open();
    click(&mut harness, "Fixed spot");
    assert_eq!(harness.state().acts, [Act::Choose(Choosing::Spot)]);
    harness.get_by_label("Pick a spot first.");
    assert!(harness.state().view.ready().is_none(), "canceled, so there is no spot");
    harness.state_mut().view.settings.setup.spot = Some((-90_000, 10));
    harness.run_steps(2);
    harness.get_by_label("This spot isn't on any screen. Pick another one.");
    assert!(harness.state().view.ready().is_none());
}

#[test]
fn the_hotkey_cannot_be_a_key_for_typing_or_the_key_to_press() {
    let mut harness = open();
    assert!(!harness.state_mut().view.choose_hotkey(Key::new(0x12)));
    harness.run_steps(2);
    harness.get_by_label_contains("needed for typing");
    assert!(harness.state_mut().view.choose_hotkey(Key::new(0x41)));
    let settings = &mut harness.state_mut().view.settings;
    settings.setup.device = Device::Key;
    settings.setup.combo.key = Key::new(0x41);
    harness.run_steps(2);
    harness.get_by_label_contains("starts and stops Clickwork");
    assert!(harness.state().view.ready().is_none());
}

#[test]
fn tab_reaches_everything_and_space_uses_it() {
    let mut harness = open();
    let mut reached = vec![];
    for _ in 0..30 {
        harness.key_press(egui::Key::Tab);
        harness.run_steps(2);
        let id = harness.ctx.memory(|memory| memory.focused()).expect("something has the focus");
        if reached.first() == Some(&id) {
            break;
        }
        assert!(!reached.contains(&id), "the focus is stuck");
        reached.push(id);
    }
    // 2 devices, 3 buttons, 2 actions, 3 clicks, 2 fields, 2 places, 3 rules, start, hotkey, countdown
    assert_eq!(reached.len(), 20);
    harness.get_by_label("Start").focus();
    harness.run_steps(2);
    harness.key_press(egui::Key::Space);
    harness.run_steps(2);
    assert_eq!(harness.state().acts, [Act::Start]);
}

#[test]
fn a_run_can_always_be_stopped_and_says_what_is_in_the_way() {
    let mut harness = open();
    let states = [
        (State::Running, "Clicking", "Stop (F6)"),
        (State::Countdown(Instant::now() + Duration::from_secs(9)), "Starts in 9", "Cancel (F6)"),
        (State::Waiting(Blocked::OwnWindow), "Paused", "Stop (F6)"),
        (State::Waiting(Blocked::Admin), "Restart as administrator", "Stop (F6)"),
        (State::Waiting(Blocked::NoScreen), "Paused", "Stop (F6)"),
        (State::Waiting(Blocked::Refused), "Paused", "Stop (F6)"),
        (State::Waiting(Blocked::InUse), "Paused", "Stop (F6)"),
    ];
    for (state, text, stop) in states {
        harness.state_mut().view.status = Status { state, count: 1284, end: None };
        harness.state_mut().acts.clear();
        harness.run_steps(2);
        harness.get_by_label(text);
        click(&mut harness, stop);
        assert_eq!(harness.state().acts, [Act::Stop]);
    }
    let status = Status { state: State::Idle, count: 1284, end: Some(End::Stopped) };
    harness.state_mut().view.status = status;
    harness.run_steps(2);
    harness.get_by_label("Stopped. Pressed 1,284 times.");
}

#[test]
fn nothing_is_wider_than_the_window() {
    let long = clickwork::model::Combo {
        ctrl: true,
        shift: true,
        alt: true,
        win: true,
        key: Key { scan: 0x49, extended: true },
    };
    for device in [Device::Mouse, Device::Key] {
        for stop in [StopRule::Hotkey, StopRule::Times, StopRule::Time] {
            let setup = Setup {
                device,
                stop,
                combo: long,
                fixed_spot: true,
                spot: Some((-90_000, 10)),
                interval_ms: u32::MAX,
                times: u32::MAX,
                time_ms: u32::MAX,
                ..Setup::default()
            };
            let harness = open_with(Settings { setup, ..Settings::default() });
            for node in harness.root().children_recursive() {
                if node.accesskit_node().bounding_box().is_none() {
                    continue;
                }
                let area = node.rect();
                assert!(area.right() <= WIDTH + 0.5, "{:?} ends at {}", node, area.right());
            }
        }
    }
}

#[test]
fn the_controls_of_all_rows_line_up() {
    let harness = open();
    let left = |label: &str| harness.get_by_label(label).rect().left();
    let expected = left("Click repeatedly");
    for label in ["Single", "At the cursor", "With F6"] {
        assert_eq!(left(label), expected, "{label}");
    }
    for label in ["Every, in milliseconds", "Held for, in milliseconds"] {
        assert!((left(label) - expected).abs() <= 3.0, "{label}");
    }
}
