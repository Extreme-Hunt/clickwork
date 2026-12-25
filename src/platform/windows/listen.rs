//! Listens for the hotkey in every app, and for the key or spot that someone is choosing.
//!
//! Everything runs on one thread of its own, because Windows drops hooks that answer slowly.
// The one thread_local here is const already, but clippy still asks for it on this toolchain.
#![allow(clippy::missing_const_for_thread_local)]

use super::{PAUSE, TAG, key_is_down, send::input_is_down, target, virtual_key};
use crate::{
    log,
    model::{Button, Combo, Edge, Input, Key},
};
use std::{
    cell::RefCell,
    sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering::Relaxed},
    sync::{Mutex, PoisonError, mpsc},
    thread::JoinHandle,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    System::{
        LibraryLoader::GetModuleHandleW,
        RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification},
        Threading::{
            GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
        },
    },
    UI::{
        Input::KeyboardAndMouse::{MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey},
        Input::{RAWINPUTDEVICE, RIDEV_REMOVE, RegisterRawInputDevices},
        WindowsAndMessaging::*,
    },
};
use windows::core::{Result, w};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Hotkey,
    /// The Pause key, during a run.
    Pause,
    Captured(Combo),
    /// `None` if it was canceled.
    Picked(Option<(i32, i32)>),
    /// The user pressed or released something that the run waits for.
    Input(Input, Edge),
    /// The screen is being locked, or Windows goes to sleep or shuts down.
    Leaving,
}

/// Keys that are down because the user pressed them: one bit for each key.
static HELD: [AtomicU64; 8] = [const { AtomicU64::new(0) }; 8];
/// The same for mouse buttons, as long as a run waits for one.
static HELD_BUTTONS: AtomicU8 = AtomicU8::new(0);
static RUNNING: AtomicBool = AtomicBool::new(false);
/// What the run waits for. Everything else that the user does is ignored.
static WATCHED: Mutex<Vec<Input>> = Mutex::new(vec![]);
static LISTENER: AtomicU32 = AtomicU32::new(0);

const SET_HOTKEY: u32 = WM_APP;
const CAPTURE: u32 = WM_APP + 1;
const PICK: u32 = WM_APP + 2;
const CANCEL: u32 = WM_APP + 3;
const WATCH: u32 = WM_APP + 4;

const LEFT_CTRL: Key = Key::new(0x1D);
const RIGHT_CTRL: Key = Key { scan: 0x1D, extended: true };
const LEFT_SHIFT: Key = Key::new(0x2A);
const RIGHT_SHIFT: Key = Key::new(0x36);
const LEFT_ALT: Key = Key::new(0x38);
const RIGHT_ALT: Key = Key { scan: 0x38, extended: true };
const LEFT_WIN: Key = Key { scan: 0x5B, extended: true };
const RIGHT_WIN: Key = Key { scan: 0x5C, extended: true };
const MODIFIERS: [Key; 8] =
    [LEFT_CTRL, RIGHT_CTRL, LEFT_SHIFT, RIGHT_SHIFT, LEFT_ALT, RIGHT_ALT, LEFT_WIN, RIGHT_WIN];

/// Longer than the longest delay before Windows repeats a held key.
const REPEAT: Duration = Duration::from_millis(1100);

/// From now on, `watched` is reported as `Event::Input`.
///
/// While running, the hotkey also counts together with Ctrl, Shift, Alt or Win, so that it always
/// stops the run. Otherwise Ctrl+F6 and the like stay available to other apps.
pub fn run_started(watched: Vec<Input>) {
    set_run(true, watched);
}

pub fn run_ended() {
    set_run(false, vec![]);
}

fn set_run(running: bool, watched: Vec<Input>) {
    *WATCHED.lock().unwrap_or_else(PoisonError::into_inner) = watched;
    RUNNING.store(running, Relaxed);
    // The listening thread has to set or remove the mouse hook itself.
    let _ = unsafe { PostThreadMessageW(LISTENER.load(Relaxed), WATCH, WPARAM(0), LPARAM(0)) };
}

/// What a run waits for and the user let go of without anyone telling us, as happens while an
/// administrator window is in front.
pub fn missed_releases() -> Vec<Input> {
    let watched = WATCHED.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let missed = |input: &Input| {
        let held = match *input {
            Input::Key(key) => pressed_by_user(key),
            Input::Button(button) => HELD_BUTTONS.load(Relaxed) & 1 << button as u8 != 0,
        };
        held && !input_is_down(*input)
    };
    let missed: Vec<Input> = watched.into_iter().filter(missed).collect();
    for input in &missed {
        match *input {
            Input::Key(key) => set_held(key, false),
            Input::Button(button) => set_button_held(button, false),
        }
    }
    missed
}

fn set_button_held(button: Button, down: bool) {
    let mask = 1 << button as u8;
    if down {
        HELD_BUTTONS.fetch_or(mask, Relaxed);
    } else {
        HELD_BUTTONS.fetch_and(!mask, Relaxed);
    }
}

fn is_watched(input: Input) -> bool {
    RUNNING.load(Relaxed) && WATCHED.lock().unwrap_or_else(PoisonError::into_inner).contains(&input)
}

fn bit(key: Key) -> (usize, u64) {
    let index = usize::from(key.scan & 0xFF) | usize::from(key.extended) << 8;
    (index / 64, 1 << (index % 64))
}

pub(super) fn pressed_by_user(key: Key) -> bool {
    let (word, mask) = bit(key);
    HELD[word].load(Relaxed) & mask != 0
}

/// Like `pressed_by_user`, but also asks Windows: the hook misses a release that happens in an
/// administrator window.
pub(super) fn user_holds(key: Key) -> bool {
    let held = pressed_by_user(key);
    if held && !key_is_down(key) {
        set_held(key, false);
        return false;
    }
    held
}

fn set_held(key: Key, down: bool) {
    let (word, mask) = bit(key);
    if down {
        HELD[word].fetch_or(mask, Relaxed);
    } else {
        HELD[word].fetch_and(!mask, Relaxed);
    }
}

pub struct Listener {
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}

impl Listener {
    /// `on_event` is called on the listening thread, and has to return at once.
    pub fn start(hotkey: Key, on_event: impl Fn(Event) + Send + 'static) -> Result<Self> {
        let (sender, receiver) = mpsc::channel();
        let thread = std::thread::Builder::new()
            .name("listener".into())
            .spawn(move || listen(hotkey, Box::new(on_event), &sender))
            .map_err(windows::core::Error::from)?;
        let thread_id =
            receiver.recv().unwrap_or_else(|_| Err(windows::Win32::Foundation::E_FAIL.into()))?;
        Ok(Self { thread_id, thread: Some(thread) })
    }

    pub fn set_hotkey(&self, key: Key) {
        self.post(SET_HOTKEY, usize::from(key.scan), isize::from(key.extended));
    }

    /// Reports the next key or combination as `Captured`. No other app sees it.
    pub fn capture_key(&self) {
        self.post(CAPTURE, 0, 0);
    }

    /// Reports the place of the next click as `Picked`. No other app sees the click.
    pub fn pick_spot(&self) {
        self.post(PICK, 0, 0);
    }

    /// Stops choosing a key or a spot, without an event.
    pub fn cancel(&self) {
        self.post(CANCEL, 0, 0);
    }

    fn post(&self, message: u32, wparam: usize, lparam: isize) {
        let _ =
            unsafe { PostThreadMessageW(self.thread_id, message, WPARAM(wparam), LPARAM(lparam)) };
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.post(WM_QUIT, 0, 0);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

struct State {
    on_event: Box<dyn Fn(Event)>,
    hotkey: Key,
    /// When the hotkey last went down, while it is held.
    hotkey_down: Option<Instant>,
    /// When the hook last saw the hotkey, so that `WM_HOTKEY` doesn't count it again.
    hook_saw: Option<Instant>,
    capturing: bool,
    /// Keys whose press was kept from other apps, so their release is too.
    swallowed: Vec<Key>,
    /// Only while picking a spot, or while a run waits for a mouse button.
    mouse_hook: Option<HHOOK>,
    picking: bool,
    /// The click has been chosen, and its release is still to come.
    picked: bool,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn with_state<T: Default>(action: impl FnOnce(&mut State) -> T) -> T {
    STATE.with(|state| {
        state.try_borrow_mut().ok().and_then(|mut s| s.as_mut().map(action)).unwrap_or_default()
    })
}

fn listen(hotkey: Key, on_event: Box<dyn Fn(Event)>, ready: &mpsc::Sender<Result<u32>>) {
    STATE.set(Some(State {
        on_event,
        hotkey,
        hotkey_down: None,
        hook_saw: None,
        capturing: false,
        swallowed: vec![],
        mouse_hook: None,
        picking: false,
        picked: false,
    }));
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let mut hook = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), None, 0) {
            Ok(hook) => hook,
            Err(error) => {
                let _ = ready.send(Err(error));
                return;
            }
        };
        let window = notice_window();
        if let Err(error) = &window {
            log::write(&format!("Locking and sleep won't stop a run: {error}"));
        }
        register(hotkey);
        LISTENER.store(GetCurrentThreadId(), Relaxed);
        let _ = ready.send(Ok(GetCurrentThreadId()));

        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            if !message.hwnd.is_invalid() {
                DispatchMessageW(&message);
                continue;
            }
            match message.message {
                WM_HOTKEY => {
                    if with_state(State::hotkey_without_hook) {
                        match SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), None, 0) {
                            Ok(new) => {
                                let _ = UnhookWindowsHookEx(hook);
                                hook = new;
                                log::write("Windows dropped the keyboard hook. It is back");
                            }
                            Err(error) => {
                                log::write(&format!("The keyboard hook can't come back: {error}"));
                            }
                        }
                    }
                }
                SET_HOTKEY => {
                    let extended = message.lParam.0 != 0;
                    let key = Key { scan: message.wParam.0 as u16, extended };
                    with_state(|state| {
                        state.hotkey = key;
                        state.hotkey_down = None;
                    });
                    register(key);
                }
                CAPTURE => with_state(|state| state.capturing = true),
                PICK => with_state(State::start_picking),
                WATCH => with_state(|state| {
                    state.update_mouse_hook();
                }),
                CANCEL => with_state(|state| {
                    state.capturing = false;
                    if !state.picked {
                        state.stop_picking();
                    }
                }),
                _ => {}
            }
        }
        let _ = UnhookWindowsHookEx(hook);
        LISTENER.store(0, Relaxed);
        with_state(|state| {
            state.picking = false;
            state.remove_mouse_hook();
        });
        let _ = UnregisterHotKey(None, 1);
        if let Ok(window) = window {
            let _ = DestroyWindow(window);
        }
    }
    for word in &HELD {
        word.store(0, Relaxed);
    }
}

/// The second way to receive the hotkey, in case Windows drops the hook. Neither works while an
/// administrator window is in front (tried 2026-12-25), so a run pauses there.
/// The window library asks Windows for raw input, which it doesn't need. With that, Windows skips our
/// own hooks while our window is in front. Call this when the window is made.
pub fn hear_own_window() {
    const GENERIC: u16 = 1;
    const MOUSE: u16 = 2;
    const KEYBOARD: u16 = 6;
    let remove = |usage| RAWINPUTDEVICE {
        usUsagePage: GENERIC,
        usUsage: usage,
        dwFlags: RIDEV_REMOVE,
        hwndTarget: HWND::default(),
    };
    let devices = [remove(MOUSE), remove(KEYBOARD)];
    let size = size_of::<RAWINPUTDEVICE>() as u32;
    if let Err(error) = unsafe { RegisterRawInputDevices(&devices, size) } {
        log::write(&format!("Keys in our own window may be missed: {error}"));
    }
}

fn register(key: Key) {
    unsafe {
        let _ = UnregisterHotKey(None, 1);
        // Another program may have it. The hook still sees it then.
        if let Err(error) = RegisterHotKey(None, 1, MOD_NOREPEAT, virtual_key(key).into()) {
            log::write(&format!("The start key has no second way to arrive: {error}"));
        }
    }
}

/// An invisible window, because Windows announces sleep, locking and shutting down to windows only.
fn notice_window() -> Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(notice),
            hInstance: instance,
            lpszClassName: w!("ClickworkNotices"),
            ..Default::default()
        };
        RegisterClassW(&class);
        let name = class.lpszClassName;
        let window = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            name,
            name,
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance),
            None,
        )?;
        if let Err(error) = WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION) {
            log::write(&format!("Locking won't stop a run: {error}"));
        }
        Ok(window)
    }
}

unsafe extern "system" fn notice(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let leaving = match message {
        WM_WTSSESSION_CHANGE => {
            matches!(wparam.0 as u32, WTS_SESSION_LOCK | WTS_CONSOLE_DISCONNECT)
        }
        WM_POWERBROADCAST => wparam.0 as u32 == PBT_APMSUSPEND,
        WM_QUERYENDSESSION => true,
        _ => false,
    };
    if leaving {
        for word in &HELD {
            word.store(0, Relaxed);
        }
        with_state(|state| (state.on_event)(Event::Leaving));
    }
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

unsafe extern "system" fn keyboard_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let down = matches!(wparam.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
        // Scan codes above 0xFF are made up by Windows, for example the Ctrl that comes with AltGr.
        if (1..=0xFF).contains(&info.scanCode) {
            let scan = info.scanCode as u16;
            // Windows calls the right Shift key extended, but doesn't accept it back that way.
            let extended = info.flags.0 & LLKHF_EXTENDED.0 != 0 && scan != RIGHT_SHIFT.scan;
            let key = Key { scan, extended };
            let ours = info.dwExtraInfo == TAG;
            if with_state(|state| if ours { state.own_key(key) } else { state.key(key, down) }) {
                return LRESULT(1);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

unsafe extern "system" fn mouse_hook(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        if info.dwExtraInfo != TAG && wparam.0 as u32 != WM_MOUSEMOVE {
            let message = wparam.0 as u32;
            if with_state(|state| {
                state.report(message, info.mouseData >> 16);
                state.click(message, (info.pt.x, info.pt.y))
            }) {
                return LRESULT(1);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

impl State {
    fn toggle(&mut self) {
        (self.on_event)(Event::Hotkey);
    }

    /// Windows itself says that the hotkey was pressed. The hook sees the key first, unless Windows
    /// dropped it. Returns whether it did.
    fn hotkey_without_hook(&mut self) -> bool {
        if self.hook_saw.is_some_and(|time| time.elapsed() < REPEAT / 4) {
            return false;
        }
        if !self.capturing {
            if !self.hotkey_repeats() {
                self.toggle();
            }
            // It is still down, and the next hook sees it repeat.
            self.hotkey_down = Some(Instant::now());
            self.swallow(self.hotkey);
        }
        true
    }

    fn hotkey_repeats(&self) -> bool {
        self.hotkey_down.is_some_and(|time| time.elapsed() < REPEAT)
    }

    /// Keeps the release of this key from other apps too.
    fn swallow(&mut self, key: Key) {
        if !self.swallowed.contains(&key) {
            self.swallowed.push(key);
        }
    }

    /// The hotkey is for the user. When Clickwork sends that key itself, nothing happens.
    fn own_key(&mut self, key: Key) -> bool {
        if key == self.hotkey {
            self.hook_saw = Some(Instant::now());
        }
        false
    }

    /// Handles a key of the user. Returns whether to keep it from other apps.
    fn key(&mut self, key: Key, down: bool) -> bool {
        let was_held = pressed_by_user(key);
        set_held(key, down);
        // A key that is held repeats itself, which is still one press.
        if down != was_held && is_watched(Input::Key(key)) {
            let edge = if down { Edge::Press } else { Edge::Release };
            (self.on_event)(Event::Input(Input::Key(key), edge));
        }
        if !down {
            if key == self.hotkey {
                self.hotkey_down = None;
            }
            let Some(at) = self.swallowed.iter().position(|k| *k == key) else { return false };
            self.swallowed.remove(at);
            // Ctrl, Shift, Alt or Win by itself counts when it is let go.
            if self.capturing && MODIFIERS.contains(&key) {
                self.captured(Combo::plain(key));
            }
            return true;
        }
        if self.capturing || self.picking {
            if self.swallowed.contains(&key) {
                return true;
            }
            // Still down from before, such as the Enter that pressed the button.
            if was_held {
                return false;
            }
        }
        if self.capturing {
            self.swallowed.push(key);
            if !MODIFIERS.contains(&key) {
                // Windows doesn't know about the keys that were kept from it.
                let held = |key| self.swallowed.contains(&key) || user_holds(key);
                let either = |left, right| held(left) || held(right);
                self.captured(Combo {
                    ctrl: either(LEFT_CTRL, RIGHT_CTRL),
                    shift: either(LEFT_SHIFT, RIGHT_SHIFT),
                    alt: either(LEFT_ALT, RIGHT_ALT),
                    win: either(LEFT_WIN, RIGHT_WIN),
                    key,
                });
            }
            return true;
        }
        if self.picking && !self.picked && key == Key::new(0x01) {
            self.swallowed.push(key);
            self.stop_picking();
            (self.on_event)(Event::Picked(None));
            return true;
        }
        if key == self.hotkey {
            self.hook_saw = Some(Instant::now());
            if !self.hotkey_repeats() {
                let modified = MODIFIERS.iter().any(|m| user_holds(*m));
                if modified && !RUNNING.load(Relaxed) {
                    return false;
                }
                self.toggle();
                self.swallow(key);
            }
            self.hotkey_down = Some(Instant::now());
            return true;
        }
        // Not if a step waits for it.
        if key == PAUSE && !was_held && RUNNING.load(Relaxed) && !is_watched(Input::Key(key)) {
            self.swallowed.push(key);
            (self.on_event)(Event::Pause);
        }
        self.swallowed.contains(&key)
    }

    fn captured(&mut self, combo: Combo) {
        self.capturing = false;
        (self.on_event)(Event::Captured(combo));
    }

    /// Reports a mouse button that the run waits for.
    fn report(&self, message: u32, side: u32) {
        let side = if side == 1 { Button::Back } else { Button::Forward };
        let (button, edge) = match message {
            WM_LBUTTONDOWN => (Button::Left, Edge::Press),
            WM_LBUTTONUP => (Button::Left, Edge::Release),
            WM_MBUTTONDOWN => (Button::Middle, Edge::Press),
            WM_MBUTTONUP => (Button::Middle, Edge::Release),
            WM_RBUTTONDOWN => (Button::Right, Edge::Press),
            WM_RBUTTONUP => (Button::Right, Edge::Release),
            WM_XBUTTONDOWN => (side, Edge::Press),
            WM_XBUTTONUP => (side, Edge::Release),
            _ => return,
        };
        set_button_held(button, edge == Edge::Press);
        if is_watched(Input::Button(button)) {
            (self.on_event)(Event::Input(Input::Button(button), edge));
        }
    }

    /// Handles a mouse event while picking. Returns whether to keep it from other apps.
    fn click(&mut self, message: u32, at: (i32, i32)) -> bool {
        if !self.picking {
            return false;
        }
        match message {
            WM_LBUTTONDOWN | WM_RBUTTONDOWN if !self.picked => {
                self.picked = true;
                // Clicking Clickwork itself or the right button means: never mind.
                let own = unsafe {
                    let window =
                        WindowFromPoint(windows::Win32::Foundation::POINT { x: at.0, y: at.1 });
                    target::process_of(window) == Some(std::process::id())
                };
                let spot = (message == WM_LBUTTONDOWN && !own).then_some(at);
                (self.on_event)(Event::Picked(spot));
                true
            }
            WM_LBUTTONUP | WM_RBUTTONUP if self.picked => {
                self.stop_picking();
                true
            }
            _ => false,
        }
    }

    fn start_picking(&mut self) {
        self.capturing = false;
        self.picked = false;
        self.picking = true;
        if !self.update_mouse_hook() {
            self.picking = false;
            (self.on_event)(Event::Picked(None));
        }
    }

    fn stop_picking(&mut self) {
        self.picked = false;
        self.picking = false;
        self.update_mouse_hook();
    }

    /// Sets the mouse hook if it is needed, and removes it if not. Returns false if Windows refuses.
    fn update_mouse_hook(&mut self) -> bool {
        let buttons = [Button::Left, Button::Middle, Button::Right, Button::Back, Button::Forward];
        if !self.picking && !buttons.iter().any(|b| is_watched(Input::Button(*b))) {
            self.remove_mouse_hook();
        } else if self.mouse_hook.is_none() {
            match unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), None, 0) } {
                Ok(hook) => self.mouse_hook = Some(hook),
                Err(error) => {
                    log::write(&format!("Mouse buttons can't be seen: {error}"));
                    return false;
                }
            }
        }
        true
    }

    fn remove_mouse_hook(&mut self) {
        if let Some(hook) = self.mouse_hook.take() {
            HELD_BUTTONS.store(0, Relaxed);
            let _ = unsafe { UnhookWindowsHookEx(hook) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    const F6: Key = Key::new(0x40);
    const A: Key = Key::new(0x1E);
    const B: Key = Key::new(0x30);

    fn state() -> (State, Rc<RefCell<Vec<Event>>>) {
        let events = Rc::new(RefCell::new(vec![]));
        let list = events.clone();
        let state = State {
            on_event: Box::new(move |event| list.borrow_mut().push(event)),
            hotkey: F6,
            hotkey_down: None,
            hook_saw: None,
            capturing: false,
            swallowed: vec![],
            mouse_hook: None,
            picking: false,
            picked: false,
        };
        (state, events)
    }

    /// One test for all of it, because which keys are held is known in one place for all threads.
    #[test]
    fn keys_go_where_they_should() {
        let (mut state, events) = state();
        // The start key toggles once, however long it is held, and no other app gets it.
        for _ in 0..3 {
            assert!(state.key(F6, true));
        }
        assert!(state.key(F6, false));
        assert_eq!(events.take(), [Event::Hotkey]);
        // Windows dropped the hook, and the new one sees the key repeat. That is still one press.
        state.hook_saw = None;
        assert!(state.hotkey_without_hook());
        assert!(state.key(F6, true) && state.key(F6, true));
        assert!(!state.hotkey_without_hook(), "the hook works again");
        assert!(state.key(F6, false) && state.swallowed.is_empty());
        assert_eq!(events.take(), [Event::Hotkey]);
        // It was dropped while the key was down.
        assert!(state.key(F6, true));
        state.hook_saw = None;
        assert!(state.hotkey_without_hook() && state.key(F6, false));
        assert_eq!(events.take(), [Event::Hotkey]);
        // With Ctrl it belongs to other apps, but not during a run.
        assert!(!state.key(LEFT_CTRL, true));
        state.key(F6, false);
        // Pause is an ordinary key until there is a run.
        assert!(!state.key(PAUSE, true) && !state.key(PAUSE, false));
        assert!(!state.key(LEFT_CTRL, false));
        assert_eq!(events.take(), []);

        // Only what the run waits for is reported, and a key that repeats is one press.
        run_started(vec![Input::Key(A)]);
        for key in [A, A, B] {
            assert!(!state.key(key, true));
        }
        for key in [A, B] {
            assert!(!state.key(key, false));
        }
        let input = |edge| Event::Input(Input::Key(A), edge);
        assert_eq!(events.take(), [input(Edge::Press), input(Edge::Release)]);
        for _ in 0..3 {
            assert!(state.key(PAUSE, true));
        }
        assert!(state.key(PAUSE, false));
        assert_eq!(events.take(), [Event::Pause]);
        run_started(vec![Input::Key(PAUSE)]);
        assert!(!state.key(PAUSE, true) && !state.key(PAUSE, false));
        assert!(!events.take().contains(&Event::Pause), "a step waits for it");
        run_ended();

        // The key that is chosen isn't typed anywhere, nor is its release.
        state.capturing = true;
        assert!(state.key(B, true) && !state.capturing && state.key(B, false));
        assert_eq!(events.take(), [Event::Captured(Combo::plain(B))]);
        assert!(!state.key(B, true) && !state.key(B, false));
    }
}
