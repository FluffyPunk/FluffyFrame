//! A saved arbitration's report, laid out after arbi.guide's analyzer
//! (<https://arbi.guide/analyzer/>; no original): the run's numbers against the
//! player's own average on the node, the Vitus it should have given, how the
//! drones came, how crowded the map was, what spawned and how each rotation went.

use chrono::{DateTime, Utc};
use egui::{Align, Color32, CornerRadius, FontId, Layout, RichText, Sense, Stroke, Ui, vec2};
use fluffyframe_core::services::arbi_run::{ArbiRecord, CADENCE_EDGES, LUCK_LEVELS, words};
use fluffyframe_core::services::item_database::ItemDb;

use crate::arbi_overlay::run_name;
use crate::components::{format, ui as kit};
use crate::i18n::{tr, tr_any, trf, trn};
use crate::ipc::{Backend, LogCmd};
use crate::theme::{self, *};

/// The Actual Vitus being typed, for the run it belongs to.
#[derive(Default)]
pub struct VitusEntry {
    run: Option<DateTime<Utc>>,
    /// The saved value the text was taken from, so one filled in from the inventory shows.
    saved: Option<u32>,
    text: String,
    editing: bool,
}

/// Below this width the report's two columns stack.
const TWO_COLUMNS: f32 = 980.0;

pub fn ui(ui: &mut Ui, run: &ArbiRecord, all: &[ArbiRecord], db: Option<&ItemDb>, entry: &mut VitusEntry, backend: &Backend) {
    let changed = entry.saved != run.actual_vitus && !entry.editing;
    if entry.run != Some(run.ended_at) || changed {
        let text = run.actual_vitus.map(|v| v.to_string()).unwrap_or_default();
        *entry = VitusEntry { run: Some(run.ended_at), saved: run.actual_vitus, text, editing: false };
    }
    let region = db.and_then(|db| db.regions.get(&run.node));
    let mission_type = region.map_or("", |r| r.mission_type.as_str());
    let avg = Averages::of(all, run);
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        header(ui, run, db);
        ui.add_space(12.0);
        let width = ui.available_width();
        if width >= TWO_COLUMNS {
            let left = (width * 0.36).max(380.0);
            let gap = 12.0;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.allocate_ui_with_layout(vec2(left, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(left);
                    left_column(ui, run, &avg, entry, backend);
                });
                ui.allocate_ui_with_layout(vec2(width - left - gap, 0.0), Layout::top_down(Align::Min), |ui| {
                    ui.set_width(width - left - gap);
                    right_column(ui, run, mission_type);
                });
            });
        } else {
            left_column(ui, run, &avg, entry, backend);
            right_column(ui, run, mission_type);
        }
    });
}

fn left_column(ui: &mut Ui, run: &ArbiRecord, avg: &Averages, entry: &mut VitusEntry, backend: &Backend) {
    kpis(ui, run, avg);
    ui.add_space(10.0);
    vitus(ui, run, entry, backend);
    ui.add_space(10.0);
    cadence(ui, run);
}

fn right_column(ui: &mut Ui, run: &ArbiRecord, mission_type: &str) {
    correlation(ui, run);
    ui.add_space(10.0);
    ui.columns(2, |cols| {
        saturation(&mut cols[0], run, mission_type);
        composition(&mut cols[1], run);
        cols[1].add_space(10.0);
        clear_map(&mut cols[1], run);
    });
}

/// The node, its mission, planet, faction and tileset, and when the run ended.
fn header(ui: &mut Ui, run: &ArbiRecord, db: Option<&ItemDb>) {
    let region = db.and_then(|db| db.regions.get(&run.node));
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            let title = region.map_or_else(|| run_name(run.name.as_deref(), &run.node, db), |r| tr_any(&r.name));
            ui.label(RichText::new(title).font(FontId::new(30.0, theme::display_bold())).color(TEXT()));
            ui.horizontal_wrapped(|ui| {
                if let Some(r) = region {
                    kit::pill(ui, &crate::i18n::tr_any(&r.mission_type).to_uppercase(), ACCENT());
                    for tag in [crate::i18n::tr_any(&r.system), crate::i18n::tr_any(&r.faction)] {
                        kit::pill(ui, &tag.to_uppercase(), TEXT_SECONDARY());
                    }
                }
                if let Some(tileset) = &run.tileset {
                    kit::pill(ui, &words(tileset).to_uppercase(), TEXT_SECONDARY());
                }
            });
            ui.horizontal(|ui| {
                let n = run.rotations.len() as u64;
                ui.label(RichText::new(trn("{} rotation", "{} rotations", n, &[&n])).color(TEXT_SECONDARY()));
                super::runs::outcome(ui, run.completed);
            });
        });
        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
            // Clear of the scroll bar.
            ui.add_space(14.0);
            ui.label(RichText::new(format::local_datetime(run.ended_at)).size(13.0).color(TEXT_MUTED()));
        });
    });
}

/// The player's own average over completed runs on the same node.
struct Averages {
    enemies: Option<f64>,
    drones: Option<f64>,
    per_minute: Option<f64>,
    total: Option<f64>,
    per_drone: Option<f64>,
    despawned: Option<f64>,
}

impl Averages {
    fn of(all: &[ArbiRecord], run: &ArbiRecord) -> Self {
        let others: Vec<&ArbiRecord> =
            all.iter().filter(|r| r.node == run.node && r.ended_at != run.ended_at && r.completed && r.enemies.is_some() && !r.drones.is_empty()).collect();
        let mean = |f: &dyn Fn(&ArbiRecord) -> Option<f64>| {
            let v: Vec<f64> = others.iter().filter_map(|r| f(r)).collect();
            (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
        };
        Self {
            enemies: mean(&|r| r.enemies.map(f64::from)),
            drones: mean(&|r| Some(r.drones.len() as f64)),
            per_minute: mean(&|r| r.enemies_per_minute()),
            total: mean(&|r| Some(r.total_secs())),
            per_drone: mean(&|r| r.enemies_per_drone()),
            despawned: mean(&|r| Some(r.despawned as f64)),
        }
    }
}

/// How a number compares with the average: its text, and whether that's better.
fn versus(value: Option<f64>, avg: Option<f64>, higher_is_better: bool, show: impl Fn(f64) -> String) -> Option<(String, bool)> {
    let delta = value? - avg?;
    let sign = if delta >= 0.0 { "+" } else { "−" };
    Some((trf("{0}{1} vs your avg", &[&sign, &show(delta.abs())]), (delta >= 0.0) == higher_is_better))
}

fn kpis(ui: &mut Ui, run: &ArbiRecord, avg: &Averages) {
    let int = |n: f64| format!("{n:.0}");
    let one = |n: f64| format!("{n:.1}");
    let enemies = run.enemies.map(f64::from);
    let drones = Some(run.drones.len() as f64);
    let per_minute = run.enemies_per_minute();
    let total = Some(run.total_secs());
    let per_drone = run.enemies_per_drone();
    let despawned = Some(run.despawned as f64);
    let cards = [
        (tr("Total enemies"), enemies.map_or("—".into(), int), versus(enemies, avg.enemies, true, int)),
        (tr("Drones"), run.drones.len().to_string(), versus(drones, avg.drones, true, one)),
        (tr("Enemies / min"), per_minute.map_or("—".into(), one), versus(per_minute, avg.per_minute, true, one)),
        (tr("Total duration"), format::clock(run.total_secs()), versus(total, avg.total, false, format::clock)),
        (tr("Enemies / drone"), per_drone.map_or("—".into(), |n| format!("{n:.2}")), versus(per_drone, avg.per_drone, false, |n| format!("{n:.2}"))),
        (tr("Despawned"), run.despawned.to_string(), versus(despawned, avg.despawned, false, one)),
    ];
    for row in cards.chunks(3) {
        ui.columns(3, |cols| {
            for (ui, (label, value, delta)) in cols.iter_mut().zip(row) {
                kit::card(ui, |ui| {
                    ui.set_width(ui.available_width());
                    kit::caption(ui, label);
                    ui.label(RichText::new(value).font(FontId::new(24.0, theme::display_bold())).color(TEXT()));
                    match delta {
                        Some((text, good)) => ui.label(RichText::new(text).size(11.5).color(if *good { POSITIVE() } else { NEGATIVE() })),
                        None => ui.label(RichText::new(" ").size(11.5)),
                    };
                });
            }
        });
        ui.add_space(6.0);
    }
}

/// Luck levels' names, worst first (as [`LUCK_LEVELS`]).
fn luck_name(level: usize) -> &'static str {
    [tr("Worst case"), tr("Unlucky"), tr("Below average"), tr("Average"), tr("Above average"), tr("High roll"), tr("God roll")][level]
}

fn vitus(ui: &mut Ui, run: &ArbiRecord, entry: &mut VitusEntry, backend: &Backend) {
    kit::card(ui, |ui| {
        ui.set_width(ui.available_width());
        kit::card_title(ui, tr("Expected Vitus"));
        ui.label(
            RichText::new(tr("With a Resource Drop Chance Booster, a Resource blessing from the start and Resourceful Retriever's 18 %."))
                .size(12.0)
                .color(TEXT_MUTED()),
        );
        if run.drop_bonus() > 0.0 {
            let bonus = format!("{:.0}", run.drop_bonus() * 100.0);
            ui.label(RichText::new(trf("A Dark Sector: drones drop Vitus {} % more often.", &[&bonus])).size(12.0).color(TEXT_MUTED()));
        }
        let Some(v) = run.vitus() else {
            ui.add_space(6.0);
            ui.label(RichText::new(tr("Only the host's log has drones: there's nothing to estimate from.")).color(TEXT_MUTED()));
            return;
        };
        ui.add_space(6.0);
        let actual = run.actual_vitus;
        let luck = actual.map_or(3, |a| v.luck(a));
        kit::raised(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(tr("Actual Vitus")).family(theme::body_strong()).color(TEXT()));
                    ui.label(RichText::new(trf("expected {}", &[&format!("{:.0}", v.mean)])).size(12.0).color(TEXT_MUTED()));
                });
                let edit = ui.add(egui::TextEdit::singleline(&mut entry.text).desired_width(56.0).hint_text("—"));
                entry.text.retain(|c| c.is_ascii_digit());
                entry.editing = edit.has_focus();
                if edit.lost_focus() {
                    let value = entry.text.parse().ok();
                    // Ahead of the save coming back, so the old value doesn't flash in.
                    entry.saved = value;
                    if value != actual {
                        backend.log(LogCmd::SetActualVitus { ended_at: run.ended_at, vitus: value });
                    }
                }
                let minutes = run.active_secs() / 60.0;
                if let Some(a) = actual.filter(|_| minutes > 0.0) {
                    ui.label(RichText::new(trf("{} VE/min", &[&format!("{:.2}", a as f64 / minutes)])).family(theme::body_strong()));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if actual.is_some() {
                        ui.label(RichText::new(luck_name(luck)).size(16.0).family(theme::body_strong()).color(luck_color(luck)));
                    }
                });
            });
        });
        ui.add_space(6.0);
        egui::Grid::new(("vitus-levels", run.ended_at)).num_columns(3).spacing([24.0, 6.0]).min_col_width(70.0).show(ui, |ui| {
            for h in [tr("Chance"), tr("Total"), tr("Luck")] {
                kit::caption(ui, h);
            }
            ui.end_row();
            for (i, (_, chance)) in LUCK_LEVELS.iter().enumerate().rev() {
                let color = if i == luck { luck_color(i) } else { TEXT_SECONDARY() };
                ui.label(RichText::new(*chance).color(color));
                ui.label(RichText::new(v.at(i).to_string()).family(theme::body_strong()).color(color));
                ui.label(RichText::new(luck_name(i)).color(color));
                ui.end_row();
            }
        });
    });
}

fn luck_color(level: usize) -> Color32 {
    match level {
        0 | 1 => NEGATIVE(),
        2 => WARNING(),
        3 => TEXT(),
        _ => POSITIVE(),
    }
}

/// A labelled bar with its share.
fn bar_row(ui: &mut Ui, label: &str, share: f64, color: Color32) {
    ui.horizontal(|ui| {
        ui.add_sized([64.0, 18.0], egui::Label::new(RichText::new(label).size(12.5).color(TEXT_SECONDARY())));
        let width = (ui.available_width() - 64.0).max(40.0);
        let (rect, _) = ui.allocate_exact_size(vec2(width, 10.0), Sense::hover());
        let r = CornerRadius::same(3);
        ui.painter().rect_filled(rect, r, BG_HOVER());
        let mut fill = rect;
        fill.set_width(rect.width() * share.clamp(0.0, 1.0) as f32);
        if fill.width() > 0.5 {
            ui.painter().rect_filled(fill, r, color);
        }
        ui.label(RichText::new(format!("{:.1}%", share * 100.0)).size(12.5).family(theme::body_strong()));
    });
}

/// A number under a caption, in a footer.
fn footer_stat(ui: &mut Ui, label: &str, value: String, color: Color32) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.label(RichText::new(label).size(12.0).color(TEXT_MUTED()));
        ui.label(RichText::new(value).font(FontId::new(22.0, theme::display_bold())).color(color));
    });
}

fn cadence(ui: &mut Ui, run: &ArbiRecord) {
    kit::card(ui, |ui| {
        ui.set_width(ui.available_width());
        kit::card_title(ui, tr("Drone cadence"));
        ui.label(RichText::new(tr("Share of the wait spent waiting this long for the next drone.")).size(12.0).color(TEXT_MUTED()));
        ui.add_space(6.0);
        let c = run.cadence();
        let mut lower = 0.0;
        for (i, share) in c.shares.iter().enumerate() {
            let (label, color) = match CADENCE_EDGES.get(i) {
                Some(&edge) => {
                    let label = format!("{lower}-{edge}s");
                    lower = edge;
                    (label, if edge <= 3.0 { POSITIVE() } else { WARNING() })
                }
                None => (format!("{lower}s+"), NEGATIVE()),
            };
            bar_row(ui, &label, *share, color);
        }
        ui.add_space(6.0);
        kit::raised(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                footer_stat(ui, tr("Drone interval"), run.mean_interval().map_or("—".into(), |s| format!("{s:.2}s")), TEXT());
                ui.add_space(24.0);
                footer_stat(ui, tr("Dry ≥12s"), format!("{:.1}%", c.dry * 100.0), TEXT_SECONDARY());
                ui.add_space(24.0);
                footer_stat(ui, tr("Peak / 10s"), c.peak_10s.to_string(), TEXT_SECONDARY());
            });
        });
    });
}

fn saturation(ui: &mut Ui, run: &ArbiRecord, mission_type: &str) {
    kit::card(ui, |ui| {
        ui.set_width(ui.available_width());
        kit::card_title(ui, tr("Enemy saturation"));
        ui.label(RichText::new(tr("Share of the fight at each enemy count.")).size(12.0).color(TEXT_MUTED()));
        ui.add_space(6.0);
        let sat = run.saturation(mission_type);
        if !sat.known {
            ui.label(RichText::new(tr("Not recorded for this run.")).color(TEXT_MUTED()));
            return;
        }
        let n = sat.rows.len().max(1) as f32;
        for (i, (label, share)) in sat.rows.iter().enumerate() {
            bar_row(ui, label, *share, POSITIVE().lerp_to_gamma(ACCENT(), i as f32 / n));
        }
        ui.add_space(6.0);
        kit::raised(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let above = trf("Time at {}+ enemies", &[&sat.threshold]);
                footer_stat(ui, &above, format!("{:.1}%", sat.above * 100.0), POSITIVE());
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    footer_stat(ui, tr("Telemetry coverage"), format!("{:.1}%", sat.coverage * 100.0), TEXT_SECONDARY());
                });
            });
        });
    });
}

fn composition(ui: &mut Ui, run: &ArbiRecord) {
    kit::card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            kit::card_title(ui, tr("Enemy composition"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(run.despawned.to_string()).family(theme::body_strong()).color(POSITIVE()));
                ui.label(RichText::new(tr("20 s drone despawns:")).size(12.5).color(TEXT_MUTED()));
            });
        });
        ui.label(RichText::new(tr("Spawns by unit.")).size(12.0).color(TEXT_MUTED()));
        ui.add_space(6.0);
        if run.composition.is_empty() {
            ui.label(RichText::new(tr("Not recorded for this run.")).color(TEXT_MUTED()));
            return;
        }
        let n = run.composition.len();
        egui::Grid::new(("composition", run.ended_at)).num_columns(4).spacing([10.0, 4.0]).show(ui, |ui| {
            for (i, pair) in run.composition.chunks(2).enumerate() {
                for (j, (agent, count)) in pair.iter().enumerate() {
                    let rank = (2 * i + j) as f32 / n as f32;
                    ui.label(RichText::new(format!("● {}", words(agent))).color(POSITIVE().lerp_to_gamma(NEGATIVE(), rank)));
                    ui.label(RichText::new(count.to_string()).family(theme::body_strong()));
                }
                ui.end_row();
            }
        });
    });
}

/// Each rotation as a tile: its colour how long it took (fastest green,
/// slowest red), its number the drones in it.
fn clear_map(ui: &mut Ui, run: &ArbiRecord) {
    kit::card(ui, |ui| {
        ui.set_width(ui.available_width());
        kit::card_title(ui, tr("Rotation clear map"));
        ui.label(RichText::new(tr("Colour is the rotation's time, the number its drones.")).size(12.0).color(TEXT_MUTED()));
        ui.add_space(6.0);
        let phases = run.rotation_phases();
        if phases.is_empty() {
            ui.label(RichText::new(tr("No rotation finished.")).color(TEXT_MUTED()));
            return;
        }
        let drones = run.drones_per_rotation();
        let (fast, slow) = phases.iter().fold((f64::MAX, 0.0f64), |(lo, hi), p| (lo.min(p.2), hi.max(p.2)));
        ui.horizontal_wrapped(|ui| {
            for (i, phase) in phases.iter().enumerate() {
                let t = if slow > fast { ((phase.2 - fast) / (slow - fast)) as f32 } else { 0.0 };
                let color = POSITIVE().lerp_to_gamma(NEGATIVE(), t);
                let (rect, resp) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
                ui.painter().rect_filled(rect, CornerRadius::same(4), color);
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    drones.get(i).copied().unwrap_or(0).to_string(),
                    FontId::new(15.0, theme::body_strong()),
                    Color32::BLACK,
                );
                resp.on_hover_text(trf("Rotation {0}: {1}", &[&(i + 1), &format::clock(phase.2)]));
            }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(trf("● fastest {}", &[&format::clock(fast)])).size(12.5).color(POSITIVE()));
            ui.label(RichText::new(trf("● slowest {}", &[&format::clock(slow)])).size(12.5).color(NEGATIVE()));
        });
    });
}

/// Each rotation's drones, spawns and time as their distance from the run's
/// own average, in standard deviations.
fn correlation(ui: &mut Ui, run: &ArbiRecord) {
    kit::card(ui, |ui| {
        ui.set_width(ui.available_width());
        kit::card_title(ui, tr("Rotation correlation"));
        ui.label(RichText::new(tr("Each line is how far a rotation is from the run's own average.")).size(12.0).color(TEXT_MUTED()));
        ui.add_space(6.0);
        let phases = run.rotation_phases();
        if phases.is_empty() {
            ui.label(RichText::new(tr("No rotation finished.")).color(TEXT_MUTED()));
            return;
        }
        let drones: Vec<f64> = run.drones_per_rotation().iter().map(|&n| n as f64).collect();
        let spawns: Vec<f64> = run.enemies_per_rotation.iter().map(|&n| n as f64).collect();
        let times: Vec<f64> = phases.iter().map(|p| p.2).collect();
        let series = [
            (tr("Drones"), drones, POSITIVE(), None),
            (tr("Spawns"), spawns, NEGATIVE(), None),
            (tr("Time"), times, INFO(), Some(())),
        ];

        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 220.0), Sense::hover());
        let painter = ui.painter_at(rect);
        let plot = rect.shrink2(vec2(36.0, 14.0)).translate(vec2(14.0, -4.0));
        let y = |z: f64| plot.center().y - (z.clamp(-3.0, 3.0) as f32) * plot.height() / 6.0;
        for z in -3..=3 {
            let yy = y(z as f64);
            let stroke = if z == 0 { Stroke::new(1.0, BORDER_STRONG()) } else { Stroke::new(1.0, BORDER_SUBTLE()) };
            painter.line_segment([egui::pos2(plot.left(), yy), egui::pos2(plot.right(), yy)], stroke);
            let label = if z > 0 { format!("+{z}σ") } else { format!("{z}σ") };
            painter.text(egui::pos2(rect.left() + 2.0, yy), egui::Align2::LEFT_CENTER, label, FontId::proportional(10.5), TEXT_MUTED());
        }
        let n = phases.len();
        let x = |i: usize| if n == 1 { plot.center().x } else { plot.left() + plot.width() * i as f32 / (n - 1) as f32 };
        for i in 0..n {
            painter.text(egui::pos2(x(i), plot.bottom() + 10.0), egui::Align2::CENTER_CENTER, format!("R{}", i + 1), FontId::proportional(10.5), TEXT_MUTED());
        }
        // Each series' distance from its mean, in standard deviations.
        let scores: Vec<Vec<f64>> = series
            .iter()
            .map(|(_, values, _, _)| {
                let mean = values.iter().sum::<f64>() / values.len().max(1) as f64;
                let sd = (values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / values.len().max(1) as f64).sqrt();
                values.iter().map(|v| if sd > 0.0 { (v - mean) / sd } else { 0.0 }).collect()
            })
            .collect();
        // The rotation nearest the pointer.
        let hovered = response.hover_pos().filter(|p| plot.expand2(vec2(12.0, 0.0)).x_range().contains(p.x)).map(|p| {
            (0..n).min_by(|&a, &b| (x(a) - p.x).abs().total_cmp(&(x(b) - p.x).abs())).unwrap_or(0)
        });
        if let Some(i) = hovered {
            painter.line_segment([egui::pos2(x(i), plot.top()), egui::pos2(x(i), plot.bottom())], Stroke::new(1.0, TEXT_MUTED()));
        }
        for ((_, _, color, _), z) in series.iter().zip(&scores) {
            let points: Vec<egui::Pos2> = z.iter().enumerate().map(|(i, &z)| egui::pos2(x(i), y(z))).collect();
            painter.add(egui::Shape::line(points.clone(), Stroke::new(2.0, *color)));
            for (i, p) in points.into_iter().enumerate() {
                painter.circle_filled(p, if hovered == Some(i) { 5.0 } else { 3.0 }, *color);
            }
        }
        if let Some(i) = hovered {
            let (from, to, active) = phases[i];
            response.on_hover_ui_at_pointer(|ui| {
                ui.label(RichText::new(trf("Rotation {}", &[&(i + 1)])).family(theme::body_strong()).color(TEXT()));
                ui.label(RichText::new(format!("{} – {}", format::clock(from), format::clock(to))).size(12.0).color(TEXT_MUTED()));
                ui.add_space(4.0);
                egui::Grid::new("rotation-tip").num_columns(4).spacing([10.0, 3.0]).show(ui, |ui| {
                    for ((name, values, color, time), z) in series.iter().zip(&scores) {
                        let value = if time.is_some() { format::clock(values[i]) } else { format!("{:.0}", values[i]) };
                        ui.label(RichText::new("■").color(*color));
                        ui.label(RichText::new(*name).color(TEXT_SECONDARY()));
                        ui.label(RichText::new(value).family(theme::body_strong()).color(TEXT()));
                        ui.label(RichText::new(format!("{:+.1}σ", z[i])).size(12.0).color(TEXT_MUTED()));
                        ui.end_row();
                    }
                });
                let minutes = active / 60.0;
                if minutes > 0.0 {
                    ui.add_space(4.0);
                    let drones = series[0].1[i];
                    let line = trf("{0} drones/min · {1} enemies/min", &[&format!("{:.1}", drones / minutes), &format!("{:.1}", series[1].1[i] / minutes)]);
                    ui.label(RichText::new(line).size(12.0).color(TEXT_MUTED()));
                }
            });
        }
        ui.horizontal_wrapped(|ui| {
            for (name, values, color, time) in &series {
                let mean = values.iter().sum::<f64>() / values.len().max(1) as f64;
                let avg = if time.is_some() { format::clock(mean) } else { format!("{mean:.1}") };
                ui.label(RichText::new("■").color(*color));
                ui.label(RichText::new(*name).color(TEXT()));
                ui.label(RichText::new(trf("avg {}", &[&avg])).size(12.0).color(TEXT_MUTED()));
                ui.add_space(14.0);
            }
        });
    });
}
