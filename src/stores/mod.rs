//! UI-side state (original: `src/stores/*`). Updated from worker [`Event`]s.

pub mod derived;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use fluffyframe_core::config::settings::{OverlayKind, Settings};
use fluffyframe_core::services::api_helper_runner::HelperStatus;
use fluffyframe_core::services::arbi_run::{ArbiRun, VitusWatch};
use fluffyframe_core::services::run_log::RunLog;
use fluffyframe_core::services::arbi_schedule::ArbiSchedule;
use fluffyframe_core::services::drop_data::DropIndex;
use fluffyframe_core::services::ee_log_monitor::LogEvent;
use fluffyframe_core::services::inventory::{self, Inventory, InventoryGroup, InventoryRow, relic_refinement};
use fluffyframe_core::services::item_database::ItemDb;
use fluffyframe_core::services::relic_service;
use fluffyframe_core::services::stats_tracker::StatsHistory;
use fluffyframe_core::services::trade_tracker::TradeLog;
use fluffyframe_core::services::unlocks::{Feature, Requirement};
use fluffyframe_core::services::wfm_catalog::Catalog;
use fluffyframe_core::services::wfm_client::Session;
use fluffyframe_core::services::wfm_orders::{Order, TopOrders};
use fluffyframe_core::services::wfm_riven_search::{RivenAuction, RivenWeapons};
use fluffyframe_core::services::wfm_stats_price::{Price, Variant, price_key};
use fluffyframe_core::services::world_state::WorldState;

use crate::ipc::{Backend, Event, PriceCmd, ToastKind};

/// A status marker shown on items as a lettered badge (inventory, relic overlay).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Marker {
    Vaulted,
    Mastered,
    /// The item a part builds is owned.
    Crafted,
}

impl Marker {
    pub fn letter(self) -> &'static str {
        match self {
            Marker::Vaulted => "V",
            Marker::Mastered => "M",
            Marker::Crafted => "C",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Marker::Vaulted => crate::i18n::tr("Vaulted"),
            Marker::Mastered => crate::i18n::tr("Mastered"),
            Marker::Crafted => crate::i18n::tr("Crafted"),
        }
    }
}

pub struct Toast {
    pub kind: ToastKind,
    pub text: String,
    pub at: Instant,
}

/// One line of the notification history (original: `NotificationHistory.svelte`).
pub struct LogLine {
    pub at: chrono::DateTime<chrono::Local>,
    pub text: String,
}

#[derive(Default)]
pub struct AppState {
    /// The riven cycle the overlay last showed (see [`crate::riven_overlay`]).
    pub riven_overlay: Option<String>,
    /// The relic reward screen on show (see [`crate::relic_overlay`]).
    pub relic_screen: Option<crate::relic_overlay::RelicScreen>,
    /// The game's language, from EE.log (`en`, `de`…).
    pub game_language: Option<String>,
    pub db: Option<Arc<ItemDb>>,
    pub catalog: Option<Arc<Catalog>>,
    pub inventory: Option<Arc<Inventory>>,
    /// Classified inventory rows, rebuilt when inventory, db or catalog change.
    pub rows: Vec<InventoryRow>,
    pub prices: HashMap<String, Price>,
    pub price_queue: usize,
    pub world: Option<Arc<WorldState>>,
    pub arbi: Option<Arc<ArbiSchedule>>,
    /// The arbitration being (or last) played, from EE.log.
    pub arbi_run: Option<ArbiRun>,
    /// Finished runs for the run analyzer.
    pub runs: RunLog,
    /// Fills in the Vitus each arbitration gave from the inventory reads around it.
    pub vitus_watch: VitusWatch,
    /// The Profit-Taker run in play (or just killed), from EE.log.
    pub pt_run: Option<fluffyframe_core::services::pt_run::PtRecord>,
    /// The fight panel the overlay last showed (see [`crate::pt_overlay`]).
    pub pt_overlay: Option<fluffyframe_overlay::overlay::Panel>,
    /// The Eidolon hunt in play, from EE.log.
    pub eidolon_hunt: Option<fluffyframe_core::services::eidolon_run::EidolonRecord>,
    /// The hunt panel the overlay last showed (see [`crate::eidolon_overlay`]).
    pub eidolon_overlay: Option<fluffyframe_overlay::overlay::Panel>,
    /// The arbitration panel the overlay last showed (see [`crate::arbi_overlay`]).
    pub arbi_overlay: Option<fluffyframe_overlay::overlay::Panel>,
    pub drops: Option<Arc<DropIndex>>,
    pub drops_requested: bool,
    pub bounties: Option<Arc<fluffyframe_core::services::bounty_cycle::BountyBook>>,
    /// A bounty load is in flight.
    pub bounties_requested: bool,
    /// Underframe's site data, loaded when a loadout is first opened.
    pub underframe: Option<Arc<fluffyframe_core::services::underframe::UnderframeData>>,
    /// An Underframe data load is in flight.
    pub underframe_requested: bool,
    /// What syndicates sell, loaded when a syndicate's offers are first opened.
    pub syndicate_offers: Option<Arc<fluffyframe_core::services::syndicate_offers::SyndicateOffers>>,
    /// A syndicate offers load is in flight.
    pub syndicate_offers_requested: bool,
    /// Relic families absent from the live drop tables; `None` until drops load.
    pub vaulted_relics: Option<HashSet<String>>,
    /// Relic rewards (and what their blueprints build) whose relics are all vaulted.
    pub vaulted_parts: HashSet<String>,
    pub helper: HelperStatus,
    /// [`Settings::show_spoilers`], copied in every frame so views drawn without
    /// the backend can cover locked features too.
    pub show_spoilers: bool,
    pub ee_log: Option<PathBuf>,
    pub logged_in: bool,
    pub trades: TradeLog,
    pub stats: StatsHistory,
    pub session: Option<Session>,
    /// Tag of a newer release on GitHub, if one is out.
    pub update: Option<String>,
    pub my_orders: Vec<Order>,
    /// The user's open riven listings ("contracts").
    pub my_auctions: Vec<RivenAuction>,
    /// warframe.market status (None: signed out or unknown).
    pub wfm_status: Option<fluffyframe_core::services::wfm_presence::WfmStatus>,
    pub top_orders: HashMap<String, TopOrders>,
    /// warframe.market price history by item slug (the statistics charts).
    /// Trading tax in credits per item, by slug (the order book's Tax tile).
    pub trading_tax: HashMap<String, u32>,
    pub statistics: HashMap<String, Result<Arc<fluffyframe_core::services::wfm_statistics::Statistics>, String>>,
    pub riven_weapons: Option<Arc<RivenWeapons>>,
    pub riven_weapons_requested: bool,
    pub good_rolls: Option<Arc<fluffyframe_core::services::riven_good_rolls::GoodRolls>>,
    /// The Riven Finder's searches.
    pub riven_auctions: HashMap<fluffyframe_core::services::wfm_riven_search::AuctionSearch, Vec<RivenAuction>>,
    /// Listings like one of the user's rivens (the riven view's similar listings).
    pub similar_rivens: HashMap<fluffyframe_core::services::wfm_riven_search::SimilarQuery, Vec<RivenAuction>>,
    pub loading: Option<String>,
    pub toasts: Vec<Toast>,
    pub history: Vec<LogLine>,
    /// Component or blueprint → the equipment it builds (for "Part of", pills).
    pub parents: HashMap<String, String>,
    /// unique name → owned count, rebuilt with the rows.
    pub counts: HashMap<String, u64>,
    /// Masterable items at max level.
    pub mastered: HashSet<String>,
    /// Item detail modal navigation stack (unique names); empty when closed.
    pub item_stack: Vec<String>,
}

/// Component/blueprint → equipment result, built once per game data load.
fn parent_index(db: &ItemDb) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for r in db.recipes.values() {
        if !db.get(&r.result_type).is_some_and(|i| i.kind.is_equipment()) {
            continue;
        }
        map.insert(r.unique_name.clone(), r.result_type.clone());
        for ing in &r.ingredients {
            map.entry(ing.item_type.clone()).or_insert_with(|| r.result_type.clone());
            if let Some(bp) = db.recipe_by_result.get(&ing.item_type) {
                map.entry(bp.clone()).or_insert_with(|| r.result_type.clone());
            }
        }
    }
    map
}

impl AppState {
    pub fn new() -> Self {
        Self { trades: TradeLog::load(), stats: StatsHistory::load(), runs: RunLog::load(), ..Default::default() }
    }

    /// What `feature` still needs, when it is to be covered: spoilers hidden and
    /// the inventory showing it locked.
    pub fn locked(&self, feature: Feature) -> Option<Vec<Requirement>> {
        if self.show_spoilers {
            return None;
        }
        feature.missing(self.inventory.as_deref()?)
    }

    /// Opens the item detail modal (original: `ItemDetailModal.svelte`).
    pub fn open_item(&mut self, unique: impl Into<String>) {
        let unique = unique.into();
        if self.item_stack.last() != Some(&unique) {
            self.item_stack.push(unique);
        }
    }

    pub fn toast(&mut self, kind: ToastKind, text: impl Into<String>) {
        let text = text.into();
        self.push_history(text.clone());
        self.toasts.push(Toast { kind, text, at: Instant::now() });
    }

    fn push_history(&mut self, text: String) {
        self.history.push(LogLine { at: chrono::Local::now(), text });
        if self.history.len() > 200 {
            self.history.remove(0);
        }
    }

    pub fn apply(&mut self, event: Event, backend: &Backend) {
        match event {
            Event::Loading(l) => self.loading = l,
            Event::GameData(db) => {
                self.parents = parent_index(&db);
                self.db = Some(db);
                self.recompute_vaulted();
                self.rebuild_rows(backend);
            }
            Event::Catalog(c) => {
                self.catalog = Some(c);
                self.rebuild_rows(backend);
            }
            Event::Inventory(inv) => {
                if let Some((ended_at, vitus)) = self.vitus_watch.inventory(inv.currencies.vitus) {
                    let unset = self.runs.arbitrations.iter().any(|r| r.ended_at == ended_at && r.actual_vitus.is_none());
                    if unset {
                        backend.log(crate::ipc::LogCmd::SetActualVitus { ended_at, vitus: Some(vitus) });
                    }
                }
                self.stats.record(&inv.currencies, chrono::Local::now());
                self.stats.save();
                self.inventory = Some(inv);
                self.rebuild_rows(backend);
                crate::riven_overlay::update(self, backend);
            }
            Event::Helper(h) => self.helper = h,
            Event::World(w) => self.world = Some(w),
            Event::GameText { code, text } => crate::i18n::set_game_text(&code, text),
            Event::Arbi(a) => self.arbi = Some(a),
            Event::UpdateAvailable(tag) => self.update = Some(tag),
            Event::Drops(d) => {
                self.drops = Some(d);
                self.drops_requested = true;
                self.recompute_vaulted();
                self.rebuild_rows(backend);
            }
            Event::Bounties(b) => {
                self.bounties = Some(b);
                self.bounties_requested = false;
            }
            Event::Prices(list) => {
                self.prices.extend(list);
                crate::relic_overlay::update(self, backend);
            }
            Event::PriceQueue(n) => self.price_queue = n,
            Event::PricesCleared => self.prices.clear(),
            Event::TopOrders { key, orders } => {
                self.top_orders.insert(key, orders);
            }
            Event::TradingTax { slug, tax } => {
                self.trading_tax.insert(slug, tax);
            }
            Event::Statistics { slug, stats } => {
                // A failed refresh keeps the history already shown.
                if stats.is_ok() || !self.statistics.get(&slug).is_some_and(Result::is_ok) {
                    self.statistics.insert(slug, stats);
                }
            }
            Event::MyOrders(o) => self.my_orders = o,
            Event::MyAuctions(a) => self.my_auctions = a,
            Event::WfmStatus(s) => self.wfm_status = s,
            Event::Session(s) => self.session = s,
            Event::RivenWeapons(w) => self.riven_weapons = Some(w),
            Event::GoodRolls(g) => self.good_rolls = Some(g),
            Event::Underframe(d) => {
                self.underframe = d.or(self.underframe.take());
                self.underframe_requested = false;
            }
            Event::SyndicateOffers(d) => {
                self.syndicate_offers = d.or(self.syndicate_offers.take());
                self.syndicate_offers_requested = false;
            }
            Event::RivenAuctions { search, auctions } => {
                self.riven_auctions.insert(search, auctions);
            }
            Event::SimilarRivens { query, auctions } => {
                self.similar_rivens.insert(query, auctions);
            }
            Event::Log(ev) => {
                match ev {
                    LogEvent::Attached(p) => self.ee_log = p,
                    LogEvent::LoginComplete => self.logged_in = true,
                    LogEvent::GameStarted => self.logged_in = false,
                    LogEvent::Whisper(from) => self.push_history(crate::i18n::trf("Whisper from {}", &[&from])),
                    LogEvent::MissionEnded
                    | LogEvent::TradeCompleted(_)
                    | LogEvent::InventorySynced
                    | LogEvent::PurchaseCompleted
                    | LogEvent::RivenCycled
                    | LogEvent::RivenSent
                    | LogEvent::PlayerName(_) => {}
                    LogEvent::RelicLoaded(relic) => crate::relic_overlay::relic_loaded(self, backend, &relic),
                    LogEvent::RelicRewardsShown(rewards) => crate::relic_overlay::shown(self, backend, rewards),
                    LogEvent::RelicRewardsClosed => crate::relic_overlay::closed(self, backend),
                    LogEvent::GameLanguage(language) => self.game_language = Some(language),
                    LogEvent::ArbitrationStarted { .. }
                    | LogEvent::Arbi(..)
                    | LogEvent::ArbitrationEnded { .. }
                    | LogEvent::ProfitTaker(..)
                    | LogEvent::Eidolon(..) => {}
                    // The roll was chosen: nothing is pending any more. The read
                    // that follows brings the riven as kept.
                    LogEvent::RivenChosen => {
                        if let Some(inv) = &self.inventory
                            && inv.rivens.iter().any(|r| r.pending.is_some())
                        {
                            let mut inv = (**inv).clone();
                            inv.rivens.iter_mut().for_each(|r| r.pending = None);
                            self.inventory = Some(Arc::new(inv));
                        }
                        crate::riven_overlay::update(self, backend);
                    }
                }
            }
            Event::ArbiRun(run) => {
                self.vitus_watch.run(&run, self.inventory.as_ref().map(|i| i.currencies.vitus));
                self.arbi_run = Some(run);
                crate::arbi_overlay::update(self, backend);
            }
            Event::ArbiRunSaved(record) => {
                self.vitus_watch.saved(&record);
                self.runs.add_arbitration(record);
            }
            Event::ArbiRunsImported(records) => records.into_iter().for_each(|r| self.runs.add_arbitration(r)),
            Event::ArbiRunUpdated(record) => {
                if let Some(run) = self.runs.arbitrations.iter_mut().find(|r| r.ended_at == record.ended_at) {
                    *run = record;
                }
            }
            Event::PtRunSaved(record) => self.runs.add_profit_taker(record),
            Event::ProfitTaker(run) => {
                self.pt_run = run;
                crate::pt_overlay::update(self, backend);
            }
            Event::EidolonHunt(hunt) => {
                self.eidolon_hunt = hunt;
                crate::eidolon_overlay::update(self, backend);
            }
            Event::EidolonRunSaved(record) => self.runs.add_eidolons(record),
            Event::RunDeleted { kind, ended_at } => {
                self.runs.remove(kind, ended_at);
            }
            Event::Trade(t) => {
                self.push_history(crate::i18n::trf("Trade with {}: {}p", &[&t.trade.partner, &t.trade.platinum]));
                self.trades.events.push(t);
            }
            Event::RelicRewards(cards) => crate::relic_overlay::read(self, backend, cards),
            Event::Toast(kind, text) => self.toast(kind, text),
            Event::Notice(panel) => notice(backend, panel),
            // The app shell takes these before they get here.
            Event::Tray(_) => {}
        }
    }

    fn recompute_vaulted(&mut self) {
        let (Some(db), Some(drops)) = (&self.db, &self.drops) else { return };
        let intact = || db.relics.values().filter(|r| r.refinement == fluffyframe_core::services::item_database::Refinement::Intact);
        let vaulted: HashSet<String> =
            intact().filter(|r| drops.lookup(&format!("{} Relic", r.name)).is_empty()).map(|r| r.family.clone()).collect();
        // A part is vaulted when all the relics it (or its blueprint) drops from are.
        let mut sources: HashMap<&str, Vec<&str>> = HashMap::new();
        for r in intact() {
            for w in &r.rewards {
                sources.entry(w.unique_name.as_str()).or_default().push(r.family.as_str());
                if let Some(recipe) = db.recipes.get(&w.unique_name) {
                    sources.entry(recipe.result_type.as_str()).or_default().push(r.family.as_str());
                }
            }
        }
        self.vaulted_parts =
            sources.into_iter().filter(|(_, fams)| fams.iter().all(|f| vaulted.contains(*f))).map(|(u, _)| u.to_string()).collect();
        self.vaulted_relics = Some(vaulted);
    }

    /// Whether a relic family is vaulted; `None` while drop tables load.
    pub fn relic_vaulted(&self, family: &str) -> Option<bool> {
        self.vaulted_relics.as_ref().map(|v| v.contains(family))
    }

    /// Owned copies per relic family, indexed like `Refinement::ALL`; empty without an inventory.
    pub fn owned_relic_counts(&self) -> HashMap<String, [u64; 4]> {
        let (Some(inv), Some(db)) = (&self.inventory, &self.db) else { return HashMap::new() };
        relic_service::owned_relics(inv, db).into_iter().map(|o| (o.family, o.counts)).collect()
    }

    fn rebuild_rows(&mut self, backend: &Backend) {
        let (Some(inv), Some(db)) = (&self.inventory, &self.db) else { return };
        let empty = Catalog::default();
        let catalog = self.catalog.as_deref().unwrap_or(&empty);
        self.rows = inventory::classify(inv, db, catalog);
        self.counts = inv.count_map().into_iter().map(|(k, v)| (k.to_string(), v)).collect();
        self.mastered = db
            .items
            .values()
            .filter(|i| i.masterable)
            .filter(|i| {
                let xp = inv.xp_info.get(&i.unique_name).copied().unwrap_or(0);
                inventory::level_from_xp(xp, i.kind.is_frame_like(), i.max_level) >= i.max_level
            })
            .map(|i| i.unique_name.clone())
            .collect();
        // A relic is vaulted when no mission drops it; a part when all its relics are.
        if let Some(vaulted) = &self.vaulted_relics {
            for row in &mut self.rows {
                row.vaulted = match db.relics.get(&row.unique_name) {
                    Some(relic) => vaulted.contains(&relic.family),
                    None => self.vaulted_parts.contains(&row.unique_name),
                };
            }
        }
        // Price every tradable row in the background.
        let wanted: Vec<(String, Variant)> = self.rows.iter().filter_map(|r| Some((r.wfm_slug.clone()?, r.variant()))).collect();
        if !wanted.is_empty() {
            backend.prices(PriceCmd::Request(wanted));
        }
    }

    pub fn price(&self, slug: &str, variant: Variant) -> Option<f64> {
        self.prices.get(&price_key(slug, variant)).map(|p| p.average)
    }

    pub fn row_price(&self, row: &InventoryRow) -> Option<f64> {
        self.price(row.wfm_slug.as_deref()?, row.variant())
    }

    /// Market slug and pool for a DE unique name: relic refinements map to
    /// their subtype, ranked items to rank 0.
    pub fn market_ref(&self, unique: &str) -> Option<(String, Variant)> {
        let catalog = self.catalog.as_ref()?;
        if let Some((base, subtype)) = relic_refinement(unique) {
            return Some((catalog.by_game_ref(base)?.slug.clone(), Variant::Subtype(subtype)));
        }
        let item = catalog.by_game_ref(unique)?;
        Some((item.slug.clone(), if item.max_rank.is_some() { Variant::Rank(0) } else { Variant::Base }))
    }

    /// Price of an item by DE unique name (unranked).
    pub fn price_of_unique(&self, unique: &str) -> Option<f64> {
        let (slug, variant) = self.market_ref(unique)?;
        self.price(&slug, variant)
    }

    /// Asks the price worker for these unique names.
    pub fn request_prices_for(&self, backend: &Backend, uniques: impl IntoIterator<Item = String>) {
        let wanted: Vec<_> = uniques
            .into_iter()
            .filter_map(|u| self.market_ref(&u))
            .filter(|(slug, variant)| self.price(slug, *variant).is_none())
            .collect();
        if !wanted.is_empty() {
            backend.prices(PriceCmd::Request(wanted));
        }
    }

    /// The equipment `unique` belongs to, if it is a part.
    pub fn parent(&self, unique: &str) -> Option<&String> {
        self.parents.get(unique)
    }

    /// Markers of a part or blueprint (owned or not): vaulted, and whether the
    /// warframe or weapon it builds is mastered or built.
    pub fn part_markers(&self, unique: &str) -> Vec<Marker> {
        let mut out = Vec::new();
        if self.vaulted_parts.contains(unique) {
            out.push(Marker::Vaulted);
        }
        if let Some(parent) = self.parent(unique) {
            if self.mastered.contains(parent) {
                out.push(Marker::Mastered);
            }
            if self.owned(parent) > 0 {
                out.push(Marker::Crafted);
            }
        }
        out
    }

    /// Owned count of `unique` (any rank) from the classified rows.
    pub fn owned(&self, unique: &str) -> u64 {
        self.counts.get(unique).copied().unwrap_or(0)
    }

    pub fn rows_in(&self, group: InventoryGroup) -> impl Iterator<Item = &InventoryRow> {
        self.rows
            .iter()
            .filter(move |r| group == InventoryGroup::Everything || r.group == group)
    }
}

/// Reads and writes settings shared with the workers, saving on change.
pub fn update_settings(backend: &Backend, f: impl FnOnce(&mut Settings)) {
    let mut s = backend.shared.settings.write().unwrap();
    f(&mut s);
    if let Err(e) = s.save() {
        log::warn!("saving settings: {e}");
    }
}

/// Applies the theme preset, corner style and app size from settings.
pub fn apply_theme(ctx: &egui::Context, s: &Settings) {
    let corners = match s.corner_style.as_str() {
        "sharp" => crate::theme::Corners::Sharp,
        "round" => crate::theme::Corners::Round,
        _ => crate::theme::Corners::Soft,
    };
    crate::theme::apply(ctx, &s.theme_preset, corners, s.ui_scale);
}

pub fn settings(backend: &Backend) -> Settings {
    backend.shared.settings.read().unwrap().clone()
}

/// How long a notice stays on the overlay.
const NOTICE_FOR: std::time::Duration = std::time::Duration::from_secs(5);

/// Shows `panel` over the game when the overlay is on, else as a desktop
/// notification.
fn notice(backend: &Backend, panel: fluffyframe_overlay::overlay::Panel) {
    let (enabled, monitor) = {
        let s = backend.shared.settings.read().unwrap();
        (s.overlay_enabled, s.overlay_monitor.clone())
    };
    if enabled {
        backend.overlay.show_for(OverlayKind::Notice.id(), monitor.as_deref(), panel, NOTICE_FOR);
    } else {
        fluffyframe_core::services::notifications::send(&panel.title, &panel.lines.iter().map(|l| l.plain()).collect::<Vec<_>>().join("\n"));
    }
}
