//! Finished runs saved for the run analyzer (no original). One list per kind
//! of run, so kinds added later read older files as empty lists.

use serde::{Deserialize, Serialize};

use super::arbi_run::ArbiRecord;
use super::atomic_file;
use super::eidolon_run::EidolonRecord;
use super::pt_run::PtRecord;
use crate::config::paths;

/// Runs kept per kind; the oldest go first.
const MAX_RUNS: usize = 1000;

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

    pub fn add_arbitration(&mut self, record: ArbiRecord) {
        push_capped(&mut self.arbitrations, record);
    }

    pub fn add_profit_taker(&mut self, record: PtRecord) {
        push_capped(&mut self.profit_taker, record);
    }

    pub fn add_eidolons(&mut self, record: EidolonRecord) {
        push_capped(&mut self.eidolons, record);
    }
}

fn push_capped<T>(runs: &mut Vec<T>, record: T) {
    runs.push(record);
    if runs.len() > MAX_RUNS {
        let drop = runs.len() - MAX_RUNS;
        runs.drain(..drop);
    }
}
