//! The arbitration run being played, from EE.log: when it started and when its
//! shield drones spawned, and the record kept once it ends (no original:
//! WFHelper's run analysis wasn't ported).
//!
//! Drones are AI, so only the host logs them: solo and hosted runs show them,
//! a client sees the run start and end but no drones.

use std::time::Instant;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::ee_log_monitor::LogEvent;

#[derive(Debug, Clone)]
pub struct ArbiRun {
    /// The node's id (`ClanNode21`).
    pub node: String,
    /// The game's name for it (`Kelashin (Neptune) - Arbitration`).
    pub name: Option<String>,
    /// Log time the run's level connected; run times count from here.
    pub started: f64,
    /// When each drone spawned (seconds into the run).
    pub drones: Vec<f64>,
    /// Drones the game removed for not seeing a player for 20 s: they drop
    /// no Vitus, so spawned minus these is roughly what could be killed.
    pub despawned: u32,
    /// When the run ended (seconds into it).
    pub ended: Option<f64>,
    /// It ended on its own rather than aborted (or cut off by the game closing).
    pub completed: bool,
    /// The newest log time seen and when it arrived, to tell the run's time
    /// between log lines.
    seen: (f64, Instant),
}

impl ArbiRun {
    pub fn new(node: String, name: Option<String>, at: f64) -> Self {
        Self { node, name, started: at, drones: Vec::new(), despawned: 0, ended: None, completed: false, seen: (at, Instant::now()) }
    }

    /// Applies an EE.log event; returns whether it changed the run.
    pub fn apply(&mut self, ev: &LogEvent) -> bool {
        if self.ended.is_some() {
            return false;
        }
        match ev {
            LogEvent::ArbiDroneSpawned(at) => {
                self.drones.push(at - self.started);
                self.saw(*at);
            }
            LogEvent::ArbiDroneDespawned(at) => {
                self.despawned += 1;
                self.saw(*at);
            }
            LogEvent::ArbitrationEnded { at, completed } => {
                self.ended = Some(at - self.started);
                self.completed = *completed;
            }
            // The game closed or crashed: the run ends at the last line seen.
            LogEvent::GameStarted => self.ended = Some(self.seen.0 - self.started),
            _ => return false,
        }
        true
    }

    fn saw(&mut self, at: f64) {
        if at >= self.seen.0 {
            self.seen = (at, Instant::now());
        }
    }

    /// Ends the run at the last line seen: a new one started without the
    /// log showing this one's end.
    pub fn cut_short(&mut self) {
        self.ended.get_or_insert(self.seen.0 - self.started);
    }

    /// Seconds into the run now: the newest log time plus the time since it
    /// arrived (EE.log can lag ~10 s behind without Proton's live log).
    pub fn elapsed(&self) -> f64 {
        self.ended.unwrap_or_else(|| self.seen.0 - self.started + self.seen.1.elapsed().as_secs_f64())
    }

    /// Seconds since the last drone spawned.
    pub fn since_last_drone(&self) -> Option<f64> {
        self.drones.last().map(|d| (self.elapsed() - d).max(0.0))
    }

    pub fn mean_interval(&self) -> Option<f64> {
        mean_gap(&self.drones)
    }

    /// The run as kept once it ended.
    pub fn record(&self, ended_at: DateTime<Utc>) -> ArbiRecord {
        ArbiRecord {
            ended_at,
            node: self.node.clone(),
            name: self.name.clone(),
            duration: self.elapsed(),
            drones: self.drones.clone(),
            despawned: self.despawned,
            completed: self.completed,
        }
    }
}

/// A finished arbitration, as saved for the run analyzer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArbiRecord {
    pub ended_at: DateTime<Utc>,
    pub node: String,
    pub name: Option<String>,
    /// Seconds from the level loading to the run's end.
    pub duration: f64,
    /// When each drone spawned (seconds into the run).
    pub drones: Vec<f64>,
    pub despawned: u32,
    /// Extracted rather than aborted. Runs saved before this was kept count
    /// as completed.
    #[serde(default = "completed_by_default")]
    pub completed: bool,
}

fn completed_by_default() -> bool {
    true
}

impl ArbiRecord {
    pub fn mean_interval(&self) -> Option<f64> {
        mean_gap(&self.drones)
    }

    pub fn drones_per_hour(&self) -> Option<f64> {
        (self.duration >= 60.0).then(|| self.drones.len() as f64 * 3600.0 / self.duration)
    }
}

/// Average seconds between drone spawns.
fn mean_gap(drones: &[f64]) -> Option<f64> {
    let (first, last) = (drones.first()?, drones.last()?);
    (drones.len() > 1).then(|| (last - first) / (drones.len() - 1) as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_drones_from_the_run_start_until_it_ends() {
        let mut run = ArbiRun::new("ClanNode21".into(), None, 398.0);
        for ev in [
            LogEvent::ArbiDroneSpawned(413.0),
            LogEvent::ArbiDroneSpawned(474.0),
            LogEvent::ArbiDroneDespawned(475.0),
            LogEvent::ArbiDroneSpawned(533.0),
            LogEvent::ArbitrationEnded { at: 1598.0, completed: true },
            LogEvent::ArbiDroneSpawned(1600.0),
        ] {
            run.apply(&ev);
        }
        assert_eq!(run.drones, vec![15.0, 76.0, 135.0]);
        assert_eq!(run.despawned, 1);
        assert_eq!(run.ended, Some(1200.0));
        assert!(run.completed);
        assert_eq!(run.mean_interval(), Some(60.0));
        let record = run.record(Utc::now());
        assert_eq!(record.duration, 1200.0);
        assert_eq!(record.drones_per_hour(), Some(9.0));
    }

    #[test]
    fn runs_saved_before_the_flag_still_load() {
        let json = r#"{"ended_at":"2026-11-30T19:50:09Z","node":"ClanNode21","name":null,"duration":60.0,"drones":[],"despawned":0}"#;
        let record: ArbiRecord = serde_json::from_str(json).unwrap();
        assert!(record.completed);
    }
}
