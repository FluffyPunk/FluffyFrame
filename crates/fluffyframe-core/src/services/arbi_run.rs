//! The arbitration run being played, from EE.log: when it started and when its
//! shield drones spawned (no original: WFHelper's run analysis wasn't ported).
//!
//! Drones are AI, so only the host logs them: solo and hosted runs show them,
//! a client sees the run start and end but no drones.

use std::time::Instant;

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
    pub ended: bool,
    /// The newest log time seen and when it arrived, to tell the run's time
    /// between log lines.
    seen: (f64, Instant),
}

impl ArbiRun {
    pub fn new(node: String, name: Option<String>, at: f64) -> Self {
        Self { node, name, started: at, drones: Vec::new(), despawned: 0, ended: false, seen: (at, Instant::now()) }
    }

    /// Applies an EE.log event that belongs to the run.
    pub fn apply(&mut self, ev: &LogEvent) {
        if self.ended {
            return;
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
            LogEvent::MissionEnded | LogEvent::GameStarted => self.ended = true,
            _ => {}
        }
    }

    fn saw(&mut self, at: f64) {
        if at >= self.seen.0 {
            self.seen = (at, Instant::now());
        }
    }

    /// Seconds into the run now: the newest log time plus the time since it
    /// arrived (EE.log can lag ~10 s behind without Proton's live log).
    pub fn elapsed(&self) -> f64 {
        self.seen.0 - self.started + self.seen.1.elapsed().as_secs_f64()
    }

    /// Seconds since the last drone spawned.
    pub fn since_last_drone(&self) -> Option<f64> {
        self.drones.last().map(|d| (self.elapsed() - d).max(0.0))
    }

    /// Average seconds between drone spawns.
    pub fn mean_interval(&self) -> Option<f64> {
        let (first, last) = (self.drones.first()?, self.drones.last()?);
        (self.drones.len() > 1).then(|| (last - first) / (self.drones.len() - 1) as f64)
    }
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
            LogEvent::MissionEnded,
            LogEvent::ArbiDroneSpawned(600.0),
        ] {
            run.apply(&ev);
        }
        assert_eq!(run.drones, vec![15.0, 76.0, 135.0]);
        assert_eq!(run.despawned, 1);
        assert!(run.ended);
        assert_eq!(run.mean_interval(), Some(60.0));
    }
}
