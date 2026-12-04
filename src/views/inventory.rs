//! Inventory (original: `src/views/InventoryView.svelte`, `src/components/inventory/*`,
//! `ItemDetailModal.svelte`, `BulkSellModal.svelte`, `src/lib/inventory/valueTotals.ts`).

use std::collections::HashSet;

use egui::{Align, FontId, Layout, Margin, RichText, Sense, Stroke, Ui, pos2, vec2};
use fluffyframe_core::config::settings::ValueScope;
use fluffyframe_core::services::full_sets;
use fluffyframe_core::services::inventory::{InventoryGroup, InventoryRow};
use fluffyframe_core::services::item_database::ItemKind;
use fluffyframe_core::services::wfm_catalog::Catalog;
use fluffyframe_core::services::wfm_orders::{NewOrder, OrderType};
use fluffyframe_core::services::wfm_stats_price::{Variant, price_key};

use super::need_inventory;
use crate::components::{archon, format, ui as kit};
use crate::ipc::{Backend, MarketCmd, PriceCmd};
use crate::stores::derived::{DataKey, Derived};
use crate::stores::{self, AppState};
use crate::theme::{self, *};
use crate::i18n::{tr, trf, trn};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Sort {
    #[default]
    Name,
    Count,
    Price,
    Total,
    Ducats,
    DucatsPerPlat,
}

impl Sort {
    const ALL: [Sort; 6] = [Sort::Name, Sort::Count, Sort::Price, Sort::Total, Sort::Ducats, Sort::DucatsPerPlat];
    fn label(self) -> &'static str {
        match self {
            Sort::Name => tr("Name"),
            Sort::Count => tr("Count"),
            Sort::Price => tr("Price"),
            Sort::Total => tr("Total value"),
            Sort::Ducats => tr("Ducats"),
            Sort::DucatsPerPlat => tr("Ducats / plat"),
        }
    }
}

struct SellDraft {
    order_type: OrderType,
    item_id: String,
    name: String,
    variant: Variant,
    platinum: u32,
    quantity: u32,
}

struct BulkLine {
    item_id: String,
    name: String,
    variant: Variant,
    platinum: u32,
    quantity: u32,
    include: bool,
}

pub struct InventoryView {
    tab: InventoryGroup,
    search: String,
    sort: Sort,
    descending: bool,
    online_only: bool,
    /// Item to open in the detail modal on the next frame.
    pending_open: Option<String>,
    rank_view: Option<u32>,
    sort_by_reputation: (bool, bool),
    /// Sell and buy orders listed in the panel ("Show more" adds [`ORDERS_STEP`]),
    /// for the order book under `orders_key`.
    orders_shown: (usize, usize),
    orders_key: String,
    filters_open: bool,
    vaulted_only: bool,
    tradable_only: bool,
    include: HashSet<InventoryGroup>,
    show_incomplete_sets: bool,
    /// Full sets from the owned parts: rebuilt when the inventory, game data,
    /// catalog or the "incomplete" filter change, not every frame.
    sets: Derived<Vec<full_sets::FullSet>>,
    /// Set slugs already sent to the price worker.
    sets_requested: HashSet<String>,
    /// Full order books (offline users included) already asked for, by key.
    all_orders_requested: HashSet<String>,
    /// Full set shown in the market panel (sets are not inventory rows).
    selected_set: Option<InventoryRow>,
    selected: Option<String>,
    bulk_mode: bool,
    bulk_selected: HashSet<String>,
    bulk_dialog: Option<Vec<BulkLine>>,
    sell: Option<SellDraft>,
}

impl Default for InventoryView {
    fn default() -> Self {
        Self {
            tab: InventoryGroup::Everything,
            search: String::new(),
            sort: Sort::Name,
            descending: false,
            online_only: true,
            pending_open: None,
            rank_view: None,
            sort_by_reputation: (false, false),
            orders_shown: (ORDERS_STEP, ORDERS_STEP),
            orders_key: String::new(),
            filters_open: false,
            vaulted_only: false,
            tradable_only: false,
            include: [
                InventoryGroup::Parts,
                InventoryGroup::Relics,
                InventoryGroup::Mods,
                InventoryGroup::Arcanes,
                InventoryGroup::Equipment,
                InventoryGroup::Resources,
                InventoryGroup::Misc,
            ]
            .into(),
            show_incomplete_sets: false,
            sets: Default::default(),
            sets_requested: HashSet::new(),
            all_orders_requested: HashSet::new(),
            selected_set: None,
            selected: None,
            bulk_mode: false,
            bulk_selected: HashSet::new(),
            bulk_dialog: None,
            sell: None,
        }
    }
}

/// A full set as a market-panel row. Its count is what can be sold as a set:
/// built weapons are account-bound and do not count.
fn set_row(set: &full_sets::FullSet, db: &fluffyframe_core::services::item_database::ItemDb) -> InventoryRow {
    InventoryRow {
        unique_name: set.result.clone(),
        name: set.name.clone(),
        group: InventoryGroup::Sets,
        kind: db.get(&set.result).map_or(ItemKind::Other, |i| i.kind),
        count: set.tradable_complete,
        rank: None,
        max_rank: None,
        ducats: None,
        wfm_slug: set.slug.clone(),
        image_url: db.image_url(&set.result),
        is_prime_part: false,
        vaulted: false,
        level: None,
        shards: Vec::new(),
        subtype: None,
    }
}

/// A lettered circle on a card's image: "M" mastered, "V" vaulted, "C" crafted.
fn badge(ui: &Ui, center: egui::Pos2, letter: &str, color: egui::Color32) {
    ui.painter().circle(center, 8.0, alpha(color, 0.15), Stroke::new(1.0, color));
    ui.painter().text(center, egui::Align2::CENTER_CENTER, letter, FontId::new(9.5, theme::body_strong()), color);
}

/// A row's status markers as (letter, label, color): vaulted for relics and
/// parts; for owned equipment, mastered at level 30; for a part of a warframe
/// or weapon, whether the item it builds is mastered and whether one is built.
fn markers(state: &AppState, r: &InventoryRow) -> Vec<(&'static str, &'static str, egui::Color32)> {
    let mut out = Vec::new();
    if r.vaulted {
        out.push(("V", tr("Vaulted"), NEGATIVE()));
    }
    let parent = (r.group == InventoryGroup::Parts).then(|| state.parent(&r.unique_name)).flatten();
    let mastered = match parent {
        Some(p) => state.mastered.contains(p),
        None => r.level.is_some_and(|l| l >= 30),
    };
    if mastered {
        out.push(("M", tr("Mastered"), POSITIVE()));
    }
    if parent.is_some_and(|p| state.owned(p) > 0) {
        out.push(("C", tr("Crafted"), INFO()));
    }
    out
}

/// [`badge`]s in a row from `start` (the first one's center), each naming its marker on hover.
fn badges(ui: &Ui, start: egui::Pos2, markers: &[(&str, &str, egui::Color32)]) {
    for (i, (letter, label, color)) in markers.iter().enumerate() {
        let center = start + vec2(i as f32 * 20.0, 0.0);
        badge(ui, center, letter, *color);
        let rect = egui::Rect::from_center_size(center, vec2(16.0, 16.0));
        ui.interact(rect, ui.next_auto_id().with(("marker", i)), Sense::hover()).on_hover_text(*label);
    }
}

/// Orders the market panel lists per side at first, and adds per "Show more".
const ORDERS_STEP: usize = 30;

/// Selection key of a full set, apart from the built item's own row.
fn set_key(result: &str) -> String {
    format!("set:{result}")
}

fn row_key(r: &InventoryRow) -> String {
    format!("{}#{:?}", r.unique_name, r.rank)
}

fn ducats_per_plat(r: &InventoryRow, price: Option<f64>) -> Option<f64> {
    match (r.ducats, price) {
        (Some(d), Some(p)) if p > 0.0 => Some(d as f64 / p),
        _ => None,
    }
}

/// "12p", "0.5p", "0.83p": whole numbers plain, fractions to two decimals.
fn plat_text(p: f64) -> String {
    if p.fract() == 0.0 || p >= 10.0 {
        format!("{p:.0}p")
    } else {
        format!("{}p", format!("{p:.2}").trim_end_matches('0').trim_end_matches('.'))
    }
}

const LIST_ROW_H: f32 = 42.0;
const LIST_PAD: f32 = 6.0;

/// Column widths of the Rows layout: icon, name (rest), owned, price, total, ducats.
fn list_widths(width: f32, spacing: f32) -> [f32; 6] {
    let fixed = [40.0, 70.0, 80.0, 90.0, 80.0];
    let name = (width - fixed.iter().sum::<f32>() - spacing * 5.0).max(160.0);
    [fixed[0], name, fixed[1], fixed[2], fixed[3], fixed[4]]
}

fn list_cell(ui: &mut Ui, width: f32, add: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(vec2(width, ui.available_height()), Layout::left_to_right(Align::Center), |ui| {
        ui.set_width(width);
        add(ui);
    });
}

/// Height of [`InventoryView::item_card`] for its content, so grid rows size
/// to their tallest card like the original's CSS grid: equipment (no market
/// boxes, no rank bar) is shorter than a ranked mod. Measured from the layout:
/// image well + name/type/metric strip, then the optional blocks.
fn card_height(r: &InventoryRow) -> f32 {
    let mut h = 221.0;
    if r.wfm_slug.is_some() {
        h += 46.0;
    }
    if r.rank.is_some() && r.max_rank.is_some_and(|m| m > 0) {
        h += 32.0;
    }
    h
}

/// Compact resource tile: icon, name, amount (original: `ResourcesView.svelte`).
fn resource_tile(ui: &mut Ui, r: &InventoryRow) -> bool {
    kit::grid_card(ui, None, |ui| {
        let rect = ui.max_rect();
        let painter = ui.painter();
        let well = egui::Rect::from_center_size(pos2(rect.left() + 34.0, rect.center().y), vec2(48.0, 48.0));
        painter.rect_filled(well, RADIUS_MD(), BG_WELL());
        if let Some(url) = &r.image_url {
            kit::paint_image_fit(ui, url, well.shrink(4.0));
        }
        let left = well.right() + 10.0;
        let mut job = egui::text::LayoutJob::simple(r.name.clone(), FontId::new(14.0, theme::body_strong()), TEXT(), rect.right() - 8.0 - left);
        job.wrap.max_rows = 2;
        let name = painter.layout_job(job);
        let count = painter.layout_no_wrap(if r.count < 10_000 { format::int(r.count) } else { kit::compact_num(r.count) }, FontId::proportional(12.0), TEXT_MUTED());
        let top = rect.center().y - (name.size().y + 3.0 + count.size().y) / 2.0;
        let count_top = top + name.size().y + 3.0;
        painter.galley(pos2(left, top), name, TEXT());
        painter.galley(pos2(left, count_top), count, TEXT_MUTED());
    })
    .clicked()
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

impl InventoryView {
    /// Market items in view. Resources get their own tile section ([`Self::resources`]).
    fn filtered<'a>(&self, state: &'a AppState) -> Vec<&'a InventoryRow> {
        let q = self.search.trim().to_lowercase();
        let mut rows: Vec<&InventoryRow> = state
            .rows_in(self.tab)
            .filter(|r| r.group != InventoryGroup::Resources)
            .filter(|r| self.tab != InventoryGroup::Everything || self.include.contains(&r.group))
            .filter(|r| q.is_empty() || r.name.to_lowercase().contains(&q))
            .filter(|r| !self.vaulted_only || r.vaulted)
            .filter(|r| !self.tradable_only || r.wfm_slug.is_some())
            .collect();
        let price = |r: &InventoryRow| state.row_price(r).unwrap_or(-1.0);
        rows.sort_by(|a, b| {
            let ord = match self.sort {
                Sort::Name => a.name.cmp(&b.name),
                Sort::Count => a.count.cmp(&b.count),
                Sort::Price => price(a).total_cmp(&price(b)),
                Sort::Total => (price(a) * a.count as f64).total_cmp(&(price(b) * b.count as f64)),
                Sort::Ducats => a.ducats.cmp(&b.ducats),
                Sort::DucatsPerPlat => ducats_per_plat(a, state.row_price(a))
                    .unwrap_or(-1.0)
                    .total_cmp(&ducats_per_plat(b, state.row_price(b)).unwrap_or(-1.0)),
            };
            if self.descending { ord.reverse() } else { ord }
        });
        rows
    }

    /// Resources in view: search applies, sorted by count or else by name
    /// (original: `filterAndSortResources`).
    fn resources<'a>(&self, state: &'a AppState) -> Vec<&'a InventoryRow> {
        let shown = self.tab == InventoryGroup::Resources
            || (self.tab == InventoryGroup::Everything && self.include.contains(&InventoryGroup::Resources));
        if !shown {
            return Vec::new();
        }
        let q = self.search.trim().to_lowercase();
        let mut list: Vec<&InventoryRow> = state
            .rows_in(InventoryGroup::Resources)
            .filter(|r| q.is_empty() || r.name.to_lowercase().contains(&q))
            .collect();
        list.sort_by(|a, b| {
            let ord = if self.sort == Sort::Count { a.count.cmp(&b.count) } else { a.name.cmp(&b.name) };
            if self.descending { ord.reverse() } else { ord }
        });
        list
    }

    pub fn ui(&mut self, ui: &mut Ui, state: &mut AppState, backend: &Backend) {
        if need_inventory(ui, state) {
            return;
        }
        if let Some(u) = self.pending_open.take() {
            state.open_item(u);
        }
        let settings = stores::settings(backend);
        let total = state.rows.len();
        ui.horizontal(|ui| {
            kit::page_title(ui, tr("Inventory"), Some(total));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let rows_mode = settings.inventory_rows;
                if kit::ghost_button(ui, if rows_mode { tr("▦  Cards") } else { tr("☰  Rows") }).clicked() {
                    stores::update_settings(backend, |s| s.inventory_rows = !rows_mode);
                }
            });
        });

        let tabs: Vec<(InventoryGroup, String)> = InventoryGroup::TABS
            .iter()
            .filter(|t| **t != InventoryGroup::Resources || state.rows_in(InventoryGroup::Resources).next().is_some())
            .map(|t| (*t, tr(t.label()).to_string()))
            .collect();
        if kit::tabs(ui, &mut self.tab, &tabs) {
            self.selected = None;
            self.selected_set = None;
        }

        if self.tab == InventoryGroup::Sets {
            self.market_side_panel(ui, state, backend, settings.keep_spare_copies);
            self.sets_ui(ui, state, backend);
            // Post WTS/WTB from a set's panel opens this dialog.
            self.sell_dialog(ui, state, backend);
            return;
        }

        // Resources have no market: no price sorts, bulk sell, filters or value row.
        let market_tab = self.tab != InventoryGroup::Resources;
        if !market_tab {
            self.bulk_mode = false;
            if !matches!(self.sort, Sort::Name | Sort::Count) {
                self.sort = Sort::Name;
            }
        }
        let sorts: &[Sort] = if market_tab { &Sort::ALL } else { &[Sort::Name, Sort::Count] };

        // Toolbar: search, sort, direction, bulk sell, filters.
        ui.horizontal_wrapped(|ui| {
            kit::search(ui, &mut self.search, tr("Search..."), 240.0);
            kit::labelled(ui, tr("Sort"), |ui| {
                egui::ComboBox::from_id_salt("inv-sort").width(150.0).selected_text(self.sort.label()).show_ui(ui, |ui| {
                    for s in sorts {
                        ui.selectable_value(&mut self.sort, *s, s.label());
                    }
                });
            });
            if kit::chip(ui, true, if self.descending { "⬇" } else { "⬆" }).on_hover_text(tr("Sort direction")).clicked() {
                self.descending = !self.descending;
            }
            if market_tab {
                if kit::chip(ui, self.bulk_mode, tr("Bulk Sell")).clicked() {
                    self.bulk_mode = !self.bulk_mode;
                    self.bulk_selected.clear();
                }
                if kit::chip(ui, self.filters_open, tr("⚙ Filters")).clicked() {
                    self.filters_open = !self.filters_open;
                }
            }
        });
        if market_tab && self.filters_open {
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut self.vaulted_only, tr("Vaulted only"));
                ui.checkbox(&mut self.tradable_only, tr("Tradable only"));
            });
        }

        let rows = self.filtered(state);
        let resources = self.resources(state);
        if market_tab {
            self.value_row(ui, state, backend, &rows, settings.value_scope, settings.value_min_plat);
        }

        if self.tab == InventoryGroup::Everything {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(tr("Include")).size(11.5).color(TEXT_MUTED()));
                for g in InventoryGroup::TABS.iter().filter(|g| !matches!(g, InventoryGroup::Everything | InventoryGroup::Sets)) {
                    let on = self.include.contains(g);
                    if kit::chip(ui, on, tr(g.label())).clicked() {
                        if on {
                            self.include.remove(g);
                        } else {
                            self.include.insert(*g);
                        }
                    }
                }
            });
            ui.add_space(6.0);
        }

        if self.bulk_mode {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(trf("{} selected", &[&self.bulk_selected.len()])).color(ACCENT()));
                if kit::ghost_button(ui, tr("Select all tradable")).clicked() {
                    self.bulk_selected.extend(rows.iter().filter(|r| r.wfm_slug.is_some()).map(|r| row_key(r)));
                }
                if kit::ghost_button(ui, tr("Clear")).clicked() {
                    self.bulk_selected.clear();
                }
                if !self.bulk_selected.is_empty() && kit::primary_button(ui, tr("  Review listings  ")).clicked() {
                    self.bulk_dialog = Some(self.bulk_lines(state));
                }
            });
            ui.add_space(4.0);
        }

        if market_tab && rows.is_empty() {
            kit::empty(ui, tr("No items found"), tr("Clear the search and filters, or check another category."));
        } else if !market_tab && resources.is_empty() {
            kit::empty(ui, tr("No resources found"), tr("Clear the search to see every resource."));
        }

        if !self.bulk_mode {
            self.market_side_panel(ui, state, backend, settings.keep_spare_copies);
        }

        // Items (cards or rows), then resources as compact tiles, in one scroll
        // (original: Everything appends `ResourcesView` under the grid).
        let mut clicked: Option<usize> = None;
        let mut clicked_resource: Option<usize> = None;
        let mut sections = Vec::new();
        // The selected item stays in view when the market panel reflows the grid.
        let reveal = self.selected.as_deref().and_then(|k| rows.iter().position(|r| row_key(r) == k));
        if settings.inventory_rows {
            if !rows.is_empty() {
                self.list_header(ui);
            }
            sections.push(
                kit::GridSection::new(f32::MAX, LIST_ROW_H, rows.len(), |ui, i| {
                    if self.list_row(ui, state, rows[i], i) {
                        clicked = Some(i);
                    }
                })
                .gap(0.0)
                .reveal(reveal),
            );
        } else {
            sections.push(
                kit::GridSection::new(200.0, 0.0, rows.len(), |ui, i| {
                    if self.item_card(ui, state, rows[i]) {
                        clicked = Some(i);
                    }
                })
                .heights(|i| card_height(rows[i]))
                .reveal(reveal),
            );
        }
        let mut resource_section = kit::GridSection::new(208.0, 66.0, resources.len(), |ui, i| {
            if resource_tile(ui, resources[i]) {
                clicked_resource = Some(i);
            }
        });
        if market_tab {
            resource_section = resource_section.title(tr("Resources"));
        }
        sections.push(resource_section);
        kit::grid_sections(ui, sections);

        if let Some(i) = clicked_resource {
            self.pending_open = Some(resources[i].unique_name.clone());
        }
        if let Some(i) = clicked {
            let r = rows[i];
            let key = row_key(r);
            if self.bulk_mode && r.wfm_slug.is_some() {
                if !self.bulk_selected.remove(&key) {
                    self.bulk_selected.insert(key);
                }
            } else if let Some(slug) = &r.wfm_slug {
                // Tradable: the market listings panel.
                self.selected = Some(key);
                self.rank_view = None;
                let variant = r.variant();
                backend.prices(PriceCmd::Request(vec![(slug.clone(), variant)]));
                backend.market(MarketCmd::TopOrders { slug: slug.clone(), variant });
            } else {
                // Nothing to trade: just the item details, no empty market panel.
                self.selected = None;
                self.pending_open = Some(r.unique_name.clone());
            }
        }

        self.sell_dialog(ui, state, backend);
        self.bulk_dialog_ui(ui, state, backend);
    }

    /// One grid card; returns true when clicked.
    fn item_card(&self, ui: &mut Ui, state: &AppState, r: &InventoryRow) -> bool {
        let key = row_key(r);
        let bulk_on = self.bulk_mode && self.bulk_selected.contains(&key);
        let mastered = r.level.is_some_and(|l| l >= 30);
        let highlight = if bulk_on { Some(ACCENT()) } else if mastered { Some(alpha(POSITIVE(), 0.45)) } else { None };
        let resp = kit::grid_card(ui, highlight, |ui| {
            let width = ui.available_width();
            // Image well.
            let (well, _) = ui.allocate_exact_size(vec2(width, 128.0), Sense::hover());
            ui.painter().rect_filled(
                well,
                egui::CornerRadius { nw: RADIUS_LG(), ne: RADIUS_LG(), sw: 0, se: 0 },
                BG_WELL(),
            );
            if let Some(url) = &r.image_url {
                kit::paint_image_fit(ui, url, egui::Rect::from_center_size(well.center(), vec2(96.0, 96.0)));
            }
            let count_text = format!("x{}", format::int(r.count));
            ui.painter().text(
                well.right_bottom() + vec2(-8.0, -6.0),
                egui::Align2::RIGHT_BOTTOM,
                count_text,
                FontId::new(14.0, theme::body_strong()),
                POSITIVE(),
            );
            badges(ui, well.left_top() + vec2(16.0, 16.0), &markers(state, r));
            if bulk_on {
                ui.painter().text(well.right_top() + vec2(-10.0, 8.0), egui::Align2::RIGHT_TOP, "✔", FontId::proportional(14.0), ACCENT());
            }
            archon::shard_pips(ui, state, &r.shards, well.left_bottom() + vec2(8.0, -8.0));

            egui::Frame::new().inner_margin(Margin::symmetric(10, 8)).show(ui, |ui| {
                ui.add(egui::Label::new(RichText::new(&r.name).family(theme::body_strong()).size(14.0)).truncate());
                let mut sub = tr(r.kind.label()).to_string();
                if let Some(level) = r.level {
                    sub = format!("{sub} · {}", trf("Lv {}", &[&level]));
                }
                ui.label(RichText::new(sub).size(12.0).color(TEXT_MUTED()));
                let price = state.row_price(r);
                ui.horizontal(|ui| {
                    kit::plat(ui, price, 13.0);
                    ui.add_space(6.0);
                    kit::ducats(ui, r.ducats, 13.0);
                    ui.add_space(6.0);
                    ui.label(RichText::new("d/p").size(11.0).color(TEXT_MUTED()));
                    let dpp = ducats_per_plat(r, price).map(|v| format!("{v:.1}")).unwrap_or("-".into());
                    ui.label(RichText::new(dpp).family(theme::body_strong()).color(ACCENT()));
                });
                if let Some(slug) = &r.wfm_slug {
                    ui.add_space(2.0);
                    let variant = r.variant();
                    let book = state.top_orders.get(&price_key(slug, variant));
                    let label = variant.label();
                    let rank_label = if label.is_empty() { label } else { format!(" {label}") };
                    // Per unit: bulk orders price a whole batch (3p for 6 = 0.5p).
                    let (wts, wtb) = match book {
                        Some(b) => (
                            b.sell.first().map(|o| plat_text(o.unit_price())),
                            b.buy.first().map(|o| plat_text(o.unit_price())),
                        ),
                        None => (price.map(|p| format!("~{}", plat_text(p))), None),
                    };
                    ui.columns(2, |cols| {
                        price_box(&mut cols[0], &format!("WTS{rank_label}"), wts.as_deref());
                        price_box(&mut cols[1], &format!("WTB{rank_label}"), wtb.as_deref());
                    });
                }
                if let (Some(rank), Some(max)) = (r.rank, r.max_rank.filter(|m| *m > 0)) {
                    ui.add_space(4.0);
                    let color = if rank >= max { POSITIVE() } else { ACCENT() };
                    kit::progress(ui, rank as f32 / max as f32, color, 3.0);
                    ui.label(RichText::new(format!("{rank}/{max}")).size(11.0).color(TEXT_MUTED()));
                }
            });
        });
        resp.clicked()
    }

    /// Header of the Rows layout, aligned with [`Self::list_row`] inside
    /// `kit::grid_sections` (which reserves 14px for the scrollbar). Clicking a
    /// column sorts by it; clicking the sorted column again flips the direction.
    fn list_header(&mut self, ui: &mut Ui) {
        let width = ui.available_width() - 14.0 - LIST_PAD * 2.0;
        let widths = list_widths(width, ui.spacing().item_spacing.x);
        let columns = [
            ("", None),
            (tr("Item"), Some(Sort::Name)),
            (tr("Owned"), Some(Sort::Count)),
            (tr("Price"), Some(Sort::Price)),
            (tr("Total"), Some(Sort::Total)),
            (tr("Ducats"), Some(Sort::Ducats)),
        ];
        ui.horizontal(|ui| {
            ui.add_space(LIST_PAD - ui.spacing().item_spacing.x);
            for ((t, sort), w) in columns.into_iter().zip(widths) {
                list_cell(ui, w, |ui| {
                    let Some(sort) = sort else {
                        kit::caption(ui, t);
                        return;
                    };
                    let active = self.sort == sort;
                    let text = if active { format!("{t} {}", if self.descending { "⬇" } else { "⬆" }) } else { t.to_owned() };
                    let resp = kit::caption(ui, &text).interact(Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                    if resp.clicked() {
                        if active {
                            self.descending = !self.descending;
                        } else {
                            // Names read A-Z; numbers are most useful biggest first.
                            self.sort = sort;
                            self.descending = sort != Sort::Name;
                        }
                    }
                });
            }
        });
    }

    /// One row of the Rows layout; returns true when clicked.
    fn list_row(&self, ui: &mut Ui, state: &AppState, r: &InventoryRow, i: usize) -> bool {
        let rect = ui.max_rect();
        let resp = ui.interact(rect, ui.next_auto_id(), Sense::click());
        let fill = if self.bulk_selected.contains(&row_key(r)) {
            alpha(ACCENT(), 0.15)
        } else if resp.hovered() {
            BG_HOVER()
        } else if i % 2 == 1 {
            ui.visuals().faint_bg_color
        } else {
            egui::Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, 0, fill);
        let inner = rect.shrink2(vec2(LIST_PAD, 0.0));
        let widths = list_widths(inner.width(), ui.spacing().item_spacing.x);
        ui.scope_builder(egui::UiBuilder::new().max_rect(inner).layout(Layout::left_to_right(Align::Center)), |ui| {
            let price = state.row_price(r);
            list_cell(ui, widths[0], |ui| {
                kit::remote_image(ui, r.image_url.as_deref(), vec2(34.0, 34.0));
            });
            list_cell(ui, widths[1], |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.add(egui::Label::new(RichText::new(&r.name).family(theme::body_strong())).truncate());
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(tr(r.kind.label())).size(11.5).color(TEXT_MUTED()));
                        let markers = markers(state, r);
                        if !markers.is_empty() {
                            // Painted badges (as on cards) don't take layout space; reserve it.
                            let (rect, _) = ui.allocate_exact_size(vec2(markers.len() as f32 * 20.0, 16.0), Sense::hover());
                            badges(ui, rect.left_center() + vec2(8.0, 0.0), &markers);
                        }
                    });
                });
            });
            list_cell(ui, widths[2], |ui| {
                ui.label(format::int(r.count));
            });
            list_cell(ui, widths[3], |ui| {
                if r.wfm_slug.is_some() {
                    kit::plat(ui, price, 13.0);
                }
            });
            list_cell(ui, widths[4], |ui| {
                if let Some(p) = price {
                    kit::plat(ui, Some(p * r.count as f64), 13.0);
                }
            });
            list_cell(ui, widths[5], |ui| {
                if r.ducats.is_some() {
                    kit::ducats(ui, r.ducats, 13.0);
                }
            });
        });
        resp.clicked()
    }

    fn value_row(&self, ui: &mut Ui, state: &AppState, backend: &Backend, rows: &[&InventoryRow], scope: ValueScope, min_plat: u32) {
        let total = |rows: &mut dyn Iterator<Item = &InventoryRow>| -> (f64, u64, usize) {
            let (mut plat, mut ducats, mut unpriced) = (0.0, 0u64, 0usize);
            for r in rows {
                if r.group == InventoryGroup::Equipment || r.wfm_slug.is_none() {
                    continue;
                }
                if scope == ValueScope::PrimePartsOnly && !r.is_prime_part {
                    continue;
                }
                if r.is_prime_part {
                    ducats += r.ducats.unwrap_or(0) as u64 * r.count;
                }
                match state.row_price(r) {
                    Some(p) if p >= min_plat as f64 => plat += p * r.count as f64,
                    Some(_) => {}
                    None => unpriced += 1,
                }
            }
            (plat, ducats, unpriced)
        };
        let (plat, ducats, unpriced) = total(&mut rows.iter().copied());
        ui.horizontal_wrapped(|ui| {
            kit::caption(ui, tr("Est. value"));
            ui.add_space(8.0);
            ui.label(RichText::new(tr("In view")).size(12.0).color(TEXT_SECONDARY()));
            kit::icon(ui, crate::assets::PLATINUM, 13.0);
            let prefix = if unpriced > 0 { ">= " } else { "" };
            ui.label(RichText::new(format!("{prefix}{}", format::int(plat.round() as u64))).family(theme::body_strong()).color(ACCENT_BRIGHT()));
            kit::icon(ui, crate::assets::DUCATS_SMALL, 13.0);
            ui.label(RichText::new(format!("{prefix}{}", format::int(ducats))).family(theme::body_strong()).color(ACCENT_BRIGHT()));
            if unpriced > 0 {
                ui.label(RichText::new(trf("{} unpriced", &[&unpriced])).size(11.5).color(TEXT_MUTED()));
            }
            ui.add_space(12.0);
            if kit::chip(ui, scope == ValueScope::PrimePartsOnly, tr("Prime parts only")).clicked() {
                stores::update_settings(backend, |s| s.value_scope = ValueScope::PrimePartsOnly);
            }
            if kit::chip(ui, scope == ValueScope::AllTradables, tr("All tradables")).clicked() {
                stores::update_settings(backend, |s| s.value_scope = ValueScope::AllTradables);
            }
            ui.add_space(8.0);
            kit::icon(ui, crate::assets::PLATINUM, 13.0);
            for (label, v) in [(tr("Off"), 0), ("5+", 5), ("10+", 10), ("15+", 15)] {
                if kit::chip(ui, min_plat == v, label).on_hover_text(tr("Ignore items worth less than this")).clicked() {
                    stores::update_settings(backend, |s| s.value_min_plat = v);
                }
            }
        });
        ui.add_space(8.0);
    }

    /// Right-side order book (original: `InventoryOrderBookPanel.svelte`).
    /// Market listings dock on the right while an item or set is selected.
    fn market_side_panel(&mut self, ui: &mut Ui, state: &AppState, backend: &Backend, keep_spare: u32) {
        if self.selected.is_none() {
            return;
        }
        egui::Panel::right("market-listings")
            .resizable(false)
            .exact_size(360.0)
            .frame(egui::Frame::new().inner_margin(Margin { left: 12, right: 0, top: 0, bottom: 0 }))
            .show(ui, |ui| self.market_panel(ui, state, backend, keep_spare));
    }

    fn market_panel(&mut self, ui: &mut Ui, state: &AppState, backend: &Backend, keep_spare: u32) {
        let Some(key) = self.selected.clone() else { return };
        // A selected set is not an inventory row; it carries its own.
        let set_row = self.selected_set.clone().filter(|r| set_key(&r.unique_name) == key);
        let Some(row) = set_row.or_else(|| state.rows.iter().find(|r| row_key(r) == key).cloned()) else {
            self.selected = None;
            return;
        };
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
            ui.label(RichText::new(tr("Market Listings")).font(FontId::new(17.0, theme::display())));
            let slug = row.wfm_slug.clone();
            // The rank toggle overrides a ranked item's default pool.
            let variant = self.rank_view.map_or(row.variant(), Variant::Rank);
            ui.horizontal_wrapped(|ui| {
                if let Some(slug) = &slug {
                    if kit::ghost_button(ui, tr("Refresh")).clicked() {
                        backend.prices(PriceCmd::Refresh(vec![(slug.clone(), variant)]));
                        backend.market(MarketCmd::TopOrders { slug: slug.clone(), variant });
                        // The full book is fetched again when next shown.
                        self.all_orders_requested.clear();
                    }
                    if kit::ghost_button(ui, tr("Statistics")).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(format!("https://warframe.market/items/{slug}/statistics")));
                    }
                    if kit::ghost_button(ui, tr("Open WFM")).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(format!("https://warframe.market/items/{slug}")));
                    }
                }
                if kit::ghost_button(ui, tr("Details")).clicked() {
                    self.pending_open = Some(row.unique_name.clone());
                }
                if kit::ghost_button(ui, "×").clicked() {
                    self.selected = None;
                }
            });
            ui.add_space(2.0);

            // Safe to sell (original: inventory safety rules, simplified), in the
            // header's subtitle rather than a row of its own.
            let safe = match (&state.inventory, &state.db) {
                (Some(inv), Some(db)) => {
                    let needed: u64 = inv
                        .items
                        .iter()
                        .filter(|i| i.collection == "Recipes")
                        .filter_map(|i| db.recipes.get(&i.unique_name).map(|r| (r, i.count)))
                        .flat_map(|(r, n)| r.ingredients.iter().filter(|g| g.item_type == row.unique_name).map(move |g| g.count as u64 * n))
                        .sum();
                    let reserved = needed + keep_spare as u64;
                    Some((row.count.saturating_sub(reserved), reserved, needed))
                }
                _ => None,
            };
            ui.horizontal(|ui| {
                egui::Frame::new().fill(BG_WELL()).corner_radius(RADIUS_SM()).inner_margin(Margin::same(3)).show(ui, |ui| {
                    kit::remote_image(ui, row.image_url.as_deref(), vec2(40.0, 40.0));
                });
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add(egui::Label::new(RichText::new(&row.name).family(theme::body_strong()).size(14.0)).truncate());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        let label = variant.label();
                        let view = if label.is_empty() { label } else { trf(" · Viewing {}", &[&label]) };
                        ui.label(RichText::new(format!("x{} · {}{view}", row.count, tr(row.kind.label()))).size(11.5).color(TEXT_MUTED()));
                        if let Some((safe, reserved, needed)) = safe {
                            ui.label(RichText::new(" · ").size(11.5).color(TEXT_MUTED()));
                            let resp = ui.label(RichText::new(trf("{} safe to sell", &[&safe])).size(11.5).color(if safe > 0 { POSITIVE() } else { WARNING() }));
                            if reserved > 0 {
                                resp.on_hover_text(trf("{} reserved: owned blueprints need {}; {} spare copies kept", &[&reserved, &needed, &keep_spare]));
                            }
                        }
                    });
                });
            });

            let Some(slug) = slug else {
                ui.label(RichText::new(tr("Not tradable on warframe.market.")).color(TEXT_MUTED()));
                return;
            };
            // Every order, as on warframe.market's item page; the filter hides
            // offline users (`/top` would have online users only).
            let key = crate::ipc::all_orders_key(&slug, variant);
            if self.all_orders_requested.insert(key.clone()) {
                backend.market(MarketCmd::AllOrders { slug: slug.clone(), variant });
            }
            if self.orders_key != key {
                self.orders_shown = (ORDERS_STEP, ORDERS_STEP);
                self.orders_key = key.clone();
            }
            let book = state.top_orders.get(&key).cloned();
            let online = |o: &&fluffyframe_core::services::wfm_orders::Order| !self.online_only || o.user_status.as_deref().is_some_and(|s| s != "offline");
            let mut sells: Vec<_> = book.as_ref().map(|b| b.sell.iter().filter(online).cloned().collect()).unwrap_or_default();
            let mut buys: Vec<_> = book.as_ref().map(|b| b.buy.iter().filter(online).cloned().collect()).unwrap_or_default();
            // Status first (the book's order), then reputation instead of price.
            let by_reputation = |o: &fluffyframe_core::services::wfm_orders::Order| {
                (fluffyframe_core::services::wfm_orders::status_rank(o), std::cmp::Reverse(o.reputation.unwrap_or(0)))
            };
            if self.sort_by_reputation.0 {
                sells.sort_by_key(by_reputation);
            }
            if self.sort_by_reputation.1 {
                buys.sort_by_key(by_reputation);
            }
            // Per unit: a bulk order's platinum buys a whole batch.
            let best_wts = book.as_ref().and_then(|b| b.sell.iter().filter(online).map(|o| o.unit_price()).min_by(f64::total_cmp));
            let best_wtb = book.as_ref().and_then(|b| b.buy.iter().filter(online).map(|o| o.unit_price()).max_by(f64::total_cmp));
            ui.add_space(2.0);
            ui.columns(3, |cols| {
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
            });

            // Filters in one box (original: online toggle, rank view, two sorts).
            egui::Frame::new().stroke(Stroke::new(1.0, BORDER())).corner_radius(RADIUS_SM()).inner_margin(Margin::same(8)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.checkbox(&mut self.online_only, RichText::new(tr("Online/In-game only")).size(12.0));
                let caption = |ui: &mut Ui, t: &str| {
                    ui.label(RichText::new(t).size(10.5).color(TEXT_MUTED()));
                };
                if let Some(max) = row.max_rank.filter(|m| *m > 0) {
                    caption(ui, tr("RANK VIEW"));
                    let mut r = if let Variant::Rank(r) = variant { r } else { 0 };
                    let before = r;
                    egui::ComboBox::from_id_salt("rank-view").width(ui.available_width()).selected_text(RichText::new(format!("R{r}")).size(12.0)).show_ui(ui, |ui| {
                        ui.selectable_value(&mut r, 0, "R0");
                        ui.selectable_value(&mut r, max, format!("R{max}"));
                    });
                    if r != before {
                        self.rank_view = Some(r);
                        backend.market(MarketCmd::TopOrders { slug: slug.clone(), variant: Variant::Rank(r) });
                        backend.prices(PriceCmd::Request(vec![(slug.clone(), Variant::Rank(r))]));
                    }
                }
                ui.columns(2, |cols| {
                    for (i, (title, id, best)) in [(tr("WTS SORT"), "wts-sort", tr("Best price")), (tr("WTB SORT"), "wtb-sort", tr("Best offer"))].into_iter().enumerate() {
                        let ui = &mut cols[i];
                        caption(ui, title);
                        let by_rep = if i == 0 { &mut self.sort_by_reputation.0 } else { &mut self.sort_by_reputation.1 };
                        egui::ComboBox::from_id_salt(id).width(ui.available_width()).selected_text(RichText::new(if *by_rep { tr("Reputation") } else { best }).size(12.0)).show_ui(ui, |ui| {
                            ui.selectable_value(by_rep, false, best);
                            ui.selectable_value(by_rep, true, tr("Reputation"));
                        });
                    }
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
                        && let Some(item) = state.catalog.as_ref().and_then(|c| c.by_slug(&slug))
                    {
                        let suggested = match kind {
                            OrderType::Sell => best_wts.or_else(|| state.row_price(&row)),
                            OrderType::Buy => best_wtb.or_else(|| state.row_price(&row).map(|p| p * 0.8)),
                        };
                        self.sell = Some(SellDraft {
                            order_type: kind,
                            item_id: item.id.clone(),
                            name: row.name.clone(),
                            variant,
                            platinum: (suggested.unwrap_or(1.0).round() as u32).max(1),
                            quantity: 1,
                        });
                    }
                }
            });
            if book.is_none() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(tr("Loading order book…")).color(TEXT_MUTED()));
                });
                return;
            }
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.columns(2, |cols| {
                    for (ui, (title, list, total, color)) in cols.iter_mut().zip([
                        ("WTS", &sells, book.as_ref().map(|b| b.sell.len()).unwrap_or(0), POSITIVE()),
                        ("WTB", &buys, book.as_ref().map(|b| b.buy.len()).unwrap_or(0), NEGATIVE()),
                    ]) {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        egui::Frame::new().fill(alpha(color, 0.10)).stroke(Stroke::new(1.0, alpha(color, 0.4))).corner_radius(RADIUS_SM()).inner_margin(Margin::same(4)).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.vertical_centered(|ui| ui.label(RichText::new(title).family(theme::body_strong()).size(12.5).color(color)));
                        });
                        if list.is_empty() {
                            let hidden = total.saturating_sub(list.len());
                            ui.add_space(6.0);
                            ui.label(RichText::new(if title == "WTS" { tr("No sell orders") } else { tr("No buy orders") }).size(11.5).color(TEXT_MUTED()));
                            if hidden > 0 {
                                ui.label(RichText::new(trf("{} offline, hidden by the filter", &[&hidden])).size(11.0).color(TEXT_MUTED()));
                            }
                        }
                        let shown = if title == "WTS" { &mut self.orders_shown.0 } else { &mut self.orders_shown.1 };
                        for o in list.iter().take(*shown) {
                            egui::Frame::new().stroke(Stroke::new(1.0, BORDER())).inner_margin(Margin::symmetric(6, 5)).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.spacing_mut().item_spacing.y = 3.0;
                                // Name, then status, quantity and price on one line.
                                kit::split_row(
                                    ui,
                                    |ui| {
                                        ui.label(RichText::new(o.user_name.as_deref().unwrap_or("?")).size(12.0));
                                    },
                                    |ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        ui.label(RichText::new(o.price_text()).family(theme::body_strong()).size(12.0).color(ACCENT_BRIGHT()))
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
                                if let Some(r) = o.rank {
                                    ui.label(RichText::new(format!("R{r}")).size(10.5).color(TEXT_MUTED()));
                                }
                                ui.columns(2, |c| {
                                    if let Some(w) = o.whisper(&row.name)
                                        && c[0].add_sized([c[0].available_width(), 20.0], egui::Button::new(RichText::new(tr("Whisper")).size(11.5))).on_hover_text(&w).clicked()
                                    {
                                        c[0].ctx().copy_text(w);
                                    }
                                    if let Some(url) = o.profile_url()
                                        && c[1].add_sized([c[1].available_width(), 20.0], egui::Button::new(RichText::new(tr("Profile")).size(11.5))).clicked()
                                    {
                                        c[1].ctx().open_url(egui::OpenUrl::new_tab(url));
                                    }
                                });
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
                    }
                });
            });
        });
    }

    fn sell_dialog(&mut self, ui: &mut Ui, state: &AppState, backend: &Backend) {
        let Some(draft) = &mut self.sell else { return };
        let mut submit = false;
        let mut cancel = false;
        egui::Modal::new(egui::Id::unique("sell")).show(ui.ctx(), |ui| {
            ui.set_width(360.0);
            let verb = if draft.order_type == OrderType::Sell { tr("Sell") } else { tr("Buy") };
            ui.label(RichText::new(format!("{verb} {}", draft.name)).font(FontId::new(22.0, theme::display_bold())));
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
                match draft.variant {
                    Variant::Rank(r) => {
                        ui.label(tr("Rank"));
                        ui.label(r.to_string());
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
            }]);
        }
        if submit || cancel {
            self.sell = None;
        }
    }

    fn bulk_lines(&self, state: &AppState) -> Vec<BulkLine> {
        let catalog = state.catalog.as_deref();
        state
            .rows
            .iter()
            .filter(|r| self.bulk_selected.contains(&row_key(r)))
            .filter_map(|r| {
                let item = catalog?.by_slug(r.wfm_slug.as_deref()?)?;
                Some(BulkLine {
                    item_id: item.id.clone(),
                    name: r.name.clone(),
                    variant: r.variant(),
                    platinum: state.row_price(r).map(|p| p.round().max(1.0) as u32).unwrap_or(1),
                    quantity: r.count.min(999) as u32,
                    include: true,
                })
            })
            .collect()
    }

    fn bulk_dialog_ui(&mut self, ui: &mut Ui, state: &AppState, backend: &Backend) {
        let Some(lines) = &mut self.bulk_dialog else { return };
        let mut submit = false;
        let mut cancel = false;
        egui::Modal::new(egui::Id::unique("bulk")).show(ui.ctx(), |ui| {
            ui.set_width(560.0);
            ui.label(RichText::new(tr("Bulk sell")).font(FontId::new(24.0, theme::display_bold())));
            if state.session.is_none() {
                ui.label(tr("Sign in to warframe.market in the Market view first."));
                cancel = ui.button(tr("Close")).clicked();
                return;
            }
            ui.label(RichText::new(tr("Check quantities, ranks and prices. Prices default to the 48h average.")).color(TEXT_SECONDARY()));
            egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                egui::Grid::new("bulk-grid").striped(true).num_columns(4).show(ui, |ui| {
                    for h in ["", tr("Item"), tr("Qty"), tr("Price")] {
                        kit::caption(ui, h);
                    }
                    ui.end_row();
                    for l in lines.iter_mut() {
                        ui.checkbox(&mut l.include, "");
                        ui.label(match l.variant {
                            Variant::Base => l.name.clone(),
                            v => format!("{} ({})", l.name, v.label()),
                        });
                        ui.add(egui::DragValue::new(&mut l.quantity).range(1..=999));
                        ui.add(egui::DragValue::new(&mut l.platinum).range(1..=100_000).suffix(" p"));
                        ui.end_row();
                    }
                });
            });
            let n = lines.iter().filter(|l| l.include).count();
            ui.horizontal(|ui| {
                submit = n > 0 && kit::primary_button(ui, &trn("  Create {} listing  ", "  Create {} listings  ", (n) as u64, &[&n])).clicked();
                cancel = kit::ghost_button(ui, tr("Cancel")).clicked();
            });
        });
        if submit {
            let orders = lines
                .iter()
                .filter(|l| l.include)
                .map(|l| NewOrder {
                    item_id: l.item_id.clone(),
                    order_type: OrderType::Sell,
                    platinum: l.platinum,
                    quantity: l.quantity,
                    variant: l.variant,
                    visible: true,
                })
                .collect();
            backend.create_orders(orders);
            self.bulk_selected.clear();
            self.bulk_mode = false;
        }
        if submit || cancel {
            self.bulk_dialog = None;
        }
    }

    fn sets_ui(&mut self, ui: &mut Ui, state: &AppState, backend: &Backend) {
        let (Some(inv), Some(db)) = (&state.inventory, &state.db) else { return };
        let empty = Catalog::default();
        let catalog = state.catalog.as_deref().unwrap_or(&empty);
        ui.horizontal(|ui| {
            kit::search(ui, &mut self.search, tr("Search sets..."), 240.0);
            ui.checkbox(&mut self.show_incomplete_sets, tr("Show incomplete sets"));
        });
        ui.add_space(6.0);
        let q = self.search.trim().to_lowercase();
        let incomplete = self.show_incomplete_sets;
        let all = self.sets.get(DataKey::of(state).with(u64::from(incomplete)), || full_sets::compute(inv, db, catalog, incomplete));
        let sets: Vec<&full_sets::FullSet> = all.iter().filter(|s| q.is_empty() || s.name.to_lowercase().contains(&q)).collect();
        if sets.is_empty() {
            kit::empty(ui, tr("No sets"), tr("No complete sets can be put together from the parts you own."));
            return;
        }
        // Sets are not inventory rows, so their prices are asked for here, once.
        // Every set once, cached or not: the price worker skips fresh prices and
        // refreshes expired ones.
        let missing: Vec<(String, Variant)> = sets
            .iter()
            .filter_map(|s| s.slug.clone())
            .filter(|slug| self.sets_requested.insert(slug.clone()))
            .map(|slug| (slug, Variant::Base))
            .collect();
        if !missing.is_empty() {
            backend.prices(PriceCmd::Request(missing));
        }
        // Header plus one row per part: 4-part sets (frames) need a taller card.
        let heights: Vec<f32> = sets.iter().map(|s| 76.0 + s.parts.len() as f32 * 32.0).collect();
        let mut clicked: Option<usize> = None;
        let selected = self.selected.clone();
        let mut cards = kit::GridSection::new(300.0, 0.0, sets.len(), |ui, i| {
            let set = &sets[i];
            let color = if selected.as_deref() == Some(set_key(&set.result).as_str()) {
                Some(ACCENT())
            } else if set.complete > 0 {
                Some(alpha(POSITIVE(), 0.45))
            } else {
                None
            };
            let resp = kit::grid_card(ui, color, |ui| {
                egui::Frame::new().inner_margin(Margin::same(12)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let image = kit::remote_image(ui, db.image_url(&set.result).as_deref(), vec2(40.0, 40.0));
                        if state.mastered.contains(&set.result) {
                            badge(ui, image.rect.left_top(), "M", POSITIVE());
                            image.on_hover_text(tr("Mastered"));
                        }
                        ui.vertical(|ui| {
                            kit::card_title(ui, &set.name);
                            ui.horizontal(|ui| {
                                let c = if set.complete > 0 { POSITIVE() } else { WARNING() };
                                kit::pill(ui, &trf("{} complete", &[&set.complete]), c);
                                if let Some(slug) = &set.slug {
                                    kit::plat(ui, state.price(slug, Variant::Base), 13.0);
                                }
                            });
                        });
                    });
                    ui.add_space(4.0);
                    for p in &set.parts {
                        ui.horizontal(|ui| {
                            ui.add(egui::Label::new(RichText::new(&p.name).size(12.5).color(TEXT_SECONDARY())).truncate());
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let ok = p.owned >= p.needed;
                                ui.label(RichText::new(if ok { "✔" } else { "✖" }).size(11.0).color(if ok { POSITIVE() } else { NEGATIVE() }));
                                ui.label(RichText::new(format!("{}/{}", p.owned, p.needed)).size(12.5));
                            });
                        });
                    }
                });
            });
            if resp.on_hover_text(tr("Open market listings")).clicked() {
                clicked = Some(i);
            }
        });
        let reveal = selected.as_deref().and_then(|k| sets.iter().position(|s| set_key(&s.result) == k));
        cards = cards.heights(|i| heights[i]).reveal(reveal);
        kit::grid_sections(ui, vec![cards]);

        // Keep the open panel in step with the inventory: new counts after a
        // refresh, closed once the set can no longer be put together.
        if let Some(open) = &self.selected_set {
            match sets.iter().find(|s| s.result == open.unique_name && s.slug.is_some()) {
                Some(set) => self.selected_set = Some(set_row(set, db)),
                None => {
                    self.selected_set = None;
                    self.selected = None;
                }
            }
        }

        let Some(set) = clicked.map(|i| &sets[i]) else { return };
        let Some(slug) = set.slug.clone() else {
            // Not listed as a set on warframe.market: show the item instead.
            self.pending_open = Some(set.result.clone());
            return;
        };
        let row = set_row(set, db);
        self.selected = Some(set_key(&row.unique_name));
        self.selected_set = Some(row);
        self.rank_view = None;
        backend.prices(PriceCmd::Request(vec![(slug.clone(), Variant::Base)]));
        backend.market(MarketCmd::TopOrders { slug, variant: Variant::Base });
    }
}

/// Gold-outlined "WTS R3 / 15p" box.
fn price_box(ui: &mut Ui, label: &str, value: Option<&str>) {
    egui::Frame::new()
        .fill(alpha(ACCENT(), 0.06))
        .stroke(Stroke::new(1.0, alpha(ACCENT(), 0.45)))
        .corner_radius(RADIUS_SM())
        .inner_margin(Margin::symmetric(6, 3))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(RichText::new(label).size(10.5).color(TEXT_SECONDARY()));
            ui.label(RichText::new(value.unwrap_or("-")).family(theme::body_strong()).color(if value.is_some() { ACCENT_BRIGHT() } else { TEXT_MUTED() }));
        });
}
