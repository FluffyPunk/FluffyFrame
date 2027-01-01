//! Bounties tab of World: each faction's current board on the left, the selected
//! bounty's drop table on the right.

use std::borrow::Cow;

use chrono::{DateTime, Utc};

use egui::{FontId, Margin, RichText, Ui, vec2};
use fluffyframe_core::config::game_tables::{FORNAX_LEVELS, fornax_mission};
use fluffyframe_core::services::deepmines;
use fluffyframe_core::services::drop_data::{BountyReward, BountyTable, DropIndex, bounty_source};
use fluffyframe_core::services::item_database::ItemDb;
use fluffyframe_core::services::unlocks::Feature;
use fluffyframe_core::services::world_state::WorldState;

use crate::assets;
use crate::components::{format, locked, ui as kit};
use crate::ipc::{Backend, DataCmd};
use crate::stores::AppState;
use crate::theme::{self, *};
use crate::i18n::{tr, tr_any, trf};

/// The eight factions with bounties: tag, name, and where they are (covered until
/// the account unlocks it). The first three come with the world state, Nightcap's
/// from [`deepmines`], the others from the seeded bounty cycle.
const FACTIONS: [(&str, &str, Feature); 8] = [
    ("CetusSyndicate", "Ostrons", Feature::PlainsOfEidolon),
    ("SolarisSyndicate", "Solaris United", Feature::OrbVallis),
    ("EntratiSyndicate", "Entrati", Feature::CambionDrift),
    (deepmines::TAG, "Nightcap (Fortuna)", Feature::Nightcap),
    ("ZarimanSyndicate", "The Holdfasts", Feature::Zariman),
    ("EntratiLabSyndicate", "Cavia", Feature::Laboratories),
    ("HexSyndicate", "The Hex", Feature::Hollvania),
    ("TauFornaxSyndicate", "Fornax Alliance", Feature::Fornax),
];

/// Side by side from this width; stacked below it.
const SPLIT_WIDTH: f32 = 860.0;

#[derive(Default)]
pub struct BountiesView {
    /// Index into [`FACTIONS`].
    faction: usize,
    /// Selected row of that faction's board.
    row: usize,
}

/// One bounty on a board.
struct Row<'a> {
    /// Where it's offered, for a faction with several boards; heads that board's rows.
    hub: Option<&'a str>,
    title: Cow<'a, str>,
    /// Challenge name and what it asks, for seeded bounties.
    task: Option<(Cow<'a, str>, Cow<'a, str>)>,
    min_level: u32,
    max_level: u32,
    mastery_req: u32,
    /// Shown for Fornax only.
    standing: u32,
    rotation: Option<char>,
    steel_path: bool,
    /// When it changes, for the one bounty of a board that does.
    rotates: Option<DateTime<Utc>>,
    ally: Option<&'a str>,
    table: Option<&'a BountyTable>,
}

impl BountiesView {
    pub fn ui(&mut self, ui: &mut Ui, state: &mut AppState, backend: &Backend, ws: &WorldState) {
        if state.drops.is_none() && !state.drops_requested {
            state.drops_requested = true;
            backend.data(DataCmd::LoadDrops);
        }
        let stale = state.bounties.as_ref().is_none_or(|b| b.rotation != ws.bounty_seed);
        if stale && !state.bounties_requested {
            state.bounties_requested = true;
            backend.data(DataCmd::LoadBounties(ws.bounty_seed));
        }

        let (tag, _, feature) = FACTIONS[self.faction];
        let live = ws.bounties.iter().find(|b| b.tag == tag);
        let book = state.bounties.clone();
        let seeded = book.as_ref().and_then(|b| b.seeded.get(tag));
        // Deepmines bounties stay, bar the Steel Path one, which shows its own timer.
        let expiry = live.map_or(book.as_ref().and_then(|b| b.rotation?.expiry), |b| b.expiry).filter(|_| tag != deepmines::TAG);

        // Chips and pills share a line while they fit (their widths last frame say
        // whether they do); otherwise the chips wrap and the pills go below them.
        let spacing = ui.spacing().item_spacing.x;
        let (faction, row) = (&mut self.faction, &mut self.row);
        let mut chips = |ui: &mut Ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            let mut width = 0.0;
            for (i, (tag, name, _)) in FACTIONS.iter().enumerate() {
                let chip = kit::icon_chip(ui, *faction == i, assets::syndicate_logo(tag), &tr_any(name));
                width += chip.rect.width() + spacing;
                if chip.clicked() && *faction != i {
                    *faction = i;
                    *row = 0;
                }
            }
            width
        };
        let zariman = book.as_ref().and_then(|b| b.zariman_faction.as_deref()).filter(|_| tag == "ZarimanSyndicate");
        let pills = |ui: &mut Ui| {
            let mut width = 0.0;
            if expiry.is_some() {
                width += kit::pill(ui, &trf("Rotates in {}", &[&format::until(expiry)]), TEXT_SECONDARY()).rect.width() + spacing;
            }
            if let Some(f) = zariman {
                width += kit::pill(ui, &trf("vs {}", &[&f]), theme::faction_color(f)).rect.width() + spacing;
            }
            width
        };
        let header_id = ui.scope_id().with("bounty-header-width");
        let needed: f32 = ui.data(|d| d.get_temp(header_id)).unwrap_or(0.0);
        let one_line = needed <= ui.available_width();
        let (mut chips_width, mut pills_width) = (0.0, 0.0);
        if one_line {
            kit::split_row(ui, |ui| chips_width = chips(ui), |ui| pills_width = pills(ui));
        } else {
            ui.horizontal_wrapped(|ui| chips_width = chips(ui));
            if expiry.is_some() || zariman.is_some() {
                ui.add_space(4.0);
                ui.horizontal(|ui| pills_width = pills(ui));
            }
        }
        let needed = chips_width + pills_width;
        ui.data_mut(|d| d.insert_temp(header_id, needed));
        if one_line != (needed <= ui.available_width()) {
            ui.ctx().request_discard("bounty header changed layout");
        }
        ui.add_space(8.0);
        if let Some(missing) = state.locked(feature) {
            locked::cover(ui, &missing);
            return;
        }

        let drops = state.drops.clone();
        let db = state.db.clone();
        let rows = match (live, seeded) {
            (Some(b), _) => b
                .jobs
                .iter()
                .map(|j| Row {
                    hub: None,
                    title: book.as_ref().and_then(|bk| bk.job_names.get(&j.job_type)).map_or(Cow::from(j.name.as_str()), |n| n.as_str().into()),
                    task: None,
                    min_level: j.min_level,
                    max_level: j.max_level,
                    mastery_req: j.mastery_req,
                    standing: 0,
                    rotation: j.rotation,
                    steel_path: false,
                    rotates: None,
                    ally: None,
                    table: table_for(drops.as_deref(), tag, j.min_level, j.max_level, j.vault),
                })
                .collect(),
            (None, Some(list)) => seeded_rows(list, tag, drops.as_deref(), db.as_deref()),
            (None, None) if tag == deepmines::TAG => deepmines_rows(ws.bounty_seed.and_then(|s| s.expiry), drops.as_deref()),
            (None, None) => Vec::new(),
        };
        if rows.is_empty() {
            let loading = (live.is_none() && state.bounties_requested) || drops.is_none();
            if loading {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new(tr("Loading bounties…")).color(TEXT_MUTED()));
                });
            } else {
                kit::empty(ui, tr("No bounties"), tr("None are listed for this faction right now."));
            }
            return;
        }
        self.row = self.row.min(rows.len() - 1);

        // `inline`: the selected bounty's rewards open under it, for a single column.
        let list = |ui: &mut Ui, row: &mut usize, inline: bool| {
            if tag == deepmines::TAG {
                let caves = deepmines::CAVE_MUSHROOMS.map(tr_any).join(", ");
                ui.label(RichText::new(trf("Every bounty starts in the Entrance Caves, with {}.", &[&caves])).size(12.0).color(TEXT_MUTED()));
                ui.add_space(4.0);
            }
            let mut hub = None;
            for (i, r) in rows.iter().enumerate() {
                if r.hub != hub {
                    hub = r.hub;
                    kit::caption(ui, &tr_any(hub.unwrap_or_default()));
                }
                if bounty_row(ui, r, i == *row).clicked() {
                    *row = i;
                }
                if inline && i == *row {
                    drop_table(ui, r, drops.is_some());
                    ui.add_space(6.0);
                }
            }
        };
        if ui.available_width() >= SPLIT_WIDTH {
            let width = (ui.available_width() * 0.45).clamp(380.0, 600.0);
            egui::Panel::left("bounty-list")
                .resizable(false)
                .exact_size(width)
                .frame(egui::Frame::new().inner_margin(Margin { left: 0, right: 12, top: 0, bottom: 0 }))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt("bounty-list").auto_shrink(false).show(ui, |ui| list(ui, &mut self.row, false));
                });
            // The same gap after the panel's separator as the list keeps before it.
            egui::Frame::new().inner_margin(Margin { left: 12, right: 0, top: 0, bottom: 0 }).show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt("bounty-drops").auto_shrink(false).show(ui, |ui| {
                    drop_table(ui, &rows[self.row], drops.is_some());
                });
            });
        } else {
            egui::ScrollArea::vertical().id_salt("bounty-stack").auto_shrink(false).show(ui, |ui| {
                list(ui, &mut self.row, true);
            });
        }
    }
}

fn table_for<'a>(drops: Option<&'a DropIndex>, tag: &str, min: u32, max: u32, vault: bool) -> Option<&'a BountyTable> {
    drops?.bounty_for(bounty_source(tag)?, min, max, vault)
}

/// Seeded bounties pay from the faction's level brackets in board order: the
/// n-th bounty from the n-th bracket, counting each Fornax hub on its own.
fn seeded_rows<'a>(
    list: &'a [fluffyframe_core::services::bounty_cycle::SeededBounty],
    tag: &str,
    drops: Option<&'a DropIndex>,
    db: Option<&'a ItemDb>,
) -> Vec<Row<'a>> {
    list.iter()
        .enumerate()
        .map(|(i, b)| {
            let region = db.and_then(|db| db.regions.get(&b.node));
            let fornax = fornax_mission(&b.node);
            let title = match (fornax, region) {
                // Fornax nodes have no names but their missions'.
                (Some(mission), _) => Cow::from(tr_any(mission)),
                // Some node names say the mission already ("Exterminate: Scaldra").
                (_, Some(r)) if r.name.contains(':') || r.mission_type.is_empty() => tr_any(&r.name).into(),
                (_, Some(r)) => format!("{} · {}", tr_any(&r.mission_type), tr_any(&r.name)).into(),
                (_, None) => Cow::from(b.node.as_str()),
            };
            let nth = list[..i].iter().filter(|o| o.hub == b.hub).count();
            let table = drops.zip(b.hub.or_else(|| bounty_source(tag))).and_then(|(d, src)| d.bounty_tables(src).nth(nth));
            let (min, max) = if fornax.is_some() { FORNAX_LEVELS } else { region.map_or((0, 0), |r| (r.min_level, r.max_level)) };
            Row {
                hub: b.hub,
                title,
                task: Some((b.title.as_str().into(), b.task.as_str().into())),
                min_level: table.map_or(min + b.level_up, |t| t.min_level),
                max_level: table.map_or(max + b.level_up, |t| t.max_level),
                mastery_req: 0,
                standing: if fornax.is_some() { b.standing } else { 0 },
                rotation: None,
                steel_path: false,
                rotates: None,
                ally: b.ally,
                table,
            }
        })
        .collect()
}

/// The three permanent Deepmines bounties, then the rotation's Steel Path one
/// (when the rotation is known), each with its area's mushrooms.
fn deepmines_rows<'a>(expiry: Option<DateTime<Utc>>, drops: Option<&'a DropIndex>) -> Vec<Row<'a>> {
    let steel_path = expiry.map(|t| (deepmines::steel_path(t), true, Some(t)));
    deepmines::BOUNTIES
        .iter()
        .map(|b| (b, false, None))
        .chain(steel_path)
        .map(|(b, steel_path, rotates)| {
            let (min_level, max_level) = if steel_path { deepmines::STEEL_PATH_LEVELS } else { deepmines::LEVELS };
            let table = drops.and_then(|d| d.bounty_tables(deepmines::TAG).find(|t| t.label == b.name && t.min_level == min_level));
            Row {
                hub: None,
                title: Cow::from(b.name),
                task: Some((tr("Mushrooms").into(), b.mushrooms.map(tr_any).join(", ").into())),
                min_level,
                max_level,
                mastery_req: 0,
                standing: 0,
                rotation: None,
                steel_path,
                rotates,
                ally: None,
                table,
            }
        })
        .collect()
}

/// A selectable bounty: levels and title, pills on the right, then its task.
fn bounty_row(ui: &mut Ui, r: &Row, selected: bool) -> egui::Response {
    let fill = if selected { alpha(ACCENT(), 0.10) } else { BG_WELL() };
    let stroke = if selected { alpha(ACCENT(), 0.6) } else { egui::Color32::TRANSPARENT };
    let frame = egui::Frame::new()
        .fill(fill)
        .stroke(egui::Stroke::new(1.0, stroke))
        .corner_radius(RADIUS_SM())
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 2.0;
            kit::split_row(
                ui,
                |ui| {
                    let levels = trf("Lv {}–{}", &[&r.min_level, &r.max_level]);
                    ui.add_sized(vec2(64.0, 16.0), egui::Label::new(RichText::new(levels).size(12.0).color(TEXT_MUTED())));
                    ui.label(RichText::new(tr_any(&r.title)).family(theme::body_strong()));
                },
                |ui| {
                    if let Some(rot) = r.rotation {
                        kit::pill(ui, &trf("Rot {}", &[&rot]), INFO());
                    }
                    if r.steel_path {
                        kit::pill(ui, &tr("Steel Path"), WARNING());
                    }
                    if r.rotates.is_some() {
                        kit::pill(ui, &trf("Rotates in {}", &[&format::until(r.rotates)]), TEXT_SECONDARY());
                    }
                    if r.mastery_req > 0 {
                        kit::pill(ui, &trf("MR {}", &[&r.mastery_req]), TEXT_SECONDARY());
                    }
                    if r.standing > 0 {
                        kit::pill(ui, &trf("{} standing", &[&format::int(r.standing.into())]), TEXT_SECONDARY());
                    }
                    if let Some(ally) = r.ally {
                        kit::pill(ui, ally, POSITIVE());
                    }
                },
            );
            if let Some((name, task)) = &r.task {
                ui.horizontal_wrapped(|ui| {
                    ui.add_space(64.0 + ui.spacing().item_spacing.x);
                    ui.label(RichText::new(tr_any(name)).size(12.0).color(ACCENT()).family(theme::body_strong()));
                    ui.label(RichText::new(tr_any(task)).size(12.0).color(TEXT_SECONDARY()));
                });
            }
        });
    ui.add_space(3.0);
    ui.interact(frame.response.rect, ui.scope_id().with(("bounty", r.hub, r.title.as_ref(), r.min_level, r.max_level)), egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The selected bounty's rewards by stage: the job's rotation, or every rotation
/// of a fixed table.
fn drop_table(ui: &mut Ui, r: &Row, loaded: bool) {
    kit::card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(tr_any(&r.title)).font(FontId::new(16.0, theme::display_bold())));
        let Some(table) = r.table else {
            let text = if loaded { tr("No drop table for this bounty in the drop data.") } else { tr("Loading drop tables…") };
            ui.label(RichText::new(text).color(TEXT_MUTED()));
            return;
        };
        let mut rotations: Vec<&(char, Vec<BountyReward>)> = table.rotations.iter().filter(|(c, _)| r.rotation.is_none_or(|rot| *c == rot)).collect();
        // A job whose rotation the drop data lacks still shows the table it has.
        if rotations.is_empty() {
            rotations = table.rotations.iter().collect();
        }
        let rot = r.rotation.map(|rot| trf(" · Rotation {}", &[&rot])).unwrap_or_default();
        kit::caption(ui, &trf("Lv {}–{}{}", &[&table.min_level, &table.max_level, &rot]));
        // Rotations paying at the same stages (Stage 1 … Final Stage) get a table each;
        // ones with a stage of their own (Deepmines' "Rotation A" …) share one.
        let mut groups: Vec<(char, Vec<&BountyReward>)> = Vec::new();
        for (letter, rewards) in rotations {
            let clash = groups.last().is_none_or(|(_, g)| rewards.iter().any(|w| g.iter().any(|x| x.stage == w.stage)));
            if clash {
                groups.push((*letter, Vec::new()));
            }
            if let Some((_, g)) = groups.last_mut() {
                g.extend(rewards);
            }
        }
        let headed = groups.len() > 1;
        for (letter, rewards) in groups {
            ui.add_space(6.0);
            if headed {
                ui.label(RichText::new(trf("Rotation {}", &[&letter])).size(11.5).color(TEXT_MUTED()).family(theme::body_strong()));
            }
            reward_grid(ui, letter, &rewards);
        }
    });
}

/// Rewards as a table: an item per row, a stage per column, its chance in each cell.
fn reward_grid(ui: &mut Ui, salt: char, rewards: &[&BountyReward]) {
    const COL_W: f32 = 62.0;
    const ROW_H: f32 = 20.0;
    let mut stages: Vec<&str> = Vec::new();
    for w in rewards {
        if !stages.contains(&w.stage.as_str()) {
            stages.push(&w.stage);
        }
    }
    let mut items: Vec<(&BountyReward, Vec<Option<f64>>)> = Vec::new();
    for w in rewards {
        let col = stages.iter().position(|s| *s == w.stage).unwrap_or(0);
        let i = match items.iter().position(|(first, _)| first.item == w.item) {
            Some(i) => i,
            None => {
                items.push((w, vec![None; stages.len()]));
                items.len() - 1
            }
        };
        let cell = &mut items[i].1[col];
        *cell = Some(cell.unwrap_or(0.0) + w.chance);
    }
    // By the first stage an item drops in, then its chance there.
    let first = |cells: &[Option<f64>]| cells.iter().enumerate().find_map(|(i, c)| c.map(|c| (i, c))).unwrap_or((0, 0.0));
    items.sort_by(|a, b| {
        let ((ia, ca), (ib, cb)) = (first(&a.1), first(&b.1));
        ia.cmp(&ib).then(cb.total_cmp(&ca)).then_with(|| a.0.item.cmp(&b.0.item))
    });

    let width = ui.available_width();
    let item_w = (width - COL_W * stages.len() as f32).max(60.0);
    let col_rect = |row: egui::Rect, i: usize| {
        egui::Rect::from_min_size(row.min + vec2(item_w + COL_W * i as f32, 0.0), vec2(COL_W, ROW_H))
    };
    let text = |ui: &Ui, rich: RichText, max: f32| {
        egui::WidgetText::from(rich).into_galley(ui, Some(egui::TextWrapMode::Truncate), max, egui::FontSelection::Default)
    };
    let stroke = ui.visuals().widgets.noninteractive.bg_stroke;

    let (head, _) = ui.allocate_exact_size(vec2(width, ROW_H), egui::Sense::hover());
    for (i, stage) in stages.iter().enumerate() {
        let rect = col_rect(head, i);
        let galley = text(ui, RichText::new(stage_label(stage)).size(11.0).color(TEXT_MUTED()).family(theme::body_strong()), COL_W - 4.0);
        ui.painter().galley(egui::pos2(rect.right() - galley.size().x - 4.0, rect.center().y - galley.size().y / 2.0), galley, TEXT_MUTED());
        ui.interact(rect, ui.scope_id().with(("stage", salt, i)), egui::Sense::hover()).on_hover_text(*stage);
    }
    ui.painter().hline(head.x_range(), head.bottom(), stroke);

    for (n, (first, cells)) in items.iter().enumerate() {
        let (row, resp) = ui.allocate_exact_size(vec2(width, ROW_H), egui::Sense::hover());
        if n % 2 == 1 {
            ui.painter().rect_filled(row, 2.0, ui.visuals().faint_bg_color);
        }
        let painter = ui.painter();
        painter.circle_filled(row.left_center() + vec2(5.0, 0.0), 3.0, rarity_color(&first.rarity));
        let name = text(ui, RichText::new(&first.item).size(12.5), item_w - 18.0);
        let elided = name.elided;
        painter.galley(egui::pos2(row.left() + 14.0, row.center().y - name.size().y / 2.0), name, TEXT());
        if elided {
            resp.on_hover_text(&first.item);
        }
        for (i, cell) in cells.iter().enumerate() {
            let rect = col_rect(row, i);
            let (label, color) = match cell {
                Some(chance) => (format!("{chance:.2}%"), TEXT_SECONDARY()),
                None => ("–".to_string(), TEXT_MUTED()),
            };
            painter.text(rect.right_center() - vec2(4.0, 0.0), egui::Align2::RIGHT_CENTER, label, FontId::proportional(12.0), color);
        }
    }
}

/// A stage name short enough for a column: "Stage 2, Stage 3 of 4, and Stage 3 of 5"
/// becomes "Stage 2–3" and "Stage 4 of 5" "Stage 4". The full name is its tooltip.
fn stage_label(stage: &str) -> Cow<'_, str> {
    let numbers: Vec<&str> = stage.split("Stage ").skip(1).filter_map(|p| p.split(|c: char| !c.is_ascii_digit()).next()).filter(|n| !n.is_empty()).collect();
    match (numbers.first(), numbers.iter().max_by_key(|n| n.parse::<u32>().unwrap_or(0))) {
        (Some(lo), Some(hi)) if lo != hi => Cow::Owned(format!("Stage {lo}–{hi}")),
        (Some(lo), _) if stage.starts_with("Stage ") => Cow::Owned(format!("Stage {lo}")),
        _ => Cow::Borrowed(stage),
    }
}

fn rarity_color(rarity: &str) -> egui::Color32 {
    match rarity {
        "Common" => TEXT_MUTED(),
        "Uncommon" => INFO(),
        "Rare" => ACCENT(),
        _ => POSITIVE(),
    }
}

#[cfg(test)]
mod tests {
    use super::stage_label;

    #[test]
    fn stage_columns_get_short_names() {
        assert_eq!(stage_label("Stage 1"), "Stage 1");
        assert_eq!(stage_label("Stage 2, Stage 3 of 4, and Stage 3 of 5"), "Stage 2–3");
        assert_eq!(stage_label("Stage 4 of 5"), "Stage 4");
        assert_eq!(stage_label("Final Stage"), "Final Stage");
        assert_eq!(stage_label("Rotation A"), "Rotation A");
    }
}
