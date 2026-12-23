//! Background workers and the message types between them and the UI.
//!
//! Replaces the original's Electron main process + `ipc/*` handlers: the UI sends
//! commands over channels, workers reply with [`Event`]s and wake the UI.

mod data_worker;
mod inventory_worker;
mod log_router;
mod market_worker;
mod presence_worker;
mod price_worker;
mod reward_worker;

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, RwLock};

use crossbeam_channel::{Receiver, Sender, unbounded};
use fluffyframe_core::config::settings::{OverlayKind, OverlayLayout, Settings};
use fluffyframe_core::services::api_helper_runner::HelperStatus;
use fluffyframe_core::services::arbi_schedule::ArbiSchedule;
use fluffyframe_core::services::drop_data::DropIndex;
use fluffyframe_core::services::ee_log_monitor::LogEvent;
use fluffyframe_core::services::inventory::Inventory;
use fluffyframe_core::services::item_database::ItemDb;
use fluffyframe_core::services::trade_tracker::TradeEvent;
use fluffyframe_core::services::wfm_catalog::Catalog;
use fluffyframe_core::services::wfm_client::Session;
use fluffyframe_core::services::wfm_orders::{NewOrder, Order, TopOrders};
use fluffyframe_core::services::wfm_riven_search::{RivenAuction, RivenWeapons};
use fluffyframe_core::services::wfm_stats_price::{Price, PriceCache};
use fluffyframe_core::services::wfcd_text::GameText;
use fluffyframe_core::services::world_state::WorldState;

pub use data_worker::DataCmd;
pub use inventory_worker::InventoryCmd;
pub use log_router::LogCmd;
pub use market_worker::{MarketCmd, all_orders_key};
pub use presence_worker::PresenceCmd;
pub use price_worker::PriceCmd;
pub use reward_worker::{RewardCmd, limit_ocr_threads};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

pub enum Event {
    Loading(Option<String>),
    GameData(Arc<ItemDb>),
    Catalog(Arc<Catalog>),
    Inventory(Arc<Inventory>),
    Helper(HelperStatus),
    World(Arc<WorldState>),
    /// WFCD's game text for interface language `code`; None when it has none.
    GameText { code: String, text: Option<Arc<GameText>> },
    Arbi(Arc<ArbiSchedule>),
    Drops(Arc<DropIndex>),
    /// The user's warframe.market status (None: signed out or unknown).
    WfmStatus(Option<fluffyframe_core::services::wfm_presence::WfmStatus>),
    /// The user's open riven listings.
    MyAuctions(Vec<fluffyframe_core::services::wfm_riven_search::RivenAuction>),
    /// Empty when it couldn't be fetched.
    Bounties(Arc<fluffyframe_core::services::bounty_cycle::BountyBook>),
    /// Underframe's site data for loadout share links; `None` when it failed to load.
    Underframe(Option<Arc<fluffyframe_core::services::underframe::UnderframeData>>),
    SyndicateOffers(Option<Arc<fluffyframe_core::services::syndicate_offers::SyndicateOffers>>),
    /// Community riven good-rolls sheet (attribute grades).
    GoodRolls(Arc<fluffyframe_core::services::riven_good_rolls::GoodRolls>),
    Prices(Vec<(String, Price)>),
    PriceQueue(usize),
    /// The price cache was emptied; fresh prices follow as `Prices`.
    PricesCleared,
    TopOrders { key: String, orders: TopOrders },
    /// An item's warframe.market price history, or why it couldn't be fetched.
    /// An item's trading tax, in credits per item.
    TradingTax { slug: String, tax: u32 },
    Statistics { slug: String, stats: Result<Arc<fluffyframe_core::services::wfm_statistics::Statistics>, String> },
    MyOrders(Vec<Order>),
    Session(Option<Session>),
    RivenWeapons(Arc<RivenWeapons>),
    RivenAuctions { search: fluffyframe_core::services::wfm_riven_search::AuctionSearch, auctions: Vec<RivenAuction> },
    SimilarRivens { query: fluffyframe_core::services::wfm_riven_search::SimilarQuery, auctions: Vec<RivenAuction> },
    Log(LogEvent),
    /// The relic reward screen's cards read so far, left to right (unique names).
    RelicRewards(Vec<String>),
    Trade(TradeEvent),
    /// The arbitration being played, as it changes (see `log_router`).
    ArbiRun(fluffyframe_core::services::arbi_run::ArbiRun),
    /// A finished arbitration, saved to the run log.
    ArbiRunSaved(fluffyframe_core::services::arbi_run::ArbiRecord),
    /// Arbitrations read from a saved EE.log that weren't saved yet.
    ArbiRunsImported(Vec<fluffyframe_core::services::arbi_run::ArbiRecord>),
    /// A saved arbitration changed (the Vitus the player got from it).
    ArbiRunUpdated(fluffyframe_core::services::arbi_run::ArbiRecord),
    /// The Profit-Taker run in play, as it changes (the kill included);
    /// `None` once it was aborted.
    ProfitTaker(Option<fluffyframe_core::services::pt_run::PtRecord>),
    /// The Eidolon hunt in play, as it changes; `None` once it ended.
    EidolonHunt(Option<fluffyframe_core::services::eidolon_run::EidolonRecord>),
    /// A finished Eidolon hunt, saved to the run log.
    EidolonRunSaved(fluffyframe_core::services::eidolon_run::EidolonRecord),
    /// A finished Profit-Taker run, saved to the run log.
    PtRunSaved(fluffyframe_core::services::pt_run::PtRecord),
    /// A saved run was deleted from the run log.
    RunDeleted { kind: fluffyframe_core::services::run_log::RunKind, ended_at: chrono::DateTime<chrono::Utc> },
    /// A release newer than this build is out (its tag).
    UpdateAvailable(String),
    Toast(ToastKind, String),
    /// A short notice for the user, who may be in the game: shown on the
    /// overlay when it's on, else as a desktop notification.
    Notice(fluffyframe_overlay::overlay::Panel),
    /// A tray icon menu entry or click, or a later launch asking for the window
    /// (`single_instance`); handled by the app shell, not `AppState`.
    Tray(crate::tray::Action),
}

/// State the workers share with the UI.
pub struct Shared {
    pub settings: RwLock<Settings>,
    pub db: RwLock<Option<Arc<ItemDb>>>,
    pub prices: PriceCache,
    /// EE.log saw a login in this game session.
    pub logged_in: AtomicBool,
}

/// Sends events and wakes the UI thread.
#[derive(Clone)]
pub struct Emitter {
    tx: Sender<Event>,
    /// The open window's context, `None` while the app runs in the background
    /// without one (the shell then blocks on the channel itself). A window made
    /// again comes with a new context.
    ctx: Arc<Mutex<Option<egui::Context>>>,
}

impl Emitter {
    pub fn emit(&self, event: Event) {
        if self.tx.send(event).is_ok()
            && let Some(ctx) = &*self.ctx.lock().unwrap()
        {
            ctx.request_repaint();
        }
    }
    pub fn toast(&self, kind: ToastKind, text: impl Into<String>) {
        self.emit(Event::Toast(kind, text.into()));
    }
}

pub struct Backend {
    pub shared: Arc<Shared>,
    pub events: Receiver<Event>,
    data: Sender<DataCmd>,
    inventory: Sender<InventoryCmd>,
    prices: Sender<PriceCmd>,
    market: Sender<MarketCmd>,
    log: Sender<LogCmd>,
    presence: Sender<PresenceCmd>,
    pub hotkeys: crate::hotkey::Hotkeys,
    pub overlay: fluffyframe_overlay::overlay::Overlay,
    emitter: Emitter,
}

impl Backend {
    pub fn start(ctx: egui::Context, settings: Settings) -> Self {
        let shared = Arc::new(Shared {
            settings: RwLock::new(settings),
            db: RwLock::new(None),
            prices: PriceCache::load(),
            logged_in: AtomicBool::new(false),
        });
        let (tx, events) = unbounded();
        let emitter = Emitter { tx, ctx: Arc::new(Mutex::new(Some(ctx))) };

        let (data, data_rx) = unbounded();
        let (inventory, inventory_rx) = unbounded();
        let (prices, prices_rx) = unbounded();
        let (market, market_rx) = unbounded();
        let (log, log_rx) = unbounded();
        let (presence, presence_rx) = unbounded();
        let (rewards, rewards_rx) = unbounded();

        spawn("data", {
            let (s, e) = (shared.clone(), emitter.clone());
            move || data_worker::run(s, e, data_rx)
        });
        spawn("inventory", {
            let (s, e) = (shared.clone(), emitter.clone());
            move || inventory_worker::run(s, e, inventory_rx)
        });
        spawn("prices", {
            let (s, e) = (shared.clone(), emitter.clone());
            move || price_worker::run(s, e, prices_rx)
        });
        spawn("market", {
            let e = emitter.clone();
            move || market_worker::run(e, market_rx)
        });
        spawn("log-router", {
            let (s, e) = (shared.clone(), emitter.clone());
            let workers = log_router::Workers { inventory: inventory.clone(), rewards, market: market.clone() };
            move || log_router::run(s, e, log_rx, workers)
        });
        spawn("relic-rewards", {
            let (s, e) = (shared.clone(), emitter.clone());
            move || reward_worker::run(s, e, rewards_rx)
        });

        spawn("presence", {
            let (s, e) = (shared.clone(), emitter.clone());
            move || presence_worker::run(s, e, presence_rx)
        });

        let hotkeys = {
            let s = shared.settings.read().unwrap();
            crate::hotkey::Hotkeys::start(|a| crate::hotkey::combo(&s, a).to_string(), {
                let (inventory, market) = (inventory.clone(), market.clone());
                move |action| match action {
                    crate::hotkey::Action::CheckRiven => {
                        let _ = inventory.send(InventoryCmd::CheckRiven);
                    }
                    crate::hotkey::Action::ReviewTrade => {
                        let _ = market.send(MarketCmd::ReviewLastTrade);
                    }
                }
            })
        };

        let layouts = {
            let s = shared.settings.read().unwrap();
            OverlayKind::ALL.into_iter().map(|k| (k.id(), overlay_layout(k, s.overlay_layout(k)))).collect()
        };
        let overlay = fluffyframe_overlay::overlay::Overlay::start(crate::theme::overlay_fonts(), layouts, {
            let shared = shared.clone();
            move |slot, l| {
                let Some(kind) = OverlayKind::from_id(slot) else { return };
                let mut s = shared.settings.write().unwrap();
                s.overlay_layouts.insert(kind, OverlayLayout { x: l.x, y: l.y, scale: l.scale });
                if let Err(e) = s.save() {
                    log::warn!("saving the overlay layout: {e}");
                }
            }
        });

        Self { shared, events, data, inventory, prices, market, log, presence, hotkeys, overlay, emitter }
    }

    /// The window whose context events wake: a new one after it was made
    /// again, `None` while there is none.
    pub fn set_window(&self, ctx: Option<egui::Context>) {
        *self.emitter.ctx.lock().unwrap() = ctx;
    }

    pub fn emitter(&self) -> Emitter {
        self.emitter.clone()
    }

    pub fn data(&self, cmd: DataCmd) {
        let _ = self.data.send(cmd);
    }
    pub fn inventory(&self, cmd: InventoryCmd) {
        let _ = self.inventory.send(cmd);
    }
    pub fn prices(&self, cmd: PriceCmd) {
        let _ = self.prices.send(cmd);
    }
    pub fn market(&self, cmd: MarketCmd) {
        let _ = self.market.send(cmd);
    }
    /// Shutdown work that must finish before the process exits.
    pub fn on_exit(&self) {
        presence_worker::on_app_exit(&self.shared);
    }

    pub fn presence(&self, cmd: PresenceCmd) {
        let _ = self.presence.send(cmd);
    }
    pub fn log(&self, cmd: LogCmd) {
        let _ = self.log.send(cmd);
    }

    /// Lists several orders in sequence (bulk sell).
    pub fn create_orders(&self, orders: Vec<NewOrder>) {
        self.market(MarketCmd::CreateOrders(orders));
    }

    pub fn import_inventory(&self, path: PathBuf) {
        self.inventory(InventoryCmd::Import(path));
    }
}

/// The saved overlay layout, as the overlay takes it.
pub fn overlay_layout(kind: OverlayKind, l: OverlayLayout) -> fluffyframe_overlay::overlay::Layout {
    use fluffyframe_overlay::overlay::{Anchor, Layout};
    let anchor = if kind.bottom_centre() { Anchor::BottomCenter } else { Anchor::TopRight };
    Layout { anchor, x: l.x, y: l.y, scale: l.scale }
}

fn spawn(name: &str, f: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .name(name.into())
        .spawn(f)
        .unwrap_or_else(|e| panic!("spawning {name} worker: {e}"));
}
