//! Dashboard (original: `src/views/DashboardView.svelte`, `src/components/widgets/*`).
//!
//! Tabs: Overview (what this period offers), then the Daily, Weekly and Vendors
//! checklists (see [`super::checklist`]).

use chrono::{Datelike, NaiveDate, Utc};
use egui::{Align, FontId, Layout, RichText, Ui};
use fluffyframe_core::services::world_state::{self, WorldState};
use std::collections::HashSet;

use fluffyframe_core::services::unlocks::Feature;
use fluffyframe_core::services::{incarnon, weekly};

use super::{ViewName, checklist};
use crate::assets;
use crate::components::{format, locked, ui as kit, widgets};
use crate::ipc::Backend;
use crate::stores::derived::{DataKey, Derived};
use crate::stores::{self, AppState};
use crate::theme::{self, *};
use crate::i18n::{tkey, tr, tr_any, trf, trn};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Tab {
    #[default]
    Overview,
    Daily,
    Weekly,
    Vendors,
}

/// The tabbed rotations block on the Overview.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Rotation {
    #[default]
    Circuit,
    WeaponVendors,
    Resurgence,
}

#[derive(Default)]
pub struct DashboardView {
    tab: Tab,
    rotation: Rotation,
    /// Circuit week shown, in weeks from this one.
    circuit_offset: i64,
    /// The Baro banner was clicked: World should open on its Baro tab.
    baro_requested: bool,
    /// Incarnon Genesis bases the account has (installed or unused), for the Circuit.
    incarnons: Derived<HashSet<String>>,
}

/// Widget card with icon, title and an optional "open" link.
fn widget(ui: &mut Ui, icon: egui::ImageSource<'static>, title: &str, timer: Option<String>, go: Option<(&mut Option<ViewName>, ViewName)>, add: impl FnOnce(&mut Ui)) {
    kit::card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            kit::icon(ui, icon, 16.0);
            ui.label(RichText::new(title).font(FontId::new(16.0, theme::display_bold())));
            if let Some(t) = &timer {
                ui.add_space(4.0);
                kit::timer(ui, t);
            }
            if let Some((target, view)) = go {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.small_button("↗").on_hover_text(trf("Open {}", &[&view.label()])).clicked() {
                        *target = Some(view);
                    }
                });
            }
        });
        ui.add_space(4.0);
        add(ui);
    });
    ui.add_space(12.0);
}

impl DashboardView {
    /// Whether World should open on Baro (asked once per click).
    pub fn take_baro_request(&mut self) -> bool {
        std::mem::take(&mut self.baro_requested)
    }

    pub fn ui(&mut self, ui: &mut Ui, state: &mut AppState, backend: &Backend) -> Option<ViewName> {
        let mut go = None;
        let mut open = None;
        let ws = state.world.clone();
        kit::page_title(ui, tr("Dashboard"), None);
        if let Some(ws) = &ws {
            let counts = checklist::tab_counts(state, &stores::settings(backend), ws);
            let now = Utc::now();
            let label = |name: &str, (done, total): (usize, usize), resets| format!("{name}  {done}/{total} · {}", format::until(Some(resets)));
            kit::tabs(
                ui,
                &mut self.tab,
                &[
                    (Tab::Overview, tr("Overview").into()),
                    (Tab::Daily, label(tr("Daily"), counts[0], world_state::next_daily_reset(now))),
                    (Tab::Weekly, label(tr("Weekly"), counts[1], world_state::next_weekly_reset(now))),
                    (Tab::Vendors, label(tr("Vendors"), counts[2], world_state::next_weekly_reset(now))),
                ],
            );
        }
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            match (self.tab, &ws) {
                (Tab::Overview, _) => open = self.overview(ui, state, backend, ws.as_deref(), &mut go),
                (Tab::Daily, Some(ws)) => checklist::daily(ui, state, backend, ws),
                (Tab::Weekly, Some(ws)) => checklist::weekly(ui, state, backend, ws),
                (Tab::Vendors, Some(ws)) => {
                    if checklist::vendors(ui, state, backend, ws) {
                        self.baro_requested = true;
                        go = Some(ViewName::World);
                    }
                }
                (_, None) => {
                    ui.spinner();
                }
            }
        });
        if let Some(u) = open {
            state.open_item(u);
        }
        go
    }

    /// Returns an item to open in the item window, if one was clicked.
    fn overview(&mut self, ui: &mut Ui, state: &AppState, backend: &Backend, ws: Option<&WorldState>, go: &mut Option<ViewName>) -> Option<String> {
        let mut open = None;
        kit::responsive_columns(ui, 420.0, 2, |ui, col| match (col, ws) {
            (0, Some(ws)) => {
                widget(ui, assets::view_icon(ViewName::World), tr("Rotations"), None, None, |ui| open = self.rotations(ui, state, ws));
                arbitration(ui, state, go);
                widget(ui, assets::view_icon(ViewName::World), tr("Nightwave"), ws.nightwave.as_ref().map(|n| format::until(n.expiry)), None, |ui| locked::gate(ui, state, Feature::Nightwave, |ui| nightwave(ui, backend, ws)));
            }
            (1, Some(ws)) => {
                widget(ui, assets::view_icon(ViewName::World), tr("1999 Calendar"), ws.calendar.as_ref().map(|c| format::until(c.expiry)), None, |ui| locked::gate(ui, state, Feature::Hollvania, |ui| calendar(ui, ws)));
                widget(ui, assets::view_icon(ViewName::World), tr("Helminth invigorations"), Some(invigoration_reset()), None, |ui| locked::gate(ui, state, Feature::Helminth, |ui| invigorations(ui, state, backend)));
            }
            _ => {}
        });
        open
    }

    /// The Circuit (navigable by week), weapon vendors and Prime Resurgence.
    fn rotations(&mut self, ui: &mut Ui, state: &AppState, ws: &WorldState) -> Option<String> {
        kit::segmented(
            ui,
            &mut self.rotation,
            &[(Rotation::Circuit, tr("Duviri Circuit")), (Rotation::WeaponVendors, tr("Weapon vendors")), (Rotation::Resurgence, tr("Prime Resurgence"))],
        );
        ui.add_space(6.0);
        match self.rotation {
            Rotation::Circuit => {
                locked::gate(ui, state, Feature::Duviri, |ui| self.circuit(ui, state, ws));
                None
            }
            Rotation::WeaponVendors => weapon_vendors(ui, state, ws),
            Rotation::Resurgence => resurgence(ui, state, ws),
        }
    }

    fn circuit(&mut self, ui: &mut Ui, state: &AppState, ws: &WorldState) {
        let now = Utc::now();
        let live = ws.circuit.as_ref();
        let this_week = weekly::circuit_week(now, 0);
        let trusted = live.is_none_or(|c| weekly::circuit_matches(&this_week, &c.normal, &c.steel_path));
        if !trusted {
            // The table is out of date: only the world state's week is certain.
            self.circuit_offset = 0;
        }
        let week = weekly::circuit_week(now, self.circuit_offset);
        ui.horizontal(|ui| {
            if ui.add_enabled(trusted && self.circuit_offset > 0, egui::Button::new("‹").small()).clicked() {
                self.circuit_offset -= 1;
            }
            let title = match self.circuit_offset {
                0 => tr("This week").to_string(),
                1 => tr("Next week").to_string(),
                _ => trf("Week of {} {}", &[&format::month(week.starts.month()), &week.starts.day()]),
            };
            ui.label(RichText::new(title).family(theme::body_strong()));
            if ui.add_enabled(trusted, egui::Button::new("›").small()).clicked() {
                self.circuit_offset += 1;
            }
            if self.circuit_offset == 0 {
                kit::timer(ui, &format::until(Some(world_state::next_weekly_reset(now))));
            }
        });
        let (normal, steel_path): (Vec<String>, Vec<String>) = match live {
            Some(c) if !trusted => (c.normal.clone(), c.steel_path.clone()),
            _ => (week.normal.iter().map(|s| s.to_string()).collect(), week.steel_path.iter().map(|s| s.to_string()).collect()),
        };
        // What the account already has: Warframes fed to the Helminth, and
        // Incarnon adapters installed or waiting in the inventory.
        let (subsumed, incarnons) = match (&state.inventory, &state.db) {
            (Some(inv), Some(db)) => {
                let subsumed: HashSet<String> = inv.subsumed_suits.iter().map(|s| db.name(s)).collect();
                let incarnons = self.incarnons.get(DataKey::of(state), || {
                    incarnon::rows(inv, db).into_iter().filter(|r| r.acquired()).map(|r| r.name.trim_end_matches(" Incarnon Genesis").to_string()).collect()
                });
                (subsumed, Some(incarnons))
            }
            _ => (HashSet::new(), None),
        };
        kit::caption(ui, tr("Normal: Warframes"));
        choices(ui, &normal, |n| subsumed.contains(n), tr("Subsumed"));
        kit::caption(ui, tr("Steel Path: Incarnon Genesis"));
        locked::gate(ui, state, Feature::SteelPath, |ui| choices(ui, &steel_path, |n| incarnons.as_ref().is_some_and(|i| i.contains(n)), tr("Already obtained")));
        if !trusted {
            ui.label(RichText::new(tr("The rotation changed: later weeks are unknown until the app is updated.")).size(11.5).color(WARNING()));
        }
    }
}

/// A Circuit week's choices; those the account has are ticked and green.
fn choices(ui: &mut Ui, names: &[String], have: impl Fn(&str) -> bool, have_tip: &str) {
    ui.horizontal_wrapped(|ui| {
        for (i, name) in names.iter().enumerate() {
            if i > 0 {
                ui.label(RichText::new("·").color(TEXT_MUTED()));
            }
            let shown = crate::i18n::tr_any(name);
            if have(name) {
                ui.label(RichText::new(format!("✓ {shown}")).family(theme::body_strong()).color(POSITIVE())).on_hover_text(have_tip);
            } else {
                ui.label(RichText::new(shown).family(theme::body_strong()));
            }
        }
    });
}

fn weapon_vendors(ui: &mut Ui, state: &AppState, ws: &WorldState) -> Option<String> {
    let vendors = [(tr("Coda weapons (Eleanor)"), &ws.eleanor), (tr("Tenet melee (Ergo Glast)"), &ws.ergo_glast)];
    let mut open = None;
    for (title, stock) in vendors {
        let Some(stock) = stock else { continue };
        ui.horizontal(|ui| {
            kit::caption(ui, title);
            if let Some(batch) = stock.batch {
                kit::pill(ui, &trf("Batch {}", &[&batch]), ACCENT());
            }
            kit::timer(ui, &format::until(Some(stock.rotates_at)));
        });
        ui.horizontal_wrapped(|ui| {
            for it in &stock.items {
                let unique = it.unique_name.as_deref().unwrap_or("");
                let have = !unique.is_empty() && (state.owned(unique) > 0 || state.mastered.contains(unique));
                if widgets::item_tile(ui, state, unique, it.name, have).clicked() && !unique.is_empty() {
                    open = Some(unique.to_string());
                }
            }
        });
        ui.add_space(6.0);
    }
    open
}

fn resurgence(ui: &mut Ui, state: &AppState, ws: &WorldState) -> Option<String> {
    let Some(pr) = &ws.prime_resurgence else {
        kit::empty(ui, "", tr("No Prime Resurgence in the world state."));
        return None;
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new(trn("{} offer", "{} offers", pr.total_offers as u64, &[&pr.total_offers])).size(12.0).color(TEXT_SECONDARY()));
        kit::timer(ui, &format::until(pr.expiry));
    });
    let mut open = None;
    ui.horizontal_wrapped(|ui| {
        for it in &pr.featured {
            let have = state.owned(&it.unique_name) > 0 || state.mastered.contains(&it.unique_name);
            if widgets::item_tile(ui, state, &it.unique_name, &it.name, have).on_hover_text(trf("{} Aya", &[&it.aya])).clicked() {
                open = Some(it.unique_name.clone());
            }
        }
    });
    open
}

/// The 1999 calendar's reward days this season (one choice per day).
fn calendar(ui: &mut Ui, ws: &WorldState) {
    let Some(cal) = &ws.calendar else {
        kit::empty(ui, "", tr("No calendar season in the world state."));
        return;
    };
    let season = match cal.season.as_str() {
        "Winter" => tr("Winter").to_string(),
        "Spring" => tr("Spring").to_string(),
        "Summer" => tr("Summer").to_string(),
        "Fall" => tr("Fall").to_string(),
        other => crate::i18n::tr_any(other),
    };
    kit::caption(ui, &trf("{} season", &[&season]));
    for r in &cal.rewards {
        let date = NaiveDate::from_yo_opt(1999, r.day).map(|d| format!("{} {}", format::month(d.month()), d.day())).unwrap_or_else(|| r.day.to_string());
        ui.horizontal_top(|ui| {
            ui.add_sized([52.0, 22.0], egui::Label::new(RichText::new(date).size(12.0).color(TEXT_MUTED())));
            // Wrapped beside the date: a day's two choices outgrow the column in longer languages.
            // A choice (icon and name) moves to the next line whole rather than splitting.
            ui.horizontal_wrapped(|ui| {
                for (i, c) in r.choices.iter().enumerate() {
                    if i > 0 {
                        ui.label(RichText::new(tr("or")).size(11.5).color(TEXT_MUTED()));
                    }
                    let name = RichText::new(crate::i18n::tr_any(&c.name)).size(12.5);
                    let galley = egui::WidgetText::from(name.clone()).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body);
                    if ui.available_size_before_wrap().x < 22.0 + ui.spacing().item_spacing.x + galley.size().x {
                        ui.end_row();
                    }
                    kit::remote_image(ui, c.icon.as_deref(), egui::vec2(22.0, 22.0));
                    ui.add(egui::Label::new(name).extend());
                }
            });
        });
    }
}

/// Nightwave acts with ticks (keyed `nw:<title>` by each act's own expiry).
fn nightwave(ui: &mut Ui, backend: &Backend, ws: &WorldState) {
    let Some(nw) = &ws.nightwave else {
        kit::empty(ui, "", tr("No Nightwave season in the world state."));
        return;
    };
    let before = stores::settings(backend);
    let mut s = before.clone();
    kit::caption(ui, &trf("Season {}", &[&nw.season]));
    for kind in [tkey("Daily"), tkey("Weekly"), tkey("Elite Weekly")] {
        let acts: Vec<_> = nw.challenges.iter().filter(|c| c.kind == kind).collect();
        if acts.is_empty() {
            continue;
        }
        ui.add_space(4.0);
        kit::caption(ui, &trf("{} acts", &[&tr(kind)]));
        for c in acts {
            let id = format!("nw:{}", c.title);
            let done = checklist::progress(&s, &id, c.expiry) >= 1;
            kit::split_row(
                ui,
                |ui| {
                    let text = RichText::new(crate::i18n::tr_any(&c.title)).size(13.0).color(if done { TEXT_MUTED() } else { TEXT() });
                    ui.label(if done { text.strikethrough() } else { text });
                },
                |ui| {
                    if kit::tick(ui, done).clicked() {
                        checklist::set_progress(&mut s, &id, c.expiry, u32::from(!done));
                    }
                    ui.label(RichText::new(format::int(c.standing as u64)).size(11.5).color(ACCENT()));
                },
            );
        }
    }
    if s.checklist != before.checklist {
        let checklist = s.checklist;
        stores::update_settings(backend, |cur| cur.checklist = checklist);
    }
}

/// How many weeks the invigorations block shows.
const INVIGORATION_WEEKS: usize = 4;

/// This week's Helminth invigorations and the next few (browse.wf's oracle,
/// computed locally): seeded with the player's name, chained from the
/// offerings the account last rolled.
fn invigorations(ui: &mut Ui, state: &AppState, backend: &Backend) {
    use fluffyframe_core::services::invigorations;
    let Some(db) = state.db.as_deref() else { return };
    let saved = stores::settings(backend).player_name;
    let Some(name) = saved.or_else(|| state.session.as_ref().and_then(|s| s.ingame_name.clone())) else {
        kit::empty(ui, tr("Player name unknown"), tr("Log in to Warframe with the game log found, or sign in to warframe.market."));
        return;
    };
    // Cross-platform names carry a "#1234" suffix the seed leaves out.
    let name = name.split('#').next().unwrap_or(&name).to_string();
    let last_seen = state.inventory.as_ref().and_then(|i| i.invigoration_week.as_ref()).map(|(w, s)| (*w, s.as_slice()));
    let now = Utc::now();
    let weeks = invigorations::plan(&name, &db.invigoration_suits, last_seen, now, INVIGORATION_WEEKS);
    for (i, w) in weeks.iter().enumerate() {
        ui.add_space(6.0);
        let start = invigorations::week_start(w.index).with_timezone(&chrono::Local);
        let title = match i {
            0 => tr("This week").to_string(),
            1 => tr("Next week").to_string(),
            _ => trf("Week of {} {}", &[&format::month(start.month()), &start.day()]),
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(title).family(theme::body_strong()));
            let (text, color, tip) = if w.from_inventory {
                (&*trf("For {}", &[&name]), POSITIVE(), tr("The warframes your account rolled this week."))
            } else if i == 0 && last_seen.is_some() {
                (tr("calculated"), INFO(), tr("Calculated from the offerings your account last rolled."))
            } else if i == 0 {
                (tr("estimated"), WARNING(), tr("No offerings in the inventory: last week's warframes are unknown, so this week's may differ."))
            } else {
                (tr("forecast"), TEXT_MUTED(), tr("Assumes you open the Helminth every week: each week leaves out the previous week's warframes."))
            };
            kit::pill(ui, text, color).on_hover_text(tip);
        });
        egui::Grid::new(("invigorations", w.index)).num_columns(3).spacing([16.0, 4.0]).show(ui, |ui| {
            for ((suit, off), util) in w.offerings.suits.iter().zip(&w.offerings.offensive).zip(&w.offerings.utility) {
                let name = db.suit_names.get(suit).cloned().unwrap_or_else(|| suit.rsplit('/').next().unwrap_or(suit).trim_end_matches("BaseSuit").to_string());
                ui.label(RichText::new(tr_any(&name)).family(theme::body_strong()));
                ui.label(RichText::new(invigoration_text(off)).size(12.5).color(TEXT_SECONDARY()));
                ui.label(RichText::new(invigoration_text(util)).size(12.5).color(TEXT_SECONDARY()));
                ui.end_row();
            }
        });
    }
}

/// Time left until the Helminth's weekly invigorations reset.
fn invigoration_reset() -> String {
    use fluffyframe_core::services::invigorations::{week_index, week_start};
    format::until(Some(week_start(week_index(Utc::now()) + 1)))
}

/// An invigoration as the Helminth shows it.
fn invigoration_text(name: &str) -> &'static str {
    match name {
        "PowerStrength" => tr("+200% Ability Strength"),
        "PowerRange" => tr("+100% Ability Range"),
        "PowerDuration" => tr("+100% Ability Duration"),
        "MeleeDamage" => tr("+250% Melee Damage"),
        "PrimaryDamage" => tr("+250% Primary Damage"),
        "SecondaryDamage" => tr("+250% Secondary Damage"),
        "PrimaryCritChance" => tr("+200% Primary Critical Chance"),
        "SecondaryCritChance" => tr("+200% Secondary Critical Chance"),
        "MeleeCritChance" => tr("+200% Melee Critical Chance"),
        "PowerEfficiency" => tr("+75% Ability Efficiency"),
        "MovementSpeed" => tr("+75% Sprint Speed"),
        "ParkourSpeed" => tr("+75% Parkour Velocity"),
        "Health" => tr("+1000 Health"),
        "Energy" => tr("+200% Energy Max"),
        "StatusResistance" => tr("Status Immunity"),
        "ReloadSpeed" => tr("+75% Reload Speed"),
        "HealthRegen" => tr("+25 Health Regen/s"),
        "Armor" => tr("+1000 Armor"),
        "Jumps" => tr("5 Jump Resets"),
        "EnergyRegen" => tr("+2 Energy Regen"),
        _ => "?",
    }
}

/// The arbitration running now, if the schedule knows it.
fn arbitration(ui: &mut Ui, state: &AppState, go: &mut Option<ViewName>) {
    let (Some(arbi), Some(db)) = (&state.arbi, &state.db) else { return };
    let Some(cur) = arbi.current(Utc::now()) else { return };
    widget(ui, assets::view_icon(ViewName::World), tr("Arbitration"), None, Some((go, ViewName::World)), |ui| locked::gate(ui, state, Feature::Arbitrations, |ui| {
        let r = db.regions.get(&cur.node_id);
        kit::caption(ui, &crate::i18n::tr_any(r.map(|r| r.faction.as_str()).unwrap_or("")));
        kit::split_row(
            ui,
            |ui| {
                ui.label(RichText::new(format::node(&db.node_label(&cur.node_id))).family(theme::body_strong()));
                ui.label(RichText::new(crate::i18n::tr_any(r.map(|r| r.mission_type.as_str()).unwrap_or(""))).color(TEXT_SECONDARY()));
            },
            |ui| {
                ui.label(format::until(Some(cur.end())));
            },
        );
    }));
}
