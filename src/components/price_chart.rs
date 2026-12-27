//! warframe.market's item statistics in the order book's Statistics tab (no
//! original: WFHelper opened the site's page). As on the site: trade stats
//! (closed trades) and listing stats (one side's open listings, WTS or WTB),
//! over 48 hours or 90 days, per rank or refinement, as a price chart above a
//! volume chart that share one time axis.

use std::ops::RangeInclusive;

use chrono::{DateTime, Datelike, Local, TimeZone, Timelike, Utc};
use egui::{Color32, Id, Layout, Margin, RichText, Stroke, Ui};
use egui_plot::{Bar, BarChart, BoxElem, BoxPlot, BoxSpread, Corner, FilledArea, GridInput, GridMark, Legend, Line, LineStyle, Plot, PlotUi, VLine};
use fluffyframe_core::services::wfm_orders::OrderType;
use fluffyframe_core::services::wfm_statistics::{Bucket, Statistics};
use fluffyframe_core::services::wfm_stats_price::Variant;

use crate::components::format::{ago, compact, month, weekday};
use crate::components::order_book::plat_text;
use crate::components::ui as kit;
use crate::i18n::{tr, trf};
use crate::ipc::{Backend, MarketCmd};
use crate::stores::AppState;
use crate::theme::{self, *};

/// The site's two ranges: hourly buckets over 48 hours, daily over 90 days.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Period {
    Hours,
    Days,
}

impl Period {
    /// One bucket, in seconds (the time axis' unit).
    fn step(self) -> f64 {
        match self {
            Period::Hours => 3600.0,
            Period::Days => 86_400.0,
        }
    }
}

/// The site's two charts: trades that closed, and the listings open at the time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Source {
    Trades,
    Listings,
}

/// Prices further than this factor from a bucket's median are left out of the
/// price axis: one 1000p troll listing would flatten everything else. Zooming
/// out still shows them.
const OUTLIER_FACTOR: f64 = 3.0;

/// Width of the price axis on both charts, so their time axes line up.
const Y_AXIS_WIDTH: f32 = 64.0;

/// Statistics older than this are fetched again when the tab is shown (the
/// site adds a bucket an hour).
const STALE_SECS: i64 = 30 * 60;

pub struct PriceChart {
    source: Source,
    period: Period,
    /// The pool picked here; `None` follows the order book's.
    pool: Option<Variant>,
    /// The bucket under the pointer (its time), drawn on both charts.
    hover: Option<f64>,
    /// The item whose statistics were last asked for.
    requested: Option<String>,
}

impl Default for PriceChart {
    fn default() -> Self {
        Self { source: Source::Trades, period: Period::Days, pool: None, hover: None, requested: None }
    }
}

fn x(b: &Bucket) -> f64 {
    b.time.timestamp() as f64
}

fn local(secs: f64) -> Option<DateTime<Local>> {
    Local.timestamp_opt(secs as i64, 0).single()
}

/// "6 Dec"
fn day_label(t: DateTime<Local>) -> String {
    format!("{} {}", t.day(), month(t.month()))
}

/// Time axis marks on whole local hours or days, about one per 100 px.
fn time_marks(input: GridInput, width_px: f32) -> Vec<GridMark> {
    const STEPS: [f64; 10] = [3600.0, 7200.0, 10_800.0, 21_600.0, 43_200.0, 86_400.0, 172_800.0, 604_800.0, 1_209_600.0, 2_592_000.0];
    let (x0, x1) = input.bounds;
    let wanted = ((width_px / 100.0).max(2.0)) as f64;
    let step = STEPS.into_iter().find(|s| (x1 - x0) / s <= wanted).unwrap_or(STEPS[STEPS.len() - 1]);
    // Aligned to local midnight, not UTC's.
    let offset = local(x0).map_or(0, |t| t.offset().local_minus_utc()) as f64;
    let mut v = ((x0 + offset) / step).ceil() * step - offset;
    let mut marks = Vec::new();
    while v <= x1 && marks.len() < 64 {
        marks.push(GridMark { value: v, step_size: step });
        v += step;
    }
    marks
}

/// Value axis marks on round steps (1, 2 or 5 times a power of ten), about one
/// per 40 px: the default spacer labels every 1p on a narrow range.
fn value_marks(input: GridInput, height_px: f32) -> Vec<GridMark> {
    let (y0, y1) = input.bounds;
    let wanted = (height_px / 40.0).max(2.0) as f64;
    let raw = ((y1 - y0) / wanted).max(0.01);
    let magnitude = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0].into_iter().map(|m| m * magnitude).find(|s| *s >= raw).unwrap_or(10.0 * magnitude);
    let mut v = (y0 / step).ceil() * step;
    let mut marks = Vec::new();
    while v <= y1 && marks.len() < 64 {
        marks.push(GridMark { value: v, step_size: step });
        v += step;
    }
    marks
}

/// "14:00" on a short range, a day's date at midnight and on a long range.
fn time_label(mark: GridMark, range: &RangeInclusive<f64>) -> String {
    let Some(t) = local(mark.value) else { return String::new() };
    if range.end() - range.start() <= 3.0 * 86_400.0 && (t.hour(), t.minute()) != (0, 0) {
        t.format("%H:%M").to_string()
    } else {
        day_label(t)
    }
}

/// Lowest and highest of `values`, padded, for the visible part of a chart.
fn padded_range(values: impl Iterator<Item = f64>) -> Option<(f64, f64)> {
    let (lo, hi) = values.filter(|v| v.is_finite()).fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
    if lo > hi {
        return None;
    }
    let pad = ((hi - lo) * 0.08).max(hi * 0.02).max(0.5);
    Some(((lo - pad).max(0.0), hi + pad))
}

/// The prices of a bucket the price axis makes room for.
fn axis_prices(b: &Bucket) -> Vec<f64> {
    let mut v: Vec<f64> = [b.median, b.weighted_average].into_iter().chain(b.moving_avg).chain(b.donch_top).chain(b.donch_bot).chain(b.open).chain(b.close).collect();
    let near = |p: f64| b.median <= 0.0 || (p >= b.median / OUTLIER_FACTOR && p <= b.median * OUTLIER_FACTOR);
    v.extend([b.min, b.max].into_iter().filter(|p| near(*p)));
    v.retain(|p| *p > 0.0);
    v
}


/// One figure over the charts (original: the order book's price tiles).
fn tile(ui: &mut Ui, label: &str, value: String, color: Color32) {
    egui::Frame::new().fill(BG_RAISED()).stroke(Stroke::new(1.0, BORDER())).corner_radius(RADIUS_SM()).inner_margin(Margin::symmetric(8, 5)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.label(RichText::new(label.to_uppercase()).size(10.5).color(TEXT_MUTED()));
        ui.label(RichText::new(value).family(theme::body_strong()).size(13.0).color(color));
    });
}

/// Figures as tiles: in one row when they fit, else in balanced rows.
fn tiles(ui: &mut Ui, items: &[(&str, String, Color32)]) {
    let per_row = kit::balanced(kit::fit_columns(ui, 96.0, items.len()), items.len());
    for chunk in items.chunks(per_row) {
        ui.columns(per_row, |cols| {
            for (col, (label, value, color)) in cols.iter_mut().zip(chunk) {
                tile(col, label, value.clone(), *color);
            }
        });
    }
}

fn side_color(side: OrderType) -> Color32 {
    match side {
        OrderType::Sell => POSITIVE(),
        OrderType::Buy => NEGATIVE(),
    }
}

impl PriceChart {
    /// A new item is shown: its own pool again.
    pub fn reset(&mut self) {
        self.pool = None;
        self.hover = None;
    }

    /// Asks for `slug`'s statistics again (the order book's Refresh), if they
    /// were ever shown.
    pub fn refresh(&mut self, backend: &Backend, state: &AppState, slug: &str) {
        if state.statistics.contains_key(slug) {
            backend.market(MarketCmd::Statistics(slug.to_string()));
        }
    }

    /// The tab's contents, filling `ui`. `book_pool` is the order book's rank or
    /// refinement, the default here; `side` is its WTS/WTB toggle, which the
    /// listing stats share.
    pub fn ui(&mut self, ui: &mut Ui, state: &AppState, backend: &Backend, slug: &str, book_pool: Variant, side: &mut OrderType) {
        let stats = state.statistics.get(slug);
        if self.requested.as_deref() != Some(slug) {
            self.requested = Some(slug.to_string());
            let fresh = stats.and_then(|s| s.as_ref().ok()).is_some_and(|s| Utc::now().timestamp() - s.fetched_at < STALE_SECS);
            if !fresh {
                backend.market(MarketCmd::Statistics(slug.to_string()));
            }
        }
        let loaded = stats.and_then(|s| s.as_ref().ok());
        let pools = loaded.map(|s| s.pools()).unwrap_or_default();
        let mut pool = self.pool.filter(|p| pools.contains(p)).unwrap_or(book_pool);
        if let Some(first) = pools.first()
            && !pools.contains(&pool)
        {
            pool = *first;
        }

        kit::tabs(ui, &mut self.source, &[(Source::Trades, tr("Trade stats").into()), (Source::Listings, tr("Listing stats").into())]);
        ui.horizontal_wrapped(|ui| {
            if self.source == Source::Listings {
                kit::segmented(ui, side, &[(OrderType::Sell, "WTS"), (OrderType::Buy, "WTB")]);
            }
            kit::segmented(ui, &mut self.period, &[(Period::Hours, tr("48 hours")), (Period::Days, tr("90 days"))]);
            if pools.len() > 1 {
                let labels: Vec<(Variant, String)> = pools.iter().map(|p| (*p, p.label())).collect();
                let options: Vec<(Variant, &str)> = labels.iter().map(|(p, l)| (*p, l.as_str())).collect();
                if kit::segmented(ui, &mut pool, &options) {
                    self.pool = Some(pool);
                }
            }
            if let Some(t) = loaded.and_then(|s| DateTime::<Utc>::from_timestamp(s.fetched_at, 0)) {
                ui.with_layout(Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(trf("Updated {}", &[&ago(t)])).size(11.5).color(TEXT_MUTED()));
                });
            }
        });
        ui.add_space(4.0);

        match stats {
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(tr("Loading statistics…")).color(TEXT_MUTED()));
                });
            }
            Some(Err(e)) => {
                ui.label(RichText::new(trf("Couldn't load statistics: {}", &[e])).color(NEGATIVE()));
            }
            Some(Ok(s)) => self.charts(ui, s, slug, pool, *side),
        }
    }

    fn charts(&mut self, ui: &mut Ui, stats: &Statistics, slug: &str, pool: Variant, side: OrderType) {
        let all = match (self.source, self.period) {
            (Source::Trades, Period::Hours) => &stats.closed_48h,
            (Source::Trades, Period::Days) => &stats.closed_90d,
            (Source::Listings, Period::Hours) => &stats.live_48h,
            (Source::Listings, Period::Days) => &stats.live_90d,
        };
        let side = (self.source == Source::Listings).then_some(side);
        let rows: Vec<&Bucket> = all.iter().filter(|b| b.in_pool(pool) && side.is_none_or(|s| b.order_type == Some(s))).collect();
        if rows.is_empty() {
            kit::empty(ui, tr("No statistics"), tr("warframe.market has nothing for this item in this period."));
            return;
        }
        match side {
            None => trade_summary(ui, &rows),
            Some(s) => listing_summary(ui, &rows, s),
        }
        ui.add_space(6.0);

        // Fresh zoom per view: each one starts fitted to its own data.
        let id = Id::unique(("price-chart", slug, self.source, side, self.period, pool));
        let period = self.period;
        let step = period.step();
        let width = ui.available_width();
        let gap = ui.spacing().item_spacing.y;
        let price_height = ((ui.available_height() - gap) * 0.7).max(140.0);
        let hover = self.hover;
        let plot = |salt: &str, height: f32| {
            Plot::new(salt)
                .id(id.with(salt))
                .height(height)
                .link_axis(id, [true, false])
                .allow_zoom([true, false])
                .allow_drag([true, false])
                .allow_scroll([true, false])
                .allow_boxed_zoom(false)
                .show_x(false)
                .show_y(false)
                .show_crosshair(false)
                .label_formatter(|_| None)
                .y_axis_min_width(Y_AXIS_WIDTH)
                .x_grid_spacer(move |input| time_marks(input, width))
                .x_axis_formatter(time_label)
                .y_grid_spacer(move |input| value_marks(input, height))
        };
        let hover_line = |plot_ui: &mut PlotUi| {
            if let Some(t) = hover {
                plot_ui.vline(VLine::new("", t).color(alpha(TEXT(), 0.45)).width(1.0).allow_hover(false));
            }
        };

        let price = plot("price", price_height)
            .show_axes([false, true])
            .y_axis_formatter(|mark, _| plat_text(mark.value))
            .legend(Legend::default().position(Corner::LeftTop).background_alpha(0.7).follow_insertion_order(true))
            .show(ui, |plot_ui| {
                match side {
                    None => closed_prices(plot_ui, &rows, step),
                    Some(s) => listing_prices(plot_ui, &rows, s),
                }
                hover_line(plot_ui);
                fit_y(plot_ui, &rows, axis_prices);
            });
        let volume = plot("volume", (ui.available_height() - gap).max(70.0))
            .y_axis_formatter(|mark, _| if mark.value >= 0.0 { compact(mark.value.round() as u64) } else { String::new() })
            .show(ui, |plot_ui| {
                let (name, color) = match side {
                    None => (tr("Volume"), ACCENT()),
                    Some(s) => (tr("Listings"), side_color(s)),
                };
                let bars = rows.iter().map(|b| Bar::new(x(b), b.volume).width(step * 0.6)).collect();
                plot_ui.bar_chart(BarChart::new(name, bars).color(alpha(color, 0.8)).allow_hover(false));
                hover_line(plot_ui);
                fit_y(plot_ui, &rows, |b| vec![0.0, b.volume]);
            });

        // Snap the pointer to the nearest bucket; its figures follow the pointer.
        self.hover = None;
        for chart in [&price, &volume] {
            let Some(pos) = chart.response.hover_pos().filter(|_| chart.response.hovered()) else { continue };
            let at = chart.transform.value_from_position(pos).x;
            let Some(nearest) = rows.iter().map(|b| x(b)).min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs())) else { continue };
            if (nearest - at).abs() > step {
                continue;
            }
            self.hover = Some(nearest);
            if let Some(b) = rows.iter().find(|b| x(b) == nearest) {
                chart.response.clone().on_hover_ui_at_pointer(|ui| details(ui, b, period, side.is_none()));
            }
        }
    }
}

fn fit_y(plot_ui: &mut PlotUi, rows: &[&Bucket], values: impl Fn(&Bucket) -> Vec<f64>) {
    let bounds = plot_ui.plot_bounds();
    let (x0, x1) = (bounds.min()[0], bounds.max()[0]);
    let visible = rows.iter().filter(|b| (x0..=x1).contains(&x(b))).flat_map(|b| values(b));
    if let Some((lo, hi)) = padded_range(visible) {
        plot_ui.set_plot_bounds_y(lo..=hi);
    }
}

fn points(rows: &[&Bucket], value: impl Fn(&Bucket) -> Option<f64>) -> Vec<[f64; 2]> {
    rows.iter().filter_map(|b| value(b).filter(|v| *v > 0.0).map(|v| [x(b), v])).collect()
}

/// Candles (open/close bodies, min/max wicks), the Donchian channel, and the
/// median, average and moving average lines, as on the site's chart.
fn closed_prices(plot_ui: &mut PlotUi, rows: &[&Bucket], step: f64) {
    let band: Vec<&&Bucket> = rows.iter().filter(|b| b.donch_top.is_some() && b.donch_bot.is_some()).collect();
    if band.len() > 1 {
        let xs: Vec<f64> = band.iter().map(|b| x(b)).collect();
        let bottom: Vec<f64> = band.iter().filter_map(|b| b.donch_bot).collect();
        let top: Vec<f64> = band.iter().filter_map(|b| b.donch_top).collect();
        plot_ui.add(
            FilledArea::new(tr("Donchian channel"), &xs, &bottom, &top)
                .fill_color(alpha(INFO(), 0.08))
                .stroke(Stroke::new(1.0, alpha(INFO(), 0.35)))
                .allow_hover(false),
        );
    }
    let candles: Vec<BoxElem> = rows
        .iter()
        .filter_map(|b| {
            let (open, close) = (b.open?, b.close?);
            let color = if close >= open { POSITIVE() } else { NEGATIVE() };
            let (low, high) = (open.min(close), open.max(close));
            Some(
                BoxElem::new(x(b), BoxSpread::new(b.min.min(low), low, close, high, b.max.max(high)))
                    .box_width(step * 0.6)
                    .whisker_width(0.0)
                    .fill(alpha(color, 0.55))
                    .stroke(Stroke::new(1.0, color)),
            )
        })
        .collect();
    plot_ui.box_plot(BoxPlot::new(tr("Open/Close"), candles).color(POSITIVE()).allow_hover(false));
    plot_ui.line(Line::new(tr("Median"), points(rows, |b| Some(b.median))).color(ACCENT_BRIGHT()).width(2.0).allow_hover(false));
    plot_ui.line(Line::new(tr("Average"), points(rows, |b| Some(b.weighted_average))).color(alpha(TEXT(), 0.85)).width(1.5).allow_hover(false));
    plot_ui.line(
        Line::new(tr("Moving average"), points(rows, |b| b.moving_avg))
            .color(INFO())
            .width(1.5)
            .style(LineStyle::dashed_loose())
            .allow_hover(false),
    );
}


/// One side's min-max range, median and average: where sellers ask (or buyers bid).
fn listing_prices(plot_ui: &mut PlotUi, rows: &[&Bucket], side: OrderType) {
    let color = side_color(side);
    // Ranges cut to the axis' outlier limit, like the axis itself.
    let near = |b: &Bucket, p: f64| if b.median > 0.0 { p.clamp(b.median / OUTLIER_FACTOR, b.median * OUTLIER_FACTOR) } else { p };
    if rows.len() > 1 {
        let xs: Vec<f64> = rows.iter().map(|b| x(b)).collect();
        let low: Vec<f64> = rows.iter().map(|b| near(b, b.min)).collect();
        let high: Vec<f64> = rows.iter().map(|b| near(b, b.max)).collect();
        plot_ui.add(FilledArea::new(tr("Min/Max"), &xs, &low, &high).fill_color(alpha(color, 0.12)).stroke(Stroke::new(1.0, alpha(color, 0.3))).allow_hover(false));
    }
    plot_ui.line(Line::new(tr("Median"), points(rows, |b| Some(b.median))).color(color).width(2.0).allow_hover(false));
    plot_ui.line(Line::new(tr("Average"), points(rows, |b| Some(b.weighted_average))).color(alpha(TEXT(), 0.85)).width(1.5).allow_hover(false));
}

/// A bucket's figures, in the pointer's tooltip.
fn details(ui: &mut Ui, b: &Bucket, period: Period, trades: bool) {
    if let Some(t) = local(x(b)) {
        let when = match period {
            Period::Hours => format!("{} {} {}–{}", weekday(t.weekday()), day_label(t), t.format("%H:%M"), (t + chrono::Duration::hours(1)).format("%H:%M")),
            Period::Days => format!("{} {} {}", weekday(t.weekday()), day_label(t), t.year()),
        };
        ui.label(RichText::new(when).family(theme::body_strong()));
    }
    let plat = |p: Option<f64>| p.filter(|p| *p > 0.0).map_or("—".to_string(), plat_text);
    egui::Grid::new("price-chart-tip").num_columns(2).spacing([14.0, 2.0]).show(ui, |ui| {
        let mut row = |label: &str, value: String| {
            ui.label(RichText::new(label).color(TEXT_MUTED()));
            ui.label(value);
            ui.end_row();
        };
        row(if trades { tr("Volume") } else { tr("Listings") }, compact(b.volume as u64));
        if trades {
            row(tr("Open price"), plat(b.open));
            row(tr("Close price"), plat(b.close));
        }
        row(tr("Min"), plat(Some(b.min)));
        row(tr("Max"), plat(Some(b.max)));
        row(tr("Average"), plat(Some(b.weighted_average)));
        row(tr("Median"), plat(Some(b.median)));
        if trades {
            row(tr("Moving average"), plat(b.moving_avg));
            if let (Some(bottom), Some(top)) = (b.donch_bot, b.donch_top) {
                row(tr("Donchian channel"), format!("{} – {}", plat_text(bottom), plat_text(top)));
            }
        }
    });
}

/// Traded volume, its average price, the extremes and the latest median.
fn trade_summary(ui: &mut Ui, rows: &[&Bucket]) {
    let volume: f64 = rows.iter().map(|b| b.volume).sum();
    let weighted: f64 = rows.iter().map(|b| b.weighted_average * b.volume).sum();
    let average = (volume > 0.0).then_some(weighted / volume);
    let low = rows.iter().map(|b| b.min).filter(|p| *p > 0.0).min_by(f64::total_cmp);
    let high = rows.iter().map(|b| b.max).filter(|p| *p > 0.0).max_by(f64::total_cmp);
    let first = rows.iter().map(|b| b.median).find(|p| *p > 0.0);
    let last = rows.iter().rev().map(|b| b.median).find(|p| *p > 0.0);
    let plat = |p: Option<f64>| p.map_or("—".to_string(), plat_text);
    let (change, change_color) = match first.zip(last) {
        Some((a, b)) if a > 0.0 => {
            let pct = (b - a) / a * 100.0;
            (format!("{pct:+.0}%"), if pct > 0.5 { POSITIVE() } else if pct < -0.5 { NEGATIVE() } else { TEXT() })
        }
        _ => ("—".to_string(), TEXT()),
    };
    tiles(
        ui,
        &[
            (tr("Traded"), compact(volume as u64), TEXT()),
            (tr("Average"), plat(average), ACCENT_BRIGHT()),
            (tr("Lowest"), plat(low), TEXT()),
            (tr("Highest"), plat(high), TEXT()),
            (tr("Latest median"), plat(last), ACCENT_BRIGHT()),
            (tr("Change"), change, change_color),
        ],
    );
}

/// The side's latest bucket: what the listings look like now.
fn listing_summary(ui: &mut Ui, rows: &[&Bucket], side: OrderType) {
    let Some(b) = rows.last() else { return };
    let plat = |p: f64| if p > 0.0 { plat_text(p) } else { "—".to_string() };
    let color = side_color(side);
    tiles(
        ui,
        &[
            (tr("Listings"), compact(b.volume as u64), TEXT()),
            (tr("Lowest"), plat(b.min), color),
            (tr("Median"), plat(b.median), color),
            (tr("Average"), plat(b.weighted_average), TEXT()),
            (tr("Highest"), plat(b.max), TEXT()),
        ],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn value_marks_use_round_steps() {
        let marks = value_marks(GridInput { bounds: (64.0, 90.0), base_step_size: 0.1 }, 560.0);
        let values: Vec<f64> = marks.iter().map(|m| m.value).collect();
        assert_eq!(values, vec![64.0, 66.0, 68.0, 70.0, 72.0, 74.0, 76.0, 78.0, 80.0, 82.0, 84.0, 86.0, 88.0, 90.0]);
        let volume = value_marks(GridInput { bounds: (0.0, 7300.0), base_step_size: 1.0 }, 190.0);
        assert_eq!(volume.iter().map(|m| m.value).collect::<Vec<_>>(), vec![0.0, 2000.0, 4000.0, 6000.0]);
    }

    #[test]
    fn time_marks_fit_the_width() {
        let start = 1_764_000_000.0;
        let marks = time_marks(GridInput { bounds: (start, start + 90.0 * 86_400.0), base_step_size: 1.0 }, 1800.0);
        assert!(marks.len() <= 18 && marks.len() >= 6, "{}", marks.len());
        assert!(marks.windows(2).all(|w| w[1].value - w[0].value == marks[0].step_size));
    }

    #[test]
    fn axis_leaves_out_far_prices() {
        let b: Bucket = serde_json::from_value(serde_json::json!({
            "datetime": "2026-12-05T00:00:00Z", "volume": 3, "min_price": 1, "max_price": 1000,
            "median": 20.0, "wa_price": 21.0, "open_price": 19.0, "closed_price": 22.0
        }))
        .unwrap();
        let prices = axis_prices(&b);
        assert!(!prices.contains(&1000.0) && !prices.contains(&1.0));
        assert_eq!(padded_range(prices.into_iter()).map(|(lo, _)| lo < 19.0), Some(true));
    }
}
