//! An item's warframe.market order book: best prices, filters, every listing,
//! and Post WTS/WTB (original: `InventoryOrderBookPanel.svelte`). Shown beside
//! the Inventory grid and the Market lookup list.

use std::collections::HashSet;

use egui::{FontId, Margin, RichText, Stroke, Ui, vec2};
use fluffyframe_core::services::wfm_orders::{NewOrder, Order, OrderType, TopOrders, status_rank};
use fluffyframe_core::services::wfm_stats_price::Variant;

use crate::components::format::compact;
use crate::components::price_chart::PriceChart;
use crate::components::ui as kit;
use crate::i18n::{tr, tr_any, trf};
use crate::ipc::{Backend, MarketCmd, PriceCmd};
use crate::stores::AppState;
use crate::theme::{self, *};

/// Orders listed per side at first, and added per "Show more".
const ORDERS_STEP: usize = 30;

/// Below this much room left under the controls (about four orders), the list
/// is laid out inline and the whole card scrolls instead.
const MIN_LIST_HEIGHT: f32 = 130.0;

/// The item the book is for.
pub struct BookItem<'a> {
    /// `None`: not on warframe.market, the panel says so.
    pub slug: Option<&'a str>,
    pub name: &'a str,
    pub image: Option<&'a str>,
    /// Pool shown unless the rank toggle overrides it.
    pub variant: Variant,
    pub max_rank: Option<u32>,
    /// Offer a Details button (an item the game data knows).
    pub details: bool,
}

/// The panel's two tabs, as on the site's item page.
#[derive(Clone, Copy, PartialEq, Eq)]
enum BookTab {
    Listings,
    Statistics,
}

/// What the owner of the panel should do after this frame.
pub enum Action {
    Close,
    Details,
}

/// A listing being posted from the panel, confirmed in [`OrderBook::dialog`].
struct OrderDraft {
    order_type: OrderType,
    item_id: String,
    name: String,
    variant: Variant,
    /// A ranked item's top rank: the dialog then lets the rank be set.
    max_rank: Option<u32>,
    platinum: u32,
    quantity: u32,
    per_trade: Option<u32>,
}

pub struct OrderBook {
    online_only: bool,
    /// The site's rank filter for ranked items: maxed only, or every rank.
    maxed: bool,
    /// The side listed (and charted in Listing stats), as the site's WTS/WTB toggle.
    side: OrderType,
    sort_by_reputation: (bool, bool),
    /// Sell and buy orders listed ("Show more" adds [`ORDERS_STEP`]), for the
    /// book under `orders_key`.
    orders_shown: (usize, usize),
    orders_key: String,
    /// Full order books (offline users included) already asked for, by key.
    all_orders_requested: HashSet<String>,
    draft: Option<OrderDraft>,
    tab: BookTab,
    chart: PriceChart,
    /// Items whose trading tax was already asked for.
    tax_requested: HashSet<String>,
}

impl Default for OrderBook {
    fn default() -> Self {
        Self {
            online_only: true,
            maxed: false,
            side: OrderType::Sell,
            sort_by_reputation: (false, false),
            orders_shown: (ORDERS_STEP, ORDERS_STEP),
            orders_key: String::new(),
            all_orders_requested: HashSet::new(),
            draft: None,
            tab: BookTab::Listings,
            chart: PriceChart::default(),
            tax_requested: HashSet::new(),
        }
    }
}

/// "12p", "0.5p", "0.83p": whole numbers plain, fractions to two decimals.
pub fn plat_text(p: f64) -> String {
    if p.fract() == 0.0 || p >= 10.0 {
        format!("{p:.0}p")
    } else {
        format!("{}p", format!("{p:.2}").trim_end_matches('0').trim_end_matches('.'))
    }
}

fn side_orders(book: &TopOrders, side: OrderType) -> &[Order] {
    match side {
        OrderType::Sell => &book.sell,
        OrderType::Buy => &book.buy,
    }
}

/// A seller's status in the order list: a small outlined capsule, lighter than
/// `kit::pill` so the user name keeps its room (original: `.order-vis`).
fn status_pill(ui: &mut Ui, text: &str, color: egui::Color32) {
    egui::Frame::new()
        .stroke(Stroke::new(1.0, alpha(color, 0.6)))
        .corner_radius(8)
        .inner_margin(Margin::symmetric(5, 0))
        .show(ui, |ui| ui.label(RichText::new(text).size(9.0).color(color)));
}

impl OrderBook {
    /// A new item is shown: back to its own pool, and its price and listings asked for.
    pub fn select(&mut self, backend: &Backend, slug: &str, variant: Variant) {
        self.maxed = false;
        self.chart.reset();
        backend.prices(PriceCmd::Request(vec![(slug.to_string(), variant)]));
        backend.market(MarketCmd::TopOrders { slug: slug.to_string(), variant });
    }

    /// Whether the Statistics tab is shown: its charts want a wider panel.
    pub fn wide(&self) -> bool {
        self.tab == BookTab::Statistics
    }

    /// The orders listed: a ranked item's maxed ones or all of them (`None`),
    /// else the item's own pool.
    fn listed(&self, item: &BookItem) -> Option<Variant> {
        match item.max_rank.filter(|m| *m > 0) {
            Some(max) if self.maxed => Some(Variant::Rank(max)),
            Some(_) => None,
            None => Some(item.variant),
        }
    }

    /// The panel, in a card filling `ui`. `subtitle` fills the line under the
    /// item's name, given the pool on screen.
    pub fn show(&mut self, ui: &mut Ui, state: &AppState, backend: &Backend, item: BookItem, subtitle: impl FnOnce(&mut Ui, Variant)) -> Option<Action> {
        let mut action = None;
        kit::card(ui, |ui| {
            ui.set_width(ui.available_width());
            // Compact controls, as the original's panel (its buttons are ~12px).
            {
                let style = ui.style_mut();
                style.text_styles.insert(egui::TextStyle::Button, FontId::new(12.5, theme::display()));
                style.spacing.button_padding = vec2(8.0, 3.0);
                style.spacing.interact_size.y = 22.0;
                style.spacing.item_spacing = vec2(6.0, 5.0);
            }
            // On a short window the controls alone fill the panel: the card scrolls
            // as a whole then, the order list inline at its end.
            egui::ScrollArea::vertical().id_salt("book-card").auto_shrink([false, true]).show(ui, |ui| {
                ui.label(RichText::new(tr("Market Listings")).font(FontId::new(17.0, theme::display())));
                let listed = self.listed(&item);
                // The pool priced and charted: "All" falls back to the item's default.
                let variant = listed.unwrap_or(item.variant);
                ui.horizontal_wrapped(|ui| {
                    if let Some(slug) = item.slug {
                        if kit::ghost_button(ui, tr("Refresh")).clicked() {
                            backend.prices(PriceCmd::Refresh(vec![(slug.to_string(), variant)]));
                            backend.market(MarketCmd::TopOrders { slug: slug.to_string(), variant });
                            // The full book is fetched again when next shown.
                            self.all_orders_requested.clear();
                            self.chart.refresh(backend, state, slug);
                        }
                        if kit::ghost_button(ui, tr("Open WFM")).clicked() {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(format!("https://warframe.market/items/{slug}")));
                        }
                    }
                    if item.details && kit::ghost_button(ui, tr("Details")).clicked() {
                        action = Some(Action::Details);
                    }
                    if kit::ghost_button(ui, "×").clicked() {
                        action = Some(Action::Close);
                    }
                });
                ui.add_space(2.0);

                ui.horizontal(|ui| {
                    egui::Frame::new().fill(BG_WELL()).corner_radius(RADIUS_SM()).inner_margin(Margin::same(3)).show(ui, |ui| {
                        kit::remote_image(ui, item.image, vec2(40.0, 40.0));
                    });
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.add(egui::Label::new(RichText::new(tr_any(item.name)).family(theme::body_strong()).size(14.0)).truncate());
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            subtitle(ui, variant);
                        });
                    });
                });

                let Some(slug) = item.slug else {
                    ui.label(RichText::new(tr("Not tradable on warframe.market.")).color(TEXT_MUTED()));
                    return;
                };
                ui.add_space(2.0);
                kit::tabs(ui, &mut self.tab, &[(BookTab::Listings, tr("Listings").into()), (BookTab::Statistics, tr("Statistics").into())]);
                if self.tab == BookTab::Statistics {
                    self.chart.ui(ui, state, backend, slug, variant, &mut self.side);
                    return;
                }
                if self.tax_requested.insert(slug.to_string()) && !state.trading_tax.contains_key(slug) {
                    backend.market(MarketCmd::TradingTax(slug.to_string()));
                }
                // Every order, as on warframe.market's item page; the filter hides
                // offline users (`/top` would have online users only).
                let key = crate::ipc::all_orders_key(slug, listed);
                if self.all_orders_requested.insert(key.clone()) {
                    backend.market(MarketCmd::AllOrders { slug: slug.to_string(), variant: listed });
                }
                if self.orders_key != key {
                    self.orders_shown = (ORDERS_STEP, ORDERS_STEP);
                    self.orders_key = key.clone();
                }
                let book = state.top_orders.get(&key).cloned();
                // Copied: the filter box below changes it (seen next frame).
                let online_only = self.online_only;
                let online = |o: &&Order| !online_only || o.user_status.as_deref().is_some_and(|s| s != "offline");
                let side = self.side;
                let total = book.as_ref().map_or(0, |b| side_orders(b, side).len());
                let mut list: Vec<Order> = book.as_ref().map(|b| side_orders(b, side).iter().filter(online).cloned().collect()).unwrap_or_default();
                // Status first (the book's order), then reputation instead of price.
                let by_reputation = |o: &Order| (status_rank(o), std::cmp::Reverse(o.reputation.unwrap_or(0)));
                let by_rep = match side {
                    OrderType::Sell => &mut self.sort_by_reputation.0,
                    OrderType::Buy => &mut self.sort_by_reputation.1,
                };
                if *by_rep {
                    list.sort_by_key(by_reputation);
                }
                // Per unit: a bulk order's platinum buys a whole batch.
                // Of the priced rank only: under "All", a maxed buy order would
                // outbid every unranked sell and make the spread negative.
                let priced = |o: &&Order| online(o) && o.variant() == variant;
                let best_wts = book.as_ref().and_then(|b| b.sell.iter().filter(priced).map(|o| o.unit_price()).min_by(f64::total_cmp));
                let best_wtb = book.as_ref().and_then(|b| b.buy.iter().filter(priced).map(|o| o.unit_price()).max_by(f64::total_cmp));
                ui.columns(4, |cols| {
                    let tile = |ui: &mut Ui, label: &str, v: Option<String>, color: egui::Color32| {
                        egui::Frame::new().fill(BG_RAISED()).stroke(Stroke::new(1.0, BORDER())).corner_radius(RADIUS_SM()).inner_margin(Margin::symmetric(8, 5)).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.label(RichText::new(label.to_uppercase()).size(10.5).color(TEXT_MUTED()));
                            ui.label(RichText::new(v.unwrap_or("-".into())).family(theme::body_strong()).size(13.0).color(color));
                        });
                    };
                    tile(&mut cols[0], tr("Best WTS"), best_wts.map(plat_text), POSITIVE());
                    tile(&mut cols[1], tr("Best WTB"), best_wtb.map(plat_text), NEGATIVE());
                    let spread = best_wts.zip(best_wtb).map(|(s, b)| plat_text(s - b));
                    tile(&mut cols[2], tr("Spread"), spread, TEXT());
                    let tax = state.trading_tax.get(slug).map(|t| format!("{} cr", compact(*t as u64)));
                    tile(&mut cols[3], tr("Tax"), tax, TEXT());
                });

                // Filters in one box (original: online toggle, rank view, two sorts).
                egui::Frame::new().stroke(Stroke::new(1.0, BORDER())).corner_radius(RADIUS_SM()).inner_margin(Margin::same(8)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.checkbox(&mut self.online_only, RichText::new(tr("Online/In-game only")).size(12.0));
                    let caption = |ui: &mut Ui, t: &str| {
                        ui.label(RichText::new(t).size(10.5).color(TEXT_MUTED()));
                    };
                    caption(ui, tr("SORT"));
                    let best = if side == OrderType::Sell { tr("Best price") } else { tr("Best offer") };
                    egui::ComboBox::from_id_salt("book-sort").width(ui.available_width()).selected_text(RichText::new(if *by_rep { tr("Reputation") } else { best }).size(12.0)).show_ui(ui, |ui| {
                        ui.selectable_value(by_rep, false, best);
                        ui.selectable_value(by_rep, true, tr("Reputation"));
                    });
                });

                ui.columns(2, |cols| {
                    for (i, (label, color, kind)) in [(tr("Post WTS"), POSITIVE(), OrderType::Sell), (tr("Post WTB"), NEGATIVE(), OrderType::Buy)].into_iter().enumerate() {
                        let btn = egui::Button::new(RichText::new(label).size(12.5).color(color))
                            .fill(alpha(color, 0.12))
                            .stroke(Stroke::new(1.0, color));
                        // add_sized centers the label (min_size alone leaves it left).
                        let w = cols[i].available_width();
                        if cols[i].add_sized([w, 26.0], btn).clicked()
                            && let Some(catalog_item) = state.catalog.as_ref().and_then(|c| c.by_slug(slug))
                        {
                            let average = state.price(slug, item.variant);
                            let suggested = match kind {
                                OrderType::Sell => best_wts.or(average),
                                OrderType::Buy => best_wtb.or_else(|| average.map(|p| p * 0.8)),
                            };
                            self.draft = Some(OrderDraft {
                                order_type: kind,
                                item_id: catalog_item.id.clone(),
                                name: item.name.to_string(),
                                variant,
                                max_rank: item.max_rank.filter(|m| *m > 0),
                                platinum: (suggested.unwrap_or(1.0).round() as u32).max(1),
                                quantity: 1,
                                per_trade: catalog_item.bulk_tradable.then_some(1),
                            });
                        }
                    }
                });
                // One side at a time, as on the site.
                let count = |b: &TopOrders, side: OrderType| side_orders(b, side).iter().filter(online).count();
                let labels = book.as_ref().map_or(("WTS".into(), "WTB".into()), |b| (format!("WTS · {}", count(b, OrderType::Sell)), format!("WTB · {}", count(b, OrderType::Buy))));
                ui.horizontal_wrapped(|ui| {
                    kit::segmented(ui, &mut self.side, &[(OrderType::Sell, labels.0.as_str()), (OrderType::Buy, labels.1.as_str())]);
                    // As the site's rank filter: every rank, or maxed only.
                    if let Some(max) = item.max_rank.filter(|m| *m > 0)
                        && kit::segmented(ui, &mut self.maxed, &[(false, tr("All")), (true, tr("Maxed"))])
                    {
                        let priced = if self.maxed { Variant::Rank(max) } else { item.variant };
                        backend.market(MarketCmd::TopOrders { slug: slug.to_string(), variant: priced });
                        backend.prices(PriceCmd::Request(vec![(slug.to_string(), priced)]));
                    }
                });
                ui.add_space(2.0);
                if book.is_none() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new(tr("Loading order book…")).color(TEXT_MUTED()));
                    });
                    return;
                }
                let shown = match side {
                    OrderType::Sell => &mut self.orders_shown.0,
                    OrderType::Buy => &mut self.orders_shown.1,
                };
                let mut orders = |ui: &mut Ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    if list.is_empty() {
                        let hidden = total.saturating_sub(list.len());
                        ui.add_space(6.0);
                        ui.label(RichText::new(if side == OrderType::Sell { tr("No sell orders") } else { tr("No buy orders") }).size(11.5).color(TEXT_MUTED()));
                        if hidden > 0 {
                            ui.label(RichText::new(trf("{} offline, hidden by the filter", &[&hidden])).size(11.0).color(TEXT_MUTED()));
                        }
                    }
                    for o in list.iter().take(*shown) {
                        egui::Frame::new().stroke(Stroke::new(1.0, BORDER())).inner_margin(Margin::symmetric(8, 5)).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            // Name and rank, then status, quantity, price and the actions, on one line.
                            kit::split_row(
                                ui,
                                |ui| {
                                    ui.label(RichText::new(o.user_name.as_deref().unwrap_or("?")).size(12.0));
                                    if let Some(r) = o.rank {
                                        ui.label(RichText::new(format!("R{r}")).size(10.5).color(TEXT_MUTED()));
                                    }
                                },
                                |ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    let small = |t: &str| egui::Button::new(RichText::new(t).size(11.5)).min_size(vec2(0.0, 20.0));
                                    if let Some(url) = o.profile_url()
                                        && ui.add(small(tr("Profile"))).clicked()
                                    {
                                        ui.ctx().open_url(egui::OpenUrl::new_tab(url));
                                    }
                                    if let Some(w) = o.whisper(item.name)
                                        && ui.add(small(tr("Whisper"))).on_hover_text(&w).clicked()
                                    {
                                        ui.ctx().copy_text(w);
                                    }
                                    ui.label(RichText::new(o.price_text()).family(theme::body_strong()).size(12.5).color(ACCENT_BRIGHT()))
                                        .on_hover_text(if o.per_trade > 1 { format!("{}p per {} ({:.2}p each)", o.platinum, o.per_trade, o.unit_price()) } else { String::new() });
                                    ui.label(RichText::new(format!("x{}", o.quantity)).size(11.0).color(TEXT_MUTED()));
                                    let (st, sc) = match o.user_status.as_deref() {
                                        Some("ingame") => (tr("IN GAME"), POSITIVE()),
                                        Some("online") => (tr("ONLINE"), INFO()),
                                        _ => (tr("OFFLINE"), TEXT_MUTED()),
                                    };
                                    status_pill(ui, st, sc);
                                },
                            );
                        });
                    }
                    let more = list.len().saturating_sub(*shown);
                    if more > 0 {
                        ui.add_space(4.0);
                        let step = more.min(ORDERS_STEP);
                        if ui.add_sized([ui.available_width(), 22.0], egui::Button::new(RichText::new(trf("Show {} more ({} left)", &[&step, &more])).size(11.5))).clicked() {
                            *shown += ORDERS_STEP;
                        }
                    }
                };
                // Its own scroll while a few rows fit below the controls.
                if ui.available_height() >= MIN_LIST_HEIGHT {
                    egui::ScrollArea::vertical().id_salt("book-orders").auto_shrink(false).show(ui, orders);
                } else {
                    orders(ui);
                }
            });
        });
        action
    }

    /// The Post WTS/WTB confirmation, while one is open. Call every frame.
    pub fn dialog(&mut self, ui: &mut Ui, state: &AppState, backend: &Backend) {
        let Some(draft) = &mut self.draft else { return };
        let mut submit = false;
        let mut cancel = false;
        egui::Modal::new(egui::Id::unique("sell")).show(ui.ctx(), |ui| {
            ui.set_width(360.0);
            let verb = if draft.order_type == OrderType::Sell { tr("Sell") } else { tr("Buy") };
            ui.label(RichText::new(format!("{verb} {}", tr_any(&draft.name))).font(FontId::new(22.0, theme::display_bold())));
            if state.session.is_none() {
                ui.label(tr("Sign in to warframe.market in the Market view first."));
                cancel = ui.button(tr("Close")).clicked();
                return;
            }
            egui::Grid::new("sell-grid").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                ui.label(tr("Price"));
                ui.add(egui::DragValue::new(&mut draft.platinum).range(1..=100_000).suffix(" p"));
                ui.end_row();
                ui.label(tr("Quantity"));
                ui.add(egui::DragValue::new(&mut draft.quantity).range(1..=999));
                ui.end_row();
                if let Some(per_trade) = &mut draft.per_trade {
                    ui.label(tr("Per trade"));
                    ui.horizontal(|ui| {
                        per_trade_field(ui, per_trade, draft.quantity);
                        unit_price_hint(ui, draft.platinum, *per_trade);
                    });
                    ui.end_row();
                }
                match draft.variant {
                    // Any rank can be listed, whatever the filter shows.
                    Variant::Rank(mut r) => {
                        ui.label(tr("Rank"));
                        ui.horizontal(|ui| {
                            let max = draft.max_rank.unwrap_or(r);
                            ui.add(egui::DragValue::new(&mut r).range(0..=max));
                            if ui.add_enabled(r != max, egui::Button::new(tr("Max"))).clicked() {
                                r = max;
                            }
                        });
                        draft.variant = Variant::Rank(r);
                        ui.end_row();
                    }
                    Variant::Subtype(_) => {
                        ui.label(tr("Refinement"));
                        ui.label(draft.variant.label());
                        ui.end_row();
                    }
                    Variant::Base => {}
                }
            });
            ui.label(RichText::new(tr("The listing is created when you confirm. Finish the trade in game.")).size(12.0).color(TEXT_MUTED()));
            ui.horizontal(|ui| {
                submit = kit::primary_button(ui, tr("  Create listing  ")).clicked();
                cancel = kit::ghost_button(ui, tr("Cancel")).clicked();
            });
        });
        if submit {
            backend.create_orders(vec![NewOrder {
                item_id: draft.item_id.clone(),
                order_type: draft.order_type,
                platinum: draft.platinum,
                quantity: draft.quantity,
                variant: draft.variant,
                visible: true,
                per_trade: draft.per_trade,
            }]);
        }
        if submit || cancel {
            self.draft = None;
        }
    }
}

/// Batch size of a bulk listing: the price buys this many units, at most the listing's quantity.
pub fn per_trade_field(ui: &mut Ui, per_trade: &mut u32, quantity: u32) {
    *per_trade = (*per_trade).clamp(1, quantity.max(1));
    ui.add(egui::DragValue::new(per_trade).range(1..=quantity.max(1))).on_hover_text(tr("Units per trade"));
}

/// "0.50 p each", once a batch holds more than one unit.
pub fn unit_price_hint(ui: &mut Ui, platinum: u32, per_trade: u32) {
    if per_trade > 1 {
        let each = format!("{:.2}", platinum as f64 / per_trade as f64);
        ui.label(RichText::new(trf("{} p each", &[&each])).size(12.0).color(TEXT_MUTED()));
    }
}
