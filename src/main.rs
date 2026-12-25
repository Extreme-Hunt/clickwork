#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use clickwork::{
    log,
    model::{Setup, StopRule},
    place,
    platform::{self, Event, Instance, Listener, Panel},
    runner::{Controls, Runner, State},
    share::{self, Shared},
    store::{self, Notice, Saver, Settings},
    ui::{Act, Choosing, PANEL_WIDTH, Update, View, theme},
    update::{self, Files, Started},
    updating::{self, News, Updater},
};
use eframe::egui::{
    self, Context, Rect, Ui, UserAttentionType, Vec2, ViewportBuilder, ViewportCommand,
    WindowLevel, vec2,
};
use rfd::FileDialog;
use std::{
    cell::Cell,
    io,
    rc::Rc,
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant},
};

/// While something moves, the window is drawn this often. Otherwise only when something changes.
const FRAME: Duration = Duration::from_millis(100);

/// How long the user can take to press a key when asked for one.
const LONGEST_CHOICE: Duration = Duration::from_secs(10);

fn main() -> eframe::Result {
    platform::init();
    let name = &title();
    let Some(instance) = Instance::claim(name) else { return Ok(()) };
    let folder = store::folder();
    std::fs::create_dir_all(&folder).ok();
    log::start(&folder);
    log::write(&format!("Clickwork {} started", update::VERSION));
    let updated = Rc::new(Cell::new(None));
    let icon = include_bytes!("../assets/icon/linux/256x256/clickwork.png");
    let viewport = ViewportBuilder::default()
        .with_title(name)
        .with_icon(eframe::icon_data::from_png_bytes(icon).unwrap_or_default())
        .with_resizable(false)
        .with_maximize_button(false);
    let (settings, notice) = store::load(&folder);
    let viewport = viewport.with_inner_size([View::new(settings.clone()).width(), 720.0]);
    let viewport = match settings.window {
        Some((x, y)) => viewport.with_position([x, y]),
        None => viewport,
    };
    let centered = settings.window.is_none();
    let options = eframe::NativeOptions { viewport, centered, ..Default::default() };
    let result = eframe::run_native(
        name,
        options,
        Box::new({
            let updated = updated.clone();
            move |creation| {
                let ctx = creation.egui_ctx.clone();
                theme::set_up(&ctx);
                platform::hear_own_window();
                instance.on_show({
                    let ctx = ctx.clone();
                    move || {
                        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                        ctx.send_viewport_cmd(ViewportCommand::Focus);
                        ctx.request_repaint();
                    }
                });
                Ok(Box::new(App::new(&ctx, settings, notice, instance, updated)?))
            }
        }),
    );
    match &result {
        Ok(()) => log::write("Clickwork closed"),
        Err(error) => log::write(&format!("The window doesn't work: {error}")),
    }
    if let Some(files) = updated.take() {
        let settings = folder.join(store::FILE);
        let kept = update::keep(&settings);
        let started = files.start();
        if started != Started::New {
            log::write(&format!("The new version doesn't start: {started:?}"));
            if let Some(kept) = kept {
                update::bring_back(&settings, &kept);
            }
            files.go_back(started);
        }
    }
    // An old version that waits for this one puts itself back, and says so.
    if let Err(error) = &result
        && !update::is_awaited()
    {
        platform::alert(&format!(
            "Clickwork can't open its window: {error}\n\nIt needs a graphics driver with OpenGL 2.0 or \
             newer, which a virtual machine or a remote connection may not have.\n\nThe log is in {}",
            folder.display()
        ));
    }
    result
}

/// A copy for testing runs beside the usual one.
fn is_test() -> bool {
    std::env::var_os("CLICKWORK_DIR").is_some()
}

fn title() -> String {
    if is_test() { "Clickwork test" } else { "Clickwork" }.into()
}

struct App {
    view: View,
    controls: Controls,
    listener: Option<Listener>,
    events: Receiver<Event>,
    saves: Receiver<Option<io::Error>>,
    saved: Settings,
    /// Files that were read or written.
    shared: (Sender<Shared>, Receiver<Shared>),
    /// A window that asks for a file is open.
    asking: bool,
    armed: Option<Setup>,
    /// The size that the window was last given. Zero if it has to get one again.
    size: Vec2,
    /// The outside and the inside of the window as it was before it became the panel.
    normal: Option<(Rect, Vec2)>,
    /// When the user was asked for a key.
    asked: Instant,
    panel: Option<Panel>,
    closing: Option<Panel>,
    updater: Updater,
    /// Set when the new version has to be started after this one has closed.
    updated: Rc<Cell<Option<Files>>>,
    /// How often the window has been drawn, until it is known to work.
    drawn: u32,
    // Closed in this order: first everything is released, then the settings are written.
    _runner: Runner,
    saver: Saver,
    _instance: Instance,
}

impl App {
    fn new(
        ctx: &Context,
        settings: Settings,
        notice: Option<Notice>,
        instance: Instance,
        updated: Rc<Cell<Option<Files>>>,
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let folder = store::folder();
        let repaint = {
            let ctx = ctx.clone();
            move || ctx.request_repaint()
        };
        let runner = Runner::new(&folder, repaint.clone()).map_err(|error| error.to_string())?;
        let controls = runner.controls();

        let (sender, events) = mpsc::channel();
        let listener = Listener::start(settings.hotkey, {
            let (controls, repaint) = (controls.clone(), repaint.clone());
            move |event| {
                match event {
                    // Not through the window, so that it also works if that is stuck.
                    Event::Hotkey => {
                        if !controls.toggle() {
                            platform::beep();
                            let _ = sender.send(event);
                        }
                    }
                    Event::Pause => controls.toggle_pause(),
                    Event::Leaving => controls.leave(),
                    Event::Input(input, edge) => controls.input(input, edge),
                    Event::Captured(_) | Event::Picked(_) => {
                        let _ = sender.send(event);
                    }
                }
                repaint();
            }
        });
        let (sender, saves) = mpsc::channel();
        let saver = Saver::start(folder, move |error| {
            if let Some(error) = &error {
                log::write(&format!("The settings could not be saved: {error}"));
            }
            let _ = sender.send(error);
            repaint();
        });

        if let Err(error) = &listener {
            log::write(&format!("The keyboard can't be heard: {error}"));
        }
        let mut view = View::new(settings.clone());
        view.notice = match notice {
            _ if listener.is_err() => {
                Some("The start and stop key doesn't work. Use the buttons, or restart Clickwork.")
            }
            Some(Notice::Backup) => Some(
                "Your settings were damaged, so the ones from before the last change are used. The \
                 damaged file is kept.",
            ),
            Some(Notice::Reset) => Some(
                "Your settings were damaged, so everything is back to how it started. The damaged \
                 file is kept.",
            ),
            Some(Notice::Newer) => Some(
                "Your settings are from a newer Clickwork. They are left alone, so changes made \
                 here aren't saved.",
            ),
            None if update::has_failed() => {
                Some("The new version didn't start, so this one is back. Nothing was lost.")
            }
            None => None,
        }
        .map(Into::into);
        if let Some(notice) = &view.notice {
            log::write(notice);
        }
        let mut updater = Updater::new(std::env::current_exe()?, {
            let ctx = ctx.clone();
            move || ctx.request_repaint()
        });
        if let Some(name) = updater.files.stuck_name() {
            view.notice = Some(format!(
                "The new version didn't start, and this one couldn't get its old name back. Close \
                 Clickwork, and rename “{name}” yourself."
            ));
        }
        let now = updating::now();
        let due = settings.look_for_updates && updating::is_due(settings.looked_at, now);
        // Not in a copy for testing, nor right after an update that didn't work.
        if due && update::is_possible() && !is_test() && !update::has_failed() {
            view.settings.looked_at = now;
            updater.check(false);
        }
        Ok(Self {
            view,
            controls,
            listener: listener.ok(),
            events,
            saves,
            saved: settings,
            shared: mpsc::channel(),
            asking: false,
            armed: None,
            size: Vec2::ZERO,
            normal: None,
            asked: Instant::now(),
            panel: None,
            closing: None,
            updater,
            updated,
            drawn: 0,
            _runner: runner,
            saver,
            _instance: instance,
        })
    }

    fn receive(&mut self, ctx: &Context) {
        for event in self.events.try_iter() {
            if event == Event::Hotkey {
                self.view.explain_hotkey();
                let attention = UserAttentionType::Informational;
                ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(attention));
                continue;
            }
            let choosing = self.view.choosing.take();
            match (event, choosing) {
                (Event::Captured(combo), Some(Choosing::Hotkey)) => {
                    if self.view.choose_hotkey(combo.key)
                        && let Some(listener) = &self.listener
                    {
                        listener.set_hotkey(combo.key);
                    }
                }
                (Event::Captured(combo), Some(what)) => self.view.choose_key(what, combo),
                (Event::Picked(Some(spot)), Some(Choosing::Spot)) => self.view.choose_spot(spot),
                _ => {}
            }
        }
        for error in self.saves.try_iter().flatten() {
            self.view.warn(format!("Your settings could not be saved: {error}"));
        }
    }

    fn act(&mut self, act: Act, ctx: &Context, frame: &eframe::Frame) {
        match act {
            Act::Start => {
                if let Some(setup) = self.view.ready() {
                    let countdown = Duration::from_secs(self.view.settings.countdown.into());
                    self.controls.start(setup.clone(), countdown);
                }
            }
            Act::TryOnce => {
                if let Some(setup) = self.view.ready() {
                    let once = Setup { stop: StopRule::Rounds, rounds: 1, ..setup.clone() };
                    let countdown = Duration::from_secs(self.view.settings.countdown.into());
                    self.view.trying = true;
                    self.controls.start(once, countdown);
                }
            }
            Act::Stop => self.controls.stop(),
            Act::Pause(paused) => self.controls.pause(paused),
            Act::Choose(what) => {
                let Some(listener) = &self.listener else { return };
                listener.cancel();
                match what {
                    Choosing::Spot => listener.pick_spot(),
                    _ => listener.capture_key(),
                }
                self.view.choosing = Some(what);
                self.asked = Instant::now();
            }
            Act::CancelChoosing => self.cancel_choosing(),
            Act::RestartAsAdmin => {
                self.controls.stop();
                if platform::restart_as_admin(&store::folder_argument()) {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
            Act::Import | Act::Export { .. } if self.asking => {}
            Act::Import => {
                self.asking = true;
                share::import_with(FileDialog::new().set_parent(frame), self.when_shared(ctx));
            }
            Act::Export { all } => {
                self.asking = true;
                let dialog = FileDialog::new().set_parent(frame);
                share::export_with(dialog, self.view.exported(all), all, self.when_shared(ctx));
            }
            Act::OpenLog => {
                let log = store::folder().join(log::FILE);
                // The program that shows it would get the rights of an administrator too.
                if platform::is_admin() {
                    self.view.news = Some(format!("The log is {}", log.display()));
                } else if !platform::open(&log) {
                    self.view.warn(format!("The log can't be opened. It is {}", log.display()));
                }
            }
            Act::CheckForUpdate if !matches!(self.view.update, Update::None | Update::Found(_)) => {
            }
            Act::CheckForUpdate => {
                self.view.update = Update::Checking;
                self.view.news = None;
                self.view.settings.looked_at = updating::now();
                self.updater.check(true);
            }
            Act::GetUpdate => {
                if let Update::Found(release) = &self.view.update {
                    let release = release.clone();
                    self.view.notice = None;
                    self.view.update = Update::Loading(release.clone(), 0.0);
                    self.updater.get(release);
                }
            }
            Act::CancelUpdate => {
                if let Update::Loading(release, _) = self.view.update.clone() {
                    self.view.update = Update::Cancelling(release);
                    self.updater.cancel();
                }
            }
            Act::Restart => self.restart(ctx),
        }
    }

    /// Follows the updater. An update never closes Clickwork during a run.
    fn follow_update(&mut self, ctx: &Context, idle: bool) {
        while let Ok(news) = self.updater.news.try_recv() {
            match (news, self.view.update.clone()) {
                (News::Checked(result), _) => {
                    self.updater.done();
                    let asked = std::mem::take(&mut self.updater.asked);
                    let (update, news, notice) = updating::found(result, asked);
                    self.view.update = update;
                    self.view.news = news.or(self.view.news.take());
                    if let Some(notice) = notice {
                        self.view.warn(notice);
                    }
                }
                (News::Loading(part), Update::Loading(release, _)) => {
                    self.view.update = Update::Loading(release, part);
                }
                (News::Loading(_), _) => {}
                (News::Prepared(result), Update::Loading(release, _)) => {
                    self.updater.done();
                    self.view.update = match result {
                        Ok(()) => Update::Ready(release),
                        Err(error) => {
                            self.view.notice = Some(error);
                            Update::Found(release)
                        }
                    };
                    let is_ready = matches!(self.view.update, Update::Ready(_));
                    if is_ready && idle && !self.asking && self.view.can_close() {
                        self.restart(ctx);
                    }
                }
                (News::Prepared(_), update) => {
                    self.updater.done();
                    self.updater.files.discard();
                    if let Update::Cancelling(release) = update {
                        self.view.update = Update::Found(release);
                    }
                }
            }
        }
    }

    fn restart(&mut self, ctx: &Context) {
        match self.updater.files.swap() {
            Ok(()) => {
                log::write("Restarting into the new version");
                self.updated.set(Some(self.updater.files.clone()));
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
            Err(error) => {
                log::write(&error);
                self.view.notice = Some(error);
                self.view.update = Update::None;
            }
        }
    }

    fn when_shared(&self, ctx: &Context) -> impl FnOnce(Shared) + Send + use<> {
        let (sender, ctx) = (self.shared.0.clone(), ctx.clone());
        move |shared| {
            let _ = sender.send(shared);
            ctx.request_repaint();
        }
    }

    /// Takes in what was read from files, and files that are dropped on the window.
    fn share(&mut self, ctx: &Context) {
        while let Ok(shared) = self.shared.1.try_recv() {
            self.asking = false;
            match shared {
                Shared::Imported(setups, wrong) => {
                    if let Some(wrong) = wrong {
                        self.view.warn(wrong);
                    }
                    let news = match setups.as_slice() {
                        [] => continue,
                        [one] => format!("Imported “{}”.", one.name),
                        more => format!("Imported {} setups.", more.len()),
                    };
                    let mut acts = vec![];
                    match self.view.import(setups, &mut acts) {
                        Ok(()) => self.view.news = Some(news),
                        Err(error) => self.view.warn(error),
                    }
                    if !acts.is_empty() {
                        self.cancel_choosing();
                    }
                }
                Shared::Exported(news) => self.view.news = Some(news),
                Shared::Failed(error) => self.view.warn(error),
                Shared::Cancelled => {}
            }
        }
        let dropped = ctx.input(|input| input.raw.dropped_files.clone());
        let paths: Vec<_> = dropped.iter().map(|file| file.path().to_path_buf()).collect();
        if !paths.is_empty() && self.asking {
            let text = "Close the window for choosing a file first, and then drop the files again.";
            self.view.warn(text.into());
        } else if !paths.is_empty() {
            self.asking = true;
            share::import_files(paths, self.when_shared(ctx));
        }
    }

    fn cancel_choosing(&mut self) {
        self.view.choosing = None;
        if let Some(listener) = &self.listener {
            listener.cancel();
        }
    }

    /// Turns the window into the small panel and back.
    fn show_panel(&mut self, ctx: &Context, running: bool) {
        let height = self.view.panel_height.round();
        if running {
            if self.panel.is_none() {
                self.panel = Panel::open(&title());
                ctx.send_viewport_cmd(ViewportCommand::Decorations(false));
                ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::AlwaysOnTop));
                let scale = ctx.pixels_per_point();
                let is_there = |(x, y): &(f32, f32)| {
                    platform::on_screen((((x + 20.0) * scale) as i32, ((y + 20.0) * scale) as i32))
                };
                if let Some((x, y)) = self.view.settings.panel.filter(is_there) {
                    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(egui::pos2(x, y)));
                }
                self.size = Vec2::ZERO;
            } else if let Some(outer) = ctx.input(|input| input.viewport().outer_rect)
                && self.size.y > 0.0
            {
                self.view.settings.panel = Some((outer.left().round(), outer.top().round()));
            }
            if let Some(panel) = &self.panel {
                panel.keep();
            }
            let size = vec2(PANEL_WIDTH, height);
            if height > 0.0 && size != self.size {
                self.size = size;
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
            }
        } else if let Some(panel) = self.panel.take() {
            ctx.send_viewport_cmd(ViewportCommand::Decorations(true));
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::Normal));
            if let Some((x, y)) = self.view.settings.window {
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(egui::pos2(x, y)));
            }
            self.size = Vec2::ZERO;
            // After the commands above have been carried out.
            self.closing = Some(panel);
            ctx.request_repaint();
        } else if let Some(panel) = self.closing.take() {
            panel.close();
        }
    }

    /// Makes the window as large as what it shows, and keeps it on the screen.
    fn place(&mut self, ctx: &Context) {
        let viewport = ctx.input(|input| input.viewport().clone());
        let scale = ctx.pixels_per_point();
        let (Some(outer), Some(inner)) = (viewport.outer_rect, viewport.inner_rect) else { return };
        if viewport.minimized == Some(true) || self.view.height <= 0.0 {
            return;
        }
        // Right after a run it is still becoming a normal window again.
        let after_run = self.normal.filter(|_| self.size == Vec2::ZERO);
        let (mut old, inner) = after_run.unwrap_or((outer, inner.size()));
        let title = old.center_top() * scale;
        // The screen that it was on is gone.
        let is_lost =
            self.normal.is_none() && !platform::on_screen((title.x as i32, title.y as i32 + 10));
        if is_lost {
            old = Rect::from_min_size(egui::pos2(80.0, 80.0), old.size());
        }
        let area = old * scale;
        let edges =
            (area.left() as i32, area.top() as i32, area.right() as i32, area.bottom() as i32);
        let free =
            platform::free_area(edges).map_or(Rect::EVERYTHING, |(left, top, right, bottom)| {
                let corner = |x: i32, y: i32| egui::pos2(x as f32, y as f32) / scale;
                Rect::from_min_max(corner(left, top), corner(right, bottom))
            });
        // All of it can be seen when Clickwork opens, wherever it was.
        let (old, inner) = if self.normal.is_none() {
            (Rect::from_min_size(old.min, old.size() - inner), Vec2::ZERO)
        } else {
            (old, inner)
        };
        let wanted = vec2(self.view.width(), self.view.height);
        let (size, place) = place::fit(old, inner, wanted, free);
        if size != self.size {
            self.size = size;
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
            if is_lost || place != old.min {
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(place));
            }
        } else {
            self.normal = Some((outer, inner));
            self.view.settings.window = Some((outer.left().round(), outer.top().round()));
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.receive(&ctx);
        let was_idle = self.view.status.state == State::Idle;
        self.view.status = self.controls.status();
        let idle = self.view.status.state == State::Idle;
        // Someone who went elsewhere doesn't want their next key to be taken.
        let choosing_key = !matches!(self.view.choosing, None | Some(Choosing::Spot));
        if self.view.choosing.is_some() && (!idle || choosing_key && !ctx.input(|i| i.focused)) {
            self.cancel_choosing();
        }
        // Esc can't do this, because it can be the chosen key.
        if choosing_key && self.view.choosing.is_some() {
            match LONGEST_CHOICE.checked_sub(self.asked.elapsed()) {
                Some(left) => ctx.request_repaint_after(left),
                None => self.cancel_choosing(),
            }
        }
        if idle {
            self.view.trying = false;
        }
        let panel = !idle && !self.view.trying;
        if panel && ui.interact(ui.max_rect(), ui.scope_id(), egui::Sense::drag()).drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        // Not in the middle of a run, which shows the setup that it runs.
        if idle {
            self.share(&ctx);
        }
        self.follow_update(&ctx, idle);
        for act in self.view.show(ui) {
            self.act(act, &ctx, frame);
        }
        self.show_panel(&ctx, panel);
        // Coming back from the panel takes a frame, in which the place is still that of the panel.
        if !panel && self.closing.is_none() {
            self.place(&ctx);
            if idle && !was_idle && !ctx.input(|i| i.focused) {
                let attention = UserAttentionType::Informational;
                ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(attention));
            }
        }
        if !idle {
            ctx.request_repaint_after(FRAME);
        }
        // A few times without a problem, so this version works.
        if self.drawn < 5 {
            self.drawn += 1;
            if self.drawn == 5 {
                self.updater.files.clone().finish();
            }
            ctx.request_repaint();
        }
        // The hotkey does nothing while something is being chosen.
        let ready = self.view.ready().filter(|_| self.view.choosing.is_none()).cloned();
        if ready != self.armed {
            self.controls.arm(ready.clone());
            self.armed = ready;
        }
        // Not halfway through dragging a window or typing a number.
        let busy = ctx.input(|input| input.pointer.any_down());
        if self.view.settings != self.saved && !busy {
            self.saved = self.view.settings.clone();
            self.saver.save(self.saved.clone());
        }
    }
}
