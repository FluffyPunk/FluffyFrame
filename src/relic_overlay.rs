//! The in-game panel for the relic reward screen: a row of cards like the
//! game's own, left to right, each reward with its price and ducats and the
//! most valuable highlighted. The player's own reward (from the log) shows at
//! once, the other cards as they are read off the screen; the row is as wide
//! as the cards found and grows from the screen's centre.

use std::time::{Duration, Instant};

use fluffyframe_core::config::settings::OverlayKind;
use fluffyframe_core::services::ee_log_monitor::RelicRewards;
use fluffyframe_core::services::relic_rewards::{self, FORMA_BLUEPRINT};
use fluffyframe_overlay::overlay::{Badge, Card, Line, Panel, Rgba};

use crate::i18n::{tr, tr_any, trf};
use crate::ipc::Backend;
use crate::stores::{AppState, Marker};

/// Hidden after this even if the log missed the screen closing (it stays
/// 8–15 s).
const SHOW_FOR: Duration = Duration::from_secs(60);

/// The reward screen on show: what the log said, and the cards read so far.
pub struct RelicScreen {
    rewards: RelicRewards,
    /// Left to right (unique names).
    cards: Vec<String>,
    opened: Instant,
    /// The panel last shown, so prices arriving for other things don't
    /// redraw it.
    panel: Option<Panel>,
}

/// A relic was loaded for the squad: price its rewards before the screen.
pub fn relic_loaded(state: &AppState, backend: &Backend, relic: &str) {
    let Some(db) = &state.db else { return };
    let rewards = db.relics.get(relic).map(|r| r.rewards.iter().map(|w| w.unique_name.clone()).collect::<Vec<_>>());
    state.request_prices_for(backend, rewards.unwrap_or_default());
}

pub fn shown(state: &mut AppState, backend: &Backend, rewards: RelicRewards) {
    state.request_prices_for(backend, rewards.known.clone());
    state.relic_screen = Some(RelicScreen { rewards, cards: Vec::new(), opened: Instant::now(), panel: None });
    update(state, backend);
}

pub fn read(state: &mut AppState, backend: &Backend, cards: Vec<String>) {
    let Some(screen) = &mut state.relic_screen else { return };
    screen.cards = cards.clone();
    state.request_prices_for(backend, cards);
    update(state, backend);
}

pub fn closed(state: &mut AppState, backend: &Backend) {
    if state.relic_screen.take().is_some() {
        backend.overlay.hide();
    }
}

/// Shows the panel for the screen on show, again when it changes (cards read,
/// prices in). Not once it's been up [`SHOW_FOR`]: the log missed its close.
pub fn update(state: &mut AppState, backend: &Backend) {
    let Some(screen) = &state.relic_screen else { return };
    let Some(left) = SHOW_FOR.checked_sub(screen.opened.elapsed()) else { return };
    let Some(panel) = panel(state, screen) else { return };
    let (enabled, monitor) = {
        let s = backend.shared.settings.read().unwrap();
        (s.overlay_enabled, s.overlay_monitor.clone())
    };
    if !enabled || screen.panel.as_ref() == Some(&panel) {
        return;
    }
    backend.overlay.show_for(OverlayKind::Relic.id(), monitor.as_deref(), panel.clone(), left);
    if let Some(screen) = &mut state.relic_screen {
        screen.panel = Some(panel);
    }
}

/// The screen's cards as a panel (None: the game data isn't loaded yet).
fn panel(state: &AppState, screen: &RelicScreen) -> Option<Panel> {
    let db = state.db.as_ref()?;
    // The cards read, and the player's own reward if it isn't among them.
    let mut uniques: Vec<&String> = screen.cards.iter().collect();
    if let Some(own) = screen.rewards.known.first().filter(|o| !screen.cards.contains(o)) {
        uniques.push(own);
    }
    let own = screen.rewards.known.first();
    let rewards: Vec<Reward> = uniques
        .into_iter()
        .enumerate()
        .map(|(i, unique)| Reward {
            label: if Some(unique) == own { tr("Yours").to_string() } else { trf("Slot {}", &[&(i + 1)]) },
            name: tr_any(&db.name(unique)),
            // Forma isn't sold: no price to show.
            plat: (unique != FORMA_BLUEPRINT).then(|| state.price_of_unique(unique)),
            ducats: db.get(unique).and_then(|i| i.ducats),
            markers: state.part_markers(unique),
        })
        .collect();
    let unread = (screen.cards.len() < screen.rewards.players).then(|| {
        if relic_rewards::script(state.game_language.as_deref().unwrap_or("en")).is_some() {
            trf("{} of {} cards read", &[&screen.cards.len(), &screen.rewards.players])
        } else {
            tr("The other cards can't be read in the game's language.").to_string()
        }
    });
    Some(build(&rewards, unread))
}

/// The rewards as a row of cards, the best one under it, then `note` (the
/// cards still to read).
fn build(rewards: &[Reward], note: Option<String>) -> Panel {
    let cards = cards(rewards);
    let mut lines = Vec::new();
    if let Some(best) = cards.iter().find(|c| c.best) {
        let value = best.values.first().map_or(String::new(), |v| format!(" · {}", v.0));
        lines.push(Line::Text(trf("Best: {}", &[&format!("{}{value}", best.name)])));
    }
    lines.extend(note.map(Line::Text));
    if !lines.is_empty() {
        lines.insert(0, Line::Gap);
    }
    lines.insert(0, Line::Cards(cards));
    Panel { title: tr("Relic rewards").to_string(), lines }
}

/// A made-up four-player screen, every card read, for placing and
/// previewing the panel at its widest.
pub fn sample() -> Panel {
    let reward = |label: String, name: &str, plat: Option<f64>, ducats: Option<u32>, markers: Vec<Marker>| Reward {
        label,
        name: name.into(),
        plat: plat.map(Some),
        ducats,
        markers,
    };
    let slot = |i: usize| trf("Slot {}", &[&i]);
    build(
        &[
            reward(slot(1), "Xaku Prime Chassis Blueprint", Some(12.0), Some(45), vec![Marker::Vaulted]),
            reward(tr("Yours").to_string(), "Bronco Prime Receiver", Some(3.0), Some(15), vec![Marker::Mastered, Marker::Crafted]),
            reward(slot(3), "Paris Prime Lower Limb", Some(21.0), Some(45), vec![Marker::Vaulted, Marker::Mastered, Marker::Crafted]),
            reward(slot(4), "Forma Blueprint", None, None, vec![]),
        ],
        None,
    )
}

struct Reward {
    label: String,
    name: String,
    /// `None`: not sold, so no price shown; `Some(None)`: no price yet.
    plat: Option<Option<f64>>,
    ducats: Option<u32>,
    markers: Vec<Marker>,
}

/// Platinum (WFHelper's bright gold), ducats (a paler gold), and a price
/// still on its way.
const PLAT: Rgba = [240, 201, 92, 255];
const DUCATS: Rgba = [226, 196, 128, 255];
const PENDING: Rgba = [140, 152, 172, 255];
/// Marker badges: red vaulted, green mastered, blue crafted.
const VAULTED: Rgba = [255, 90, 90, 255];
const MASTERED: Rgba = [72, 199, 116, 255];
const CRAFTED: Rgba = [92, 164, 236, 255];

/// The rewards as cards ("12p", "45d"). With more than one, the most
/// platinum is the best (the most ducats when nothing has a price).
fn cards(rewards: &[Reward]) -> Vec<Card> {
    let best_plat = rewards.iter().filter_map(|r| r.plat.flatten()).fold(None, |b: Option<f64>, p| Some(b.map_or(p, |b| b.max(p))));
    let best_ducats = rewards.iter().filter_map(|r| r.ducats).max();
    rewards
        .iter()
        .map(|r| {
            let mut values = Vec::new();
            match r.plat {
                Some(Some(p)) => values.push((format!("{p:.0}p"), PLAT)),
                Some(None) => values.push(("?p".to_string(), PENDING)),
                None => {}
            }
            if let Some(d) = r.ducats {
                values.push((format!("{d}d"), DUCATS));
            }
            let best = rewards.len() > 1
                && match best_plat {
                    Some(best) => r.plat == Some(Some(best)),
                    None => best_ducats.is_some() && r.ducats == best_ducats,
                };
            let markers = r
                .markers
                .iter()
                .map(|m| {
                    let color = match m {
                        Marker::Vaulted => VAULTED,
                        Marker::Mastered => MASTERED,
                        Marker::Crafted => CRAFTED,
                    };
                    Badge { text: m.letter().to_string(), color }
                })
                .collect();
            Card { label: r.label.clone(), name: r.name.clone(), values, markers, best }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reward(name: &str, plat: Option<f64>, ducats: Option<u32>) -> Reward {
        Reward { label: String::new(), name: name.into(), plat: Some(plat), ducats, markers: Vec::new() }
    }

    fn texts(card: &Card) -> Vec<&str> {
        card.values.iter().map(|v| v.0.as_str()).collect()
    }

    #[test]
    fn the_most_valuable_card_is_the_best() {
        let cards = cards(&[
            Reward { label: String::new(), name: "Forma Blueprint".into(), plat: None, ducats: None, markers: Vec::new() },
            reward("Rubico Prime Blueprint", Some(14.4), Some(45)),
            reward("Braton Prime Barrel", Some(2.0), Some(15)),
        ]);
        assert_eq!(cards.iter().map(|c| c.best).collect::<Vec<_>>(), [false, true, false]);
        assert!(texts(&cards[0]).is_empty());
        assert_eq!(texts(&cards[1]), ["14p", "45d"]);
        // Nothing priced yet: ducats decide.
        let cards = super::cards(&[reward("A", None, Some(15)), reward("B", None, Some(100)), reward("C", None, None)]);
        assert!(cards[1].best && !cards[0].best);
        assert_eq!(texts(&cards[2]), ["?p"]);
        // A card alone isn't "the best" of anything.
        assert!(!super::cards(&[reward("A", Some(5.0), None)])[0].best);
    }
}
