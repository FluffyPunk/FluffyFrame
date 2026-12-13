//! Views (original: `src/views/*.svelte`, `src/lib/viewRegistry.ts`).
//!
//! Not ported: the OCR riven scanner, Market Analytics and Missions/Enemies.
//! The arbitration analysis is rebuilt as the Runs view.

pub mod arbi;
mod bounties;
mod checklist;
mod descendia_text;
mod dashboard;
mod foundry;
mod inventory;
mod loadouts;
mod market;
mod mastery;
mod relics;
mod riven_calc;
mod riven_finder;
mod rivens;
mod runs;
mod runs_arbi;
mod runs_eidolon;
mod runs_pt;
mod settings;
mod setup;
mod stats;
mod syndicates;
mod wiki;
mod world;

use egui::Ui;

use crate::ipc::Backend;
use crate::stores::AppState;
use crate::i18n::tr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewName {
    Setup,
    Dashboard,
    Inventory,
    Loadouts,
    Foundry,
    Mastery,
    Stats,
    World,
    Runs,
    Syndicates,
    Market,
    Relics,
    Wiki,
    Rivens,
    Settings,
}

impl ViewName {
    /// Sidebar order (setup is wizard-only).
    pub const SIDEBAR: [ViewName; 14] = [
        ViewName::Dashboard,
        ViewName::Inventory,
        ViewName::Loadouts,
        ViewName::Foundry,
        ViewName::Mastery,
        ViewName::Stats,
        ViewName::World,
        ViewName::Runs,
        ViewName::Syndicates,
        ViewName::Market,
        ViewName::Relics,
        ViewName::Wiki,
        ViewName::Rivens,
        ViewName::Settings,
    ];

    pub fn id(self) -> &'static str {
        match self {
            ViewName::Setup => "setup",
            ViewName::Dashboard => "dashboard",
            ViewName::Inventory => "inventory",
            ViewName::Loadouts => "loadouts",
            ViewName::Foundry => "foundry",
            ViewName::Mastery => "mastery",
            ViewName::Stats => "stats",
            ViewName::World => "world",
            ViewName::Runs => "runs",
            ViewName::Syndicates => "syndicates",
            ViewName::Market => "market",
            ViewName::Relics => "relics",
            ViewName::Wiki => "wiki",
            ViewName::Rivens => "rivens",
            ViewName::Settings => "settings",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::SIDEBAR.into_iter().find(|v| v.id() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            ViewName::Setup => tr("Setup"),
            ViewName::Dashboard => tr("Dashboard"),
            ViewName::Inventory => tr("Inventory"),
            ViewName::Loadouts => tr("Loadouts"),
            ViewName::Foundry => tr("Foundry"),
            ViewName::Mastery => tr("Mastery"),
            ViewName::Stats => tr("Stats"),
            ViewName::World => tr("World"),
            ViewName::Runs => tr("Runs"),
            ViewName::Syndicates => tr("Syndicates"),
            ViewName::Market => tr("Market"),
            ViewName::Relics => tr("Relics"),
            ViewName::Wiki => tr("Wiki"),
            ViewName::Rivens => tr("Rivens"),
            ViewName::Settings => tr("Settings"),
        }
    }

    /// Inventory and Settings can never be hidden.
    pub fn hideable(self) -> bool {
        !matches!(self, ViewName::Inventory | ViewName::Settings | ViewName::Setup)
    }
}

#[derive(Default)]
pub struct Views {
    dashboard: dashboard::DashboardView,
    inventory: inventory::InventoryView,
    loadouts: loadouts::LoadoutsView,
    foundry: foundry::FoundryView,
    mastery: mastery::MasteryView,
    stats: stats::StatsView,
    world: world::WorldView,
    runs: runs::RunsView,
    syndicates: syndicates::SyndicatesView,
    market: market::MarketView,
    relics: relics::RelicsView,
    wiki: wiki::WikiView,
    rivens: rivens::RivensView,
    settings: settings::SettingsView,
    setup: setup::SetupView,
}

impl Views {
    /// Draws `view`; returns a view to switch to, if the view asked for one.
    pub fn show(&mut self, view: ViewName, ui: &mut Ui, state: &mut AppState, backend: &Backend) -> Option<ViewName> {
        match view {
            ViewName::Setup => return self.setup.ui(ui, state, backend),
            ViewName::Dashboard => {
                let next = self.dashboard.ui(ui, state, backend);
                if self.dashboard.take_baro_request() {
                    self.world.show_baro();
                }
                return next;
            }
            ViewName::Inventory => self.inventory.ui(ui, state, backend),
            ViewName::Loadouts => self.loadouts.ui(ui, state, backend),
            ViewName::Foundry => self.foundry.ui(ui, state),
            ViewName::Mastery => self.mastery.ui(ui, state),
            ViewName::Stats => self.stats.ui(ui, state),
            ViewName::World => self.world.ui(ui, state, backend),
            ViewName::Runs => self.runs.ui(ui, state, backend),
            ViewName::Syndicates => self.syndicates.ui(ui, state, backend),
            ViewName::Market => self.market.ui(ui, state, backend),
            ViewName::Relics => self.relics.ui(ui, state, backend),
            ViewName::Wiki => self.wiki.ui(ui, state, backend),
            ViewName::Rivens => self.rivens.ui(ui, state, backend),
            ViewName::Settings => self.settings.ui(ui, state, backend),
        }
        None
    }
}

/// Shown by views that need game data before they can render.
pub fn need_game_data(ui: &mut Ui, state: &AppState) -> bool {
    if state.db.is_some() {
        return false;
    }
    let detail = state.loading.as_deref().unwrap_or(tr("Fetching DE's public export"));
    crate::components::ui::empty(ui, tr("Loading game data…"), detail);
    true
}

/// Shown by views that need an inventory.
pub fn need_inventory(ui: &mut Ui, state: &AppState) -> bool {
    if need_game_data(ui, state) {
        return true;
    }
    if state.inventory.is_some() {
        return false;
    }
    crate::components::ui::empty(
        ui,
        tr("No inventory yet"),
        tr("Start Warframe with the game source selected, or import an inventory in Settings."),
    );
    true
}
