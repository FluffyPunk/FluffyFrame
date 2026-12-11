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
use fluffyframe_core::services::weekly::{self, Offer};
use fluffyframe_core::services::world_state::{self, Archimedea, WorldState};

use crate::assets;
use crate::components::{format, ui as kit, widgets};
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
}

impl Task<'_> {
    pub fn done(&self, s: &Settings) -> u32 {
        progress(s, self.id, self.period).max(self.detected.unwrap_or(0)).min(self.target)
    }
}

/// A task card: icon, title, reset timer and its tick (or counter), then `body`.
pub fn task_card(ui: &mut Ui, state: &AppState, s: &mut Settings, task: &Task, body: impl FnOnce(&mut Ui)) {
    let done = task.done(s);
    kit::card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            if task.icon.is_some() {
                widgets::item_icon(ui, state, task.icon, 34.0);
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                kit::split_row(
                    ui,
                    |ui| {
                        let color = if done >= task.target { TEXT_MUTED() } else { TEXT() };
                        ui.label(RichText::new(task.title).font(FontId::new(16.0, theme::display_bold())).color(color));
                    },
                    |ui| {
                        if let Some(new) = tick_control(ui, done, task.target, task.detected) {
                            set_progress(s, task.id, task.period, new);
                        }
                    },
                );
                if let Some(p) = task.period {
                    ui.horizontal(|ui| kit::timer(ui, &format::until(Some(p))));
                }
            });
        });
        ui.add_space(2.0);
        body(ui);
    });
    ui.add_space(8.0);
}

/// The tick, or for counted tasks a `−  2/5  +` counter; returns the new count.
fn tick_control(ui: &mut Ui, done: u32, target: u32, detected: Option<u32>) -> Option<u32> {
    let mut changed = None;
    let auto = detected.is_some_and(|d| d >= done && d > 0);
    if target > 1 {
        if ui.small_button("+").clicked() && done < target {
            changed = Some(done + 1);
        }
        let color = if done >= target { POSITIVE() } else { TEXT_SECONDARY() };
        ui.label(RichText::new(format!("{done}/{target}")).size(12.5).family(theme::body_strong()).color(color));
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
    Task { id, title, icon: None, target, period, detected }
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
    out.push(task("spIncursions", tr("Steel Path Incursions"), 5, day, None));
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
    out.push(task("icebind", tr("The Icebind"), 3, week, None));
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
        "spIncursions" => {
            if ws.sp_incursions.is_empty() {
                note(ui, tr("Today's missions are unknown."));
            }
            for n in &ws.sp_incursions {
                note(ui, &format::node(n));
            }
        }
        "dailyFocus" => match state.inventory.as_ref().and_then(|i| i.progress.daily_focus) {
            Some(l) => note(ui, &trf("{} focus left today", &[&format::int(l.max(0) as u64)])),
            None => note(ui, tr("Needs an inventory to show what's left.")),
        },
        "syndicateStanding" => syndicate_standing(ui, state),
        "archonHunt" => {
            let Some(x) = &ws.archon_hunt else { return };
            let shard = world_state::archon_shard(&x.boss);
            note(ui, &trf("Boss: {} - {} Archon Shard this week", &[&tr_any(&x.boss), &tr_any(shard)]));
            for m in &x.missions {
                note(ui, &format!("{} · {}", tr_any(&m.mission_type), format::node(&m.node)));
            }
        }
        "circuitNormal" => note(ui, &ws.circuit.as_ref().map(|c| names(&c.normal)).unwrap_or_default()),
        "circuitSteelPath" => note(ui, &ws.circuit.as_ref().map(|c| names(&c.steel_path)).unwrap_or_default()),
        "deepArchimedea" | "temporalArchimedea" => match ws.archimedea.iter().find(|a| a.temporal == (id == "temporalArchimedea")) {
            Some(a) => archimedea(ui, a),
            None => note(ui, tr("Not in the world state this week.")),
        },
        "netracells" => note(ui, tr("Five Netracell rewards per week.")),
        "icebind" => note(ui, tr("Three Cryobells per week; unused ones keep, up to six.")),
        "descendia" => match &ws.descendia {
            Some(d) => {
                egui::CollapsingHeader::new(RichText::new(trn("{} floor", "{} floors", d.floors.len() as u64, &[&d.floors.len()])).size(12.5))
                    .id_salt("descendia-floors")
                    .show(ui, |ui| {
                        for (floor, kind, challenge) in &d.floors {
                            note(ui, &format!("{floor}. {} · {}", tr_any(kind), tr_any(challenge)));
                        }
                    });
            }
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
fn task_tab(ui: &mut Ui, state: &AppState, backend: &Backend, ws: &WorldState, tasks: &[Task]) {
    let before = stores::settings(backend);
    let mut s = before.clone();
    let now = Utc::now();
    let per_row = kit::balanced(kit::fit_columns(ui, 300.0, 3), tasks.len());
    ui.columns(per_row, |cols| {
        for (i, t) in tasks.iter().enumerate() {
            task_card(&mut cols[i % per_row], state, &mut s, t, |ui| task_body(ui, state, ws, t.id, now));
        }
    });
    save(backend, &before, &s);
}

pub fn daily(ui: &mut Ui, state: &AppState, backend: &Backend, ws: &WorldState) {
    task_tab(ui, state, backend, ws, &daily_tasks(state, ws, Utc::now()));
}

pub fn weekly(ui: &mut Ui, state: &AppState, backend: &Backend, ws: &WorldState) {
    task_tab(ui, state, backend, ws, &weekly_tasks(state, ws, Utc::now()));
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

/// Game names in the interface language, comma-separated.
fn names(list: &[String]) -> String {
    list.iter().map(|n| tr_any(n)).collect::<Vec<_>>().join(", ")
}

fn archimedea(ui: &mut Ui, a: &Archimedea) {
    for m in &a.missions {
        ui.label(RichText::new(format!("{} · {}", tr_any(&m.mission_type), tr_any(&m.deviation))).size(12.5).family(theme::body_strong()));
        if !m.risks.is_empty() {
            ui.label(RichText::new(names(&m.risks)).size(11.5).color(TEXT_MUTED()));
        }
    }
    if !a.personal.is_empty() {
        ui.label(RichText::new(trf("Personal: {}", &[&names(&a.personal)])).size(11.5).color(TEXT_MUTED()));
    }
}

/// Weekly vendors: one tick each, for the week's purchases.
fn vendor_tasks<'a>(now: DateTime<Utc>) -> Vec<Task<'a>> {
    let week = Some(world_state::next_weekly_reset(now));
    vec![
        task("teshin", tr("Teshin (Steel Path Honors)"), 1, week, None),
        Task { icon: Some(weekly::bird3_shard(now).1), ..task("bird3", tr("Bird 3 (Sanctum Anatomica)"), 1, week, None) },
        task("yonta", tr("Archimedean Yonta (Zariman)"), 1, week, None),
        task("melica", tr("Cephalon Melica (Yuvan Peak)"), 1, week, None),
        task("acrithis", tr("Acrithis (Dormizone)"), 1, week, None),
        task("palladino", tr("Palladino (Iron Wake)"), 1, week, None),
    ]
}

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
        "palladino" => &weekly::PALLADINO,
        "acrithis" => {
            let stock = ws.acrithis.as_ref().filter(|a| a.is_current(now));
            match stock.and_then(|a| a.observed) {
                Some(d) => note(ui, &trf("Reported on the wiki on {} {}", &[&format::month(d.month()), &d.day()])),
                None => note(ui, tr("Not reported on the wiki yet this week.")),
            }
            ui.horizontal(|ui| widgets::open_link(ui, tr("Wiki"), "https://wiki.warframe.com/w/Acrithis"));
            stock.map(|a| a.offers.as_slice()).unwrap_or(&[])
        }
        _ => &[],
    };
    for o in offers {
        offer_row(ui, state, o);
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
    let done = tasks.iter().filter(|t| t.done(&s) >= t.target).count();
    kit::card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Vendors")).font(FontId::new(16.0, theme::display_bold())));
            ui.label(RichText::new(trf("{} of {}", &[&done, &tasks.len()])).size(12.0).color(TEXT_MUTED()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| kit::timer(ui, &format::until(Some(world_state::next_weekly_reset(now)))));
        });
    });
    ui.add_space(8.0);
    let baro = baro_banner(ui, ws);
    if ws.void_trader.is_some() {
        ui.add_space(8.0);
    }
    // The short single-offer vendors share the first column; Acrithis and
    // Palladino, with long lists, get one each (the reference layout).
    let columns: [&[usize]; 3] = [&[0, 1, 2, 3], &[4], &[5]];
    kit::responsive_columns(ui, 280.0, 3, |ui, col| {
        for &i in columns[col] {
            let t = &tasks[i];
            task_card(ui, state, &mut s, t, |ui| vendor_body(ui, state, ws, t.id, now));
        }
    });
    save(backend, &before, &s);
    baro
}

/// An offer: icon, name, then "cost currency · limit".
fn offer_row(ui: &mut Ui, state: &AppState, o: &Offer) {
    let currency = state.db.as_ref().map(|d| tr_any(&d.name(o.currency))).unwrap_or_default();
    let cost = if o.weekly_limit > 1 { trf("{} {} each", &[&o.cost, &currency]) } else { format!("{} {}", o.cost, currency) };
    let limit = trn("{} per week", "{} per week", o.weekly_limit as u64, &[&o.weekly_limit]);
    offer_line(ui, state, o.icon, o.name, &cost, &limit);
}

fn offer_line(ui: &mut Ui, state: &AppState, icon: Option<&str>, name: &str, cost: &str, limit: &str) {
    ui.horizontal(|ui| {
        widgets::item_icon(ui, state, icon, 28.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(RichText::new(tr_any(name)).family(theme::body_strong()));
            ui.label(RichText::new(format!("{cost} · {limit}")).size(11.5).color(TEXT_MUTED()));
        });
    });
}

/// Done/total per tab (Daily, Weekly, Vendors), for the tab labels.
pub fn tab_counts(state: &AppState, s: &Settings, ws: &WorldState) -> [(usize, usize); 3] {
    let now = Utc::now();
    let count = |tasks: &[Task]| (tasks.iter().filter(|t| t.done(s) >= t.target).count(), tasks.len());
    let vendors = vendor_tasks(now);
    [count(&daily_tasks(state, ws, now)), count(&weekly_tasks(state, ws, now)), count(&vendors)]
}
