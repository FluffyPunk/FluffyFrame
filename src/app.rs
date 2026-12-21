//! App shell (original: `src/App.svelte`, `src/components/layout/*`).

use eframe::Frame;
use fluffyframe_core::config::app_meta;
use egui::{Margin, Ui};

use crate::components::{sidebar, status_bar, toasts};
use crate::ipc::Backend;
use crate::stores::{self, AppState};
use crate::theme;
use crate::views::{ViewName, Views};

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
}

impl FluffyFrameApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        egui_extras::install_image_loaders(&cc.egui_ctx);
        crate::image_loader::install(&cc.egui_ctx);
        crate::image_loader::install_thumbnails(&cc.egui_ctx);
        theme::install(&cc.egui_ctx);
        let settings = fluffyframe_core::config::settings::Settings::load();
        crate::stores::apply_theme(&cc.egui_ctx, &settings);
        theme::apply_language(&cc.egui_ctx, &settings.language);
        // FLUFFYFRAME_VIEW opens a specific view (handy for screenshots and debugging).
        let forced = app_meta::env_var("VIEW").and_then(|v| ViewName::from_id(&v.to_string_lossy()));
        let current = if let Some(v) = forced.filter(|_| settings.setup_complete) {
            v
        } else if settings.setup_complete {
            ViewName::from_id(&settings.landing_view).unwrap_or(ViewName::Inventory)
        } else {
            ViewName::Setup
        };
        let backend = Backend::start(cc.egui_ctx.clone(), settings);
        Self { backend, state: AppState::new(), views: Views::default(), current, sidebar_collapsed: true, sidebar_peek: false, item_modal: Default::default() }
    }
}

impl eframe::App for FluffyFrameApp {
    fn on_exit(&mut self) {
        self.backend.on_exit();
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut Frame) {
        crate::image_loader::release_evicted(ctx);
        while let Ok(event) = self.backend.events.try_recv() {
            self.state.apply(event, &self.backend);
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
