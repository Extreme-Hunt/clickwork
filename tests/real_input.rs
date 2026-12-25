//! Tests with real mouse and keyboard input, aimed at a small window of their own.
//!
//! They move the mouse, so they only run when asked for:
//! `cargo test --test real_input -- --ignored --test-threads=1`
#![cfg(windows)]

use clickwork::{
    engine::Command::{self, *},
    model::{Action, Begin, Button, Combo, Edge, Input, Key, Kind, Setup, Step, StopRule, Trigger},
    platform::{self, Blocked, Desktop, Event, Listener, System, TAG},
    runner::{End, Runner, State},
    sender::Sender,
};
use std::{
    env, fs,
    io::{BufRead, BufReader},
    path::PathBuf,
    process::{Child, Command as Process, Stdio},
    sync::mpsc::{self, Receiver},
    thread::sleep,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR},
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        HiDpi::{GetDpiForSystem, GetDpiForWindow},
        Input::{KeyboardAndMouse::*, RAWINPUTDEVICE, RegisterRawInputDevices},
        WindowsAndMessaging::*,
    },
};
use windows::core::{BOOL, w};

const E: Key = Key::new(0x12);
const CTRL: Key = Key::new(0x1D);
const F6: Key = Key::new(0x40);
const F13: Key = Key::new(0x64);
const SIZE: i32 = 240;

fn sender() -> Sender<Desktop> {
    Sender::new(Desktop::new().unwrap())
}

fn ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

// ---- The window, in a process of its own, because Clickwork never clicks its own windows ----

#[test]
#[ignore = "started by the other tests"]
fn window_process() {
    let Ok(place) = env::var("CLICKWORK_TEST_WINDOW") else { return };
    let (x, y) = place.split_once(',').unwrap();
    platform::init();
    unsafe {
        let window = open_window(x.parse().unwrap(), y.parse().unwrap());
        println!("\n@ready {}", GetDpiForWindow(window));
        pump(|| false);
    }
}

unsafe fn open_window(x: i32, y: i32) -> HWND {
    unsafe {
        let class = WNDCLASSW {
            lpfnWndProc: Some(report),
            hInstance: GetModuleHandleW(None).unwrap().into(),
            lpszClassName: w!("ClickworkTest"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let (name, instance) = (class.lpszClassName, Some(class.hInstance));
        let style = WS_POPUP | WS_VISIBLE;
        CreateWindowExW(
            WS_EX_TOPMOST,
            name,
            name,
            style,
            x,
            y,
            SIZE,
            SIZE,
            None,
            None,
            instance,
            None,
        )
        .unwrap()
    }
}

unsafe fn pump(done: impl Fn() -> bool) {
    unsafe {
        let mut message = MSG::default();
        while !done() && GetMessageW(&mut message, None, 0, 0).0 > 0 {
            DispatchMessageW(&message);
        }
    }
}

unsafe extern "system" fn report(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let button = match message {
            WM_LBUTTONDOWN => "down left",
            WM_LBUTTONUP => "up left",
            WM_MBUTTONDOWN => "down middle",
            WM_MBUTTONUP => "up middle",
            WM_RBUTTONDOWN => "down right",
            WM_RBUTTONUP => "up right",
            WM_XBUTTONDOWN if w.0 >> 16 == 1 => "down back",
            WM_XBUTTONUP if w.0 >> 16 == 1 => "up back",
            WM_XBUTTONDOWN => "down forward",
            WM_XBUTTONUP => "up forward",
            WM_KEYDOWN | WM_SYSKEYDOWN => "keydown",
            WM_KEYUP | WM_SYSKEYUP => "keyup",
            WM_DESTROY => {
                PostQuitMessage(0);
                ""
            }
            _ => return DefWindowProcW(window, message, w, l),
        };
        let ours = GetMessageExtraInfo().0 as usize == TAG;
        if button.starts_with("key") {
            println!("@{button} {:#x} {} {ours}", l.0 >> 16 & 0xFF, l.0 >> 24 & 1);
        } else if !button.is_empty() {
            let at = GetMessagePos();
            println!("@{button} {} {} {ours}", at as u16 as i16, (at >> 16) as u16 as i16);
        }
        LRESULT(0)
    }
}

struct Window {
    child: Child,
    lines: Receiver<String>,
    middle: (i32, i32),
    dpi: String,
}

impl Window {
    fn open(x: i32, y: i32) -> Self {
        platform::init();
        let mut child = Process::new(env::current_exe().unwrap())
            .args(["--exact", "window_process", "--ignored", "--nocapture"])
            .env("CLICKWORK_TEST_WINDOW", format!("{x},{y}"))
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        let (sender, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in output.lines().map_while(Result::ok) {
                if let Some(line) = line.strip_prefix('@') {
                    let _ = sender.send(line.to_owned());
                }
            }
        });
        let ready = lines.recv_timeout(ms(5000)).expect("the window opens");
        let dpi = ready.strip_prefix("ready ").unwrap().to_owned();
        Self { child, lines, middle: (x + SIZE / 2, y + SIZE / 2), dpi }
    }

    /// Opens it with the keyboard focus, which a click gives it.
    fn open_focused() -> (Self, Sender<Desktop>) {
        let window = Self::open(300, 300);
        let mut sender = sender();
        window.focus(&mut sender);
        (window, sender)
    }

    fn focus(&self, sender: &mut Sender<Desktop>) {
        let (x, y) = self.middle;
        assert!(sender.send(&[
            MoveTo(x, y),
            MouseDown(Button::Left),
            MouseUp(Button::Left),
            MoveBack
        ]));
        assert_eq!(self.next(2).len(), 2);
    }

    /// The next `count` lines, or fewer if they don't come.
    fn next(&self, count: usize) -> Vec<String> {
        (0..count).map_while(|_| self.lines.recv_timeout(ms(1500)).ok()).collect()
    }

    fn assert_silent(&self) {
        assert_eq!(self.lines.recv_timeout(ms(300)), Err(mpsc::RecvTimeoutError::Timeout));
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn cursor() -> (i32, i32) {
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point) }.unwrap();
    (point.x, point.y)
}

fn is_down(key: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(key.0.into()) < 0 }
}

/// Input as if it came from the user: without Clickwork's tag.
fn user_key(key: Key, down: bool) {
    let mut flags = KEYEVENTF_SCANCODE;
    if !down {
        flags |= KEYEVENTF_KEYUP;
    }
    if key.extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    let ki = KEYBDINPUT { wScan: key.scan, dwFlags: flags, ..Default::default() };
    send(INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } });
}

fn user_mouse(flags: MOUSE_EVENT_FLAGS) {
    let mi = MOUSEINPUT { dwFlags: flags, ..Default::default() };
    send(INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } });
}

fn send(input: INPUT) {
    assert_eq!(unsafe { SendInput(&[input], size_of::<INPUT>() as i32) }, 1);
    sleep(ms(30));
}

fn listen(hotkey: Key) -> (Listener, Receiver<Event>) {
    let (sender, events) = mpsc::channel();
    (
        Listener::start(hotkey, move |event| {
            let _ = sender.send(event);
        })
        .unwrap(),
        events,
    )
}

/// A run of one step, until it is stopped.
fn only(step: Step) -> Setup {
    Setup { order: vec![step], ..Setup::default() }
}

fn key_step(key: Key) -> Step {
    Step { kind: Kind::Key, combo: Combo::plain(key), ..Step::default() }
}

fn events(receiver: &Receiver<Event>) -> Vec<Event> {
    sleep(ms(100));
    receiver.try_iter().collect()
}

fn folder(name: &str) -> PathBuf {
    let folder = env::temp_dir().join("clickwork-tests").join(name);
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    folder
}

fn wait_until(what: &str, done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < ms(5000), "waited too long: {what}");
        sleep(ms(5));
    }
}

/// Another keyboard layout, for as long as a test needs it.
struct Layout {
    layout: HKL,
    /// It wasn't there before, so it has to go again.
    is_new: bool,
}

impl Layout {
    fn french() -> Self {
        unsafe {
            let mut before = [HKL::default(); 64];
            let count = GetKeyboardLayoutList(Some(&mut before)) as usize;
            let layout = LoadKeyboardLayoutW(w!("0000040C"), KLF_NOTELLSHELL).unwrap();
            Self { layout, is_new: !before[..count].contains(&layout) }
        }
    }
}

impl Layout {
    /// In the window in front, and only there. An app gets back the usual one with the focus.
    fn use_in_front(&self) {
        unsafe {
            let front = GetForegroundWindow();
            let layout = LPARAM(self.layout.0 as isize);
            PostMessageW(Some(front), WM_INPUTLANGCHANGEREQUEST, WPARAM(0), layout).unwrap();
            let thread = GetWindowThreadProcessId(front, None);
            wait_until("it has the layout", || GetKeyboardLayout(thread) == self.layout);
        }
    }
}

impl Drop for Layout {
    fn drop(&mut self) {
        if self.is_new {
            let _ = unsafe { UnloadKeyboardLayout(self.layout) };
        }
    }
}

// ---- Sending ----

#[test]
#[ignore = "moves the mouse"]
fn clicks_land_on_the_exact_pixel_of_every_screen() {
    unsafe extern "system" fn add(_: HMONITOR, _: HDC, area: *mut RECT, list: LPARAM) -> BOOL {
        unsafe { (*(list.0 as *mut Vec<RECT>)).push(*area) };
        true.into()
    }
    platform::init();
    let mut screens: Vec<RECT> = vec![];
    let list = LPARAM(&raw mut screens as isize);
    unsafe { EnumDisplayMonitors(None, None, Some(add), list) }.unwrap();
    for screen in screens {
        let (left, top) = (screen.left + 101, screen.top + 101);
        let window = Window::open(left, top);
        println!("screen {screen:?}, {} dpi", window.dpi);
        let mut sender = sender();
        let before = cursor();
        for (x, y) in [(left, top), (left + 77, top + 133), (left + SIZE - 1, top + SIZE - 1)] {
            for (button, name) in [
                (Button::Left, "left"),
                (Button::Middle, "middle"),
                (Button::Right, "right"),
                (Button::Back, "back"),
                (Button::Forward, "forward"),
            ] {
                let click = [MoveTo(x, y), MouseDown(button), MouseUp(button), MoveBack];
                assert!(sender.send(&click));
                let expected =
                    [format!("down {name} {x} {y} true"), format!("up {name} {x} {y} true")];
                assert_eq!(window.next(2), expected);
                assert_eq!(cursor(), before);
            }
        }
    }
}

#[test]
#[ignore = "moves the mouse"]
fn a_click_ends_where_it_began_even_if_the_user_moves_the_mouse() {
    let window = Window::open(300, 300);
    let mut sender = sender();
    let (x, y) = window.middle;
    sender.send(&[MoveTo(x, y), MouseDown(Button::Left)]);
    unsafe { SetCursorPos(x + 400, y) }.unwrap();
    assert!(sender.send(&[MouseUp(Button::Left), MoveBack]));
    assert_eq!(
        window.next(2),
        [format!("down left {x} {y} true"), format!("up left {x} {y} true")]
    );
}

#[test]
#[ignore = "presses keys"]
fn keys_arrive_in_order_as_physical_keys() {
    let (window, mut sender) = Window::open_focused();
    let left_arrow = Key { scan: 0x4B, extended: true };
    let right_ctrl = Key { scan: 0x1D, extended: true };
    let shift_e = [Key::new(0x2A), E];
    for keys in [vec![E], shift_e.to_vec(), vec![left_arrow], vec![right_ctrl], vec![F13]] {
        let downs: Vec<Command> = keys.iter().map(|k| KeyDown(*k)).collect();
        assert!(sender.send(&downs));
        assert!(sender.send(&sender.releases()));
        let line = |down, k: &Key| format!("{down} {:#x} {} true", k.scan, u8::from(k.extended));
        let expected: Vec<String> = keys
            .iter()
            .map(|k| line("keydown", k))
            .chain(keys.iter().rev().map(|k| line("keyup", k)))
            .collect();
        assert_eq!(window.next(expected.len()), expected);
    }
}

#[test]
#[ignore = "presses keys"]
fn a_key_that_the_user_holds_is_never_released() {
    let (window, mut sender) = Window::open_focused();
    let (_listener, _events) = listen(F6);
    user_key(CTRL, true);
    assert!(sender.send(&[KeyDown(CTRL), KeyDown(E)]));
    assert!(sender.send(&[KeyUp(E), KeyUp(CTRL)]));
    sleep(ms(50));
    let still_down = is_down(VK_CONTROL);
    user_key(CTRL, false);
    assert!(still_down, "Clickwork released the user's Ctrl");
    assert!(!is_down(VK_CONTROL));
    let expected =
        ["keydown 0x1d 0 false", "keydown 0x12 0 true", "keyup 0x12 0 true", "keyup 0x1d 0 false"];
    assert_eq!(window.next(4), expected);
}

// ---- Listening ----

#[test]
#[ignore = "presses keys"]
fn the_hotkey_toggles_once_and_other_apps_do_not_see_it() {
    let (window, mut sender) = Window::open_focused();
    let (listener, received) = listen(F6);
    for _ in 0..5 {
        user_key(F6, true); // held down: Windows repeats it
    }
    user_key(F6, false);
    assert_eq!(events(&received), [Event::Hotkey]);
    window.assert_silent();

    sleep(ms(300));
    sender.send(&[KeyDown(F6), KeyUp(F6)]);
    assert_eq!(events(&received), [], "its own input isn't the hotkey");
    window.lines.try_iter().count();

    let press = |keys: &[Key]| {
        keys.iter().for_each(|k| user_key(*k, true));
        keys.iter().rev().for_each(|k| user_key(*k, false));
    };
    press(&[CTRL, F6]);
    assert_eq!(events(&received), [], "Ctrl+F6 belongs to other apps");
    assert_eq!(window.next(4).len(), 4);
    Desktop::new().unwrap().run_started(vec![]);
    press(&[CTRL, F6]);
    Desktop::new().unwrap().run_ended();
    assert_eq!(events(&received), [Event::Hotkey], "during a run it always stops");
    assert_eq!(window.next(2).len(), 2);

    listener.set_hotkey(F13);
    sleep(ms(50));
    press(&[F6]);
    assert_eq!(events(&received), []);
    press(&[F13]);
    assert_eq!(events(&received), [Event::Hotkey]);
}

#[test]
#[ignore = "presses keys"]
fn choosing_a_key_keeps_it_from_other_apps() {
    let (window, _sender) = Window::open_focused();
    let (listener, received) = listen(F6);
    let shift = Key::new(0x2A);
    let press = |keys: &[Key]| {
        keys.iter().for_each(|k| user_key(*k, true));
        keys.iter().rev().for_each(|k| user_key(*k, false));
    };
    let capture = |keys: &[Key]| {
        listener.capture_key();
        sleep(ms(50));
        press(keys);
        events(&received)
    };
    let ctrl_e = Combo { ctrl: true, ..Combo::plain(E) };
    assert_eq!(capture(&[CTRL, E]), [Event::Captured(ctrl_e)]);
    assert_eq!(capture(&[shift]), [Event::Captured(Combo::plain(shift))]);
    assert_eq!(capture(&[F6]), [Event::Captured(Combo::plain(F6))]);
    window.assert_silent();

    listener.capture_key();
    listener.cancel();
    sleep(ms(50));
    press(&[E]);
    assert_eq!(events(&received), []);
    assert_eq!(window.next(2).len(), 2);
    assert_eq!(platform::key_name(Key::new(0x39)).to_lowercase(), "space");
}

#[test]
#[ignore = "moves the mouse"]
fn picking_a_spot_does_not_click_it() {
    let (window, mut sender) = Window::open_focused();
    let (listener, received) = listen(F6);
    let (x, y) = window.middle;
    sender.send(&[MoveTo(x, y)]);
    let click = || {
        user_mouse(MOUSEEVENTF_LEFTDOWN);
        user_mouse(MOUSEEVENTF_LEFTUP);
    };
    listener.pick_spot();
    sleep(ms(50));
    click();
    assert_eq!(events(&received), [Event::Picked(Some(cursor()))]);
    window.assert_silent();
    click();
    assert_eq!(window.next(2).len(), 2, "afterwards clicks work as usual");

    listener.pick_spot();
    sleep(ms(50));
    user_key(Key::new(0x01), true);
    user_key(Key::new(0x01), false);
    assert_eq!(events(&received), [Event::Picked(None)]);
    window.assert_silent();
}

// ---- Running ----

#[test]
#[ignore = "moves the mouse"]
fn a_run_clicks_on_time_and_puts_the_cursor_back() {
    let window = Window::open(300, 300);
    let runner = Runner::new(&folder("clicks"), || {}).unwrap();
    let controls = runner.controls();
    let before = cursor();
    let step = Step {
        clicks: 2,
        interval_ms: 20,
        fixed_spot: true,
        spot: Some(window.middle),
        times: 100,
        ..Step::default()
    };
    let setup = Setup { stop: StopRule::Rounds, ..only(step) };
    let start = Instant::now();
    controls.start(setup, Duration::ZERO);
    wait_until("the run ends", || controls.status().end.is_some());
    let time = start.elapsed();
    assert_eq!(controls.status().end, Some(End::Finished));
    assert_eq!(controls.status().progress.total, 100);
    assert_eq!(cursor(), before);
    println!("100 double clicks, one per 20 ms: {time:?}");
    assert!((ms(1980)..ms(2100)).contains(&time), "{time:?}");
    let (x, y) = window.middle;
    let lines = window.next(400);
    assert_eq!(lines.len(), 400);
    for (i, line) in lines.iter().enumerate() {
        let side = if i % 2 == 0 { "down" } else { "up" };
        assert_eq!(*line, format!("{side} left {x} {y} true"), "line {i}");
    }
}

#[test]
#[ignore = "presses keys"]
fn short_intervals_are_kept_up() {
    let (window, _sender) = Window::open_focused();
    let runner = Runner::new(&folder("fast"), || {}).unwrap();
    // Windows takes a while for each press and release, so 1,000 is out of reach at 1 ms.
    for (interval_ms, least) in [(1, 600), (2, 470), (3, 320)] {
        let step = Step { interval_ms, ..key_step(F13) };
        let setup = Setup { stop: StopRule::Time, time_ms: 1000, ..only(step) };
        runner.controls().start(setup, Duration::ZERO);
        wait_until("the run ends", || {
            let status = runner.controls().status();
            status.end.is_some() && status.progress.total > 0
        });
        let count = runner.controls().status().progress.total;
        println!("{interval_ms} ms: {count} presses in a second");
        assert!(count > least, "{interval_ms} ms: {count}");
        assert_eq!(window.next(2 * count as usize).len(), 2 * count as usize);
    }
}

#[test]
#[ignore = "presses keys"]
fn stopping_releases_a_held_key() {
    let (window, _sender) = Window::open_focused();
    let folder = folder("hold");
    let runner = Runner::new(&folder, || {}).unwrap();
    let controls = runner.controls();
    let combo = Combo { ctrl: true, ..Combo::plain(F13) };
    let hold = only(Step { combo, action: Action::Hold, ..key_step(F13) });
    controls.arm(Some(hold.clone()));
    controls.toggle();
    wait_until("the key is down", || is_down(VK_F13));
    assert!(folder.join("held.json").exists());
    controls.toggle();
    wait_until("the key is up", || !is_down(VK_F13) && !is_down(VK_CONTROL));
    wait_until("the run ends", || controls.status().state == State::Idle);
    assert_eq!(controls.status().end, Some(End::Stopped));
    assert!(!folder.join("held.json").exists());

    controls.start(hold, Duration::ZERO);
    wait_until("the key is down", || is_down(VK_F13));
    drop(runner);
    assert!(!is_down(VK_F13) && !is_down(VK_CONTROL), "closing releases it");
    assert_eq!(window.next(8).len(), 8);
}

#[test]
#[ignore = "presses keys"]
fn a_countdown_can_be_canceled() {
    let (window, _sender) = Window::open_focused();
    let runner = Runner::new(&folder("countdown"), || {}).unwrap();
    let controls = runner.controls();
    let setup = only(key_step(F13));
    controls.start(setup, ms(400));
    sleep(ms(100));
    assert!(matches!(controls.status().state, State::Countdown(_)));
    controls.toggle();
    wait_until("it stops", || controls.status().end == Some(End::Stopped));
    sleep(ms(400));
    window.assert_silent();
}

#[test]
#[ignore = "started by the other tests"]
fn holding_process() {
    let Ok(folder) = env::var("CLICKWORK_TEST_HOLD") else { return };
    let runner = Runner::new(folder.as_ref(), || {}).unwrap();
    let hold = only(Step { action: Action::Hold, ..key_step(F13) });
    runner.controls().start(hold, Duration::ZERO);
    sleep(ms(20_000));
}

#[test]
#[ignore = "presses keys"]
fn a_key_left_down_by_a_killed_app_is_released_at_the_next_start() {
    let (_window, _sender) = Window::open_focused();
    let folder = folder("killed");
    let mut child = Process::new(env::current_exe().unwrap())
        .args(["--exact", "holding_process", "--ignored"])
        .env("CLICKWORK_TEST_HOLD", &folder)
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    wait_until("the key is down", || is_down(VK_F13));
    child.kill().unwrap();
    child.wait().unwrap();
    assert!(is_down(VK_F13), "a killed app can't release it itself");
    let _runner = Runner::new(&folder, || {}).unwrap();
    wait_until("the key is up", || !is_down(VK_F13));
    assert!(!folder.join("held.json").exists());
}

#[test]
#[ignore = "moves the mouse"]
fn its_own_window_is_never_clicked() {
    platform::init();
    let own = std::thread::spawn(|| unsafe {
        let window = open_window(600, 300);
        SetTimer(Some(window), 1, 2500, None);
        let start = Instant::now();
        pump(|| start.elapsed() > ms(2400));
        let _ = DestroyWindow(window);
    });
    sleep(ms(200));
    let runner = Runner::new(&folder("own"), || {}).unwrap();
    let controls = runner.controls();
    let spot = Some((600 + SIZE / 2, 300 + SIZE / 2));
    let step = Step { fixed_spot: true, spot, ..Step::default() };
    controls.start(only(step.clone()), Duration::ZERO);
    sleep(ms(500));
    assert_eq!(controls.status().state, State::Waiting(Blocked::OwnWindow));
    assert_eq!(controls.status().progress.total, 0);
    controls.stop();
    wait_until("it stops", || controls.status().state == State::Idle);
    controls.start(only(Step { spot: Some((-99_999, 5)), ..step }), Duration::ZERO);
    sleep(ms(200));
    assert_eq!(controls.status().state, State::Waiting(Blocked::NoScreen));
    drop(runner);
    own.join().unwrap();
}

#[test]
#[ignore = "presses keys"]
fn a_hold_waits_for_the_user_and_comes_back_after_a_tap() {
    let (_window, _sender) = Window::open_focused();
    let (_listener, _events) = listen(F6);
    let folder = folder("in-use");
    let runner = Runner::new(&folder, || {}).unwrap();
    let controls = runner.controls();
    let hold = only(Step { action: Action::Hold, ..key_step(F13) });
    user_key(F13, true);
    controls.start(hold, Duration::ZERO);
    wait_until("it waits", || controls.status().state == State::Waiting(Blocked::InUse));
    user_key(F13, false);
    wait_until("the hold starts", || is_down(VK_F13));
    wait_until("it runs", || controls.status().state == State::Running);

    user_key(F13, true);
    user_key(F13, false);
    sleep(ms(200));
    assert!(is_down(VK_F13), "the hold went on after the tap");
    controls.stop();
    wait_until("the key is up", || !is_down(VK_F13));
}

#[test]
#[ignore = "presses keys"]
fn short_presses_and_numpad_keys_are_released_after_a_kill_too() {
    let (_window, mut sender) = Window::open_focused();
    let folder = folder("short");
    let runner = Runner::new(&folder, || {}).unwrap();
    let setup = only(key_step(F13));
    runner.controls().start(setup, Duration::ZERO);
    wait_until("it runs", || runner.controls().status().progress.total > 1);
    assert!(folder.join("held.json").exists(), "short presses are noted as well");
    drop(runner);
    assert!(!folder.join("held.json").exists());

    let seven = Key::new(0x47);
    assert!(sender.send(&[KeyDown(seven)]));
    sleep(ms(30));
    assert!(is_down(VK_NUMPAD7) || is_down(VK_HOME));
    let mut next = Sender::new(Desktop::new().unwrap());
    next.adopt(&[KeyUp(seven)]);
    assert!(next.send(&next.releases()));
    sleep(ms(30));
    assert!(!is_down(VK_NUMPAD7) && !is_down(VK_HOME));
}

#[test]
#[ignore = "presses keys"]
fn the_hotkey_works_after_a_release_that_was_missed() {
    let (_window, _sender) = Window::open_focused();
    let (_listener, received) = listen(F6);
    user_key(CTRL, true);
    // Released where Clickwork couldn't see it, as in an administrator window.
    let flags = KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP;
    let ki = KEYBDINPUT { wScan: 0x1D, dwFlags: flags, dwExtraInfo: TAG, ..Default::default() };
    send(INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } });
    user_key(F6, true);
    user_key(F6, false);
    assert_eq!(events(&received), [Event::Hotkey]);
}

/// A run whose triggers are heard, as in the app.
fn run_with_triggers(name: &str, setup: Setup) -> (Runner, Listener) {
    let runner = Runner::new(&folder(name), || {}).unwrap();
    let controls = runner.controls();
    let listener = Listener::start(F6, {
        let controls = controls.clone();
        move |event| match event {
            Event::Input(input, edge) => controls.input(input, edge),
            Event::Hotkey => {
                controls.toggle();
            }
            Event::Pause => controls.toggle_pause(),
            _ => {}
        }
    })
    .unwrap();
    controls.start(setup, Duration::ZERO);
    wait_until("it runs", || controls.status().state == State::Running);
    sleep(ms(100));
    (runner, listener)
}

/// From the press of `input` until its release.
fn while_held(input: Input, step: Step) -> Setup {
    let trigger = |edge| Trigger { edge, input: Some(input), ..Trigger::default() };
    let step = Step {
        begin: Begin::Trigger,
        begin_on: trigger(Edge::Press),
        until_trigger: true,
        end_on: trigger(Edge::Release),
        ..step
    };
    Setup { order: vec![], beside: vec![step], ..Setup::default() }
}

#[test]
#[ignore = "presses keys"]
fn a_step_runs_while_the_user_holds_a_key() {
    const F15: Key = Key::new(0x66);
    let (window, _sender) = Window::open_focused();
    let step = Step { interval_ms: 50, ..key_step(F13) };
    let (runner, _listener) = run_with_triggers("while", while_held(Input::Key(F15), step));
    window.assert_silent();
    user_key(F15, true);
    // A held key repeats itself.
    user_key(F15, true);
    sleep(ms(300));
    let count = runner.controls().status().progress.total;
    assert!((6..=9).contains(&count), "{count}");
    user_key(F15, false);
    sleep(ms(100));
    assert!(!is_down(VK_F13));
    window.lines.try_iter().count();
    window.assert_silent();
}

#[test]
#[ignore = "presses keys"]
fn a_hold_goes_on_after_the_user_lets_go_of_the_same_key() {
    let (_window, _sender) = Window::open_focused();
    let mut setup = while_held(Input::Key(F13), Step { action: Action::Hold, ..key_step(F13) });
    setup.beside[0].end_on.edge = Edge::Press;
    let (_runner, _listener) = run_with_triggers("lock", setup);
    user_key(F13, true);
    sleep(ms(100));
    user_key(F13, false);
    sleep(ms(200));
    assert!(is_down(VK_F13), "it is still held");
    user_key(F13, true);
    user_key(F13, false);
    sleep(ms(200));
    assert!(!is_down(VK_F13), "the second press ended it");
}

#[test]
#[ignore = "presses keys"]
fn a_release_that_was_missed_is_noticed_later() {
    let (_window, _sender) = Window::open_focused();
    let (_listener, received) = listen(F6);
    let watched = Input::Key(F13);
    Desktop::new().unwrap().run_started(vec![watched]);
    user_key(F13, true);
    assert_eq!(Desktop::new().unwrap().missed_releases(), []);
    // Released where Clickwork couldn't see it, as in an administrator window.
    let flags = KEYEVENTF_SCANCODE | KEYEVENTF_KEYUP;
    let ki = KEYBDINPUT { wScan: F13.scan, dwFlags: flags, dwExtraInfo: TAG, ..Default::default() };
    send(INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } });
    assert_eq!(Desktop::new().unwrap().missed_releases(), [watched]);
    assert_eq!(Desktop::new().unwrap().missed_releases(), []);
    user_key(F13, true);
    user_key(F13, false);
    Desktop::new().unwrap().run_ended();
    let press = Event::Input(watched, Edge::Press);
    assert_eq!(events(&received), [press, press, Event::Input(watched, Edge::Release)]);
}

/// Fast clicks while holding the left button: the step presses what the user is holding.
#[test]
#[ignore = "moves the mouse"]
fn a_step_can_click_the_button_that_the_user_holds() {
    let (window, mut sender) = Window::open_focused();
    let step = Step { interval_ms: 50, ..Step::default() };
    let setup = while_held(Input::Button(Button::Left), step);
    let (runner, _listener) = run_with_triggers("turbo", setup);
    let (x, y) = window.middle;
    let before = cursor();
    sender.send(&[MoveTo(x, y)]);
    sleep(ms(50));
    user_mouse(MOUSEEVENTF_LEFTDOWN);
    sleep(ms(300));
    let state = runner.controls().status().state;
    user_mouse(MOUSEEVENTF_LEFTUP);
    sleep(ms(100));
    let count = runner.controls().status().progress.total;
    sender.send(&[MoveBack]);
    assert_eq!(state, State::Running);
    assert!((6..=9).contains(&count), "{count}");
    assert!(!is_down(VK_LBUTTON));
    let lines: Vec<String> = window.lines.try_iter().collect();
    let downs = lines.iter().filter(|line| line.starts_with("down left")).count();
    assert_eq!(downs as u64, count + 1, "each one arrives, and the user's own: {lines:?}");
    assert!(cursor().0.abs_diff(before.0) < 50, "the mouse is back");
}

#[test]
#[ignore = "presses keys"]
fn steps_in_order_can_be_paused_and_wait_for_the_user() {
    let (window, _sender) = Window::open_focused();
    let trigger = Trigger { input: Some(Input::Key(Key::new(0x66))), ..Trigger::default() };
    let wait = Step {
        id: 2,
        kind: Kind::Wait,
        end: clickwork::model::End::Trigger,
        end_on: trigger,
        ..Step::default()
    };
    let hold = Step {
        id: 3,
        action: Action::Hold,
        end: clickwork::model::End::Time,
        time_ms: 400,
        ..key_step(F13)
    };
    let setup = Setup { order: vec![wait, hold], stop: StopRule::Rounds, ..Setup::default() };
    let (runner, _listener) = run_with_triggers("wait", setup);
    let controls = runner.controls();
    window.assert_silent();
    assert_eq!(controls.status().progress.step, Some(2));
    user_key(Key::new(0x66), true);
    user_key(Key::new(0x66), false);
    wait_until("the hold starts", || is_down(VK_F13));
    controls.pause(true);
    wait_until("it is released", || !is_down(VK_F13));
    assert_eq!(controls.status().state, State::Paused);
    sleep(ms(500));
    assert_eq!(controls.status().state, State::Paused, "the hold has time left");
    controls.pause(false);
    wait_until("the hold goes on", || is_down(VK_F13));
    wait_until("the run ends", || controls.status().end == Some(End::Finished));
    assert!(!is_down(VK_F13));
}

/// The app itself, from its settings file to its exit.
#[test]
#[ignore = "moves the mouse"]
fn the_app_starts_with_the_hotkey_and_closes_cleanly() {
    const F14: Key = Key::new(0x65);
    let window = Window::open(300, 300);
    let folder = folder("app");
    let (x, y) = window.middle;
    let settings = format!(
        r#"{{"version":1,"hotkey":{{"scan":101,"extended":false}},"window":[900,60],
            "setup":{{"interval_ms":20,"fixed_spot":true,"spot":[{x},{y}]}}}}"#
    );
    fs::write(folder.join("settings.json"), settings).unwrap();
    let app = || {
        let mut app = Process::new(env!("CARGO_BIN_EXE_clickwork"));
        app.env("CLICKWORK_DIR", &folder).spawn().unwrap()
    };
    let find = || unsafe { FindWindowW(None, w!("Clickwork test")) };
    let mut first = app();
    wait_until("the app opens", || find().is_ok());
    sleep(ms(1000));

    let mut second = app();
    assert!(second.wait().unwrap().success());
    assert!(first.try_wait().unwrap().is_none(), "only the second copy closes");

    user_key(F14, true);
    user_key(F14, false);
    assert_eq!(window.next(20).len(), 20);
    user_key(F14, true);
    user_key(F14, false);
    sleep(ms(100));
    window.lines.try_iter().count();
    window.assert_silent();

    unsafe { PostMessageW(Some(find().unwrap()), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
    let start = Instant::now();
    while first.try_wait().unwrap().is_none() {
        assert!(start.elapsed() < ms(5000), "the app doesn't close");
        sleep(ms(20));
    }
    assert!(first.wait().unwrap().success());
    let (saved, notice) = clickwork::store::load(&folder);
    assert_eq!(
        (saved.setup.order[0].spot, saved.setup.order[0].interval_ms, notice),
        (Some((x, y)), 20, None)
    );
}

/// Starting, clicking the panel and stopping all leave the keyboard with the app in front.
#[test]
#[ignore = "moves the mouse"]
fn the_running_panel_never_takes_the_focus() {
    const F14: Key = Key::new(0x65);
    let (window, mut sender) = Window::open_focused();
    let folder = folder("panel");
    // At the right edge of the screen, where the window itself wouldn't fit.
    let (width, dpi) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetDpiForSystem()) };
    let x = width * 96 / dpi as i32 - 490;
    let settings = r#"{"version":1,"hotkey":{"scan":101,"extended":false},"window":[900,60],
        "panel":[PANEL,400],"setup":{"device":"Key","interval_ms":50,"combo":{"ctrl":false,
        "shift":false,"alt":false,"win":false,"key":{"scan":100,"extended":false}}}}"#
        .replace("PANEL", &x.to_string());
    fs::write(folder.join("settings.json"), settings).unwrap();
    let mut app = Process::new(env!("CARGO_BIN_EXE_clickwork"));
    let mut app = app.env("CLICKWORK_DIR", &folder).spawn().unwrap();
    let find = || unsafe { FindWindowW(None, w!("Clickwork test")) };
    wait_until("the app opens", || find().is_ok());
    sleep(ms(1200));
    window.focus(&mut sender);
    let front = unsafe { GetForegroundWindow() };
    let panel = find().unwrap();
    assert_ne!(front, panel);
    let area = || {
        let mut area = RECT::default();
        unsafe { GetWindowRect(panel, &mut area) }.unwrap();
        area
    };
    let normal = area();

    user_key(F14, true);
    user_key(F14, false);
    sleep(ms(600));
    assert_eq!(unsafe { GetForegroundWindow() }, front, "starting took the focus");
    let small = area();
    println!("window {normal:?}, panel {small:?}");
    assert!(small.bottom - small.top < 200, "{small:?}");
    assert!(window.next(4).len() == 4, "the keys arrive");

    // The Stop button is on the right.
    let (x, y) = (small.right - 50, small.top + 50);
    sender.send(&[MoveTo(x, y), MouseDown(Button::Left)]);
    sleep(ms(80));
    sender.send(&[MouseUp(Button::Left), MoveBack]);
    sleep(ms(800));
    let stopped = area();
    let after = unsafe { GetForegroundWindow() };
    window.lines.try_iter().count();
    window.assert_silent();
    app.kill().unwrap();
    app.wait().unwrap();
    assert_eq!(after, front, "clicking Stop took the focus");
    // Only higher, because it says how the run ended.
    let place = |area: RECT| (area.left, area.top, area.right);
    assert_eq!(place(stopped), place(normal), "the window came back as it was");
}

/// The key right of Tab is Q here, and A in an app with a French keyboard.
#[test]
#[ignore = "types"]
fn a_key_is_held_in_an_app_with_another_keyboard_layout() {
    let key = Key::new(0x10);
    let french = Layout::french();
    let (window, _sender) = Window::open_focused();
    let hold = only(Step { action: Action::Hold, ..key_step(key) });
    let (runner, _listener) = run_with_triggers("layout", hold.clone());
    runner.controls().stop();
    assert_eq!(window.next(2), ["keydown 0x10 0 true", "keyup 0x10 0 true"]);
    // Only now, because a new thread gets the layout that is in use.
    french.use_in_front();
    // Windows lets go of Ctrl when it changes the layout.
    sleep(ms(100));
    window.lines.try_iter().for_each(drop);
    runner.controls().start(hold, Duration::ZERO);
    assert_eq!(window.next(1), ["keydown 0x10 0 true"]);
    window.assert_silent();
    // A tap of the user is noticed, so its state is really known.
    user_key(key, true);
    user_key(key, false);
    assert_eq!(window.next(4).last().map(String::as_str), Some("keydown 0x10 0 true"));
    runner.controls().stop();
    assert_eq!(window.next(1), ["keyup 0x10 0 true"]);
}

#[test]
#[ignore = "types"]
fn the_pause_key_pauses_and_continues() {
    let pause = Key::new(0x45);
    let (window, _sender) = Window::open_focused();
    let hold = Step { action: Action::Hold, ..key_step(F13) };
    let (runner, _listener) = run_with_triggers("pause-key", only(hold));
    let controls = runner.controls();
    assert_eq!(window.next(1), ["keydown 0x64 0 true"]);
    let press = |down| {
        let flags = if down { KEYBD_EVENT_FLAGS(0) } else { KEYEVENTF_KEYUP };
        let ki =
            KEYBDINPUT { wVk: VK_PAUSE, wScan: pause.scan, dwFlags: flags, ..Default::default() };
        send(INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } });
    };
    press(true);
    press(false);
    wait_until("it pauses", || controls.status().state == State::Paused);
    assert_eq!(window.next(1), ["keyup 0x64 0 true"], "and no other app gets the Pause key");
    press(true);
    press(false);
    assert_eq!(window.next(1), ["keydown 0x64 0 true"]);
    controls.stop();
    assert_eq!(window.next(1), ["keyup 0x64 0 true"]);
}

/// The window library wants raw input, and then Windows skips the hooks of the program in front.
#[test]
#[ignore = "types and clicks"]
fn keys_are_heard_while_our_own_window_is_in_front() {
    platform::init();
    let window = unsafe { open_window(300, 300) };
    let keyboard = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 6, ..Default::default() };
    unsafe { RegisterRawInputDevices(&[keyboard], size_of::<RAWINPUTDEVICE>() as u32) }.unwrap();
    platform::hear_own_window();
    let (listener, events) = listen(F6);
    let middle = 300 + SIZE / 2;
    let click = [MoveTo(middle, middle), MouseDown(Button::Left), MouseUp(Button::Left), MoveBack];
    assert!(sender().send(&click));
    let handle_messages = || unsafe {
        let mut message = MSG::default();
        while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
            DispatchMessageW(&message);
        }
    };
    wait_until("it is in front", || {
        handle_messages();
        unsafe { GetForegroundWindow() == window }
    });
    listener.capture_key();
    sleep(ms(50));
    user_key(F13, true);
    user_key(F13, false);
    handle_messages();
    let chosen = events.recv_timeout(ms(1000));
    let _ = unsafe { DestroyWindow(window) };
    assert_eq!(chosen, Ok(Event::Captured(Combo::plain(F13))));
}
