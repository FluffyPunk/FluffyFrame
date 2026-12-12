//! Syndicates (original: `src/views/SyndicatesView.svelte`, `src/lib/syndicates/*`).
//!
//! Clicking a card opens a window with what the syndicate sells for standing,
//! grouped by trader, beside how its standing and ranks work (see
//! `syndicate_offers`).

use egui::{FontId, Margin, RichText, Ui, vec2};
use fluffyframe_core::config::game_tables;
use fluffyframe_core::services::inventory::Affiliation;
use fluffyframe_core::services::syndicate_offers::{SyndicateInfo, SyndicateOffer, TradeIn, TradeInKind};

use super::need_inventory;
use crate::components::{format, ui as kit, widgets};
use crate::ipc::{Backend, DataCmd};
use crate::stores::AppState;
use crate::theme::{self, *};
use crate::i18n::{tr, tr_any, trf};

const ALIGNED: &[&str] = &[
    "ArbitersSyndicate",
    "CephalonSudaSyndicate",
    "NewLokaSyndicate",
    "PerrinSyndicate",
    "RedVeilSyndicate",
    "SteelMeridianSyndicate",
];
/// Leftovers of past events: not shown.
const INACTIVE: &[&str] = &["EventSyndicate"];

/// Open-world syndicates and their sub-syndicates, in the order the tab shows
/// them: Plains, Fortuna, Deimos, Zariman, Höllvania, Fornax, Perita.
const OPEN_WORLDS: &[&str] = &[
    "CetusSyndicate",
    "QuillsSyndicate",
    "KahlSyndicate",
    "SolarisSyndicate",
    "VoxSyndicate",
    "VentKidsSyndicate",
    "NightcapJournalSyndicate",
    "EntratiSyndicate",
    "NecraloidSyndicate",
    "EntratiLabSyndicate",
    "ZarimanSyndicate",
    "HexSyndicate",
    "TauFornaxSyndicate",
    "HighMoonSyndicate",
];

/// Standing span of each rank (index = rank). Standing is cumulative: rank 5
/// spans 240,000 → 372,000.
const RANK_SPAN: [i64; 6] = [5_000, 22_000, 44_000, 70_000, 99_000, 132_000];
/// Upper bounds of the negative ranks: rank -1 ends at -5,000, rank -2 at -27,000.
const NEG_FLOOR: [i64; 3] = [-5_000, -27_000, -71_000];

/// Cumulative standing at which `rank` (>= 1) starts.
fn rank_start(rank: i64) -> i64 {
    RANK_SPAN[..rank.clamp(0, 6) as usize].iter().sum()
}

/// (bar fraction, note) for a syndicate's rank and cumulative standing.
fn progress(title: i64, standing: i64, top: i64) -> (f32, String) {
    if title >= 1 {
        let start = rank_start(title);
        let span = RANK_SPAN[(title as usize).min(5)];
        let frac = (standing - start) as f32 / span as f32;
        if title >= top {
            (frac, tr("Highest rank reached").into())
        } else {
            let need = (rank_start(title + 1) - standing).max(0) as u64;
            (frac, trf("{} standing to rank {}", &[&format::compact(need), &(title + 1)]))
        }
    } else if title == 0 {
        let frac = (standing + 5_000) as f32 / 10_000.0;
        (frac, trf("{} standing to rank {}", &[&format::compact((5_000 - standing).max(0) as u64), &1]))
    } else {
        // Negative ranks: the bar fills toward the next rank up.
        let idx = (-title) as usize; // 1 or 2
        let upper = NEG_FLOOR[idx - 1];
        let lower = NEG_FLOOR[idx.min(2)];
        let frac = if lower == upper { 0.0 } else { (standing - lower) as f32 / (upper - lower) as f32 };
        (frac, trf("{} standing to rank {}", &[&format::compact((upper - standing).max(0) as u64), &(title + 1)]))
    }
}

/// What the game shows as standing: (earned in the current rank, that rank's
/// cap). `None` for negative ranks, shown as the signed total. Syndicates whose
/// standing isn't the cumulative ladder (Kahl's Garrison) keep their raw value.
fn rank_window(title: i64, standing: i64) -> Option<(i64, i64)> {
    match title {
        t if t >= 1 => {
            let span = RANK_SPAN[(t as usize).min(5)];
            let earned = standing - rank_start(t);
            Some(if earned < 0 { (standing, span) } else { (earned, span) })
        }
        0 => Some((standing, 5_000)),
        _ => None,
    }
}

/// Cephalon Simaris has no ranks: his standing is a balance (always rank 0)
/// capped at 125,000.
const SIMARIS_CAP: i64 = 125_000;

fn is_simaris(tag: &str) -> bool {
    matches!(tag, "LibrarySyndicate" | "CephalonSimarisSyndicate")
}

/// Ranked by milestones, not standing (Kahl's Garrison, and the Nightcap
/// Journal under Fortuna): only the rank means anything.
fn milestone_ranked(tag: &str) -> bool {
    matches!(tag, "KahlSyndicate" | "NightcapJournalSyndicate")
}

fn max_rank(tag: &str) -> i64 {
    match tag {
        "NecraloidSyndicate" => 3,
        "QuillsSyndicate" | "VoxSyndicate" => 4,
        _ => 5,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Tab {
    #[default]
    Aligned,
    OpenWorlds,
    Other,
}

#[derive(Default)]
pub struct SyndicatesView {
    tab: Tab,
    /// Syndicate whose offerings window is open.
    offers_for: Option<String>,
    offers_search: String,
}

/// Card width the grid aims for: as many as fit, up to four per row.
const CARD_MIN_WIDTH: f32 = 300.0;
const EMBLEM: f32 = 56.0;

/// The syndicate's sigil, or its initial when it has none (or the image is
/// still loading from DE's CDN).
fn emblem(ui: &mut Ui, source: Option<egui::ImageSource<'static>>, name: &str) {
    let (rect, _) = ui.allocate_exact_size(vec2(EMBLEM, EMBLEM), egui::Sense::hover());
    ui.painter().rect_filled(rect, RADIUS_MD(), BG_WELL());
    match source {
        Some(source) => kit::paint_image_fit(ui, source, rect.shrink(4.0)),
        None => {
            let initial = name.trim_start_matches("The ").chars().next().unwrap_or('?').to_string();
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, initial, FontId::new(26.0, theme::display_bold()), TEXT_MUTED());
        }
    }
}

fn standing_text(standing: i64) -> String {
    let n = format::int(standing.unsigned_abs());
    if standing < 0 { format!("−{n}") } else { n }
}

/// `daily_left`: the syndicate's own daily standing cap, if it has one.
/// Returns true when the card was clicked, which asks for its offerings.
fn syndicate_card(ui: &mut Ui, a: &Affiliation, emblem_src: Option<egui::ImageSource<'static>>, daily_left: Option<i64>) -> bool {
    let name = crate::i18n::tr_any(&game_tables::syndicate_label(&a.tag)).to_string();
    let top = max_rank(&a.tag);
    let simaris = is_simaris(&a.tag);
    let (frac, note, window) = if simaris {
        let left = (SIMARIS_CAP - a.standing).max(0) as u64;
        let note = if left == 0 { tr("Standing cap reached").to_string() } else { trf("{} standing to the cap", &[&format::compact(left)]) };
        (a.standing as f32 / SIMARIS_CAP as f32, note, Some((a.standing, SIMARIS_CAP)))
    } else {
        let (frac, note) = progress(a.title, a.standing, top);
        (frac, note, rank_window(a.title, a.standing))
    };
    let (rank_color, rank) = if simaris {
        (TEXT_MUTED(), tr("No ranks").to_string())
    } else if a.title >= top {
        (POSITIVE(), trf("Rank {} · Max", &[&a.title]))
    } else if a.title < 0 {
        (NEGATIVE(), trf("Rank {}", &[&a.title]))
    } else {
        (ACCENT(), trf("Rank {}", &[&a.title]))
    };
    kit::clickable_card(ui, |ui| {
        ui.set_width(ui.available_width());
        kit::split_row(
            ui,
            |ui| {
                emblem(ui, emblem_src, &name);
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new(&name).font(FontId::new(18.0, theme::display_bold())));
                    kit::pill(ui, &rank, rank_color);
                });
            },
            |ui| {
                widgets::wiki_button(ui, &name);
            },
        );
        ui.add_space(10.0);
        let value = FontId::new(22.0, theme::display_bold());
        if milestone_ranked(&a.tag) {
            ui.horizontal(|ui| {
                ui.label(RichText::new(trf("Rank {}", &[&a.title])).font(value));
                ui.label(RichText::new(format!("/ {top}")).font(FontId::new(15.0, theme::display_bold())).color(TEXT_SECONDARY()));
            });
            // Where the bar would be, so cards in a row keep one height.
            ui.add_space(8.0);
            ui.label(RichText::new(tr("Ranks up at milestones, not with standing")).size(12.0).color(TEXT_MUTED()));
            return;
        }
        let standing = |ui: &mut Ui| {
            match window {
                Some((earned, cap)) => {
                    ui.label(RichText::new(standing_text(earned)).font(value).color(if earned < 0 { NEGATIVE() } else { TEXT() }));
                    ui.label(RichText::new(format!("/ {}", format::int(cap as u64))).font(FontId::new(15.0, theme::display_bold())).color(TEXT_SECONDARY()));
                }
                None => {
                    ui.label(RichText::new(standing_text(a.standing)).font(value).color(NEGATIVE()));
                }
            }
            ui.label(RichText::new(tr("standing")).size(12.0).color(TEXT_MUTED()));
        };
        match daily_left {
            Some(d) => kit::split_row(ui, standing, |ui| {
                ui.label(RichText::new(tr("left today")).size(12.0).color(TEXT_MUTED()));
                ui.label(RichText::new(format::int(d.max(0) as u64)).family(theme::body_strong()).color(ACCENT_BRIGHT()));
            }),
            None => {
                ui.horizontal(standing);
            }
        }
        kit::progress(ui, frac.clamp(0.0, 1.0), if a.title < 0 { NEGATIVE() } else { ACCENT() }, 6.0);
        ui.add_space(2.0);
        ui.label(RichText::new(note).size(12.0).color(TEXT_MUTED()));
    })
    .clicked()
}

/// Width of the details column on the left of the offerings window.
const DETAILS_WIDTH: f32 = 320.0;

/// Where a non-aligned syndicate's standing (or rank) comes from. `true` marks
/// the ones that don't follow the usual standing ladder.
fn earning_note(tag: &str) -> Option<(&'static str, bool)> {
    Some(match tag {
        "CetusSyndicate" => (tr("Plains of Eidolon bounties; trade refined gems to Old Man Suumbaat, fish to Fisher Hai-Luk and conservation tags to Master Teasonai."), false),
        "QuillsSyndicate" => (tr("Trade Sentient cores from Eidolon hunts to Onkko."), false),
        "KahlSyndicate" => (
            tr("No standing. Each week's Break Narmer missions with Kahl raise the rank by one, so rank 5 takes four weeks. Their bonus challenges pay Stock, spent at Chipper's shop."),
            true,
        ),
        "SolarisSyndicate" => (tr("Orb Vallis bounties; trade refined gems to Smokefinger, and fish and conservation tags to The Business."), false),
        "VoxSyndicate" => (tr("Trade Toroids from the Orb Vallis to Little Duck."), false),
        "VentKidsSyndicate" => (tr("K-Drive races and tricks."), false),
        "NightcapJournalSyndicate" => (
            tr("No standing. The rank follows mushrooms fully analyzed in the Field Guide (three analyses each): 1, 2, 6, 12 and 16 mushrooms reach ranks 1 to 5. Mushrooms come from Deepmines bounties and patches."),
            true,
        ),
        "EntratiSyndicate" => (tr("Cambion Drift bounties and Isolation Vaults; trade family tokens to Mother."), false),
        "NecraloidSyndicate" => (tr("Trade Orokin matrices from Isolation Vaults to Loid."), false),
        "EntratiLabSyndicate" => (tr("Sanctum Anatomica bounties; trade Voca to Loid."), false),
        "ZarimanSyndicate" => (tr("Zariman bounties; trade Voidplumes to Archimedean Yonta."), false),
        "HexSyndicate" => (tr("Höllvania bounties and Hex treasures."), false),
        "TauFornaxSyndicate" => (tr("Fornax bounties; trade Portau Cards to Garvon in the Lastbloom Lounge."), false),
        "HighMoonSyndicate" => (tr("Trade Rare Specimens from Perita missions to Catulast in the World-Seeder Oasis."), false),
        "ConclaveSyndicate" => (tr("Conclave matches and their daily and weekly challenges."), false),
        t if is_simaris(t) => (
            tr("No ranks: standing is a balance, capped at 125,000, spent on offerings. Scan targets with the Synthesis Scanner (more for higher-level enemies and while unseen), and turn in the daily synthesis target, which pays outside the daily cap."),
            true,
        ),
        _ => return None,
    })
}

fn guide_text(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).size(12.5).color(TEXT_SECONDARY())).wrap());
}

fn bullet(ui: &mut Ui, text: &str) {
    ui.horizontal_top(|ui| {
        ui.label(RichText::new("•").color(ACCENT()));
        guide_text(ui, text);
    });
}

fn section(ui: &mut Ui, title: &str) {
    ui.add_space(12.0);
    kit::caption(ui, title);
}

/// The left column of the offerings window: the player's rank, how the
/// syndicate's standing and ranks work, and what its standing spills onto.
fn syndicate_details(ui: &mut Ui, tag: &str, info: Option<&SyndicateInfo>, current: Option<&Affiliation>) {
    let ranks = info.map_or(&[][..], |i| i.ranks.as_slice());
    if let Some(a) = current
        && !is_simaris(tag)
    {
        let text = match ranks.iter().find(|r| i64::from(r.level) == a.title) {
            Some(r) => trf("Your rank: {} · {}", &[&a.title, &r.title]),
            None => trf("Your rank: {}", &[&a.title]),
        };
        kit::pill(ui, &text, if a.title < 0 { NEGATIVE() } else { ACCENT() });
    }

    section(ui, tr("Earning standing"));
    if ALIGNED.contains(&tag) {
        for text in [
            tr("Wear a syndicate's sigil to turn 15% of the affinity you earn into its standing."),
            tr("From rank 1, each syndicate offers three missions a day. They pay standing outside the daily cap and hold medallions to pick up."),
            tr("The daily cap is 16,000 plus 500 per Mastery Rank, shared by all six."),
        ] {
            bullet(ui, text);
        }
    } else if let Some((text, special)) = earning_note(tag) {
        if special {
            // Kahl, the Nightcap and Simaris don't climb the usual ladder: say so loudly.
            egui::Frame::new()
                .fill(BG_RAISED())
                .stroke(egui::Stroke::new(1.0, ACCENT()))
                .corner_radius(RADIUS_MD())
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    kit::pill(ui, tr("Own rules"), ACCENT());
                    ui.add_space(4.0);
                    guide_text(ui, text);
                });
        } else {
            guide_text(ui, text);
        }
    }
    let Some(info) = info else { return };

    if !info.alignments.is_empty() {
        section(ui, tr("Allies and enemies"));
        guide_text(ui, tr("Standing gained here also changes these syndicates by a share of it:"));
        for (other, share) in &info.alignments {
            let color = if *share > 0.0 { POSITIVE() } else if *share > -1.0 { WARNING() } else { NEGATIVE() };
            let percent = format!("{:+}%", (share * 100.0).round() as i32).replace('-', "−");
            ui.horizontal(|ui| {
                ui.add_sized(vec2(44.0, 16.0), egui::Label::new(RichText::new(percent).family(theme::body_strong()).color(color)));
                ui.label(RichText::new(crate::i18n::tr_any(&game_tables::syndicate_label(other))).size(12.5));
            });
        }
    }

    if !info.trade_ins.is_empty() {
        section(ui, tr("Trade-ins"));
        // Only the Ostrons and Solaris United trade enough (fish and
        // conservation tags by quality) to need a closed group per kind.
        let all: Vec<&TradeIn> = info.trade_ins.iter().collect();
        if info.trade_ins.iter().all(|t| t.kind.levels(tag).is_none()) {
            trade_in_table(ui, None, &all);
        } else {
            let mut kinds: Vec<TradeInKind> = all.iter().map(|t| t.kind).collect();
            kinds.dedup();
            for kind in kinds {
                let items: Vec<&TradeIn> = all.iter().copied().filter(|t| t.kind == kind).collect();
                egui::CollapsingHeader::new(RichText::new(format!("{} · {}", tr_any(kind.label()), items.len())).family(theme::body_strong()))
                    .id_salt(("syndicate-trade-ins", tag, kind))
                    .default_open(false)
                    .show(ui, |ui| trade_in_table(ui, kind.levels(tag), &items));
            }
        }
        let cap = if info.trade_ins_capped { tr("These count toward the daily standing cap.") } else { tr("These don't count toward the daily standing cap.") };
        ui.label(RichText::new(cap).size(11.5).color(TEXT_MUTED()));
    }

    if !ranks.is_empty() {
        section(ui, tr("Ranks"));
        if ranks.iter().any(|r| !r.items.is_empty() || r.credits > 0) {
            ui.label(RichText::new(tr("Ranking up also costs the items and credits listed.")).size(11.5).color(TEXT_MUTED()));
        }
        let reached = current.map_or(i64::MIN, |a| a.title);
        for r in ranks {
            ui.horizontal(|ui| {
                let color = if i64::from(r.level) <= reached { POSITIVE() } else { TEXT_MUTED() };
                ui.add_sized(vec2(18.0, 16.0), egui::Label::new(RichText::new(r.level.to_string()).family(theme::body_strong()).color(color)));
                ui.label(RichText::new(&r.title).size(12.5));
            });
            let mut cost: Vec<String> = r.items.iter().map(|(name, n)| format!("{n} × {}", tr_any(name))).collect();
            if r.credits > 0 {
                cost.push(trf("{} credits", &[&format::int(u64::from(r.credits))]));
            }
            if !cost.is_empty() {
                ui.horizontal_top(|ui| {
                    ui.add_space(18.0 + ui.spacing().item_spacing.x);
                    ui.add(egui::Label::new(RichText::new(cost.join(", ")).size(11.5).color(TEXT_MUTED())).wrap());
                });
            }
        }
    }
}

/// Trade-ins: name and standing, or one standing column per quality level.
/// The columns have fixed widths and the name takes what's left (truncated,
/// full on hover), so rows never run past the details column.
fn trade_in_table(ui: &mut Ui, levels: Option<[&str; 3]>, items: &[&TradeIn]) {
    const ROW: f32 = 18.0;
    let gap = ui.spacing().item_spacing.x;
    let columns = if levels.is_some() { 3.0 } else { 1.0 };
    let col = if levels.is_some() { (ui.available_width() * 0.2).clamp(44.0, 64.0) } else { 56.0 };
    let name_w = (ui.available_width() - columns * (col + gap)).max(60.0);
    let cell = |ui: &mut Ui, width: f32, text: RichText, right: bool| {
        let layout = if right { egui::Layout::right_to_left(egui::Align::Center) } else { egui::Layout::left_to_right(egui::Align::Center) };
        ui.allocate_ui_with_layout(vec2(width, ROW), layout, |ui| {
            ui.set_width(width);
            ui.add(egui::Label::new(text).truncate());
        });
    };
    if let Some(levels) = levels {
        ui.horizontal(|ui| {
            cell(ui, name_w, RichText::new(""), false);
            for level in levels {
                cell(ui, col, RichText::new(tr_any(level)).size(11.0).color(TEXT_MUTED()), true);
            }
        });
    }
    for t in items {
        ui.horizontal(|ui| {
            cell(ui, name_w, RichText::new(tr_any(&t.name)).size(12.5), false);
            for v in &t.standing {
                cell(ui, col, RichText::new(format::int(u64::from(*v))).size(12.5).family(theme::body_strong()), true);
            }
        });
    }
}

/// Offers grouped under "Rank N" captions, in the order given.
fn offer_rows(ui: &mut Ui, state: &AppState, offers: &[&SyndicateOffer], clicked: &mut Option<String>) {
    let mut rank = None;
    for o in offers {
        if rank != Some(o.rank) {
            rank = Some(o.rank);
            ui.add_space(6.0);
            kit::caption(ui, &trf("Rank {}", &[&o.rank]));
        }
        let row = kit::split_row_response(
            ui,
            |ui| {
                widgets::item_icon(ui, state, Some(&o.unique_name), 30.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let owned = state.owned(&o.unique_name) > 0 || state.mastered.contains(&o.unique_name);
                    ui.label(RichText::new(tr_any(&o.name)).family(theme::body_strong()).color(if owned { POSITIVE() } else { TEXT() }));
                    if let Some((frame, ability)) = &o.augment {
                        ui.label(RichText::new(trf("{} augment · {}", &[&tr_any(frame), &tr_any(ability)])).size(11.5).color(ACCENT()));
                    }
                });
            },
            |ui| {
                let currency = o.currency.as_deref().map_or_else(|| tr("standing").to_string(), tr_any);
                ui.label(RichText::new(currency).size(11.5).color(TEXT_MUTED()));
                ui.label(RichText::new(format::int(u64::from(o.cost))).family(theme::body_strong()));
            },
        );
        if row.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            *clicked = Some(o.unique_name.clone());
        }
    }
}

impl SyndicatesView {
    pub fn ui(&mut self, ui: &mut Ui, state: &mut AppState, backend: &Backend) {
        if need_inventory(ui, state) {
            return;
        }
        let Some(inv) = state.inventory.clone() else { return };
        ui.horizontal(|ui| {
            kit::page_title(ui, tr("Syndicates"), None);
            kit::page_subtitle(ui, tr("Standing and rank for every syndicate on your account."));
        });
        let mut aligned: Vec<_> = inv.affiliations.iter().filter(|a| ALIGNED.contains(&a.tag.as_str())).collect();
        let mut open: Vec<_> = inv.affiliations.iter().filter(|a| OPEN_WORLDS.contains(&a.tag.as_str())).collect();
        let mut other: Vec<_> = inv
            .affiliations
            .iter()
            .filter(|a| !ALIGNED.contains(&a.tag.as_str()) && !OPEN_WORLDS.contains(&a.tag.as_str()) && !INACTIVE.contains(&a.tag.as_str()) && !a.tag.starts_with("RadioLegion"))
            .collect();
        for list in [&mut aligned, &mut other] {
            list.sort_by_key(|a| game_tables::syndicate_label(&a.tag));
        }
        open.sort_by_key(|a| OPEN_WORLDS.iter().position(|t| *t == a.tag));
        let tabs: Vec<(Tab, String)> = [(Tab::Aligned, tr("Aligned"), &aligned), (Tab::OpenWorlds, tr("Open worlds"), &open), (Tab::Other, tr("Other"), &other)]
            .into_iter()
            .filter(|(_, _, list)| !list.is_empty())
            .map(|(tab, label, list)| (tab, format!("{label} ({})", list.len())))
            .collect();
        let Some(first) = tabs.first().map(|(t, _)| *t) else {
            kit::empty(ui, tr("No syndicates"), tr("The inventory lists no syndicate standing."));
            return;
        };
        if !tabs.iter().any(|(t, _)| *t == self.tab) {
            self.tab = first;
        }
        kit::tabs(ui, &mut self.tab, &tabs);
        let list = match self.tab {
            Tab::Aligned => &aligned,
            Tab::OpenWorlds => &open,
            Tab::Other => &other,
        };
        let db = state.db.clone();
        let tab = self.tab;
        let cards = |ui: &mut Ui| -> Option<String> {
            let mut clicked = None;
            // The daily cap is shared by all aligned syndicates, not per card.
            if tab == Tab::Aligned
                && let Some(d) = inv.daily_standing
            {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format::int(d.max(0) as u64)).font(FontId::new(17.0, theme::display_bold())).color(ACCENT_BRIGHT()));
                    ui.label(RichText::new(tr("standing left today, shared by all aligned syndicates")).size(12.0).color(TEXT_MUTED()));
                });
                ui.add_space(6.0);
            }
            let per_row = kit::balanced(kit::fit_columns(ui, CARD_MIN_WIDTH, 4), list.len());
            for row in list.chunks(per_row) {
                ui.columns(per_row, |cols| {
                    for (col, a) in cols.iter_mut().zip(row) {
                        let emblem = crate::assets::syndicate_logo(&a.tag).or_else(|| {
                            db.as_ref().and_then(|db| db.syndicate_emblem_url(&a.tag)).map(|u| egui::ImageSource::Uri(u.into()))
                        });
                        let daily = inv.daily_standing_by_syndicate.get(&a.tag).copied();
                        if syndicate_card(col, a, emblem, daily) {
                            clicked = Some(a.tag.clone());
                        }
                    }
                });
                ui.add_space(8.0);
            }
            clicked
        };

        if let Some(tag) = egui::ScrollArea::vertical().auto_shrink(false).show(ui, cards).inner {
            self.offers_for = Some(tag);
        }
        self.offers_window(ui.ctx(), state, backend);
    }

    /// The chosen syndicate: how it works on the left, what it sells on the
    /// right (by trader when it has several, then by rank).
    fn offers_window(&mut self, ctx: &egui::Context, state: &mut AppState, backend: &Backend) {
        let Some(tag) = self.offers_for.clone() else { return };
        if state.syndicate_offers.is_none() && !state.syndicate_offers_requested {
            state.syndicate_offers_requested = true;
            backend.data(DataCmd::LoadSyndicateOffers);
        }
        let name = crate::i18n::tr_any(&game_tables::syndicate_label(&tag)).to_string();
        let mut clicked = None;
        let open = kit::popup(ctx, "syndicate-offers", &trf("{} offerings", &[&name]), |ui| {
            let Some(all) = state.syndicate_offers.clone() else {
                ui.spinner();
                return;
            };
            let current = state.inventory.as_ref().and_then(|inv| inv.affiliations.iter().find(|a| a.tag == tag).cloned());
            egui::Panel::left("syndicate-details")
                .resizable(false)
                .exact_size(DETAILS_WIDTH)
                .frame(egui::Frame::new().inner_margin(Margin { left: 0, right: 16, top: 6, bottom: 0 }))
                .show(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt("syndicate-details").auto_shrink(false).show(ui, |ui| {
                        syndicate_details(ui, &tag, all.info(&tag), current.as_ref());
                    });
                });

            ui.add_space(6.0);
            kit::search(ui, &mut self.offers_search, tr("Search..."), 240.0);
            let q = self.offers_search.trim().to_lowercase();
            let offers: Vec<&SyndicateOffer> = all
                .for_tag(&tag)
                .iter()
                .filter(|o| {
                    format::name_matches(&q, &o.name)
                        || o.augment.as_ref().is_some_and(|(w, a)| format::name_matches(&q, w) || format::name_matches(&q, a) || format!("{w} {a}").to_lowercase().contains(&q))
                })
                .collect();
            if offers.is_empty() {
                kit::empty(ui, tr("Nothing to show"), tr("No offerings match."));
                return;
            }
            // Traders in the order their first offer appears; offers no rule
            // places go last.
            let mut groups: Vec<(Option<&str>, Vec<&SyndicateOffer>)> = Vec::new();
            for o in offers {
                match groups.iter_mut().find(|(t, _)| *t == o.trader) {
                    Some((_, list)) => list.push(o),
                    None => groups.push((o.trader, vec![o])),
                }
            }
            groups.sort_by_key(|(t, _)| t.is_none());
            egui::ScrollArea::vertical().id_salt("syndicate-offers").auto_shrink(false).show(ui, |ui| {
                if let [(None, list)] = groups.as_slice() {
                    offer_rows(ui, state, list, &mut clicked);
                    return;
                }
                for (trader, list) in &groups {
                    let title = format!("{} · {}", trader.unwrap_or(tr("Other")), list.len());
                    egui::CollapsingHeader::new(RichText::new(title).font(FontId::new(15.0, theme::display_bold())))
                        .id_salt(("syndicate-trader", &tag, trader))
                        .default_open(false)
                        // A search shows every match without hunting for it.
                        .open((!q.is_empty()).then_some(true))
                        .show(ui, |ui| offer_rows(ui, state, list, &mut clicked));
                    ui.add_space(4.0);
                }
            });
        });
        if !open {
            self.offers_for = None;
            self.offers_search.clear();
        }
        if let Some(u) = clicked {
            state.open_item(u);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn matches_original_bars() {
        // Values from a real account, checked against the original app's screen.
        assert!((super::progress(5, 249_780, 5).0 - 0.074).abs() < 0.001);
        assert!((super::progress(5, 372_000, 5).0 - 1.0).abs() < 0.001);
        assert_eq!(super::progress(-2, -71_000, 5).1, "44.0k standing to rank -1");
        assert_eq!(super::progress(1, 27_000, 3).1, "0 standing to rank 2");
    }

    #[test]
    fn standing_within_rank() {
        // Rank 5 starts at 240,000 and spans 132,000.
        assert_eq!(super::rank_window(5, 249_780), Some((9_780, 132_000)));
        assert_eq!(super::rank_window(5, 372_000), Some((132_000, 132_000)));
        // Rank 2 starts at 27,000 and spans 44,000.
        assert_eq!(super::rank_window(2, 50_408), Some((23_408, 44_000)));
        assert_eq!(super::rank_window(0, 1_200), Some((1_200, 5_000)));
        assert_eq!(super::rank_window(-2, -71_000), None);
        // Not on the cumulative ladder (Kahl's Garrison): the raw value.
        assert_eq!(super::rank_window(5, 5), Some((5, 132_000)));
    }
}
