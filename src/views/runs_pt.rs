//! The Runs view's Profit-Taker tab: saved fights, their totals and each
//! fight's phases (no original).

use chrono::{DateTime, Utc};
use egui::{RichText, Sense, Ui};
use egui_extras::{Column, TableBuilder};
use fluffyframe_core::services::run_log::RunKind;
use fluffyframe_core::services::pt_run::{PhaseKind, PtPhase, PtRecord};

use super::runs::{detail_window, outcome, stats};
use crate::pt_overlay::{element, limb};
use crate::components::{format, ui as kit};
use crate::ipc::Backend;
use format::{precise, precise_opt as opt};
use crate::i18n::{tr, trf};
use crate::theme::*;

pub fn ui(ui: &mut Ui, runs: &[PtRecord], selected: &mut Option<DateTime<Utc>>, backend: &Backend) {
    if runs.is_empty() {
        kit::empty(
            ui,
            tr("No Profit-Taker runs yet"),
            tr("Profit-Taker fights (the phase 4 bounty) are saved here once the boss dies or the run is aborted."),
        );
        return;
    }
    summary(ui, runs);
    ui.add_space(10.0);
    history(ui, runs, selected);
    if let Some(run) = selected.and_then(|at| runs.iter().find(|r| r.ended_at == at))
        && !detail_window(ui.ctx(), backend, RunKind::ProfitTaker, run.ended_at, |ui| detail(ui, run))
    {
        *selected = None;
    }
}

/// Totals over the saved fights; times count only fights that killed it.
fn summary(ui: &mut Ui, runs: &[PtRecord]) {
    let fights: Vec<f64> = runs.iter().filter(|r| r.completed).filter_map(PtRecord::fight).collect();
    let best = fights.iter().copied().reduce(f64::min);
    let mean = (!fights.is_empty()).then(|| fights.iter().sum::<f64>() / fights.len() as f64);
    let completed = runs.iter().filter(|r| r.completed).count();
    kit::card(ui, |ui| {
        ui.set_width(ui.available_width());
        stats(
            ui,
            &[
                (tr("Runs"), runs.len().to_string()),
                (tr("Completed"), completed.to_string()),
                (tr("Aborted"), (runs.len() - completed).to_string()),
                (tr("Best fight"), opt(best)),
                (tr("Average fight"), opt(mean)),
            ],
        );
    });
}

/// Scrolls sideways when the window is too narrow for its columns.
fn history(ui: &mut Ui, runs: &[PtRecord], selected: &mut Option<DateTime<Utc>>) {
    egui::ScrollArea::horizontal().id_salt("pt-history").show(ui, |ui| history_table(ui, runs, selected));
}

fn history_table(ui: &mut Ui, runs: &[PtRecord], selected: &mut Option<DateTime<Utc>>) {
    TableBuilder::new(ui)
        .striped(true)
        .sense(Sense::click())
        .column(Column::exact(130.0))
        .column(Column::exact(100.0))
        .columns(Column::exact(95.0), 6)
        .column(Column::remainder())
        .header(26.0, |mut h| {
            for t in [tr("Ended"), tr("Result"), tr("Total"), tr("Pre-fight"), tr("Fight"), tr("Shields"), tr("Limbs"), tr("Pylons"), ""] {
                h.col(|ui| {
                    kit::caption(ui, t);
                });
            }
        })
        .body(|body| {
            body.rows(26.0, runs.len(), |mut row| {
                let run = &runs[runs.len() - 1 - row.index()];
                row.set_selected(*selected == Some(run.ended_at));
                row.col(|ui| {
                    ui.label(format::local_datetime(run.ended_at));
                });
                row.col(|ui| outcome(ui, run.completed));
                for text in [
                    precise(run.duration),
                    opt(run.pre_fight()),
                    opt(run.fight()),
                    precise(run.shields_total()),
                    precise(run.limbs_total()),
                    precise(run.pylons_total()),
                    String::new(),
                ] {
                    row.col(|ui| {
                        ui.label(text);
                    });
                }
                if row.response().clicked() {
                    *selected = (*selected != Some(run.ended_at)).then_some(run.ended_at);
                }
            });
        });
}

/// One fight: its totals, then each phase.
fn detail(ui: &mut Ui, run: &PtRecord) {
    kit::card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            kit::card_title(ui, tr("Profit-Taker"));
            outcome(ui, run.completed);
            ui.label(RichText::new(format::local_datetime(run.ended_at)).size(12.5).color(TEXT_MUTED()));
        });
        ui.add_space(6.0);
        stats(
            ui,
            &[
                (tr("Total"), precise(run.duration)),
                (tr("Pre-fight"), opt(run.pre_fight())),
                (tr("Fight"), opt(run.fight())),
                (tr("Shields"), precise(run.shields_total())),
                (tr("Limbs"), precise(run.limbs_total())),
                (tr("Pylons"), precise(run.pylons_total())),
                (tr("Body"), opt(run.body())),
            ],
        );
        let (mut attack, mut pylons) = (0, 0);
        for phase in &run.phases {
            ui.add_space(8.0);
            ui.separator();
            match phase.kind {
                PhaseKind::Attack => {
                    attack += 1;
                    attack_phase(ui, attack, phase);
                }
                PhaseKind::Pylons => {
                    pylons += 1;
                    kit::caption(ui, &trf("Pylons {}", &[&pylons]));
                    stats(ui, &[(tr("Duration"), opt(phase.duration()))]);
                }
            }
        }
    });
}

/// A labelled row of chips: name and time.
fn chips(ui: &mut Ui, label: &str, items: Vec<(String, String)>) {
    if items.is_empty() {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.add_sized([90.0, 18.0], egui::Label::new(RichText::new(label.to_uppercase()).size(11.0).color(TEXT_MUTED())));
        for (name, time) in items {
            ui.label(RichText::new(name).size(12.5).color(TEXT_SECONDARY()));
            ui.label(RichText::new(time).size(12.5).color(ACCENT()));
            ui.add_space(8.0);
        }
    });
}

fn attack_phase(ui: &mut Ui, n: usize, phase: &PtPhase) {
    kit::caption(ui, &trf("Phase {}", &[&n]));
    stats(
        ui,
        &[
            (tr("Duration"), opt(phase.duration())),
            (tr("Shield"), opt(phase.shield_time())),
            (tr("Limbs"), opt(phase.limbs_time())),
        ],
    );
    let shields = phase.shield_elements().into_iter().map(|(e, t)| (element(e), opt(t))).collect();
    chips(ui, tr("Shield"), shields);
    let limbs = phase.limb_breaks().into_iter().map(|(p, t)| (limb(p), precise(t))).collect();
    chips(ui, tr("Limbs"), limbs);
}
