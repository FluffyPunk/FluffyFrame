//! Reads the relic reward screen's cards. When the log says the cards show,
//! the band with their names is captured, read (OCR) and matched to the
//! rewards the squad's relics give. The OCR engine is loaded for each screen
//! and dropped after it, so it holds no memory in between.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, RecvTimeoutError};
use fluffyframe_core::services::ee_log_monitor::RelicRewards;
use fluffyframe_core::services::ocr::{self, Ocr};
use fluffyframe_core::services::relic_rewards::{self, Candidates, NAME_BAND};
use fluffyframe_core::services::wfm_catalog;
use fluffyframe_overlay::capture;

use super::{Emitter, Event, Shared};

pub enum RewardCmd {
    /// The game's language (the log's code).
    Language(String),
    /// A relic was loaded for a squad: get the OCR models (and the names in
    /// the game's language) now, not when the screen is up.
    Prepare,
    Shown(RelicRewards),
    Closed,
}

/// The cards are still sliding in when the log says they show: the first
/// read waits this long…
const FIRST_READ: Duration = Duration::from_millis(800);
/// …and while cards are left unread (or the screen still shows the last
/// one's), another follows after this, up to [`READS`] in all (the screen
/// stays 8–15 s).
const NEXT_READ: Duration = Duration::from_secs(1);
const READS: u32 = 5;

/// Threads the OCR engine may use: a couple, so a game on a low-end machine
/// keeps its cores. Call first thing in `main`, before any thread is spawned.
pub fn limit_ocr_threads() {
    if std::env::var_os("RTEN_NUM_THREADS").is_none() {
        // SAFETY: no other thread exists yet to read the environment.
        unsafe { std::env::set_var("RTEN_NUM_THREADS", "2") };
    }
}

pub fn run(shared: Arc<Shared>, emitter: Emitter, rx: Receiver<RewardCmd>) {
    // The script whose models are downloaded.
    let mut models_ready = None;
    let mut names = Names::default();
    // A command that came while a screen was being read.
    let mut next: Option<RewardCmd> = None;
    loop {
        let Some(cmd) = next.take().or_else(|| rx.recv().ok()) else { return };
        let enabled = shared.settings.read().unwrap().overlay_enabled;
        match cmd {
            RewardCmd::Language(language) if language != names.language => names = Names { language, map: None },
            RewardCmd::Prepare if enabled => {
                let Some(script) = relic_rewards::script(&names.language) else { continue };
                if models_ready != Some(script) {
                    match ocr::download_models(script) {
                        Ok(()) => models_ready = Some(script),
                        Err(e) => log::warn!("OCR models: {e:#}"),
                    }
                }
                names.load();
            }
            RewardCmd::Shown(screen) if enabled => {
                let Some(script) = relic_rewards::script(&names.language) else { continue };
                names.load();
                next = read_screen(&shared, &emitter, &rx, &screen, script, names.map.as_ref());
                crate::memory::trim();
            }
            _ => {}
        }
    }
}

/// The rewards' names in the game's language, when it isn't English.
struct Names {
    language: String,
    map: Option<HashMap<String, String>>,
}

impl Default for Names {
    fn default() -> Self {
        Self { language: "en".into(), map: None }
    }
}

impl Names {
    fn load(&mut self) {
        let Some(market) = relic_rewards::market_language(&self.language) else { return };
        if self.map.is_none() {
            match wfm_catalog::localized_names(market) {
                Ok(map) => self.map = Some(map),
                Err(e) => log::warn!("item names in {market}: {e:#}"),
            }
        }
    }
}

/// Reads the cards until all are found, the reads run out or the screen
/// closes, sending what each better read finds. The screen is reused and may
/// still show the last one's cards at first, so a read counts once it shows
/// the player's own reward (from the log), or reads the same twice running
/// (the screen settled; the own card just didn't read). A screen left with
/// cards unread is saved, with the text read off it, for tuning. Returns a
/// command that came meanwhile (another screen) for the caller to handle.
fn read_screen(
    shared: &Shared,
    emitter: &Emitter,
    rx: &Receiver<RewardCmd>,
    screen: &RelicRewards,
    script: ocr::Script,
    names: Option<&HashMap<String, String>>,
) -> Option<RewardCmd> {
    let db = shared.db.read().unwrap().clone()?;
    let candidates = Candidates::new(&db, &screen.relics, &screen.known, names);
    let ocr = match Ocr::load(script) {
        Ok(ocr) => ocr,
        Err(e) => {
            log::warn!("relic rewards: {e:#}");
            return None;
        }
    };
    let mut found: Vec<String> = Vec::new();
    // The last read that didn't show the own reward, and what it saw.
    let mut unconfirmed: Option<Vec<String>> = None;
    let mut last: Option<(capture::Gray, Vec<String>)> = None;
    let mut wait = FIRST_READ;
    for _ in 0..READS {
        if let Err(interrupted) = wait_open(rx, wait) {
            save_unread(last.as_ref(), &found, screen);
            return interrupted;
        }
        wait = NEXT_READ;
        let started = Instant::now();
        let read = capture::game_region(NAME_BAND).and_then(|gray| {
            let text = ocr.read(&gray.pixels, gray.width, gray.height)?;
            let cards = relic_rewards::read(&text, screen.players, &candidates);
            Ok((gray, text, cards))
        });
        let (gray, text, cards) = match read {
            Ok(read) => read,
            Err(e) => {
                log::warn!("relic rewards: {e:#}");
                return None;
            }
        };
        let settled = unconfirmed.as_ref() == Some(&cards);
        if !shows_own(screen, &cards) && !settled {
            log::info!("relic rewards: the screen doesn't show this one's cards yet ({} read)", cards.len());
            unconfirmed = Some(cards);
        } else {
            log::info!("relic rewards: read {} of {} cards in {:?}", cards.len(), screen.players, started.elapsed());
            if cards.len() > found.len() {
                found = cards;
                emitter.emit(Event::RelicRewards(found.clone()));
            }
        }
        if found.len() >= screen.players {
            return None;
        }
        last = Some((gray, text.into_iter().map(|b| b.text).collect()));
    }
    save_unread(last.as_ref(), &found, screen);
    None
}

/// Logs what the last read saw of a screen left with cards unread, and saves
/// its image (one file, replaced each time) for tuning the reader.
fn save_unread(last: Option<&(capture::Gray, Vec<String>)>, found: &[String], screen: &RelicRewards) {
    let Some((gray, text)) = last else { return };
    log::info!("relic rewards: {} of {} cards read {found:?} (own {:?}); the text read: {text:?}", found.len(), screen.players, screen.known.first());
    let path = fluffyframe_core::config::paths::cache_file("relic-rewards-unread.png");
    match image::GrayImage::from_raw(gray.width, gray.height, gray.pixels.clone()).map(|img| img.save(&path)) {
        Some(Ok(())) => log::info!("relic rewards: the screen is saved in {}", path.display()),
        Some(Err(e)) => log::warn!("relic rewards: saving the screen: {e}"),
        None => {}
    }
}

/// Whether `cards` read off the screen include the player's own reward, when
/// the log named it.
fn shows_own(screen: &RelicRewards, cards: &[String]) -> bool {
    screen.known.first().is_none_or(|own| cards.contains(own))
}

/// Waits `wait`, unless the screen closes (`Err(None)`) or something else
/// comes that the caller must handle (`Err(Some)`: another screen, the
/// game's language).
fn wait_open(rx: &Receiver<RewardCmd>, wait: Duration) -> Result<(), Option<RewardCmd>> {
    let until = Instant::now() + wait;
    loop {
        match rx.recv_deadline(until) {
            Ok(RewardCmd::Prepare) => {}
            Ok(cmd @ (RewardCmd::Shown(_) | RewardCmd::Language(_))) => return Err(Some(cmd)),
            Ok(RewardCmd::Closed) | Err(RecvTimeoutError::Disconnected) => return Err(None),
            Err(RecvTimeoutError::Timeout) => return Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_read_counts_once_it_shows_the_own_reward() {
        let screen = RelicRewards { known: vec!["/Own".into()], players: 4, relics: vec![] };
        assert!(!shows_own(&screen, &["/LastScreens".into()]), "the last screen's cards, still up");
        assert!(shows_own(&screen, &["/Other".into(), "/Own".into()]));
        assert!(shows_own(&RelicRewards::default(), &["/Any".into()]), "nothing to check against");
    }

    #[test]
    fn another_screen_while_reading_is_handed_back() {
        let (tx, rx) = crossbeam_channel::unbounded();
        tx.send(RewardCmd::Prepare).unwrap();
        tx.send(RewardCmd::Shown(RelicRewards::default())).unwrap();
        assert!(matches!(wait_open(&rx, Duration::from_secs(5)), Err(Some(RewardCmd::Shown(_)))));
        tx.send(RewardCmd::Closed).unwrap();
        assert!(matches!(wait_open(&rx, Duration::from_secs(5)), Err(None)));
        assert!(wait_open(&rx, Duration::from_millis(10)).is_ok());
    }
}
