//! warframe.market account and lookups (original: `ipc/wfmIpc.ts`, `ipc/rivensIpc.ts`).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use crossbeam_channel::Receiver;
use fluffyframe_core::services::relic_rewards;
use fluffyframe_core::services::wfm_catalog::Catalog;
use fluffyframe_core::services::wfm_orders::{self, NewOrder, OrderFix, OrderType};
use fluffyframe_core::services::wfm_stats_price::Variant;
use fluffyframe_core::services::trade_tracker::TradeLog;
use fluffyframe_core::services::wfm_reviews::{self, Outcome};
use fluffyframe_core::services::{wfm_catalog, wfm_client, wfm_riven_search, wfm_statistics};
use fluffyframe_overlay::overlay::Panel;

use super::{Emitter, Event, ToastKind};
use crate::i18n::{tr, tr_any, trf, trn};

pub enum MarketCmd {
    TopOrders { slug: String, variant: Variant },
    /// Like `TopOrders`, offline users included (stored under [`all_orders_key`]);
    /// `None`: every rank.
    AllOrders { slug: String, variant: Option<Variant> },
    /// The item's price history, every pool, for the statistics charts.
    Statistics(String),
    /// The item's trading tax (credits per item).
    TradingTax(String),
    SignIn { email: String, password: String },
    SignOut,
    MyOrders,
    CreateOrders(Vec<NewOrder>),
    /// `per_trade`: `Some` for bulk-tradable items only.
    UpdateOrder { id: String, platinum: u32, quantity: u32, per_trade: Option<u32>, visible: bool },
    DeleteOrder(String),
    /// The inventory sync: cut sell orders down to what the user owns, and close
    /// the riven contracts (by id) whose riven is gone.
    SyncListings { orders: Vec<OrderFix>, contracts: Vec<String> },
    /// A trade went through: what it gave away comes off the user's sell orders
    /// and riven contracts, what it brought in off their buy orders. Items are
    /// (name as the trade dialog shows it in the game's `language`, units).
    Traded { given: Vec<(String, u32)>, received: Vec<(String, u32)>, language: Option<String> },
    RivenWeapons,
    RivenAuctions(wfm_riven_search::AuctionSearch),
    /// Listings to compare one riven with (`Event::SimilarRivens`).
    SimilarRivens(wfm_riven_search::SimilarQuery),
    /// List one of the user's rivens (direct sale or auction).
    CreateRivenAuction(Box<wfm_riven_search::RivenListing>),
    /// The user's open riven listings.
    MyAuctions,
    UpdateAuction { auction: Box<wfm_riven_search::RivenAuction>, price: u32, visible: bool },
    CloseAuction(String),
    /// A positive review for the last trade's partner (the hotkey); the
    /// outcome comes back as a [`Event::Notice`].
    ReviewLastTrade,
}

/// What a hotkey review says on the profile.
const REVIEW_TEXT: &str = "Smooth trade, thank you!";

pub fn top_orders_key(slug: &str, variant: Variant) -> String {
    fluffyframe_core::services::wfm_stats_price::price_key(slug, variant)
}

pub fn all_orders_key(slug: &str, variant: Option<Variant>) -> String {
    match variant {
        Some(v) => format!("{}|all", top_orders_key(slug, v)),
        None => format!("{slug}|all-ranks"),
    }
}

pub fn run(emitter: Emitter, rx: Receiver<MarketCmd>) {
    emitter.emit(Event::Session(wfm_client::session()));
    while let Ok(cmd) = rx.recv() {
        match cmd {
            MarketCmd::TopOrders { slug, variant } => match wfm_orders::top_orders(&slug, variant) {
                Ok(orders) => emitter.emit(Event::TopOrders { key: top_orders_key(&slug, variant), orders }),
                Err(e) => emitter.toast(ToastKind::Error, trf("Order book for {}: {}", &[&slug, &e])),
            },
            MarketCmd::AllOrders { slug, variant } => match wfm_orders::all_orders(&slug, variant) {
                Ok(orders) => emitter.emit(Event::TopOrders { key: all_orders_key(&slug, variant), orders }),
                Err(e) => emitter.toast(ToastKind::Error, trf("Order book for {}: {}", &[&slug, &e])),
            },
            MarketCmd::Statistics(slug) => {
                let stats = wfm_statistics::fetch(&slug).map(Arc::new).map_err(|e| e.to_string());
                emitter.emit(Event::Statistics { slug, stats });
            }
            MarketCmd::TradingTax(slug) => match wfm_catalog::trading_tax(&slug) {
                Ok(Some(tax)) => emitter.emit(Event::TradingTax { slug, tax }),
                Ok(None) => {}
                Err(e) => log::warn!("trading tax for {slug}: {e:#}"),
            },
            MarketCmd::SignIn { email, password } => match wfm_client::sign_in(&email, &password) {
                Ok(session) => {
                    emitter.toast(
                        ToastKind::Success,
                        trf("Signed in as {}", &[&session.ingame_name.as_deref().unwrap_or(tr("warframe.market user"))]),
                    );
                    emitter.emit(Event::Session(Some(session)));
                    refresh_orders(&emitter);
                    refresh_auctions(&emitter);
                }
                Err(e) => emitter.toast(ToastKind::Error, e.to_string()),
            },
            MarketCmd::SignOut => {
                wfm_client::sign_out();
                emitter.emit(Event::Session(None));
                emitter.emit(Event::MyOrders(Vec::new()));
                emitter.emit(Event::MyAuctions(Vec::new()));
            }
            MarketCmd::MyOrders => refresh_orders(&emitter),
            MarketCmd::CreateOrders(orders) => {
                let total = orders.len();
                let mut ok = 0;
                for order in orders {
                    match wfm_orders::create_order(&order) {
                        Ok(_) => ok += 1,
                        Err(e) => emitter.toast(ToastKind::Error, trf("Listing failed: {}", &[&e])),
                    }
                }
                if ok > 0 {
                    emitter.toast(ToastKind::Success, trn("Listed {} of {} order", "Listed {} of {} orders", (total) as u64, &[&ok, &total]));
                }
                refresh_orders(&emitter);
            }
            MarketCmd::UpdateOrder { id, platinum, quantity, per_trade, visible } => {
                match wfm_orders::update_order(&id, platinum, quantity, per_trade, visible) {
                    Ok(()) => emitter.toast(ToastKind::Success, tr("Order updated")),
                    Err(e) => emitter.toast(ToastKind::Error, trf("Update failed: {}", &[&e])),
                }
                refresh_orders(&emitter);
            }
            MarketCmd::DeleteOrder(id) => {
                match wfm_orders::delete_order(&id) {
                    Ok(()) => emitter.toast(ToastKind::Success, tr("Order removed")),
                    Err(e) => emitter.toast(ToastKind::Error, trf("Remove failed: {}", &[&e])),
                }
                refresh_orders(&emitter);
            }
            MarketCmd::SyncListings { orders, contracts } => {
                let catalog = wfm_catalog::load().inspect_err(|e| log::warn!("catalog for order updates: {e:#}")).ok();
                let mut done = apply_fixes(&emitter, &orders, catalog.as_ref()).len();
                for id in &contracts {
                    match wfm_riven_search::close_auction(id) {
                        Ok(()) => done += 1,
                        Err(e) => emitter.toast(ToastKind::Error, trf("Remove failed: {}", &[&e])),
                    }
                }
                if done > 0 {
                    emitter.toast(ToastKind::Success, trn("Updated {} listing", "Updated {} listings", done as u64, &[&done]));
                }
                refresh_orders(&emitter);
                if !contracts.is_empty() {
                    refresh_auctions(&emitter);
                }
            }
            MarketCmd::Traded { given, received, language } => listings_after_trade(&emitter, &given, &received, language.as_deref()),
            MarketCmd::RivenWeapons => match wfm_riven_search::load_weapons() {
                Ok(w) => emitter.emit(Event::RivenWeapons(Arc::new(w))),
                Err(e) => emitter.toast(ToastKind::Error, trf("Riven weapons unavailable: {}", &[&e])),
            },
            MarketCmd::RivenAuctions(search) => match wfm_riven_search::search_auctions(&search) {
                Ok(auctions) => emitter.emit(Event::RivenAuctions { search, auctions }),
                Err(e) => emitter.toast(ToastKind::Error, trf("Riven search failed: {}", &[&e])),
            },
            MarketCmd::SimilarRivens(query) => match wfm_riven_search::search_similar(&query) {
                Ok(auctions) => emitter.emit(Event::SimilarRivens { query, auctions }),
                Err(e) => emitter.toast(ToastKind::Error, trf("Riven search failed: {}", &[&e])),
            },
            MarketCmd::CreateRivenAuction(listing) => match wfm_riven_search::create_auction(&listing) {
                Ok(_) => {
                    let what = if matches!(listing.kind, wfm_riven_search::ListingKind::Direct { .. }) { tr("for sale") } else { tr("for auction") };
                    emitter.toast(ToastKind::Success, trf("Riven listed {} on warframe.market", &[&what]));
                    // The similar-listings panel then shows it too.
                    let query = wfm_riven_search::SimilarQuery::new(&listing.weapon_slug, listing.attributes.iter().map(|(t, _, p)| (t.as_str(), *p)));
                    if let Ok(auctions) = wfm_riven_search::search_similar(&query) {
                        emitter.emit(Event::SimilarRivens { query, auctions });
                    }
                    refresh_auctions(&emitter);
                }
                Err(e) => emitter.toast(ToastKind::Error, trf("Listing failed: {}", &[&e])),
            },
            MarketCmd::MyAuctions => refresh_auctions(&emitter),
            MarketCmd::UpdateAuction { auction, price, visible } => {
                match wfm_riven_search::update_auction(&auction, price, visible) {
                    Ok(()) => emitter.toast(ToastKind::Success, tr("Contract updated")),
                    Err(e) => emitter.toast(ToastKind::Error, trf("Update failed: {}", &[&e])),
                }
                refresh_auctions(&emitter);
            }
            MarketCmd::ReviewLastTrade => {
                let lines = vec![review_last_trade()];
                emitter.emit(Event::Notice(Panel { title: tr("warframe.market review").to_string(), lines: lines.into_iter().map(Into::into).collect() }));
            }
            MarketCmd::CloseAuction(id) => {
                match wfm_riven_search::close_auction(&id) {
                    Ok(()) => emitter.toast(ToastKind::Success, tr("Contract removed")),
                    Err(e) => emitter.toast(ToastKind::Error, trf("Remove failed: {}", &[&e])),
                }
                refresh_auctions(&emitter);
            }
        }
    }
}

/// Reviews the partner of the last trade EE.log recorded, unless the user
/// already reviewed them; what happened, for the notice.
fn review_last_trade() -> String {
    if wfm_client::session().is_none() {
        return tr("Sign in to warframe.market to leave reviews.").to_string();
    }
    let Some(partner) = TradeLog::load().events.pop().map(|e| e.trade.partner) else {
        return tr("No trade recorded yet.").to_string();
    };
    match wfm_reviews::review_positive(&partner, REVIEW_TEXT) {
        Ok(Outcome::Sent) => trf("Positive review sent to {}.", &[&partner]),
        Ok(Outcome::AlreadyReviewed) => trf("You already reviewed {}.", &[&partner]),
        Ok(Outcome::NoProfile) => trf("{} has no warframe.market profile.", &[&partner]),
        Err(e) => {
            log::warn!("reviewing {partner}: {e:#}");
            trf("Couldn't review {}: {}", &[&partner, &e])
        }
    }
}

/// Applies each fix, toasting the failures; the fixes that went through.
fn apply_fixes<'a>(emitter: &Emitter, fixes: &'a [OrderFix], catalog: Option<&Catalog>) -> Vec<&'a OrderFix> {
    fixes
        .iter()
        .filter(|fix| {
            let bulk = catalog.and_then(|c| c.items.iter().find(|i| i.id == fix.order.item_id)).is_some_and(|i| i.bulk_tradable);
            wfm_orders::apply_fix(fix, bulk).inspect_err(|e| emitter.toast(ToastKind::Error, trf("Update failed: {}", &[e]))).is_ok()
        })
        .collect()
}

/// Updates the user's listings after a trade: what it gave away comes off their
/// sell orders (or closes the riven's contract), what it brought in off their buy
/// orders; an order that runs out is removed. The dialog names items in the
/// game's `language`.
fn listings_after_trade(emitter: &Emitter, given: &[(String, u32)], received: &[(String, u32)], language: Option<&str>) {
    if wfm_client::session().is_none() {
        return;
    }
    let catalog = match wfm_catalog::load() {
        Ok(c) => c,
        Err(e) => return log::warn!("catalog for traded items: {e:#}"),
    };
    let local: HashMap<String, String> = language
        .and_then(relic_rewards::market_language)
        .and_then(|m| wfm_catalog::localized_names(m).inspect_err(|e| log::warn!("item names in {m}: {e:#}")).ok())
        .map(|names| names.into_iter().map(|(unique, name)| (name.to_lowercase(), unique)).collect())
        .unwrap_or_default();
    // Units by warframe.market item id, and the names that aren't market items (rivens).
    let resolve = |items: &[(String, u32)]| {
        let mut units: HashMap<String, u64> = HashMap::new();
        let mut other = Vec::new();
        for (name, count) in items {
            match catalog.by_trade_name(name, &local) {
                Some(item) => *units.entry(item.id.clone()).or_default() += u64::from(*count),
                None => other.push(name.clone()),
            }
        }
        (units, other)
    };
    let ((given, rivens), (received, _)) = (resolve(given), resolve(received));
    if !given.is_empty() || !received.is_empty() {
        orders_after_trade(emitter, &catalog, &given, &received);
    }
    if !rivens.is_empty() {
        contracts_after_trade(emitter, &rivens);
    }
}

/// Takes traded units off the user's orders: `given` off sell orders, `received`
/// off buy orders (units by warframe.market item id).
fn orders_after_trade(emitter: &Emitter, catalog: &Catalog, given: &HashMap<String, u64>, received: &HashMap<String, u64>) {
    let orders = match wfm_orders::my_orders() {
        Ok(o) => o,
        Err(e) => return emitter.toast(ToastKind::Error, trf("Could not load your orders: {}", &[&e])),
    };
    let mut fixes = wfm_orders::traded_orders(&orders, OrderType::Sell, &with_sets(catalog, &orders, OrderType::Sell, given));
    fixes.extend(wfm_orders::traded_orders(&orders, OrderType::Buy, &with_sets(catalog, &orders, OrderType::Buy, received)));
    if fixes.is_empty() {
        return;
    }
    for fix in apply_fixes(emitter, &fixes, Some(catalog)) {
        let name = catalog.items.iter().find(|i| i.id == fix.order.item_id).map_or_else(|| fix.order.item_id.clone(), |i| tr_any(&i.name));
        let text = match (fix.order.order_type, fix.quantity) {
            (OrderType::Sell, 0) => trf("Traded: removed your sell order for {}", &[&name]),
            (OrderType::Buy, 0) => trf("Traded: removed your buy order for {}", &[&name]),
            (OrderType::Sell, left) => trf("Traded: your sell order for {0} now lists {1}", &[&name, &left]),
            (OrderType::Buy, left) => trf("Traded: your buy order for {0} now lists {1}", &[&name, &left]),
        };
        emitter.toast(ToastKind::Success, text);
    }
    refresh_orders(emitter);
}

/// Traded `units` with the whole sets among them counted as the set, for the sets
/// the user has an order of `kind` for (the dialog names a set's parts, not the
/// set). Only items with no order of their own are looked up, one set each.
fn with_sets(catalog: &Catalog, orders: &[wfm_orders::Order], kind: OrderType, units: &HashMap<String, u64>) -> HashMap<String, u64> {
    let mut units = units.clone();
    let listed = |id: &str| orders.iter().any(|o| o.order_type == kind && o.item_id == id);
    let item = |id: &str| catalog.items.iter().find(|i| i.id == id);
    if !orders.iter().any(|o| o.order_type == kind && item(&o.item_id).is_some_and(|i| i.is_set())) {
        return units;
    }
    let mut looked_up = HashSet::new();
    let unlisted: Vec<String> = units.keys().filter(|id| !listed(id)).cloned().collect();
    for id in unlisted {
        let Some(part) = item(&id).filter(|i| !i.is_set() && !looked_up.contains(&id)) else { continue };
        match wfm_catalog::item_set(&part.slug) {
            Ok(set) => {
                looked_up.extend(set.iter().map(|m| m.id.clone()));
                if set.iter().any(|m| m.root && listed(&m.id)) {
                    wfm_orders::fold_set(&mut units, &set);
                }
            }
            Err(e) => log::warn!("set of {}: {e:#}", part.slug),
        }
    }
    units
}

/// Closes the contracts of the rivens a trade gave away (by the names the
/// dialog shows).
fn contracts_after_trade(emitter: &Emitter, names: &[String]) {
    let Some(profile) = wfm_client::session().and_then(|s| s.slug.or(s.ingame_name)) else { return };
    let auctions = match wfm_riven_search::my_auctions(&profile) {
        Ok(list) => list,
        Err(e) => return emitter.toast(ToastKind::Error, trf("Could not load your riven contracts: {}", &[&e])),
    };
    let mut closed = false;
    for name in names {
        let Some(auction) = wfm_riven_search::traded_auction(&auctions, name) else {
            log::info!("traded {name:?}: no warframe.market item or riven contract by that name");
            continue;
        };
        match wfm_riven_search::close_auction(&auction.id) {
            Ok(()) => {
                closed = true;
                emitter.toast(ToastKind::Success, trf("Traded: closed your riven contract for {}", &[&name]));
            }
            Err(e) => emitter.toast(ToastKind::Error, trf("Remove failed: {}", &[&e])),
        }
    }
    if closed {
        refresh_auctions(emitter);
    }
}

/// The user's open riven listings, by their warframe.market profile.
fn refresh_auctions(emitter: &Emitter) {
    let Some(profile) = wfm_client::session().and_then(|s| s.slug.or(s.ingame_name)) else { return };
    match wfm_riven_search::my_auctions(&profile) {
        Ok(list) => emitter.emit(Event::MyAuctions(list)),
        Err(e) => emitter.toast(ToastKind::Error, trf("Could not load your riven contracts: {}", &[&e])),
    }
}

fn refresh_orders(emitter: &Emitter) {
    if wfm_client::session().is_none() {
        return;
    }
    match wfm_orders::my_orders() {
        Ok(orders) => emitter.emit(Event::MyOrders(orders)),
        Err(e) => {
            emitter.toast(ToastKind::Error, trf("Could not load your orders: {}", &[&e]));
            emitter.emit(Event::Session(wfm_client::session()));
        }
    }
}
