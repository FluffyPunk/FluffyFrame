//! Run analyzer (no original): runs read from EE.log while they're played and
//! kept once they end: arbitrations (each one's report in [`super::runs_arbi`];
//! older ones from a saved log), Eidolon hunts ([`super::runs_eidolon`]) and
//! the Profit-Taker ([`super::runs_pt`]).

use egui::{Align, Layout, RichText, Sense, Ui};
use egui_extras::{Column, TableBuilder};
use fluffyframe_core::services::arbi_run::{ArbiRecord, ArbiRun};
use fluffyframe_core::services::item_database::ItemDb;
use fluffyframe_core::services::run_log::RunKind;
use fluffyframe_core::services::unlocks::Feature;

use crate::arbi_overlay::run_name;
use crate::components::{format, locked, ui as kit};
use crate::i18n::{tr, trf};
use crate::ipc::{Backend, LogCmd};
use crate::stores::{self, AppState};
use crate::theme::{self, *};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Tab {
    #[default]
    Arbitrations,
    Eidolons,
    ProfitTaker,
}

#[derive(Default)]
pub struct RunsView {
    tab: Tab,
    /// The saved arbitration whose report is shown (when it ended).
    selected: Option<chrono::DateTime<chrono::Utc>>,
    vitus: super::runs_arbi::VitusEntry,
    /// The saved Eidolon hunt shown in detail.
    eidolon_selected: Option<chrono::DateTime<chrono::Utc>>,
    /// The saved Profit-Taker run shown in detail.
    pt_selected: Option<chrono::DateTime<chrono::Utc>>,
}

impl RunsView {
    pub fn ui(&mut self, ui: &mut Ui, state: &AppState, backend: &Backend) {
        kit::page_title(ui, tr("Runs"), None);
        kit::tabs(
            ui,
            &mut self.tab,
            &[
                (Tab::Arbitrations, tr("Arbitrations").into()),
                (Tab::Eidolons, tr("Eidolons").into()),
                (Tab::ProfitTaker, tr("Profit-Taker").into()),
            ],
        );
        let feature = match self.tab {
            Tab::Arbitrations => Feature::Arbitrations,
            Tab::Eidolons => Feature::Eidolons,
            Tab::ProfitTaker => Feature::ProfitTaker,
        };
        locked::gate(ui, state, feature, |ui| match self.tab {
            Tab::Arbitrations => self.arbitrations(ui, state, backend),
            Tab::Eidolons => super::runs_eidolon::ui(ui, &state.runs.eidolons, &mut self.eidolon_selected, backend),
            Tab::ProfitTaker => super::runs_pt::ui(ui, &state.runs.profit_taker, &mut self.pt_selected, backend),
        });
    }

    fn arbitrations(&mut self, ui: &mut Ui, state: &AppState, backend: &Backend) {
        let db = state.db.as_deref();
        let runs = &state.runs.arbitrations;
        if let Some(run) = self.selected.and_then(|at| runs.iter().find(|r| r.ended_at == at)) {
            ui.horizontal(|ui| {
                if kit::ghost_button(ui, tr("← All arbitrations")).clicked() {
                    self.selected = None;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if delete_button(ui, backend, RunKind::Arbitration, run.ended_at) {
                        self.selected = None;
                    }
                });
            });
            ui.add_space(6.0);
            super::runs_arbi::ui(ui, run, runs, db, &mut self.vitus, backend);
            return;
        }
        let completed_only = backend.shared.settings.read().unwrap().runs_completed_only;
        ui.horizontal(|ui| {
            if kit::ghost_button(ui, tr("Analyze EE.log…")).on_hover_text(tr("Adds the arbitrations in a saved EE.log that aren't here yet.")).clicked()
                && let Some(path) = rfd::FileDialog::new().add_filter("EE.log", &["log", "txt"]).pick_file()
            {
                backend.log(LogCmd::ImportArbitrations(path));
            }
            if kit::chip(ui, completed_only, tr("Completed only")).on_hover_text(tr("Hides aborted and failed arbitrations from the list.")).clicked() {
                stores::update_settings(backend, |s| s.runs_completed_only = !completed_only);
            }
        });
        ui.add_space(6.0);
        if let Some(run) = state.arbi_run.as_ref().filter(|r| r.ended.is_none()) {
            live_panel(ui, run, db);
            ui.add_space(10.0);
            ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
        }
        if runs.is_empty() {
            kit::empty(
                ui,
                tr("No arbitrations yet"),
                tr("Finished arbitrations are saved here. Only the host's log has drones: play solo or host to count them."),
            );
            return;
        }
        summary(ui, runs);
        ui.add_space(10.0);
        let shown: Vec<&ArbiRecord> = runs.iter().filter(|r| r.completed || !completed_only).collect();
        if shown.is_empty() {
            kit::empty(ui, tr("No completed arbitrations"), tr("Turn off \"Completed only\" to see the aborted ones."));
            return;
        }
        self.history(ui, &shown, db);
    }

    /// Saved runs, newest first; a click shows one in detail. Its columns are
    /// wider than a small window's page: it scrolls sideways then.
    fn history(&mut self, ui: &mut Ui, runs: &[&ArbiRecord], db: Option<&ItemDb>) {
        egui::ScrollArea::horizontal().id_salt("arbi-history").show(ui, |ui| self.history_table(ui, runs, db));
    }

    fn history_table(&mut self, ui: &mut Ui, runs: &[&ArbiRecord], db: Option<&ItemDb>) {
        TableBuilder::new(ui)
            .striped(true)
            .sense(Sense::click())
            .column(Column::exact(130.0))
            .column(Column::remainder().at_least(220.0))
            .column(Column::exact(100.0))
            .columns(Column::exact(84.0), 7)
            .header(26.0, |mut h| {
                for t in [
                    tr("Ended"),
                    tr("Node"),
                    tr("Result"),
                    tr("Duration"),
                    tr("Drones"),
                    tr("Despawned"),
                    tr("Per hour"),
                    tr("Average gap"),
                    tr("Enemies"),
                    tr("Vitus"),
                ] {
                    h.col(|ui| {
                        kit::caption(ui, t);
                    });
                }
            })
            .body(|body| {
                body.rows(26.0, runs.len(), |mut row| {
                    let run = runs[runs.len() - 1 - row.index()];
                    row.set_selected(self.selected == Some(run.ended_at));
                    let cells = [
                        format::local_datetime(run.ended_at),
                        run_name(run.name.as_deref(), &run.node, db),
                        String::new(),
                        format::clock(run.duration),
                        run.drones.len().to_string(),
                        run.despawned.to_string(),
                        run.drones_per_hour().map_or("—".into(), |n| format!("{n:.1}")),
                        run.mean_interval().map_or("—".into(), format::clock),
                        run.enemies.map_or("—".into(), |n| n.to_string()),
                        run.vitus().map_or("—".into(), |v| format!("≈{:.0}", v.mean)),
                    ];
                    for (i, text) in cells.into_iter().enumerate() {
                        row.col(|ui| {
                            if i == 2 {
                                outcome(ui, run.completed);
                            } else {
                                ui.label(text);
                            }
                        });
                    }
                    if row.response().clicked() {
                        self.selected = Some(run.ended_at);
                    }
                });
            });
    }
}

/// A run's detail in a popup over the view (one at a time), with its delete
/// button; false once it's closed or the run deleted.
pub(super) fn detail_window(ctx: &egui::Context, backend: &Backend, kind: RunKind, ended_at: chrono::DateTime<chrono::Utc>, add: impl FnOnce(&mut Ui)) -> bool {
    let mut deleted = false;
    let open = kit::popup(ctx, "run-detail", tr("Run details"), |ui| {
        // In a row: a bare right-to-left layout would centre the button in the
        // popup's whole height and push the details down.
        ui.horizontal(|ui| ui.with_layout(Layout::right_to_left(Align::Center), |ui| deleted = delete_button(ui, backend, kind, ended_at)));
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, add);
    });
    open && !deleted
}

/// Deletes a saved run on a second click (the first arms it, a click
/// anywhere else disarms it): the run log keeps no other copy. True once
/// the delete was sent.
fn delete_button(ui: &mut Ui, backend: &Backend, kind: RunKind, ended_at: chrono::DateTime<chrono::Utc>) -> bool {
    let id = egui::Id::unique(("delete-run", ended_at));
    let armed = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let text = if armed { tr("Click again to delete") } else { tr("Delete run") };
    let r = ui.add(egui::Button::new(RichText::new(text).color(NEGATIVE())).stroke(egui::Stroke::new(1.0, NEGATIVE())));
    if r.clicked() && armed {
        ui.data_mut(|d| d.remove::<bool>(id));
        backend.log(LogCmd::DeleteRun { kind, ended_at });
        return true;
    }
    if r.clicked() {
        ui.data_mut(|d| d.insert_temp(id, true));
    } else if armed && r.clicked_elsewhere() {
        ui.data_mut(|d| d.remove::<bool>(id));
    }
    false
}

/// A run's result as a pill.
pub(super) fn outcome(ui: &mut Ui, completed: bool) {
    if completed {
        kit::pill(ui, tr("Completed"), POSITIVE());
    } else {
        kit::pill(ui, tr("Aborted"), TEXT_MUTED());
    }
}

/// A heading and a row of labelled numbers.
pub(super) fn stats(ui: &mut Ui, items: &[(&str, String)]) {
    ui.horizontal_wrapped(|ui| {
        for (label, value) in items {
            // Each number with its label, so the row wraps between them.
            kit::keep_together(ui, |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    kit::caption(ui, label);
                    ui.label(RichText::new(value).size(15.0).family(theme::body_strong()));
                });
                ui.add_space(18.0);
            });
        }
    });
}

/// Totals over the saved runs. Rates count only runs with drones (a client's
/// runs log none), and the best only completed ones: a run aborted a minute
/// in can't stand for a whole one.
fn summary(ui: &mut Ui, runs: &[ArbiRecord]) {
    let hosted: Vec<&ArbiRecord> = runs.iter().filter(|r| !r.drones.is_empty()).collect();
    let drones: usize = hosted.iter().map(|r| r.drones.len()).sum();
    let hosted_secs: f64 = hosted.iter().map(|r| r.duration).sum();
    let total_secs: f64 = runs.iter().map(|r| r.duration).sum();
    let rate = (hosted_secs >= 60.0).then_some(drones as f64 * 3600.0 / hosted_secs);
    let completed = runs.iter().filter(|r| r.completed).count();
    let best = hosted.iter().filter(|r| r.completed).filter_map(|r| r.drones_per_hour()).fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v))));
    // Runs saved before enemies were counted have none to rate.
    let counted: Vec<&&ArbiRecord> = hosted.iter().filter(|r| r.enemies.is_some()).collect();
    let counted_secs: f64 = counted.iter().map(|r| r.duration).sum();
    let enemies: u32 = counted.iter().filter_map(|r| r.enemies).sum();
    let epm = (counted_secs >= 60.0).then_some(enemies as f64 * 60.0 / counted_secs);
    let vitus: f64 = hosted.iter().filter_map(|r| r.vitus()).map(|v| v.mean).sum();
    kit::card(ui, |ui| {
        ui.set_width(ui.available_width());
        stats(
            ui,
            &[
                (tr("Runs"), runs.len().to_string()),
                (tr("Completed"), completed.to_string()),
                (tr("Aborted"), (runs.len() - completed).to_string()),
                (tr("Time played"), format::duration_secs(total_secs as u64)),
                (tr("Drones"), drones.to_string()),
                (tr("Drones per hour"), rate.map_or("—".into(), |n| format!("{n:.1}"))),
                (tr("Best per hour"), best.map_or("—".into(), |n| format!("{n:.1}"))),
                (tr("Enemies per minute"), epm.map_or("—".into(), |n| format!("{n:.1}"))),
                (tr("Expected Vitus"), if counted.is_empty() { "—".into() } else { format!("≈{vitus:.0}") }),
            ],
        );
    });
}

/// The arbitration being played: its clock and its drones so far.
fn live_panel(ui: &mut Ui, run: &ArbiRun, db: Option<&ItemDb>) {
    kit::card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            kit::caption(ui, tr("Current run"));
            kit::card_title(ui, &run_name(run.name.as_deref(), &run.node, db));
            kit::pill(ui, tr("Live"), POSITIVE());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(format::clock(run.elapsed())).size(17.0).family(theme::body_strong()));
            });
        });
        ui.add_space(6.0);
        stats(
            ui,
            &[
                (tr("Drones spawned"), run.drones.len().to_string()),
                (tr("Despawned"), run.despawned.to_string()),
                (tr("Last drone"), run.since_last_drone().map_or("—".into(), |s| trf("{} ago", &[&format::clock(s)]))),
                (tr("Average gap"), run.mean_interval().map_or("—".into(), format::clock)),
                (tr("Enemies"), run.enemies().to_string()),
                (tr("On the field"), run.on_field.map_or("—".into(), |n| n.to_string())),
                (tr("Rotations"), run.rotations.len().to_string()),
                (tr("Vitus per hour"), run.vitus_per_hour(run.elapsed()).map_or("—".into(), |n| format!("≈{n:.0}"))),
            ],
        );
        ui.add_space(6.0);
        spawn_times(ui, &run.drones, true);
    });
}

/// When each drone spawned (run time), the newest highlighted while live.
fn spawn_times(ui: &mut Ui, drones: &[f64], live: bool) {
    if drones.is_empty() {
        ui.label(
            RichText::new(tr("No drones logged yet. Only the host's log has them: as a client you won't see any."))
                .size(12.0)
                .color(TEXT_MUTED()),
        );
        return;
    }
    kit::caption(ui, tr("Spawn times"));
    ui.horizontal_wrapped(|ui| {
        for (i, at) in drones.iter().enumerate() {
            let color = if live && i + 1 == drones.len() { ACCENT() } else { TEXT_SECONDARY() };
            ui.label(RichText::new(format::clock(*at)).size(12.5).color(color));
        }
    });
}
