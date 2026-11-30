//! Finished runs saved for the run analyzer (no original). One list per kind
//! of run, so kinds added later read older files as empty lists.

use serde::{Deserialize, Serialize};

use super::arbi_run::ArbiRecord;
use super::atomic_file;
use crate::config::paths;

/// Runs kept per kind; the oldest go first.
const MAX_RUNS: usize = 1000;

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct RunLog {
    #[serde(default)]
    pub arbitrations: Vec<ArbiRecord>,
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
        self.arbitrations.push(record);
        if self.arbitrations.len() > MAX_RUNS {
            let drop = self.arbitrations.len() - MAX_RUNS;
            self.arbitrations.drain(..drop);
        }
    }
}
