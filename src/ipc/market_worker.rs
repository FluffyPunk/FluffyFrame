//! warframe.market account and lookups (original: `ipc/wfmIpc.ts`, `ipc/rivensIpc.ts`).

use std::sync::Arc;

use crossbeam_channel::Receiver;
use fluffyframe_core::services::wfm_orders::{self, NewOrder};
use fluffyframe_core::services::wfm_stats_price::Variant;
use fluffyframe_core::services::trade_tracker::TradeLog;
use fluffyframe_core::services::wfm_reviews::{self, Outcome};
use fluffyframe_core::services::{wfm_catalog, wfm_client, wfm_riven_search, wfm_statistics};
use fluffyframe_overlay::overlay::Panel;

use super::{Emitter, Event, ToastKind};
use crate::i18n::{tr, trf, trn};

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
    RivenWeapons,
    RivenAuctions(String),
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
            MarketCmd::RivenWeapons => match wfm_riven_search::load_weapons() {
                Ok(w) => emitter.emit(Event::RivenWeapons(Arc::new(w))),
                Err(e) => emitter.toast(ToastKind::Error, trf("Riven weapons unavailable: {}", &[&e])),
            },
            MarketCmd::RivenAuctions(slug) => match wfm_riven_search::search_auctions(&slug) {
                Ok(auctions) => emitter.emit(Event::RivenAuctions { slug, auctions }),
                Err(e) => emitter.toast(ToastKind::Error, trf("Riven search failed: {}", &[&e])),
            },
            MarketCmd::CreateRivenAuction(listing) => match wfm_riven_search::create_auction(&listing) {
                Ok(_) => {
                    let what = if matches!(listing.kind, wfm_riven_search::ListingKind::Direct { .. }) { tr("for sale") } else { tr("for auction") };
                    emitter.toast(ToastKind::Success, trf("Riven listed {} on warframe.market", &[&what]));
                    // The similar-listings panel then shows it too.
                    if let Ok(auctions) = wfm_riven_search::search_auctions(&listing.weapon_slug) {
                        emitter.emit(Event::RivenAuctions { slug: listing.weapon_slug.clone(), auctions });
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
