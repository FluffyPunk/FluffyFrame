//! Link buttons and item tiles (original: `WikiButton.svelte`, `DocsLink.svelte`).

use egui::{RichText, Ui, vec2};
use fluffyframe_core::config::constants::WIKI_BASE;

use crate::components::ui as kit;
use crate::i18n::tr;
use crate::stores::AppState;
use crate::theme::*;

pub fn wiki_button(ui: &mut Ui, name: &str) {
    let url = format!("{WIKI_BASE}{}", name.replace(' ', "_"));
    if ui.small_button(tr("Wiki ↗")).on_hover_text(&url).clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(url));
    }
}

pub fn open_link(ui: &mut Ui, label: &str, url: &str) {
    if ui.small_button(format!("{label} ↗")).on_hover_text(url).clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(url.to_string()));
    }
}

/// Item art in a framed square with its name below; `highlight` marks one the
/// player owns or has mastered. Clicks are the caller's (usually the item window).
pub fn item_tile(ui: &mut Ui, state: &AppState, unique: &str, name: &str, highlight: bool) -> egui::Response {
    let resp = ui
        .vertical(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(96.0, 96.0), egui::Sense::hover());
            let stroke = if highlight { egui::Stroke::new(2.0, POSITIVE()) } else { egui::Stroke::new(1.0, BORDER_STRONG()) };
            ui.painter().rect(rect, RADIUS_MD(), BG_RAISED(), stroke, egui::StrokeKind::Inside);
            if let Some(url) = state.db.as_ref().and_then(|db| db.image_url(unique)) {
                kit::paint_image_fit(ui, &url, rect.shrink(6.0));
            }
            ui.allocate_ui(vec2(96.0, 16.0), |ui| {
                ui.set_width(96.0);
                ui.vertical_centered(|ui| ui.add(egui::Label::new(RichText::new(crate::i18n::tr_any(name)).size(11.5).color(TEXT_SECONDARY())).truncate()));
            });
        })
        .response;
    resp.interact(egui::Sense::click())
}

/// A small item icon (its art from the item database), or nothing when there is none.
pub fn item_icon(ui: &mut Ui, state: &AppState, unique: Option<&str>, size: f32) -> egui::Response {
    let url = unique.and_then(|u| state.db.as_ref()?.image_url(u));
    kit::remote_image(ui, url.as_deref(), egui::Vec2::splat(size))
}
