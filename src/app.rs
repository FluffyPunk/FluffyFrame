//! App shell (original: `src/App.svelte`, `src/components/layout/*`).

use eframe::Frame;
use fluffyframe_core::config::app_meta;
use egui::{Margin, Ui, ViewportCommand};

use crate::components::{sidebar, status_bar, toasts};
use crate::ipc::{Backend, Event};
use crate::stores::{self, AppState};
use crate::theme;
use crate::tray::{self, Tray};
use crate::views::{ViewName, Views};

/// How a window closed to the background goes away. winit can't hide a window on Wayland, so on
/// Linux it is closed and `main` makes it again when the tray asks (its GPU memory is freed
/// meanwhile, and the tray's D-Bus service needs no event loop). Windows and macOS hide it: their
/// tray icons need the window's event loop running on the main thread.
const CLOSE_TO_BACKGROUND: bool = cfg!(target_os = "linux");

pub struct FluffyFrameApp {
    backend: Backend,
    state: AppState,
    views: Views,
    current: ViewName,
    /// Collapsed to icons, opening over the page while hovered (else kept open).
    sidebar_collapsed: bool,
    /// The collapsed sidebar is open over the page.
    sidebar_peek: bool,
    item_modal: crate::components::item_modal::ItemModal,
    /// The tray icon, while `keep_in_background` is on.
    tray: Option<Tray>,
    /// Building the tray icon failed: not tried again each frame, and closing the window quits.
    tray_failed: bool,
    /// The tray's Quit was picked: the window closes for good.
    quitting: bool,
    /// The window closed to the background ([`CLOSE_TO_BACKGROUND`]); `main` runs
    /// [`Self::run_in_background`] and then makes it again, at this size and maximized state.
    pub closed_to_background: Option<(egui::Vec2, bool)>,
}

impl FluffyFrameApp {
    /// The app, outliving its window: `main` hands it to each window it makes.
    pub fn new(ctx: &egui::Context) -> Self {
        let settings = fluffyframe_core::config::settings::Settings::load();
        // FLUFFYFRAME_VIEW opens a specific view (handy for screenshots and debugging).
        let forced = app_meta::env_var("VIEW").and_then(|v| ViewName::from_id(&v.to_string_lossy()));
        let current = if let Some(v) = forced.filter(|_| settings.setup_complete) {
            v
        } else if settings.setup_complete {
            ViewName::from_id(&settings.landing_view).unwrap_or(ViewName::Inventory)
        } else {
            ViewName::Setup
        };
        let backend = Backend::start(ctx.clone(), settings);
        crate::single_instance::listen(backend.emitter());
        let mut app = Self {
            backend,
            state: AppState::new(),
            views: Views::default(),
            current,
            sidebar_collapsed: true,
            sidebar_peek: false,
            item_modal: Default::default(),
            tray: None,
            tray_failed: false,
            quitting: false,
            closed_to_background: None,
        };
        app.attach(ctx);
        app
    }

    /// Sets up a new window's context: loaders, fonts, theme, language, and the events' wake-ups.
    pub fn attach(&mut self, ctx: &egui::Context) {
        egui_extras::install_image_loaders(ctx);
        crate::image_loader::install(ctx);
        crate::image_loader::install_thumbnails(ctx);
        theme::install(ctx);
        let settings = stores::settings(&self.backend);
        stores::apply_theme(ctx, &settings);
        theme::apply_language(ctx, &settings.language);
        self.backend.set_window(Some(ctx.clone()));
        self.closed_to_background = None;
    }

    /// With no window: applies events as [`eframe::App::logic`] would, until the tray asks for the
    /// window again (true) or to quit (false).
    pub fn run_in_background(&mut self) -> bool {
        self.backend.set_window(None);
        while let Ok(event) = self.backend.events.recv() {
            match event {
                Event::Tray(tray::Action::Show) => return true,
                Event::Tray(tray::Action::Quit) => return false,
                event => self.state.apply(event, &self.backend),
            }
        }
        false
    }

    /// Shutdown work that must finish before the process exits.
    pub fn on_exit(&self) {
        self.backend.on_exit();
    }

    /// Builds or drops the tray icon to follow the settings (and builds it again in a new language).
    fn sync_tray(&mut self) {
        let (wanted, language) = {
            let s = self.backend.shared.settings.read().unwrap();
            (s.keep_in_background, s.language.clone())
        };
        if !wanted {
            self.tray = None;
            self.tray_failed = false;
        } else if !self.tray_failed && self.tray.as_ref().is_none_or(|t| t.language != language) {
            self.tray = None;
            match Tray::new(&self.backend.emitter(), &language) {
                Ok(tray) => self.tray = Some(tray),
                Err(e) => {
                    log::warn!("tray icon: {e:#}; closing the window quits");
                    self.tray_failed = true;
                }
            }
        }
    }

    fn tray_action(&mut self, ctx: &egui::Context, action: tray::Action) {
        match action {
            tray::Action::Show => {
                ctx.send_viewport_cmd(ViewportCommand::Visible(true));
                ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(ViewportCommand::Focus);
            }
            tray::Action::Quit => {
                self.quitting = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    /// A close request with the tray icon up keeps the app running: the window is hidden, or
    /// closed for `main` to make again ([`CLOSE_TO_BACKGROUND`]).
    fn close_to_background(&mut self, ctx: &egui::Context) {
        if CLOSE_TO_BACKGROUND {
            let (size, maximized) = ctx.input(|i| {
                let v = i.viewport();
                // In egui points, which the UI zoom scales; the window is sized in logical pixels.
                (v.inner_rect.map(|r| r.size() * ctx.zoom_factor()), v.maximized.unwrap_or(false))
            });
            self.closed_to_background = Some((size.unwrap_or(egui::vec2(1280.0, 820.0)), maximized));
        } else {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
        }
    }
}

/// eframe owns the app it runs; this one outlives each window, so eframe gets a borrow.
pub struct Window<'a>(pub &'a mut FluffyFrameApp);

impl eframe::App for Window<'_> {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut Frame) {
        self.0.logic(ctx, frame);
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut Frame) {
        self.0.ui(ui, frame);
    }
}

impl FluffyFrameApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut Frame) {
        crate::image_loader::release_evicted(ctx);
        while let Ok(event) = self.backend.events.try_recv() {
            match event {
                Event::Tray(action) => self.tray_action(ctx, action),
                event => self.state.apply(event, &self.backend),
            }
        }
        self.sync_tray();
        if ctx.input(|i| i.viewport().close_requested()) && self.tray.is_some() && !self.quitting {
            self.close_to_background(ctx);
        }
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut Frame) {
        let settings = stores::settings(&self.backend);
        self.state.show_spoilers = settings.show_spoilers;
        if self.current == ViewName::Setup && settings.setup_complete {
            self.current = ViewName::from_id(&settings.landing_view).unwrap_or(ViewName::Inventory);
        }
        if self.current != ViewName::Setup && !settings.setup_complete {
            self.current = ViewName::Setup;
        }

        status_bar::resize_edges(ui.ctx());
        let strip = egui::Frame::new().fill(theme::BG_DEEP()).inner_margin(Margin::symmetric(8, 4));
        // Edge to edge so the window buttons sit in the corner.
        egui::Panel::top("title").exact_size(40.0).frame(egui::Frame::new().fill(theme::BG_DEEP())).show(ui, |ui| {
            status_bar::title_strip(ui);
        });
        egui::Panel::bottom("status").exact_size(26.0).frame(strip).show(ui, |ui| {
            status_bar::show(ui, &self.state, &self.backend);
        });
        if self.current != ViewName::Setup {
            let width = if self.sidebar_collapsed { sidebar::COLLAPSED_WIDTH } else { sidebar::WIDTH };
            let mode = if self.sidebar_collapsed { sidebar::Mode::Collapsed } else { sidebar::Mode::Pinned };
            let panel = egui::Panel::left("sidebar")
                .resizable(false)
                .exact_size(width)
                .frame(egui::Frame::new().fill(theme::BG_SIDEBAR()).inner_margin(Margin::symmetric(8, 0)))
                .show(ui, |ui| sidebar::show(ui, &mut self.current, &settings.hidden_views, mode));
            if panel.inner {
                self.sidebar_collapsed = !self.sidebar_collapsed;
                self.sidebar_peek = false;
            }
            if self.sidebar_collapsed {
                self.sidebar_peek(ui, panel.response.rect, &settings.hidden_views);
            }
        }
        let content = egui::Frame::new().fill(theme::BG_BASE()).inner_margin(Margin { left: 28, right: 20, top: 18, bottom: 8 });
        egui::CentralPanel::default().frame(content).show(ui, |ui| {
            if let Some(next) = self.views.show(self.current, ui, &mut self.state, &self.backend) {
                self.current = next;
            }
        });
        self.item_modal.show(ui.ctx(), &mut self.state, &self.backend);
        toasts::show(ui.ctx(), &mut self.state);
    }
}

impl FluffyFrameApp {
    /// Opens the collapsed sidebar over the page while the pointer is on it,
    /// so the page doesn't move.
    fn sidebar_peek(&mut self, ui: &mut egui::Ui, rail: egui::Rect, hidden: &[String]) {
        let open = egui::Rect::from_min_size(rail.min, egui::vec2(sidebar::WIDTH, rail.height()));
        let pointer = ui.ctx().input(|i| i.pointer.hover_pos());
        let area = if self.sidebar_peek { open } else { rail };
        self.sidebar_peek = pointer.is_some_and(|p| area.contains(p));
        if !self.sidebar_peek {
            return;
        }
        let pinned = egui::Area::new(egui::Id::unique("sidebar-peek"))
            .order(egui::Order::Foreground)
            .fixed_pos(open.min)
            .show(ui.ctx(), |ui| {
                ui.painter().rect_filled(open, 0.0, theme::BG_SIDEBAR());
                ui.scope_builder(egui::UiBuilder::new().max_rect(open.shrink2(egui::vec2(8.0, 0.0))), |ui| {
                    sidebar::show(ui, &mut self.current, hidden, sidebar::Mode::Peek)
                })
                .inner
            })
            .inner;
        if pinned {
            self.sidebar_collapsed = false;
            self.sidebar_peek = false;
        }
    }
}
