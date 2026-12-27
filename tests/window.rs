//! Uses the window as a person with a keyboard or a screen reader does.

use clickwork::{
    engine::Progress,
    library::Named,
    model::{
        Action, Begin, Button, Combo, Edge, End as Ends, Input, Key, Kind, Setup, Source, Step,
        StopRule, Trigger,
    },
    platform::Blocked,
    runner::{End, State, Status},
    store::Settings,
    ui::{Act, Choosing, LIST_WIDTH, Update, View, WIDTH, theme},
    update::Release,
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
    let width = harness.state().view.width();
    harness.set_size(vec2(width, 1200.0));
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

fn only(harness: &Harness<Test>) -> Step {
    assert_eq!(setup(harness).order.len(), 1);
    setup(harness).order[0].clone()
}

/// As the app does, the window gets the width that its content asks for.
fn resize(harness: &mut Harness<Test>) {
    let width = harness.state().view.width();
    harness.set_size(vec2(width, 1200.0));
    harness.run_steps(3);
}

/// Opens a menu and chooses something in it.
fn choose(harness: &mut Harness<Test>, menu: &str, entry: &str) {
    click(harness, menu);
    click(harness, entry);
    resize(harness);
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
    click(&mut harness, "Clicks: Double");
    click(&mut harness, "Stop: After a count");
    type_into(&mut harness, "Every, in milliseconds", "2500");
    type_into(&mut harness, "Held for, in milliseconds", "30");
    type_into(&mut harness, "Number of times", "12");
    let step = Step {
        button: Button::Right,
        clicks: 2,
        interval_ms: 2500,
        press_ms: 30,
        times: 12,
        ..Step::default()
    };
    let expected = Setup { order: vec![step], stop: StopRule::Rounds, ..Setup::default() };
    assert_eq!(*setup(&harness), expected);
    harness.get_by_label("every 2.5 s");
    click(&mut harness, "Start");
    assert_eq!(harness.state().acts, [Act::Start]);

    click(&mut harness, "Press with: Key");
    click(&mut harness, "Action: Hold down");
    assert_eq!((only(&harness).kind, only(&harness).action), (Kind::Key, Action::Hold));
    assert!(harness.query_by_label("Every, in milliseconds").is_none());
}

#[test]
fn a_wrong_number_is_explained_and_cannot_start() {
    let mut harness = open();
    for wrong in ["", "0", "abc", "5000000000"] {
        type_into(&mut harness, "Every, in milliseconds", wrong);
        harness.get_by_label("A whole number from 1 to 4,294,967,295.");
        assert!(harness.state().view.ready().is_none(), "{wrong:?}");
        click(&mut harness, "Start");
        assert_eq!(harness.state().acts, []);
    }
    type_into(&mut harness, "Every, in milliseconds", "1");
    assert!(harness.query_by_label("A whole number from 1 to 4,294,967,295.").is_none());
    assert!(harness.state().view.ready().is_some());
}

#[test]
fn a_spot_is_asked_for_and_a_missing_one_refused() {
    let mut harness = open();
    click(&mut harness, "Where: Fixed spot");
    assert_eq!(harness.state().acts, [Act::Choose(Choosing::Spot)]);
    harness.get_by_label("Pick a spot first, or type where it is.");
    assert!(harness.state().view.ready().is_none(), "canceled, so there is no spot");
    harness.state_mut().view.choose_spot((-90_000, 10));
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
    settings.setup.order[0].kind = Kind::Key;
    settings.setup.order[0].combo.key = Key::new(0x41);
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
    // the setup, more, 2 devices, 5 buttons, 2 actions, 3 clicks, 2 fields, 2 places, 3 rules, start, hotkey, countdown,
    // add step
    assert_eq!(reached.len(), 25);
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
        (State::Waiting(Blocked::OwnWindow), "Waiting", "Stop (F6)"),
        (State::Waiting(Blocked::OwnFocus), "Waiting", "Stop (F6)"),
        (State::Waiting(Blocked::Admin), "Restart as administrator", "Stop (F6)"),
        (State::Waiting(Blocked::NoScreen), "Waiting", "Stop (F6)"),
        (State::Waiting(Blocked::Refused), "Waiting", "Stop (F6)"),
        (State::Waiting(Blocked::InUse), "Waiting", "Stop (F6)"),
        (State::Paused, "Continue", "Stop (F6)"),
    ];
    for (state, text, stop) in states {
        let progress = Progress { total: 1284, ..Progress::default() };
        harness.state_mut().view.status = Status { state, progress, end: None };
        harness.state_mut().acts.clear();
        harness.run_steps(2);
        harness.get_by_label(text);
        click(&mut harness, stop);
        assert_eq!(harness.state().acts, [Act::Stop]);
    }
    let progress = Progress { total: 1284, round: 1, ..Progress::default() };
    let status = Status { state: State::Idle, progress, end: Some(End::Stopped) };
    harness.state_mut().view.status = status;
    harness.run_steps(2);
    harness.get_by_label("Stopped. Pressed 1,284 times.");
}

const LONG: Combo = Combo {
    ctrl: true,
    shift: true,
    alt: true,
    win: true,
    key: Key { scan: 0x49, extended: true },
};

fn assert_everything_fits(harness: &Harness<Test>, width: f32) {
    for node in harness.root().children_recursive() {
        if node.accesskit_node().bounding_box().is_none() {
            continue;
        }
        let area = node.rect();
        assert!(area.right() <= width + 0.5, "{:?} ends at {}", node, area.right());
    }
}

#[test]
fn nothing_is_wider_than_the_window() {
    for kind in [Kind::Mouse, Kind::Key] {
        for stop in [StopRule::Hotkey, StopRule::Rounds, StopRule::Time] {
            let step = Step {
                kind,
                combo: LONG,
                fixed_spot: true,
                spot: Some((-90_000, 10)),
                interval_ms: u32::MAX,
                times: u32::MAX,
                ..Step::default()
            };
            let setup = Setup { order: vec![step], stop, time_ms: u32::MAX, ..Setup::default() };
            let harness = open_with(Settings { setup, ..Settings::default() });
            assert_everything_fits(&harness, WIDTH);
        }
    }
}

#[test]
fn explanations_are_not_wider_than_the_window_either() {
    let nothing =
        Step { interval_ms: 0, press_ms: 0, times: 0, fixed_spot: true, ..Step::default() };
    for kind in [Kind::Mouse, Kind::Key] {
        for stop in [StopRule::Rounds, StopRule::Time] {
            let step = Step { kind, combo: Combo::plain(Key::new(0x40)), ..nothing.clone() };
            let setup = Setup { order: vec![step], stop, time_ms: 0, ..Setup::default() };
            let mut harness = open_with(Settings { setup, ..Settings::default() });
            harness.state_mut().view.explain_hotkey();
            harness.run_steps(3);
            assert_everything_fits(&harness, WIDTH);
        }
    }
}

#[test]
fn the_controls_of_all_rows_line_up() {
    let harness = open();
    let left = |label: &str| harness.get_by_label(label).rect().left();
    let expected = left("Action: Click repeatedly");
    for label in ["Clicks: Single", "Where: At the cursor", "Stop: With F6"] {
        assert_eq!(left(label), expected, "{label}");
    }
    for label in ["Every, in milliseconds", "Held for, in milliseconds"] {
        assert!((left(label) - expected).abs() <= 3.0, "{label}");
    }
}

// ---- A list of steps ----

#[test]
fn steps_are_added_edited_and_removed() {
    let mut harness = open();
    choose(&mut harness, "Add step", "Wait");
    assert_eq!(harness.state().view.width(), LIST_WIDTH);
    type_into(&mut harness, "Time, in milliseconds", "750");
    choose(&mut harness, "Add step", "Key press");
    type_into(&mut harness, "Number of times", "3");
    let kinds: Vec<_> = setup(&harness).order.iter().map(|step| step.kind).collect();
    assert_eq!(kinds, [Kind::Mouse, Kind::Wait, Kind::Key]);
    assert_eq!((setup(&harness).order[1].time_ms, setup(&harness).order[2].times), (750, 3));
    // The numbers of the first step weren't touched by typing in the others.
    assert_eq!(setup(&harness).order[0], Step { times: 100, ..Step::default() });

    click(&mut harness, "Step 1: Left click, 100 times");
    assert!(harness.query_by_label("Action: Click repeatedly").is_some());
    click(&mut harness, "Move down");
    let kinds: Vec<_> = setup(&harness).order.iter().map(|step| step.kind).collect();
    assert_eq!(kinds, [Kind::Wait, Kind::Mouse, Kind::Key]);
    click(&mut harness, "Remove step 2: Left click");
    click(&mut harness, "Remove step 1: Wait");
    assert_eq!(harness.state().view.width(), WIDTH, "one plain step is the simple window again");
    assert_eq!(only(&harness).times, 3, "and that step is as it was");
}

#[test]
fn a_group_and_a_step_at_the_same_time() {
    let mut harness = open();
    choose(&mut harness, "Add step", "Group");
    harness.get_by_label("This group is empty. Add a step to it.");
    harness.get_by_label("Step 2: Group, Needs fixing");
    assert!(harness.state().view.ready().is_none());
    choose(&mut harness, "Add to group", "Click");
    click(&mut harness, "Right button");
    assert_eq!(setup(&harness).order[1].steps[0].button, Button::Right);
    assert!(harness.state().view.ready().is_some());

    choose(&mut harness, "Add step at the same time", "Key press");
    click(&mut harness, "Starts: Each round");
    let beside = &setup(&harness).beside[0];
    assert_eq!((beside.kind, beside.begin), (Kind::Key, Begin::Round));
    harness.get_by_role_and_label(egui::accesskit::Role::RadioButton, "Runs: In order").click();
    harness.run_steps(3);
    assert_eq!((setup(&harness).order.len(), setup(&harness).beside.len()), (3, 0));
}

#[test]
fn a_trigger_is_chosen_and_explained() {
    let step = Step { id: 2, begin: Begin::Trigger, ..Step::default() };
    let setup_ = Setup { beside: vec![step], ..Setup::default() };
    let mut harness = open_with(Settings { setup: setup_, ..Settings::default() });
    click(&mut harness, "Step 2: Left click, Needs fixing");
    harness.get_by_label("Choose the key or button first.");
    click(&mut harness, "Starts: trigger key: none. Click to choose one");
    assert_eq!(harness.state().acts, [Act::Choose(Choosing::BeginTrigger)]);
    let key = Combo::plain(Key::new(0x21));
    harness.state_mut().view.choose_key(Choosing::BeginTrigger, key);
    harness.run_steps(3);
    choose(&mut harness, "Starts: when", "I release a key");
    let expected = Trigger {
        edge: Edge::Release,
        input: Some(Input::Key(Key::new(0x21))),
        ..Trigger::default()
    };
    assert_eq!(setup(&harness).beside[0].begin_on, expected);
    assert!(harness.state().view.ready().is_some());

    choose(&mut harness, "Starts: when", "I press a mouse button");
    click(&mut harness, "Starts: Back");
    let input = setup(&harness).beside[0].begin_on.input;
    assert_eq!(input, Some(Input::Button(Button::Back)));
    choose(&mut harness, "Starts: when", "A step in order ends");
    harness.get_by_label("Choose a step first.");
    assert_eq!(setup(&harness).beside[0].begin_on.source, Source::StepEnd);
}

#[test]
fn changes_are_undone_with_the_keyboard() {
    let mut harness = open();
    type_into(&mut harness, "Every, in milliseconds", "2500");
    choose(&mut harness, "Add step", "Click");
    click(&mut harness, "Clicks: Double");
    let edited = setup(&harness).clone();
    let undo = |harness: &mut Harness<Test>| {
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        harness.run_steps(3);
    };
    undo(&mut harness);
    assert_eq!(setup(&harness).order[1].clicks, 1);
    undo(&mut harness);
    assert_eq!(only(&harness).interval_ms, 2500);
    resize(&mut harness);
    undo(&mut harness);
    assert_eq!(*setup(&harness), Setup::default(), "a number is undone in one go");
    for _ in 0..3 {
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Y);
        harness.run_steps(3);
    }
    assert_eq!(*setup(&harness), edited);
}

#[test]
fn typing_in_two_steps_is_two_changes() {
    let mut harness = open();
    choose(&mut harness, "Add step", "Click");
    click(&mut harness, "Step 1: Left click, 100 times");
    type_into(&mut harness, "Every, in milliseconds", "200");
    click(&mut harness, "Step 2: Left click, once");
    type_into(&mut harness, "Every, in milliseconds", "300");
    click(&mut harness, "Undo");
    let intervals: Vec<_> = setup(&harness).order.iter().map(|step| step.interval_ms).collect();
    assert_eq!(intervals, [200, 100]);
}

#[test]
fn a_step_moved_into_the_order_can_always_be_fixed() {
    let end_on = Trigger { source: Source::StepEnd, step: Some(1), ..Trigger::default() };
    let step = Step { id: 2, until_trigger: true, end_on, end: Ends::Trigger, ..Step::default() };
    let setup_ = Setup { beside: vec![step], ..Setup::default() };
    let mut harness = open_with(Settings { setup: setup_, ..Settings::default() });
    click(&mut harness, "Step 2: Left click, with the run");
    harness.get_by_role_and_label(egui::accesskit::Role::RadioButton, "Runs: In order").click();
    harness.run_steps(3);
    harness.state_mut().view.choose_key(Choosing::EndTrigger, Combo::plain(Key::new(0x21)));
    harness.run_steps(3);
    assert!(harness.state().view.ready().is_some());
}

#[test]
fn a_number_that_starts_with_1_can_be_typed_with_one_step_left() {
    let setup_ = Setup { stop: StopRule::Rounds, rounds: 5, ..Setup::default() };
    let mut harness = open_with(Settings { setup: setup_, ..Settings::default() });
    harness.get_by_label("Number of rounds").focus();
    harness.run_steps(2);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    harness.key_press(egui::Key::Backspace);
    for digit in ["1", "5"] {
        harness.run_steps(2);
        harness.get_by_label("Number of rounds").type_text(digit);
    }
    harness.run_steps(3);
    assert_eq!(setup(&harness).rounds, 15);
}

#[test]
fn choosing_a_key_ends_when_its_button_is_gone() {
    let mut harness = open();
    click(&mut harness, "Press with: Key");
    harness.state_mut().view.choosing = Some(Choosing::Key);
    harness.run_steps(2);
    assert_eq!(harness.state().acts, []);
    click(&mut harness, "Press with: Mouse");
    assert!(harness.state().acts.contains(&Act::CancelChoosing));
}

#[test]
fn a_hold_stays_a_hold_when_something_is_added_alongside() {
    let mut harness = open();
    click(&mut harness, "Action: Hold down");
    choose(&mut harness, "Add step", "Key press, alongside");
    assert_eq!((setup(&harness).order.len(), setup(&harness).beside.len()), (0, 2));
    assert!(harness.state().view.ready().is_some());
}

#[test]
fn a_setup_is_saved_changed_and_opened_again() {
    let mut harness = open();
    click(&mut harness, "Right button");
    click(&mut harness, "Save");
    type_into(&mut harness, "Name of the setup", "Mining");
    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);
    assert!(harness.query_by_label("Changed").is_none());
    click(&mut harness, "Clicks: Double");
    harness.get_by_label("Changed");
    choose(&mut harness, "Setup: Mining", "New");
    assert_eq!(*setup(&harness), Setup::default());
    choose(&mut harness, "Unnamed setup", "Mining, changed");
    assert_eq!((only(&harness).button, only(&harness).clicks), (Button::Right, 2));
    choose(&mut harness, "Setup: Mining", "Go back to how it was saved");
    assert_eq!(only(&harness).clicks, 1);
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    harness.run_steps(3);
    assert_eq!(only(&harness).clicks, 2, "that can be undone");
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::S);
    harness.run_steps(3);
    assert!(harness.query_by_label("Changed").is_none());
}

#[test]
fn a_name_that_is_taken_is_refused() {
    let mut harness = open();
    choose(&mut harness, "Unnamed setup", "Save as…");
    type_into(&mut harness, "Name of the setup", "Mining");
    click(&mut harness, "Save");
    choose(&mut harness, "Setup: Mining", "Save as…");
    assert!(harness.query_by_label("There is already a setup with this name.").is_none());
    type_into(&mut harness, "Name of the setup", "mining");
    harness.get_by_label("There is already a setup with this name.");
    harness.key_press(egui::Key::Enter);
    harness.run_steps(3);
    harness.get_by_label("Name of the setup");
    type_into(&mut harness, "Name of the setup", "Fishing");
    click(&mut harness, "Save");
    choose(&mut harness, "Setup: Fishing", "Rename…");
    type_into(&mut harness, "Name of the setup", "Cooking");
    click(&mut harness, "Rename");
    choose(&mut harness, "Setup: Cooking", "Rename…");
    harness.key_press(egui::Key::Escape);
    harness.run_steps(3);
    let names = |harness: &Harness<Test>| {
        let setups = &harness.state().view.settings.library.setups;
        setups.iter().map(|named| named.name.clone()).collect::<Vec<_>>()
    };
    assert_eq!(names(&harness), ["Mining", "Cooking"]);
    choose(&mut harness, "Setup: Cooking", "Delete");
    assert_eq!(names(&harness), ["Mining"]);
    choose(&mut harness, "Setup: Mining", "Bring back “Cooking”");
    assert_eq!(names(&harness), ["Mining", "Cooking"]);
}

#[test]
fn a_new_name_never_goes_to_another_setup() {
    let mut harness = open();
    assert!(harness.state().view.can_close());
    choose(&mut harness, "Unnamed setup", "Save as…");
    type_into(&mut harness, "Name of the setup", "Mine");
    click(&mut harness, "Save");
    choose(&mut harness, "Setup: Mine", "Rename…");
    assert!(!harness.state().view.can_close());
    // As when a file is dropped on the window.
    let named = harness.state().view.settings.library.setups.clone();
    harness.state_mut().view.import(named, &mut vec![]).unwrap();
    harness.run_steps(3);
    assert!(harness.query_by_label("Name of the setup").is_none());
    harness.get_by_label("Setup: Mine (2)");
}

#[test]
fn undo_stays_within_one_setup() {
    let mut harness = open();
    click(&mut harness, "Clicks: Double");
    choose(&mut harness, "Unnamed setup", "New");
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    harness.run_steps(3);
    assert_eq!(*setup(&harness), Setup::default());
    choose(&mut harness, "More", "Export all setups…");
    assert_eq!(harness.state().acts, [Act::Export { all: true }]);
    let exported = harness.state().view.exported(true);
    assert_eq!((exported.len(), exported[0].1.order[0].clicks), (1, 2));
}

#[test]
fn an_update_is_offered_and_can_wait() {
    let release: Release =
        serde_json::from_str(r#"{"version":"9.8.7","notes":"Better.","url":"","signature":""}"#)
            .unwrap();
    let mut harness = open();
    harness.state_mut().view.update = Update::Found(release.clone());
    harness.run_steps(2);
    harness.get_by_label("Better.");
    click(&mut harness, "Update and restart");
    harness.state_mut().view.update = Update::Loading(release.clone(), 0.42);
    harness.run_steps(2);
    harness.get_by_label("Getting Clickwork 9.8.7: 42 %");
    click(&mut harness, "Cancel");
    harness.state_mut().view.update = Update::Cancelling(release.clone());
    harness.run_steps(2);
    harness.get_by_label("Cancelling…");
    harness.state_mut().view.update = Update::Ready(release.clone());
    harness.run_steps(2);
    click(&mut harness, "Restart now");
    assert_eq!(harness.state().acts, [Act::GetUpdate, Act::CancelUpdate, Act::Restart]);
    harness.state_mut().view.update = Update::Found(release);
    harness.run_steps(2);
    click(&mut harness, "Later");
    assert!(harness.query_by_label("Better.").is_none());
}

/// Two setups: "Mining" with a right click and "Fishing", which is open, with a middle click.
fn open_two() -> Harness<'static, Test> {
    let mut harness = open();
    for (button, name) in [("Right button", "Mining"), ("Middle button", "Fishing")] {
        click(&mut harness, button);
        let shown = harness.query_by_label("Setup: Mining").is_some();
        choose(&mut harness, if shown { "Setup: Mining" } else { "Unnamed setup" }, "Save as…");
        type_into(&mut harness, "Name of the setup", name);
        click(&mut harness, "Save");
    }
    harness
}

#[test]
fn an_import_keeps_what_was_not_saved() {
    let mut harness = open_two();
    click(&mut harness, "Clicks: Triple");
    let new = vec![Named { name: "New".into(), setup: Setup::default(), draft: None }];
    harness.state_mut().view.import(new, &mut vec![]).unwrap();
    harness.run_steps(3);
    harness.get_by_label("Setup: New");
    choose(&mut harness, "Setup: New", "Fishing, changed");
    assert_eq!((only(&harness).button, only(&harness).clicks), (Button::Middle, 3));
}

#[test]
fn an_export_has_every_setup_as_it_is_now() {
    let mut harness = open_two();
    click(&mut harness, "Clicks: Double");
    choose(&mut harness, "Setup: Fishing", "Mining");
    click(&mut harness, "Clicks: Triple");
    let look = |all| {
        let exported = harness.state().view.exported(all).into_iter();
        let look =
            |(name, setup): (String, Setup)| (name, setup.order[0].button, setup.order[0].clicks);
        exported.map(look).collect::<Vec<_>>()
    };
    let mining = ("Mining".to_owned(), Button::Right, 3);
    assert_eq!(look(false), std::slice::from_ref(&mining));
    // The one that is open, and the changes that were left in the other one.
    assert_eq!(look(true), [mining, ("Fishing".to_owned(), Button::Middle, 2)]);
}

#[test]
fn going_back_to_how_it_was_saved_shows_those_numbers() {
    let mut harness = open_two();
    type_into(&mut harness, "Every, in milliseconds", "777");
    choose(&mut harness, "Setup: Fishing", "Go back to how it was saved");
    harness.run_steps(3);
    assert_eq!(only(&harness).interval_ms, 100, "the field doesn't write 777 back");
}

#[test]
fn another_setup_never_gets_a_key_that_was_asked_for_this_one() {
    let mut harness = open_two();
    // Both have a key, or it would end because there is nothing to choose.
    click(&mut harness, "Press with: Key");
    choose(&mut harness, "Setup: Fishing", "Mining");
    click(&mut harness, "Press with: Key");
    harness.state_mut().view.choosing = Some(Choosing::Key);
    harness.state_mut().acts.clear();
    choose(&mut harness, "Setup: Mining", "Fishing, changed");
    assert!(harness.state().acts.contains(&Act::CancelChoosing));
}

#[test]
fn undo_leaves_the_setup_alone_while_its_name_is_typed() {
    let mut harness = open();
    click(&mut harness, "Clicks: Double");
    choose(&mut harness, "Unnamed setup", "Save as…");
    harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    harness.run_steps(3);
    assert_eq!(only(&harness).clicks, 2);
}

#[test]
fn after_times_in_the_simple_window_is_always_one_round() {
    let setup_ = Setup { rounds: 5, ..Setup::default() };
    let mut harness = open_with(Settings { setup: setup_, ..Settings::default() });
    click(&mut harness, "Stop: After a count");
    assert_eq!((setup(&harness).rounds, harness.state().view.width()), (1, WIDTH));
}

#[test]
fn a_spot_can_be_typed() {
    let mut harness = open();
    click(&mut harness, "Where: Fixed spot");
    type_into(&mut harness, "Spot, x in pixels", "12");
    assert!(harness.state().view.ready().is_none());
    type_into(&mut harness, "Spot, y in pixels", "34");
    assert_eq!(only(&harness).spot, Some((12, 34)));
    assert!(harness.state().view.ready().is_some());
    // One that is picked replaces it, also in the fields.
    harness.state_mut().view.choose_spot((-5, 6));
    harness.run_steps(3);
    assert_eq!(only(&harness).spot, Some((-5, 6)));
    click(&mut harness, "Where: At the cursor");
    click(&mut harness, "Where: Fixed spot");
    assert_eq!(only(&harness).spot, Some((-5, 6)));
}

#[test]
fn side_buttons_can_click_too() {
    let mut harness = open();
    click(&mut harness, "Forward button");
    assert_eq!(only(&harness).button, Button::Forward);
    assert!(harness.state().view.ready().is_some());
}

#[test]
fn a_trigger_remembers_its_key_while_it_is_a_button() {
    let begin_on = Trigger { input: Some(Input::Key(Key::new(0x21))), ..Trigger::default() };
    let step = Step { id: 2, begin: Begin::Trigger, begin_on, ..Step::default() };
    let setup_ = Setup { beside: vec![step], ..Setup::default() };
    let mut harness = open_with(Settings { setup: setup_, ..Settings::default() });
    harness.get_by_label_contains("Step 2: ").click();
    harness.run_steps(3);
    choose(&mut harness, "Starts: when", "I press a mouse button");
    click(&mut harness, "Starts: Back");
    choose(&mut harness, "Starts: when", "I press a key");
    assert_eq!(setup(&harness).beside[0].begin_on, begin_on);
    choose(&mut harness, "Starts: when", "I press a mouse button");
    let input = setup(&harness).beside[0].begin_on.input;
    assert_eq!(input, Some(Input::Button(Button::Back)));
}

#[test]
fn the_result_belongs_to_the_setup_that_ran() {
    let mut harness = open_two();
    let progress = Progress { total: 7, round: 1, ..Progress::default() };
    let status = Status { state: State::Idle, progress, end: Some(End::Stopped) };
    harness.state_mut().view.status = status;
    harness.run_steps(3);
    click(&mut harness, "Action: Hold down");
    harness.get_by_label("Stopped. Pressed 7 times.");
    choose(&mut harness, "Setup: Fishing", "Mining");
    assert!(harness.query_by_label("Stopped. Pressed 7 times.").is_none());
}

#[test]
fn the_start_key_says_why_nothing_starts() {
    let mut harness = open();
    harness.state_mut().view.notice = Some("Your settings were damaged.".into());
    type_into(&mut harness, "Every, in milliseconds", "0");
    for _ in 0..2 {
        harness.state_mut().view.explain_hotkey();
    }
    harness.run_steps(3);
    let notice = "Your settings were damaged.\nF6 didn't start anything. First fix what is marked.";
    assert_eq!(harness.state().view.notice.as_deref(), Some(notice), "and what was there stays");
    harness.get_by_label(notice);
    click(&mut harness, "Close");
    assert!(harness.query_by_label(notice).is_none());
}

#[test]
fn the_simple_window_has_undo_without_the_keyboard() {
    let mut harness = open();
    click(&mut harness, "Clicks: Double");
    choose(&mut harness, "More", "Undo (Ctrl+Z)");
    assert_eq!(only(&harness).clicks, 1);
    choose(&mut harness, "More", "Redo (Ctrl+Y)");
    assert_eq!(only(&harness).clicks, 2);
}

/// A screen reader only has the names to tell controls apart.
#[test]
fn no_two_controls_have_the_same_name() {
    let step = Step { id: 2, begin: Begin::Trigger, until_trigger: true, ..Step::default() };
    let order = vec![Step { end: Ends::Time, ..Step::default() }];
    let setup_ = Setup { order, beside: vec![step], stop: StopRule::Time, ..Setup::default() };
    let mut harness = open_with(Settings { setup: setup_, ..Settings::default() });
    for row in ["Step 1: Left click, 1 s", "Step 2: Left click, Needs fixing"] {
        click(&mut harness, row);
        let mut names: Vec<_> = harness
            .get_all_by_role(egui::accesskit::Role::RadioButton)
            .filter_map(|node| node.accesskit_node().label())
            .collect();
        let count = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), count, "{names:?}");
    }
}

/// Everything at once: long names, all rows, warnings and problems.
#[test]
fn the_list_fits_in_its_window() {
    let trigger = |source| Trigger { source, ..Trigger::default() };
    for source in [Source::Me, Source::Sequence, Source::StepStart] {
        for kind in [Kind::Mouse, Kind::Key] {
            let step = Step {
                kind,
                combo: LONG,
                fixed_spot: true,
                interval_ms: 1,
                times: u32::MAX,
                end: Ends::Trigger,
                begin: Begin::Trigger,
                begin_on: trigger(source),
                until_trigger: true,
                end_on: trigger(source),
                ..Step::default()
            };
            let hold = Step { id: 2, action: Action::Hold, ..step.clone() };
            let long = Step { id: 3, end: Ends::Times, interval_ms: u32::MAX, ..step.clone() };
            let group = Step { id: 4, kind: Kind::Group, repeats: u32::MAX, ..step.clone() };
            let setup = Setup {
                order: vec![long, Step { steps: vec![Step { id: 5, ..step.clone() }], ..group }],
                beside: vec![step, hold],
                stop: StopRule::Time,
                time_ms: u32::MAX,
                ..Setup::default()
            };
            for selected in 0..5 {
                let settings = Settings { setup: setup.clone(), ..Settings::default() };
                let mut harness = open_with(settings);
                let rows: Vec<_> = harness
                    .get_all_by_role(egui::accesskit::Role::RadioButton)
                    .filter_map(|node| node.accesskit_node().label())
                    .filter(|label| label.starts_with("Step ") && label.contains(':'))
                    .collect();
                assert_eq!(rows.len(), 5);
                click(&mut harness, &rows[selected]);
                assert_everything_fits(&harness, LIST_WIDTH);
            }
        }
    }
}

#[test]
fn a_run_of_steps_shows_where_it_is() {
    let wait = Step { id: 2, kind: Kind::Wait, time_ms: 2000, ..Step::default() };
    let beside = Step { id: 3, kind: Kind::Key, ..Step::default() };
    let setup = Setup {
        order: vec![Step { times: 50, ..Step::default() }, wait],
        beside: vec![beside],
        ..Setup::default()
    };
    let mut harness = open_with(Settings { setup, ..Settings::default() });
    let progress = |step, count| Progress {
        round: 3,
        step: Some(step),
        count,
        beside: vec![(3, 7)],
        total: 99,
    };
    let status = |progress| Status { state: State::Running, progress, end: None };
    harness.state_mut().view.status = status(progress(1, 12));
    harness.run_steps(2);
    for text in ["1. Left click", "Round 3, 12 of 50 times", "Also: Press E"] {
        harness.get_by_label(text);
    }
    click(&mut harness, "Pause");
    assert_eq!(harness.state().acts, [Act::Pause(true)]);
    harness.state_mut().view.status = status(progress(2, 0));
    harness.run_steps(2);
    harness.get_by_label("Round 3, 2 s");

    // One round to try is shown in the list, which can't be changed meanwhile.
    harness.state_mut().view.trying = true;
    harness.state_mut().acts.clear();
    harness.run_steps(3);
    let before = self::setup(&harness).clone();
    click(&mut harness, "Undo");
    click(&mut harness, "Step 1: Left click, 50 times");
    assert_eq!(*self::setup(&harness), before);
    click(&mut harness, "Stop (F6)");
    assert_eq!(harness.state().acts, [Act::Stop]);
}

fn many() -> Harness<'static, Test> {
    let order = (1..=16).map(|id| Step { id, times: 1, ..Step::default() }).collect();
    let setup = Setup { order, ..Setup::default() };
    let mut harness = open_with(Settings { setup, ..Settings::default() });
    harness.set_size(vec2(LIST_WIDTH, 600.0));
    harness.run_steps(3);
    harness
}

#[test]
fn start_is_in_sight_on_a_small_screen() {
    let mut long = many();
    let mut simple = open();
    simple.set_size(vec2(WIDTH, 600.0));
    simple.run_steps(3);
    for harness in [&mut long, &mut simple] {
        assert!(harness.state().view.height > 600.0, "it doesn't fit");
        let area = harness.get_by_label("Start").rect();
        assert!(area.top() > 0.0 && area.bottom() <= 600.0, "{area:?}");
        click(harness, "Start");
        assert_eq!(harness.state().acts, [Act::Start]);
    }
}

#[test]
fn a_long_list_scrolls_to_the_step_that_moves_or_gets_the_focus() {
    let mut harness = many();
    let start = harness.get_by_label("Start").rect().top();
    let shown = |harness: &Harness<Test>, step: &str| {
        let area = harness.get_by_label(step).rect();
        area.top() > 0.0 && area.bottom() < start
    };
    assert!(!shown(&harness, "Step 16: Left click, once"));
    harness.get_by_label("Step 16: Left click, once").focus();
    harness.run_steps(30);
    assert!(shown(&harness, "Step 16: Left click, once"));
    harness.key_press(egui::Key::Space);
    harness.run_steps(3);
    // The editor stays where it is, so this can be done from there.
    for _ in 0..15 {
        click(&mut harness, "Move up");
    }
    harness.run_steps(30);
    assert_eq!(setup(&harness).order[0].id, 16);
    assert!(shown(&harness, "Step 1: Left click, once"));
}

#[test]
fn the_keyboard_moves_and_removes_a_step() {
    let mut harness = many();
    click(&mut harness, "Step 3: Left click, once");
    harness.get_by_label("Step 3: Left click, once").focus();
    harness.run_steps(2);
    harness.key_press_modifiers(egui::Modifiers::ALT, egui::Key::ArrowUp);
    harness.run_steps(3);
    // The focus went along with it, so it goes on.
    harness.key_press_modifiers(egui::Modifiers::ALT, egui::Key::ArrowUp);
    harness.run_steps(3);
    let ids = |harness: &Harness<Test>| -> Vec<u32> {
        setup(harness).order.iter().take(4).map(|step| step.id).collect()
    };
    assert_eq!(ids(&harness), [3, 1, 2, 4]);
    harness.get_by_label("1. Left click");
    for _ in 0..2 {
        harness.key_press(egui::Key::Delete);
        harness.run_steps(3);
    }
    assert_eq!(ids(&harness), [2, 4, 5, 6]);
    click(&mut harness, "Undo");
    click(&mut harness, "Undo");
    assert_eq!(ids(&harness)[..2], [3, 1]);
    // In a field these keys are for the text.
    harness.get_by_label("Every, in milliseconds").focus();
    harness.run_steps(2);
    harness.key_press(egui::Key::Delete);
    harness.run_steps(3);
    assert_eq!(setup(&harness).order.len(), 16);
}

#[test]
fn the_picture_of_the_mouse_can_be_clicked() {
    let mut harness = open();
    // Beside the first name is the left button, and the picture has the same height as the names.
    let names = harness.get_by_label("Left button").rect();
    let middle = names.left() - 8.0 - 62.0;
    for (x, y, button) in [
        (25.0, 20.0, Button::Right),
        (0.0, 32.0, Button::Middle),
        (-49.0, 72.0, Button::Forward),
        (-49.0, 96.0, Button::Back),
        (-25.0, 20.0, Button::Left),
        // This isn't a button, so nothing changes.
        (0.0, 110.0, Button::Left),
    ] {
        let place = egui::pos2(middle + x, names.top() + y);
        harness.hover_at(place);
        harness.run_steps(2);
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton {
                pos: place,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            harness.run_steps(2);
        }
        assert_eq!(only(&harness).button, button, "at {x}, {y}");
    }
}

#[test]
fn a_countdown_that_is_too_long_is_explained() {
    let mut harness = open();
    let text = "The countdown is 60 seconds at most.";
    type_into(&mut harness, "Countdown after clicking Start, in seconds", "90");
    harness.get_by_label(text);
    assert_eq!(harness.state().view.settings.countdown, 60);
    type_into(&mut harness, "Countdown after clicking Start, in seconds", "60");
    assert!(harness.query_by_label(text).is_none());
}

#[test]
fn a_long_result_is_not_wider_than_the_window() {
    for mut harness in [open(), many()] {
        for end in [End::Stopped, End::Crashed] {
            let progress = Progress { total: u64::MAX, round: u64::MAX, ..Progress::default() };
            harness.state_mut().view.status =
                Status { state: State::Running, progress: progress.clone(), end: None };
            harness.run_steps(2);
            harness.state_mut().view.status =
                Status { state: State::Idle, progress, end: Some(end) };
            harness.run_steps(3);
            harness.get_by_label_contains(if end == End::Crashed { "error" } else { "Stopped" });
            let width = harness.state().view.width();
            assert_everything_fits(&harness, width);
        }
    }
}

fn focused(harness: &Harness<Test>) -> Option<String> {
    let nodes = harness.root().children_recursive();
    let mut nodes = nodes.filter(|node| node.accesskit_node().is_focused());
    nodes.next().and_then(|node| node.accesskit_node().label())
}

fn scroll(harness: &mut Harness<Test>, place: egui::Pos2, y: f32) {
    harness.hover_at(place);
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, y),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run_steps(40);
}

#[test]
fn the_list_can_be_scrolled_while_a_round_is_tried() {
    let mut harness = many();
    let go = |harness: &mut Harness<Test>, step| {
        let progress = Progress { step: Some(step), round: 1, ..Progress::default() };
        harness.state_mut().view.trying = true;
        harness.state_mut().view.status = Status { state: State::Running, progress, end: None };
        harness.run_steps(40);
    };
    let top =
        |harness: &Harness<Test>| harness.get_by_label("Step 1: Left click, once").rect().top();
    go(&mut harness, 1);
    let before = top(&harness);
    scroll(&mut harness, egui::pos2(200.0, 200.0), -200.0);
    assert!(top(&harness) < before - 100.0, "{} was {before}", top(&harness));
    go(&mut harness, 2);
    let area = harness.get_by_label("Step 2: Left click, once").rect();
    assert!(area.top() > 60.0, "the next step is shown again: {area:?}");
}

#[test]
fn another_setup_begins_at_its_top() {
    let order: Vec<_> = (1..=16).map(|id| Step { id, times: 1, ..Step::default() }).collect();
    let setup = Setup { order, ..Setup::default() };
    let named = |name: &str| Named { name: name.into(), setup: setup.clone(), draft: None };
    let mut settings = Settings { setup: setup.clone(), ..Settings::default() };
    settings.library.setups = vec![named("One"), named("Two")];
    settings.library.open = Some(0);
    let mut harness = open_with(settings);
    harness.set_size(vec2(LIST_WIDTH, 600.0));
    harness.run_steps(3);
    let tops = |harness: &Harness<Test>| {
        ["Step 1: Left click, once", "Move up"].map(|name| harness.get_by_label(name).rect().top())
    };
    let before = tops(&harness);
    scroll(&mut harness, egui::pos2(200.0, 200.0), -300.0);
    scroll(&mut harness, egui::pos2(600.0, 200.0), -300.0);
    assert!(tops(&harness).iter().zip(before).all(|(now, before)| *now < before));
    click(&mut harness, "Setup: One");
    click(&mut harness, "Two");
    harness.run_steps(40);
    assert!(tops(&harness).iter().zip(before).all(|(now, before)| (now - before).abs() < 10.0));
    // The same for another step, and the first one again.
    scroll(&mut harness, egui::pos2(600.0, 200.0), -300.0);
    click(&mut harness, "Step 2: Left click, once");
    click(&mut harness, "Step 1: Left click, once");
    assert_eq!(tops(&harness)[1], before[1]);
}

#[test]
fn messages_leave_room_on_a_small_screen() {
    let mut harness = open();
    harness.set_size(vec2(WIDTH, 600.0));
    let mut release: Release =
        serde_json::from_str(r#"{"version":"9.8.7","notes":"","url":"","signature":""}"#).unwrap();
    release.notes = "Something new.\n".repeat(20);
    harness.state_mut().view.update = Update::Found(release);
    harness.state_mut().view.notice = Some("Something is wrong.\n".repeat(6));
    harness.run_steps(5);
    let bottom = |label: &str| harness.get_by_label(label).rect().bottom();
    assert!(bottom("Start") <= 600.0, "{}", bottom("Start"));
    let room = harness.get_by_label("Stop: With F6").rect().top() - bottom("More");
    assert!(room > 150.0, "{room}");
}

#[test]
fn a_long_name_leaves_room_for_the_buttons() {
    for name in ["Weekly mushrooms", "WWWWWWWWWWWWWWWWWWWW", "Mining and fishing"] {
        let mut settings = Settings::default();
        let setup = Setup::default();
        settings.library.setups = vec![Named { name: name.into(), setup, draft: None }];
        settings.library.open = Some(0);
        settings.setup.order[0].clicks = 2;
        let harness = open_with(settings);
        let changed = harness.get_by_label("Changed").rect();
        let save = harness.get_by_label("Save").rect();
        assert!(changed.right() < save.left(), "{name}: {changed:?} {save:?}");
        assert!(harness.get_by_label_contains("Setup: ").rect().right() < changed.left());
    }
}

#[test]
fn a_trigger_is_chosen_with_the_keyboard() {
    let step = Step { id: 2, begin: Begin::Trigger, ..Step::default() };
    let setup_ = Setup { beside: vec![step], ..Setup::default() };
    let mut harness = open_with(Settings { setup: setup_, ..Settings::default() });
    click(&mut harness, "Step 2: Left click, Needs fixing");
    let press = |harness: &mut Harness<Test>, key| {
        harness.key_press(key);
        harness.run_steps(5);
    };
    harness.get_by_label("Starts: when").focus();
    harness.run_steps(2);
    press(&mut harness, egui::Key::Space);
    harness.get_by_label("I release a key").focus();
    harness.run_steps(2);
    press(&mut harness, egui::Key::Space);
    assert_eq!(setup(&harness).beside[0].begin_on.edge, Edge::Release);
    assert!(harness.query_by_label("I press a mouse button").is_none(), "still open");
    assert_eq!(focused(&harness).as_deref(), Some("Starts: when"));
    press(&mut harness, egui::Key::Space);
    harness.get_by_label("I press a mouse button");
    press(&mut harness, egui::Key::Escape);
    assert!(harness.query_by_label("I press a mouse button").is_none(), "still open");
    assert_eq!(focused(&harness).as_deref(), Some("Starts: when"));
}

#[test]
fn a_clicked_step_can_be_removed_with_the_keyboard() {
    let mut harness = many();
    let row = harness.get_by_label("Step 3: Left click, once").rect().center();
    harness.hover_at(row);
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos: row,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run_steps(2);
    }
    for left in (0..16).rev() {
        harness.key_press(egui::Key::Delete);
        harness.run_steps(3);
        if left == 1 {
            // The window with one step has no list, and there Delete does nothing.
            assert_eq!(focused(&harness).as_deref(), Some("Add step"));
            harness.key_press(egui::Key::Delete);
            harness.run_steps(3);
            assert_eq!(setup(&harness).order.len(), 1);
            break;
        }
        assert_eq!(setup(&harness).order.len(), left);
        assert!(focused(&harness).is_some_and(|name| name.starts_with("Step ")), "{left}");
    }
}

#[test]
fn a_screen_reader_hears_what_start_does() {
    let says = |setup: Setup| {
        let harness = open_with(Settings { setup, ..Settings::default() });
        harness.get_by_label("Start").accesskit_node().description()
    };
    assert_eq!(says(Setup::default()).as_deref(), Some("Runs until you press F6"));
    let empty = Setup { order: vec![], ..Setup::default() };
    assert_eq!(says(empty).as_deref(), Some("First add a step"));
}

fn click_at(harness: &mut Harness<Test>, place: egui::Pos2) {
    harness.hover_at(place);
    harness.run_steps(2);
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos: place,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run_steps(3);
    }
}

#[test]
fn a_step_is_removed_without_leaving_the_one_that_is_edited() {
    let mut harness = many();
    click(&mut harness, "Step 3: Left click, once");
    click(&mut harness, "Right button");
    let row = harness.get_by_label("Step 1: Left click, once").rect();
    click_at(&mut harness, egui::pos2(row.right() - 18.0, row.center().y));
    assert_eq!(setup(&harness).order[0].id, 2);
    assert_eq!(setup(&harness).order.len(), 15);
    harness.get_by_label("2. Right click");
    // The one that is edited: the next one takes its place.
    click(&mut harness, "Remove step 2: Right click");
    harness.get_by_label("2. Left click");
    assert_eq!(setup(&harness).order[1].id, 4);
    click(&mut harness, "Undo");
    assert_eq!(setup(&harness).order[1].button, Button::Right);
    // Beside the cross, a step is only selected.
    let row = harness.get_by_label("Step 1: Left click, once").rect();
    click_at(&mut harness, egui::pos2(row.right() - 45.0, row.center().y));
    assert_eq!(setup(&harness).order.len(), 15);
    harness.get_by_label("1. Left click");
}

#[test]
fn a_group_is_removed_with_what_is_in_it() {
    let inside = Step { id: 3, times: 1, ..Step::default() };
    let group = Step { id: 2, kind: Kind::Group, steps: vec![inside], ..Step::default() };
    let last = Step { id: 4, kind: Kind::Wait, ..Step::default() };
    let order = vec![Step { times: 1, ..Step::default() }, group, last];
    let setup_ = Setup { order, ..Setup::default() };
    let mut harness = open_with(Settings { setup: setup_, ..Settings::default() });
    click(&mut harness, "Step 3: Left click, once");
    click(&mut harness, "Remove step 2: Group");
    let ids: Vec<_> = setup(&harness).order.iter().map(|step| step.id).collect();
    assert_eq!(ids, [1, 4]);
    harness.get_by_label("2. Wait");
}

#[test]
fn nothing_is_removed_while_a_round_is_tried() {
    let mut harness = many();
    assert!(harness.query_by_label("Remove step 1: Left click").is_some());
    harness.state_mut().view.trying = true;
    harness.state_mut().view.status =
        Status { state: State::Running, progress: Progress::default(), end: None };
    harness.run_steps(3);
    assert!(harness.query_by_label("Remove step 1: Left click").is_none());
}
