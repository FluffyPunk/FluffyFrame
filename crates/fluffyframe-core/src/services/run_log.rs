//! Finished runs saved for the run analyzer (no original). One list per kind
//! of run, so kinds added later read older files as empty lists.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::arbi_run::ArbiRecord;
use super::atomic_file;
use super::eidolon_run::EidolonRecord;
use super::pt_run::PtRecord;
use crate::config::paths;

/// Runs kept per kind; the oldest go first.
const MAX_RUNS: usize = 1000;

/// The lists a [`RunLog`] keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunKind {
    Arbitration,
    ProfitTaker,
    Eidolons,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct RunLog {
    #[serde(default)]
    pub arbitrations: Vec<ArbiRecord>,
    #[serde(default)]
    pub profit_taker: Vec<PtRecord>,
    #[serde(default)]
    pub eidolons: Vec<EidolonRecord>,
}

impl RunLog {
    pub fn load() -> Self {
        atomic_file::read_json(&paths::runs_file()).unwrap_or_default()
    }

    pub fn save(&self) {
        if let Err(e) = atomic_file::write_json(&paths::runs_file(), self) {
            log::warn!("run log save failed: {e}");
        }
    }

    /// Keeps the list in the order the runs ended: a saved log's are older.
    pub fn add_arbitration(&mut self, record: ArbiRecord) {
        let at = self.arbitrations.partition_point(|r| r.ended_at <= record.ended_at);
        self.arbitrations.insert(at, record);
        if self.arbitrations.len() > MAX_RUNS {
            let drop = self.arbitrations.len() - MAX_RUNS;
            self.arbitrations.drain(..drop);
        }
    }

    /// Adds a saved log's arbitrations that aren't kept yet: the same node
    /// ending within two minutes is the same run (the app stamps a run when
    /// its end reaches it, a log read later from the log's own clock).
    /// Returns the ones added.
    pub fn merge_arbitrations(&mut self, found: Vec<ArbiRecord>) -> Vec<ArbiRecord> {
        let mut added = Vec::new();
        for record in found {
            let known = self
                .arbitrations
                .iter()
                .any(|r| r.node == record.node && (r.ended_at - record.ended_at).num_seconds().abs() <= 120);
            if !known {
                self.add_arbitration(record.clone());
                added.push(record);
            }
        }
        added
    }

    /// Sets the Vitus the player got from the run that ended at `ended_at`.
    pub fn set_actual_vitus(&mut self, ended_at: chrono::DateTime<chrono::Utc>, vitus: Option<u32>) -> Option<&ArbiRecord> {
        let run = self.arbitrations.iter_mut().find(|r| r.ended_at == ended_at)?;
        run.actual_vitus = vitus;
        Some(run)
    }

    pub fn add_profit_taker(&mut self, record: PtRecord) {
        push_capped(&mut self.profit_taker, record);
    }

    pub fn add_eidolons(&mut self, record: EidolonRecord) {
        push_capped(&mut self.eidolons, record);
    }

    /// Forgets the run of `kind` that ended at `ended_at` (how the Runs view
    /// tells saved runs apart). True when one was kept.
    pub fn remove(&mut self, kind: RunKind, ended_at: DateTime<Utc>) -> bool {
        fn drop<T>(runs: &mut Vec<T>, ended: impl Fn(&T) -> DateTime<Utc>, at: DateTime<Utc>) -> bool {
            let before = runs.len();
            runs.retain(|r| ended(r) != at);
            runs.len() != before
        }
        match kind {
            RunKind::Arbitration => drop(&mut self.arbitrations, |r| r.ended_at, ended_at),
            RunKind::ProfitTaker => drop(&mut self.profit_taker, |r| r.ended_at, ended_at),
            RunKind::Eidolons => drop(&mut self.eidolons, |r| r.ended_at, ended_at),
        }
    }
}

fn push_capped<T>(runs: &mut Vec<T>, record: T) {
    runs.push(record);
    if runs.len() > MAX_RUNS {
        let drop = runs.len() - MAX_RUNS;
        runs.drain(..drop);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pt(secs: i64) -> PtRecord {
        let ended_at = DateTime::from_timestamp(secs, 0).unwrap();
        PtRecord { ended_at, completed: true, fight_start: None, killed: None, duration: 0.0, phases: Vec::new() }
    }

    #[test]
    fn remove_drops_only_that_run() {
        let mut log = RunLog::default();
        log.add_profit_taker(pt(100));
        log.add_profit_taker(pt(200));
        assert!(log.remove(RunKind::ProfitTaker, pt(100).ended_at));
        assert_eq!(log.profit_taker, [pt(200)]);
        assert!(!log.remove(RunKind::ProfitTaker, pt(100).ended_at));
        assert!(!log.remove(RunKind::Eidolons, pt(200).ended_at));
    }
}
