//! Dashboard checklists: Daily, Weekly and Vendors (original: `src/components/world/DailiesTracker.svelte`,
//! `src/lib/world/dailies.ts`, `dailiesLive.ts`).
//!
//! Ticks persist in settings keyed by the reset they belong to, so a task clears
//! itself when its own period (daily, weekly, sortie, archon…) rolls over. Tasks
//! the inventory can vouch for (a claimed sortie, focus capped, netracells) tick
//! themselves; the manual tick stays for when the inventory is stale.

use chrono::{DateTime, Datelike, Utc};
use egui::{Align, FontId, Layout, RichText, Ui};
use fluffyframe_core::config::game_tables;
use fluffyframe_core::config::settings::Settings;
use fluffyframe_core::services::unlocks::{Feature, Requirement};
use fluffyframe_core::services::weekly::{self, Offer, WikiStock};
use fluffyframe_core::services::world_state::{self, Archimedea, WorldState};

use crate::assets;
use crate::components::{format, locked, ui as kit, widgets};
use crate::ipc::Backend;
use crate::stores::{self, AppState};
use crate::theme::{self, *};
use crate::i18n::{tr, tr_any, trf, trn};

/// Ticks done for `id` in the period ending at `period`.
pub fn progress(s: &Settings, id: &str, period: Option<DateTime<Utc>>) -> u32 {
    let Some(p) = period else { return 0 };
    s.checklist.get(&format!("{id}@{}", p.timestamp())).map_or(0, |n| *n as u32)
}

pub fn set_progress(s: &mut Settings, id: &str, period: Option<DateTime<Utc>>, n: u32) {
    let Some(p) = period else { return };
    let key = format!("{id}@{}", p.timestamp());
    if n == 0 {
        s.checklist.remove(&key);
    } else {
        s.checklist.insert(key, n as i64);
    }
    // Drop ticks of periods that already ended.
    let now = Utc::now().timestamp();
    s.checklist.retain(|k, _| k.rsplit('@').next().and_then(|t| t.parse::<i64>().ok()).is_none_or(|t| t > now));
}

/// One checklist entry.
pub struct Task<'a> {
    pub id: &'a str,
    pub title: &'a str,
    /// Item art for the header, by unique name.
    pub icon: Option<&'a str>,
    pub target: u32,
    /// When the task resets; ticks are keyed by it.
    pub period: Option<DateTime<Utc>>,
    /// Progress the inventory shows, if it shows any.
    pub detected: Option<u32>,
    /// Named parts ticked one by one (display text, in a stable order); the
    /// stored progress is then a bitmask over them and `target` is their count.
    pub parts: Vec<String>,
    /// Shown on hovering the title: what a compact card has no room to say.
    pub hint: Option<&'a str>,
    /// A page to open from the header, next to the tick (a vendor's wiki page).
    pub link: Option<&'a str>,
}

impl Task<'_> {
    pub fn done(&self, s: &Settings) -> u32 {
        let stored = progress(s, self.id, self.period);
        let stored = if self.parts.is_empty() { stored } else { stored.count_ones() };
        stored.max(self.detected.unwrap_or(0)).min(self.target)
    }
}

/// The feature a task belongs to, if the account has to unlock it first.
fn feature(id: &str) -> Option<Feature> {
    Some(match id {
        "sortie" => Feature::Sorties,
        "spIncursions" | "teshin" => Feature::SteelPath,
        "dailyFocus" => Feature::Focus,
        "archonHunt" => Feature::ArchonHunt,
        "circuitNormal" | "acrithis" => Feature::Duviri,
        "circuitSteelPath" => Feature::CircuitSteelPath,
        "deepArchimedea" => Feature::DeepArchimedea,
        "temporalArchimedea" => Feature::TemporalArchimedea,
        "netracells" | "bird3" => Feature::Laboratories,
        "icebind" => Feature::TheIcebind,
        "descendia" => Feature::Descendia,
        "calendar1999" => Feature::Hollvania,
        "ayatanHunt" => Feature::MaroosAyatanHunt,
        "yonta" => Feature::Zariman,
        "melica" => Feature::CephalonMelica,
        "nightcap" => Feature::Nightcap,
        "palladino" => Feature::Palladino,
        "natahgasa" => Feature::Natahgasa,
        _ => return None,
    })
}

/// What a task still needs when it is covered; covered tasks aren't counted either.
fn task_locked(state: &AppState, task: &Task) -> Option<Vec<Requirement>> {
    feature(task.id).and_then(|f| state.locked(f))
}

/// How a group of task cards is laid out and drawn.
#[derive(Clone, Copy)]
pub struct Cards {
    /// Narrowest a card gets before the row wraps.
    pub min_width: f32,
    pub max_cols: usize,
    /// Smaller title and icon, for cards that hold a line or two.
    pub compact: bool,
    /// The reset timer under the title. Off where the tasks reset together and
    /// the tab label already counts down to it.
    pub timer: bool,
}

impl Cards {
    pub const FULL: Self = Self { min_width: 300.0, max_cols: 3, compact: false, timer: true };
}

/// A task card: icon, title, reset timer and its tick (or counter), then `body`.
/// The card is padded to `min_height` (to match its row); returns the height its
/// contents need, so a row can shrink again when they do.
pub fn task_card(ui: &mut Ui, state: &AppState, s: &mut Settings, task: &Task, style: Cards, min_height: f32, body: impl FnOnce(&mut Ui)) -> f32 {
    let missing = task_locked(state, task);
    let compact = style.compact;
    let done = task.done(s);
    let height = kit::card(ui, |ui| {
        ui.set_width(ui.available_width());
        if let Some(missing) = &missing {
            locked::cover(ui, missing);
        } else {
            ui.horizontal(|ui| {
                if task.icon.is_some() {
                    widgets::item_icon(ui, state, task.icon, if compact { 24.0 } else { 34.0 });
                }
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    kit::split_row(
                        ui,
                        |ui| {
                            let color = if done >= task.target { TEXT_MUTED() } else { TEXT() };
                            let size = if compact { 14.0 } else { 16.0 };
                            let r = ui.label(RichText::new(task.title).font(FontId::new(size, theme::display_bold())).color(color));
                            if let Some(hint) = task.hint {
                                r.on_hover_text(hint);
                            }
                        },
                        |ui| {
                            if !task.parts.is_empty() {
                                ui.label(count_text(done, task.target));
                            } else if let Some(new) = tick_control(ui, done, task.target, task.detected) {
                                set_progress(s, task.id, task.period, new);
                            }
                            // Right to left: the link sits just before the tick.
                            if let Some(url) = task.link {
                                widgets::open_link(ui, tr("Wiki"), url);
                            }
                        },
                    );
                    if let Some(p) = task.period.filter(|_| style.timer) {
                        ui.horizontal(|ui| kit::timer(ui, &format::until(Some(p))));
                    }
                });
            });
            ui.add_space(2.0);
            parts(ui, s, task);
            body(ui);
        }
        let content = ui.min_rect();
        // Grown from the top to exactly `min_height`: `add_space` would also keep
        // the spacing after the last widget, and `set_min_height` counts from the
        // next widget's place, so either leaves the card taller than its row.
        if content.height() < min_height {
            ui.expand_to_include_rect(egui::Rect::from_min_size(content.min, egui::vec2(content.width(), min_height)));
        }
        content.height()
    });
    ui.add_space(8.0);
    height
}

/// One row with a tick per part of a [`Task::parts`] task.
fn parts(ui: &mut Ui, s: &mut Settings, task: &Task) {
    let mask = progress(s, task.id, task.period);
    for (i, part) in task.parts.iter().enumerate() {
        let bit = 1u32 << i;
        let done = mask & bit != 0;
        kit::split_row(
            ui,
            |ui| {
                let text = RichText::new(part).size(12.5).color(if done { TEXT_MUTED() } else { TEXT_SECONDARY() });
                ui.label(if done { text.strikethrough() } else { text });
            },
            |ui| {
                if kit::tick(ui, done).clicked() {
                    set_progress(s, task.id, task.period, mask ^ bit);
                }
            },
        );
    }
}

/// `2/5`, green once complete.
fn count_text(done: u32, target: u32) -> RichText {
    let color = if done >= target { POSITIVE() } else { TEXT_SECONDARY() };
    RichText::new(format!("{done}/{target}")).size(12.5).family(theme::body_strong()).color(color)
}

/// The tick, or for counted tasks a `−  2/5  +` counter; returns the new count.
fn tick_control(ui: &mut Ui, done: u32, target: u32, detected: Option<u32>) -> Option<u32> {
    let mut changed = None;
    let auto = detected.is_some_and(|d| d >= done && d > 0);
    if target > 1 {
        if ui.small_button("+").clicked() && done < target {
            changed = Some(done + 1);
        }
        ui.label(count_text(done, target));
        if ui.small_button("−").clicked() && done > 0 {
            changed = Some(done - 1);
        }
    } else {
        let r = kit::tick(ui, done >= target);
        let r = if auto { r.on_hover_text(tr("Done: your inventory shows it")) } else { r };
        if r.clicked() {
            changed = Some(if done >= target { 0 } else { target });
        }
    }
    changed
}

/// A muted line of card text.
fn note(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).size(12.5).color(TEXT_SECONDARY()));
}

/// Saves checklist ticks changed while drawing.
fn save(backend: &Backend, before: &Settings, after: &Settings) {
    if after.checklist != before.checklist {
        let checklist = after.checklist.clone();
        stores::update_settings(backend, |cur| cur.checklist = checklist);
    }
}

fn task<'a>(id: &'a str, title: &'a str, target: u32, period: Option<DateTime<Utc>>, detected: Option<u32>) -> Task<'a> {
    Task { id, title, icon: None, target, period, detected, parts: Vec::new(), hint: None, link: None }
}

/// Daily tasks, in card order.
fn daily_tasks<'a>(state: &'a AppState, ws: &'a WorldState, now: DateTime<Utc>) -> Vec<Task<'a>> {
    let day = Some(world_state::next_daily_reset(now));
    let p = state.inventory.as_ref().map(|i| &i.progress);
    let mut out = Vec::new();
    if let Some(x) = &ws.sortie {
        let claimed = p.map(|p| u32::from(!x.id.is_empty() && p.last_sortie.as_deref() == Some(x.id.as_str())));
        out.push(task("sortie", tr("Sortie"), 1, x.expiry, claimed));
    }
    // One tick per node; Tau's incursion is in no published list, so it gets a tick of its own.
    let mut parts: Vec<String> = ws.sp_incursions.iter().map(|n| format::node(n)).collect();
    parts.push(tr("Tau Incursion").to_string());
    out.push(Task { target: parts.len() as u32, parts, ..task("spIncursions", tr("Steel Path Incursions"), 0, day, None) });
    out.push(task("dailyFocus", tr("Daily Focus cap"), 1, day, p.and_then(|p| p.daily_focus).map(|l| u32::from(l <= 0))));
    out.push(task("syndicateStanding", tr("Syndicate standing"), 1, day, None));
    out
}

/// Weekly tasks, in card order.
fn weekly_tasks<'a>(state: &'a AppState, ws: &'a WorldState, now: DateTime<Utc>) -> Vec<Task<'a>> {
    let week = Some(world_state::next_weekly_reset(now));
    let p = state.inventory.as_ref().map(|i| &i.progress);
    let mut out = Vec::new();
    if let Some(x) = &ws.archon_hunt {
        let claimed = p.map(|p| u32::from(!x.id.is_empty() && p.last_archon_hunt.as_deref() == Some(x.id.as_str())));
        out.push(task("archonHunt", tr("Archon Hunt"), 1, x.expiry, claimed));
    }
    out.push(task("circuitNormal", tr("The Circuit"), 1, week, None));
    out.push(task("circuitSteelPath", tr("The Circuit (Steel Path)"), 1, week, None));
    let archimedea = |temporal: bool| ws.archimedea.iter().find(|a| a.temporal == temporal).and_then(|a| a.expiry).or(week);
    out.push(task("deepArchimedea", tr("Elite Deep Archimedea"), 1, archimedea(false), None));
    out.push(task("temporalArchimedea", tr("Elite Temporal Archimedea"), 1, archimedea(true), None));
    out.push(task("netracells", tr("Netracells"), 5, week, p.map(|p| p.netracells_done(now))));
    out.push(Task { hint: Some(tr("Three Cryobells per week; unused ones keep, up to six.")), ..task("icebind", tr("The Icebind"), 3, week, None) });
    out.push(task("descendia", tr("Descendia"), 1, ws.descendia.as_ref().and_then(|d| d.expiry).or(week), None));
    out.push(task("calendar1999", tr("1999 Calendar"), 1, ws.calendar.as_ref().and_then(|c| c.expiry).or(week), None));
    out.push(Task { icon: Some(weekly::maroo_sculpture(now).1), ..task("ayatanHunt", tr("Maroo's Ayatan Hunt"), 1, week, None) });
    out
}

/// What a task card shows under its header.
fn task_body(ui: &mut Ui, state: &AppState, ws: &WorldState, id: &str, now: DateTime<Utc>) {
    match id {
        "sortie" => {
            let Some(x) = &ws.sortie else { return };
            note(ui, &trf("Boss: {}", &[&tr_any(&x.boss)]));
            for m in &x.missions {
                let parts = [tr_any(&m.mission_type), format::node(&m.node), tr_any(&m.modifier)];
                note(ui, &parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" · "));
            }
        }
        "spIncursions" if ws.sp_incursions.is_empty() => note(ui, tr("Today's missions are unknown.")),
        "dailyFocus" => match state.inventory.as_ref().and_then(|i| i.progress.daily_focus) {
            Some(l) => note(ui, &trf("{} focus left today", &[&format::int(l.max(0) as u64)])),
            None => note(ui, tr("Needs an inventory to show what's left.")),
        },
        "syndicateStanding" => syndicate_standing(ui, state),
        "archonHunt" => {
            let Some(x) = &ws.archon_hunt else { return };
            let shard = world_state::archon_shard(&x.boss);
            let missions = x.missions.iter().map(|m| tr_any(&m.mission_type)).collect::<Vec<_>>().join(" · ");
            note(ui, &format!("{} - {} | {missions}", tr_any(&x.boss), tr_any(shard)));
        }
        "circuitNormal" => note(ui, &ws.circuit.as_ref().map(|c| names(&c.normal)).unwrap_or_default()),
        "circuitSteelPath" => note(ui, &ws.circuit.as_ref().map(|c| names(&c.steel_path)).unwrap_or_default()),
        "deepArchimedea" | "temporalArchimedea" => match ws.archimedea.iter().find(|a| a.temporal == (id == "temporalArchimedea")) {
            Some(a) => archimedea(ui, a),
            None => note(ui, tr("Not in the world state this week.")),
        },
        "descendia" => match &ws.descendia {
            Some(d) => descendia(ui, d),
            None => note(ui, tr("Not in the world state this week.")),
        },
        "calendar1999" => {
            if let Some(c) = &ws.calendar {
                note(ui, &trn("{} season · {} reward day", "{} season · {} reward days", c.rewards.len() as u64, &[&tr_any(&c.season), &c.rewards.len()]));
            }
        }
        "ayatanHunt" => note(ui, &trf("This week: {}", &[&weekly::maroo_sculpture(now).0])),
        _ => {}
    }
}

/// Task cards in responsive columns; ticks are saved when they change.
fn task_tab(ui: &mut Ui, state: &AppState, backend: &Backend, ws: &WorldState, tasks: &[Task], style: Cards) {
    if tasks.is_empty() {
        return;
    }
    let before = stores::settings(backend);
    let mut s = before.clone();
    let now = Utc::now();
    card_rows(ui, state, &mut s, tasks, style, |ui, t| task_body(ui, state, ws, t.id, now));
    save(backend, &before, &s);
}

/// Task cards in rows of as many as fit (up to `style.max_cols`), each `body`.
fn card_rows(ui: &mut Ui, state: &AppState, s: &mut Settings, tasks: &[Task], style: Cards, body: impl Fn(&mut Ui, &Task)) {
    let per_row = kit::balanced(kit::fit_columns(ui, style.min_width, style.max_cols), tasks.len());
    // Cards of a row share the tallest one's height, measured the frame before.
    let id = egui::Id::unique(("task-rows", tasks[0].id, per_row));
    let heights: Vec<f32> = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let mut measured = vec![0.0f32; tasks.len().div_ceil(per_row)];
    ui.columns(per_row, |cols| {
        for (i, t) in tasks.iter().enumerate() {
            let row = i / per_row;
            let h = task_card(&mut cols[i % per_row], state, s, t, style, heights.get(row).copied().unwrap_or(0.0), |ui| body(ui, t));
            measured[row] = measured[row].max(h);
        }
    });
    if measured.len() != heights.len() || measured.iter().zip(&heights).any(|(a, b)| (a - b).abs() > 0.5) {
        ui.data_mut(|d| d.insert_temp(id, measured));
        ui.ctx().request_repaint();
    }
}

pub fn daily(ui: &mut Ui, state: &AppState, backend: &Backend, ws: &WorldState) {
    // Daily cards hold little, so they get narrower cells and fit one row.
    task_tab(ui, state, backend, ws, &daily_tasks(state, ws, Utc::now()), Cards { min_width: 220.0, max_cols: 4, ..Cards::FULL });
}

/// Weekly tasks that need only a line or two, drawn as compact cards.
const COMPACT_WEEKLY: [&str; 6] = ["circuitNormal", "circuitSteelPath", "netracells", "icebind", "calendar1999", "ayatanHunt"];

/// Compact cards first, then the rest, then the two Archimedea side by side
/// (their grids need the width). No card timers: all reset with the week, which
/// the tab label counts down to.
pub fn weekly(ui: &mut Ui, state: &AppState, backend: &Backend, ws: &WorldState) {
    let (compact, rest): (Vec<_>, Vec<_>) = weekly_tasks(state, ws, Utc::now()).into_iter().partition(|t| COMPACT_WEEKLY.contains(&t.id));
    let (archimedea, rest): (Vec<_>, Vec<_>) = rest.into_iter().partition(|t| t.id.ends_with("Archimedea"));
    let style = Cards { timer: false, ..Cards::FULL };
    task_tab(ui, state, backend, ws, &compact, Cards { min_width: 200.0, max_cols: 6, compact: true, ..style });
    task_tab(ui, state, backend, ws, &rest, style);
    task_tab(ui, state, backend, ws, &archimedea, Cards { min_width: 520.0, max_cols: 2, ..style });
}

/// Standing left today: the aligned syndicates' shared pool, then each
/// syndicate with its own cap, in a collapsible list.
fn syndicate_standing(ui: &mut Ui, state: &AppState) {
    let Some(inv) = &state.inventory else {
        note(ui, tr("Needs an inventory to show what's left."));
        return;
    };
    if let Some(d) = inv.daily_standing {
        kit::split_row(ui, |ui| note(ui, tr("Faction syndicates")), |ui| {
            ui.label(RichText::new(format::int(d.max(0) as u64)).family(theme::body_strong()));
        });
    }
    let mut own: Vec<(String, i64)> = inv
        .daily_standing_by_syndicate
        .iter()
        .filter(|(tag, _)| !matches!(tag.as_str(), "ConclaveSyndicate" | "LibrarySyndicate"))
        .map(|(tag, left)| (tr_any(&game_tables::syndicate_label(tag)), *left))
        .collect();
    own.sort();
    let open: i64 = own.iter().map(|(_, l)| (*l).max(0)).sum();
    egui::CollapsingHeader::new(RichText::new(trf("Open worlds · {} left", &[&format::int(open as u64)])).size(12.5))
        .id_salt("open-world-standing")
        .show(ui, |ui| {
            for (name, left) in own {
                kit::split_row(ui, |ui| note(ui, &name), |ui| {
                    let color = if left <= 0 { POSITIVE() } else { TEXT() };
                    ui.label(RichText::new(format::int(left.max(0) as u64)).color(color));
                });
            }
        });
}

/// Floors per row of the Descendia grid: its 21 floors make 3 rows when the card is wide enough.
const DESCENDIA_COLUMNS: usize = 7;

/// Each floor's task, in floor order along the rows; its challenge, named and
/// described, on hover. Fewer floors per row when the widest task name
/// would push 7 of them past the card.
fn descendia(ui: &mut Ui, d: &world_state::Descendia) {
    const GAP: f32 = 14.0;
    let labels: Vec<RichText> = d.floors.iter().map(|(_, kind, _)| RichText::new(tr_any(kind)).size(12.5).color(TEXT_SECONDARY())).collect();
    let widest = labels
        .iter()
        .map(|l| egui::WidgetText::from(l.clone()).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body).size().x)
        .fold(0.0, f32::max);
    let fit = (((ui.available_width() + GAP) / (widest + GAP)) as usize).clamp(1, DESCENDIA_COLUMNS);
    let columns = kit::balanced(fit, labels.len());
    egui::Grid::new("descendia-floors").num_columns(columns).spacing([GAP, 2.0]).show(ui, |ui| {
        for (i, ((floor, _, tag), label)) in d.floors.iter().zip(labels).enumerate() {
            let (name, desc) = super::descendia_text::challenge(tag);
            ui.label(label).on_hover_cursor(egui::CursorIcon::Help).on_hover_ui(|ui| {
                ui.label(RichText::new(format!("{floor}. {name}")).family(theme::body_strong()));
                if let Some(desc) = desc {
                    ui.label(desc);
                }
            });
            if (i + 1) % columns == 0 {
                ui.end_row();
            }
        }
    });
}

/// Game names in the interface language, comma-separated.
fn names(list: &[String]) -> String {
    list.iter().map(|n| tr_any(n)).collect::<Vec<_>>().join(", ")
}

/// Columns of an Archimedea's grids: mission type, deviation and two risks.
const ARCHIMEDEA_COLUMNS: usize = 4;

/// An Archimedea as browse.wf lays it out: a row per mission (its type, the
/// deviation, the risks), then the personal modifiers, each described on hover.
fn archimedea(ui: &mut Ui, a: &Archimedea) {
    let kind = if a.temporal { "eta" } else { "eda" };
    egui::Grid::new(("archimedea-missions", kind)).num_columns(ARCHIMEDEA_COLUMNS).spacing([14.0, 4.0]).show(ui, |ui| {
        for m in &a.missions {
            ui.label(RichText::new(tr_any(&m.mission_type)).size(12.5).family(theme::body_strong()));
            for x in std::iter::once(&m.deviation).chain(&m.risks) {
                modifier(ui, x);
            }
            ui.end_row();
        }
    });
    if !a.personal.is_empty() {
        ui.add_space(4.0);
        ui.separator();
        egui::Grid::new(("archimedea-personal", kind)).num_columns(ARCHIMEDEA_COLUMNS).spacing([14.0, 4.0]).show(ui, |ui| {
            for (i, x) in a.personal.iter().enumerate() {
                modifier(ui, x);
                if (i + 1) % ARCHIMEDEA_COLUMNS == 0 {
                    ui.end_row();
                }
            }
        });
    }
}

/// An Archimedea modifier's name, with its description on hover.
fn modifier(ui: &mut Ui, m: &world_state::Modifier) {
    let r = ui.label(RichText::new(tr_any(&m.name)).size(12.5).color(TEXT_SECONDARY()));
    if !m.desc.is_empty() {
        r.on_hover_cursor(egui::CursorIcon::Help).on_hover_text(tr_any(&m.desc));
    }
}

/// Weekly vendors: one tick each, for the week's purchases. The first
/// [`SINGLE_OFFER_VENDORS`] sell one thing each; the Vendors tab lays them out in a row.
fn vendor_tasks<'a>(now: DateTime<Utc>) -> Vec<Task<'a>> {
    let week = Some(world_state::next_weekly_reset(now));
    vec![
        task("melica", tr("Cephalon Melica (Yuvan Peak)"), 1, week, None),
        task("nightcap", tr("Nightcap (Fortuna)"), 1, week, None),
        task("yonta", tr("Archimedean Yonta (Zariman)"), 1, week, None),
        // No header icon: the body shows the week's shard with its art.
        task("bird3", tr("Bird 3 (Sanctum Anatomica)"), 1, week, None),
        task("teshin", tr("Teshin (Steel Path Honors)"), 1, week, None),
        Task { link: Some("https://wiki.warframe.com/w/Acrithis"), ..task("acrithis", tr("Acrithis (Dormizone)"), 1, week, None) },
        Task { link: Some("https://wiki.warframe.com/w/Natahgasa"), ..task("natahgasa", tr("Natahgasa (Tau)"), 1, week, None) },
        task("palladino", tr("Palladino (Iron Wake)"), 1, week, None),
    ]
}

const SINGLE_OFFER_VENDORS: usize = 4;

fn vendor_body(ui: &mut Ui, state: &AppState, ws: &WorldState, id: &str, now: DateTime<Utc>) {
    let offers: &[Offer] = match id {
        "teshin" => {
            if let Some(t) = &ws.steel_path {
                let essence = state.db.as_ref().map(|d| tr_any(&d.name(weekly::STEEL_ESSENCE))).unwrap_or_default();
                offer_line(ui, state, None, t.reward, &format!("{} {essence}", t.cost), &trn("{} per week", "{} per week", 1, &[&1]));
            }
            std::slice::from_ref(&weekly::TESHIN_KUVA)
        }
        "bird3" => {
            let (shard, unique) = weekly::bird3_shard(now);
            let cost = trf("{} Cavia standing · Rank 5", &[&format::int(30_000)]);
            offer_line(ui, state, Some(unique), shard, &cost, &trn("{} per week", "{} per week", 1, &[&1]));
            &[]
        }
        "yonta" => &weekly::YONTA,
        "melica" => &weekly::MELICA,
        "nightcap" => &weekly::NIGHTCAP,
        "palladino" => &weekly::PALLADINO,
        "acrithis" => return wiki_stock(ui, state, ws.acrithis.as_ref(), now),
        "natahgasa" => return wiki_stock(ui, state, ws.natahgasa.as_ref(), now),
        _ => &[],
    };
    for o in offers {
        offer_row(ui, state, o);
    }
}

/// A stock players report on the wiki (its card links the page): when it was
/// reported this week, or that it wasn't yet, then this week's offers.
fn wiki_stock(ui: &mut Ui, state: &AppState, stock: Option<&WikiStock>, now: DateTime<Utc>) {
    let stock = stock.filter(|s| s.is_current(now));
    match stock.and_then(|s| s.observed) {
        Some(d) => note(ui, &trf("Reported on the wiki on {} {}", &[&format::month(d.month()), &d.day()])),
        None => note(ui, tr("Not reported on the wiki yet this week.")),
    }
    for o in stock.map(|s| s.offers.as_slice()).unwrap_or(&[]) {
        if o.costs.is_empty() {
            offer_row(ui, state, &o.offer);
        } else {
            // All of this week's currencies are due: "10,000 Chips + 40 Hydraulystic Fluid".
            let costs: Vec<String> = o.costs.iter().map(|(n, currency)| format!("{} {}", format::int(u64::from(*n)), tr_any(currency))).collect();
            offer_detail(ui, state, o.offer.icon, o.offer.name, &costs.join(" + "));
        }
    }
}

/// Baro's next arrival or current stay; true when clicked.
fn baro_banner(ui: &mut Ui, ws: &WorldState) -> bool {
    let Some(baro) = &ws.void_trader else { return false };
    let r = kit::card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            kit::icon(ui, assets::DUCATS, 34.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(RichText::new(tr("Baro Ki'Teer")).font(FontId::new(16.0, theme::display_bold())));
                let text = if baro.is_active(Utc::now()) {
                    trn("Leaves in {} · {} · {} item", "Leaves in {} · {} · {} items", baro.inventory.len() as u64, &[&format::until(baro.expiry), &format::node(&baro.location), &baro.inventory.len()])
                } else {
                    trf("Arrives in {} · {}", &[&format::until(baro.activation), &format::node(&baro.location)])
                };
                ui.label(RichText::new(text).size(12.5).color(TEXT_SECONDARY()));
            });
        });
        ui.interact(ui.min_rect(), ui.scope_id().with("baro-banner"), egui::Sense::click())
    });
    r.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tr("Open Baro in World")).clicked()
}

/// The Vendors tab; true when the Baro banner was clicked (World should open on Baro).
pub fn vendors(ui: &mut Ui, state: &AppState, backend: &Backend, ws: &WorldState) -> bool {
    let before = stores::settings(backend);
    let mut s = before.clone();
    let now = Utc::now();
    let tasks = vendor_tasks(now);
    let open: Vec<&Task> = tasks.iter().filter(|t| task_locked(state, t).is_none()).collect();
    let done = open.iter().filter(|t| t.done(&s) >= t.target).count();
    kit::card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Vendors")).font(FontId::new(16.0, theme::display_bold())));
            ui.label(RichText::new(trf("{} of {}", &[&done, &open.len()])).size(12.0).color(TEXT_MUTED()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| kit::timer(ui, &format::until(Some(world_state::next_weekly_reset(now)))));
        });
    });
    ui.add_space(8.0);
    let baro = baro_banner(ui, ws);
    if ws.void_trader.is_some() {
        ui.add_space(8.0);
    }
    // No card timers: vendors restock with the week, which the tab label counts down to.
    let style = Cards { timer: false, ..Cards::FULL };
    // The single-offer vendors in a row on top, then the longer lists in columns:
    // Teshin over Acrithis, Natahgasa, Palladino.
    let (single, lists) = tasks.split_at(SINGLE_OFFER_VENDORS);
    card_rows(ui, state, &mut s, single, Cards { min_width: 220.0, max_cols: SINGLE_OFFER_VENDORS, ..style }, |ui, t| {
        vendor_body(ui, state, ws, t.id, now)
    });
    let columns: [&[usize]; 3] = [&[0, 1], &[2], &[3]];
    kit::responsive_columns(ui, 280.0, 3, |ui, col| {
        for &i in columns[col] {
            let t = &lists[i];
            task_card(ui, state, &mut s, t, style, 0.0, |ui| vendor_body(ui, state, ws, t.id, now));
        }
    });
    save(backend, &before, &s);
    baro
}

/// An offer: icon, name, then "cost currency · limit" (or that the price changes weekly).
fn offer_row(ui: &mut Ui, state: &AppState, o: &Offer) {
    let Some(p) = o.price else {
        return offer_detail(ui, state, o.icon, o.name, tr("Price changes weekly"));
    };
    let currency = state.db.as_ref().map(|d| tr_any(&d.name(p.currency))).unwrap_or_default();
    let cost = if p.weekly_limit > 1 { trf("{} {} each", &[&p.cost, &currency]) } else { format!("{} {}", p.cost, currency) };
    let limit = trn("{} per week", "{} per week", p.weekly_limit as u64, &[&p.weekly_limit]);
    offer_line(ui, state, o.icon, o.name, &cost, &limit);
}

fn offer_line(ui: &mut Ui, state: &AppState, icon: Option<&str>, name: &str, cost: &str, limit: &str) {
    offer_detail(ui, state, icon, name, &format!("{cost} · {limit}"));
}

/// Icon, name and a muted detail line under it.
fn offer_detail(ui: &mut Ui, state: &AppState, icon: Option<&str>, name: &str, detail: &str) {
    ui.horizontal(|ui| {
        widgets::item_icon(ui, state, icon, 28.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(RichText::new(tr_any(name)).family(theme::body_strong()));
            ui.label(RichText::new(detail).size(11.5).color(TEXT_MUTED()));
        });
    });
}

/// Done/total per tab (Daily, Weekly, Vendors), for the tab labels.
pub fn tab_counts(state: &AppState, s: &Settings, ws: &WorldState) -> [(usize, usize); 3] {
    let now = Utc::now();
    let count = |tasks: &[Task]| {
        let open: Vec<&Task> = tasks.iter().filter(|t| task_locked(state, t).is_none()).collect();
        (open.iter().filter(|t| t.done(s) >= t.target).count(), open.len())
    };
    let vendors = vendor_tasks(now);
    [count(&daily_tasks(state, ws, now)), count(&weekly_tasks(state, ws, now)), count(&vendors)]
}
