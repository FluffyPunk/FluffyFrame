//! Inventory › Loadouts: the arsenal's loadout presets, what each one equips
//! (configs, mods, arcanes, forma, shards), and its export as one Underframe link.

use egui::{Align, Layout, Margin, RichText, Ui, vec2};
use fluffyframe_core::services::item_database::ItemDb;
use fluffyframe_core::services::loadouts::{self, LoadoutItem, LoadoutPreset, SlotRole};
use fluffyframe_core::services::{rivens, underframe};

use crate::components::{archon, ui as kit};
use crate::i18n::{tr, trf, trn};
use crate::ipc::{Backend, DataCmd, ToastKind};
use crate::stores::AppState;
use crate::theme::*;

#[derive(Default)]
pub struct LoadoutsTab {
    search: String,
    /// Preset shown in the side panel, by its arsenal index.
    selected: Option<usize>,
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

impl LoadoutsTab {
    pub fn ui(&mut self, ui: &mut Ui, state: &mut AppState, backend: &Backend) {
        let (Some(inv), Some(db)) = (state.inventory.clone(), state.db.clone()) else { return };
        if inv.loadouts.is_empty() {
            kit::empty(ui, tr("No loadouts"), tr("This inventory has no saved loadout presets."));
            return;
        }
        if let Some(index) = self.selected {
            match inv.loadouts.iter().find(|p| p.index == index) {
                Some(preset) => self.side_panel(ui, state, backend, &db, preset),
                None => self.selected = None,
            }
        }

        ui.horizontal(|ui| {
            kit::search(ui, &mut self.search, tr("Search loadouts..."), 240.0);
        });
        ui.add_space(6.0);
        let q = self.search.trim().to_lowercase();
        let mut presets: Vec<(String, &LoadoutPreset)> = inv
            .loadouts
            .iter()
            .map(|p| (preset_name(p), p))
            .filter(|(name, p)| {
                q.is_empty()
                    || name.to_lowercase().contains(&q)
                    || p.items.iter().any(|i| i.name(&db).to_lowercase().contains(&q))
            })
            .collect();
        presets.sort_by_cached_key(|(name, p)| (name.to_lowercase(), p.index));
        let presets: Vec<&LoadoutPreset> = presets.into_iter().map(|(_, p)| p).collect();
        if presets.is_empty() {
            kit::empty(ui, tr("No loadouts"), tr("No loadout matches the search."));
            return;
        }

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
        let reveal = selected.and_then(|s| presets.iter().position(|p| p.index == s));
        kit::grid_sections(ui, vec![cards.heights(|i| heights[i]).reveal(reveal)]);
        if let Some(index) = clicked {
            self.selected = if selected == Some(index) { None } else { Some(index) };
        }
    }

    fn side_panel(&mut self, ui: &mut Ui, state: &mut AppState, backend: &Backend, db: &ItemDb, preset: &LoadoutPreset) {
        // The export needs Underframe's data: ask once per opened panel (cached on disk for a day).
        if state.underframe.is_none() && !state.underframe_requested {
            state.underframe_requested = true;
            backend.data(DataCmd::LoadUnderframe);
        }
        egui::Panel::right("loadout-details")
            .resizable(false)
            .exact_size(380.0)
            .frame(egui::Frame::new().inner_margin(Margin { left: 12, right: 0, top: 0, bottom: 0 }))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    kit::card(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            kit::card_title(ui, &preset_name(preset));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if kit::ghost_button(ui, "✕").on_hover_text(tr("Close")).clicked() {
                                    self.selected = None;
                                }
                            });
                        });
                        self.export(ui, state, db, preset);
                    });
                    let data = state.underframe.clone();
                    let mut copied = false;
                    for (i, item) in preset.items.iter().enumerate() {
                        ui.add_space(8.0);
                        let link = data.as_deref().and_then(|d| underframe::item_link(preset, i, db, d));
                        kit::card(ui, |ui| {
                            ui.set_width(ui.available_width());
                            copied |= item_details(ui, state, db, item, link.as_ref());
                        });
                    }
                    if copied {
                        state.toast(ToastKind::Success, tr("Underframe link copied"));
                    }
                });
            });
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
            ui.label(
                RichText::new(trf("Not on Underframe, left out: {}", &[&link.unmatched.join(", ")]))
                    .size(12.0)
                    .color(WARNING()),
            );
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
                ui.add(egui::Label::new(RichText::new(item.name(db)).size(13.0)).truncate());
                ui.label(RichText::new(tr(item.slot.label())).size(11.0).color(TEXT_MUTED()));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(config_letter(item.config)).size(12.0).color(TEXT_SECONDARY()))
                    .on_hover_text(trf("Config {}", &[&config_text(item)]));
                if !item.shards.is_empty() {
                    let rect = ui.allocate_space(vec2(item.shards.len() as f32 * 21.0, 16.0)).1;
                    archon::shard_pips(ui, state, &item.shards, rect.left_bottom());
                }
            });
        });
    }
}

/// An item's card in the side panel, with a menu to share its build alone
/// (`link`, once Underframe's data is in). True when the link was copied.
fn item_details(ui: &mut Ui, state: &AppState, db: &ItemDb, item: &LoadoutItem, link: Option<&underframe::ShareLink>) -> bool {
    let mut copied = false;
    ui.horizontal(|ui| {
        if let Some(link) = link {
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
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
                        ui.label(
                            RichText::new(trf("Not on Underframe, left out: {}", &[&link.unmatched.join(", ")]))
                                .size(12.0)
                                .color(WARNING()),
                        );
                    }
                });
                menu.response.on_hover_text(tr("Share this build alone"));
                ui.with_layout(Layout::left_to_right(Align::Min), |ui| item_header(ui, db, item));
            });
        } else {
            item_header(ui, db, item);
        }
    });
    if !item.shards.is_empty() {
        ui.add_space(4.0);
        for shard in &item.shards {
            ui.horizontal(|ui| {
                let rect = ui.allocate_space(vec2(16.0, 16.0)).1;
                archon::paint_socket(ui, state, Some(shard), rect);
                ui.label(RichText::new(format!("{} · {}", archon::shard_name(shard), shard.stat_label())).size(12.0));
            });
        }
    }
    let filled: Vec<(usize, &loadouts::SlottedMod)> =
        item.upgrades.iter().enumerate().filter_map(|(i, u)| u.as_ref().map(|u| (i, u))).collect();
    if filled.is_empty() {
        kit::caption(ui, tr("No mods"));
        return copied;
    }
    ui.add_space(4.0);
    egui::Grid::new(("loadout-mods", &item.unique_name)).num_columns(3).spacing(vec2(10.0, 3.0)).striped(true).show(ui, |ui| {
        for (i, m) in filled {
            let role = item.slot.role(i);
            let label = match role {
                SlotRole::Mod => String::new(),
                r => tr(r.label()).to_string(),
            };
            ui.label(RichText::new(label).size(11.0).color(TEXT_MUTED()));
            match m.riven.as_ref().and_then(|r| rivens::decode(r, &db.rivens, None)) {
                Some(riven) => {
                    let stats: Vec<String> = riven.stats.iter().map(|s| format!("{} {}", s.value_text(), s.name)).collect();
                    ui.add(egui::Label::new(RichText::new(format!("{} {}", riven.weapon_name, riven.suffix)).size(12.5).color(ACCENT())).truncate())
                        .on_hover_text(stats.join("\n"));
                }
                None => {
                    ui.add(egui::Label::new(RichText::new(db.name(&m.unique_name)).size(12.5)).truncate());
                }
            }
            let rank = if role == SlotRole::Arcane || m.rank > 0 { format!("R{}", m.rank) } else { String::new() };
            ui.label(RichText::new(rank).size(12.0).color(TEXT_SECONDARY()));
            ui.end_row();
        }
    });
    copied
}

/// Icon, name and facts of a side-panel item.
fn item_header(ui: &mut Ui, db: &ItemDb, item: &LoadoutItem) {
    kit::remote_image(ui, db.image_url(item.image_unique()).as_deref(), vec2(40.0, 40.0));
    ui.vertical(|ui| {
        kit::card_title(ui, &item.name(db));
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
