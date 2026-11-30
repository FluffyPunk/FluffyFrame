//! The in-game panel for the relic reward screen: each card's reward with its
//! price and ducats, the most valuable marked. The player's own reward (from
//! the log) shows at once, the other cards as they are read off the screen.

use std::time::{Duration, Instant};

use fluffyframe_core::services::ee_log_monitor::RelicRewards;
use fluffyframe_core::services::relic_rewards::{self, FORMA_BLUEPRINT};
use fluffyframe_overlay::overlay::Panel;

use crate::i18n::{tr, trf};
use crate::ipc::Backend;
use crate::stores::AppState;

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
    backend.overlay.show_for(monitor.as_deref(), panel.clone(), left);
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
    let cards: Vec<Card> = uniques
        .into_iter()
        .map(|unique| Card {
            name: db.name(unique),
            // Forma isn't sold: no price to show.
            plat: (unique != FORMA_BLUEPRINT).then(|| state.price_of_unique(unique)),
            ducats: db.get(unique).and_then(|i| i.ducats),
        })
        .collect();
    let mut lines = card_lines(&cards);
    if screen.cards.len() < screen.rewards.players {
        if relic_rewards::script(state.game_language.as_deref().unwrap_or("en")).is_some() {
            lines.push(trf("{} of {} cards read", &[&screen.cards.len(), &screen.rewards.players]));
        } else {
            lines.push(tr("The other cards can't be read in the game's language.").to_string());
        }
    }
    Some(Panel { title: tr("Relic rewards").to_string(), lines: lines.into_iter().map(Into::into).collect() })
}

struct Card {
    name: String,
    /// `None`: not sold, so no price shown; `Some(None)`: no price yet.
    plat: Option<Option<f64>>,
    ducats: Option<u32>,
}

/// "Caliban Prime Blueprint · 12p · 45d ★" a card: the most
/// platinum is starred (the most ducats when nothing has a price).
fn card_lines(cards: &[Card]) -> Vec<String> {
    let best_plat = cards.iter().filter_map(|c| c.plat.flatten()).fold(None, |b: Option<f64>, p| Some(b.map_or(p, |b| b.max(p))));
    let best_ducats = cards.iter().filter_map(|c| c.ducats).max();
    cards
        .iter()
        .map(|c| {
            let mut line = c.name.clone();
            match c.plat {
                Some(Some(p)) => line.push_str(&format!(" · {p:.0}p")),
                Some(None) => line.push_str(" · ?p"),
                None => {}
            }
            if let Some(d) = c.ducats {
                line.push_str(&format!(" · {d}d"));
            }
            let best = match best_plat {
                Some(best) => c.plat == Some(Some(best)),
                None => best_ducats.is_some() && c.ducats == best_ducats,
            };
            if best {
                line.push_str(" ★");
            }
            line
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(name: &str, plat: Option<f64>, ducats: Option<u32>) -> Card {
        Card { name: name.into(), plat: Some(plat), ducats }
    }

    #[test]
    fn the_most_valuable_card_is_starred() {
        let lines = card_lines(&[
            Card { name: "Forma Blueprint".into(), plat: None, ducats: None },
            card("Rubico Prime Blueprint", Some(14.4), Some(45)),
            card("Braton Prime Barrel", Some(2.0), Some(15)),
        ]);
        assert_eq!(lines, ["Forma Blueprint", "Rubico Prime Blueprint · 14p · 45d ★", "Braton Prime Barrel · 2p · 15d"]);
        // Nothing priced yet: ducats decide.
        let lines = card_lines(&[card("A", None, Some(15)), card("B", None, Some(100)), card("C", None, None)]);
        assert!(lines[1].ends_with('★') && !lines[0].ends_with('★'));
    }
}
