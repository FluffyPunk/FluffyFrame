//! World (original: `src/views/WorldView.svelte`, `src/components/world/*`,
//! `src/lib/world/baroPlanner.ts`).

use chrono::Utc;
use egui::{Align, FontId, Layout, Margin, RichText, Ui, vec2};
use egui_extras::{Column, TableBuilder};
use fluffyframe_core::services::unlocks::Feature;
use fluffyframe_core::services::world_state::{Alert, WorldState};

use super::arbi::ArbiView;
use super::need_game_data;
use crate::assets;
use crate::components::{format, locked, ui as kit};
use crate::ipc::{Backend, DataCmd};
use crate::stores::{self, AppState};
use crate::theme::{self, *};
use crate::i18n::{tr, trf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Tab {
    #[default]
    World,
    Arbitrations,
    Bounties,
    Baro,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum FissureFilter {
    #[default]
    Normal,
    SteelPath,
    Storms,
}

#[derive(Default)]
pub struct WorldView {
    tab: Tab,
    bounties: super::bounties::BountiesView,
    fissures: FissureFilter,
    tier: Option<&'static str>,
    baro_search: String,
    baro_unowned: bool,
    arbi: ArbiView,
}


impl WorldView {
    /// Opens on the Baro tab (the Dashboard's Baro banner).
    pub fn show_baro(&mut self) {
        self.tab = Tab::Baro;
    }

    pub fn ui(&mut self, ui: &mut Ui, state: &mut AppState, backend: &Backend) {
        if need_game_data(ui, state) {
            return;
        }
        ui.horizontal(|ui| {
            kit::page_title(ui, tr("World"), None);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(b) = state.world.as_ref().and_then(|w| w.void_trader.clone()) {
                    let text = if b.is_active(Utc::now()) {
                        trf("Baro leaves in {} - {}", &[&format::until(b.expiry), &format::node(&b.location)])
                    } else {
                        trf("Baro arrives in {} - {}", &[&format::until(b.activation), &format::node(&b.location)])
                    };
                    kit::chip(ui, true, &text);
                }
                if kit::ghost_button(ui, tr("⟳ Refresh")).clicked() {
                    backend.data(DataCmd::RefreshWorld);
                }
                if let Some(t) = state.world.as_ref().and_then(|w| w.fetched_at) {
                    ui.label(RichText::new(trf("Updated {}", &[&format::ago(t)])).size(12.0).color(TEXT_MUTED()));
                }
            });
        });
        kit::tabs(
            ui,
            &mut self.tab,
            &[
                (Tab::World, tr(tr("World")).into()),
                (Tab::Arbitrations, tr(tr("Arbitrations")).into()),
                (Tab::Bounties, tr(tr("Bounties")).into()),
                (Tab::Baro, tr(tr("Baro")).into()),
            ],
        );
        ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
        if self.tab == Tab::Arbitrations {
            match state.locked(Feature::Arbitrations) {
                Some(missing) => locked::cover(ui, &missing),
                None => self.arbi.ui(ui, state, backend),
            }
            return;
        }
        let Some(ws) = state.world.clone() else {
            ui.spinner();
            return;
        };
        match self.tab {
            Tab::World => self.world(ui, state, backend, &ws),
            Tab::Bounties => self.bounties.ui(ui, state, backend, &ws),
            Tab::Baro => self.baro(ui, state, backend, &ws),
            Tab::Arbitrations => {}
        }
    }

    fn world(&mut self, ui: &mut Ui, state: &mut AppState, backend: &Backend, ws: &WorldState) {

        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            // Two columns, stacked on narrow windows.
            kit::responsive_columns(ui, 420.0, 2, |ui, col| {
                if col == 0 {
                section(ui, tr("Planet Cycles"), |ui| {
                    let (alerts, lead) = {
                        let s = backend.shared.settings.read().unwrap();
                        (s.cycle_alerts.clone(), s.cycle_alert_minutes)
                    };
                    let mut toggled = None;
                    let per_row = kit::fit_columns(ui, 300.0, 2);
                    ui.columns(per_row, |c| {
                        for (n, cy) in ws.cycles.iter().enumerate() {
                            let ui = &mut c[n % per_row];
                            kit::split_row(
                                ui,
                                // Two lines on each side (name over state, time over the
                                // next state), so longer languages fit beside each other.
                                |ui| {
                                    kit::round_icon(ui, assets::cycle_icon(cy.name), 30.0);
                                    ui.vertical(|ui| {
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        ui.label(RichText::new(format::cycle_text(cy.name)).family(theme::body_strong()));
                                        kit::pill(ui, format::cycle_text(cy.state), cycle_color(cy.state));
                                    });
                                },
                                |ui| {
                                    let on = alerts.iter().any(|a| a == cy.name);
                                    let name = format::cycle_text(cy.name);
                                    let tip = if on { trf("Stop {} alerts", &[&name]) } else { trf("Notify when {} changes", &[&name]) };
                                    if bell_toggle(ui, on).on_hover_text(tip).clicked() {
                                        toggled = Some(cy.name);
                                    }
                                    ui.with_layout(Layout::top_down(Align::Max), |ui| {
                                        ui.spacing_mut().item_spacing.y = 2.0;
                                        ui.label(RichText::new(format::until(Some(cy.ends_at))).family(theme::body_strong()));
                                        ui.label(RichText::new(trf("{} in", &[&format::cycle_text(cy.next)])).size(11.5).color(TEXT_MUTED()));
                                    });
                                },
                            );
                            ui.add_space(4.0);
                        }
                    });
                    if let Some(name) = toggled {
                        stores::update_settings(backend, |s| {
                            if s.cycle_alerts.iter().any(|a| a == name) {
                                s.cycle_alerts.retain(|a| a != name);
                            } else {
                                s.cycle_alerts.push(name.to_string());
                            }
                        });
                    }
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(tr("Notify before cycle change")).size(12.0).color(TEXT_SECONDARY()));
                        let mut minutes = lead;
                        if ui.add(egui::DragValue::new(&mut minutes).range(0..=120).suffix(tr(" min"))).changed() {
                            stores::update_settings(backend, |s| s.cycle_alert_minutes = minutes);
                        }
                    });
                });
                section(ui, tr("Void Fissures"), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (f, l) in [(FissureFilter::Normal, tr("Normal")), (FissureFilter::SteelPath, tr("Steel Path")), (FissureFilter::Storms, tr("Void Storms"))] {
                            if kit::chip(ui, self.fissures == f, l).clicked() {
                                self.fissures = f;
                            }
                        }
                        ui.separator();
                        if kit::chip(ui, self.tier.is_none(), tr("All")).clicked() {
                            self.tier = None;
                        }
                        for t in ["Lith", "Meso", "Neo", "Axi", "Requiem", "Omnia"] {
                            if kit::chip(ui, self.tier == Some(t), &crate::i18n::tr_any(t)).clicked() {
                                self.tier = Some(t);
                            }
                        }
                    });
                    if let Some(missing) = state.locked(Feature::SteelPath).filter(|_| self.fissures == FissureFilter::SteelPath) {
                        locked::cover(ui, &missing);
                        return;
                    }
                    for f in ws.fissures.iter().filter(|f| match self.fissures {
                        FissureFilter::Normal => !f.storm && !f.steel_path,
                        FissureFilter::SteelPath => !f.storm && f.steel_path,
                        FissureFilter::Storms => f.storm,
                    }) {
                        if self.tier.is_some_and(|t| t != f.tier) {
                            continue;
                        }
                        kit::split_row(
                            ui,
                            |ui| {
                                kit::icon(ui, assets::relic_icon(&f.tier), 20.0);
                                kit::pill(ui, &crate::i18n::tr_any(&f.tier), theme::era_color(&f.tier));
                                ui.label(RichText::new(crate::i18n::tr_any(&f.mission_type)).family(theme::body_strong()));
                                ui.label(RichText::new(format::node(&f.node)).color(TEXT_SECONDARY()));
                            },
                            |ui| {
                                ui.label(format::until(f.expiry));
                            },
                        );
                    }
                });

                } else {
                section(ui, tr("Invasions"), |ui| {
                    for inv in &ws.invasions {
                        ui.label(RichText::new(format::node(&inv.node)).font(FontId::new(16.0, theme::display_bold())));
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(crate::i18n::tr_any(&inv.attacker).to_uppercase()).family(theme::body_strong()).color(theme::faction_color(&inv.attacker)));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(RichText::new(crate::i18n::tr_any(&inv.defender).to_uppercase()).family(theme::body_strong()).color(theme::faction_color(&inv.defender)));
                                let rewards = match (inv.attacker_reward.is_empty(), inv.defender_reward.is_empty()) {
                                    (false, false) => format!("{}  VS  {}", format::reward(&inv.attacker_reward), format::reward(&inv.defender_reward)),
                                    (true, false) => format!("VS  {}", format::reward(&inv.defender_reward)),
                                    (false, true) => format!("{}  VS", format::reward(&inv.attacker_reward)),
                                    (true, true) => "VS".into(),
                                };
                                ui.label(RichText::new(rewards).color(ACCENT()));
                            });
                        });
                        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 3.0), egui::Sense::hover());
                        let split = rect.left() + rect.width() * inv.progress as f32;
                        ui.painter().rect_filled(egui::Rect::from_x_y_ranges(rect.left()..=split, rect.y_range()), 1.0, theme::faction_color(&inv.attacker));
                        ui.painter().rect_filled(egui::Rect::from_x_y_ranges(split..=rect.right(), rect.y_range()), 1.0, theme::faction_color(&inv.defender));
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("{:.1}%", inv.progress * 100.0)).size(11.5).color(theme::faction_color(&inv.attacker)));
                            ui.label(RichText::new(format!("{:.1}%", (1.0 - inv.progress) * 100.0)).size(11.5).color(theme::faction_color(&inv.defender)));
                        });
                        ui.add_space(6.0);
                    }
                });
                if !ws.alerts.is_empty() {
                    section(ui, tr("Alerts"), |ui| {
                        for a in &ws.alerts {
                            alert_row(ui, state, a);
                        }
                    });
                }
                }
            });
        });
    }

    fn baro(&mut self, ui: &mut Ui, state: &AppState, backend: &Backend, ws: &WorldState) {
        let Some(baro) = &ws.void_trader else {
            kit::empty(ui, tr("No Baro data"), tr("The world state lists no Void Trader."));
            return;
        };
        let active = baro.is_active(Utc::now());
        ui.label(RichText::new(tr("Baro planner")).font(FontId::new(22.0, theme::display())));
        ui.label(RichText::new(if active {
            trf("Baro is at {} and leaves in {}.", &[&format::node(&baro.location), &format::until(baro.expiry)])
        } else {
            trf("Baro is away. Arrives at {} in {}.", &[&format::node(&baro.location), &format::until(baro.activation)])
        })
        .color(TEXT_SECONDARY()));
        ui.add_space(8.0);
        if let Some(inv) = &state.inventory {
            kit::card(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.columns(2, |cols| {
                    kit::raised(&mut cols[0], |ui| {
                        ui.set_width(ui.available_width());
                        kit::caption(ui, tr("Ducats"));
                        ui.label(RichText::new(format::int(inv.currencies.ducats)).size(22.0));
                    });
                    kit::raised(&mut cols[1], |ui| {
                        ui.set_width(ui.available_width());
                        kit::caption(ui, tr("Credits"));
                        ui.label(RichText::new(format::int(inv.currencies.credits)).size(22.0));
                    });
                });
            });
            ui.add_space(8.0);
        }
        if !active {
            kit::empty(ui, tr("Inventory appears when Baro arrives"), tr("His stock is only listed while he is at a relay."));
            return;
        }
        ui.horizontal(|ui| {
            kit::search(ui, &mut self.baro_search, tr("Search..."), 240.0);
            ui.checkbox(&mut self.baro_unowned, tr("Unowned only"));
        });
        let counts = state.inventory.as_ref().map(|i| i.count_map()).unwrap_or_default();
        let q = self.baro_search.trim().to_lowercase();
        let items: Vec<_> = baro
            .inventory
            .iter()
            .filter(|i| q.is_empty() || i.name.to_lowercase().contains(&q) || crate::i18n::tr_any(&i.name).to_lowercase().contains(&q))
            .filter(|i| !self.baro_unowned || counts.get(i.unique_name.as_str()).copied().unwrap_or(0) == 0)
            .collect();
        state.request_prices_for(backend, items.iter().map(|i| i.unique_name.clone()));
        let db = state.db.clone();
        TableBuilder::new(ui)
            .striped(true)
            .column(Column::exact(52.0))
            .column(Column::remainder().at_least(220.0))
            .column(Column::exact(90.0))
            .column(Column::exact(110.0))
            .column(Column::exact(90.0))
            .header(26.0, |mut h| {
                for t in ["", tr("Item"), tr("Ducats"), tr("Credits"), tr("Market")] {
                    h.col(|ui| {
                        kit::caption(ui, t);
                    });
                }
            })
            .body(|body| {
                body.rows(52.0, items.len(), |mut row| {
                    let it = items[row.index()];
                    let owned = counts.get(it.unique_name.as_str()).copied().unwrap_or(0);
                    row.col(|ui| {
                        kit::remote_image(ui, db.as_ref().and_then(|d| d.image_url(&it.unique_name)).as_deref(), vec2(44.0, 44.0));
                    });
                    row.col(|ui| {
                        ui.vertical(|ui| {
                            ui.label(crate::i18n::tr_any(&it.name));
                            if owned > 0 {
                                ui.label(RichText::new(tr("Owned")).size(11.5).color(POSITIVE()));
                            }
                        });
                    });
                    row.col(|ui| {
                        ui.label(it.ducats.map(|d| d.to_string()).unwrap_or_default());
                    });
                    row.col(|ui| {
                        ui.label(it.credits.map(format::int).unwrap_or_default());
                    });
                    row.col(|ui| {
                        if let Some(p) = state.price_of_unique(&it.unique_name) {
                            kit::plat(ui, Some(p), 13.0);
                        }
                    });
                });
            });
    }
}

/// Collapsible titled block (original: `CollapsibleSection.svelte`).
/// One alert: reward icon, mission, and what it pays.
fn alert_row(ui: &mut Ui, state: &AppState, a: &Alert) {
    egui::Frame::new().fill(BG_WELL()).corner_radius(RADIUS_MD()).inner_margin(Margin::same(8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let image = a.reward_item.as_deref().and_then(|u| state.db.as_ref()?.image_url(u));
            kit::remote_image(ui, image.as_deref(), vec2(40.0, 40.0));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                kit::split_row(
                    ui,
                    |ui| {
                        ui.label(RichText::new(crate::i18n::tr_any(&a.mission_type)).family(theme::body_strong()));
                        ui.label(RichText::new(format::node(&a.node)).color(TEXT_SECONDARY()));
                    },
                    |ui| {
                        kit::pill(ui, &format::until(a.expiry), TEXT_SECONDARY());
                    },
                );
                kit::split_row(
                    ui,
                    |ui| {
                        if !a.reward.items.is_empty() {
                            ui.label(RichText::new(format::reward_items(&a.reward.items)).family(theme::body_strong()).color(ACCENT()));
                        }
                    },
                    |ui| {
                        if a.reward.credits > 0 {
                            ui.label(RichText::new(format::int(a.reward.credits)).size(12.0).color(TEXT_SECONDARY()));
                            kit::icon(ui, assets::CREDITS, 14.0);
                        }
                        let levels = trf("{} · Lv {}–{}", &[&crate::i18n::tr_any(&a.faction), &a.min_level, &a.max_level]);
                        ui.label(RichText::new(levels).size(12.0).color(TEXT_MUTED()));
                    },
                );
            });
        });
    });
    ui.add_space(4.0);
}

fn section(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    egui::CollapsingHeader::new(RichText::new(title).font(FontId::new(16.0, theme::display_bold())))
        .default_open(true)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
    ui.add_space(8.0);
}

fn cycle_color(state: &str) -> egui::Color32 {
    use egui::Color32 as C;
    match state {
        "Day" | "Fass" => WARNING(),
        "Warm" => C::from_rgb(0xf9, 0x73, 0x16),
        "Night" | "Cold" | "Vome" => INFO(),
        // Duviri moods (original: `--world-state-*-text`).
        "Anger" => C::from_rgb(0xef, 0x44, 0x44),
        "Joy" => C::from_rgb(0xfb, 0xbf, 0x24),
        "Envy" => C::from_rgb(0x22, 0xc5, 0x5e),
        "Sorrow" => C::from_rgb(0x60, 0xa5, 0xfa),
        "Fear" => C::from_rgb(0xa7, 0x8b, 0xfa),
        _ => TEXT_SECONDARY(),
    }
}

/// Cycle alert toggle: a filled amber bell when on, a faint outline when off
/// (original: the bell in `CycleRow.svelte`).
fn bell_toggle(ui: &mut Ui, on: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(20.0, 20.0), egui::Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    let color = if on {
        WARNING()
    } else if resp.hovered() {
        TEXT_SECONDARY()
    } else {
        alpha(TEXT_MUTED(), 0.55)
    };
    let (fill, border) = if on { (alpha(WARNING(), 0.10), alpha(WARNING(), 0.4)) } else { (egui::Color32::TRANSPARENT, alpha(BORDER(), 0.6)) };
    p.rect(rect, RADIUS_MD(), fill, egui::Stroke::new(1.0, border), egui::StrokeKind::Inside);
    // Bell: a dome over straight sides, a rim, and the clapper below.
    let c = rect.center() + vec2(0.0, -1.0);
    let mut body: Vec<egui::Pos2> = (0..=10)
        .map(|i| {
            let a = std::f32::consts::PI * (1.0 + i as f32 / 10.0);
            c + vec2(3.6 * a.cos(), -1.0 + 3.6 * a.sin())
        })
        .collect();
    body.extend([c + vec2(3.6, 2.6), c + vec2(5.0, 3.6), c + vec2(-5.0, 3.6), c + vec2(-3.6, 2.6)]);
    if on {
        p.add(egui::Shape::convex_polygon(body, color, egui::Stroke::NONE));
        p.circle_filled(c + vec2(0.0, 5.2), 1.4, color);
    } else {
        p.add(egui::Shape::closed_line(body, egui::Stroke::new(1.1, color)));
        p.circle_stroke(c + vec2(0.0, 5.2), 1.3, egui::Stroke::new(1.1, color));
    }
    resp
}
