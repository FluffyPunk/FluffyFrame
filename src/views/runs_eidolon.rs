//! The Runs view's Eidolons tab: saved hunts, their totals and each
//! Eidolon's limbs, capture and shrine, timed as Idalon times them (no
//! original; see `eidolon_run`).

use chrono::{DateTime, Utc};
use egui::{RichText, Sense, Ui};
use egui_extras::{Column, TableBuilder};
use fluffyframe_core::services::run_log::RunKind;
use fluffyframe_core::services::eidolon_run::{Eidolon, EidolonRecord};

use super::runs::{detail_window, stats};
use crate::eidolon_overlay::kind_name;
use crate::components::{format, ui as kit};
use crate::ipc::Backend;
use crate::i18n::{tr, trf};
use crate::theme::*;
use format::{precise, precise_opt as opt};

pub fn ui(ui: &mut Ui, hunts: &[EidolonRecord], selected: &mut Option<DateTime<Utc>>, backend: &Backend) {
    if hunts.is_empty() {
        kit::empty(ui, tr("No Eidolon hunts yet"), tr("Trips to the Plains are saved here once an Eidolon came and you head back."));
        return;
    }
    summary(ui, hunts);
    ui.add_space(10.0);
    history(ui, hunts, selected);
    if let Some(hunt) = selected.and_then(|at| hunts.iter().find(|h| h.ended_at == at))
        && !detail_window(ui.ctx(), backend, RunKind::Eidolons, hunt.ended_at, |ui| detail(ui, hunt))
    {
        *selected = None;
    }
}

/// A hunt's result: a Tridolon, or how many were captured.
fn result(ui: &mut Ui, hunt: &EidolonRecord) {
    if hunt.completed() {
        kit::pill(ui, tr("Tridolon"), POSITIVE());
    } else {
        kit::pill(ui, &trf("Captures: {}", &[&hunt.captures()]), TEXT_MUTED());
    }
}

/// Totals over the saved hunts; times count only Tridolons.
fn summary(ui: &mut Ui, hunts: &[EidolonRecord]) {
    let times: Vec<f64> = hunts.iter().filter(|h| h.completed()).filter_map(EidolonRecord::real_time).collect();
    let best = times.iter().copied().reduce(f64::min);
    let mean = (!times.is_empty()).then(|| times.iter().sum::<f64>() / times.len() as f64);
    let captures: usize = hunts.iter().map(EidolonRecord::captures).sum();
    kit::card(ui, |ui| {
        ui.set_width(ui.available_width());
        stats(
            ui,
            &[
                (tr("Hunts"), hunts.len().to_string()),
                (tr("Tridolons"), times.len().to_string()),
                (tr("Captures"), captures.to_string()),
                (tr("Best real time"), opt(best)),
                (tr("Average real time"), opt(mean)),
            ],
        );
    });
}

fn history(ui: &mut Ui, hunts: &[EidolonRecord], selected: &mut Option<DateTime<Utc>>) {
    TableBuilder::new(ui)
        .striped(true)
        .sense(Sense::click())
        .column(Column::exact(130.0))
        .column(Column::exact(110.0))
        .columns(Column::exact(100.0), 3)
        .column(Column::remainder())
        .header(26.0, |mut h| {
            for t in [tr("Ended"), tr("Result"), tr("Real time"), tr("Extraction"), tr("Load"), ""] {
                h.col(|ui| {
                    kit::caption(ui, t);
                });
            }
        })
        .body(|body| {
            body.rows(26.0, hunts.len(), |mut row| {
                let hunt = &hunts[hunts.len() - 1 - row.index()];
                row.set_selected(*selected == Some(hunt.ended_at));
                row.col(|ui| {
                    ui.label(format::local_datetime(hunt.ended_at));
                });
                row.col(|ui| result(ui, hunt));
                for text in [opt(hunt.real_time()), precise(hunt.extraction_time()), opt(hunt.load), String::new()] {
                    row.col(|ui| {
                        ui.label(text);
                    });
                }
                if row.response().clicked() {
                    *selected = (*selected != Some(hunt.ended_at)).then_some(hunt.ended_at);
                }
            });
        });
}

/// One hunt: its totals, then each Eidolon.
fn detail(ui: &mut Ui, hunt: &EidolonRecord) {
    kit::card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            kit::card_title(ui, tr("Eidolon hunt"));
            result(ui, hunt);
            ui.label(RichText::new(format::local_datetime(hunt.ended_at)).size(12.5).color(TEXT_MUTED()));
        });
        ui.add_space(6.0);
        stats(
            ui,
            &[
                (tr("Real time"), opt(hunt.real_time())),
                (tr("Last limb"), opt(hunt.last_limb())),
                (tr("Median limb break"), opt(hunt.median_limb_break())),
                (tr("Extraction"), precise(hunt.extraction_time())),
                (tr("Load"), opt(hunt.load)),
            ],
        );
        for i in 0..hunt.eidolons.len() {
            ui.add_space(8.0);
            ui.separator();
            eidolon_block(ui, hunt, i);
        }
    });
}

/// A value with its smaller extras after it ("13.642s  +27.335s +3.883s").
fn with_extras(main: String, extras: &[f64]) -> String {
    let extras: Vec<String> = extras.iter().map(|e| format!("+{}", precise(*e))).collect();
    if extras.is_empty() { main } else { format!("{main}  {}", extras.join(" ")) }
}

fn eidolon_block(ui: &mut Ui, hunt: &EidolonRecord, i: usize) {
    let e: &Eidolon = &hunt.eidolons[i];
    ui.horizontal(|ui| {
        kit::caption(ui, kind_name(e.kind));
        if e.captured.is_some() {
            kit::pill(ui, tr("Captured"), POSITIVE());
        } else {
            kit::pill(ui, tr("Not captured"), TEXT_MUTED());
        }
    });
    let mut items = vec![
        (tr("Water limb"), with_extras(opt(e.water_limb()), &hunt.water_extras(i))),
        (tr("Capshot"), opt(e.capshot())),
        (tr("Last limb break"), opt(e.last_limb().map(|t| hunt.since_arrival(t)))),
    ];
    if let Some((shrine, shard)) = e.shrine_time(hunt.prev_arcane(i)) {
        items.push((tr("Shrine"), with_extras(precise(shrine), &shard.into_iter().collect::<Vec<_>>())));
    }
    stats(ui, &items);
    let breaks = e.limb_breaks();
    if !breaks.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.add_sized([90.0, 18.0], egui::Label::new(RichText::new(tr("Limb breaks").to_uppercase()).size(11.0).color(TEXT_MUTED())));
            for t in breaks {
                ui.label(RichText::new(precise(t)).size(12.5).color(ACCENT()));
                ui.add_space(6.0);
            }
        });
    }
}
