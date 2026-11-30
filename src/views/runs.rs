//! Run analyzer (no original): runs read from EE.log while they're played and
//! kept once they end: arbitrations, Eidolon hunts ([`super::runs_eidolon`])
//! and the Profit-Taker ([`super::runs_pt`]).

use egui::{Align, Layout, RichText, Sense, Ui};
use egui_extras::{Column, TableBuilder};
use fluffyframe_core::services::arbi_run::{ArbiRecord, ArbiRun};
use fluffyframe_core::services::item_database::ItemDb;

use crate::arbi_overlay::run_name;
use crate::components::{format, ui as kit};
use crate::i18n::{tr, trf};
use crate::stores::AppState;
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
    /// The saved arbitration shown in detail (when it ended).
    selected: Option<chrono::DateTime<chrono::Utc>>,
    /// The saved Eidolon hunt shown in detail.
    eidolon_selected: Option<chrono::DateTime<chrono::Utc>>,
    /// The saved Profit-Taker run shown in detail.
    pt_selected: Option<chrono::DateTime<chrono::Utc>>,
}

impl RunsView {
    pub fn ui(&mut self, ui: &mut Ui, state: &AppState) {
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
        match self.tab {
            Tab::Arbitrations => self.arbitrations(ui, state),
            Tab::Eidolons => super::runs_eidolon::ui(ui, &state.runs.eidolons, &mut self.eidolon_selected),
            Tab::ProfitTaker => super::runs_pt::ui(ui, &state.runs.profit_taker, &mut self.pt_selected),
        }
    }

    fn arbitrations(&mut self, ui: &mut Ui, state: &AppState) {
        let db = state.db.as_deref();
        if let Some(run) = state.arbi_run.as_ref().filter(|r| r.ended.is_none()) {
            live_panel(ui, run, db);
            ui.add_space(10.0);
            ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
        }
        let runs = &state.runs.arbitrations;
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
        let selected = self.selected.and_then(|at| runs.iter().find(|r| r.ended_at == at));
        if let Some(run) = selected {
            if clicked_away(ui, |ui| detail_panel(ui, run, db)) {
                self.selected = None;
            }
            ui.add_space(10.0);
        }
        self.history(ui, runs, db);
    }

    /// Saved runs, newest first; a click shows one in detail.
    fn history(&mut self, ui: &mut Ui, runs: &[ArbiRecord], db: Option<&ItemDb>) {
        TableBuilder::new(ui)
            .striped(true)
            .sense(Sense::click())
            .column(Column::exact(130.0))
            .column(Column::remainder().at_least(220.0))
            .column(Column::exact(100.0))
            .columns(Column::exact(90.0), 5)
            .header(26.0, |mut h| {
                for t in [tr("Ended"), tr("Node"), tr("Result"), tr("Duration"), tr("Drones"), tr("Despawned"), tr("Per hour"), tr("Average gap")] {
                    h.col(|ui| {
                        kit::caption(ui, t);
                    });
                }
            })
            .body(|body| {
                body.rows(26.0, runs.len(), |mut row| {
                    let run = &runs[runs.len() - 1 - row.index()];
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
                        self.selected = (self.selected != Some(run.ended_at)).then_some(run.ended_at);
                    }
                });
            });
    }
}

/// Draws a run's detail card; true when it was clicked, which closes it
/// like clicking its row again.
pub(super) fn clicked_away(ui: &mut Ui, add: impl FnOnce(&mut Ui)) -> bool {
    let rect = ui.scope(add).response.rect;
    ui.interact(rect, ui.scope_id().with("run-detail"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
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
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                kit::caption(ui, label);
                ui.label(RichText::new(value).size(15.0).family(theme::body_strong()));
            });
            ui.add_space(18.0);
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
    let rate = (hosted_secs >= 60.0).then(|| drones as f64 * 3600.0 / hosted_secs);
    let completed = runs.iter().filter(|r| r.completed).count();
    let best = hosted.iter().filter(|r| r.completed).filter_map(|r| r.drones_per_hour()).fold(None, |m: Option<f64>, v| Some(m.map_or(v, |m| m.max(v))));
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
            ],
        );
        ui.add_space(6.0);
        spawn_times(ui, &run.drones, true);
    });
}

/// A saved run: its numbers and when each drone came.
fn detail_panel(ui: &mut Ui, run: &ArbiRecord, db: Option<&ItemDb>) {
    kit::card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            kit::card_title(ui, &run_name(run.name.as_deref(), &run.node, db));
            outcome(ui, run.completed);
            ui.label(RichText::new(format::local_datetime(run.ended_at)).size(12.5).color(TEXT_MUTED()));
        });
        ui.add_space(6.0);
        stats(
            ui,
            &[
                (tr("Duration"), format::clock(run.duration)),
                (tr("Drones spawned"), run.drones.len().to_string()),
                (tr("Despawned"), run.despawned.to_string()),
                (tr("Per hour"), run.drones_per_hour().map_or("—".into(), |n| format!("{n:.1}"))),
                (tr("Average gap"), run.mean_interval().map_or("—".into(), format::clock)),
            ],
        );
        ui.add_space(6.0);
        spawn_times(ui, &run.drones, false);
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
