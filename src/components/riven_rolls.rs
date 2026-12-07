//! A weapon's rows from the riven good-rolls sheet, laid out as the sheet has them:
//! per row, the three buff slots and the harmless curses, each ranked best first.
//! Riven details and the riven finder show it.

use std::sync::Arc;

use egui::{Color32, Galley, RichText, Sense, Stroke, StrokeKind, TextStyle, TextWrapMode, Ui, Vec2, WidgetText, pos2, vec2};
use fluffyframe_core::services::riven_good_rolls::{GoodRollData, Pick, Ranked};

use crate::components::ui as kit;
use crate::i18n::{tr, trf};
use crate::theme::{self, *};

/// Space between a chip's border and its text.
const CHIP_PADDING: Vec2 = vec2(6.0, 2.0);

/// `label` names a sheet tag; `has(tag, positive)` marks the stats the riven on
/// show has (always false when there is none).
///
/// One sheet row at a time, picked with a "Roll N" switch: a weapon can have
/// several, and stacked they made the panel taller than the page around it.
/// The pick lives in egui's memory under the data's address, so another
/// weapon starts on its first row.
pub fn good_rolls(ui: &mut Ui, data: &GoodRollData, label: &dyn Fn(&str) -> String, has: &dyn Fn(&str, bool) -> bool) {
    let id = ui.scope_id().with(("good-roll-tab", std::ptr::from_ref(data) as usize));
    let mut current: usize = ui.data(|d| d.get_temp(id)).unwrap_or(0).min(data.rolls.len().saturating_sub(1));
    if data.rolls.len() > 1 {
        let names: Vec<String> = (1..=data.rolls.len()).map(|n| trf("Roll {}", &[&n])).collect();
        let options: Vec<(usize, &str)> = names.iter().map(String::as_str).enumerate().collect();
        if kit::segmented(ui, &mut current, &options) {
            ui.data_mut(|d| d.insert_temp(id, current));
        }
        ui.add_space(6.0);
    }
    let Some(roll) = data.rolls.get(current) else { return };

    // Rows laid out by hand rather than in a `Grid`: a grid centres each cell in
    // the row's height from the last frame, so a chip cell that wraps to a
    // second line would start halfway down its row.
    let mut rows: Vec<_> = roll.positives.iter().enumerate().map(|(slot, ranked)| (caption(ui, trf("Buff {}", &[&(slot + 1)])), ranked, true)).collect();
    rows.push((caption(ui, tr("Curse").to_string()), &roll.negatives, false));
    let caption_width = rows.iter().map(|(g, _, _)| g.size().x).fold(0.0, f32::max);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = vec2(10.0, 4.0);
        for (galley, ranked, positive) in rows {
            ui.horizontal_top(|ui| {
                // Centred in a line as tall as the wrapping layout's first one,
                // which centres the chips the same way.
                let (rect, _) = ui.allocate_exact_size(vec2(caption_width, ui.spacing().interact_size.y), Sense::hover());
                ui.painter().galley(pos2(rect.left(), rect.center().y - galley.size().y / 2.0), galley, TEXT_SECONDARY());
                ranked_chips(ui, ranked, positive, label, has);
            });
        }
    });
    for note in &roll.notes {
        ui.label(RichText::new(note).size(11.5).color(TEXT_MUTED()));
    }
}

/// A slot's name ("Buff 1", "Curse"), laid out for measuring the column.
fn caption(ui: &Ui, text: String) -> Arc<Galley> {
    WidgetText::from(RichText::new(text).size(12.5).color(TEXT_SECONDARY())).into_galley(ui, Some(TextWrapMode::Extend), f32::INFINITY, TextStyle::Body)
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
    let text = RichText::new(text).size(12.0).color(text_color);
    chip(ui, if matched { text.family(theme::body_strong()) } else { text }, fill, stroke);
}

/// "any" / "none": a slot the sheet leaves open.
fn wildcard_chip(ui: &mut Ui, text: &str) {
    chip(ui, RichText::new(text).size(12.0).italics().color(TEXT_MUTED()), Color32::TRANSPARENT, BORDER_STRONG());
}

/// A boxed label allocated as one widget, so `horizontal_wrapped` moves the
/// whole chip to the next line; a `Frame` starts at the cursor and its label
/// would instead wrap letter by letter into the space left on the row.
fn chip(ui: &mut Ui, text: RichText, fill: Color32, stroke: Color32) {
    let galley = WidgetText::from(text).into_galley(ui, Some(TextWrapMode::Extend), f32::INFINITY, TextStyle::Body);
    let (rect, _) = ui.allocate_exact_size(galley.size() + 2.0 * CHIP_PADDING, Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().rect(rect, RADIUS_SM(), fill, Stroke::new(1.0, stroke), StrokeKind::Inside);
        ui.painter().galley(rect.min + CHIP_PADDING, galley, TEXT());
    }
}
