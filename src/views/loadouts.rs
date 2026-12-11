//! Loadouts: the arsenal's loadout presets, what each one equips (configs,
//! mods, arcanes, forma, shards), and its export as one Underframe link.
//! A preset opens in a popup with a tab per item, its mods laid out as the
//! game's mod screen lays them out.

use egui::{Align, Layout, Margin, RichText, Ui, vec2};
use fluffyframe_core::services::item_database::ItemDb;
use fluffyframe_core::services::loadouts::{self, LoadoutItem, LoadoutPreset, SlotRole};
use fluffyframe_core::services::{rivens, underframe};

use super::need_inventory;
use crate::components::{archon, format, ui as kit};
use crate::i18n::{tr, tr_any, trf, trn};
use crate::ipc::{Backend, DataCmd, ToastKind};
use crate::stores::AppState;
use crate::theme::*;

#[derive(Default)]
pub struct LoadoutsView {
    search: String,
    /// Preset open in the window, by its arsenal index.
    selected: Option<usize>,
    /// Item tab of the open preset.
    item_tab: usize,
}

fn preset_name(p: &LoadoutPreset) -> String {
    p.name.clone().unwrap_or_else(|| trf("Loadout {}", &[&(p.index + 1)]))
}

/// "A", "B", "C"… as the arsenal labels configs.
fn config_letter(config: usize) -> String {
    char::from_u32('A' as u32 + config as u32).map_or_else(|| (config + 1).to_string(), String::from)
}

fn config_text(item: &LoadoutItem) -> String {
    match &item.config_name {
        Some(name) => format!("{} · {name}", config_letter(item.config)),
        None => config_letter(item.config),
    }
}

impl LoadoutsView {
    pub fn ui(&mut self, ui: &mut Ui, state: &mut AppState, backend: &Backend) {
        if need_inventory(ui, state) {
            return;
        }
        let (Some(inv), Some(db)) = (state.inventory.clone(), state.db.clone()) else { return };
        ui.horizontal(|ui| {
            kit::page_title(ui, tr("Loadouts"), Some(inv.loadouts.len()));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                kit::search(ui, &mut self.search, tr("Search loadouts..."), 240.0);
            });
        });
        if inv.loadouts.is_empty() {
            kit::empty(ui, tr("No loadouts"), tr("This inventory has no saved loadout presets."));
            return;
        }
        ui.add_space(6.0);
        let q = self.search.trim().to_lowercase();
        let mut presets: Vec<(String, &LoadoutPreset)> = inv
            .loadouts
            .iter()
            .map(|p| (preset_name(p), p))
            .filter(|(name, p)| q.is_empty() || name.to_lowercase().contains(&q) || p.items.iter().any(|i| format::name_matches(&q, &i.name(&db))))
            .collect();
        presets.sort_by_cached_key(|(name, p)| (!p.favorite, name.to_lowercase(), p.index));
        let presets: Vec<&LoadoutPreset> = presets.into_iter().map(|(_, p)| p).collect();
        if presets.is_empty() {
            kit::empty(ui, tr("No loadouts"), tr("No loadout matches the search."));
        } else {
            let heights: Vec<f32> = presets.iter().map(|p| 58.0 + p.items.len() as f32 * 34.0).collect();
            let selected = self.selected;
            let mut clicked = None;
            let cards = kit::GridSection::new(300.0, 0.0, presets.len(), |ui, i| {
                let p = presets[i];
                let highlight = (selected == Some(p.index)).then(ACCENT);
                let resp = kit::grid_card(ui, highlight, |ui| {
                    egui::Frame::new().inner_margin(Margin::same(12)).show(ui, |ui| preset_card(ui, state, &db, p));
                });
                if resp.on_hover_text(tr("Show the loadout")).clicked() {
                    clicked = Some(p.index);
                }
            });
            kit::grid_sections(ui, vec![cards.heights(|i| heights[i])]);
            if let Some(index) = clicked {
                self.selected = Some(index);
                self.item_tab = 0;
            }
        }
        if let Some(index) = self.selected {
            match inv.loadouts.iter().find(|p| p.index == index) {
                Some(preset) => self.window(ui.ctx(), state, backend, &db, preset),
                None => self.selected = None,
            }
        }
    }

    fn window(&mut self, ctx: &egui::Context, state: &mut AppState, backend: &Backend, db: &ItemDb, preset: &LoadoutPreset) {
        // The export needs Underframe's data: ask once per opened preset (cached on disk for a day).
        if state.underframe.is_none() && !state.underframe_requested {
            state.underframe_requested = true;
            backend.data(DataCmd::LoadUnderframe);
        }
        let mut copied = false;
        let open = kit::popup(ctx, "loadout-window", &preset_name(preset), |ui| {
                self.export(ui, state, db, preset);
                ui.add_space(4.0);
                let tabs: Vec<(usize, String)> = preset.items.iter().enumerate().map(|(i, it)| (i, tr_any(&it.name(db)))).collect();
                self.item_tab = self.item_tab.min(preset.items.len().saturating_sub(1));
                kit::tabs(ui, &mut self.item_tab, &tabs);
                let Some(item) = preset.items.get(self.item_tab) else { return };
                let link = state.underframe.as_deref().and_then(|d| underframe::item_link(preset, self.item_tab, db, d));
                egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                    copied |= item_details(ui, state, db, item, link.as_ref());
                });
        });
        if copied {
            state.toast(ToastKind::Success, tr("Underframe link copied"));
        }
        if !open {
            self.selected = None;
        }
    }

    fn export(&self, ui: &mut Ui, state: &AppState, db: &ItemDb, preset: &LoadoutPreset) {
        let Some(data) = &state.underframe else {
            ui.horizontal(|ui| {
                if state.underframe_requested {
                    ui.spinner();
                    kit::caption(ui, tr("Loading Underframe data…"));
                } else {
                    kit::caption(ui, tr("Underframe data unavailable."));
                }
            });
            return;
        };
        let Some(link) = underframe::share_link(preset, db, data) else { return };
        ui.horizontal_wrapped(|ui| {
            if kit::primary_button(ui, tr("Open in Underframe")).clicked() {
                ui.ctx().open_url(egui::OpenUrl::new_tab(&link.url));
            }
            if kit::ghost_button(ui, tr("Copy Underframe link")).clicked() {
                ui.ctx().copy_text(link.url.clone());
            }
        });
        kit::caption(ui, tr("One build for the Warframe, with the weapons and companion as its partner builds."));
        if !link.unmatched.is_empty() {
            ui.label(RichText::new(trf("Not on Underframe, left out: {}", &[&link.unmatched.join(", ")])).size(12.0).color(WARNING()));
        }
    }
}

fn preset_card(ui: &mut Ui, state: &AppState, db: &ItemDb, p: &LoadoutPreset) {
    ui.horizontal(|ui| {
        if p.favorite {
            ui.label(RichText::new("★").color(ACCENT()));
        }
        ui.add(egui::Label::new(RichText::new(preset_name(p)).family(crate::theme::body_strong())).truncate());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if let Some(focus) = p.focus.as_deref().and_then(loadouts::focus_label) {
                kit::pill(ui, tr(focus), TEXT_SECONDARY());
            }
        });
    });
    ui.add_space(4.0);
    for item in &p.items {
        ui.horizontal(|ui| {
            kit::remote_image(ui, db.image_url(item.image_unique()).as_deref(), vec2(28.0, 28.0));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.add(egui::Label::new(RichText::new(tr_any(&item.name(db))).size(13.0)).truncate());
                let sub = match item.subsume.as_ref() {
                    Some(s) => format!("{} · {}", tr(item.slot.label()), tr_any(&db.ability_name(&s.ability))),
                    None => tr(item.slot.label()).to_string(),
                };
                let label = ui.add(egui::Label::new(RichText::new(sub).size(11.0).color(TEXT_MUTED())).truncate());
                if let Some(t) = subsume_text(db, item) {
                    label.on_hover_text(trf("Helminth: {}", &[&t]));
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(config_letter(item.config)).size(12.0).color(TEXT_SECONDARY())).on_hover_text(trf("Config {}", &[&config_text(item)]));
                if !item.shards.is_empty() {
                    let rect = ui.allocate_space(vec2(item.shards.len() as f32 * 21.0, 16.0)).1;
                    archon::shard_pips(ui, state, &item.shards, rect.left_bottom());
                }
            });
        });
    }
}

/// One item's build: header and share menu, shards, then its mods as a
/// build showcase lays them out (see [`mod_board`]). True when the Underframe
/// link was copied.
fn item_details(ui: &mut Ui, state: &AppState, db: &ItemDb, item: &LoadoutItem, link: Option<&underframe::ShareLink>) -> bool {
    let mut copied = false;
    kit::split_row(
        ui,
        |ui| item_header(ui, db, item),
        |ui| {
            let Some(link) = link else { return };
            let menu = ui.menu_button(tr("Share"), |ui| {
                if ui.button(tr("Open in Underframe")).clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(&link.url));
                    ui.close();
                }
                if ui.button(tr("Copy Underframe link")).clicked() {
                    ui.ctx().copy_text(link.url.clone());
                    copied = true;
                    ui.close();
                }
                if !link.unmatched.is_empty() {
                    ui.label(RichText::new(trf("Not on Underframe, left out: {}", &[&link.unmatched.join(", ")])).size(12.0).color(WARNING()));
                }
            });
            menu.response.on_hover_text(tr("Share this build alone"));
        },
    );
    if !item.shards.is_empty() {
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            for shard in &item.shards {
                let rect = ui.allocate_space(vec2(16.0, 16.0)).1;
                archon::paint_socket(ui, state, Some(shard), rect);
                ui.label(RichText::new(format!("{} · {}", archon::shard_name(shard), archon::shard_stat(shard))).size(12.0));
                ui.add_space(8.0);
            }
        });
    }
    ui.add_space(8.0);
    mod_board(ui, db, item);
    copied
}

/// Collapsed mod cards are about twice as wide as tall.
const CARD_RATIO: f32 = 0.5;
const CARD_GAP: f32 = 12.0;
const CARD_MIN_W: f32 = 120.0;
const CARD_MAX_W: f32 = 190.0;

/// The build as the game's mod screen shows it with collapsed cards: the
/// special slots (aura, stance, exilus) centred on top, the mods four to a row
/// (five for companions), then the arcanes centred below. Cards stretch with
/// the window up to [`CARD_MAX_W`]; when four don't fit, two to a row.
fn mod_board(ui: &mut Ui, db: &ItemDb, item: &LoadoutItem) {
    let layout = item.slot.layout();
    let gaps = |n: usize| CARD_GAP * n.saturating_sub(1) as f32;
    let full = if layout.mods > 8 { 5 } else { 4 };
    let cols = if ui.available_width() >= full as f32 * CARD_MIN_W + gaps(full) { full } else { 2 };
    let w = ((ui.available_width() - gaps(cols)) / cols as f32).min(CARD_MAX_W);
    let h = w * CARD_RATIO;
    // Arcanes: their round art with the name and rank below.
    let arcane_h = h * 1.25 + 30.0;

    let mut rows: Vec<(Vec<usize>, bool)> = Vec::new();
    rows.extend(layout.special.chunks(cols).map(|c| (c.to_vec(), false)));
    let mods: Vec<usize> = (0..layout.mods).collect();
    rows.extend(mods.chunks(cols).map(|c| (c.to_vec(), false)));
    rows.extend(layout.arcanes.chunks(cols).map(|c| (c.to_vec(), true)));
    let height: f32 = rows.iter().map(|(_, arcane)| if *arcane { arcane_h } else { h }).sum::<f32>() + gaps(rows.len());

    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), egui::Sense::hover());
    let mut y = rect.top();
    for (row, arcane) in rows {
        // Each row centred, as the game centres a short top or bottom row.
        let left = rect.center().x - (row.len() as f32 * w + gaps(row.len())) / 2.0;
        let row_h = if arcane { arcane_h } else { h };
        for (c, i) in row.into_iter().enumerate() {
            let cell = egui::Rect::from_min_size(egui::pos2(left + c as f32 * (w + CARD_GAP), y), vec2(w, row_h));
            if arcane {
                arcane_slot(ui, cell, db, item, i);
            } else {
                mod_card(ui, cell, db, item, i);
            }
        }
        y += row_h + CARD_GAP;
    }
}

/// Frame colour by mod tier, as the game frames its cards.
fn tier_color(rarity: Option<&str>, riven: bool) -> egui::Color32 {
    use egui::Color32 as C;
    if riven {
        return C::from_rgb(0xb0, 0x7c, 0xff);
    }
    match rarity {
        Some("COMMON") => C::from_rgb(0xb5, 0x83, 0x5a),
        Some("RARE") => C::from_rgb(0xd9, 0xb2, 0x50),
        Some("LEGENDARY") => C::from_rgb(0xe8, 0xe8, 0xf2),
        _ => C::from_rgb(0xc4, 0xc9, 0xd0),
    }
}

fn slot_polarity(item: &LoadoutItem, index: usize) -> Option<&str> {
    item.polarities.iter().find(|(i, _)| *i == index).map(|(_, p)| p.as_str())
}

/// A collapsed mod card: the tier frame, the card art faded behind the name,
/// the drain and polarity tab top right, and the rank pips along the bottom.
/// An empty slot shows its polarity and role.
fn mod_card(ui: &mut Ui, rect: egui::Rect, db: &ItemDb, item: &LoadoutItem, index: usize) {
    use egui::{Color32, Stroke, StrokeKind};
    let role = item.slot.role(index);
    let resp = ui.interact(rect, ui.make_persistent_id(("mod-slot", &item.unique_name, index)), egui::Sense::hover());
    let painter = ui.painter().clone();
    let slot_pol = slot_polarity(item, index);
    let Some(m) = item.upgrades.get(index).and_then(Option::as_ref) else {
        painter.rect(rect, 6.0, Color32::from_black_alpha(90), Stroke::new(1.0, BORDER()), StrokeKind::Inside);
        if let Some(icon) = slot_pol.and_then(crate::assets::polarity_icon) {
            let s = rect.height() * 0.32;
            egui::Image::new(icon).tint(TEXT_MUTED()).paint_at(ui, egui::Rect::from_center_size(rect.center(), vec2(s, s)));
        }
        if role != SlotRole::Mod {
            painter.text(rect.center_bottom() - vec2(0.0, 6.0), egui::Align2::CENTER_BOTTOM, tr(role.label()), egui::FontId::proportional(11.0), TEXT_MUTED());
        }
        return;
    };
    let info = db.get(&m.unique_name);
    let riven = m.riven.as_ref().and_then(|r| rivens::decode(r, &db.rivens, None));
    let tier = tier_color(info.and_then(|i| i.rarity.as_deref()), riven.is_some());

    // Frame: tier metal around a dark inner panel holding the faded art.
    painter.rect(rect, 6.0, tier.gamma_multiply(0.35), Stroke::new(2.0, tier), StrokeKind::Inside);
    let inner = rect.shrink(4.0);
    match db.image_url(&m.unique_name) {
        Some(url) => {
            egui::Image::new(url)
                .uv(egui::Rect::from_min_max(egui::pos2(0.08, 0.12), egui::pos2(0.92, 0.52)))
                .tint(Color32::from_gray(120))
                .corner_radius(4.0)
                .paint_at(ui, inner);
        }
        None => {
            painter.rect_filled(inner, 4.0, Color32::from_gray(40));
        }
    }
    painter.rect_filled(inner, 4.0, Color32::from_black_alpha(70));
    painter.hline(rect.x_range().shrink(rect.width() * 0.2), rect.top() + 1.0, Stroke::new(1.5, tier));
    painter.hline(rect.x_range().shrink(rect.width() * 0.2), rect.bottom() - 1.0, Stroke::new(1.5, tier));

    // Name, centred, with a shadow so it reads over the art.
    let name = match &riven {
        Some(r) => format!("{} {}", tr_any(&r.weapon_name), r.suffix),
        None => tr_any(&db.name(&m.unique_name)),
    };
    let font = egui::FontId::proportional((rect.height() * 0.17).clamp(11.0, 14.5));
    let galley = painter.layout(name.clone(), font.clone(), Color32::WHITE, inner.width() - 12.0);
    let at = egui::pos2(rect.center().x - galley.size().x / 2.0, rect.center().y - galley.size().y / 2.0 + rect.height() * 0.04);
    let shadow = painter.layout(name.clone(), font, Color32::BLACK, inner.width() - 12.0);
    painter.galley(at + vec2(1.0, 1.0), shadow, Color32::BLACK);
    painter.galley(at, galley, Color32::WHITE);

    // Drain tab: capacity cost (or an aura's gain) and the mod's polarity,
    // green when the slot's polarity matches, red when it differs.
    let mod_pol = info.and_then(|i| i.polarity.as_deref());
    if let Some(base) = info.and_then(|i| i.base_drain) {
        let (drain, fit) = loadouts::mod_drain(base, m.rank, mod_pol, slot_pol);
        let color = match fit {
            loadouts::PolarityFit::Match => POSITIVE(),
            loadouts::PolarityFit::Mismatch => NEGATIVE(),
            loadouts::PolarityFit::Neutral => Color32::WHITE,
        };
        let text = painter.layout_no_wrap(drain.abs().to_string(), egui::FontId::proportional(11.5), color);
        let icon = 11.0;
        let tab_w = text.size().x + icon + 12.0;
        let tab = egui::Rect::from_min_size(egui::pos2(inner.right() - tab_w - 2.0, inner.top() + 3.0), vec2(tab_w, 16.0));
        painter.rect_filled(tab, 3.0, Color32::from_black_alpha(200));
        painter.galley(egui::pos2(tab.left() + 4.0, tab.center().y - text.size().y / 2.0), text, color);
        if let Some(img) = mod_pol.and_then(crate::assets::polarity_icon) {
            egui::Image::new(img).tint(color).paint_at(ui, egui::Rect::from_min_size(egui::pos2(tab.right() - icon - 4.0, tab.center().y - icon / 2.0), vec2(icon, icon)));
        }
    }

    // Rank pips, centred on the bottom edge.
    let max = info.and_then(|i| i.max_rank).unwrap_or(m.rank).max(m.rank);
    if max > 0 {
        let (pip, step) = (4.0, 6.0);
        let start = rect.center().x - (max as f32 - 1.0) * step / 2.0;
        for k in 0..max {
            let c = egui::pos2(start + k as f32 * step, rect.bottom() - 7.0);
            let color = if k < m.rank { Color32::from_rgb(0x5f, 0xd4, 0xff) } else { Color32::from_white_alpha(50) };
            painter.circle_filled(c, pip / 2.0, color);
        }
    }

    let mut tip = match &riven {
        Some(r) => std::iter::once(name).chain(r.stats.iter().map(|s| format!("{} {}", s.value_text(), s.name))).collect::<Vec<_>>().join("\n"),
        None => format!("{name} · {}", trf("Rank {}", &[&m.rank])),
    };
    if role != SlotRole::Mod {
        tip = format!("{}: {tip}", tr(role.label()));
    }
    resp.on_hover_text(tip);
}

/// An arcane as the mod screen shows it: its art, then name and rank.
fn arcane_slot(ui: &mut Ui, rect: egui::Rect, db: &ItemDb, item: &LoadoutItem, index: usize) {
    let painter = ui.painter().clone();
    let art = egui::Rect::from_center_size(egui::pos2(rect.center().x, rect.top() + (rect.height() - 30.0) / 2.0), vec2(rect.height() - 30.0, rect.height() - 30.0));
    let Some(m) = item.upgrades.get(index).and_then(Option::as_ref) else {
        painter.circle_stroke(art.center(), art.width() * 0.35, egui::Stroke::new(1.0, BORDER()));
        painter.text(art.center_bottom() + vec2(0.0, 6.0), egui::Align2::CENTER_TOP, tr(SlotRole::Arcane.label()), egui::FontId::proportional(11.0), TEXT_MUTED());
        return;
    };
    if let Some(url) = db.image_url(&m.unique_name) {
        kit::paint_image_fit(ui, &url, art);
    }
    let name = tr_any(&db.name(&m.unique_name));
    painter.text(art.center_bottom() + vec2(0.0, 4.0), egui::Align2::CENTER_TOP, &name, egui::FontId::new(12.5, crate::theme::body_strong()), TEXT());
    painter.text(art.center_bottom() + vec2(0.0, 19.0), egui::Align2::CENTER_TOP, trf("Rank {}", &[&m.rank]), egui::FontId::proportional(11.0), TEXT_SECONDARY());
}

/// "Marked for Death over Well of Life": a Warframe's Helminth subsume.
fn subsume_text(db: &ItemDb, item: &LoadoutItem) -> Option<String> {
    let s = item.subsume.as_ref()?;
    let ability = tr_any(&db.ability_name(&s.ability));
    Some(match db.suit_abilities.get(&item.unique_name).and_then(|a| a.get(s.replaces)) {
        Some(replaced) => trf("{} over {}", &[&ability, &tr_any(&db.ability_name(replaced))]),
        None => ability,
    })
}

/// Icon, name and facts of the open item.
fn item_header(ui: &mut Ui, db: &ItemDb, item: &LoadoutItem) {
    kit::remote_image(ui, db.image_url(item.image_unique()).as_deref(), vec2(40.0, 40.0));
    ui.vertical(|ui| {
        kit::card_title(ui, &tr_any(&item.name(db)));
        let mut facts = vec![tr(item.slot.label()).to_string(), trf("Config {}", &[&config_text(item)])];
        if item.forma_count() > 0 {
            facts.push(trn("{} forma", "{} forma", item.forma_count() as u64, &[&item.forma_count()]));
        }
        if !item.potato {
            facts.push(tr("No reactor").to_string());
        }
        if !item.incarnon.is_empty() {
            // Evolution I is the form itself; the picks start at II.
            let picks: Vec<String> = item.incarnon.iter().skip(1).map(|p| (p + 1).to_string()).collect();
            facts.push(if picks.is_empty() { tr("Incarnon").to_string() } else { trf("Incarnon {}", &[&picks.join("-")]) });
        }
        kit::caption(ui, &facts.join(" · "));
        if let Some(subsume) = subsume_text(db, item) {
            ui.label(RichText::new(trf("Helminth: {}", &[&subsume])).size(12.5).color(ACCENT()));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configs_are_lettered() {
        assert_eq!(config_letter(0), "A");
        assert_eq!(config_letter(2), "C");
    }
}
