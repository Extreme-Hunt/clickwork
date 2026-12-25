#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use clickwork::{
    model::Setup,
    platform::{self, Event, Instance, Listener, Panel},
    runner::{Controls, Runner, State},
    store::{self, Notice, Saver, Settings},
    ui::{Act, Choosing, PANEL_WIDTH, View, WIDTH, theme},
};
use eframe::egui::{
    self, Context, Ui, UserAttentionType, ViewportBuilder, ViewportCommand, WindowLevel, vec2,
};
use std::{
    io,
    sync::mpsc::{self, Receiver},
    time::Duration,
};

/// While something moves, the window is drawn this often. Otherwise only when something changes.
const FRAME: Duration = Duration::from_millis(100);

fn main() -> eframe::Result {
    platform::init();
    let name = &title();
    let Some(instance) = Instance::claim(name) else { return Ok(()) };
    let icon = include_bytes!("../assets/icon/linux/256x256/clickwork.png");
    let viewport = ViewportBuilder::default()
        .with_title(name)
        .with_icon(eframe::icon_data::from_png_bytes(icon).unwrap_or_default())
        .with_resizable(false)
        .with_maximize_button(false)
        .with_inner_size([WIDTH, 720.0]);
    let (settings, notice) = store::load(&store::folder());
    let viewport = match settings.window {
        Some((x, y)) => viewport.with_position([x, y]),
        None => viewport,
    };
    let centered = settings.window.is_none();
    let options = eframe::NativeOptions { viewport, centered, ..Default::default() };
    eframe::run_native(
        name,
        options,
        Box::new(move |creation| {
            let ctx = creation.egui_ctx.clone();
            theme::set_up(&ctx);
            instance.on_show({
                let ctx = ctx.clone();
                move || {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(ViewportCommand::Focus);
                    ctx.request_repaint();
                }
            });
            Ok(Box::new(App::new(&ctx, settings, notice, instance)?))
        }),
    )
}

/// A copy for testing runs beside the usual one.
fn title() -> String {
    let test = std::env::var_os("CLICKWORK_DIR").is_some();
    if test { "Clickwork test" } else { "Clickwork" }.into()
}

struct App {
    view: View,
    controls: Controls,
    listener: Option<Listener>,
    events: Receiver<Event>,
    saves: Receiver<Option<io::Error>>,
    saved: Settings,
    armed: Option<Setup>,
    height: f32,
    placed: bool,
    panel: Option<Panel>,
    closing: Option<Panel>,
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
    ) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let folder = store::folder();
        std::fs::create_dir_all(&folder).ok();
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
                    Event::Hotkey => controls.toggle(),
                    Event::Leaving => controls.leave(),
                    Event::Captured(_) | Event::Picked(_) => {
                        let _ = sender.send(event);
                    }
                }
                repaint();
            }
        });
        let (sender, saves) = mpsc::channel();
        let saver = Saver::start(folder, move |error| {
            let _ = sender.send(error);
            repaint();
        });

        let mut view = View::new(settings.clone());
        view.notice = match notice {
            _ if listener.is_err() => {
                Some("The start and stop key doesn't work. Use the buttons, or restart Clickwork.")
            }
            Some(Notice::Backup) => Some(
                "Your settings were damaged, so the ones from before the last change are used.",
            ),
            Some(Notice::Reset) => Some(
                "Your settings were damaged, so everything is back to how it started. The damaged \
                 file is kept.",
            ),
            Some(Notice::Newer) => Some(
                "Your settings are from a newer Clickwork. They are left alone, so changes made \
                 here aren't saved.",
            ),
            None => None,
        }
        .map(Into::into);
        Ok(Self {
            view,
            controls,
            listener: listener.ok(),
            events,
            saves,
            saved: settings,
            armed: None,
            height: 0.0,
            placed: false,
            panel: None,
            closing: None,
            _runner: runner,
            saver,
            _instance: instance,
        })
    }

    fn receive(&mut self) {
        for event in self.events.try_iter() {
            let choosing = self.view.choosing.take();
            match (event, choosing) {
                (Event::Captured(combo), Some(Choosing::Key)) => {
                    self.view.settings.setup.combo = combo;
                }
                (Event::Captured(combo), Some(Choosing::Hotkey)) => {
                    if self.view.choose_hotkey(combo.key)
                        && let Some(listener) = &self.listener
                    {
                        listener.set_hotkey(combo.key);
                    }
                }
                (Event::Picked(Some(spot)), Some(Choosing::Spot)) => {
                    self.view.settings.setup.spot = Some(spot);
                }
                _ => {}
            }
        }
        for error in self.saves.try_iter().flatten() {
            if self.view.notice.is_none() {
                self.view.notice = Some(format!("Your settings could not be saved: {error}"));
            }
        }
    }

    fn act(&mut self, act: Act, ctx: &Context) {
        match act {
            Act::Start => {
                if let Some(setup) = self.view.ready() {
                    let countdown = Duration::from_secs(self.view.settings.countdown.into());
                    self.controls.start(setup.clone(), countdown);
                }
            }
            Act::Stop => self.controls.stop(),
            Act::Choose(what) => {
                let Some(listener) = &self.listener else { return };
                listener.cancel();
                match what {
                    Choosing::Key | Choosing::Hotkey => listener.capture_key(),
                    Choosing::Spot => listener.pick_spot(),
                }
                self.view.choosing = Some(what);
            }
            Act::CancelChoosing => self.cancel_choosing(),
            Act::RestartAsAdmin => {
                self.controls.stop();
                if platform::restart_as_admin() {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                }
            }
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
                if let Some((x, y)) = self.view.settings.panel {
                    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(egui::pos2(x, y)));
                }
                self.height = 0.0;
            } else if let Some(outer) = ctx.input(|input| input.viewport().outer_rect)
                && self.height > 0.0
            {
                self.view.settings.panel = Some((outer.left().round(), outer.top().round()));
            }
            if let Some(panel) = &self.panel {
                panel.keep();
            }
            if height > 0.0 && height != self.height {
                self.height = height;
                let size = vec2(PANEL_WIDTH, height);
                ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
            }
        } else if let Some(panel) = self.panel.take() {
            ctx.send_viewport_cmd(ViewportCommand::Decorations(true));
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::Normal));
            if let Some((x, y)) = self.view.settings.window {
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(egui::pos2(x, y)));
            }
            self.height = 0.0;
            // After the commands above have been carried out.
            self.closing = Some(panel);
            ctx.request_repaint();
        } else if let Some(panel) = self.closing.take() {
            panel.close();
        }
    }

    /// Makes the window as high as what it shows, and brings it back from a missing screen.
    fn place(&mut self, ctx: &Context) {
        let (screen, outer, scale) = ctx.input(|input| {
            let viewport = input.viewport();
            (viewport.monitor_size, viewport.outer_rect, input.pixels_per_point())
        });
        let highest = screen.map_or(f32::INFINITY, |size| size.y - 90.0);
        let height = self.view.height.min(highest).round();
        if height > 0.0 && height != self.height {
            self.height = height;
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(WIDTH, height)));
        }
        let Some(outer) = outer else { return };
        if !self.placed {
            self.placed = true;
            let title = outer.center_top() * scale;
            if !platform::on_screen((title.x as i32, title.y as i32 + 10)) {
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(egui::pos2(80.0, 80.0)));
            }
        } else if ctx.input(|input| input.viewport().minimized) != Some(true) {
            self.view.settings.window = Some((outer.left().round(), outer.top().round()));
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.receive();
        let was_idle = self.view.status.state == State::Idle;
        self.view.status = self.controls.status();
        let idle = self.view.status.state == State::Idle;
        // Someone who went elsewhere doesn't want their next key to be taken.
        let choosing_key = matches!(self.view.choosing, Some(Choosing::Key | Choosing::Hotkey));
        if self.view.choosing.is_some() && (!idle || choosing_key && !ctx.input(|i| i.focused)) {
            self.cancel_choosing();
        }
        if !idle && ui.interact(ui.max_rect(), ui.scope_id(), egui::Sense::drag()).drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
        for act in self.view.show(ui) {
            self.act(act, &ctx);
        }
        self.show_panel(&ctx, !idle);
        if idle {
            self.place(&ctx);
            if !was_idle && !ctx.input(|i| i.focused) {
                let attention = UserAttentionType::Informational;
                ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(attention));
            }
        } else {
            ctx.request_repaint_after(FRAME);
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
