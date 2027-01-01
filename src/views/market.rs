//! Market (original: `src/views/MarketView.svelte`, `src/components/market/*`).

use egui::{Align, FontId, Layout, Margin, RichText, Stroke, Ui, vec2};
use std::collections::HashMap;

use fluffyframe_core::services::{full_sets, rivens};
use fluffyframe_core::services::wfm_orders::{self, OrderFix, OrderType};
use fluffyframe_core::services::wfm_presence as rivens_presence;
use fluffyframe_core::services::wfm_riven_search as rivens_wfm;
use fluffyframe_core::services::wfm_catalog::CatalogItem;
use fluffyframe_core::services::wfm_stats_price::Variant;

use crate::components::order_book::{Action, BookItem, OrderBook};
use crate::components::ui as kit;
use crate::ipc::{Backend, MarketCmd, PresenceCmd};
use crate::stores::{self, AppState};
use crate::theme::{self, *};
use crate::i18n::{tr, tr_any, trf, trn};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Tab {
    #[default]
    Sell,
    Buy,
    Contracts,
    Browse,
}

#[derive(Default)]
pub struct MarketView {
    tab: Tab,
    email: String,
    password: String,
    search: String,
    looked_up: Option<String>,
    edits: HashMap<String, u32>,
    /// Pending batch sizes of the user's bulk orders, by order id.
    per_trade_edits: HashMap<String, u32>,
    requested_orders: bool,
    /// The inventory sync awaiting confirmation: each change, and whether to make it.
    sync: Option<Vec<(SyncChange, bool)>>,
    /// The looked-up item's order book (Browse).
    order_book: OrderBook,
}

/// A listing the inventory no longer covers.
enum SyncChange {
    /// A sell order cut down to what is owned.
    Order(OrderFix),
    /// A riven contract whose riven is gone (sold or rerolled), to close.
    Contract(rivens_wfm::RivenAuction),
}

/// Catalog matches listed in Browse.
const LOOKUP_LIMIT: usize = 100;
/// A lookup row's height (32px thumbnail and padding), and the gap between rows.
const LOOKUP_ROW_H: f32 = 44.0;
const LOOKUP_GAP: f32 = 3.0;

impl MarketView {
    pub fn ui(&mut self, ui: &mut Ui, state: &mut AppState, backend: &Backend) {
        ui.horizontal(|ui| {
            kit::page_title(ui, tr("Market"), None);
            if let Some(s) = &state.session {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if kit::ghost_button(ui, tr("Sign out")).clicked() {
                        backend.market(MarketCmd::SignOut);
                    }
                    if kit::ghost_button(ui, tr("⟳ Refresh")).clicked() {
                        backend.market(MarketCmd::MyOrders);
                        backend.market(MarketCmd::MyAuctions);
                    }
                    let mut auto = stores::settings(backend).wfm_auto_status;
                    if ui
                        .checkbox(&mut auto, tr("In game while Warframe runs"))
                        .on_hover_text(tr("In game once you log in to Warframe, your status back when it closes, and Invisible when FluffyFrame quits"))
                        .changed()
                    {
                        stores::update_settings(backend, |s| s.wfm_auto_status = auto);
                    }
                    status_picker(ui, state.wfm_status, backend);
                    ui.label(RichText::new(trf("Signed in as {}", &[&s.ingame_name.as_deref().unwrap_or("?")])).color(TEXT_SECONDARY()));
                });
            }
        });
        let contracts = if state.session.is_some() { trf("Riven Contracts ({})", &[&state.my_auctions.len()]) } else { tr("Riven Contracts").into() };
        kit::tabs(
            ui,
            &mut self.tab,
            &[(Tab::Sell, tr(tr("Sell Orders")).into()), (Tab::Buy, tr(tr("Buy Orders")).into()), (Tab::Contracts, contracts), (Tab::Browse, tr(tr("Browse")).into())],
        );
        match self.tab {
            Tab::Browse => self.browse(ui, state, backend),
            Tab::Sell | Tab::Buy | Tab::Contracts => {
                if state.session.is_none() {
                    self.sign_in(ui, backend);
                } else {
                    if !self.requested_orders {
                        self.requested_orders = true;
                        backend.market(MarketCmd::MyOrders);
                        backend.market(MarketCmd::MyAuctions);
                    }
                    // Weapon names and images for the contracts, and their weapons for the sync.
                    if (self.tab == Tab::Contracts || !state.my_auctions.is_empty()) && state.riven_weapons.is_none() && !state.riven_weapons_requested {
                        state.riven_weapons_requested = true;
                        backend.market(MarketCmd::RivenWeapons);
                    }
                    self.sync_bar(ui, state, backend);
                    match self.tab {
                        Tab::Contracts => self.contracts(ui, state, backend),
                        Tab::Sell => self.orders(ui, state, backend, OrderType::Sell),
                        _ => self.orders(ui, state, backend, OrderType::Buy),
                    }
                }
            }
        }
    }

    fn sign_in(&mut self, ui: &mut Ui, backend: &Backend) {
        if self.email.is_empty()
            && let Some(e) = stores::settings(backend).wfm_email
        {
            self.email = e;
        }
        ui.add_space(12.0);
        ui.vertical_centered(|ui| {
            ui.set_max_width(560.0);
            kit::card(ui, |ui| {
                ui.set_width(530.0);
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ui.add(egui::Image::new(crate::assets::view_icon(crate::views::ViewName::Market)).tint(ACCENT()).fit_to_exact_size(vec2(30.0, 30.0)));
                    ui.label(RichText::new(tr("Warframe.market")).font(FontId::new(24.0, theme::display_bold())));
                    ui.label(RichText::new(tr("Sign in with your email & password.")).family(theme::body_strong()).size(13.0));
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        ui.label(RichText::new(tr("Steam/Discord users: add a password in your")).size(13.0).color(TEXT_SECONDARY()));
                        ui.hyperlink_to(tr("WFM account settings"), "https://warframe.market/settings/account");
                        ui.label(RichText::new(tr("first.")).size(13.0).color(TEXT_SECONDARY()));
                    });
                    ui.add_space(10.0);
                    ui.label(tr("Email"));
                    ui.add(egui::TextEdit::singleline(&mut self.email).hint_text(tr("you@example.com")).desired_width(f32::INFINITY).margin(Margin::symmetric(10, 8)));
                    ui.add_space(6.0);
                    ui.label(tr("Password"));
                    let pw = ui.add(egui::TextEdit::singleline(&mut self.password).password(true).hint_text("········").desired_width(f32::INFINITY).margin(Margin::symmetric(10, 8)));
                    ui.add_space(10.0);
                    let enter = pw.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let clicked = ui
                        .add_sized(
                            [ui.available_width(), 36.0],
                            egui::Button::new(RichText::new(tr("Sign In")).family(theme::body_strong()).color(TEXT_ON_ACCENT())).fill(ACCENT()).stroke(Stroke::NONE),
                        )
                        .clicked();
                    if (clicked || enter) && !self.email.trim().is_empty() && !self.password.is_empty() {
                        let email = self.email.trim().to_string();
                        backend.market(MarketCmd::SignIn { email: email.clone(), password: std::mem::take(&mut self.password) });
                        stores::update_settings(backend, |s| s.wfm_email = Some(email));
                    }
                    ui.add_space(4.0);
                    ui.label(RichText::new(tr("The password goes to warframe.market once and is never stored.")).size(11.5).color(TEXT_MUTED()));
                });
            });
        });
    }

    fn orders(&mut self, ui: &mut Ui, state: &AppState, backend: &Backend, kind: OrderType) {
        let catalog = state.catalog.clone();
        let list: Vec<_> = state.my_orders.iter().filter(|o| o.order_type == kind).collect();
        if list.is_empty() {
            kit::empty(ui, tr("No orders"), tr("List items from the Inventory, or with Bulk Sell."));
            return;
        }
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for o in list {
                let item = catalog.as_ref().and_then(|c| c.items.iter().find(|i| i.id == o.item_id));
                kit::card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        kit::remote_image(ui, item.and_then(|i| i.thumb_url()).as_deref(), vec2(40.0, 40.0));
                        ui.vertical(|ui| {
                            let name = item.map(|i| tr_any(&i.name)).unwrap_or_else(|| o.item_id.clone());
                            let variant = o.variant().label();
                            ui.label(RichText::new(if variant.is_empty() { name } else { format!("{name}  ({variant})") }).family(theme::body_strong()).size(15.0));
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(trf("Qty {}", &[&o.quantity])).size(12.0).color(TEXT_SECONDARY()));
                                if let Some(i) = item {
                                    ui.label(RichText::new(tr("48h avg")).size(12.0).color(TEXT_MUTED()));
                                    kit::plat(ui, state.price(&i.slug, o.variant()), 12.0);
                                }
                                if !o.visible {
                                    kit::pill(ui, tr("Hidden"), WARNING());
                                }
                            });
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if kit::ghost_button(ui, tr("Remove")).clicked() {
                                backend.market(MarketCmd::DeleteOrder(o.id.clone()));
                            }
                            // Bulk orders name their batch size on every update.
                            let bulk = item.is_some_and(|i| i.bulk_tradable);
                            let vis_label = if o.visible { tr("Hide") } else { tr("Show") };
                            if kit::ghost_button(ui, vis_label).clicked() {
                                let per_trade = bulk.then_some(o.per_trade);
                                backend.market(MarketCmd::UpdateOrder { id: o.id.clone(), platinum: o.platinum, quantity: o.quantity, per_trade, visible: !o.visible });
                            }
                            let price = self.edits.entry(o.id.clone()).or_insert(o.platinum);
                            let batch = self.per_trade_edits.entry(o.id.clone()).or_insert(o.per_trade);
                            if (*price != o.platinum || *batch != o.per_trade) && kit::primary_button(ui, tr(" Save ")).clicked() {
                                let per_trade = bulk.then_some(*batch);
                                backend.market(MarketCmd::UpdateOrder { id: o.id.clone(), platinum: *price, quantity: o.quantity, per_trade, visible: o.visible });
                            }
                            // Right to left: reads "18 p / 6", the price of one batch.
                            if bulk {
                                ui.add(egui::DragValue::new(batch).range(1..=o.quantity.max(1)).prefix("/ ")).on_hover_text(tr("Units per trade"));
                            }
                            ui.add(egui::DragValue::new(price).range(1..=100_000).suffix(" p"));
                        });
                    });
                });
                ui.add_space(6.0);
            }
        });
    }

    /// Above the user's listings: the inventory sync, and whether trades update them.
    fn sync_bar(&mut self, ui: &mut Ui, state: &AppState, backend: &Backend) {
        ui.horizontal(|ui| {
            let ready = state.inventory.is_some() && state.db.is_some() && state.catalog.is_some();
            let sync = ui
                .add_enabled_ui(ready, |ui| kit::ghost_button(ui, tr("Sync with inventory")))
                .inner
                .on_hover_text(tr("Record sell orders as sold, and close riven contracts, for what your inventory no longer holds"))
                .on_disabled_hover_text(tr("Load your inventory first"));
            if sync.clicked() {
                self.sync = uncovered_listings(state).map(|changes| changes.into_iter().map(|c| (c, true)).collect());
            }
            let mut follow = stores::settings(backend).wfm_orders_follow_trades;
            if ui
                .checkbox(&mut follow, tr("Update listings after trades"))
                .on_hover_text(tr("Items you give away are recorded as sold on your sell orders and close their riven contracts, items you receive as bought on your buy orders"))
                .changed()
            {
                stores::update_settings(backend, |s| s.wfm_orders_follow_trades = follow);
            }
        });
        ui.add_space(6.0);
        self.sync_dialog(ui, state, backend);
    }

    /// Lists the changes the inventory sync would make, to confirm.
    fn sync_dialog(&mut self, ui: &mut Ui, state: &AppState, backend: &Backend) {
        let Some(changes) = &mut self.sync else { return };
        let mut apply = false;
        let mut close = false;
        egui::Modal::new(egui::Id::unique("order-sync")).show(ui.ctx(), |ui| {
            ui.set_width(520.0);
            ui.label(RichText::new(tr("Sync with inventory")).font(FontId::new(24.0, theme::display_bold())));
            if changes.is_empty() {
                ui.label(tr("Your sell orders and riven contracts match your inventory."));
                close = ui.button(tr("Close")).clicked();
                return;
            }
            ui.label(RichText::new(tr("These listings are no longer covered by your inventory. Missing units are recorded as sold on warframe.market. Uncheck any you want to keep.")).color(TEXT_SECONDARY()));
            egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                egui::Grid::new("order-sync-grid").striped(true).num_columns(3).show(ui, |ui| {
                    for (change, include) in changes.iter_mut() {
                        ui.checkbox(include, "");
                        let (name, quantity) = match change {
                            SyncChange::Order(fix) => {
                                let o = &fix.order;
                                let name = state.catalog.as_ref().and_then(|c| c.items.iter().find(|i| i.id == o.item_id)).map_or_else(|| o.item_id.clone(), |i| tr_any(&i.name));
                                let variant = o.variant().label();
                                (if variant.is_empty() { name } else { format!("{name}  ({variant})") }, Some((o.quantity, fix.quantity)))
                            }
                            SyncChange::Contract(a) => (format!("{} {}", contract_weapon(state, a), capitalize(&a.name)), None),
                        };
                        ui.label(name);
                        match quantity {
                            Some((from, to)) if to > 0 => ui.label(RichText::new(trf("Qty {0} → {1}", &[&from, &to])).color(WARNING())),
                            _ => ui.label(RichText::new(tr("Remove")).color(NEGATIVE())),
                        };
                        ui.end_row();
                    }
                });
            });
            let n = changes.iter().filter(|(_, include)| *include).count();
            ui.horizontal(|ui| {
                apply = n > 0 && kit::primary_button(ui, &trn("  Apply {} change  ", "  Apply {} changes  ", n as u64, &[&n])).clicked();
                close = kit::ghost_button(ui, tr("Cancel")).clicked();
            });
        });
        if apply {
            let (mut orders, mut contracts) = (Vec::new(), Vec::new());
            for (change, include) in changes.drain(..) {
                match change {
                    _ if !include => {}
                    SyncChange::Order(fix) => orders.push(fix),
                    SyncChange::Contract(a) => contracts.push(a.id),
                }
            }
            backend.market(MarketCmd::SyncListings { orders, contracts });
        }
        if apply || close {
            self.sync = None;
        }
    }

    /// The user's open riven listings: price, visibility, remove.
    fn contracts(&mut self, ui: &mut Ui, state: &AppState, backend: &Backend) {
        if state.my_auctions.is_empty() {
            kit::empty(ui, tr("No riven contracts"), tr("List a riven from its detail window in Rivens."));
            return;
        }
        let labels: std::collections::HashMap<&str, String> = rivens_wfm::stat_options().into_iter().collect();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            for a in &state.my_auctions {
                let weapon = state.riven_weapons.as_ref().and_then(|w| w.weapons.iter().find(|x| x.slug == a.weapon_slug));
                let image = weapon.and_then(|w| w.game_ref.as_deref()).and_then(|g| state.db.as_ref()?.image_url(g));
                kit::card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        kit::remote_image(ui, image.as_deref(), vec2(40.0, 40.0));
                        ui.vertical(|ui| {
                            let weapon_name = weapon.map_or_else(|| a.weapon_slug.clone(), |w| tr_any(&w.name));
                            ui.label(RichText::new(format!("{weapon_name} {}", capitalize(&a.name))).family(theme::body_strong()).size(15.0));
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                for (attr, value, positive) in &a.attributes {
                                    let label = labels.get(attr.as_str()).cloned().unwrap_or_else(|| attr.replace('_', " "));
                                    let color = if *positive { POSITIVE() } else { NEGATIVE() };
                                    ui.label(RichText::new(format!("{} {label}", attribute_value(attr, *value))).size(12.5).color(color));
                                }
                            });
                            ui.horizontal(|ui| {
                                if a.direct_sell {
                                    kit::pill(ui, tr("Direct sale"), INFO());
                                } else {
                                    kit::pill(ui, tr("Auction"), ACCENT());
                                    let bid = a.top_bid.map_or(tr("no bids").to_string(), |b| trf("top bid {} p", &[&b]));
                                    ui.label(RichText::new(bid).size(12.0).color(TEXT_SECONDARY()));
                                    if let Some(b) = a.buyout.filter(|_| !a.direct_sell) {
                                        ui.label(RichText::new(trf("buyout {} p", &[&b])).size(12.0).color(TEXT_SECONDARY()));
                                    }
                                }
                                let meta = trn("Rank {} · MR {} · {} reroll", "Rank {} · MR {} · {} rerolls", (a.rerolls) as u64, &[&a.mod_rank, &a.mastery, &a.rerolls]);
                                ui.label(RichText::new(meta).size(12.0).color(TEXT_MUTED()));
                                if !a.visible {
                                    kit::pill(ui, tr("Hidden"), WARNING());
                                }
                                if a.private {
                                    kit::pill(ui, tr("Private"), WARNING());
                                }
                            });
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if kit::ghost_button(ui, tr("Remove")).clicked() {
                                backend.market(MarketCmd::CloseAuction(a.id.clone()));
                            }
                            let current = a.price().unwrap_or(0);
                            let vis_label = if a.visible { tr("Hide") } else { tr("Show") };
                            if kit::ghost_button(ui, vis_label).clicked() {
                                backend.market(MarketCmd::UpdateAuction { auction: Box::new(a.clone()), price: current, visible: !a.visible });
                            }
                            if kit::ghost_button(ui, tr("Open")).on_hover_text(a.url()).clicked() {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(a.url()));
                            }
                            // A direct sale's price, an auction's starting bid.
                            let base = if a.direct_sell { current } else { a.starting.unwrap_or(current) };
                            let price = self.edits.entry(a.id.clone()).or_insert(base);
                            if *price != base && kit::primary_button(ui, tr(" Save ")).clicked() {
                                backend.market(MarketCmd::UpdateAuction { auction: Box::new(a.clone()), price: *price, visible: a.visible });
                            }
                            ui.add(egui::DragValue::new(price).range(1..=100_000).suffix(" p"))
                                .on_hover_text(if a.direct_sell { tr("Price") } else { tr("Starting bid") });
                        });
                    });
                });
                ui.add_space(6.0);
            }
        });
    }

    /// Catalog lookup: search results on the left, the picked item's order
    /// book filling the rest, as the Inventory's market panel.
    fn browse(&mut self, ui: &mut Ui, state: &mut AppState, backend: &Backend) {
        let Some(catalog) = state.catalog.clone() else {
            ui.spinner();
            return;
        };
        let mut picked = None;
        egui::Panel::left("market-lookup")
            .resizable(false)
            .exact_size(320.0)
            .frame(egui::Frame::new().inner_margin(Margin { left: 0, right: 12, top: 0, bottom: 0 }))
            .show(ui, |ui| {
                let search = kit::search(ui, &mut self.search, tr("Look up any item..."), ui.available_width());
                ui.add_space(6.0);
                let hits = catalog.search(&self.search, LOOKUP_LIMIT, tr_any);
                // Enter opens the best match.
                if search.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    picked = hits.first().map(|i| i.slug.clone());
                }
                if self.search.trim().len() < 2 {
                    ui.label(RichText::new(tr("Type at least two letters.")).size(12.5).color(TEXT_MUTED()));
                    return;
                }
                if hits.is_empty() {
                    ui.label(RichText::new(tr("No items match.")).size(12.5).color(TEXT_MUTED()));
                    return;
                }
                ui.spacing_mut().item_spacing.y = LOOKUP_GAP;
                // Only the rows in view are built, so only their thumbnails load.
                egui::ScrollArea::vertical().id_salt("market-lookup").auto_shrink(false).show_rows(ui, LOOKUP_ROW_H, hits.len(), |ui, range| {
                    for item in &hits[range] {
                        if lookup_row(ui, state, item, self.looked_up.as_deref() == Some(&item.slug)).clicked() {
                            picked = Some(item.slug.clone());
                        }
                    }
                });
            });
        kit::beside_left_panel(ui, |ui| {
            if let Some(item) = picked.and_then(|s| catalog.by_slug(&s)) {
                self.looked_up = Some(item.slug.clone());
                self.order_book.select(backend, &item.slug, item.default_variant());
            }

            let Some(item) = self.looked_up.as_ref().and_then(|s| catalog.by_slug(s)) else {
                kit::empty(ui, tr("Item lookup"), tr("Search the warframe.market catalog to see live orders."));
                return;
            };
            // Details for items the game data knows (the item modal reads it).
            let details = item.game_ref.as_deref().filter(|r| state.db.as_ref().is_some_and(|db| db.get(r).is_some())).map(str::to_string);
            let image = item.thumb_url();
            let book = BookItem {
                slug: Some(&item.slug),
                name: &item.name,
                image: image.as_deref(),
                variant: item.default_variant(),
                max_rank: item.max_rank,
                details: details.is_some(),
            };
            let shown: &AppState = state;
            let subtitle = |ui: &mut Ui, variant: Variant| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let label = variant.label();
                if !label.is_empty() {
                    ui.label(RichText::new(format!("{label} ·")).size(11.5).color(TEXT_MUTED()));
                }
                ui.label(RichText::new(tr("48h average")).size(11.5).color(TEXT_MUTED()));
                kit::plat(ui, shown.price(&item.slug, variant), 11.5);
                if item.ducats.is_some() {
                    kit::ducats(ui, item.ducats, 11.5);
                }
            };
            match self.order_book.show(ui, shown, backend, book, subtitle) {
                Some(Action::Close) => self.looked_up = None,
                Some(Action::Details) => state.open_item(details.unwrap_or_default()),
                None => {}
            }
            self.order_book.dialog(ui, state, backend);
        });
    }
}

/// The user's listings the inventory no longer covers; `None` until the
/// inventory, game data and catalog are loaded.
///
/// Sell orders are cut to what is owned. Items count in every rank and
/// refinement, and sets as the complete tradable sets the parts make; an order
/// for a set the game data doesn't build is left alone. Riven contracts close
/// when no owned riven has their weapon and generated name (rerolling renames
/// it); they wait for the market's weapon list to load.
fn uncovered_listings(state: &AppState) -> Option<Vec<SyncChange>> {
    let (inv, db, catalog) = (state.inventory.as_ref()?, state.db.as_ref()?, state.catalog.as_ref()?);
    let mut owned: HashMap<&str, u64> = HashMap::new();
    for row in &state.rows {
        if let Some(slug) = &row.wfm_slug {
            *owned.entry(slug).or_default() += row.count;
        }
    }
    let sets: HashMap<String, u64> = full_sets::every_set(inv, db, catalog).into_iter().filter_map(|s| Some((s.slug?, s.tradable_complete))).collect();
    let items: HashMap<&str, &CatalogItem> = catalog.items.iter().map(|i| (i.id.as_str(), i)).collect();
    let orders = wfm_orders::excess_sell_orders(&state.my_orders, |id| {
        let item = items.get(id)?;
        if item.is_set() { sets.get(&item.slug).copied() } else { Some(owned.get(item.slug.as_str()).copied().unwrap_or(0)) }
    });
    let mut changes: Vec<SyncChange> = orders.into_iter().map(SyncChange::Order).collect();
    if let Some(weapons) = &state.riven_weapons {
        // Each riven by weapon and name, and by the name a pending reroll would give it.
        let named: Vec<(String, Option<String>)> = inv
            .rivens
            .iter()
            .flat_map(|r| std::iter::once(r).chain(r.pending.as_deref()))
            .filter_map(|r| Some((r.weapon.as_ref()?.to_lowercase(), rivens::decode(r, &db.rivens, None).map(|d| d.suffix.to_lowercase()))))
            .collect();
        changes.extend(rivens_wfm::unowned_auctions(&state.my_auctions, weapons, &named).into_iter().map(SyncChange::Contract));
    }
    Some(changes)
}

/// A contract's weapon name, or its slug before the weapon list loads.
fn contract_weapon(state: &AppState, auction: &rivens_wfm::RivenAuction) -> String {
    let weapon = state.riven_weapons.as_ref().and_then(|w| w.weapons.iter().find(|x| x.slug == auction.weapon_slug));
    weapon.map_or_else(|| auction.weapon_slug.clone(), |w| tr_any(&w.name))
}

/// The warframe.market status, as a dropdown that sets it.
fn status_picker(ui: &mut Ui, current: Option<rivens_presence::WfmStatus>, backend: &Backend) {
    use crate::components::status_bar::wfm_status_color;
    let text = |s: Option<rivens_presence::WfmStatus>| {
        RichText::new(format!("● {}", s.map_or(tr("Status…"), |s| tr(s.label())))).color(wfm_status_color(s))
    };
    egui::ComboBox::from_id_salt("wfm-status").width(110.0).selected_text(text(current)).show_ui(ui, |ui| {
        for s in rivens_presence::WfmStatus::ALL {
            if ui.selectable_label(current == Some(s), text(Some(s))).clicked() && current != Some(s) {
                backend.presence(PresenceCmd::Set(s));
            }
        }
    });
}

/// "crita-visicron" → "Crita-visicron".
fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// A warframe.market attribute value as the card prints it: faction damage as
/// a multiplier, flat stats without "%".
fn attribute_value(attr: &str, value: f64) -> String {
    let v = format!("{value:.2}");
    let v = v.trim_end_matches('0').trim_end_matches('.');
    if attr.starts_with("damage_vs_") || attr.starts_with("damage_to_") {
        return format!("x{v}");
    }
    let sign = if value >= 0.0 { "+" } else { "" };
    let unit = if matches!(attr, "punch_through" | "range" | "combo_duration") { "" } else { "%" };
    format!("{sign}{v}{unit}")
}

/// A catalog match in the Browse list: thumbnail, name, and what kind of item it is.
fn lookup_row(ui: &mut Ui, state: &AppState, item: &CatalogItem, selected: bool) -> egui::Response {
    let fill = if selected { alpha(ACCENT(), 0.10) } else { BG_WELL() };
    let stroke = if selected { alpha(ACCENT(), 0.6) } else { egui::Color32::TRANSPARENT };
    let frame = egui::Frame::new().fill(fill).stroke(Stroke::new(1.0, stroke)).corner_radius(RADIUS_SM()).inner_margin(Margin::same(6)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.set_height(LOOKUP_ROW_H - 12.0);
        ui.horizontal(|ui| {
            kit::remote_image(ui, item.thumb_url().as_deref(), vec2(32.0, 32.0));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.add(egui::Label::new(RichText::new(tr_any(&item.name)).family(theme::body_strong()).size(13.0)).truncate());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if let Some(p) = state.price(&item.slug, item.default_variant()) {
                        kit::plat(ui, Some(p), 11.0);
                    }
                    if item.ducats.is_some() {
                        kit::ducats(ui, item.ducats, 11.0);
                    }
                    if let Some(max) = item.max_rank.filter(|m| *m > 0) {
                        ui.label(RichText::new(trf("Max rank {}", &[&max])).size(11.0).color(TEXT_MUTED()));
                    }
                });
            });
        });
    });
    ui.interact(frame.response.rect, ui.scope_id().with(("lookup", &item.slug)), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand)
}
