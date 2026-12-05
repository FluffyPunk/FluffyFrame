//! A weapon's rows from the riven good-rolls sheet, laid out as the sheet has them:
//! per row, the three buff slots and the harmless curses, each ranked best first.
//! Riven details and the riven finder show it.

use egui::{Margin, RichText, Ui};
use fluffyframe_core::services::riven_good_rolls::{GoodRollData, Pick, Ranked};

use crate::i18n::{tr, trf};
use crate::theme::{self, *};

/// `label` names a sheet tag; `has(tag, positive)` marks the stats the riven on
/// show has (always false when there is none).
pub fn good_rolls(ui: &mut Ui, data: &GoodRollData, label: &dyn Fn(&str) -> String, has: &dyn Fn(&str, bool) -> bool) {
    for (i, roll) in data.rolls.iter().enumerate() {
        if i > 0 {
            ui.add_space(4.0);
            ui.separator();
        }
        egui::Grid::new(("good-roll", i)).num_columns(2).spacing([10.0, 4.0]).show(ui, |ui| {
            for (slot, ranked) in roll.positives.iter().enumerate() {
                ui.label(RichText::new(trf("Buff {}", &[&(slot + 1)])).size(12.5).color(TEXT_SECONDARY()));
                ranked_chips(ui, ranked, true, label, has);
                ui.end_row();
            }
            ui.label(RichText::new(tr("Curse")).size(12.5).color(TEXT_SECONDARY()));
            ranked_chips(ui, &roll.negatives, false, label, has);
            ui.end_row();
        });
        for note in &roll.notes {
            ui.label(RichText::new(note).size(11.5).color(TEXT_MUTED()));
        }
    }
}

/// One cell: equally good picks side by side, a "›" before each worse group.
fn ranked_chips(ui: &mut Ui, ranked: &Ranked, positive: bool, label: &dyn Fn(&str) -> String, has: &dyn Fn(&str, bool) -> bool) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        if ranked.is_empty() {
            ui.label(RichText::new("—").color(TEXT_MUTED()));
        }
        for (rank, group) in ranked.iter().enumerate() {
            if rank > 0 {
                ui.label(RichText::new("›").size(14.0).color(TEXT_MUTED())).on_hover_text(tr("Left of › is better; stats side by side are equally good."));
            }
            for pick in group {
                match pick {
                    Pick::Stat { tag, only, stars } => {
                        let mut text = format!("{}{}", label(tag), "*".repeat(*stars));
                        if let Some(only) = only {
                            text = format!("{text} ({})", condition(only));
                        }
                        stat_chip(ui, &text, positive, has(tag, positive));
                    }
                    Pick::Any => wildcard_chip(ui, tr("any")),
                    Pick::None => wildcard_chip(ui, tr("none")),
                }
            }
        }
    });
}

/// The sheet's condition on a stat, spelled out.
fn condition(only: &str) -> String {
    match only.to_lowercase().as_str() {
        "infl" => tr("Melee Influence").to_string(),
        "inc" => tr("Incarnon form").to_string(),
        "0%" => tr("weapon has none").to_string(),
        _ => only.to_string(),
    }
}

/// Green for a buff, red for a curse; filled and bold when the riven has it.
fn stat_chip(ui: &mut Ui, text: &str, positive: bool, matched: bool) {
    let color = if positive { POSITIVE() } else { NEGATIVE() };
    let (fill, stroke, text_color) =
        if matched { (alpha(color, 0.18), alpha(color, 0.7), color) } else { (alpha(color, 0.05), alpha(color, 0.25), TEXT_SECONDARY()) };
    egui::Frame::new()
        .fill(fill)
        .stroke(egui::Stroke::new(1.0, stroke))
        .corner_radius(RADIUS_SM())
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            let text = RichText::new(text).size(12.0).color(text_color);
            ui.label(if matched { text.family(theme::body_strong()) } else { text });
        });
}

/// "any" / "none": a slot the sheet leaves open.
fn wildcard_chip(ui: &mut Ui, text: &str) {
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0, BORDER_STRONG()))
        .corner_radius(RADIUS_SM())
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| ui.label(RichText::new(text).size(12.0).italics().color(TEXT_MUTED())));
}
