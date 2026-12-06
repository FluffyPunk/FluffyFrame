//! Follows EE.log events into runs: the arbitration, Profit-Taker fight and
//! Eidolon hunt being played, and each one finished (no original). The app's
//! log worker saves what finishes; [`read_log`] finds them in a saved log.

use chrono::{DateTime, NaiveDateTime, TimeDelta, Utc};

use super::arbi_run::{ArbiRecord, ArbiRun};
use super::ee_log_monitor::{LineParser, LogEvent};
use super::eidolon_run::{EidolonEvent, EidolonHunt, EidolonRecord};
use super::pt_run::{PtEvent, PtRecord, PtRun};

/// A run that ended, to keep.
#[derive(Debug, Clone)]
pub enum Finished {
    /// Boxed: a record carries its whole fight, several times the others' size.
    Arbitration(Box<ArbiRecord>),
    ProfitTaker(PtRecord),
    Eidolons(EidolonRecord),
}

/// What an event changed.
#[derive(Debug, Default)]
pub struct Update {
    /// The arbitration in play, when the event changed it (to show live).
    pub arbitration: Option<ArbiRun>,
    /// The Profit-Taker run in play, when the event changed it (the kill
    /// included): `Some(None)` once it was aborted.
    pub profit_taker: Option<Option<PtRecord>>,
    /// The Eidolon hunt in play, when the event changed it: `Some(None)`
    /// once it ended.
    pub hunt: Option<Option<EidolonRecord>>,
    /// Runs the event finished, to keep.
    pub finished: Vec<Finished>,
}

#[derive(Debug, Default)]
pub struct RunTracker {
    arbitration: Option<ArbiRun>,
    profit_taker: Option<PtRun>,
    hunt: Option<EidolonHunt>,
}

impl RunTracker {
    /// Applies an event; finished runs are stamped `now`.
    pub fn apply(&mut self, ev: &LogEvent, now: DateTime<Utc>) -> Update {
        let mut finished = Vec::new();
        let arbitration = self.arbitration(ev, now, &mut finished);
        let profit_taker = self.profit_taker(ev, now, &mut finished);
        let had_hunt = self.hunt.as_ref().is_some_and(EidolonHunt::hunted);
        self.eidolons(ev, now, &mut finished);
        let hunt = match &self.hunt {
            Some(h) if h.hunted() && matches!(ev, LogEvent::Eidolon(..)) => Some(Some(h.record(now))),
            Some(h) if h.hunted() => None,
            _ => had_hunt.then_some(None),
        };
        Update { arbitration, profit_taker, hunt, finished }
    }

    fn arbitration(&mut self, ev: &LogEvent, now: DateTime<Utc>, done: &mut Vec<Finished>) -> Option<ArbiRun> {
        if let LogEvent::ArbitrationStarted { at, node, name, tileset } = ev {
            // A new one without the last one's end: it ends where it was last seen.
            if let Some(mut old) = self.arbitration.take() {
                old.cut_short();
                if !old.is_empty() {
                    done.push(Finished::Arbitration(Box::new(old.record(now))));
                }
            }
            self.arbitration = Some(ArbiRun::new(node.clone(), name.clone(), tileset.clone(), *at));
        } else if !self.arbitration.as_mut().is_some_and(|r| r.apply(ev)) {
            return None;
        }
        let current = self.arbitration.clone()?;
        if current.ended.is_some() {
            // Aborted while loading: nothing to keep.
            if !current.is_empty() {
                done.push(Finished::Arbitration(Box::new(current.record(now))));
            }
            self.arbitration = None;
        }
        Some(current)
    }

    /// Saved at the kill, or once the mission ends without one (aborted) if
    /// the fight got anywhere.
    fn profit_taker(&mut self, ev: &LogEvent, now: DateTime<Utc>, done: &mut Vec<Finished>) -> Option<Option<PtRecord>> {
        let (killed, aborted) = match ev {
            LogEvent::ProfitTaker(at, PtEvent::Started) => {
                if let Some(old) = self.profit_taker.replace(PtRun::new(*at)).filter(PtRun::progressed) {
                    done.push(Finished::ProfitTaker(old.record(now)));
                }
                (false, false)
            }
            LogEvent::ProfitTaker(at, step) => (self.profit_taker.as_mut()?.apply(*at, step), false),
            LogEvent::MissionEnded | LogEvent::GameStarted => (false, self.profit_taker.is_some()),
            _ => return None,
        };
        if killed || aborted {
            let run = self.profit_taker.take()?;
            let record = run.record(now);
            if run.progressed() {
                done.push(Finished::ProfitTaker(record.clone()));
            }
            return Some(killed.then_some(record));
        }
        Some(Some(self.profit_taker.as_ref()?.record(now)))
    }

    /// From the town's gate until back in the town; kept if an Eidolon was
    /// captured (Fortuna's gate logs the same trip, and never one).
    fn eidolons(&mut self, ev: &LogEvent, now: DateTime<Utc>, done: &mut Vec<Finished>) {
        let mut finish = |hunt: EidolonHunt| {
            if hunt.progressed() {
                done.push(Finished::Eidolons(hunt.record(now)));
            }
        };
        let ended = match ev {
            LogEvent::Eidolon(at, EidolonEvent::Transition) => {
                if let Some(old) = self.hunt.replace(EidolonHunt::new(*at)) {
                    finish(old);
                }
                false
            }
            // Already in the Plains (the app opened mid-hunt): from here.
            LogEvent::Eidolon(at, step) => self.hunt.get_or_insert_with(|| EidolonHunt::new(*at)).apply(*at, step),
            // Heading back logs the mission's end just before the town's door
            // opens, which ends the hunt; otherwise it's an abort.
            LogEvent::MissionEnded => self.hunt.as_ref().is_some_and(|h| !h.leaving()),
            LogEvent::GameStarted => self.hunt.is_some(),
            _ => false,
        };
        if ended && let Some(hunt) = self.hunt.take() {
            finish(hunt);
        }
    }
}

/// Every run that finished in a saved EE.log, stamped with when it ended: the
/// log's start (its `Current time: … [UTC: Sat Dec  5 18:29:59 2026]` line)
/// plus the line's seconds, or `fallback` plus them when it has none.
pub fn read_log(text: &str, fallback: DateTime<Utc>) -> Vec<Finished> {
    let (mut parser, mut tracker) = (LineParser::default(), RunTracker::default());
    let mut began = None;
    let mut runs = Vec::new();
    let mut events = Vec::new();
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        if began.is_none() {
            began = log_start(line);
        }
        parser.handle(line, &mut events);
        for ev in events.drain(..) {
            let secs = log_secs(&ev).unwrap_or(0.0);
            let now = began.unwrap_or(fallback) + TimeDelta::milliseconds((secs * 1000.0) as i64);
            runs.extend(tracker.apply(&ev, now).finished);
        }
    }
    runs
}

/// When the game started, from the log's first lines.
fn log_start(line: &str) -> Option<DateTime<Utc>> {
    let (_, utc) = line.split_once("Current time:")?.1.split_once("[UTC:")?;
    let utc = utc.split(']').next()?.split_whitespace().collect::<Vec<_>>().join(" ");
    let at = NaiveDateTime::parse_from_str(&utc, "%a %b %d %H:%M:%S %Y").ok()?;
    let line_secs: f64 = line.split_whitespace().next()?.parse().ok()?;
    Some(at.and_utc() - TimeDelta::milliseconds((line_secs * 1000.0) as i64))
}

/// The log time an event happened at, for the runs' ends.
fn log_secs(ev: &LogEvent) -> Option<f64> {
    match ev {
        LogEvent::ArbitrationStarted { at, .. } | LogEvent::ArbitrationEnded { at, .. } | LogEvent::Arbi(at, _) => Some(*at),
        LogEvent::ProfitTaker(at, _) | LogEvent::Eidolon(at, _) => Some(*at),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamps_runs_from_the_logs_start() {
        let log = [
            "0.073 Sys [Diag]: Current time: Sat Dec  5 20:29:59 2026 [UTC: Sat Dec  5 18:29:59 2026]",
            r#"10.0 Net [Info]: Set squad mission: {"name":"ClanNode21_EliteAlert"}"#,
            "20.0 Sys [Info]: ===[ Game successfully connected to: /Lotus/Levels/Proc/X/Y.lp ]===",
            "30.0 Script [Info]: SurvivalMission.lua: Survival: Starting survival",
            "100.073 Sys [Info]: EOM missionLocationUnlocked=1",
            // Loaded and aborted at once: not a run.
            r#"200.0 Net [Info]: Set squad mission: {"name":"ClanNode21_EliteAlert"}"#,
            "210.0 Sys [Info]: ===[ Game successfully connected to: /Lotus/Levels/Proc/X/Y.lp ]===",
            "215.0 Script [Info]: TopMenu.lua: Abort: host/no session",
        ]
        .join("\n");
        let runs = read_log(&log, Utc::now());
        assert_eq!(runs.len(), 1);
        let Finished::Arbitration(r) = &runs[0] else { panic!() };
        assert_eq!(r.ended_at.to_rfc3339(), "2026-12-05T18:31:39+00:00");
    }

    /// Feeds lines; returns each Profit-Taker update and how many runs finished.
    fn feed(lines: &[&str]) -> (Vec<Option<PtRecord>>, usize) {
        let (mut parser, mut tracker) = (LineParser::default(), RunTracker::default());
        let (mut updates, mut finished) = (Vec::new(), 0);
        for line in lines {
            let mut events = Vec::new();
            parser.handle(line, &mut events);
            for ev in events {
                let update = tracker.apply(&ev, Utc::now());
                updates.extend(update.profit_taker);
                finished += update.finished.len();
            }
        }
        (updates, finished)
    }

    const START: [&str; 3] = [
        "1.0 Script [Info]: EidolonMissions.lua: EidolonMissions.lua - ActiveJob is /Lotus/Types/Gameplay/Venus/Jobs/Heists/HeistProfitTakerBountyFour",
        "2.0 Script [Info]: EidolonMissions.lua: EidolonMissions.lua - Starting job PROFIT-TAKER - PHASE 4",
        "3.0 Script [Info]: CamperHeistOrbFight.lua: Orb Fight - Starting first attack Orb phase",
    ];

    #[test]
    fn a_kill_shows_the_result_and_an_abort_clears_it() {
        let killed = [&START[..], &["9.0 Script [Info]: ArachnoidCamperScript.lua: CamperPreDeath - ArachnoidCamperAvatar1"]].concat();
        let (updates, finished) = feed(&killed);
        assert_eq!(finished, 1);
        assert!(updates.last().unwrap().as_ref().is_some_and(|r| r.completed));

        let aborted = [&START[..], &["9.0 Script [Info]: TopMenu.lua: Abort: host/no session"]].concat();
        let (updates, finished) = feed(&aborted);
        assert_eq!(finished, 1);
        assert_eq!(updates.last(), Some(&None));
    }

    #[test]
    fn an_abort_before_the_fight_is_not_saved() {
        let aborted = [&START[..2], &["9.0 Script [Info]: TopMenu.lua: Abort: host/no session"]].concat();
        let (updates, finished) = feed(&aborted);
        assert_eq!(finished, 0);
        assert_eq!(updates.last(), Some(&None));
    }
}
