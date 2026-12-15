//! Syndicates (original: `src/views/SyndicatesView.svelte`, `src/lib/syndicates/*`).
//!
//! Clicking a card opens the syndicate's page in place of the list, after the
//! original's: a header, then tabs for the player's standing and how it's
//! earned, the ranks, and what it sells for standing, grouped by trader (see
//! `syndicate_offers`).

use chrono::Utc;
use egui::{FontId, Layout, Margin, RichText, Ui, vec2};
use fluffyframe_core::config::game_tables;
use fluffyframe_core::services::inventory::Affiliation;
use fluffyframe_core::services::item_database::ItemDb;
use fluffyframe_core::services::world_state;
use fluffyframe_core::services::syndicate_offers::{SyndicateInfo, SyndicateOffer, SyndicateOffers, TradeIn, TradeInKind};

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

/// The tabs of a syndicate's page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
enum PageTab {
    #[default]
    Overview,
    Ranks,
    Offerings,
}

#[derive(Default)]
pub struct SyndicatesView {
    tab: Tab,
    /// Syndicate whose page is open.
    selected: Option<String>,
    page_tab: PageTab,
    offers_search: String,
    /// The trader whose offers show, for syndicates with several: `None` for
    /// all, `Some(None)` for the offers no trader is known for.
    offers_trader: Option<Option<String>>,
}

/// Card width the grid aims for: as many as fit, up to four per row.
const CARD_MIN_WIDTH: f32 = 300.0;
const EMBLEM: f32 = 56.0;

/// The syndicate's sigil, or its initial when it has none (or the image is
/// still loading from DE's CDN).
fn emblem(ui: &mut Ui, source: Option<egui::ImageSource<'static>>, name: &str, size: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), egui::Sense::hover());
    ui.painter().rect_filled(rect, RADIUS_MD(), BG_WELL());
    match source {
        Some(source) => kit::paint_image_fit(ui, source, rect.shrink(4.0)),
        None => {
            let initial = name.trim_start_matches("The ").chars().next().unwrap_or('?').to_string();
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, initial, FontId::new(size * 0.46, theme::display_bold()), TEXT_MUTED());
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
    let (rank_color, rank) = if is_simaris(&a.tag) {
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
                emblem(ui, emblem_src, &name, EMBLEM);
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
        standing(ui, a, daily_left);
    })
    .clicked()
}

/// The standing earned in the current rank against its cap (or the rank
/// alone, for syndicates that don't rank up with standing), a bar and how far
/// the next rank is: on the syndicate's card and atop its page.
fn standing(ui: &mut Ui, a: &Affiliation, daily_left: Option<i64>) {
    let top = max_rank(&a.tag);
    let (frac, note, window) = if is_simaris(&a.tag) {
        let left = (SIMARIS_CAP - a.standing).max(0) as u64;
        let note = if left == 0 { tr("Standing cap reached").to_string() } else { trf("{} standing to the cap", &[&format::compact(left)]) };
        (a.standing as f32 / SIMARIS_CAP as f32, note, Some((a.standing, SIMARIS_CAP)))
    } else {
        let (frac, note) = progress(a.title, a.standing, top);
        (frac, note, rank_window(a.title, a.standing))
    };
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
}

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

/// One card of the syndicate's page: `title` over `add`, then the gap to the next.
fn report_card(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    kit::card(ui, |ui| {
        ui.set_width(ui.available_width());
        kit::card_title(ui, title);
        add(ui);
    });
    ui.add_space(10.0);
}

/// The page's Overview tab: the player's standing beside how much more
/// counts today, then how to earn more, trade-ins included.
fn overview(ui: &mut Ui, tag: &str, info: Option<&SyndicateInfo>, current: Option<&Affiliation>, daily_left: Option<i64>) {
    let aligned = ALIGNED.contains(&tag);
    // Today's allowance has its own card, so the bar leaves it out.
    let standing_card = |ui: &mut Ui, a: &Affiliation| {
        kit::card(ui, |ui| {
            ui.set_width(ui.available_width());
            standing(ui, a, None);
        });
        ui.add_space(10.0);
    };
    let cap_card = |ui: &mut Ui, left: i64| report_card(ui, tr("Daily cap"), |ui| daily_cap(ui, aligned, left));
    match (current, daily_left) {
        (Some(a), Some(left)) => kit::report_columns(ui, 0.64, |ui| standing_card(ui, a), |ui| cap_card(ui, left)),
        (Some(a), None) => standing_card(ui, a),
        (None, Some(left)) => cap_card(ui, left),
        (None, None) => {}
    }

    let note = earning_note(tag);
    let traded = info.filter(|i| !i.trade_ins.is_empty());
    if !aligned && note.is_none() && traded.is_none() {
        return;
    }
    report_card(ui, tr("Earning standing"), |ui| {
        match note {
            Some((text, special)) if !aligned => earning(ui, text, special),
            _ if aligned => {
                for text in [
                    tr("Wear a syndicate's sigil to turn 15% of the affinity you earn into its standing."),
                    tr("From rank 1, each syndicate offers three missions a day. They pay standing outside the daily cap and hold medallions to pick up."),
                ] {
                    bullet(ui, text);
                }
            }
            _ => {}
        }
        if let Some(info) = traded {
            ui.add_space(12.0);
            kit::caption(ui, tr("Trade-ins"));
            trade_ins(ui, tag, info);
        }
    });
}

/// Standing that still counts today, the cap's formula for the aligned
/// syndicates (which share one) and when it resets (00:00 UTC).
fn daily_cap(ui: &mut Ui, aligned: bool, left: i64) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(format::int(left.max(0) as u64)).font(FontId::new(22.0, theme::display_bold())).color(ACCENT_BRIGHT()));
        ui.label(RichText::new(tr("left today")).size(12.0).color(TEXT_MUTED()));
    });
    if aligned {
        guide_text(ui, tr("The daily cap is 16,000 plus 500 per Mastery Rank, shared by all six."));
    }
    let resets = world_state::next_daily_reset(Utc::now());
    ui.label(RichText::new(trf("Resets in {}", &[&format::until(Some(resets))])).size(12.0).color(TEXT_MUTED()));
    ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
}

/// Where a non-aligned syndicate's standing comes from.
fn earning(ui: &mut Ui, text: &str, special: bool) {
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

fn trade_ins(ui: &mut Ui, tag: &str, info: &SyndicateInfo) {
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

/// The ranks' titles, those reached in green, with what ranking up costs.
fn ranks(ui: &mut Ui, info: &SyndicateInfo, current: Option<&Affiliation>) {
    if info.ranks.iter().any(|r| !r.items.is_empty() || r.credits > 0) {
        ui.label(RichText::new(tr("Ranking up also costs the items and credits listed.")).size(11.5).color(TEXT_MUTED()));
    }
    let reached = current.map_or(i64::MIN, |a| a.title);
    for r in &info.ranks {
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

/// Trade-ins: name and standing, or one standing column per quality level.
/// The columns have fixed widths and the name takes what's left (truncated,
/// full on hover), so rows never run past the details column. A line under
/// each row keeps a long list easy to follow across to its numbers.
fn trade_in_table(ui: &mut Ui, levels: Option<[&str; 3]>, items: &[&TradeIn]) {
    const ROW: f32 = 24.0;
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
    // Midway through the gap below the row, so the lines sit evenly between rows.
    let separator = |ui: &Ui, row: egui::Rect| {
        ui.painter().hline(ui.max_rect().x_range(), row.bottom() + ui.spacing().item_spacing.y / 2.0, egui::Stroke::new(1.0, BORDER()));
    };
    if let Some(levels) = levels {
        let row = ui.horizontal(|ui| {
            cell(ui, name_w, RichText::new(""), false);
            for level in levels {
                cell(ui, col, RichText::new(tr_any(level)).size(11.0).color(TEXT_MUTED()), true);
            }
        });
        separator(ui, row.response.rect);
    }
    for t in items {
        let row = ui.horizontal(|ui| {
            cell(ui, name_w, RichText::new(tr_any(&t.name)).size(12.5), false);
            for v in &t.standing {
                cell(ui, col, RichText::new(format::int(u64::from(*v))).size(12.5).family(theme::body_strong()), true);
            }
        });
        separator(ui, row.response.rect);
    }
}

/// Offer cards in the grid: wide enough for a name and a price side by side,
/// tall enough for the name over what it augments or whether it's owned.
const OFFER_MIN_WIDTH: f32 = 300.0;
const OFFER_HEIGHT: f32 = 62.0;

/// One offer in the grid (after the original's): icon, name, what it augments
/// and whether it's owned, and its price. True when clicked, which opens the item.
fn offer_card(ui: &mut Ui, state: &AppState, o: &SyndicateOffer) -> bool {
    let owned = state.owned(&o.unique_name) > 0 || state.mastered.contains(&o.unique_name);
    kit::grid_card(ui, None, |ui| {
        egui::Frame::new().inner_margin(Margin::symmetric(12, 10)).show(ui, |ui| {
            kit::split_row(
                ui,
                |ui| {
                    widgets::item_icon(ui, state, Some(&o.unique_name), 36.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.add(egui::Label::new(RichText::new(tr_any(&o.name)).family(theme::body_strong()).color(TEXT())).truncate());
                        ui.horizontal(|ui| {
                            if owned {
                                kit::pill(ui, tr("Owned"), POSITIVE());
                            }
                            if let Some((frame, ability)) = &o.augment {
                                let text = trf("{} augment · {}", &[&tr_any(frame), &tr_any(ability)]);
                                ui.add(egui::Label::new(RichText::new(text).size(11.5).color(ACCENT())).truncate());
                            }
                        });
                    });
                },
                |ui| {
                    let currency = o.currency.as_deref().map_or_else(|| tr("standing").to_string(), tr_any);
                    ui.label(RichText::new(currency).size(11.5).color(TEXT_MUTED()));
                    ui.label(RichText::new(format::int(u64::from(o.cost))).family(theme::body_strong()));
                },
            );
        });
    })
    .on_hover_cursor(egui::CursorIcon::PointingHand)
    .clicked()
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
        if let Some(tag) = self.selected.clone() {
            if !kit::ghost_button(ui, tr("← All syndicates")).clicked() {
                ui.add_space(6.0);
                self.page(ui, state, backend, &tag);
                return;
            }
            self.selected = None;
            self.offers_search.clear();
            self.offers_trader = None;
        }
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
                        let emblem = emblem_source(db.as_deref(), &a.tag);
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
            self.selected = Some(tag);
            self.page_tab = PageTab::Overview;
            self.offers_trader = None;
        }
    }

    /// The chosen syndicate's page, in place of the list: its header, then
    /// tabs for the overview, the ranks and the offerings.
    fn page(&mut self, ui: &mut Ui, state: &mut AppState, backend: &Backend, tag: &str) {
        if state.syndicate_offers.is_none() && !state.syndicate_offers_requested {
            state.syndicate_offers_requested = true;
            backend.data(DataCmd::LoadSyndicateOffers);
        }
        let all = state.syndicate_offers.clone();
        let info = all.as_ref().and_then(|all| all.info(tag));
        let inv = state.inventory.as_ref();
        let current = inv.and_then(|inv| inv.affiliations.iter().find(|a| a.tag == tag));
        // The aligned syndicates share one cap; the others with a cap have their own.
        let daily = inv.and_then(|inv| inv.daily_standing_by_syndicate.get(tag).copied().or(inv.daily_standing.filter(|_| ALIGNED.contains(&tag))));
        let db = state.db.as_deref();
        header(ui, tag, emblem_source(db, tag), info, current, db);
        ui.add_space(8.0);

        let mut tabs = vec![(PageTab::Overview, tr("Overview").to_string())];
        if info.is_some_and(|i| !i.ranks.is_empty()) {
            tabs.push((PageTab::Ranks, tr("Ranks").into()));
        }
        let offers = match all.as_ref() {
            Some(all) => format!("{} ({})", tr("Offerings"), all.for_tag(tag).len()),
            None => tr("Offerings").into(),
        };
        tabs.push((PageTab::Offerings, offers));
        if !tabs.iter().any(|(t, _)| *t == self.page_tab) {
            self.page_tab = PageTab::Overview;
        }
        kit::tabs(ui, &mut self.page_tab, &tabs);

        let tab = self.page_tab;
        if tab == PageTab::Offerings {
            // The grid scrolls itself.
            if let Some(u) = offerings(ui, state, tag, all.as_deref(), &mut self.offers_search, &mut self.offers_trader) {
                state.open_item(u);
            }
            return;
        }
        egui::ScrollArea::vertical().id_salt(("syndicate-page", tab)).auto_shrink(false).show(ui, |ui| {
            if tab == PageTab::Ranks {
                if let Some(info) = info {
                    report_card(ui, tr("Ranks"), |ui| ranks(ui, info, current));
                }
            } else {
                overview(ui, tag, info, current, daily);
            }
        });
    }
}

/// The syndicate's sigil: the app's own, else DE's.
fn emblem_source(db: Option<&ItemDb>, tag: &str) -> Option<egui::ImageSource<'static>> {
    crate::assets::syndicate_logo(tag).or_else(|| db.and_then(|db| db.syndicate_emblem_url(tag)).map(|u| egui::ImageSource::Uri(u.into())))
}

/// The tab a syndicate is listed under.
fn group_label(tag: &str) -> &'static str {
    if ALIGNED.contains(&tag) {
        tr("Aligned")
    } else if OPEN_WORLDS.contains(&tag) {
        tr("Open worlds")
    } else {
        tr("Other")
    }
}

/// The page's header card (after the original's): sigil, name, group, the
/// syndicates its standing spills onto and the player's rank.
fn header(ui: &mut Ui, tag: &str, emblem_src: Option<egui::ImageSource<'static>>, info: Option<&SyndicateInfo>, current: Option<&Affiliation>, db: Option<&ItemDb>) {
    let name = tr_any(&game_tables::syndicate_label(tag)).to_string();
    kit::card(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            emblem(ui, emblem_src, &name, EMBLEM);
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&name).font(FontId::new(24.0, theme::display_bold())).color(TEXT()));
                    kit::pill(ui, group_label(tag), TEXT_SECONDARY());
                    if let Some(info) = info {
                        alignments(ui, info, db);
                    }
                });
                if let Some(a) = current
                    && !is_simaris(tag)
                {
                    let ranks = info.map_or(&[][..], |i| i.ranks.as_slice());
                    let text = match ranks.iter().find(|r| i64::from(r.level) == a.title) {
                        Some(r) => trf("Your rank: {} · {}", &[&a.title, &r.title]),
                        None => trf("Your rank: {}", &[&a.title]),
                    };
                    let color = if a.title < 0 {
                        NEGATIVE()
                    } else if a.title >= max_rank(tag) {
                        POSITIVE()
                    } else {
                        ACCENT()
                    };
                    kit::pill(ui, &text, color);
                }
            });
            ui.with_layout(Layout::right_to_left(egui::Align::Min), |ui| {
                widgets::wiki_button(ui, &name);
            });
        });
    });
}

/// The syndicates whose standing moves with this one's, as small sigils: +
/// for allies, − for the opposed and enemies; the share shows on hover.
fn alignments(ui: &mut Ui, info: &SyndicateInfo, db: Option<&ItemDb>) {
    for (other, share) in &info.alignments {
        let color = if *share > 0.0 { POSITIVE() } else if *share > -1.0 { WARNING() } else { NEGATIVE() };
        let name = tr_any(&game_tables::syndicate_label(other)).to_string();
        let percent = format!("{:+}%", (share * 100.0).round() as i32).replace('-', "−");
        let resp = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.label(RichText::new(if *share > 0.0 { "+" } else { "−" }).family(theme::body_strong()).color(color));
                emblem(ui, emblem_source(db, other), &name, 24.0);
            })
            .response;
        resp.on_hover_text(format!("{name} {percent}"));
    }
}

/// The Offerings tab: a search (and, for syndicates with several traders, a
/// toggle for one trader's stock) over a grid of offer cards, one section per
/// rank, and per trader when they all show. Returns the offer clicked, if any.
fn offerings(ui: &mut Ui, state: &AppState, tag: &str, all: Option<&SyndicateOffers>, search: &mut String, trader: &mut Option<Option<String>>) -> Option<String> {
    let Some(all) = all else {
        ui.spinner();
        return None;
    };
    let stock = all.for_tag(tag);
    // From the whole stock, so a search doesn't take the toggle away.
    let mut traders: Vec<Option<&str>> = Vec::new();
    for o in stock {
        if !traders.contains(&o.trader) {
            traders.push(o.trader);
        }
    }
    traders.sort_by_key(|t| t.is_none());
    let multi = traders.len() > 1;
    if !multi || trader.as_ref().is_some_and(|t| !traders.contains(&t.as_deref())) {
        *trader = None;
    }
    ui.horizontal_wrapped(|ui| {
        kit::search(ui, search, tr("Search..."), 240.0);
        if multi {
            ui.add_space(8.0);
            if kit::chip(ui, trader.is_none(), tr("All")).clicked() {
                *trader = None;
            }
            for t in &traders {
                let n = stock.iter().filter(|o| o.trader == *t).count();
                let on = trader.as_ref().is_some_and(|s| s.as_deref() == *t);
                if kit::chip(ui, on, &format!("{} ({n})", t.unwrap_or(tr("Other")))).clicked() {
                    *trader = Some(t.map(str::to_string));
                }
            }
        }
    });
    ui.add_space(6.0);
    let q = search.trim().to_lowercase();
    let picked = trader.as_ref().map(|t| t.as_deref());
    let offers: Vec<&SyndicateOffer> = stock
        .iter()
        .filter(|o| picked.is_none_or(|t| o.trader == t))
        .filter(|o| {
            format::name_matches(&q, &o.name)
                || o.augment.as_ref().is_some_and(|(w, a)| format::name_matches(&q, w) || format::name_matches(&q, a) || format!("{w} {a}").to_lowercase().contains(&q))
        })
        .collect();
    if offers.is_empty() {
        kit::empty(ui, tr("Nothing to show"), tr("No offerings match."));
        return None;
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
    let by_trader = picked.is_none() && !matches!(groups.as_slice(), [(None, _)]);
    // Each trader's offers come by rank: a section per run of one rank.
    let mut sections: Vec<(String, Vec<&SyndicateOffer>)> = Vec::new();
    for (trader, list) in &groups {
        for o in list {
            let rank = trf("Rank {}", &[&o.rank]);
            let title = if by_trader { format!("{} · {rank}", trader.unwrap_or(tr("Other"))) } else { rank };
            match sections.last_mut() {
                Some((t, l)) if *t == title => l.push(o),
                _ => sections.push((title, vec![o])),
            }
        }
    }
    let clicked = std::cell::Cell::new(None);
    let clicked_ref = &clicked;
    let grid = sections
        .iter()
        .map(|(title, list)| {
            kit::GridSection::new(OFFER_MIN_WIDTH, OFFER_HEIGHT, list.len(), move |ui, i| {
                if offer_card(ui, state, list[i]) {
                    clicked_ref.set(Some(list[i].unique_name.clone()));
                }
            })
            .gap(8.0)
            .title(title.clone())
        })
        .collect();
    // Its own id, so the grid doesn't share the syndicate list's scroll offset.
    ui.push_id("syndicate-offers", |ui| kit::grid_sections(ui, grid));
    clicked.into_inner()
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
